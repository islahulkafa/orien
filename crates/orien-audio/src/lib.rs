pub mod bs2b;
pub mod convolver;
pub mod crossfade;
pub mod decoder;
pub mod dither;
pub mod dsp;
pub mod engine;
pub mod eq;
pub mod error;
pub mod limiter;
pub mod loudness;
pub mod metering;
pub mod output;
pub mod resampler;
pub mod ring;
pub mod spectrum;
#[cfg(target_os = "windows")]
pub mod wasapi_exclusive;
pub mod waveform;

pub use bs2b::Bs2bStage;
pub use convolver::{ConvolverMetadata, ConvolverStage};
pub use crossfade::{CrossfadeMixer, should_crossfade};
pub use dsp::{DspStage, ReplayGainStage, StereoStage, VolumeRamp};
pub use engine::{AudioCommand, AudioEngine, EngineEvent};
pub use eq::{GraphicEqStage, ParametricEqStage};
pub use error::AudioError;
pub use limiter::SoftLimiterStage;
pub use loudness::{
    LoudnessTrackStats, analyze_file_loudness, analyze_pcm_loudness, compute_album_gain_db,
};
pub use metering::{AudioMeter, OSCILLOSCOPE_SAMPLES};
pub use output::probe_output_capabilities;
pub use ring::AtomicTelemetry;
pub use spectrum::{SPECTRUM_BANDS, SpectrumAnalyzer};
pub use waveform::compute_waveform_peaks;
