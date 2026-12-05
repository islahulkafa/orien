use crate::CoreError;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

/// Trait alias for a seekable, readable stream that can cross thread boundaries.
pub trait ReadSeekSend: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> ReadSeekSend for T {}

/// Extensible media source abstraction allowing local files today and remote streams later.
pub trait MediaSource: Send + Sync {
    fn scheme(&self) -> &'static str;
    fn open_stream(&self, uri: &str) -> Result<Box<dyn ReadSeekSend>, CoreError>;
}

#[derive(Debug, Default)]
pub struct LocalFileSource;

impl MediaSource for LocalFileSource {
    fn scheme(&self) -> &'static str {
        "file"
    }

    fn open_stream(&self, uri: &str) -> Result<Box<dyn ReadSeekSend>, CoreError> {
        let path_str = uri.strip_prefix("file://").unwrap_or(uri);
        if path_str.is_empty() {
            return Err(CoreError::InvalidUri(uri.to_string()));
        }
        let file = File::open(Path::new(path_str))?;
        Ok(Box::new(file))
    }
}
