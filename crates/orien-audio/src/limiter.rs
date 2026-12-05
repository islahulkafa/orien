use crate::dsp::DspStage;

const THRESHOLD_LINEAR: f32 = 0.944_060_86; // -0.5 dBFS
const CEILING_LINEAR: f32 = 0.998_849_4; // -0.01 dBFS

/// Transparent stereo/multichannel-linked soft-knee limiter preventing digital clipping
/// when EQ boosts or hot masters push peaks above -0.5 dBFS.
pub struct SoftLimiterStage {
    sample_rate: u32,
    channels: usize,
    envelope: f32,
    attack_coeff: f32,
    release_coeff: f32,
    gain_reduction_db: f32,
    engaged: bool,
}

impl Default for SoftLimiterStage {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 44_100,
            channels: 2,
            envelope: 0.0,
            attack_coeff: 0.0,
            release_coeff: 0.0,
            gain_reduction_db: 0.0,
            engaged: false,
        };
        s.recompute_coeffs();
        s
    }
}

impl SoftLimiterStage {
    fn recompute_coeffs(&mut self) {
        let sr = self.sample_rate.max(1) as f32;
        self.attack_coeff = 1.0 - (-1.0 / (0.0005 * sr)).exp(); // 0.5 ms attack
        self.release_coeff = 1.0 - (-1.0 / (0.080 * sr)).exp(); // 80 ms release
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gain_reduction_db
    }

    pub fn is_engaged(&self) -> bool {
        self.engaged
    }
}

impl DspStage for SoftLimiterStage {
    fn name(&self) -> &'static str {
        "SoftLimiter"
    }

    fn configure(&mut self, sample_rate: u32, channels: u16) {
        self.sample_rate = sample_rate.max(1);
        self.channels = (channels as usize).max(1);
        self.recompute_coeffs();
    }

    fn process(&mut self, interleaved_pcm: &mut [f32]) {
        if self.channels == 0 || interleaved_pcm.is_empty() {
            return;
        }

        let knee_span = CEILING_LINEAR - THRESHOLD_LINEAR;
        let mut max_gr_db = 0.0_f32;
        let mut any_engaged = false;

        for frame in interleaved_pcm.chunks_mut(self.channels) {
            let mut frame_peak = 0.0_f32;
            for &s in frame.iter() {
                frame_peak = frame_peak.max(s.abs());
            }

            let coeff = if frame_peak > self.envelope {
                1.0
            } else {
                self.release_coeff
            };
            self.envelope += (frame_peak - self.envelope) * coeff;

            if self.envelope > THRESHOLD_LINEAR {
                let excess = (self.envelope - THRESHOLD_LINEAR) / knee_span;
                let shaped = CEILING_LINEAR - knee_span * (-excess).exp();
                let gain = (shaped / self.envelope).min(1.0);
                for s in frame.iter_mut() {
                    *s = (*s * gain).clamp(-CEILING_LINEAR, CEILING_LINEAR);
                }
                let gr_db = (-20.0 * gain.log10()).max(0.0);
                max_gr_db = max_gr_db.max(gr_db);
                any_engaged = true;
            }
        }

        self.gain_reduction_db = max_gr_db;
        self.engaged = any_engaged;
    }

    fn reset(&mut self) {
        self.envelope = 0.0;
        self.gain_reduction_db = 0.0;
        self.engaged = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_signals_below_threshold_untouched() {
        let mut lim = SoftLimiterStage::default();
        lim.configure(48_000, 2);

        let original = vec![0.5_f32, -0.5, 0.8, -0.8, 0.9, -0.9];
        let mut buf = original.clone();
        lim.process(&mut buf);

        assert_eq!(original, buf);
        assert!(!lim.is_engaged());
        assert_eq!(lim.gain_reduction_db(), 0.0);
    }

    #[test]
    fn attenuates_hot_signal_below_unity_and_reports_reduction() {
        let mut lim = SoftLimiterStage::default();
        lim.configure(48_000, 2);

        let mut buf = vec![2.0_f32; 512];
        lim.process(&mut buf);

        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(lim.is_engaged());
        assert!(lim.gain_reduction_db() > 5.0);
    }
}
