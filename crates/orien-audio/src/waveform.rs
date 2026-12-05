use crate::AudioError;
use orien_core::{WAVEFORM_BINS, WaveformPeaks};
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Computes a normalized 160-bin peak waveform envelope for an audio file.
pub fn compute_waveform_peaks(path: &Path) -> Result<WaveformPeaks, AudioError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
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
    let total_frames = track.num_frames.unwrap_or(0);
    let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else {
        return Err(AudioError::NoAudioTrack);
    };

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| AudioError::Decode(e.to_string()))?;

    let mut raw_peaks: Vec<f32> = Vec::with_capacity(WAVEFORM_BINS * 4);
    let mut samples: Vec<f32> = Vec::with_capacity(8_192);

    if total_frames > 0 {
        let mut bins = vec![0.0_f32; WAVEFORM_BINS];
        let mut frame_cursor: u64 = 0;

        loop {
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => break,
            };

            if packet.track_id != track_id {
                continue;
            }

            let decoded = match decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => break,
            };

            let channels = decoded.spec().channels().count().max(1);
            let frames = decoded.frames();
            samples.clear();
            decoded.copy_to_vec_interleaved::<f32>(&mut samples);

            for frame_idx in 0..frames {
                let bin = ((frame_cursor + frame_idx as u64) * WAVEFORM_BINS as u64)
                    .checked_div(total_frames)
                    .unwrap_or(0)
                    .min((WAVEFORM_BINS - 1) as u64) as usize;
                let base = frame_idx * channels;
                let mut peak = 0.0_f32;
                for ch in 0..channels {
                    let s = samples[base + ch].abs();
                    if s > peak {
                        peak = s;
                    }
                }
                if peak > bins[bin] {
                    bins[bin] = peak;
                }
            }
            frame_cursor += frames as u64;
        }

        return Ok(normalize_bins(&bins));
    }

    // Fallback when container does not report num_frames upfront
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        samples.clear();
        decoded.copy_to_vec_interleaved::<f32>(&mut samples);
        let peak = samples.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()));
        raw_peaks.push(peak);
    }

    let mut bins = vec![0.0_f32; WAVEFORM_BINS];
    if !raw_peaks.is_empty() {
        for (i, &p) in raw_peaks.iter().enumerate() {
            let bin = (i * WAVEFORM_BINS) / raw_peaks.len();
            if p > bins[bin] {
                bins[bin] = p;
            }
        }
    }

    Ok(normalize_bins(&bins))
}

fn normalize_bins(bins: &[f32]) -> WaveformPeaks {
    let max_peak = bins.iter().copied().fold(0.0_f32, f32::max);
    let scale = if max_peak > 1e-4 {
        255.0 / max_peak
    } else {
        0.0
    };
    let quantized = bins
        .iter()
        .map(|&v| (v * scale).round().clamp(0.0, 255.0) as u8)
        .collect();
    WaveformPeaks { bins: quantized }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn computes_160_normalized_peaks_from_synthetic_wav() {
        let dir = std::env::temp_dir().join(format!("orien_wav_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("sine.wav");

        let sr = 44_100_u32;
        let channels = 2_u16;
        let frames = 44_100_u32;
        let data_bytes = frames * channels as u32 * 2;
        let mut f = File::create(&wav_path).unwrap();
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16_u32.to_le_bytes()).unwrap();
        f.write_all(&1_u16.to_le_bytes()).unwrap();
        f.write_all(&channels.to_le_bytes()).unwrap();
        f.write_all(&sr.to_le_bytes()).unwrap();
        f.write_all(&(sr * channels as u32 * 2).to_le_bytes())
            .unwrap();
        f.write_all(&(channels * 2).to_le_bytes()).unwrap();
        f.write_all(&16_u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_bytes.to_le_bytes()).unwrap();
        for i in 0..frames {
            let s =
                ((i as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 16_000.0) as i16;
            f.write_all(&s.to_le_bytes()).unwrap();
            f.write_all(&s.to_le_bytes()).unwrap();
        }
        drop(f);

        let peaks = compute_waveform_peaks(&wav_path).unwrap();
        assert_eq!(peaks.bins.len(), WAVEFORM_BINS);
        assert!(peaks.bins.iter().any(|&v| v > 200));

        let _ = std::fs::remove_dir_all(dir);
    }
}
