use crate::{LibraryError, is_audio_file, is_folder_cover_file};
use crossbeam_channel::Sender;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct WatchBatch {
    pub changed_paths: Vec<PathBuf>,
    pub full_rescan_needed: bool,
}

pub struct LibraryWatcher {
    _watcher: RecommendedWatcher,
}

impl LibraryWatcher {
    pub fn start(roots: &[PathBuf], on_change: Sender<WatchBatch>) -> Result<Self, LibraryError> {
        let (raw_tx, raw_rx) = crossbeam_channel::unbounded::<notify::Result<Event>>();

        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = raw_tx.send(res);
        })?;

        for root in roots {
            if root.exists() {
                watcher.watch(root, RecursiveMode::Recursive)?;
            }
        }

        std::thread::Builder::new()
            .name("orien-fs-debounce".to_string())
            .spawn(move || {
                let debounce = Duration::from_millis(500);
                let mut pending = false;
                let mut last_event = Instant::now();
                let mut changed_paths: HashSet<PathBuf> = HashSet::new();
                let mut full_rescan_needed = false;

                loop {
                    let timeout = if pending {
                        debounce.saturating_sub(last_event.elapsed())
                    } else {
                        Duration::from_secs(3600)
                    };

                    match raw_rx.recv_timeout(timeout) {
                        Ok(Ok(ev)) => {
                            if !matches!(ev.kind, EventKind::Access(_)) {
                                pending = true;
                                last_event = Instant::now();
                                for p in ev.paths {
                                    if is_audio_file(&p) {
                                        changed_paths.insert(p);
                                    } else if is_folder_cover_file(&p)
                                        || p.is_dir()
                                        || matches!(
                                            ev.kind,
                                            EventKind::Remove(_) | EventKind::Modify(_)
                                        )
                                    {
                                        full_rescan_needed = true;
                                    }
                                }
                                if changed_paths.len() > 64 {
                                    full_rescan_needed = true;
                                }
                            }
                        }
                        Ok(Err(e)) => {
                            tracing::warn!("filesystem watch error: {e}");
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                            if pending {
                                pending = false;
                                let batch = WatchBatch {
                                    changed_paths: changed_paths.drain().collect(),
                                    full_rescan_needed,
                                };
                                full_rescan_needed = false;
                                let _ = on_change.send(batch);
                            }
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .map_err(LibraryError::Io)?;

        Ok(Self { _watcher: watcher })
    }
}
