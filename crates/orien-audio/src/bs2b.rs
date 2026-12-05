use crate::dsp::DspStage;
use orien_core::Bs2bConfig;
use std::f64::consts::PI;

/// Bauer stereophonic-to-binaural (BS2B) headphone crossfeed implemented with
/// complementary single-pole f64 IIR filters so correlated mono sums flat at 0.00 dB.
#[derive(Debug, Clone)]
pub struct Bs2bStage {
    enabled: bool,
    cutoff_hz: u32,
    feed_db: f32,
    sample_rate: u32,
    channels: usize,
    a0_lo: f64,
    b1_lo: f64,
    a0_hi: f64,
    a1_hi: f64,
    b1_hi: f64,
    prev_in_l: f64,
    prev_in_r: f64,
    lo_l: f64,
    lo_r: f64,
    hi_l: f64,
    hi_r: f64,
}

impl Default for Bs2bStage {
    fn default() -> Self {
        let mut s = Self {
            enabled: false,
            cutoff_hz: 700,
            feed_db: 4.5,
            sample_rate: 44_100,
            channels: 2,
            a0_lo: 0.0,
            b1_lo: 0.0,
            a0_hi: 1.0,
            a1_hi: 0.0,
            b1_hi: 0.0,
            prev_in_l: 0.0,
            prev_in_r: 0.0,
            lo_l: 0.0,
            lo_r: 0.0,
            hi_l: 0.0,
            hi_r: 0.0,
        };
        s.recompute_coeffs();
        s
    }
}

impl Bs2bStage {
    pub fn from_config(cfg: &Bs2bConfig) -> Self {
        let mut stage = Self::default();
        stage.update_config(cfg);
        stage
    }

    pub fn update_config(&mut self, cfg: &Bs2bConfig) {
        let (cutoff_hz, feed_db) = cfg.effective_params();
        let params_changed = self.cutoff_hz != cutoff_hz || (self.feed_db - feed_db).abs() > 1e-4;
        self.enabled = cfg.enabled;
        self.cutoff_hz = cutoff_hz;
        self.feed_db = feed_db;
        if params_changed {
            self.recompute_coeffs();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled && self.channels >= 2
    }

    fn recompute_coeffs(&mut self) {
        let sr = self.sample_rate.max(8_000) as f64;
        let fc = (self.cutoff_hz as f64).clamp(200.0, 0.45 * sr);
        let feed_db = (self.feed_db as f64).clamp(1.0, 15.0);
        let sep_linear = 10.0_f64.powf(feed_db / 20.0);
        let g_lo = 1.0 / (1.0 + sep_linear);
        let x = (-2.0 * PI * fc / sr).exp();

        self.b1_lo = x;
        self.a0_lo = g_lo * (1.0 - x);
        self.b1_hi = x;
        self.a0_hi = 1.0 - self.a0_lo;
        self.a1_hi = -x;
    }
}

impl DspStage for Bs2bStage {
    fn name(&self) -> &'static str {
        "BS2BCrossfeed"
    }

    fn configure(&mut self, sample_rate: u32, channels: u16) {
        let ch = (channels as usize).max(1);
        if self.sample_rate != sample_rate || self.channels != ch {
            self.sample_rate = sample_rate;
            self.channels = ch;
            self.reset();
            self.recompute_coeffs();
        }
    }

    fn process(&mut self, interleaved_pcm: &mut [f32]) {
        if !self.enabled || self.channels < 2 {
            return;
        }

        for frame in interleaved_pcm.chunks_mut(self.channels) {
            let l = frame[0] as f64;
            let r = frame[1] as f64;

            let lo_l = self.a0_lo * l + self.b1_lo * self.lo_l;
            let lo_r = self.a0_lo * r + self.b1_lo * self.lo_r;

            let hi_l = self.a0_hi * l + self.a1_hi * self.prev_in_l + self.b1_hi * self.hi_l;
            let hi_r = self.a0_hi * r + self.a1_hi * self.prev_in_r + self.b1_hi * self.hi_r;

            self.prev_in_l = l;
            self.prev_in_r = r;
            self.lo_l = lo_l;
            self.lo_r = lo_r;
            self.hi_l = hi_l;
            self.hi_r = hi_r;

            frame[0] = (hi_l + lo_r) as f32;
            frame[1] = (hi_r + lo_l) as f32;
        }
    }

    fn reset(&mut self) {
        self.prev_in_l = 0.0;
        self.prev_in_r = 0.0;
        self.lo_l = 0.0;
        self.lo_r = 0.0;
        self.hi_l = 0.0;
        self.hi_r = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_core::Bs2bPreset;

    #[test]
    fn bypassed_bs2b_is_bit_identical() {
        let mut stage = Bs2bStage::from_config(&Bs2bConfig::default());
        stage.configure(48_000, 2);
        let original = vec![0.4_f32, -0.3, 0.7, 0.1, -0.5, 0.8];
        let mut buf = original.clone();
        stage.process(&mut buf);
        assert_eq!(original, buf);
    }

    #[test]
    fn correlated_mono_remains_flat_across_frequencies() {
        let cfg = Bs2bConfig {
            enabled: true,
            preset: Bs2bPreset::JMeier,
            ..Bs2bConfig::default()
        };
        let mut stage = Bs2bStage::from_config(&cfg);
        stage.configure(48_000, 2);

        let mut original = Vec::with_capacity(4096 * 2);
        for n in 0..4096 {
            let sig = 0.25 * (2.0 * std::f32::consts::PI * 120.0 * n as f32 / 48_000.0).sin()
                + 0.25 * (2.0 * std::f32::consts::PI * 4500.0 * n as f32 / 48_000.0).sin();
            original.push(sig);
            original.push(sig);
        }
        let mut processed = original.clone();
        stage.process(&mut processed);

        let max_err = original
            .iter()
            .zip(processed.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_err < 1e-5, "mono error was {max_err}");
    }

    #[test]
    fn dc_hard_pan_matches_preset_feed_separation() {
        for (preset, expected_db) in [
            (Bs2bPreset::Default, 4.5_f32),
            (Bs2bPreset::CMoy, 6.0_f32),
            (Bs2bPreset::JMeier, 9.5_f32),
        ] {
            let cfg = Bs2bConfig {
                enabled: true,
                preset,
                ..Bs2bConfig::default()
            };
            let mut stage = Bs2bStage::from_config(&cfg);
            stage.configure(48_000, 2);

            let mut buf = Vec::with_capacity(4096 * 2);
            for _ in 0..4096 {
                buf.push(1.0);
                buf.push(0.0);
            }
            stage.process(&mut buf);

            let out_l = buf[buf.len() - 2];
            let out_r = buf[buf.len() - 1];
            assert!(out_l > 0.0 && out_r > 0.0);
            let measured_db = 20.0 * (out_l / out_r).log10();
            assert!(
                (measured_db - expected_db).abs() < 0.05,
                "preset {preset:?} measured {measured_db} dB vs {expected_db} dB"
            );
            assert!((out_l + out_r - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn high_frequency_hard_pan_preserves_stereo_separation() {
        let cfg = Bs2bConfig {
            enabled: true,
            preset: Bs2bPreset::Default,
            ..Bs2bConfig::default()
        };
        let mut stage = Bs2bStage::from_config(&cfg);
        stage.configure(48_000, 2);

        let frames = 2048_usize;
        let mut buf = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let l = (2.0 * std::f32::consts::PI * 10_000.0 * n as f32 / 48_000.0).sin() * 0.5;
            buf.push(l);
            buf.push(0.0);
        }
        stage.process(&mut buf);

        let mut energy_l = 0.0_f32;
        let mut energy_r = 0.0_f32;
        for frame in buf[frames..].as_chunks::<2>().0 {
            energy_l += frame[0] * frame[0];
            energy_r += frame[1] * frame[1];
        }
        let sep_db = 10.0 * (energy_l / energy_r.max(1e-12)).log10();
        assert!(sep_db > 18.0, "HF separation was only {sep_db} dB");
    }
}
