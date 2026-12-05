use orien_core::DitherMode;

const MAX_DITHER_CHANNELS: usize = 8;

/// Stack-allocated, lock-free TPDF & High-Pass TPDF ditherer for real-time audio callbacks.
#[derive(Debug, Clone)]
pub struct TpdfDitherer {
    rng_state: u64,
    prev_u: [f32; MAX_DITHER_CHANNELS],
}

impl Default for TpdfDitherer {
    fn default() -> Self {
        Self::new(0x9E37_79B9_7F4A_7C15)
    }
}

impl TpdfDitherer {
    pub const fn new(seed: u64) -> Self {
        Self {
            rng_state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
            prev_u: [0.0; MAX_DITHER_CHANNELS],
        }
    }

    #[inline]
    fn next_uniform(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let r = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((r >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    #[inline]
    fn next_noise_lsb(&mut self, channel: usize, mode: DitherMode) -> f32 {
        match mode {
            DitherMode::Off | DitherMode::Auto => 0.0,
            DitherMode::Tpdf => self.next_uniform() - self.next_uniform(),
            DitherMode::HighPassTpdf => {
                let ch = channel.min(MAX_DITHER_CHANNELS - 1);
                let u = self.next_uniform();
                let prev = self.prev_u[ch];
                self.prev_u[ch] = u;
                u - prev
            }
        }
    }

    #[inline]
    pub fn quantize_i16(&mut self, sample: f32, channel: usize, mode: DitherMode) -> i16 {
        let noise = self.next_noise_lsb(channel, mode);
        let scaled = sample * 32_768.0 + noise;
        scaled.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
    }

    #[inline]
    pub fn quantize_i24(&mut self, sample: f32, channel: usize, mode: DitherMode) -> i32 {
        let noise = self.next_noise_lsb(channel, mode);
        let scaled = sample * 8_388_608.0 + noise;
        scaled.round().clamp(-8_388_608.0, 8_388_607.0) as i32
    }

    #[inline]
    pub fn quantize_i32_valid(
        &mut self,
        sample: f32,
        valid_bits: u16,
        channel: usize,
        mode: DitherMode,
    ) -> i32 {
        let bits = valid_bits.clamp(16, 32);
        let shift = 32_u32.saturating_sub(bits as u32);
        let scale = (1_i64 << (bits.saturating_sub(1).min(30))) as f32;
        let min_v = -scale;
        let max_v = scale - 1.0;
        let noise = self.next_noise_lsb(channel, mode);
        let q = (sample * scale + noise).round().clamp(min_v, max_v) as i32;
        q << shift
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_mode_round_trips_16bit_integers_bit_exact() {
        let mut dither = TpdfDitherer::default();
        for raw in [i16::MIN, -16_384, -1, 0, 1, 16_384, i16::MAX] {
            let norm = raw as f32 / 32_768.0;
            let q = dither.quantize_i16(norm, 0, DitherMode::Off);
            assert_eq!(q, raw);
        }
    }

    #[test]
    fn tpdf_stays_within_one_lsb_and_has_near_zero_mean() {
        let mut dither = TpdfDitherer::default();
        let n = 20_000_usize;
        let mut sum = 0_i64;
        for _ in 0..n {
            let q = dither.quantize_i16(0.0, 0, DitherMode::Tpdf);
            assert!(q.abs() <= 1, "TPDF dither exceeded 1 LSB: {q}");
            sum += q as i64;
        }
        let mean = sum as f64 / n as f64;
        assert!(mean.abs() < 0.03, "TPDF mean biased: {mean}");
    }

    #[test]
    fn high_pass_tpdf_reduces_low_frequency_noise_energy() {
        let mut flat = TpdfDitherer::new(12345);
        let mut hp = TpdfDitherer::new(12345);
        let n = 8192_usize;

        let mut flat_dc_sum = 0.0_f64;
        let mut hp_dc_sum = 0.0_f64;
        let mut flat_acc = 0.0_f64;
        let mut hp_acc = 0.0_f64;
        for _ in 0..n {
            // Simple 1-pole low-pass probe at low frequency
            let f_n = flat.next_noise_lsb(0, DitherMode::Tpdf) as f64;
            let h_n = hp.next_noise_lsb(0, DitherMode::HighPassTpdf) as f64;
            flat_acc = 0.98 * flat_acc + 0.02 * f_n;
            hp_acc = 0.98 * hp_acc + 0.02 * h_n;
            flat_dc_sum += flat_acc * flat_acc;
            hp_dc_sum += hp_acc * hp_acc;
        }
        assert!(
            hp_dc_sum < flat_dc_sum * 0.25,
            "HP-TPDF LF power ({hp_dc_sum}) should be much lower than flat TPDF ({flat_dc_sum})"
        );
    }

    #[test]
    fn quantize_i24_handles_boundaries_cleanly() {
        let mut dither = TpdfDitherer::default();
        assert_eq!(dither.quantize_i24(-1.0, 0, DitherMode::Off), -8_388_608);
        assert_eq!(dither.quantize_i24(1.0, 0, DitherMode::Off), 8_388_607);
        assert_eq!(
            dither.quantize_i32_valid(1.0, 24, 0, DitherMode::Off),
            8_388_607 << 8
        );
    }
}
