use crate::AudioError;
use std::f64::consts::PI;
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

const REPLAYGAIN_REFERENCE_LUFS: f64 = -18.0;
const ABSOLUTE_GATE_LUFS: f64 = -70.0;
const MAX_CHANNELS: usize = 8;

#[derive(Debug, Clone)]
pub struct LoudnessTrackStats {
    pub integrated_lufs: f32,
    pub track_gain_db: f32,
    pub sample_peak: f32,
    pub block_energies: Vec<f64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    #[inline]
    pub(crate) fn process(&mut self, x: f64, c: BiquadCoeffs) -> f64 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

pub(crate) fn k_weight_stages(sample_rate: u32) -> (BiquadCoeffs, BiquadCoeffs) {
    let fs = sample_rate.max(8_000) as f64;

    // Stage 1: ITU-R BS.1770-4 pre-filter high shelf (+4 dB above ~1.68 kHz)
    let f0_1 = 1_681.974_450_955_533;
    let g_db = 3.999_843_853_973_347;
    let q_1 = 0.707_175_236_955_419_6;
    let k1 = (PI * f0_1 / fs).tan();
    let vh = 10.0_f64.powf(g_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0_1 = 1.0 + k1 / q_1 + k1 * k1;
    let stage1 = BiquadCoeffs {
        b0: (vh + vb * k1 / q_1 + k1 * k1) / a0_1,
        b1: 2.0 * (k1 * k1 - vh) / a0_1,
        b2: (vh - vb * k1 / q_1 + k1 * k1) / a0_1,
        a1: 2.0 * (k1 * k1 - 1.0) / a0_1,
        a2: (1.0 - k1 / q_1 + k1 * k1) / a0_1,
    };

    // Stage 2: ITU-R BS.1770-4 RLB high-pass (~38.14 Hz)
    let f0_2 = 38.135_470_876_024_44;
    let q_2 = 0.500_327_037_323_877_3;
    let k2 = (PI * f0_2 / fs).tan();
    let a0_2 = 1.0 + k2 / q_2 + k2 * k2;
    let stage2 = BiquadCoeffs {
        b0: 1.0 / a0_2,
        b1: -2.0 / a0_2,
        b2: 1.0 / a0_2,
        a1: 2.0 * (k2 * k2 - 1.0) / a0_2,
        a2: (1.0 - k2 / q_2 + k2 * k2) / a0_2,
    };

    (stage1, stage2)
}

fn channel_weight(ch: usize, total_channels: usize) -> f64 {
    if total_channels <= 2 {
        return 1.0;
    }
    match ch {
        0..=2 => 1.0,  // L, R, C
        3 => 0.0,      // LFE excluded per BS.1770-4
        4 | 5 => 1.41, // Ls, Rs (+1.5 dB)
        _ => 1.0,
    }
}

/// Computes integrated EBU R128 loudness and sample peak over interleaved `f32` PCM.
pub fn analyze_pcm_loudness(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> LoudnessTrackStats {
    let ch_count = (channels as usize).clamp(1, MAX_CHANNELS);
    let (s1_coeffs, s2_coeffs) = k_weight_stages(sample_rate);
    let mut s1_state = [BiquadState::default(); MAX_CHANNELS];
    let mut s2_state = [BiquadState::default(); MAX_CHANNELS];

    let hop_frames = (sample_rate.max(8_000) / 10) as usize; // 100 ms sub-blocks
    let mut sub_energies: Vec<f64> = Vec::new();
    let mut accum_energy = 0.0_f64;
    let mut frames_in_hop = 0_usize;
    let mut sample_peak = 0.0_f32;

    for frame in samples.chunks_exact(ch_count) {
        let mut weighted_sq = 0.0_f64;
        for (ch, &raw) in frame.iter().enumerate() {
            sample_peak = sample_peak.max(raw.abs());
            let w = channel_weight(ch, ch_count);
            if w <= 0.0 {
                continue;
            }
            let x = raw as f64;
            let k1 = s1_state[ch].process(x, s1_coeffs);
            let k2 = s2_state[ch].process(k1, s2_coeffs);
            weighted_sq += w * k2 * k2;
        }
        accum_energy += weighted_sq;
        frames_in_hop += 1;

        if frames_in_hop == hop_frames {
            sub_energies.push(accum_energy / hop_frames as f64);
            accum_energy = 0.0;
            frames_in_hop = 0;
        }
    }

    // Include partial trailing audio if track is shorter than 400ms
    if sub_energies.len() < 4 && frames_in_hop > 0 {
        sub_energies.push(accum_energy / frames_in_hop as f64);
    }

    let mut block_energies = Vec::new();
    if sub_energies.len() >= 4 {
        for win in sub_energies.windows(4) {
            block_energies.push(win.iter().sum::<f64>() * 0.25);
        }
    } else if !sub_energies.is_empty() {
        block_energies.push(sub_energies.iter().sum::<f64>() / sub_energies.len() as f64);
    }

    let integrated = integrated_lufs_from_blocks(&block_energies);
    let track_gain_db = ((REPLAYGAIN_REFERENCE_LUFS - integrated).clamp(-24.0, 24.0)) as f32;

    LoudnessTrackStats {
        integrated_lufs: integrated as f32,
        track_gain_db,
        sample_peak: sample_peak.max(1e-6),
        block_energies,
    }
}

fn integrated_lufs_from_blocks(blocks: &[f64]) -> f64 {
    if blocks.is_empty() {
        return ABSOLUTE_GATE_LUFS;
    }

    let mut abs_sum = 0.0_f64;
    let mut abs_count = 0_usize;
    for &e in blocks {
        if e > 0.0 {
            let l = -0.691 + 10.0 * e.log10();
            if l > ABSOLUTE_GATE_LUFS {
                abs_sum += e;
                abs_count += 1;
            }
        }
    }

    if abs_count == 0 {
        return ABSOLUTE_GATE_LUFS;
    }

    let abs_mean = abs_sum / abs_count as f64;
    let rel_threshold = -0.691 + 10.0 * abs_mean.log10() - 10.0;

    let mut rel_sum = 0.0_f64;
    let mut rel_count = 0_usize;
    for &e in blocks {
        if e > 0.0 {
            let l = -0.691 + 10.0 * e.log10();
            if l > rel_threshold {
                rel_sum += e;
                rel_count += 1;
            }
        }
    }

    if rel_count == 0 {
        return -0.691 + 10.0 * abs_mean.log10();
    }

    -0.691 + 10.0 * (rel_sum / rel_count as f64).log10()
}

/// Computes combined EBU R128 Album Gain across all analyzed tracks belonging to an album.
pub fn compute_album_gain_db(tracks: &[LoudnessTrackStats]) -> Option<f32> {
    if tracks.is_empty() {
        return None;
    }
    let total_blocks: usize = tracks.iter().map(|t| t.block_energies.len()).sum();
    if total_blocks == 0 {
        return None;
    }
    let mut combined = Vec::with_capacity(total_blocks);
    for t in tracks {
        combined.extend_from_slice(&t.block_energies);
    }
    let album_lufs = integrated_lufs_from_blocks(&combined);
    Some(((REPLAYGAIN_REFERENCE_LUFS - album_lufs).clamp(-24.0, 24.0)) as f32)
}

/// Decodes an audio file via Symphonia and computes its EBU R128 loudness and sample peak.
pub fn analyze_file_loudness(path: &Path) -> Result<LoudnessTrackStats, AudioError> {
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
    let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else {
        return Err(AudioError::NoAudioTrack);
    };
    let sample_rate = params.sample_rate.unwrap_or(44_100);
    let channels = params
        .channels
        .as_ref()
        .map(|c| c.count() as u16)
        .unwrap_or(2);

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| AudioError::Decode(e.to_string()))?;

    let ch_count = (channels as usize).clamp(1, MAX_CHANNELS);
    let (s1_coeffs, s2_coeffs) = k_weight_stages(sample_rate);
    let mut s1_state = [BiquadState::default(); MAX_CHANNELS];
    let mut s2_state = [BiquadState::default(); MAX_CHANNELS];
    let hop_frames = (sample_rate.max(8_000) / 10) as usize;

    let mut sub_energies: Vec<f64> = Vec::new();
    let mut accum_energy = 0.0_f64;
    let mut frames_in_hop = 0_usize;
    let mut sample_peak = 0.0_f32;
    let mut scratch: Vec<f32> = Vec::with_capacity(16_384);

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

        let pkt_ch = decoded.spec().channels().count().clamp(1, MAX_CHANNELS);
        scratch.clear();
        decoded.copy_to_vec_interleaved::<f32>(&mut scratch);

        for frame in scratch.chunks_exact(pkt_ch) {
            let mut weighted_sq = 0.0_f64;
            for (ch, &raw) in frame.iter().take(ch_count).enumerate() {
                sample_peak = sample_peak.max(raw.abs());
                let w = channel_weight(ch, ch_count);
                if w <= 0.0 {
                    continue;
                }
                let x = raw as f64;
                let k1 = s1_state[ch].process(x, s1_coeffs);
                let k2 = s2_state[ch].process(k1, s2_coeffs);
                weighted_sq += w * k2 * k2;
            }
            accum_energy += weighted_sq;
            frames_in_hop += 1;

            if frames_in_hop == hop_frames {
                sub_energies.push(accum_energy / hop_frames as f64);
                accum_energy = 0.0;
                frames_in_hop = 0;
            }
        }
    }

    if sub_energies.len() < 4 && frames_in_hop > 0 {
        sub_energies.push(accum_energy / frames_in_hop as f64);
    }

    let mut block_energies = Vec::new();
    if sub_energies.len() >= 4 {
        for win in sub_energies.windows(4) {
            block_energies.push(win.iter().sum::<f64>() * 0.25);
        }
    } else if !sub_energies.is_empty() {
        block_energies.push(sub_energies.iter().sum::<f64>() / sub_energies.len() as f64);
    }

    let integrated = integrated_lufs_from_blocks(&block_energies);
    let track_gain_db = ((REPLAYGAIN_REFERENCE_LUFS - integrated).clamp(-24.0, 24.0)) as f32;

    Ok(LoudnessTrackStats {
        integrated_lufs: integrated as f32,
        track_gain_db,
        sample_peak: sample_peak.max(1e-6),
        block_energies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_full_scale_stereo_sine_and_album_gain() {
        let sr = 48_000_u32;
        let frames = sr as usize * 2; // 2 seconds
        let mut pcm = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let s = (2.0 * std::f32::consts::PI * 1000.0 * n as f32 / sr as f32).sin();
            pcm.push(s);
            pcm.push(s);
        }

        let stats = analyze_pcm_loudness(&pcm, sr, 2);
        assert!((stats.sample_peak - 1.0).abs() < 0.01);
        // Full-scale 1kHz stereo sine is ~0.0 LUFS after BS.1770-4 K-weighting -> ~ -18 dB RG
        assert!(
            stats.integrated_lufs > -1.0 && stats.integrated_lufs < 1.0,
            "integrated was {}",
            stats.integrated_lufs
        );
        assert!(
            stats.track_gain_db < -17.0 && stats.track_gain_db > -19.0,
            "gain was {}",
            stats.track_gain_db
        );

        // Second track (-6 dB, inside BS.1770-4 -10 LU relative gate) -> combined album gain
        let quiet_pcm: Vec<f32> = pcm.iter().map(|s| s * 0.5).collect();
        let quiet_stats = analyze_pcm_loudness(&quiet_pcm, sr, 2);
        let album_gain = compute_album_gain_db(&[stats.clone(), quiet_stats]).unwrap();
        assert!(album_gain > stats.track_gain_db && album_gain < 0.0);
    }

    #[test]
    fn silence_returns_finite_clamped_gain() {
        let pcm = vec![0.0_f32; 48_000 * 2];
        let stats = analyze_pcm_loudness(&pcm, 48_000, 2);
        assert!(stats.integrated_lufs.is_finite());
        assert!(stats.track_gain_db.is_finite());
    }
}
