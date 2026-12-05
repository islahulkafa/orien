use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("configuration serialization error: {0}")]
    TomlSerialize(#[from] toml::ser::Error),

    #[error("configuration parse error: {0}")]
    TomlDeserialize(#[from] toml::de::Error),

    #[error("unsupported media source scheme: {0}")]
    UnsupportedScheme(String),

    #[error("invalid media URI: {0}")]
    InvalidUri(String),
}
