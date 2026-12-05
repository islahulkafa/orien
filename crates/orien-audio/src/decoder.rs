use crate::AudioError;
use orien_core::{MediaSource, ReadSeekSend};
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource as SymphoniaMediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, Timestamp};

struct StreamAdapter(Box<dyn ReadSeekSend>);

impl Read for StreamAdapter {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for StreamAdapter {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

impl SymphoniaMediaSource for StreamAdapter {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[derive(Debug, Clone)]
pub struct DecodedStreamInfo {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: Option<u16>,
    pub bitrate_kbps: Option<u32>,
    pub duration_ms: u64,
}

pub struct SymphoniaDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    info: DecodedStreamInfo,
    eof: bool,
}

impl SymphoniaDecoder {
    pub fn open(uri: &str, source: &Arc<dyn MediaSource>) -> Result<Self, AudioError> {
        let stream = source.open_stream(uri)?;
        let mss = MediaSourceStream::new(Box::new(StreamAdapter(stream)), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = std::path::Path::new(uri)
            .extension()
            .and_then(|e| e.to_str())
        {
            hint.with_extension(ext);
        }

        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| AudioError::Decode(e.to_string()))?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or(AudioError::NoAudioTrack)?
            .clone();

        let track_id = track.id;
        let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else {
            return Err(AudioError::NoAudioTrack);
        };

        let sample_rate = params.sample_rate.unwrap_or(44_100);
        let channels = params
            .channels
            .as_ref()
            .map(|c| c.count() as u16)
            .unwrap_or(2)
            .max(1);
        let bit_depth = params.bits_per_sample.map(|b| b as u16);

        let duration_ms: u64 = match (track.duration, track.time_base) {
            (Some(dur), Some(tb)) => {
                if let Some(t) = tb.calc_time(Timestamp::new(dur.get() as i64)) {
                    t.as_millis().max(0) as u64
                } else {
                    0
                }
            }
            _ => match track.num_frames {
                Some(frames) => (frames * 1_000) / sample_rate.max(1) as u64,
                None => 0,
            },
        };

        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| AudioError::Decode(e.to_string()))?;

        let codec_name = decoder.codec_info().short_name.to_string();

        Ok(Self {
            format,
            decoder,
            track_id,
            info: DecodedStreamInfo {
                codec: codec_name,
                sample_rate,
                channels,
                bit_depth,
                bitrate_kbps: None,
                duration_ms,
            },
            eof: false,
        })
    }

    pub fn info(&self) -> &DecodedStreamInfo {
        &self.info
    }

    pub fn is_eof(&self) -> bool {
        self.eof
    }

    /// Seeks to `target_ms` and returns the actual timestamp landed on.
    pub fn seek_ms(&mut self, target_ms: u64) -> Result<u64, AudioError> {
        let secs = (target_ms / 1_000) as i64;
        let nanos = ((target_ms % 1_000) * 1_000_000) as u32;
        let time = Time::try_new(secs, nanos).unwrap_or_default();
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| AudioError::Decode(e.to_string()))?;
        self.decoder.reset();
        self.eof = false;
        Ok(seeked.actual_ts.get().max(0) as u64)
    }

    /// Decodes the next packet into `out_interleaved` (as `f32` samples).
    /// Returns `Ok(false)` when EOF is reached.
    pub fn next_pcm_packet(&mut self, out_interleaved: &mut Vec<f32>) -> Result<bool, AudioError> {
        out_interleaved.clear();
        if self.eof {
            return Ok(false);
        }

        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => {
                    self.eof = true;
                    return Ok(false);
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.eof = true;
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    self.eof = true;
                    return Err(AudioError::Decode(e.to_string()));
                }
            };

            if packet.track_id != self.track_id {
                continue;
            }

            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    decoded.copy_to_vec_interleaved::<f32>(out_interleaved);
                    return Ok(true);
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(e) => return Err(AudioError::Decode(e.to_string())),
            }
        }
    }
}
