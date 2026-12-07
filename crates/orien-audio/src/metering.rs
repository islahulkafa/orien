use crate::loudness::{BiquadCoeffs, BiquadState, k_weight_stages};
use orien_core::AudioMeterSnapshot;

pub const OSCILLOSCOPE_SAMPLES: usize = 256;
const SCOPE_RING_LEN: usize = 1024;
const MIN_DB: f32 = -60.0;
const MIN_LUFS: f32 = -70.0;

#[inline]
fn lin_to_db(v: f32) -> f32 {
    if v > 1e-6 {
        (20.0 * v.log10()).max(MIN_DB)
    } else {
        MIN_DB
    }
}

#[inline]
fn catmull_rom(s0: f32, s1: f32, s2: f32, s3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * s1)
        + (-s0 + s2) * t
        + (2.0 * s0 - 5.0 * s1 + 4.0 * s2 - s3) * t2
        + (-s0 + 3.0 * s1 - 3.0 * s2 + s3) * t3)
}

/// Real-time audiophile meter computing L/R Peak-RMS, 4x Catmull-Rom True Peak (`dBTP`),
/// ITU-R BS.1770-4 Momentary `LUFS`, Stereo Phase Correlation, and triggered oscilloscope slices.
pub struct AudioMeter {
    sample_rate: u32,
    k_stage1: BiquadCoeffs,
    k_stage2: BiquadCoeffs,
    k_state_l: [BiquadState; 2],
    k_state_r: [BiquadState; 2],
    k_ring: Vec<f64>,
    k_ring_pos: usize,
    k_ring_filled: usize,
    k_sum: f64,

    peak_l: f32,
    peak_r: f32,
    rms_sq_l: f32,
    rms_sq_r: f32,
    peak_hold_l: f32,
    peak_hold_r: f32,
    hold_timer_l: f32,
    hold_timer_r: f32,

    true_peak: f32,
    clip_timer: f32,

    corr_l2: f64,
    corr_r2: f64,
    corr_lr: f64,

    tp_hist_l: [f32; 4],
    tp_hist_r: [f32; 4],

    scope_l: [f32; SCOPE_RING_LEN],
    scope_r: [f32; SCOPE_RING_LEN],
    scope_pos: usize,
}

impl Default for AudioMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioMeter {
    pub fn new() -> Self {
        let sr = 44_100;
        let (k_stage1, k_stage2) = k_weight_stages(sr);
        let win_len = ((sr as f64) * 0.40).round().max(1.0) as usize;
        Self {
            sample_rate: sr,
            k_stage1,
            k_stage2,
            k_state_l: [BiquadState::default(); 2],
            k_state_r: [BiquadState::default(); 2],
            k_ring: vec![0.0; win_len],
            k_ring_pos: 0,
            k_ring_filled: 0,
            k_sum: 0.0,
            peak_l: 0.0,
            peak_r: 0.0,
            rms_sq_l: 0.0,
            rms_sq_r: 0.0,
            peak_hold_l: 0.0,
            peak_hold_r: 0.0,
            hold_timer_l: 0.0,
            hold_timer_r: 0.0,
            true_peak: 0.0,
            clip_timer: 0.0,
            corr_l2: 0.0,
            corr_r2: 0.0,
            corr_lr: 0.0,
            tp_hist_l: [0.0; 4],
            tp_hist_r: [0.0; 4],
            scope_l: [0.0; SCOPE_RING_LEN],
            scope_r: [0.0; SCOPE_RING_LEN],
            scope_pos: 0,
        }
    }

    fn ensure_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8_000);
        if sr == self.sample_rate {
            return;
        }
        self.sample_rate = sr;
        let (s1, s2) = k_weight_stages(sr);
        self.k_stage1 = s1;
        self.k_stage2 = s2;
        self.k_state_l = [BiquadState::default(); 2];
        self.k_state_r = [BiquadState::default(); 2];
        let win_len = ((sr as f64) * 0.40).round().max(1.0) as usize;
        self.k_ring.clear();
        self.k_ring.resize(win_len, 0.0);
        self.k_ring_pos = 0;
        self.k_ring_filled = 0;
        self.k_sum = 0.0;
    }

    pub fn process_frames(
        &mut self,
        frames: &[[f32; 2]],
        sample_rate: u32,
        dt_secs: f32,
    ) -> AudioMeterSnapshot {
        self.ensure_sample_rate(sample_rate);
        let dt = dt_secs.clamp(0.001, 0.05);

        let mut batch_peak_l = 0.0_f32;
        let mut batch_peak_r = 0.0_f32;
        let mut batch_true_peak = 0.0_f32;

        let rms_alpha = 1.0 - (-1.0 / (0.300 * self.sample_rate as f32)).exp();
        let corr_alpha = 1.0 - (-1.0 / (0.180 * self.sample_rate as f64)).exp();
        let win_len = self.k_ring.len().max(1);

        for &[l, r] in frames {
            self.scope_l[self.scope_pos] = l;
            self.scope_r[self.scope_pos] = r;
            self.scope_pos = (self.scope_pos + 1) % SCOPE_RING_LEN;

            batch_peak_l = batch_peak_l.max(l.abs());
            batch_peak_r = batch_peak_r.max(r.abs());

            let l_f = l as f64;
            let r_f = r as f64;
            self.rms_sq_l += (l * l - self.rms_sq_l) * rms_alpha;
            self.rms_sq_r += (r * r - self.rms_sq_r) * rms_alpha;

            self.corr_l2 += (l_f * l_f - self.corr_l2) * corr_alpha;
            self.corr_r2 += (r_f * r_f - self.corr_r2) * corr_alpha;
            self.corr_lr += (l_f * r_f - self.corr_lr) * corr_alpha;

            // 4x Catmull-Rom True Peak interpolation
            self.tp_hist_l = [self.tp_hist_l[1], self.tp_hist_l[2], self.tp_hist_l[3], l];
            self.tp_hist_r = [self.tp_hist_r[1], self.tp_hist_r[2], self.tp_hist_r[3], r];
            batch_true_peak = batch_true_peak.max(self.tp_hist_l[1].abs());
            batch_true_peak = batch_true_peak.max(self.tp_hist_r[1].abs());
            for &t in &[0.25_f32, 0.50, 0.75] {
                let il = catmull_rom(
                    self.tp_hist_l[0],
                    self.tp_hist_l[1],
                    self.tp_hist_l[2],
                    self.tp_hist_l[3],
                    t,
                )
                .abs();
                let ir = catmull_rom(
                    self.tp_hist_r[0],
                    self.tp_hist_r[1],
                    self.tp_hist_r[2],
                    self.tp_hist_r[3],
                    t,
                )
                .abs();
                batch_true_peak = batch_true_peak.max(il).max(ir);
            }

            // ITU-R BS.1770-4 K-weighted momentary energy
            let kl1 = self.k_state_l[0].process(l_f, self.k_stage1);
            let kl2 = self.k_state_l[1].process(kl1, self.k_stage2);
            let kr1 = self.k_state_r[0].process(r_f, self.k_stage1);
            let kr2 = self.k_state_r[1].process(kr1, self.k_stage2);
            let energy = kl2 * kl2 + kr2 * kr2;

            let old = self.k_ring[self.k_ring_pos];
            self.k_ring[self.k_ring_pos] = energy;
            self.k_sum += energy - old;
            self.k_ring_pos = (self.k_ring_pos + 1) % win_len;
            if self.k_ring_filled < win_len {
                self.k_ring_filled += 1;
            }
        }

        if !frames.is_empty() {
            // Re-sync running sum cleanly against floating-point drift
            self.k_sum = self.k_ring.iter().sum();
        }

        let peak_decay = (-dt / 0.240).exp();
        self.peak_l = batch_peak_l.max(self.peak_l * peak_decay);
        self.peak_r = batch_peak_r.max(self.peak_r * peak_decay);

        if frames.is_empty() {
            let idle_decay = (-dt / 0.220).exp();
            self.rms_sq_l *= idle_decay * idle_decay;
            self.rms_sq_r *= idle_decay * idle_decay;
        }

        if self.peak_l >= self.peak_hold_l {
            self.peak_hold_l = self.peak_l;
            self.hold_timer_l = 1.5;
        } else if self.hold_timer_l > 0.0 {
            self.hold_timer_l = (self.hold_timer_l - dt).max(0.0);
        } else {
            self.peak_hold_l *= (-dt / 0.450).exp();
        }

        if self.peak_r >= self.peak_hold_r {
            self.peak_hold_r = self.peak_r;
            self.hold_timer_r = 1.5;
        } else if self.hold_timer_r > 0.0 {
            self.hold_timer_r = (self.hold_timer_r - dt).max(0.0);
        } else {
            self.peak_hold_r *= (-dt / 0.450).exp();
        }

        self.true_peak = batch_true_peak.max(self.true_peak * (-dt / 0.350).exp());
        if batch_true_peak > 1.0 {
            self.clip_timer = 3.0;
        } else if self.clip_timer > 0.0 {
            self.clip_timer = (self.clip_timer - dt).max(0.0);
        }

        self.snapshot()
    }

    pub fn decay_step(&mut self, dt_secs: f32) -> AudioMeterSnapshot {
        let dt = dt_secs.clamp(0.001, 0.05);
        let decay = (-dt / 0.160).exp();
        self.peak_l *= decay;
        self.peak_r *= decay;
        self.rms_sq_l *= decay * decay;
        self.rms_sq_r *= decay * decay;
        self.peak_hold_l *= decay;
        self.peak_hold_r *= decay;
        self.true_peak *= decay;
        self.corr_l2 *= decay as f64;
        self.corr_r2 *= decay as f64;
        self.corr_lr *= decay as f64;
        self.k_sum *= decay as f64;
        for s in &mut self.scope_l {
            *s *= decay;
        }
        for s in &mut self.scope_r {
            *s *= decay;
        }
        if self.clip_timer > 0.0 {
            self.clip_timer = (self.clip_timer - dt).max(0.0);
        }
        self.snapshot()
    }

    pub fn snapshot(&self) -> AudioMeterSnapshot {
        let momentary_lufs = if self.k_ring_filled > 0 && self.k_sum > 1e-12 {
            let mean_power = self.k_sum / self.k_ring_filled as f64;
            ((-0.691 + 10.0 * mean_power.log10()) as f32).clamp(MIN_LUFS, 6.0)
        } else {
            MIN_LUFS
        };

        let denom = (self.corr_l2 * self.corr_r2).sqrt();
        let correlation = if denom > 1e-12 {
            (self.corr_lr / denom).clamp(-1.0, 1.0) as f32
        } else {
            0.0
        };

        AudioMeterSnapshot {
            peak_l_db: lin_to_db(self.peak_l),
            peak_r_db: lin_to_db(self.peak_r),
            rms_l_db: lin_to_db(self.rms_sq_l.sqrt()),
            rms_r_db: lin_to_db(self.rms_sq_r.sqrt()),
            peak_hold_l_db: lin_to_db(self.peak_hold_l),
            peak_hold_r_db: lin_to_db(self.peak_hold_r),
            true_peak_dbtp: lin_to_db(self.true_peak),
            clip_detected: self.clip_timer > 0.0,
            momentary_lufs,
            correlation,
        }
    }

    pub fn oscilloscope_slices(
        &self,
        out_l: &mut [f32; OSCILLOSCOPE_SAMPLES],
        out_r: &mut [f32; OSCILLOSCOPE_SAMPLES],
    ) {
        // Search backwards from the newest safe trigger region for a rising zero-crossing
        // so the waveform stays phase-locked rather than scrolling erratically.
        let mut start_offset = SCOPE_RING_LEN - OSCILLOSCOPE_SAMPLES;
        let search_start = SCOPE_RING_LEN / 4;
        let search_end = SCOPE_RING_LEN - OSCILLOSCOPE_SAMPLES;

        let mono_at = |offset: usize| -> f32 {
            let idx = (self.scope_pos + offset) % SCOPE_RING_LEN;
            (self.scope_l[idx] + self.scope_r[idx]) * 0.5
        };

        for off in (search_start..search_end).rev() {
            let prev = mono_at(off.saturating_sub(1));
            let cur = mono_at(off);
            if prev < 0.0 && cur >= 0.0 {
                start_offset = off;
                break;
            }
        }

        for i in 0..OSCILLOSCOPE_SAMPLES {
            let idx = (self.scope_pos + start_offset + i) % SCOPE_RING_LEN;
            out_l[i] = self.scope_l[idx];
            out_r[i] = self.scope_r[idx];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn silence_stays_at_floor_with_no_clip() {
        let mut meter = AudioMeter::new();
        let snap = meter.process_frames(&[[0.0, 0.0]; 2048], 48_000, 0.016);
        assert_eq!(snap.peak_l_db, MIN_DB);
        assert_eq!(snap.peak_r_db, MIN_DB);
        assert_eq!(snap.momentary_lufs, MIN_LUFS);
        assert!(!snap.clip_detected);
    }

    #[test]
    fn stereo_sine_measures_peak_rms_lufs_and_correlation() {
        let mut meter = AudioMeter::new();
        let sr = 48_000_u32;
        let frames: Vec<[f32; 2]> = (0..72_000)
            .map(|i| {
                let s = (2.0 * PI * 1_000.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();

        let snap = meter.process_frames(&frames, sr, 0.016);
        assert!(snap.peak_l_db > -0.2 && snap.peak_l_db <= 0.1);
        assert!((snap.rms_l_db - (-3.01)).abs() < 0.4);
        assert!((snap.momentary_lufs - (-0.7)).abs() < 1.5);
        assert!(snap.correlation > 0.99);

        let inv_frames: Vec<[f32; 2]> = (0..24_000)
            .map(|i| {
                let s = (2.0 * PI * 1_000.0 * i as f32 / sr as f32).sin();
                [s, -s]
            })
            .collect();
        let mut inv_meter = AudioMeter::new();
        let inv_snap = inv_meter.process_frames(&inv_frames, sr, 0.016);
        assert!(inv_snap.correlation < -0.99);
    }

    #[test]
    fn true_peak_catches_intersample_overshoot() {
        let mut meter = AudioMeter::new();
        // Alternating +/- pairs at Nyquist/2 overshoot between samples
        let frames = vec![
            [0.0, 0.0],
            [0.85, 0.85],
            [0.85, 0.85],
            [0.0, 0.0],
            [-0.85, -0.85],
        ];
        let snap = meter.process_frames(&frames, 48_000, 0.016);
        assert!(
            snap.true_peak_dbtp > snap.peak_l_db + 0.3,
            "expected true_peak_dbtp ({}) > sample peak ({})",
            snap.true_peak_dbtp,
            snap.peak_l_db
        );
    }
}
