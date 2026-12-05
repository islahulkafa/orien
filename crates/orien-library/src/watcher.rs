use crate::LibraryError;
use crossbeam_channel::Sender;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct LibraryWatcher {
    _watcher: RecommendedWatcher,
}

impl LibraryWatcher {
    pub fn start(roots: &[PathBuf], on_change: Sender<()>) -> Result<Self, LibraryError> {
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

                loop {
                    let timeout = if pending {
                        debounce.saturating_sub(last_event.elapsed())
                    } else {
                        Duration::from_secs(3600)
                    };

                    match raw_rx.recv_timeout(timeout) {
                        Ok(Ok(ev)) => {
                            if !ev.kind.is_access() {
                                pending = true;
                                last_event = Instant::now();
                            }
                        }
                        Ok(Err(e)) => {
                            tracing::warn!("filesystem watch error: {e}");
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                            if pending {
                                pending = false;
                                let _ = on_change.send(());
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
