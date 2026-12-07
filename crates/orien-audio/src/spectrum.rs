use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::f32::consts::PI;
use std::sync::Arc;

pub const SPECTRUM_BANDS: usize = 32;
const FFT_SIZE: usize = 2048;
const MIN_DB: f32 = -56.0;
const MAX_DB: f32 = -8.0;

/// Real-time 2048-point FFT analyzer mapping mono PCM into 32 log-spaced bands (`40 Hz`..`16 kHz`)
/// with sub-bin interpolation, spatial smoothing, and fluid temporal ballistics.
pub struct SpectrumAnalyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: [f32; FFT_SIZE],
    ring: [f32; FFT_SIZE],
    ring_pos: usize,
    fft_in: Vec<f32>,
    fft_out: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    target_bands: [f32; SPECTRUM_BANDS],
    bands: [f32; SPECTRUM_BANDS],
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let fft_in = fft.make_input_vec();
        let fft_out = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();

        let mut window = [0.0_f32; FFT_SIZE];
        let denom = (FFT_SIZE - 1) as f32;
        for (i, w) in window.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * i as f32 / denom).cos());
        }

        Self {
            fft,
            window,
            ring: [0.0; FFT_SIZE],
            ring_pos: 0,
            fft_in,
            fft_out,
            scratch,
            target_bands: [0.0; SPECTRUM_BANDS],
            bands: [0.0; SPECTRUM_BANDS],
        }
    }

    pub fn push_samples(&mut self, samples: &[f32]) {
        for &s in samples {
            self.ring[self.ring_pos] = s;
            self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
        }
    }

    pub fn compute_bands(&mut self, sample_rate: u32) -> [f32; SPECTRUM_BANDS] {
        self.compute_bands_dt(sample_rate, true, 0.016)
    }

    pub fn compute_bands_dt(
        &mut self,
        sample_rate: u32,
        has_new_samples: bool,
        dt_secs: f32,
    ) -> [f32; SPECTRUM_BANDS] {
        if has_new_samples {
            let sr = sample_rate.max(8_000) as f32;
            for (i, dst) in self.fft_in.iter_mut().enumerate() {
                let src_idx = (self.ring_pos + i) % FFT_SIZE;
                *dst = self.ring[src_idx] * self.window[i];
            }

            if self
                .fft
                .process_with_scratch(&mut self.fft_in, &mut self.fft_out, &mut self.scratch)
                .is_ok()
            {
                let norm = 2.0 / FFT_SIZE as f32;
                let bin_hz = sr / FFT_SIZE as f32;
                let max_freq = 14_000.0_f32.min(sr * 0.45);
                let min_freq = 40.0_f32;
                let ratio = (max_freq / min_freq).max(1.1);
                let max_bin = self.fft_out.len().saturating_sub(1);

                let mut raw_targets = [0.0_f32; SPECTRUM_BANDS];
                for (b, slot) in raw_targets.iter_mut().enumerate() {
                    let f0 = min_freq * ratio.powf(b as f32 / SPECTRUM_BANDS as f32);
                    let f1 = min_freq * ratio.powf((b + 1) as f32 / SPECTRUM_BANDS as f32);

                    let pos0 = (f0 / bin_hz).clamp(1.0, max_bin as f32);
                    let pos1 = (f1 / bin_hz).clamp(pos0, max_bin as f32);

                    let mag = if (pos1 - pos0) < 1.0 {
                        let mid = (pos0 + pos1) * 0.5;
                        let idx = (mid.floor() as usize).clamp(1, max_bin);
                        let frac = mid - idx as f32;
                        let m0 = self.fft_out[idx].norm() * norm;
                        let m1 = self.fft_out[(idx + 1).min(max_bin)].norm() * norm;
                        m0 + (m1 - m0) * frac
                    } else {
                        let bin0 = (pos0.floor() as usize).clamp(1, max_bin);
                        let bin1 = (pos1.ceil() as usize).clamp(bin0, max_bin);
                        let mut sum_sq = 0.0_f32;
                        let count = (bin1 - bin0 + 1) as f32;
                        for c in &self.fft_out[bin0..=bin1] {
                            let m = c.norm() * norm;
                            sum_sq += m * m;
                        }
                        (sum_sq / count).sqrt()
                    };

                    *slot = if mag > 1e-7 {
                        let db = 20.0 * mag.log10();
                        let f_center = (f0 * f1).sqrt();
                        let tilt_db = 2.8 * (f_center / 400.0).log2().clamp(-1.5, 4.5);
                        (((db + tilt_db) - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }

                for b in 0..SPECTRUM_BANDS {
                    let left = if b > 0 {
                        raw_targets[b - 1]
                    } else {
                        raw_targets[b]
                    };
                    let right = if b + 1 < SPECTRUM_BANDS {
                        raw_targets[b + 1]
                    } else {
                        raw_targets[b]
                    };
                    let blended =
                        (left * 0.14 + raw_targets[b] * 0.72 + right * 0.14).clamp(0.0, 1.0);
                    self.target_bands[b] = blended.powf(0.84);
                }
            }
        }

        let dt = dt_secs.clamp(0.001, 0.05);
        let attack_alpha = 1.0 - (-dt / 0.055).exp();
        let decay_alpha = 1.0 - (-dt / 0.220).exp();

        for b in 0..SPECTRUM_BANDS {
            let target = self.target_bands[b];
            let prev = self.bands[b];
            let alpha = if target > prev {
                attack_alpha
            } else {
                decay_alpha
            };
            self.bands[b] = prev + (target - prev) * alpha;
        }

        self.bands
    }

    pub fn decay_step(&mut self) -> [f32; SPECTRUM_BANDS] {
        for b in &mut self.bands {
            *b *= 0.88;
            if *b < 0.005 {
                *b = 0.0;
            }
        }
        self.bands
    }

    pub fn bands(&self) -> [f32; SPECTRUM_BANDS] {
        self.bands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_yields_zero_bands() {
        let mut analyzer = SpectrumAnalyzer::new();
        analyzer.push_samples(&[0.0; 2048]);
        let bands = analyzer.compute_bands(48_000);
        assert!(bands.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn sine_peaks_near_target_band_and_decays_smoothly() {
        let mut analyzer = SpectrumAnalyzer::new();
        let sr = 48_000_u32;
        let mut sine = Vec::with_capacity(2048);
        for i in 0..2048 {
            sine.push((2.0 * PI * 1000.0 * i as f32 / sr as f32).sin() * 0.5);
        }
        analyzer.push_samples(&sine);
        let mut bands = analyzer.compute_bands(sr);
        for _ in 0..10 {
            bands = analyzer.compute_bands(sr);
        }

        let (peak_idx, &peak_val) = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert!(peak_val > 0.50, "expected strong 1kHz peak, got {peak_val}");
        // 1 kHz in log(40..16000) sits around band 16..18
        assert!(
            (14..=20).contains(&peak_idx),
            "1kHz peak landed at unexpected band {peak_idx}"
        );
        assert!(bands[0] < 0.1);
        assert!(bands[SPECTRUM_BANDS - 1] < 0.1);

        let decayed = analyzer.decay_step();
        assert!(decayed[peak_idx] < peak_val);
    }
}
