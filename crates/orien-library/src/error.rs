use thiserror::Error;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("metadata parse error: {0}")]
    Tag(String),

    #[error("image decode error: {0}")]
    Image(#[from] image::ImageError),

    #[error("filesystem watcher error: {0}")]
    Watch(#[from] notify::Error),
}
