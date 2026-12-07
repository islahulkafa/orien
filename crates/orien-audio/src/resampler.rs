use crate::AudioError;
use audioadapter_buffers::direct::InterleavedSlice;
use orien_core::ResamplerProfile;
use rubato::{Fft, FixedSync, Resampler, WindowFunction};

pub struct ResamplerPipeline {
    resampler: Fft<f32>,
    profile: ResamplerProfile,
    channels: usize,
    max_out_frames: usize,
    pending_in: Vec<f32>,
    out_raw: Vec<f32>,
}

impl ResamplerPipeline {
    pub fn new(src_sr: usize, dst_sr: usize, channels: usize) -> Result<Self, AudioError> {
        Self::new_with_profile(src_sr, dst_sr, channels, ResamplerProfile::default())
    }

    pub fn new_with_profile(
        src_sr: usize,
        dst_sr: usize,
        channels: usize,
        profile: ResamplerProfile,
    ) -> Result<Self, AudioError> {
        let (chunk_frames, window) = match profile {
            ResamplerProfile::Fast => (512, WindowFunction::Blackman),
            ResamplerProfile::Balanced => (1024, WindowFunction::BlackmanHarris2),
            ResamplerProfile::Reference => (4096, WindowFunction::BlackmanHarris2),
        };
        let resampler = Fft::<f32>::new_custom(
            src_sr,
            dst_sr,
            chunk_frames,
            1,
            channels,
            window,
            FixedSync::Both,
        )
        .map_err(|e| AudioError::Resample(e.to_string()))?;
        let max_out_frames = resampler.output_frames_max();

        Ok(Self {
            resampler,
            profile,
            channels,
            max_out_frames,
            pending_in: Vec::with_capacity(chunk_frames * channels * 2),
            out_raw: vec![0.0_f32; max_out_frames * channels],
        })
    }

    pub fn profile(&self) -> ResamplerProfile {
        self.profile
    }

    pub fn reset(&mut self) {
        self.resampler.reset();
        self.pending_in.clear();
    }

    pub fn process_interleaved(
        &mut self,
        input: &[f32],
        output: &mut Vec<f32>,
    ) -> Result<(), AudioError> {
        self.pending_in.extend_from_slice(input);

        loop {
            let frames_needed = self.resampler.input_frames_next();
            let samples_needed = frames_needed * self.channels;
            if self.pending_in.len() < samples_needed {
                break;
            }

            let in_slice = InterleavedSlice::new(
                &self.pending_in[..samples_needed],
                self.channels,
                frames_needed,
            )
            .map_err(|e| AudioError::Resample(format!("{e:?}")))?;

            let mut out_slice =
                InterleavedSlice::new_mut(&mut self.out_raw, self.channels, self.max_out_frames)
                    .map_err(|e| AudioError::Resample(format!("{e:?}")))?;

            let (in_used, out_frames) = self
                .resampler
                .process_into_buffer(&in_slice, &mut out_slice, None)
                .map_err(|e| AudioError::Resample(e.to_string()))?;

            let out_samples = out_frames * self.channels;
            output.extend_from_slice(&self.out_raw[..out_samples]);
            self.pending_in.drain(..in_used * self.channels);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_all_profiles_cleanly() {
        for profile in ResamplerProfile::ALL {
            for (src_sr, dst_sr) in [(44_100, 48_000), (88_200, 44_100)] {
                let mut pipe =
                    ResamplerPipeline::new_with_profile(src_sr, dst_sr, 2, profile).unwrap();
                assert_eq!(pipe.profile(), profile);
                let input = vec![0.25_f32; 8192 * 2];
                let mut output = Vec::new();
                pipe.process_interleaved(&input, &mut output).unwrap();
                assert!(!output.is_empty());
                assert_eq!(output.len() % 2, 0);
            }
        }
    }
}
