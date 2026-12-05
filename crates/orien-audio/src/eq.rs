use crate::dsp::DspStage;
use orien_core::{EQ_BAND_COUNT, EQ_BAND_FREQUENCIES, EqConfig};
use std::f64::consts::PI;

const MAX_EQ_CHANNELS: usize = 8;
const PEAKING_Q: f64 = std::f64::consts::SQRT_2;

#[derive(Debug, Clone, Copy, Default)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    active: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

/// 10-band ISO Graphic Equalizer implemented as cascaded f64 Transposed Direct Form II biquads.
pub struct GraphicEqStage {
    enabled: bool,
    preamp_db: f32,
    preamp_linear: f32,
    bands_db: [f32; EQ_BAND_COUNT],
    sample_rate: u32,
    channels: usize,
    coeffs: [BiquadCoeffs; EQ_BAND_COUNT],
    states: [[BiquadState; MAX_EQ_CHANNELS]; EQ_BAND_COUNT],
}

impl Default for GraphicEqStage {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            preamp_linear: 1.0,
            bands_db: [0.0; EQ_BAND_COUNT],
            sample_rate: 44_100,
            channels: 2,
            coeffs: [BiquadCoeffs::default(); EQ_BAND_COUNT],
            states: [[BiquadState::default(); MAX_EQ_CHANNELS]; EQ_BAND_COUNT],
        }
    }
}

impl GraphicEqStage {
    pub fn from_config(cfg: &EqConfig) -> Self {
        let mut stage = Self::default();
        stage.update_config(cfg);
        stage
    }

    pub fn update_config(&mut self, cfg: &EqConfig) {
        self.enabled = cfg.enabled;
        self.preamp_db = cfg.preamp_db.clamp(-12.0, 12.0);
        self.preamp_linear = 10.0_f32.powf(self.preamp_db / 20.0);
        self.bands_db = cfg.bands_db;
        self.recompute_coeffs();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn recompute_coeffs(&mut self) {
        let sr = self.sample_rate.max(1) as f64;
        for (idx, &freq) in EQ_BAND_FREQUENCIES.iter().enumerate() {
            let gain_db = self.bands_db[idx].clamp(-12.0, 12.0) as f64;
            let f0 = freq as f64;
            if gain_db.abs() < 0.01 || f0 >= 0.45 * sr {
                self.coeffs[idx] = BiquadCoeffs::default();
                continue;
            }

            let a = 10.0_f64.powf(gain_db / 40.0);
            let w0 = 2.0 * PI * f0 / sr;
            let sin_w0 = w0.sin();
            let cos_w0 = w0.cos();
            let alpha = sin_w0 / (2.0 * PEAKING_Q);

            let b0 = 1.0 + alpha * a;
            let b1 = -2.0 * cos_w0;
            let b2 = 1.0 - alpha * a;
            let a0 = 1.0 + alpha / a;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha / a;

            self.coeffs[idx] = BiquadCoeffs {
                b0: b0 / a0,
                b1: b1 / a0,
                b2: b2 / a0,
                a1: a1 / a0,
                a2: a2 / a0,
                active: true,
            };
        }
    }
}

impl DspStage for GraphicEqStage {
    fn name(&self) -> &'static str {
        "GraphicEQ"
    }

    fn configure(&mut self, sample_rate: u32, channels: u16) {
        let ch = (channels as usize).clamp(1, MAX_EQ_CHANNELS);
        if self.sample_rate != sample_rate || self.channels != ch {
            self.sample_rate = sample_rate;
            self.channels = ch;
            self.reset();
            self.recompute_coeffs();
        }
    }

    fn process(&mut self, interleaved_pcm: &mut [f32]) {
        if !self.enabled || self.channels == 0 {
            return;
        }

        let apply_preamp = (self.preamp_linear - 1.0).abs() > 1e-6;
        let ch_count = self.channels.min(MAX_EQ_CHANNELS);

        for frame in interleaved_pcm.chunks_mut(self.channels) {
            for (ch, sample) in frame.iter_mut().take(ch_count).enumerate() {
                let mut x = if apply_preamp {
                    (*sample * self.preamp_linear) as f64
                } else {
                    *sample as f64
                };

                for band in 0..EQ_BAND_COUNT {
                    let c = self.coeffs[band];
                    if !c.active {
                        continue;
                    }
                    let st = &mut self.states[band][ch];
                    let y = c.b0 * x + st.z1;
                    st.z1 = c.b1 * x - c.a1 * y + st.z2;
                    st.z2 = c.b2 * x - c.a2 * y;
                    x = y;
                }

                *sample = x as f32;
            }
        }
    }

    fn reset(&mut self) {
        self.states = [[BiquadState::default(); MAX_EQ_CHANNELS]; EQ_BAND_COUNT];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len().max(1) as f32).sqrt()
    }

    fn sine_stereo(freq: f32, sample_rate: u32, frames: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let v =
                (2.0 * std::f32::consts::PI * freq * n as f32 / sample_rate as f32).sin() * 0.25;
            out.push(v);
            out.push(v);
        }
        out
    }

    #[test]
    fn flat_eq_is_transparent() {
        let cfg = EqConfig {
            enabled: true,
            ..EqConfig::default()
        };
        let mut eq = GraphicEqStage::from_config(&cfg);
        eq.configure(48_000, 2);

        let original = sine_stereo(1000.0, 48_000, 2048);
        let mut processed = original.clone();
        eq.process(&mut processed);

        let max_err = original
            .iter()
            .zip(processed.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_err < 1e-6);
    }

    #[test]
    fn bypassed_eq_does_not_modify_samples() {
        let mut bands = [0.0; EQ_BAND_COUNT];
        bands[5] = 9.0;
        let cfg = EqConfig {
            enabled: false,
            preamp_db: 6.0,
            bands_db: bands,
            ..EqConfig::default()
        };
        let mut eq = GraphicEqStage::from_config(&cfg);
        eq.configure(48_000, 2);

        let original = sine_stereo(1000.0, 48_000, 1024);
        let mut processed = original.clone();
        eq.process(&mut processed);
        assert_eq!(original, processed);
    }

    #[test]
    fn boosts_target_band_selectively() {
        let mut bands = [0.0; EQ_BAND_COUNT];
        bands[5] = 6.0; // 1 kHz +6 dB (~2.0x)
        let cfg = EqConfig {
            enabled: true,
            preamp_db: 0.0,
            bands_db: bands,
            ..EqConfig::default()
        };
        let mut eq = GraphicEqStage::from_config(&cfg);
        eq.configure(48_000, 2);

        let sig_1k = sine_stereo(1000.0, 48_000, 4096);
        let mut out_1k = sig_1k.clone();
        eq.process(&mut out_1k);
        let gain_1k = rms(&out_1k[2048..]) / rms(&sig_1k[2048..]);
        assert!(gain_1k > 1.85 && gain_1k < 2.15, "1kHz gain was {gain_1k}");

        eq.reset();
        let sig_62 = sine_stereo(62.5, 48_000, 4096);
        let mut out_62 = sig_62.clone();
        eq.process(&mut out_62);
        let gain_62 = rms(&out_62[2048..]) / rms(&sig_62[2048..]);
        assert!((gain_62 - 1.0).abs() < 0.05, "62.5Hz gain was {gain_62}");
    }

    #[test]
    fn nyquist_guard_prevents_instability_at_low_sample_rate() {
        let cfg = EqConfig {
            enabled: true,
            preamp_db: 0.0,
            bands_db: [12.0; EQ_BAND_COUNT],
            ..EqConfig::default()
        };
        let mut eq = GraphicEqStage::from_config(&cfg);
        eq.configure(22_050, 2);

        let mut buf = sine_stereo(440.0, 22_050, 1024);
        eq.process(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite()));
    }
}
