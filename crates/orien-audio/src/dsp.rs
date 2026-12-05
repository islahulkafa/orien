use orien_core::ReplayGainMode;

/// Pluggable real-time-safe DSP processing stage operating on interleaved `f32` PCM.
pub trait DspStage: Send {
    fn name(&self) -> &'static str;
    fn configure(&mut self, sample_rate: u32, channels: u16);
    fn process(&mut self, interleaved_pcm: &mut [f32]);
    fn reset(&mut self);
}

/// Applies ReplayGain scaling with optional peak-limiting to prevent digital clipping.
#[derive(Debug, Clone)]
pub struct ReplayGainStage {
    mode: ReplayGainMode,
    preamp_db: f32,
    linear_gain: f32,
    applied_db: f32,
}

impl Default for ReplayGainStage {
    fn default() -> Self {
        Self {
            mode: ReplayGainMode::Track,
            preamp_db: 0.0,
            linear_gain: 1.0,
            applied_db: 0.0,
        }
    }
}

impl ReplayGainStage {
    pub fn set_track_gain(
        &mut self,
        mode: ReplayGainMode,
        preamp_db: f32,
        track_gain_db: Option<f32>,
        album_gain_db: Option<f32>,
        peak: Option<f32>,
    ) {
        self.mode = mode;
        self.preamp_db = preamp_db;

        let tag_db = match mode {
            ReplayGainMode::Off => {
                self.linear_gain = 1.0;
                self.applied_db = 0.0;
                return;
            }
            ReplayGainMode::Track => track_gain_db.or(album_gain_db),
            ReplayGainMode::Album => album_gain_db.or(track_gain_db),
        };

        let Some(gain_db) = tag_db else {
            self.linear_gain = 1.0;
            self.applied_db = 0.0;
            return;
        };

        let total_db = gain_db + preamp_db;
        let mut linear = 10.0_f32.powf(total_db / 20.0);

        if let Some(p) = peak
            && p > 0.0
            && linear * p > 1.0
        {
            linear = 1.0 / p;
        }

        self.linear_gain = linear;
        self.applied_db = 20.0 * linear.log10();
    }

    pub fn applied_db(&self) -> f32 {
        self.applied_db
    }

    pub fn linear_gain(&self) -> f32 {
        self.linear_gain
    }
}

impl DspStage for ReplayGainStage {
    fn name(&self) -> &'static str {
        "ReplayGain"
    }

    fn configure(&mut self, _sample_rate: u32, _channels: u16) {}

    fn process(&mut self, interleaved_pcm: &mut [f32]) {
        if (self.linear_gain - 1.0).abs() < 1e-6 {
            return;
        }
        for sample in interleaved_pcm.iter_mut() {
            *sample = (*sample * self.linear_gain).clamp(-1.0, 1.0);
        }
    }

    fn reset(&mut self) {}
}

/// Smooth exponential volume ramping stage to prevent zipper noise on RT thread.
#[derive(Debug, Clone)]
pub struct VolumeRamp {
    current: f32,
    target: f32,
    coeff: f32,
}

impl VolumeRamp {
    pub fn new(initial: f32, sample_rate: u32) -> Self {
        let mut ramp = Self {
            current: initial,
            target: initial,
            coeff: 0.01,
        };
        ramp.set_sample_rate(sample_rate);
        ramp
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(1) as f32;
        // 5 ms exponential smoothing time constant
        self.coeff = 1.0 - (-1.0 / (0.005 * sr)).exp();
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target.clamp(0.0, 1.0);
    }

    pub fn snap(&mut self, value: f32) {
        let clamped = value.clamp(0.0, 1.0);
        self.current = clamped;
        self.target = clamped;
    }

    #[inline]
    pub fn next_gain(&mut self) -> f32 {
        self.current += (self.target - self.current) * self.coeff;
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_gain_prevents_clipping_with_peak() {
        let mut rg = ReplayGainStage::default();
        // +6 dB gain (~2.0x), but peak is 0.8 -> max safe gain is 1/0.8 = 1.25x
        rg.set_track_gain(ReplayGainMode::Track, 0.0, Some(6.0), None, Some(0.8));
        assert!((rg.linear_gain() - 1.25).abs() < 1e-4);

        let mut buf = [0.8_f32, -0.8_f32];
        rg.process(&mut buf);
        assert!((buf[0] - 1.0).abs() < 1e-4);
        assert!((buf[1] + 1.0).abs() < 1e-4);
    }

    #[test]
    fn volume_ramp_converges_smoothly() {
        let mut ramp = VolumeRamp::new(0.0, 48_000);
        ramp.set_target(1.0);
        for _ in 0..2_000 {
            ramp.next_gain();
        }
        assert!(ramp.next_gain() > 0.99);
    }
}
