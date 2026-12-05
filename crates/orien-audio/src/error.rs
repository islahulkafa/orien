use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("core error: {0}")]
    Core(#[from] orien_core::CoreError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("audio decode error: {0}")]
    Decode(String),

    #[error("no playable audio track found in media")]
    NoAudioTrack,

    #[error("audio device error: {0}")]
    Device(String),

    #[error("resampler error: {0}")]
    Resample(String),
}
