use crate::{LibraryDb, LibraryError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Concurrent SQLite WAL handle: opens independent read connections on demand
/// while serializing writes through a single write connection.
#[derive(Clone)]
pub struct LibraryService {
    db_path: PathBuf,
    writer: Arc<Mutex<LibraryDb>>,
}

impl LibraryService {
    pub fn open(db_path: &Path) -> Result<Self, LibraryError> {
        let db = LibraryDb::open(db_path)?;
        Ok(Self {
            db_path: db_path.to_path_buf(),
            writer: Arc::new(Mutex::new(db)),
        })
    }

    pub fn read<T>(
        &self,
        f: impl FnOnce(&LibraryDb) -> Result<T, LibraryError>,
    ) -> Result<T, LibraryError> {
        let reader = LibraryDb::open_readonly(&self.db_path)?;
        f(&reader)
    }

    pub fn write(&self) -> Result<MutexGuard<'_, LibraryDb>, LibraryError> {
        Ok(self.writer.lock().expect("library writer mutex poisoned"))
    }

    pub fn writer_arc(&self) -> Arc<Mutex<LibraryDb>> {
        Arc::clone(&self.writer)
    }
}
