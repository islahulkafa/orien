use crossbeam_channel::Sender;
use orien_core::{PlaybackState, Track};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum OsMediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekToMs(u64),
}

enum OsMediaUpdate {
    Metadata {
        title: String,
        artist: String,
        album: String,
        duration_ms: u64,
        cover_url: Option<String>,
    },
    ClearMetadata,
    Playback {
        state: PlaybackState,
        position_ms: u64,
    },
}

pub struct OsMediaBridge {
    update_tx: Sender<OsMediaUpdate>,
}

impl OsMediaBridge {
    pub fn new(cmd_tx: Sender<OsMediaCommand>, raw_hwnd: Option<isize>) -> Self {
        let (update_tx, update_rx) = crossbeam_channel::unbounded::<OsMediaUpdate>();

        std::thread::Builder::new()
            .name("orien-os-media".to_string())
            .spawn(move || {
                let hwnd = raw_hwnd.map(|h| h as *mut std::ffi::c_void);
                let config = PlatformConfig {
                    dbus_name: "orien",
                    display_name: "Orien",
                    hwnd,
                };

                let mut controls = match MediaControls::new(config) {
                    Ok(mut c) => {
                        if let Err(e) = c.attach(move |event| {
                            if let Some(cmd) = map_event(event) {
                                let _ = cmd_tx.send(cmd);
                            }
                        }) {
                            tracing::warn!("failed to attach OS media controls: {e:?}");
                            return;
                        }
                        c
                    }
                    Err(e) => {
                        tracing::warn!("failed to initialize OS media controls: {e:?}");
                        return;
                    }
                };

                while let Ok(msg) = update_rx.recv() {
                    match msg {
                        OsMediaUpdate::Metadata {
                            title,
                            artist,
                            album,
                            duration_ms,
                            cover_url,
                        } => {
                            let _ = controls.set_metadata(MediaMetadata {
                                title: Some(&title),
                                artist: Some(&artist),
                                album: Some(&album),
                                duration: Some(Duration::from_millis(duration_ms)),
                                cover_url: cover_url.as_deref(),
                            });
                        }
                        OsMediaUpdate::ClearMetadata => {
                            let _ = controls.set_metadata(MediaMetadata::default());
                        }
                        OsMediaUpdate::Playback { state, position_ms } => {
                            let progress = Some(MediaPosition(Duration::from_millis(position_ms)));
                            let pb = match state {
                                PlaybackState::Playing => MediaPlayback::Playing { progress },
                                PlaybackState::Paused => MediaPlayback::Paused { progress },
                                PlaybackState::Stopped => MediaPlayback::Stopped,
                            };
                            let _ = controls.set_playback(pb);
                        }
                    }
                }
            })
            .ok();

        Self { update_tx }
    }

    pub fn update_metadata(&mut self, track: Option<&Track>, artwork_path: Option<&Path>) {
        let msg = match track {
            Some(t) => OsMediaUpdate::Metadata {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                duration_ms: t.duration_ms,
                cover_url: artwork_path.map(path_to_file_url),
            },
            None => OsMediaUpdate::ClearMetadata,
        };
        let _ = self.update_tx.send(msg);
    }

    pub fn update_playback(&mut self, state: PlaybackState, position_ms: u64) {
        let _ = self
            .update_tx
            .send(OsMediaUpdate::Playback { state, position_ms });
    }
}

fn path_to_file_url(p: &Path) -> String {
    let pb: PathBuf = p.to_path_buf();
    let s = pb.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

fn map_event(event: MediaControlEvent) -> Option<OsMediaCommand> {
    match event {
        MediaControlEvent::Play => Some(OsMediaCommand::Play),
        MediaControlEvent::Pause => Some(OsMediaCommand::Pause),
        MediaControlEvent::Toggle => Some(OsMediaCommand::Toggle),
        MediaControlEvent::Next => Some(OsMediaCommand::Next),
        MediaControlEvent::Previous => Some(OsMediaCommand::Previous),
        MediaControlEvent::Stop => Some(OsMediaCommand::Stop),
        MediaControlEvent::SetPosition(pos) => {
            Some(OsMediaCommand::SeekToMs(pos.0.as_millis() as u64))
        }
        _ => None,
    }
}
