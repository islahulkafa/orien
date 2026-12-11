use crate::AudioError;
use crate::decoder::SymphoniaDecoder;
use crate::resampler::ResamplerPipeline;
use orien_core::{ConvolverConfig, LocalFileSource, ResamplerProfile};
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const CONVOLVER_BLOCK_SIZE: usize = 1024;
const FFT_SIZE: usize = CONVOLVER_BLOCK_SIZE * 2;
const SPECTRUM_BINS: usize = FFT_SIZE / 2 + 1;
const MAX_IR_SECONDS: f32 = 10.0;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConvolverMetadata {
    pub loaded_path: Option<PathBuf>,
    pub channels: u16,
    pub source_sample_rate: u32,
    pub target_sample_rate: u32,
    pub taps: usize,
    pub resampled: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RawImpulseResponse {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChannelMode {
    Mono,
    Stereo,
    TrueStereo,
}

pub fn load_ir_file(path: &Path) -> Result<RawImpulseResponse, AudioError> {
    if !path.exists() {
        return Err(AudioError::Decode(format!(
            "Impulse response file not found: {}",
            path.display()
        )));
    }

    let source: Arc<dyn orien_core::MediaSource> = Arc::new(LocalFileSource);
    let uri = path.to_string_lossy();
    let mut decoder = SymphoniaDecoder::open(&uri, &source)?;
    let info = decoder.info().clone();
    let ch_count = info.channels as usize;
    if !matches!(ch_count, 1 | 2 | 4) {
        return Err(AudioError::Decode(format!(
            "Unsupported IR channel count ({ch_count}); expected 1 (Mono), 2 (Stereo), or 4 (True Stereo)"
        )));
    }

    let sample_rate = info.sample_rate.max(8_000);
    let max_frames = (sample_rate as f32 * MAX_IR_SECONDS).ceil() as usize;
    let mut channels = vec![Vec::new(); ch_count];
    let mut packet = Vec::with_capacity(4096 * ch_count);
    let mut total_frames = 0usize;

    while decoder.next_pcm_packet(&mut packet)? {
        let frames_in_packet = packet.len() / ch_count;
        let take_frames = frames_in_packet.min(max_frames.saturating_sub(total_frames));
        for frame in packet.chunks_exact(ch_count).take(take_frames) {
            for (ch_idx, &sample) in frame.iter().enumerate() {
                channels[ch_idx].push(sample);
            }
        }
        total_frames += take_frames;
        if total_frames >= max_frames {
            break;
        }
    }

    if total_frames == 0 {
        return Err(AudioError::Decode(
            "Impulse response file contains no audio samples".to_string(),
        ));
    }

    Ok(RawImpulseResponse {
        sample_rate,
        channels,
    })
}

pub fn prepare_ir_channels(
    raw: &RawImpulseResponse,
    target_sample_rate: u32,
    auto_normalize: bool,
) -> Result<(Vec<Vec<f32>>, bool), AudioError> {
    let ch_count = raw.channels.len();
    if !matches!(ch_count, 1 | 2 | 4) {
        return Err(AudioError::Decode(format!(
            "Unsupported IR channel count ({ch_count})"
        )));
    }

    let (mut channels, resampled) = if raw.sample_rate != target_sample_rate {
        let frames = raw.channels[0].len();
        let mut interleaved = Vec::with_capacity(frames * ch_count);
        for i in 0..frames {
            for ch in &raw.channels {
                interleaved.push(ch[i]);
            }
        }
        // Pad trailing silence so the windowed FFT resampler flushes the full IR tail.
        let pad_frames = 4096usize;
        interleaved.resize((frames + pad_frames) * ch_count, 0.0);

        let mut resampler = ResamplerPipeline::new_with_profile(
            raw.sample_rate as usize,
            target_sample_rate as usize,
            ch_count,
            ResamplerProfile::Balanced,
        )?;
        let mut resampled_interleaved = Vec::new();
        resampler.process_interleaved(&interleaved, &mut resampled_interleaved)?;

        let ratio = raw.sample_rate as f32 / target_sample_rate.max(1) as f32;
        let expected_frames = ((frames as f64 * target_sample_rate as f64)
            / raw.sample_rate.max(1) as f64)
            .ceil() as usize;
        let available_frames = resampled_interleaved.len() / ch_count;
        let keep_frames = available_frames.min(expected_frames.saturating_add(256));

        let mut out_channels = vec![Vec::with_capacity(keep_frames); ch_count];
        for frame in resampled_interleaved
            .chunks_exact(ch_count)
            .take(keep_frames)
        {
            for (ch_idx, &s) in frame.iter().enumerate() {
                out_channels[ch_idx].push(s * ratio);
            }
        }
        // Trim negligible trailing zeros introduced by resampler padding.
        while out_channels[0].len() > 1
            && out_channels
                .iter()
                .all(|ch| ch.last().is_some_and(|v| v.abs() < 1e-7))
        {
            for ch in &mut out_channels {
                ch.pop();
            }
        }
        (out_channels, true)
    } else {
        (raw.channels.clone(), false)
    };

    if auto_normalize {
        normalize_ir_energy(&mut channels);
    }

    Ok((channels, resampled))
}

fn normalize_ir_energy(channels: &mut [Vec<f32>]) {
    let norm = match channels.len() {
        1 => channels[0]
            .iter()
            .map(|&s| (s as f64) * (s as f64))
            .sum::<f64>()
            .sqrt(),
        2 => {
            let e0 = channels[0]
                .iter()
                .map(|&s| (s as f64) * (s as f64))
                .sum::<f64>();
            let e1 = channels[1]
                .iter()
                .map(|&s| (s as f64) * (s as f64))
                .sum::<f64>();
            e0.max(e1).sqrt()
        }
        4 => {
            // True Stereo [LL, LR, RL, RR]: L_out = L*LL + R*RL, R_out = L*LR + R*RR
            let e_ll: f64 = channels[0].iter().map(|&s| (s as f64) * (s as f64)).sum();
            let e_lr: f64 = channels[1].iter().map(|&s| (s as f64) * (s as f64)).sum();
            let e_rl: f64 = channels[2].iter().map(|&s| (s as f64) * (s as f64)).sum();
            let e_rr: f64 = channels[3].iter().map(|&s| (s as f64) * (s as f64)).sum();
            (e_ll + e_rl).max(e_lr + e_rr).sqrt()
        }
        _ => 0.0,
    };

    if norm > 1e-6 {
        let inv = (1.0 / norm) as f32;
        for ch in channels.iter_mut() {
            for s in ch.iter_mut() {
                *s *= inv;
            }
        }
    }
}

pub struct ConvolverStage {
    sample_rate: u32,
    stream_channels: u16,
    config: ConvolverConfig,
    metadata: ConvolverMetadata,
    mode: ChannelMode,
    partitions: usize,
    // [ir_ch][partition][bin]
    ir_spectra: Vec<Vec<Vec<Complex<f32>>>>,
    // [input_ch][fdl_slot][bin]
    fdl: [Vec<Vec<Complex<f32>>>; 2],
    fdl_head: usize,
    // Overlap-save input buffers (length FFT_SIZE = 2 * BLOCK_SIZE)
    in_overlap: [Vec<f32>; 2],
    // Block-level buffering for phase-aligned dry/wet mix
    in_block: [Vec<f32>; 2],
    dry_prev: [Vec<f32>; 2],
    wet_prev: [Vec<f32>; 2],
    block_pos: usize,
    // Preallocated FFT plans & scratch
    fft_fwd: Arc<dyn RealToComplex<f32>>,
    fft_inv: Arc<dyn ComplexToReal<f32>>,
    fft_time_buf: Vec<f32>,
    accum_l: Vec<Complex<f32>>,
    accum_r: Vec<Complex<f32>>,
    fwd_scratch: Vec<Complex<f32>>,
    inv_scratch: Vec<Complex<f32>>,
}

impl Default for ConvolverStage {
    fn default() -> Self {
        Self::new(44_100, 2)
    }
}

impl ConvolverStage {
    pub fn new(sample_rate: u32, stream_channels: u16) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft_fwd = planner.plan_fft_forward(FFT_SIZE);
        let fft_inv = planner.plan_fft_inverse(FFT_SIZE);
        let fwd_scratch = fft_fwd.make_scratch_vec();
        let inv_scratch = fft_inv.make_scratch_vec();

        Self {
            sample_rate: sample_rate.max(8_000),
            stream_channels: stream_channels.max(1),
            config: ConvolverConfig::default(),
            metadata: ConvolverMetadata::default(),
            mode: ChannelMode::Mono,
            partitions: 0,
            ir_spectra: Vec::new(),
            fdl: [Vec::new(), Vec::new()],
            fdl_head: 0,
            in_overlap: [vec![0.0; FFT_SIZE], vec![0.0; FFT_SIZE]],
            in_block: [
                vec![0.0; CONVOLVER_BLOCK_SIZE],
                vec![0.0; CONVOLVER_BLOCK_SIZE],
            ],
            dry_prev: [
                vec![0.0; CONVOLVER_BLOCK_SIZE],
                vec![0.0; CONVOLVER_BLOCK_SIZE],
            ],
            wet_prev: [
                vec![0.0; CONVOLVER_BLOCK_SIZE],
                vec![0.0; CONVOLVER_BLOCK_SIZE],
            ],
            block_pos: 0,
            fft_fwd,
            fft_inv,
            fft_time_buf: vec![0.0; FFT_SIZE],
            accum_l: vec![Complex::new(0.0, 0.0); SPECTRUM_BINS],
            accum_r: vec![Complex::new(0.0, 0.0); SPECTRUM_BINS],
            fwd_scratch,
            inv_scratch,
        }
    }

    pub fn metadata(&self) -> &ConvolverMetadata {
        &self.metadata
    }

    pub fn is_ready(&self) -> bool {
        self.config.is_active() && self.partitions > 0 && self.metadata.error.is_none()
    }

    pub fn configure(&mut self, sample_rate: u32, stream_channels: u16) {
        let sr = sample_rate.max(8_000);
        let ch = stream_channels.max(1);
        let sr_changed = self.sample_rate != sr;
        self.sample_rate = sr;
        self.stream_channels = ch;
        if sr_changed {
            if self.config.ir_path.is_some() {
                self.reload_ir_from_config();
            } else {
                self.reset();
            }
        }
    }

    pub fn set_config(&mut self, config: &ConvolverConfig) {
        let path_changed = self.config.ir_path != config.ir_path;
        let norm_changed = self.config.auto_normalize != config.auto_normalize;
        let was_enabled = self.config.enabled;
        self.config = config.clone();

        if self.config.ir_path.is_none() {
            self.clear_ir();
            return;
        }

        if path_changed || norm_changed || (self.config.enabled && self.partitions == 0) {
            self.reload_ir_from_config();
        } else if !was_enabled && self.config.enabled {
            self.reset();
        }
    }

    pub fn load_raw_impulse(&mut self, raw: &RawImpulseResponse, path: Option<PathBuf>) {
        let source_sr = raw.sample_rate;
        let ir_channels = raw.channels.len() as u16;
        match prepare_ir_channels(raw, self.sample_rate, self.config.auto_normalize) {
            Ok((channels, resampled)) => {
                self.install_ir_channels(&channels);
                self.metadata = ConvolverMetadata {
                    loaded_path: path,
                    channels: ir_channels,
                    source_sample_rate: source_sr,
                    target_sample_rate: self.sample_rate,
                    taps: channels[0].len(),
                    resampled,
                    error: None,
                };
            }
            Err(err) => {
                self.clear_partitions();
                self.metadata = ConvolverMetadata {
                    loaded_path: path,
                    channels: ir_channels,
                    source_sample_rate: source_sr,
                    target_sample_rate: self.sample_rate,
                    taps: 0,
                    resampled: false,
                    error: Some(err.to_string()),
                };
            }
        }
    }

    pub fn reset(&mut self) {
        self.fdl_head = 0;
        self.block_pos = 0;
        for ch in 0..2 {
            self.in_overlap[ch].fill(0.0);
            self.in_block[ch].fill(0.0);
            self.dry_prev[ch].fill(0.0);
            self.wet_prev[ch].fill(0.0);
            for slot in &mut self.fdl[ch] {
                slot.fill(Complex::new(0.0, 0.0));
            }
        }
    }

    fn clear_ir(&mut self) {
        self.clear_partitions();
        self.metadata = ConvolverMetadata::default();
    }

    fn clear_partitions(&mut self) {
        self.partitions = 0;
        self.ir_spectra.clear();
        self.fdl[0].clear();
        self.fdl[1].clear();
        self.reset();
    }

    fn reload_ir_from_config(&mut self) {
        let Some(path) = self.config.ir_path.clone() else {
            self.clear_ir();
            return;
        };

        match load_ir_file(&path) {
            Ok(raw) => self.load_raw_impulse(&raw, Some(path)),
            Err(err) => {
                self.clear_partitions();
                self.metadata = ConvolverMetadata {
                    loaded_path: Some(path),
                    channels: 0,
                    source_sample_rate: 0,
                    target_sample_rate: self.sample_rate,
                    taps: 0,
                    resampled: false,
                    error: Some(err.to_string()),
                };
            }
        }
    }

    fn install_ir_channels(&mut self, channels: &[Vec<f32>]) {
        self.mode = match channels.len() {
            1 => ChannelMode::Mono,
            2 => ChannelMode::Stereo,
            4 => ChannelMode::TrueStereo,
            _ => {
                self.clear_partitions();
                return;
            }
        };

        let taps = channels.iter().map(Vec::len).max().unwrap_or(0);
        if taps == 0 {
            self.clear_partitions();
            return;
        }

        let num_partitions = taps.div_ceil(CONVOLVER_BLOCK_SIZE);
        let inv_fft_len = 1.0 / (FFT_SIZE as f32);
        let mut ir_spectra = Vec::with_capacity(channels.len());

        for ch in channels {
            let mut ch_parts = Vec::with_capacity(num_partitions);
            for p in 0..num_partitions {
                self.fft_time_buf.fill(0.0);
                let start = p * CONVOLVER_BLOCK_SIZE;
                if start < ch.len() {
                    let end = (start + CONVOLVER_BLOCK_SIZE).min(ch.len());
                    for (dst, &src) in self.fft_time_buf[..end - start]
                        .iter_mut()
                        .zip(&ch[start..end])
                    {
                        *dst = src * inv_fft_len;
                    }
                }
                let mut spec = vec![Complex::new(0.0, 0.0); SPECTRUM_BINS];
                let _ = self.fft_fwd.process_with_scratch(
                    &mut self.fft_time_buf,
                    &mut spec,
                    &mut self.fwd_scratch,
                );
                ch_parts.push(spec);
            }
            ir_spectra.push(ch_parts);
        }

        self.partitions = num_partitions;
        self.ir_spectra = ir_spectra;
        for fdl_ch in &mut self.fdl {
            *fdl_ch = vec![vec![Complex::new(0.0, 0.0); SPECTRUM_BINS]; num_partitions];
        }
        self.reset();
    }

    pub fn process(&mut self, interleaved: &mut [f32]) {
        if !self.is_ready() || interleaved.is_empty() {
            return;
        }

        let ch_count = self.stream_channels as usize;
        if !matches!(ch_count, 1 | 2) {
            return;
        }

        let wet = self.config.wet_mix.clamp(0.0, 1.0);
        let dry = 1.0 - wet;
        let wet_gain = 10.0_f32.powf(self.config.gain_db.clamp(-18.0, 18.0) / 20.0) * wet;

        for frame in interleaved.chunks_exact_mut(ch_count) {
            let in_l = frame[0];
            let in_r = if ch_count == 2 { frame[1] } else { frame[0] };

            let pos = self.block_pos;
            self.in_block[0][pos] = in_l;
            self.in_block[1][pos] = in_r;

            let out_l = self.dry_prev[0][pos] * dry + self.wet_prev[0][pos] * wet_gain;
            let out_r = self.dry_prev[1][pos] * dry + self.wet_prev[1][pos] * wet_gain;

            frame[0] = out_l;
            if ch_count == 2 {
                frame[1] = out_r;
            }

            self.block_pos += 1;
            if self.block_pos == CONVOLVER_BLOCK_SIZE {
                self.process_full_block();
                self.block_pos = 0;
            }
        }
    }

    fn process_full_block(&mut self) {
        let p_count = self.partitions;
        if p_count == 0 {
            return;
        }

        // Shift overlap buffers and compute forward FFT of current 2B window for L & R.
        for ch in 0..2 {
            self.in_overlap[ch].copy_within(CONVOLVER_BLOCK_SIZE..FFT_SIZE, 0);
            self.in_overlap[ch][CONVOLVER_BLOCK_SIZE..FFT_SIZE].copy_from_slice(&self.in_block[ch]);
            self.fft_time_buf.copy_from_slice(&self.in_overlap[ch]);
            let _ = self.fft_fwd.process_with_scratch(
                &mut self.fft_time_buf,
                &mut self.fdl[ch][self.fdl_head],
                &mut self.fwd_scratch,
            );
            self.dry_prev[ch].copy_from_slice(&self.in_block[ch]);
        }

        self.accum_l.fill(Complex::new(0.0, 0.0));
        self.accum_r.fill(Complex::new(0.0, 0.0));

        match self.mode {
            ChannelMode::Mono => {
                for p in 0..p_count {
                    let slot = (self.fdl_head + p_count - p) % p_count;
                    let h = &self.ir_spectra[0][p];
                    let x_l = &self.fdl[0][slot];
                    let x_r = &self.fdl[1][slot];
                    for k in 0..SPECTRUM_BINS {
                        self.accum_l[k] += x_l[k] * h[k];
                        self.accum_r[k] += x_r[k] * h[k];
                    }
                }
            }
            ChannelMode::Stereo => {
                for p in 0..p_count {
                    let slot = (self.fdl_head + p_count - p) % p_count;
                    let h_l = &self.ir_spectra[0][p];
                    let h_r = &self.ir_spectra[1][p];
                    let x_l = &self.fdl[0][slot];
                    let x_r = &self.fdl[1][slot];
                    for k in 0..SPECTRUM_BINS {
                        self.accum_l[k] += x_l[k] * h_l[k];
                        self.accum_r[k] += x_r[k] * h_r[k];
                    }
                }
            }
            ChannelMode::TrueStereo => {
                // [LL, LR, RL, RR] -> Y_L = X_L*LL + X_R*RL, Y_R = X_L*LR + X_R*RR
                for p in 0..p_count {
                    let slot = (self.fdl_head + p_count - p) % p_count;
                    let h_ll = &self.ir_spectra[0][p];
                    let h_lr = &self.ir_spectra[1][p];
                    let h_rl = &self.ir_spectra[2][p];
                    let h_rr = &self.ir_spectra[3][p];
                    let x_l = &self.fdl[0][slot];
                    let x_r = &self.fdl[1][slot];
                    for k in 0..SPECTRUM_BINS {
                        self.accum_l[k] += x_l[k] * h_ll[k] + x_r[k] * h_rl[k];
                        self.accum_r[k] += x_l[k] * h_lr[k] + x_r[k] * h_rr[k];
                    }
                }
            }
        }

        // realfft inverse clobbers its frequency input; accum_l/accum_r are re-zeroed next block.
        let _ = self.fft_inv.process_with_scratch(
            &mut self.accum_l,
            &mut self.fft_time_buf,
            &mut self.inv_scratch,
        );
        self.wet_prev[0].copy_from_slice(&self.fft_time_buf[CONVOLVER_BLOCK_SIZE..FFT_SIZE]);

        let _ = self.fft_inv.process_with_scratch(
            &mut self.accum_r,
            &mut self.fft_time_buf,
            &mut self.inv_scratch,
        );
        self.wet_prev[1].copy_from_slice(&self.fft_time_buf[CONVOLVER_BLOCK_SIZE..FFT_SIZE]);

        self.fdl_head = (self.fdl_head + 1) % p_count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_stage_with_ir(channels: Vec<Vec<f32>>, sample_rate: u32) -> ConvolverStage {
        let mut stage = ConvolverStage::new(sample_rate, 2);
        let cfg = ConvolverConfig {
            enabled: true,
            ir_path: Some(PathBuf::from("synthetic.wav")),
            ir_name: Some("Synthetic".to_string()),
            auto_normalize: false,
            gain_db: 0.0,
            wet_mix: 1.0,
        };
        stage.config = cfg;
        stage.load_raw_impulse(
            &RawImpulseResponse {
                sample_rate,
                channels,
            },
            Some(PathBuf::from("synthetic.wav")),
        );
        stage
    }

    #[test]
    fn unit_impulse_is_exact_after_block_alignment() {
        for ch_count in [1usize, 2usize] {
            let mut ir = vec![vec![0.0_f32; 64]; ch_count];
            for ch in &mut ir {
                ch[0] = 1.0;
            }
            let mut stage = make_stage_with_ir(ir, 44_100);
            assert!(stage.is_ready());

            let total_frames = CONVOLVER_BLOCK_SIZE * 4;
            let mut input = Vec::with_capacity(total_frames * 2);
            for i in 0..total_frames {
                input.push(((i as f32) * 0.017).sin() * 0.5);
                input.push(((i as f32) * 0.031).cos() * 0.4);
            }
            let mut output = input.clone();
            // Process in irregular chunks to exercise arbitrary frame boundaries.
            stage.process(&mut output[..333 * 2]);
            stage.process(&mut output[333 * 2..1500 * 2]);
            stage.process(&mut output[1500 * 2..]);

            for i in CONVOLVER_BLOCK_SIZE..total_frames {
                let in_idx = (i - CONVOLVER_BLOCK_SIZE) * 2;
                let out_idx = i * 2;
                assert!(
                    (output[out_idx] - input[in_idx]).abs() < 1e-5,
                    "L mismatch at frame {i}: {} vs {}",
                    output[out_idx],
                    input[in_idx]
                );
                assert!(
                    (output[out_idx + 1] - input[in_idx + 1]).abs() < 1e-5,
                    "R mismatch at frame {i}: {} vs {}",
                    output[out_idx + 1],
                    input[in_idx + 1]
                );
            }
        }
    }

    #[test]
    fn multi_partition_delay_impulse_shifts_signal_accurately() {
        let delay = CONVOLVER_BLOCK_SIZE + 137;
        let mut ir = vec![0.0_f32; delay + 16];
        ir[delay] = 1.0;
        let mut stage = make_stage_with_ir(vec![ir], 48_000);

        let total_frames = CONVOLVER_BLOCK_SIZE * 5;
        let mut input = vec![0.0_f32; total_frames * 2];
        for i in 0..total_frames {
            input[i * 2] = ((i as f32) * 0.023).sin() * 0.6;
            input[i * 2 + 1] = ((i as f32) * 0.041).cos() * 0.3;
        }
        let mut output = input.clone();
        for chunk in output.chunks_mut(700 * 2) {
            stage.process(chunk);
        }

        let total_latency = CONVOLVER_BLOCK_SIZE + delay;
        for i in total_latency..total_frames {
            let in_idx = (i - total_latency) * 2;
            let out_idx = i * 2;
            assert!(
                (output[out_idx] - input[in_idx]).abs() < 1e-5,
                "delay mismatch at frame {i}"
            );
            assert!(
                (output[out_idx + 1] - input[in_idx + 1]).abs() < 1e-5,
                "delay R mismatch at frame {i}"
            );
        }
    }

    #[test]
    fn true_stereo_routes_cross_channels_correctly() {
        // [LL, LR, RL, RR]: zero direct, pure cross-feed LR=0.5, RL=0.25
        let ll = vec![0.0_f32; 8];
        let mut lr = vec![0.0_f32; 8];
        let mut rl = vec![0.0_f32; 8];
        let rr = vec![0.0_f32; 8];
        lr[0] = 0.5;
        rl[0] = 0.25;

        let mut stage = make_stage_with_ir(vec![ll, lr, rl, rr], 44_100);
        let frames = CONVOLVER_BLOCK_SIZE * 2;
        let mut buf = vec![0.0_f32; frames * 2];
        for i in 0..frames {
            buf[i * 2] = 0.8;
            buf[i * 2 + 1] = 0.4;
        }
        stage.process(&mut buf);

        let sample_idx = CONVOLVER_BLOCK_SIZE + 10;
        // L_out = L*0 + R*0.25 = 0.1; R_out = L*0.5 + R*0 = 0.4
        assert!((buf[sample_idx * 2] - 0.1).abs() < 1e-5);
        assert!((buf[sample_idx * 2 + 1] - 0.4).abs() < 1e-5);
    }

    #[test]
    fn wet_dry_mix_and_auto_normalize_behave_correctly() {
        let mut stage = make_stage_with_ir(vec![vec![4.0, 0.0, 0.0, 0.0]], 44_100);
        stage.config.wet_mix = 0.0;
        let frames = CONVOLVER_BLOCK_SIZE * 2;
        let mut buf = vec![0.0_f32; frames * 2];
        for i in 0..frames {
            buf[i * 2] = 0.35;
            buf[i * 2 + 1] = -0.25;
        }
        stage.process(&mut buf);
        let check = CONVOLVER_BLOCK_SIZE + 5;
        assert!((buf[check * 2] - 0.35).abs() < 1e-5);
        assert!((buf[check * 2 + 1] + 0.25).abs() < 1e-5);

        let mut hot = vec![vec![3.0_f32, 4.0_f32]];
        normalize_ir_energy(&mut hot);
        let energy: f32 = hot[0].iter().map(|s| s * s).sum();
        assert!((energy - 1.0).abs() < 1e-5);
    }

    #[test]
    fn offline_wav_load_and_resample_preserves_unity_gain() {
        let dir = std::env::temp_dir().join(format!("orien_conv_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("ir_48k.wav");

        // Write minimal 48 kHz 16-bit mono WAV containing a unit impulse at sample 32.
        let num_samples = 1024u32;
        let sample_rate = 48_000u32;
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let sample: i16 = if i == 32 { i16::MAX } else { 0 };
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&wav_path, &wav).unwrap();

        let raw = load_ir_file(&wav_path).unwrap();
        assert_eq!(raw.sample_rate, 48_000);
        assert_eq!(raw.channels.len(), 1);
        assert_eq!(raw.channels[0].len(), num_samples as usize);

        let (resampled, did_resample) = prepare_ir_channels(&raw, 44_100, false).unwrap();
        assert!(did_resample);
        let dc_sum: f32 = resampled[0].iter().sum();
        assert!(
            (dc_sum - 1.0).abs() < 0.02,
            "expected DC unity gain after resampling, got {dc_sum}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
