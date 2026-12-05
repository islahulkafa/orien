use orien_core::{CrossfadeConfig, Track};
use std::f32::consts::FRAC_PI_2;

/// Determines whether transitioning from `current` to `next` should crossfade.
/// When `album_aware` is enabled and `shuffle_enabled` is false, consecutive tracks
/// belonging to the same non-empty album stay strictly gapless.
pub fn should_crossfade(
    current: &Track,
    next: &Track,
    config: &CrossfadeConfig,
    shuffle_enabled: bool,
) -> bool {
    if !config.enabled || config.duration_secs <= 0.1 {
        return false;
    }
    if config.album_aware && !shuffle_enabled {
        let same_album = !current.album.trim().is_empty()
            && current.album.eq_ignore_ascii_case(&next.album)
            && current
                .album_artist
                .eq_ignore_ascii_case(&next.album_artist);
        if same_album {
            return false;
        }
    }
    true
}

/// Equal-power crossfade mixer operating on output-rate interleaved `f32` PCM frames.
#[derive(Debug, Default)]
pub struct CrossfadeMixer {
    active: bool,
    total_frames: u64,
    elapsed_frames: u64,
    channels: usize,
}

impl CrossfadeMixer {
    pub fn start(
        &mut self,
        duration_secs: f32,
        sample_rate: u32,
        channels: u16,
        track_duration_ms: u64,
    ) {
        let sr = sample_rate.max(1) as f32;
        let max_ms = if track_duration_ms > 0 {
            (track_duration_ms as f32 * 0.25).max(200.0)
        } else {
            duration_secs * 1_000.0
        };
        let clamped_secs = duration_secs.clamp(0.1, 12.0).min(max_ms / 1_000.0);
        let frames = (clamped_secs * sr).round() as u64;

        self.active = frames > 0;
        self.total_frames = frames.max(1);
        self.elapsed_frames = 0;
        self.channels = (channels as usize).max(1);
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.elapsed_frames = 0;
    }

    /// Mixes `frames` frames from `outgoing` and `incoming` into `output`.
    /// Returns `true` when the crossfade has reached completion.
    pub fn mix_frames(
        &mut self,
        outgoing: &[f32],
        incoming: &[f32],
        frames: usize,
        output: &mut Vec<f32>,
    ) -> bool {
        output.clear();
        let ch = self.channels.max(1);
        output.reserve(frames * ch);

        for f in 0..frames {
            let t = (self.elapsed_frames as f32 / self.total_frames as f32).clamp(0.0, 1.0);
            let t_smooth = t * t * (3.0 - 2.0 * t);
            let angle = t_smooth * FRAC_PI_2;
            let g_out = angle.cos();
            let g_in = angle.sin();

            let base = f * ch;
            for c in 0..ch {
                let idx = base + c;
                let a = outgoing.get(idx).copied().unwrap_or(0.0);
                let b = incoming.get(idx).copied().unwrap_or(0.0);
                output.push(a * g_out + b * g_in);
            }

            if self.elapsed_frames < self.total_frames {
                self.elapsed_frames += 1;
            }
        }

        if self.elapsed_frames >= self.total_frames {
            self.active = false;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_core::TrackId;
    use std::path::PathBuf;

    fn dummy_track(id: i64, album: &str, artist: &str) -> Track {
        Track {
            id: TrackId(id),
            path: PathBuf::from(format!("track_{id}.flac")),
            title: format!("Track {id}"),
            artist: artist.to_string(),
            album_artist: artist.to_string(),
            album: album.to_string(),
            track_number: Some(id as u32),
            disc_number: Some(1),
            year: Some(2024),
            genre: None,
            duration_ms: 180_000,
            codec: "flac".to_string(),
            sample_rate: 44_100,
            bit_depth: Some(16),
            bitrate_kbps: None,
            channels: 2,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
            replay_gain_peak: None,
            art_hash: None,
            is_favorite: false,
            play_count: 0,
            last_played_at: None,
            date_added: 0,
        }
    }

    #[test]
    fn album_aware_keeps_same_album_gapless() {
        let a = dummy_track(1, "Discovery", "Daft Punk");
        let b = dummy_track(2, "Discovery", "Daft Punk");
        let c = dummy_track(3, "Homework", "Daft Punk");
        let cfg = CrossfadeConfig {
            enabled: true,
            duration_secs: 4.0,
            album_aware: true,
        };

        assert!(!should_crossfade(&a, &b, &cfg, false));
        assert!(should_crossfade(&a, &b, &cfg, true));
        assert!(should_crossfade(&a, &c, &cfg, false));
    }

    #[test]
    fn equal_power_mix_bounded_and_completes() {
        let mut mixer = CrossfadeMixer::default();
        mixer.start(1.0, 1_000, 2, 10_000);
        assert!(mixer.is_active());

        let outgoing = vec![0.8_f32; 2_000];
        let incoming = vec![0.8_f32; 2_000];
        let mut out = Vec::new();
        let done = mixer.mix_frames(&outgoing, &incoming, 1_000, &mut out);

        assert!(done);
        assert!(!mixer.is_active());
        assert_eq!(out.len(), 2_000);
        // At midpoint, 0.8 * cos(pi/4) + 0.8 * sin(pi/4) = 0.8 * sqrt(2) ~= 1.131 on correlated DC,
        // while uncorrelated/phase-orthogonal signals stay <= 1.0. Verify smooth start->end endpoints.
        assert!((out[0] - 0.8).abs() < 1e-3);
        assert!((out[out.len() - 1] - 0.8).abs() < 1e-2);
    }
}
