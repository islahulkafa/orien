use orien_core::{DitherMode, PlaybackState, TrackId};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

/// Boundary marker pushed alongside PCM samples to signal a gapless track transition
/// at an exact frame offset in the audio stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackBoundary {
    pub track_id: TrackId,
    pub sample_rate: u32,
    pub start_frame_in_stream: u64,
    pub start_position_ms: u64,
}

/// Cache-line-friendly atomic telemetry shared between the real-time audio callback
/// and the UI / engine threads without any locks or allocations.
pub struct AtomicTelemetry {
    pub state: AtomicU8,
    pub played_frames: AtomicU64,
    pub stream_frames: AtomicU64,
    pub current_track_id: AtomicU64,
    pub track_sample_rate: AtomicU32,
    pub volume_bits: AtomicU32,
    pub fade_scale_bits: AtomicU32,
    pub muted: AtomicBool,
    pub underrun_count: AtomicU64,
    pub buffer_fill_pct_bits: AtomicU32,
    pub flush_ring: AtomicBool,
    pub limiter_reduction_db_bits: AtomicU32,
    pub limiter_engaged: AtomicBool,
    pub dither_mode: AtomicU8,
    pub signal_modified: AtomicBool,
    pub dither_active: AtomicBool,
}

impl Default for AtomicTelemetry {
    fn default() -> Self {
        Self {
            state: AtomicU8::new(PlaybackState::Stopped as u8),
            played_frames: AtomicU64::new(0),
            stream_frames: AtomicU64::new(0),
            current_track_id: AtomicU64::new(0),
            track_sample_rate: AtomicU32::new(44_100),
            volume_bits: AtomicU32::new(0.85_f32.to_bits()),
            fade_scale_bits: AtomicU32::new(1.0_f32.to_bits()),
            muted: AtomicBool::new(false),
            underrun_count: AtomicU64::new(0),
            buffer_fill_pct_bits: AtomicU32::new(0.0_f32.to_bits()),
            flush_ring: AtomicBool::new(false),
            limiter_reduction_db_bits: AtomicU32::new(0.0_f32.to_bits()),
            limiter_engaged: AtomicBool::new(false),
            dither_mode: AtomicU8::new(DitherMode::Auto.as_u8()),
            signal_modified: AtomicBool::new(false),
            dither_active: AtomicBool::new(false),
        }
    }
}

impl AtomicTelemetry {
    pub fn playback_state(&self) -> PlaybackState {
        match self.state.load(Ordering::Acquire) {
            1 => PlaybackState::Playing,
            2 => PlaybackState::Paused,
            _ => PlaybackState::Stopped,
        }
    }

    pub fn set_playback_state(&self, state: PlaybackState) {
        let v = match state {
            PlaybackState::Stopped => 0,
            PlaybackState::Playing => 1,
            PlaybackState::Paused => 2,
        };
        self.state.store(v, Ordering::Release);
    }

    pub fn position_ms(&self) -> u64 {
        let frames = self.played_frames.load(Ordering::Acquire);
        let sr = self.track_sample_rate.load(Ordering::Acquire).max(1) as u64;
        (frames * 1_000) / sr
    }

    pub fn set_position_ms(&self, ms: u64, sample_rate: u32) {
        let sr = sample_rate.max(1) as u64;
        let frames = (ms * sr) / 1_000;
        self.played_frames.store(frames, Ordering::Release);
        self.track_sample_rate.store(sample_rate, Ordering::Release);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }

    pub fn set_volume(&self, vol: f32) {
        self.volume_bits
            .store(vol.clamp(0.0, 1.0).to_bits(), Ordering::Release);
    }

    pub fn fade_scale(&self) -> f32 {
        f32::from_bits(self.fade_scale_bits.load(Ordering::Acquire))
    }

    pub fn set_fade_scale(&self, scale: f32) {
        self.fade_scale_bits
            .store(scale.clamp(0.0, 1.0).to_bits(), Ordering::Release);
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
    }

    pub fn set_buffer_fill_pct(&self, pct: f32) {
        self.buffer_fill_pct_bits
            .store(pct.clamp(0.0, 100.0).to_bits(), Ordering::Release);
    }

    pub fn buffer_fill_pct(&self) -> f32 {
        f32::from_bits(self.buffer_fill_pct_bits.load(Ordering::Acquire))
    }

    pub fn set_limiter_state(&self, engaged: bool, reduction_db: f32) {
        self.limiter_engaged.store(engaged, Ordering::Release);
        self.limiter_reduction_db_bits
            .store(reduction_db.max(0.0).to_bits(), Ordering::Release);
    }

    pub fn limiter_state(&self) -> (bool, f32) {
        (
            self.limiter_engaged.load(Ordering::Acquire),
            f32::from_bits(self.limiter_reduction_db_bits.load(Ordering::Acquire)),
        )
    }

    pub fn set_dither_mode(&self, mode: DitherMode) {
        self.dither_mode.store(mode.as_u8(), Ordering::Release);
    }

    pub fn dither_mode(&self) -> DitherMode {
        DitherMode::from_u8(self.dither_mode.load(Ordering::Acquire))
    }

    pub fn set_signal_modified(&self, modified: bool) {
        self.signal_modified.store(modified, Ordering::Release);
    }

    pub fn signal_modified(&self) -> bool {
        self.signal_modified.load(Ordering::Acquire)
    }

    pub fn set_dither_active(&self, active: bool) {
        self.dither_active.store(active, Ordering::Release);
    }

    pub fn dither_active(&self) -> bool {
        self.dither_active.load(Ordering::Acquire)
    }
}
