use crossbeam_channel::{Receiver, Sender};
use gpui::{AppContext, Context, Entity, Pixels, Point, ScrollHandle, Task, Window, WindowBounds};
use orien_audio::{
    AudioCommand, AudioEngine, EngineEvent, LoudnessTrackStats, SPECTRUM_BANDS, SpectrumAnalyzer,
    analyze_file_loudness, compute_album_gain_db, compute_waveform_peaks,
};
use orien_core::{
    AbLoop, Album, AlbumId, Artist, ArtistId, AudioDeviceInfo, Config, EQ_BAND_COUNT, EqPreset,
    FolderEntry, GlobalHotkeysConfig, HotkeyAction, HotkeyBinding, Lyrics, OutputMode,
    PlaybackQueue, PlaybackState, Playlist, PlaylistId, ReplayGainMode, SessionState, SignalPath,
    ThemeMode, Track, TrackId, WAVEFORM_BINS,
};
use orien_library::{
    AlbumTagUpdate, ArtSize, ArtworkCache, ArtworkEdit, AudioFileDetails, LibraryService,
    LibraryWatcher, PlaylistEntry, ScanProgress, SearchResults, TrackSort, TrackTagUpdate,
    export_m3u8, import_m3u8, is_audio_file, probe_single_track, read_track_details,
    resolve_lyrics_for_track, scan_library, write_album_batch_tags, write_replay_gain_tags,
    write_track_tags,
};
use orien_platform::{
    AppPaths, GlobalHotkeyBridge, IpcCommand, OsMediaBridge, OsMediaCommand, SingleInstanceGuard,
    SystemTrayBridge, TrayCommand, apply_window_icon, is_file_associations_registered,
    pick_artwork_image_file, pick_m3u_export_file, pick_m3u_import_file, pick_music_folder,
    register_file_associations, tray_channel, unregister_file_associations,
};
use orien_ui::{TextInput, Theme, create_text_input};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Tracks,
    Albums,
    AlbumDetail(AlbumId),
    Artists,
    ArtistDetail(ArtistId),
    Folders,
    Favorites,
    RecentlyPlayed,
    PlaylistDetail(PlaylistId),
    NowPlaying,
    Settings,
}

#[derive(Debug, Clone)]
pub enum PlaylistModalState {
    Create,
    Rename {
        id: PlaylistId,
    },
    SaveQueue,
    AddTracks {
        track_ids: Vec<TrackId>,
        summary: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagEditorTab {
    Tags,
    StreamInfo,
}

#[derive(Debug, Clone)]
pub enum TagEditorTarget {
    Single(Box<Track>),
    Album { tracks: Vec<Track> },
}

#[derive(Clone)]
pub struct TagEditorState {
    pub target: TagEditorTarget,
    pub tab: TagEditorTab,
    pub title: Entity<TextInput>,
    pub artist: Entity<TextInput>,
    pub album_artist: Entity<TextInput>,
    pub album: Entity<TextInput>,
    pub track_number: Entity<TextInput>,
    pub disc_number: Entity<TextInput>,
    pub year: Entity<TextInput>,
    pub genre: Entity<TextInput>,
    pub artwork_edit: ArtworkEdit,
    pub preview_art_path: Option<PathBuf>,
    pub details: Option<AudioFileDetails>,
    pub status_msg: Option<String>,
    pub saving: bool,
}

#[derive(Debug, Clone)]
pub struct TrackContextMenu {
    pub track: Track,
    pub position: Point<Pixels>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimerState {
    Countdown { ends_at: Instant },
    EndOfTrack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoudnessProgress {
    pub completed: usize,
    pub total: usize,
    pub finished: bool,
}

pub struct AppState {
    pub paths: AppPaths,
    pub config: Config,
    pub library: LibraryService,
    pub artwork: ArtworkCache,
    pub audio: AudioEngine,
    pub os_media: OsMediaBridge,
    pub os_cmd_rx: Receiver<OsMediaCommand>,
    pub tray: Option<SystemTrayBridge>,
    pub tray_rx: Receiver<TrayCommand>,
    pub ipc_rx: Option<Receiver<IpcCommand>>,
    pub hotkey_bridge: GlobalHotkeyBridge,
    pub hotkey_rx: Receiver<HotkeyAction>,
    pub hotkey_conflict_rx: Receiver<HashMap<HotkeyAction, String>>,
    pub hotkey_conflicts: HashMap<HotkeyAction, String>,
    pub recording_hotkey: Option<HotkeyAction>,
    pub pending_mini_player_toggle: bool,
    pub file_assoc_registered: bool,
    pub file_assoc_notice: Option<String>,
    _single_instance: Option<SingleInstanceGuard>,
    pub raw_hwnd: Option<isize>,
    pub force_quit: bool,
    pub next_ephemeral_id: i64,
    pub queue: PlaybackQueue,

    pub route: Route,
    pub is_fullscreen: bool,
    pub tracks: Arc<Vec<Track>>,
    pub track_index: HashMap<TrackId, Track>,
    pub albums: Arc<Vec<Album>>,
    pub artists: Arc<Vec<Artist>>,
    pub selected_artist: Option<ArtistId>,
    pub artist_albums: Arc<Vec<Album>>,
    pub artist_tracks: Arc<Vec<Track>>,
    pub album_detail_tracks: Arc<Vec<Track>>,
    pub favorite_tracks: Arc<Vec<Track>>,
    pub recent_tracks: Arc<Vec<Track>>,
    pub playlists: Arc<Vec<Playlist>>,
    pub playlist_detail_tracks: Arc<Vec<PlaylistEntry>>,
    pub folder_current: Option<PathBuf>,
    pub folder_entries: Arc<Vec<FolderEntry>>,
    pub folder_tracks: Arc<Vec<Track>>,

    pub sort: TrackSort,
    pub search_query: String,
    pub selected_track_index: Option<usize>,
    pub show_queue: bool,
    pub show_signal_popover: bool,
    pub show_eq_popover: bool,
    pub show_sleep_popover: bool,
    pub show_command_palette: bool,
    pub context_menu: Option<TrackContextMenu>,

    pub sleep_timer: Option<SleepTimerState>,
    pub ab_loop: Option<AbLoop>,
    pub loudness_progress: Option<LoudnessProgress>,
    pub loudness_rx: Option<Receiver<LoudnessProgress>>,

    pub active_track: Option<Track>,
    pub active_waveform: Vec<u8>,
    pub active_lyrics: Lyrics,
    pub active_cover_hues: Option<[(f32, f32); 2]>,
    pub displayed_cover_hues: Option<[(f32, f32); 2]>,
    pub gradient_phase: f32,
    pub spectrum_bands: [f32; SPECTRUM_BANDS],
    spectrum_analyzer: SpectrumAnalyzer,
    tap_scratch: Vec<f32>,
    last_visual_frame: Option<Instant>,
    pub mini_player_active: bool,
    pub lyrics_scroll: ScrollHandle,
    pub last_scrolled_lyric_idx: Option<usize>,
    pub playback_state: PlaybackState,
    pub position_ms: u64,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub audio_status_notice: Option<String>,
    pub scan_progress: Option<ScanProgress>,
    pub scan_rx: Option<Receiver<ScanProgress>>,
    pub fs_change_rx: Option<Receiver<()>>,
    pub _watcher: Option<LibraryWatcher>,

    pub palette_input: Entity<TextInput>,
    pub eq_preset_input: Entity<TextInput>,
    pub playlist_modal: Option<PlaylistModalState>,
    pub playlist_modal_input: Entity<TextInput>,
    pub playlist_status_notice: Option<String>,
    pub tag_editor: Option<TagEditorState>,
    pub palette_results: SearchResults,
    pub palette_selected_index: usize,
    pub palette_scroll: ScrollHandle,
    _search_task: Option<Task<()>>,
    _bounds_save_task: Option<Task<()>>,
    _tick_task: Option<Task<()>>,
}

impl AppState {
    pub fn init(
        single_instance: Option<SingleInstanceGuard>,
        initial_paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let paths = AppPaths::resolve();
        let config = Config::load_or_default(&paths.config_file).unwrap_or_default();
        Theme::apply(config.theme_mode, window, cx);

        let library =
            LibraryService::open(&paths.database_file).expect("failed to open library.db");
        let artwork = ArtworkCache::new(paths.artwork_cache_dir.clone());

        let audio = AudioEngine::start(
            config.volume,
            config.muted,
            config.replay_gain_mode,
            config.replay_gain_preamp_db,
            config.output_device.clone(),
            config.eq.clone(),
            config.output_mode,
            config.crossfade.clone(),
            config.shuffle,
        )
        .expect("failed to initialize audio engine");

        let raw_hwnd = extract_win32_hwnd(window);
        apply_window_icon(raw_hwnd);

        let (os_cmd_tx, os_cmd_rx) = crossbeam_channel::unbounded();
        let os_media = OsMediaBridge::new(os_cmd_tx, raw_hwnd);

        let (tray_tx, tray_rx) = tray_channel();
        let tray = Some(SystemTrayBridge::start(tray_tx));
        let ipc_rx = single_instance.as_ref().map(|g| g.rx.clone());
        let (hotkey_bridge, hotkey_rx, hotkey_conflict_rx) =
            GlobalHotkeyBridge::start(config.hotkeys.clone());

        let mut queue = PlaybackQueue::new();
        queue.set_shuffle(config.shuffle);
        queue.set_repeat(config.repeat);

        let audio_devices = AudioEngine::list_devices().unwrap_or_default();
        let palette_input = create_text_input(cx, "Search tracks, albums, artists...");
        palette_input.update(cx, |input, _| {
            input.set_leading_icon(Some(orien_ui::Icon::Search))
        });
        let eq_preset_input = create_text_input(cx, "New preset name...");
        let playlist_modal_input = create_text_input(cx, "Playlist name...");

        let mut state = Self {
            paths,
            config,
            library,
            artwork,
            audio,
            os_media,
            os_cmd_rx,
            tray,
            tray_rx,
            ipc_rx,
            hotkey_bridge,
            hotkey_rx,
            hotkey_conflict_rx,
            hotkey_conflicts: HashMap::new(),
            recording_hotkey: None,
            pending_mini_player_toggle: false,
            file_assoc_registered: is_file_associations_registered(),
            file_assoc_notice: None,
            _single_instance: single_instance,
            raw_hwnd,
            force_quit: false,
            next_ephemeral_id: -1,
            queue,
            route: Route::Tracks,
            is_fullscreen: false,
            tracks: Arc::new(Vec::new()),
            track_index: HashMap::new(),
            albums: Arc::new(Vec::new()),
            artists: Arc::new(Vec::new()),
            selected_artist: None,
            artist_albums: Arc::new(Vec::new()),
            artist_tracks: Arc::new(Vec::new()),
            album_detail_tracks: Arc::new(Vec::new()),
            favorite_tracks: Arc::new(Vec::new()),
            recent_tracks: Arc::new(Vec::new()),
            playlists: Arc::new(Vec::new()),
            playlist_detail_tracks: Arc::new(Vec::new()),
            folder_current: None,
            folder_entries: Arc::new(Vec::new()),
            folder_tracks: Arc::new(Vec::new()),
            sort: TrackSort::AlbumOrder,
            search_query: String::new(),
            selected_track_index: None,
            show_queue: false,
            show_signal_popover: false,
            show_eq_popover: false,
            show_sleep_popover: false,
            show_command_palette: false,
            context_menu: None,
            sleep_timer: None,
            ab_loop: None,
            loudness_progress: None,
            loudness_rx: None,
            active_track: None,
            active_waveform: vec![32; WAVEFORM_BINS],
            active_lyrics: Lyrics::None,
            active_cover_hues: None,
            displayed_cover_hues: None,
            gradient_phase: 0.0,
            spectrum_bands: [0.0; SPECTRUM_BANDS],
            spectrum_analyzer: SpectrumAnalyzer::new(),
            tap_scratch: Vec::with_capacity(4096),
            last_visual_frame: None,
            mini_player_active: false,
            lyrics_scroll: ScrollHandle::new(),
            last_scrolled_lyric_idx: None,
            playback_state: PlaybackState::Stopped,
            position_ms: 0,
            audio_devices,
            audio_status_notice: None,
            scan_progress: None,
            scan_rx: None,
            fs_change_rx: None,
            _watcher: None,
            palette_input,
            eq_preset_input,
            playlist_modal: None,
            playlist_modal_input,
            playlist_status_notice: None,
            tag_editor: None,
            palette_results: SearchResults::default(),
            palette_selected_index: 0,
            palette_scroll: ScrollHandle::new(),
            _search_task: None,
            _bounds_save_task: None,
            _tick_task: None,
        };

        let has_cli_paths = !initial_paths.is_empty();
        state.show_queue = state.config.show_queue_drawer;
        state.reload_library_async(cx);
        if has_cli_paths {
            state.handle_external_paths(initial_paths, cx);
        } else {
            state.restore_session(cx);
        }
        state.restart_watcher();
        if !state.config.library_roots.is_empty() {
            state.trigger_scan();
        }
        state.start_ticker(cx);
        state
    }

    pub fn reload_library_async(&self, cx: &mut Context<Self>) {
        let lib = self.library.clone();
        let sort = self.sort;
        let query = if self.search_query.trim().is_empty() {
            None
        } else {
            Some(self.search_query.clone())
        };
        let route = self.route.clone();
        let selected_artist = self.selected_artist.clone();
        let folder_current = self.folder_current.clone();
        let roots = self.config.library_roots.clone();

        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    lib.read(|db| {
                        let q = query.as_deref();
                        let tracks = db.query_tracks(sort, q)?;
                        let albums = db.query_albums(q)?;
                        let artists = db.query_artists()?;
                        let favs = db.query_favorites()?;
                        let recent = db.query_recently_played(50)?;
                        let (folder_entries, folder_tracks) =
                            db.query_folder_contents(folder_current.as_deref(), &roots)?;

                        let album_detail = if let Route::AlbumDetail(ref aid) = route {
                            db.query_album_tracks(aid)?
                        } else {
                            Vec::new()
                        };

                        let (artist_albums, artist_tracks) =
                            if let Route::ArtistDetail(ref arid) = route {
                                (db.query_artist_albums(arid)?, db.query_artist_tracks(arid)?)
                            } else if let Some(ref arid) = selected_artist {
                                (db.query_artist_albums(arid)?, db.query_artist_tracks(arid)?)
                            } else {
                                (Vec::new(), Vec::new())
                            };
                        let playlists = db.list_playlists()?;
                        let playlist_detail = if let Route::PlaylistDetail(pid) = route {
                            db.get_playlist_tracks(pid)?
                        } else {
                            Vec::new()
                        };

                        Ok((
                            tracks,
                            albums,
                            artists,
                            favs,
                            recent,
                            folder_entries,
                            folder_tracks,
                            album_detail,
                            artist_albums,
                            artist_tracks,
                            playlists,
                            playlist_detail,
                        ))
                    })
                })
                .await;

            match loaded {
                Ok((
                    tracks,
                    albums,
                    artists,
                    favs,
                    recent,
                    folder_entries,
                    folder_tracks,
                    album_detail,
                    artist_albums,
                    artist_tracks,
                    playlists,
                    playlist_detail,
                )) => {
                    let _ = this.update(cx, |s, cx| {
                        s.track_index.retain(|id, _| id.0 < 0);
                        for t in &tracks {
                            s.track_index.insert(t.id, t.clone());
                        }
                        s.tracks = Arc::new(tracks);
                        s.albums = Arc::new(albums);
                        s.artists = Arc::new(artists);
                        s.favorite_tracks = Arc::new(favs);
                        s.recent_tracks = Arc::new(recent);
                        s.playlists = Arc::new(playlists);
                        if matches!(s.route, Route::PlaylistDetail(_)) {
                            s.playlist_detail_tracks = Arc::new(playlist_detail);
                        }
                        s.folder_entries = Arc::new(folder_entries);
                        s.folder_tracks = Arc::new(folder_tracks);
                        if !album_detail.is_empty() {
                            s.album_detail_tracks = Arc::new(album_detail);
                        }
                        if !artist_albums.is_empty() || !artist_tracks.is_empty() {
                            s.artist_albums = Arc::new(artist_albums);
                            s.artist_tracks = Arc::new(artist_tracks);
                        }
                        cx.notify();
                    });
                }
                Err(err) => {
                    tracing::error!("reload_library_async failed: {err}");
                }
            }
        })
        .detach();
    }

    fn restore_session(&mut self, cx: &mut Context<Self>) {
        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let restored = cx
                .background_executor()
                .spawn(async move {
                    lib.read(|db| {
                        let Some(sess) = db.load_session()? else {
                            return Ok(None);
                        };
                        let map = db.get_tracks_by_ids(&sess.queue_track_ids)?;
                        Ok(Some((sess, map)))
                    })
                })
                .await;

            if let Ok(Some((sess, map))) = restored {
                let _ = this.update(cx, |s, cx| {
                    if s.active_track.is_some() || sess.queue_track_ids.is_empty() {
                        return;
                    }
                    let valid_ids: Vec<TrackId> = sess
                        .queue_track_ids
                        .into_iter()
                        .filter(|id| map.contains_key(id))
                        .collect();
                    if valid_ids.is_empty() {
                        return;
                    }
                    let start = sess
                        .current_index
                        .unwrap_or(0)
                        .min(valid_ids.len().saturating_sub(1));
                    s.queue.replace(valid_ids, start);
                    for (id, t) in map {
                        s.track_index.entry(id).or_insert(t);
                    }
                    if let Some(cur_id) = s.queue.current()
                        && let Some(track) = s.track_index.get(&cur_id).cloned()
                    {
                        let pos = sess.position_ms.min(track.duration_ms.saturating_sub(200));
                        let art = s.artwork_path_for(&track, ArtSize::Large);
                        s.os_media.update_metadata(Some(&track), art.as_deref());
                        s.os_media.update_playback(PlaybackState::Paused, pos);
                        s.active_track = Some(track.clone());
                        s.playback_state = PlaybackState::Paused;
                        s.position_ms = pos;
                        s.audio.send(AudioCommand::LoadPaused {
                            track: track.clone(),
                            position_ms: pos,
                        });
                        s.preload_next_in_engine();
                        s.load_or_compute_waveform(&track, cx);
                        s.load_lyrics_for_track(&track, cx);
                        s.load_cover_hues(&track, cx);
                        s.sync_tray_state();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn save_session(&self) {
        let sess = SessionState {
            queue_track_ids: self
                .queue
                .items()
                .iter()
                .copied()
                .filter(|id| id.0 > 0)
                .collect(),
            current_index: self.queue.current_index(),
            position_ms: self.position_ms,
        };
        let lib = self.library.clone();
        std::thread::spawn(move || {
            if let Ok(db) = lib.write() {
                let _ = db.save_session(&sess);
            }
        });
    }

    pub fn prepare_shutdown(&mut self) {
        self._tick_task.take();
        self._bounds_save_task.take();
        self._search_task.take();
        self.tray.take();
    }

    pub fn save_session_sync(&self) {
        let sess = SessionState {
            queue_track_ids: self
                .queue
                .items()
                .iter()
                .copied()
                .filter(|id| id.0 > 0)
                .collect(),
            current_index: self.queue.current_index(),
            position_ms: self.position_ms,
        };
        if let Ok(db) = self.library.write() {
            let _ = db.save_session(&sess);
        }
    }

    pub fn artwork_path_for(&self, track: &Track, size: ArtSize) -> Option<PathBuf> {
        let hash = track.art_hash.as_ref()?;
        let p = self.artwork.path_for(hash, size);
        if p.exists() { Some(p) } else { None }
    }

    pub fn add_music_folder(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let folder = cx
                .background_executor()
                .spawn(async move { pick_music_folder() })
                .await;

            if let Some(folder) = folder {
                let _ = this.update(cx, |state, cx| {
                    if !state.config.library_roots.contains(&folder) {
                        state.config.library_roots.push(folder.clone());
                        let _ = state.config.save(&state.paths.config_file);
                    }
                    if let Ok(db) = state.library.write() {
                        let _ = db.add_root(&folder);
                    }
                    state.restart_watcher();
                    state.trigger_scan();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_music_folder(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.config.library_roots.retain(|p| p != root);
        let _ = self.config.save(&self.paths.config_file);
        let lib = self.library.clone();
        let root_buf = root.to_path_buf();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move {
                    if let Ok(mut db) = lib.write() {
                        let _ = db.remove_root(&root_buf);
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.restart_watcher();
                s.reload_library_async(cx);
            });
        })
        .detach();
    }

    pub fn trigger_scan(&mut self) {
        let roots = self.config.library_roots.clone();
        if roots.is_empty() {
            return;
        }
        let (tx, rx): (Sender<ScanProgress>, Receiver<ScanProgress>) =
            crossbeam_channel::unbounded();
        self.scan_rx = Some(rx);

        let writer = self.library.writer_arc();
        let artwork = self.artwork.clone();
        std::thread::Builder::new()
            .name("orien-scanner".to_string())
            .spawn(move || {
                if let Ok(mut guard) = writer.lock() {
                    let _ = scan_library(&mut guard, &artwork, &roots, Some(&tx));
                }
            })
            .ok();
    }

    fn restart_watcher(&mut self) {
        if self.config.library_roots.is_empty() {
            self._watcher = None;
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        if let Ok(w) = LibraryWatcher::start(&self.config.library_roots, tx) {
            self._watcher = Some(w);
            self.fs_change_rx = Some(rx);
        }
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_dark = Theme::get(cx).is_dark;
        let next_mode = self.config.theme_mode.toggle(is_dark);
        self.set_theme_mode(next_mode, window, cx);
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        self.config.theme_mode = mode;
        let _ = self.config.save(&self.paths.config_file);
        Theme::apply(mode, window, cx);
        cx.notify();
    }

    pub fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_fullscreen = !self.is_fullscreen;
        window.defer(cx, |win, _| win.toggle_fullscreen());
        cx.notify();
    }

    pub fn set_route(&mut self, route: Route, cx: &mut Context<Self>) {
        self.selected_track_index = None;
        self.route = route.clone();

        let lib = self.library.clone();
        let roots = self.config.library_roots.clone();
        let folder_cur = self.folder_current.clone();

        cx.spawn(async move |this, cx| match route {
            Route::AlbumDetail(ref id) => {
                let id = id.clone();
                if let Ok(tracks) = cx
                    .background_executor()
                    .spawn(async move { lib.read(|db| db.query_album_tracks(&id)) })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.album_detail_tracks = Arc::new(tracks);
                        cx.notify();
                    });
                }
            }
            Route::ArtistDetail(ref id) => {
                let id = id.clone();
                let id_bg = id.clone();
                if let Ok((albums, tracks)) = cx
                    .background_executor()
                    .spawn(async move {
                        lib.read(|db| {
                            Ok((
                                db.query_artist_albums(&id_bg)?,
                                db.query_artist_tracks(&id_bg)?,
                            ))
                        })
                    })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.artist_albums = Arc::new(albums);
                        s.artist_tracks = Arc::new(tracks);
                        s.selected_artist = Some(id);
                        cx.notify();
                    });
                }
            }
            Route::Folders => {
                if let Ok((entries, tracks)) = cx
                    .background_executor()
                    .spawn(async move {
                        lib.read(|db| db.query_folder_contents(folder_cur.as_deref(), &roots))
                    })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.folder_entries = Arc::new(entries);
                        s.folder_tracks = Arc::new(tracks);
                        cx.notify();
                    });
                }
            }
            Route::Favorites => {
                if let Ok(tracks) = cx
                    .background_executor()
                    .spawn(async move { lib.read(|db| db.query_favorites()) })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.favorite_tracks = Arc::new(tracks);
                        cx.notify();
                    });
                }
            }
            Route::RecentlyPlayed => {
                if let Ok(tracks) = cx
                    .background_executor()
                    .spawn(async move { lib.read(|db| db.query_recently_played(50)) })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.recent_tracks = Arc::new(tracks);
                        cx.notify();
                    });
                }
            }
            Route::PlaylistDetail(pid) => {
                if let Ok(entries) = cx
                    .background_executor()
                    .spawn(async move { lib.read(|db| db.get_playlist_tracks(pid)) })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.playlist_detail_tracks = Arc::new(entries);
                        cx.notify();
                    });
                }
            }
            _ => {}
        })
        .detach();

        cx.notify();
    }

    pub fn navigate_folder(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        self.folder_current = dir.clone();
        let lib = self.library.clone();
        let roots = self.config.library_roots.clone();
        cx.spawn(async move |this, cx| {
            if let Ok((entries, tracks)) = cx
                .background_executor()
                .spawn(
                    async move { lib.read(|db| db.query_folder_contents(dir.as_deref(), &roots)) },
                )
                .await
            {
                let _ = this.update(cx, |s, cx| {
                    s.folder_entries = Arc::new(entries);
                    s.folder_tracks = Arc::new(tracks);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn navigate_folder_up(&mut self, cx: &mut Context<Self>) {
        let Some(ref cur) = self.folder_current else {
            return;
        };
        if self.config.library_roots.iter().any(|r| r == cur) {
            self.navigate_folder(None, cx);
        } else {
            self.navigate_folder(cur.parent().map(Path::to_path_buf), cx);
        }
    }

    pub fn active_track_list(&self) -> Arc<Vec<Track>> {
        match &self.route {
            Route::Tracks => Arc::clone(&self.tracks),
            Route::AlbumDetail(_) => Arc::clone(&self.album_detail_tracks),
            Route::ArtistDetail(_) => Arc::clone(&self.artist_tracks),
            Route::Folders => Arc::clone(&self.folder_tracks),
            Route::Favorites => Arc::clone(&self.favorite_tracks),
            Route::RecentlyPlayed => Arc::clone(&self.recent_tracks),
            _ => Arc::new(Vec::new()),
        }
    }

    pub fn play_tracks_at(&mut self, list: &[Track], index: usize, cx: &mut Context<Self>) {
        let ids: Vec<TrackId> = list.iter().map(|t| t.id).collect();
        if let Some(first_id) = self.queue.replace(ids, index)
            && let Some(track) = self
                .track_index
                .get(&first_id)
                .cloned()
                .or_else(|| list.get(index).cloned())
        {
            self.start_track(track, cx);
        }
    }

    pub fn shuffle_play_tracks(&mut self, list: &[Track], cx: &mut Context<Self>) {
        if list.is_empty() {
            return;
        }
        self.queue.set_shuffle(true);
        self.config.shuffle = true;
        let _ = self.config.save(&self.paths.config_file);

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        let mut x = nanos ^ (list.len() as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        let start_idx = (x as usize) % list.len();
        self.play_tracks_at(list, start_idx, cx);
    }

    pub fn jump_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(id) = self.queue.jump_to(index)
            && let Some(track) = self.resolve_track(id)
        {
            self.start_track(track, cx);
        }
    }

    fn resolve_track(&self, id: TrackId) -> Option<Track> {
        self.track_index
            .get(&id)
            .cloned()
            .or_else(|| self.library.read(|db| db.get_track(id)).ok().flatten())
    }

    fn start_track(&mut self, track: Track, cx: &mut Context<Self>) {
        let art = self.artwork_path_for(&track, ArtSize::Large);
        self.os_media.update_metadata(Some(&track), art.as_deref());
        self.os_media.update_playback(PlaybackState::Playing, 0);

        self.active_track = Some(track.clone());
        self.ab_loop = None;
        self.playback_state = PlaybackState::Playing;
        self.position_ms = 0;

        self.audio.send(AudioCommand::PlayTrack {
            track: track.clone(),
        });
        self.preload_next_in_engine();
        self.load_or_compute_waveform(&track, cx);
        self.load_lyrics_for_track(&track, cx);
        self.load_cover_hues(&track, cx);

        if track.id.0 > 0
            && let Ok(db) = self.library.write()
        {
            let _ = db.record_play(track.id);
        }
        self.sync_tray_state();
        self.save_session();
        cx.notify();
    }

    fn preload_next_in_engine(&self) {
        let next = if matches!(self.sleep_timer, Some(SleepTimerState::EndOfTrack)) {
            None
        } else {
            self.queue.peek_next().and_then(|id| self.resolve_track(id))
        };
        self.audio.send(AudioCommand::PreloadNext { track: next });
    }

    fn load_or_compute_waveform(&mut self, track: &Track, cx: &mut Context<Self>) {
        if track.id.0 > 0
            && let Ok(Some(peaks)) = self.library.read(|db| db.get_waveform(track.id))
        {
            self.active_waveform = peaks.bins;
            return;
        }
        self.active_waveform = vec![28; WAVEFORM_BINS];

        let track_id = track.id;
        let path = track.path.clone();
        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let peaks = cx
                .background_executor()
                .spawn(async move { compute_waveform_peaks(&path).ok() })
                .await;

            if let Some(peaks) = peaks {
                if track_id.0 > 0
                    && let Ok(guard) = lib.write()
                {
                    let _ = guard.save_waveform(track_id, &peaks);
                }
                let _ = this.update(cx, |state, cx| {
                    if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                        state.active_waveform = peaks.bins;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn load_cover_hues(&mut self, track: &Track, cx: &mut Context<Self>) {
        self.active_cover_hues = None;
        let Some(hash) = track.art_hash.clone() else {
            return;
        };
        let track_id = track.id;
        let artwork = self.artwork.clone();
        cx.spawn(async move |this, cx| {
            let hues = cx
                .background_executor()
                .spawn(async move { artwork.extract_dominant_hues(&hash) })
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                    state.active_cover_hues = hues;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn load_lyrics_for_track(&mut self, track: &Track, cx: &mut Context<Self>) {
        self.active_lyrics = Lyrics::None;
        self.last_scrolled_lyric_idx = None;
        self.lyrics_scroll.set_offset(Point::default());
        let track_clone = track.clone();
        let track_id = track.id;
        let allow_online = self.config.enable_online_lyrics;
        let lib = self.library.clone();

        cx.spawn(async move |this, cx| {
            let lyrics = cx
                .background_executor()
                .spawn(async move {
                    if track_id.0 > 0
                        && let Ok(Some(cached)) = lib.read(|db| db.get_cached_lyrics(track_id))
                        && (cached != Lyrics::None || !allow_online)
                    {
                        return cached;
                    }
                    let resolved = resolve_lyrics_for_track(&track_clone, allow_online);
                    if track_id.0 > 0
                        && let Ok(db) = lib.write()
                    {
                        let _ = db.save_cached_lyrics(track_id, &resolved);
                    }
                    resolved
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                    state.active_lyrics = lyrics;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn toggle_favorite(&mut self, track_id: TrackId, cx: &mut Context<Self>) {
        let Ok(new_fav) = self
            .library
            .write()
            .and_then(|db| db.toggle_favorite(track_id))
        else {
            return;
        };
        if let Some(t) = self.track_index.get_mut(&track_id) {
            t.is_favorite = new_fav;
        }
        if let Some(ref mut active) = self.active_track
            && active.id == track_id
        {
            active.is_favorite = new_fav;
        }
        self.reload_library_async(cx);
        cx.notify();
    }

    pub fn play_next_track(&mut self, track_id: TrackId, cx: &mut Context<Self>) {
        self.queue.play_next(track_id);
        self.preload_next_in_engine();
        self.save_session();
        cx.notify();
    }

    pub fn enqueue_track(&mut self, id: TrackId, cx: &mut Context<Self>) {
        self.queue.enqueue(id);
        self.preload_next_in_engine();
        self.save_session();
        cx.notify();
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        match self.playback_state {
            PlaybackState::Playing => {
                self.playback_state = PlaybackState::Paused;
                self.audio.send(AudioCommand::Pause);
                self.os_media
                    .update_playback(PlaybackState::Paused, self.position_ms);
                self.sync_tray_state();
                self.save_session();
            }
            PlaybackState::Paused => {
                self.playback_state = PlaybackState::Playing;
                self.audio.telemetry().set_fade_scale(1.0);
                self.audio.send(AudioCommand::Resume);
                self.os_media
                    .update_playback(PlaybackState::Playing, self.position_ms);
                self.sync_tray_state();
            }
            PlaybackState::Stopped => {
                if let Some(id) = self.queue.current()
                    && let Some(t) = self.resolve_track(id)
                {
                    self.start_track(t, cx);
                    return;
                } else if !self.tracks.is_empty() {
                    let list = self.tracks.as_ref().clone();
                    self.play_tracks_at(&list, 0, cx);
                    return;
                }
            }
        }
        cx.notify();
    }

    pub fn next_track(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.queue.step_next()
            && let Some(t) = self.resolve_track(id)
        {
            self.start_track(t, cx);
        }
    }

    pub fn prev_track(&mut self, cx: &mut Context<Self>) {
        if self.position_ms > 3_000 {
            self.seek_ms(0, cx);
            return;
        }
        if let Some(id) = self.queue.step_prev()
            && let Some(t) = self.resolve_track(id)
        {
            self.start_track(t, cx);
        }
    }

    pub fn seek_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        if let Some(ref track) = self.active_track {
            let ms = ((track.duration_ms as f32) * ratio.clamp(0.0, 1.0)) as u64;
            self.seek_ms(ms, cx);
        }
    }

    pub fn seek_ms(&mut self, ms: u64, cx: &mut Context<Self>) {
        let clamped = if let Some(ref track) = self.active_track {
            let max_ms = track.duration_ms.saturating_sub(200);
            let c = ms.min(max_ms);
            self.audio.telemetry().set_position_ms(c, track.sample_rate);
            c
        } else {
            ms
        };
        self.position_ms = clamped;
        self.last_scrolled_lyric_idx = None;
        self.audio.send(AudioCommand::SeekMs(clamped));
        self.os_media.update_playback(self.playback_state, clamped);
        self.save_session();
        cx.notify();
    }

    pub fn set_volume(&mut self, vol: f32, cx: &mut Context<Self>) {
        let clamped = vol.clamp(0.0, 1.0);
        self.config.volume = clamped;
        self.config.muted = false;
        self.audio.send(AudioCommand::SetVolume(clamped));
        self.audio.send(AudioCommand::SetMuted(false));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.config.muted = !self.config.muted;
        self.audio.send(AudioCommand::SetMuted(self.config.muted));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        let enabled = self.queue.toggle_shuffle();
        self.config.shuffle = enabled;
        self.audio.send(AudioCommand::SetCrossfade {
            config: self.config.crossfade.clone(),
            shuffle_enabled: enabled,
        });
        self.preload_next_in_engine();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        let mode = self.queue.cycle_repeat();
        self.config.repeat = mode;
        self.preload_next_in_engine();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn cycle_replay_gain(&mut self, cx: &mut Context<Self>) {
        let next: ReplayGainMode = self.config.replay_gain_mode.cycle();
        self.set_replay_gain_mode(next, cx);
    }

    pub fn set_replay_gain_mode(&mut self, mode: ReplayGainMode, cx: &mut Context<Self>) {
        self.config.replay_gain_mode = mode;
        self.audio.send(AudioCommand::SetReplayGain {
            mode,
            preamp_db: self.config.replay_gain_preamp_db,
        });
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_replay_gain_preamp(&mut self, db: f32, cx: &mut Context<Self>) {
        let clamped = db.clamp(-6.0, 6.0);
        self.config.replay_gain_preamp_db = clamped;
        self.audio.send(AudioCommand::SetReplayGain {
            mode: self.config.replay_gain_mode,
            preamp_db: clamped,
        });
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn toggle_online_lyrics(&mut self, cx: &mut Context<Self>) {
        self.config.enable_online_lyrics = !self.config.enable_online_lyrics;
        let _ = self.config.save(&self.paths.config_file);
        if self.config.enable_online_lyrics
            && let Some(ref track) = self.active_track.clone()
            && self.active_lyrics == Lyrics::None
        {
            self.load_lyrics_for_track(track, cx);
        }
        cx.notify();
    }

    pub fn select_audio_device(&mut self, device_name: Option<String>, cx: &mut Context<Self>) {
        self.config.output_device = device_name.clone();
        self.audio.send(AudioCommand::SelectDevice(device_name));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn toggle_eq_popover(&mut self, cx: &mut Context<Self>) {
        self.show_eq_popover = !self.show_eq_popover;
        if self.show_eq_popover {
            self.show_signal_popover = false;
            self.show_sleep_popover = false;
        }
        cx.notify();
    }

    pub fn toggle_sleep_popover(&mut self, cx: &mut Context<Self>) {
        self.show_sleep_popover = !self.show_sleep_popover;
        if self.show_sleep_popover {
            self.show_eq_popover = false;
            self.show_signal_popover = false;
        }
        cx.notify();
    }

    pub fn set_sleep_timer_minutes(&mut self, mins: u64, cx: &mut Context<Self>) {
        self.sleep_timer = Some(SleepTimerState::Countdown {
            ends_at: Instant::now() + Duration::from_secs(mins * 60),
        });
        self.audio.telemetry().set_fade_scale(1.0);
        self.show_sleep_popover = false;
        self.preload_next_in_engine();
        cx.notify();
    }

    pub fn set_sleep_timer_end_of_track(&mut self, cx: &mut Context<Self>) {
        self.sleep_timer = Some(SleepTimerState::EndOfTrack);
        self.audio.telemetry().set_fade_scale(1.0);
        self.show_sleep_popover = false;
        self.preload_next_in_engine();
        cx.notify();
    }

    pub fn cancel_sleep_timer(&mut self, cx: &mut Context<Self>) {
        self.sleep_timer = None;
        self.audio.telemetry().set_fade_scale(1.0);
        self.show_sleep_popover = false;
        self.preload_next_in_engine();
        cx.notify();
    }

    pub fn sleep_timer_label(&self) -> Option<String> {
        match self.sleep_timer? {
            SleepTimerState::Countdown { ends_at } => {
                let secs = ends_at.saturating_duration_since(Instant::now()).as_secs();
                Some(format!("{:02}:{:02}", secs / 60, secs % 60))
            }
            SleepTimerState::EndOfTrack => Some("EOT".to_string()),
        }
    }

    pub fn cycle_ab_loop(&mut self, cx: &mut Context<Self>) {
        if self.active_track.is_none() {
            return;
        }
        let pos = self.position_ms;
        match self.ab_loop {
            None => {
                self.ab_loop = Some(AbLoop {
                    start_ms: pos,
                    end_ms: None,
                });
            }
            Some(AbLoop {
                start_ms,
                end_ms: None,
            }) => {
                if pos > start_ms.saturating_add(250) {
                    self.ab_loop = Some(AbLoop {
                        start_ms,
                        end_ms: Some(pos),
                    });
                    self.audio
                        .send(AudioCommand::SetAbLoop(Some((start_ms, pos))));
                } else {
                    self.ab_loop = None;
                    self.audio.send(AudioCommand::SetAbLoop(None));
                }
            }
            Some(AbLoop {
                end_ms: Some(_), ..
            }) => {
                self.ab_loop = None;
                self.audio.send(AudioCommand::SetAbLoop(None));
            }
        }
        cx.notify();
    }

    pub fn ab_loop_ratios(&self) -> Option<(f32, Option<f32>)> {
        let dur = self.active_track.as_ref()?.duration_ms;
        if dur == 0 {
            return None;
        }
        let ab = self.ab_loop?;
        let d = dur as f32;
        Some((
            (ab.start_ms as f32 / d).clamp(0.0, 1.0),
            ab.end_ms.map(|e| (e as f32 / d).clamp(0.0, 1.0)),
        ))
    }

    pub fn analyze_missing_loudness(&mut self, cx: &mut Context<Self>) {
        if self.loudness_rx.is_some() {
            return;
        }
        let Ok(tracks) = self
            .library
            .read(|db| db.query_tracks_missing_replay_gain())
        else {
            return;
        };
        if tracks.is_empty() {
            return;
        }
        let total = tracks.len();
        let (tx, rx) = crossbeam_channel::unbounded();
        self.loudness_rx = Some(rx);
        self.loudness_progress = Some(LoudnessProgress {
            completed: 0,
            total,
            finished: false,
        });
        let lib = self.library.clone();
        std::thread::spawn(move || {
            use rayon::prelude::*;
            use std::sync::atomic::{AtomicUsize, Ordering};

            let done = AtomicUsize::new(0);
            let measured: Vec<(Track, LoudnessTrackStats)> = tracks
                .into_par_iter()
                .filter_map(|track| {
                    let res = analyze_file_loudness(&track.path).ok();
                    let completed = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = tx.send(LoudnessProgress {
                        completed,
                        total,
                        finished: false,
                    });
                    res.map(|stats| (track, stats))
                })
                .collect();

            let mut groups: HashMap<(String, String), Vec<(TrackId, LoudnessTrackStats)>> =
                HashMap::new();
            for (track, stats) in measured {
                groups
                    .entry((track.album_artist.clone(), track.album.clone()))
                    .or_default()
                    .push((track.id, stats));
            }

            let mut updates = Vec::new();
            for (_, items) in groups {
                let stats_slice: Vec<LoudnessTrackStats> =
                    items.iter().map(|(_, s)| s.clone()).collect();
                let album_gain = compute_album_gain_db(&stats_slice);
                for (id, s) in items {
                    updates.push((id, s.track_gain_db, album_gain, s.sample_peak));
                }
            }

            if let Ok(mut db) = lib.write() {
                let _ = db.update_replay_gain_batch(&updates);
            }
            let _ = tx.send(LoudnessProgress {
                completed: total,
                total,
                finished: true,
            });
        });
        cx.notify();
    }

    pub fn analyze_track_loudness(&mut self, track: Track, cx: &mut Context<Self>) {
        if self.loudness_rx.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        self.loudness_rx = Some(rx);
        self.loudness_progress = Some(LoudnessProgress {
            completed: 0,
            total: 1,
            finished: false,
        });
        let lib = self.library.clone();
        std::thread::spawn(move || {
            if let Ok(stats) = analyze_file_loudness(&track.path)
                && let Ok(mut db) = lib.write()
            {
                let _ = db.update_replay_gain_batch(&[(
                    track.id,
                    stats.track_gain_db,
                    None,
                    stats.sample_peak,
                )]);
            }
            let _ = tx.send(LoudnessProgress {
                completed: 1,
                total: 1,
                finished: true,
            });
        });
        cx.notify();
    }

    pub fn set_eq_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.eq.enabled = enabled;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_eq_band(&mut self, index: usize, db: f32, cx: &mut Context<Self>) {
        if index < EQ_BAND_COUNT {
            self.config.eq.bands_db[index] = db.clamp(-12.0, 12.0);
            self.config.eq.active_preset = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn set_eq_preamp(&mut self, db: f32, cx: &mut Context<Self>) {
        self.config.eq.preamp_db = db.clamp(-12.0, 12.0);
        self.config.eq.active_preset = None;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn apply_eq_preset(&mut self, preset: &EqPreset, cx: &mut Context<Self>) {
        self.config.eq.enabled = true;
        self.config.eq.preamp_db = preset.preamp_db.clamp(-12.0, 12.0);
        self.config.eq.bands_db = preset.bands_db;
        self.config.eq.active_preset = Some(preset.name.clone());
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn reset_eq(&mut self, cx: &mut Context<Self>) {
        self.config.eq.preamp_db = 0.0;
        self.config.eq.bands_db = [0.0; EQ_BAND_COUNT];
        self.config.eq.active_preset = Some("Flat".to_string());
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn save_custom_eq_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.eq_preset_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.config
            .eq
            .custom_presets
            .retain(|p| !p.name.eq_ignore_ascii_case(&name));
        self.config.eq.custom_presets.push(EqPreset {
            name: name.clone(),
            preamp_db: self.config.eq.preamp_db,
            bands_db: self.config.eq.bands_db,
        });
        self.config.eq.active_preset = Some(name);
        self.eq_preset_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn delete_custom_eq_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        self.config
            .eq
            .custom_presets
            .retain(|p| !p.name.eq_ignore_ascii_case(name));
        if self
            .config
            .eq
            .active_preset
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(name))
        {
            self.config.eq.active_preset = None;
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_output_mode(&mut self, mode: OutputMode, cx: &mut Context<Self>) {
        self.config.output_mode = mode;
        self.audio.send(AudioCommand::SetOutputMode(mode));
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_crossfade_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.crossfade.enabled = enabled;
        self.audio.send(AudioCommand::SetCrossfade {
            config: self.config.crossfade.clone(),
            shuffle_enabled: self.config.shuffle,
        });
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_crossfade_duration(&mut self, secs: f32, cx: &mut Context<Self>) {
        self.config.crossfade.duration_secs = secs.clamp(1.0, 12.0);
        self.audio.send(AudioCommand::SetCrossfade {
            config: self.config.crossfade.clone(),
            shuffle_enabled: self.config.shuffle,
        });
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_crossfade_album_aware(&mut self, album_aware: bool, cx: &mut Context<Self>) {
        self.config.crossfade.album_aware = album_aware;
        self.audio.send(AudioCommand::SetCrossfade {
            config: self.config.crossfade.clone(),
            shuffle_enabled: self.config.shuffle,
        });
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_close_to_tray(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.close_to_tray = enabled;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_animated_gradient(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.enable_animated_gradient = enabled;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_visualizer_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.enable_visualizer = enabled;
        if !enabled {
            self.spectrum_bands = [0.0; SPECTRUM_BANDS];
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn request_mini_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mini_player_active {
            return;
        }
        if self.is_fullscreen {
            self.is_fullscreen = false;
            window.defer(cx, |win, _| win.toggle_fullscreen());
        }
        self.mini_player_active = true;

        let main_hwnd = self.raw_hwnd;
        let state_entity = cx.entity().clone();
        let displays = cx.displays();
        let mini_bounds = if let Some(primary) = displays.first() {
            let b = primary.bounds();
            let x = f32::from(b.origin.x) + f32::from(b.size.width) - 384.0;
            let y = f32::from(b.origin.y) + f32::from(b.size.height) - 164.0;
            gpui::Bounds::new(
                gpui::Point::new(gpui::px(x), gpui::px(y)),
                gpui::size(gpui::px(360.0), gpui::px(112.0)),
            )
        } else {
            gpui::Bounds::centered(None, gpui::size(gpui::px(360.0), gpui::px(112.0)), cx)
        };

        cx.defer(move |cx| {
            let opts = gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(mini_bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Orien Mini".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            };

            cx.open_window(opts, move |mini_win, cx| {
                mini_win.set_window_title("Orien Mini");
                cx.new(|cx| {
                    crate::views::mini_player::MiniPlayerView::new(
                        state_entity,
                        move |_w, _cx| {
                            orien_platform::show_and_focus_window(main_hwnd);
                        },
                        mini_win,
                        cx,
                    )
                })
            })
            .detach();

            orien_platform::hide_window(main_hwnd);
        });
        cx.notify();
    }

    pub fn update_window_bounds(&mut self, bounds: WindowBounds, cx: &mut Context<Self>) {
        let prev_maximized = self.config.window_bounds.maximized;
        match bounds {
            WindowBounds::Windowed(b) => {
                self.config.window_bounds.x = f32::from(b.origin.x);
                self.config.window_bounds.y = f32::from(b.origin.y);
                self.config.window_bounds.width = f32::from(b.size.width).max(640.0);
                self.config.window_bounds.height = f32::from(b.size.height).max(480.0);
                self.config.window_bounds.maximized = false;
                self.config.has_saved_window_bounds = true;
            }
            WindowBounds::Maximized(b) => {
                self.config.window_bounds.x = f32::from(b.origin.x);
                self.config.window_bounds.y = f32::from(b.origin.y);
                self.config.window_bounds.width = f32::from(b.size.width).max(640.0);
                self.config.window_bounds.height = f32::from(b.size.height).max(480.0);
                self.config.window_bounds.maximized = true;
                self.config.has_saved_window_bounds = true;
            }
            WindowBounds::Fullscreen(_) => return,
        }

        if prev_maximized != self.config.window_bounds.maximized {
            self._bounds_save_task = None;
            let _ = self.config.save(&self.paths.config_file);
        } else {
            self._bounds_save_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                let _ = this.update(cx, |s, _| {
                    let _ = s.config.save(&s.paths.config_file);
                });
            }));
        }
    }

    pub fn move_queue_item(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.queue.move_item(from, to);
        self.preload_next_in_engine();
        self.save_session();
        cx.notify();
    }

    pub fn open_create_playlist_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.playlist_modal_input
            .update(cx, |input, cx| input.clear(window, cx));
        let fh = self.playlist_modal_input.read(cx).focus_handle.clone();
        fh.focus(window, cx);
        self.playlist_modal = Some(PlaylistModalState::Create);
        cx.notify();
    }

    pub fn open_rename_playlist_modal(
        &mut self,
        id: PlaylistId,
        current_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = current_name.to_string();
        self.playlist_modal_input
            .update(cx, |input, cx| input.set_text(name, cx));
        let fh = self.playlist_modal_input.read(cx).focus_handle.clone();
        fh.focus(window, cx);
        self.playlist_modal = Some(PlaylistModalState::Rename { id });
        cx.notify();
    }

    pub fn open_save_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.queue.items().is_empty() {
            return;
        }
        self.playlist_modal_input
            .update(cx, |input, cx| input.clear(window, cx));
        let fh = self.playlist_modal_input.read(cx).focus_handle.clone();
        fh.focus(window, cx);
        self.playlist_modal = Some(PlaylistModalState::SaveQueue);
        cx.notify();
    }

    pub fn open_add_to_playlist_modal(
        &mut self,
        track_ids: Vec<TrackId>,
        summary: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filtered: Vec<TrackId> = track_ids.into_iter().filter(|id| id.0 > 0).collect();
        if filtered.is_empty() {
            return;
        }
        self.playlist_modal_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.playlist_modal = Some(PlaylistModalState::AddTracks {
            track_ids: filtered,
            summary,
        });
        cx.notify();
    }

    pub fn close_playlist_modal(&mut self, cx: &mut Context<Self>) {
        self.playlist_modal = None;
        cx.notify();
    }

    pub fn submit_playlist_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.playlist_modal.clone() else {
            return;
        };
        let raw_name = self.playlist_modal_input.read(cx).text().trim().to_string();
        if raw_name.is_empty() {
            return;
        }
        match mode {
            PlaylistModalState::Create => {
                let created_pid = self
                    .library
                    .write()
                    .ok()
                    .and_then(|db| db.create_playlist(&raw_name).ok());
                if let Some(pid) = created_pid {
                    self.playlist_modal = None;
                    self.reload_library_async(cx);
                    self.set_route(Route::PlaylistDetail(pid), cx);
                }
            }
            PlaylistModalState::Rename { id } => {
                let renamed = self
                    .library
                    .write()
                    .ok()
                    .is_some_and(|db| db.rename_playlist(id, &raw_name).is_ok());
                if renamed {
                    self.playlist_modal = None;
                    self.reload_library_async(cx);
                }
            }
            PlaylistModalState::SaveQueue => {
                let ids: Vec<TrackId> = self
                    .queue
                    .items()
                    .iter()
                    .copied()
                    .filter(|id| id.0 > 0)
                    .collect();
                let created_pid = if let Ok(mut db) = self.library.write()
                    && let Ok(pid) = db.create_playlist(&raw_name)
                {
                    let _ = db.add_tracks_to_playlist(pid, &ids);
                    Some(pid)
                } else {
                    None
                };
                if let Some(pid) = created_pid {
                    self.playlist_modal = None;
                    self.reload_library_async(cx);
                    self.set_route(Route::PlaylistDetail(pid), cx);
                }
            }
            PlaylistModalState::AddTracks { track_ids, .. } => {
                if let Ok(mut db) = self.library.write()
                    && let Ok(pid) = db.create_playlist(&raw_name)
                {
                    let _ = db.add_tracks_to_playlist(pid, &track_ids);
                    drop(db);
                    self.playlist_modal = None;
                    self.reload_library_async(cx);
                }
            }
        }
        self.playlist_modal_input
            .update(cx, |input, cx| input.clear(window, cx));
        cx.notify();
    }

    pub fn assign_tracks_to_playlist(&mut self, playlist_id: PlaylistId, cx: &mut Context<Self>) {
        let Some(PlaylistModalState::AddTracks { track_ids, .. }) = self.playlist_modal.take()
        else {
            return;
        };
        if let Ok(mut db) = self.library.write()
            && let Err(err) = db.add_tracks_to_playlist(playlist_id, &track_ids)
        {
            tracing::error!("failed to add tracks to playlist: {err}");
        }
        self.reload_library_async(cx);
        cx.notify();
    }

    pub fn delete_playlist(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        if let Ok(db) = self.library.write() {
            let _ = db.delete_playlist(id);
        }
        if self.route == Route::PlaylistDetail(id) {
            self.playlist_detail_tracks = Arc::new(Vec::new());
            self.set_route(Route::Tracks, cx);
        }
        self.reload_library_async(cx);
        cx.notify();
    }

    pub fn play_playlist(&mut self, cx: &mut Context<Self>) {
        let list: Vec<Track> = self
            .playlist_detail_tracks
            .iter()
            .map(|e| e.track.clone())
            .collect();
        if !list.is_empty() {
            self.play_tracks_at(&list, 0, cx);
        }
    }

    pub fn shuffle_playlist(&mut self, cx: &mut Context<Self>) {
        let list: Vec<Track> = self
            .playlist_detail_tracks
            .iter()
            .map(|e| e.track.clone())
            .collect();
        if !list.is_empty() {
            self.shuffle_play_tracks(&list, cx);
        }
    }

    pub fn move_playlist_item(
        &mut self,
        playlist_id: PlaylistId,
        from_idx: usize,
        to_idx: usize,
        cx: &mut Context<Self>,
    ) {
        if let Ok(mut db) = self.library.write() {
            let _ = db.move_playlist_item(playlist_id, from_idx, to_idx);
        }
        self.reload_library_async(cx);
    }

    pub fn remove_playlist_item(
        &mut self,
        playlist_id: PlaylistId,
        item_id: i64,
        cx: &mut Context<Self>,
    ) {
        if let Ok(mut db) = self.library.write() {
            let _ = db.remove_playlist_item(playlist_id, item_id);
        }
        self.reload_library_async(cx);
    }

    pub fn import_m3u_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_m3u_import_file() })
                .await;
            if let Some(path) = picked {
                let _ = this.update(cx, |s, cx| s.import_m3u_path(path, cx));
            }
        })
        .detach();
    }

    pub fn import_m3u_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let lib = self.library.clone();
        let artwork = self.artwork.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut db = lib.write()?;
                    import_m3u8(&mut db, &path, &artwork)
                })
                .await;
            if let Ok((pid, imported, skipped)) = res {
                let _ = this.update(cx, |s, cx| {
                    s.playlist_status_notice = Some(if skipped > 0 {
                        format!("Imported {imported} tracks ({skipped} missing)")
                    } else {
                        format!("Imported {imported} tracks")
                    });
                    s.reload_library_async(cx);
                    s.set_route(Route::PlaylistDetail(pid), cx);
                });
            }
        })
        .detach();
    }

    pub fn export_playlist_dialog(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        let name = self
            .playlists
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Playlist".to_string());
        let tracks: Vec<Track> = if self.route == Route::PlaylistDetail(id) {
            self.playlist_detail_tracks
                .iter()
                .map(|e| e.track.clone())
                .collect()
        } else {
            self.library
                .read(|db| db.get_playlist_tracks(id))
                .map(|entries| entries.into_iter().map(|e| e.track).collect())
                .unwrap_or_default()
        };
        cx.spawn(async move |this, cx| {
            let dialog_name = name.clone();
            let picked = cx
                .background_executor()
                .spawn(async move { pick_m3u_export_file(&dialog_name) })
                .await;
            if let Some(dest) = picked {
                let count = tracks.len();
                let res = cx
                    .background_executor()
                    .spawn(async move { export_m3u8(&name, &tracks, &dest) })
                    .await;
                if res.is_ok() {
                    let _ = this.update(cx, |s, cx| {
                        s.playlist_status_notice = Some(format!("Exported {count} tracks"));
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn open_track_tag_editor(
        &mut self,
        track: Track,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title_in = create_text_input(cx, "Track title");
        let artist_in = create_text_input(cx, "Artist");
        let album_artist_in = create_text_input(cx, "Album artist");
        let album_in = create_text_input(cx, "Album");
        let track_num_in = create_text_input(cx, "Track #");
        let disc_num_in = create_text_input(cx, "Disc #");
        let year_in = create_text_input(cx, "Year");
        let genre_in = create_text_input(cx, "Genre");

        title_in.update(cx, |i, cx| i.set_text(track.title.clone(), cx));
        artist_in.update(cx, |i, cx| i.set_text(track.artist.clone(), cx));
        album_artist_in.update(cx, |i, cx| i.set_text(track.album_artist.clone(), cx));
        album_in.update(cx, |i, cx| i.set_text(track.album.clone(), cx));
        if let Some(n) = track.track_number {
            track_num_in.update(cx, |i, cx| i.set_text(n.to_string(), cx));
        }
        if let Some(d) = track.disc_number {
            disc_num_in.update(cx, |i, cx| i.set_text(d.to_string(), cx));
        }
        if let Some(y) = track.year {
            year_in.update(cx, |i, cx| i.set_text(y.to_string(), cx));
        }
        if let Some(ref g) = track.genre {
            genre_in.update(cx, |i, cx| i.set_text(g.clone(), cx));
        }

        let fh = title_in.read(cx).focus_handle.clone();
        fh.focus(window, cx);

        let preview_art_path = self.artwork_path_for(&track, ArtSize::Large);
        let details = read_track_details(&track).ok();

        self.tag_editor = Some(TagEditorState {
            target: TagEditorTarget::Single(Box::new(track)),
            tab: TagEditorTab::Tags,
            title: title_in,
            artist: artist_in,
            album_artist: album_artist_in,
            album: album_in,
            track_number: track_num_in,
            disc_number: disc_num_in,
            year: year_in,
            genre: genre_in,
            artwork_edit: ArtworkEdit::Keep,
            preview_art_path,
            details,
            status_msg: None,
            saving: false,
        });
        cx.notify();
    }

    pub fn open_album_tag_editor(
        &mut self,
        tracks: Vec<Track>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(first) = tracks.first().cloned() else {
            return;
        };
        let title_in = create_text_input(cx, "Track title");
        let artist_in = create_text_input(cx, "Artist");
        let album_artist_in = create_text_input(cx, "Album artist");
        let album_in = create_text_input(cx, "Album");
        let track_num_in = create_text_input(cx, "Track #");
        let disc_num_in = create_text_input(cx, "Disc #");
        let year_in = create_text_input(cx, "Year");
        let genre_in = create_text_input(cx, "Genre");

        album_artist_in.update(cx, |i, cx| i.set_text(first.album_artist.clone(), cx));
        album_in.update(cx, |i, cx| i.set_text(first.album.clone(), cx));
        if let Some(y) = first.year {
            year_in.update(cx, |i, cx| i.set_text(y.to_string(), cx));
        }
        if let Some(ref g) = first.genre {
            genre_in.update(cx, |i, cx| i.set_text(g.clone(), cx));
        }

        let fh = album_in.read(cx).focus_handle.clone();
        fh.focus(window, cx);

        let preview_art_path = self.artwork_path_for(&first, ArtSize::Large);
        self.tag_editor = Some(TagEditorState {
            target: TagEditorTarget::Album { tracks },
            tab: TagEditorTab::Tags,
            title: title_in,
            artist: artist_in,
            album_artist: album_artist_in,
            album: album_in,
            track_number: track_num_in,
            disc_number: disc_num_in,
            year: year_in,
            genre: genre_in,
            artwork_edit: ArtworkEdit::Keep,
            preview_art_path,
            details: None,
            status_msg: None,
            saving: false,
        });
        cx.notify();
    }

    pub fn close_tag_editor(&mut self, cx: &mut Context<Self>) {
        self.tag_editor = None;
        cx.notify();
    }

    pub fn set_tag_editor_tab(&mut self, tab: TagEditorTab, cx: &mut Context<Self>) {
        if let Some(ref mut ed) = self.tag_editor {
            ed.tab = tab;
            cx.notify();
        }
    }

    pub fn select_tag_editor_artwork(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_artwork_image_file() })
                .await;
            if let Some(path) = picked {
                let _ = this.update(cx, |s, cx| {
                    if let Some(ref mut ed) = s.tag_editor {
                        ed.artwork_edit = ArtworkEdit::Replace(path.clone());
                        ed.preview_art_path = Some(path);
                        ed.status_msg = None;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn clear_tag_editor_artwork(&mut self, cx: &mut Context<Self>) {
        if let Some(ref mut ed) = self.tag_editor {
            ed.artwork_edit = ArtworkEdit::Remove;
            ed.preview_art_path = None;
            ed.status_msg = None;
            cx.notify();
        }
    }

    pub fn save_tag_editor(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut ed) = self.tag_editor else {
            return;
        };
        if ed.saving {
            return;
        }
        ed.saving = true;
        ed.status_msg = None;

        let target = ed.target.clone();
        let artwork_edit = ed.artwork_edit.clone();
        let title = ed.title.read(cx).text().to_string();
        let artist = ed.artist.read(cx).text().to_string();
        let album_artist = ed.album_artist.read(cx).text().to_string();
        let album = ed.album.read(cx).text().to_string();
        let track_number = ed.track_number.read(cx).text().trim().parse::<u32>().ok();
        let disc_number = ed.disc_number.read(cx).text().trim().parse::<u32>().ok();
        let year = ed.year.read(cx).text().trim().parse::<u32>().ok();
        let genre_str = ed.genre.read(cx).text().trim().to_string();
        let genre = if genre_str.is_empty() {
            None
        } else {
            Some(genre_str)
        };

        let active_path = self.active_track.as_ref().map(|t| t.path.clone());
        let touches_active = match (&target, active_path.as_ref()) {
            (TagEditorTarget::Single(t), Some(ap)) => &t.path == ap,
            (TagEditorTarget::Album { tracks }, Some(ap)) => tracks.iter().any(|t| &t.path == ap),
            _ => false,
        };
        let was_playing = self.playback_state == PlaybackState::Playing;
        let saved_pos = self.position_ms;
        if touches_active {
            self.audio.send(AudioCommand::PreloadNext { track: None });
            self.audio.send(AudioCommand::Stop);
        }

        let lib = self.library.clone();
        let artwork = self.artwork.clone();
        let target_paths: Vec<PathBuf> = match &target {
            TagEditorTarget::Single(t) => vec![t.path.clone()],
            TagEditorTarget::Album { tracks, .. } => {
                tracks.iter().map(|t| t.path.clone()).collect()
            }
        };

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let rows = match target {
                        TagEditorTarget::Single(t) => {
                            let row = write_track_tags(
                                &t.path,
                                &TrackTagUpdate {
                                    title,
                                    artist,
                                    album_artist,
                                    album,
                                    track_number,
                                    disc_number,
                                    year,
                                    genre,
                                },
                                &artwork_edit,
                                &artwork,
                            )?;
                            vec![row]
                        }
                        TagEditorTarget::Album { .. } => write_album_batch_tags(
                            &target_paths,
                            &AlbumTagUpdate {
                                album,
                                album_artist,
                                year,
                                genre,
                            },
                            &artwork_edit,
                            &artwork,
                        )?,
                    };
                    if let Ok(mut db) = lib.write() {
                        db.upsert_tracks_batch(&rows)?;
                    }
                    let refreshed_active = if let Some(ap) = active_path.filter(|_| touches_active)
                    {
                        lib.read(|db| db.find_track_by_normalized_path(&ap))?
                    } else {
                        None
                    };
                    Ok::<_, orien_library::LibraryError>(refreshed_active)
                })
                .await;

            let _ = this.update(cx, |s, cx| match result {
                Ok(refreshed_active) => {
                    s.tag_editor = None;
                    if let Some(updated_track) = refreshed_active {
                        s.restore_edited_active_track(updated_track, was_playing, saved_pos, cx);
                    }
                    s.reload_library_async(cx);
                    cx.notify();
                }
                Err(err) => {
                    if let Some(ref mut ed) = s.tag_editor {
                        ed.saving = false;
                        ed.status_msg = Some(format!("Failed to save tags: {err}"));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn embed_active_track_replay_gain(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut ed) = self.tag_editor else {
            return;
        };
        let TagEditorTarget::Single(ref track) = ed.target else {
            return;
        };
        let Some(track_gain) = track.replay_gain_track_db else {
            ed.status_msg = Some("No ReplayGain value computed for this track yet.".to_string());
            cx.notify();
            return;
        };
        if ed.saving {
            return;
        }
        ed.saving = true;
        ed.status_msg = None;

        let path = track.path.clone();
        let track_id = track.id;
        let album_gain = track.replay_gain_album_db;
        let peak = track.replay_gain_peak.unwrap_or(1.0);
        let touches_active = self.active_track.as_ref().is_some_and(|a| a.path == path);
        let was_playing = self.playback_state == PlaybackState::Playing;
        let saved_pos = self.position_ms;
        if touches_active {
            self.audio.send(AudioCommand::PreloadNext { track: None });
            self.audio.send(AudioCommand::Stop);
        }

        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { write_replay_gain_tags(&path, track_gain, album_gain, peak) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(ref mut ed) = s.tag_editor {
                    ed.saving = false;
                    match &res {
                        Ok(()) => {
                            ed.status_msg = Some("ReplayGain tags written to file.".to_string());
                        }
                        Err(err) => {
                            ed.status_msg = Some(format!("Failed to write ReplayGain: {err}"));
                        }
                    }
                }
                if res.is_ok()
                    && touches_active
                    && let Ok(Some(updated)) = lib.read(|db| db.get_track(track_id))
                {
                    s.restore_edited_active_track(updated, was_playing, saved_pos, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn restore_edited_active_track(
        &mut self,
        updated_track: Track,
        was_playing: bool,
        saved_pos: u64,
        cx: &mut Context<Self>,
    ) {
        let art = self.artwork_path_for(&updated_track, ArtSize::Large);
        self.os_media
            .update_metadata(Some(&updated_track), art.as_deref());
        self.active_track = Some(updated_track.clone());
        self.load_cover_hues(&updated_track, cx);
        if was_playing {
            self.playback_state = PlaybackState::Playing;
            self.audio.send(AudioCommand::PlayTrack {
                track: updated_track,
            });
            if saved_pos > 0 {
                self.audio.send(AudioCommand::SeekMs(saved_pos));
            }
        } else {
            self.playback_state = PlaybackState::Paused;
            self.audio.send(AudioCommand::LoadPaused {
                track: updated_track,
                position_ms: saved_pos,
            });
        }
        self.preload_next_in_engine();
        self.sync_tray_state();
    }

    pub fn handle_external_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut folders = Vec::new();
        let mut audio_files = Vec::new();
        let mut playlist_files = Vec::new();

        for p in paths {
            if p.is_dir() {
                folders.push(p);
            } else if p.is_file() {
                let is_m3u = p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8")
                });
                if is_m3u {
                    playlist_files.push(p);
                } else if is_audio_file(&p) {
                    audio_files.push(p);
                }
            }
        }

        for m3u in playlist_files {
            self.import_m3u_path(m3u, cx);
        }

        if !folders.is_empty() {
            let mut added_any = false;
            for folder in folders {
                if !self.config.library_roots.contains(&folder) {
                    self.config.library_roots.push(folder.clone());
                    added_any = true;
                }
                if let Ok(db) = self.library.write() {
                    let _ = db.add_root(&folder);
                }
            }
            if added_any {
                let _ = self.config.save(&self.paths.config_file);
            }
            self.restart_watcher();
            self.trigger_scan();
            cx.notify();
        }

        if !audio_files.is_empty() {
            let lib = self.library.clone();
            let artwork = self.artwork.clone();
            let mut next_id = self.next_ephemeral_id;
            self.next_ephemeral_id -= audio_files.len() as i64;

            cx.spawn(async move |this, cx| {
                let resolved = cx
                    .background_executor()
                    .spawn(async move {
                        let mut tracks = Vec::with_capacity(audio_files.len());
                        for path in audio_files {
                            if let Ok(Some(lib_track)) = lib.read(|db| db.get_track_by_path(&path))
                            {
                                tracks.push(lib_track);
                            } else if let Some(ephemeral) =
                                probe_single_track(&path, &artwork, TrackId(next_id))
                            {
                                next_id -= 1;
                                tracks.push(ephemeral);
                            }
                        }
                        tracks
                    })
                    .await;

                if !resolved.is_empty() {
                    let _ = this.update(cx, |s, cx| {
                        for t in &resolved {
                            if t.id.0 < 0 {
                                s.track_index.insert(t.id, t.clone());
                            }
                        }
                        s.play_tracks_at(&resolved, 0, cx);
                    });
                }
            })
            .detach();
        }
    }

    pub fn sync_tray_state(&self) {
        if let Some(ref tray) = self.tray {
            tray.set_playing(self.playback_state == PlaybackState::Playing);
            let tip = if let Some(ref t) = self.active_track {
                format!("Orien — {} - {}", t.artist, t.title)
            } else {
                "Orien".to_string()
            };
            tray.update_tooltip(&tip);
        }
    }

    pub fn toggle_queue_drawer(&mut self, cx: &mut Context<Self>) {
        self.show_queue = !self.show_queue;
        self.config.show_queue_drawer = self.show_queue;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn update_palette_search(&mut self, query: &str, cx: &mut Context<Self>) {
        let q = query.to_string();
        let lib = self.library.clone();
        self.palette_selected_index = 0;
        self.palette_scroll.set_offset(Point::default());

        self._search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
            if let Ok(results) = cx
                .background_executor()
                .spawn(async move { lib.read(|db| db.search_all(&q, 10)) })
                .await
            {
                let _ = this.update(cx, |s, cx| {
                    s.palette_results = results;
                    s.palette_selected_index = 0;
                    s.palette_scroll.set_offset(Point::default());
                    cx.notify();
                });
            }
        }));
    }

    pub fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_command_palette = true;
        self.palette_selected_index = 0;
        self.palette_scroll.set_offset(Point::default());
        let q = self.palette_input.read(cx).text().to_string();
        self.update_palette_search(&q, cx);
        let focus = self.palette_input.read(cx).focus_handle.clone();
        focus.focus(window, cx);
        cx.notify();
    }

    pub fn step_visual_frame(&mut self) -> bool {
        let active_view =
            !self.mini_player_active && (self.is_fullscreen || self.route == Route::NowPlaying);
        if !active_view {
            self.last_visual_frame = None;
            return false;
        }

        let now = Instant::now();
        let dt = self
            .last_visual_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(0.016);
        self.last_visual_frame = Some(now);

        let mut keep_animating = false;

        match (self.displayed_cover_hues, self.active_cover_hues) {
            (_, None) => {
                self.displayed_cover_hues = None;
            }
            (None, Some(target)) => {
                self.displayed_cover_hues = Some(target);
            }
            (Some(cur), Some(target)) => {
                let alpha = 1.0 - (-dt / 0.16).exp();
                let mut next = cur;
                let mut changed = false;
                for i in 0..2 {
                    let dh = (target[i].0 - cur[i].0 + 0.5).rem_euclid(1.0) - 0.5;
                    let ds = target[i].1 - cur[i].1;
                    if dh.abs() > 0.002 || ds.abs() > 0.002 {
                        next[i].0 = lerp_hue_circular(cur[i].0, target[i].0, alpha);
                        next[i].1 = cur[i].1 + ds * alpha;
                        changed = true;
                    } else {
                        next[i] = target[i];
                    }
                }
                self.displayed_cover_hues = Some(next);
                if changed {
                    keep_animating = true;
                }
            }
        }

        if self.config.enable_animated_gradient && self.playback_state == PlaybackState::Playing {
            self.gradient_phase = (self.gradient_phase + dt * 0.72) % std::f32::consts::TAU;
            keep_animating = true;
        }

        if self.config.enable_visualizer && self.playback_state == PlaybackState::Playing {
            let tap_sr = self.audio.drain_audio_tap(&mut self.tap_scratch);
            let has_new = !self.tap_scratch.is_empty();
            if has_new {
                let samples = std::mem::take(&mut self.tap_scratch);
                self.spectrum_analyzer.push_samples(&samples);
                self.tap_scratch = samples;
            }
            self.spectrum_bands = self.spectrum_analyzer.compute_bands_dt(tap_sr, has_new, dt);
            keep_animating = true;
        } else if self.spectrum_bands.iter().any(|&v| v > 0.0) {
            self.spectrum_bands = self.spectrum_analyzer.decay_step();
            keep_animating = true;
        }

        if !keep_animating {
            self.last_visual_frame = None;
        }
        keep_animating
    }

    pub fn signal_path(&self) -> SignalPath {
        self.audio.signal_path()
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;

                let ok = this.update(cx, |state, cx| {
                    let mut dirty = false;
                    if state.mini_player_active
                        || (!state.is_fullscreen && state.route != Route::NowPlaying)
                    {
                        let _ = state.audio.drain_audio_tap(&mut state.tap_scratch);
                    }

                    let rt_state = state.audio.telemetry().playback_state();
                    if rt_state != state.playback_state {
                        state.playback_state = rt_state;
                        state.sync_tray_state();
                        dirty = true;
                    }
                    if state.playback_state == PlaybackState::Playing {
                        let pos = state.audio.telemetry().position_ms();
                        if pos != state.position_ms {
                            state.position_ms = pos;
                            dirty = true;
                        }
                    }

                    if (state.is_fullscreen || state.route == Route::NowPlaying)
                        && let Lyrics::Synced(ref lines) = state.active_lyrics
                        && let Some(idx) =
                            lines.iter().rposition(|l| l.time_ms <= state.position_ms)
                        && state.last_scrolled_lyric_idx != Some(idx)
                    {
                        state.lyrics_scroll.scroll_to_item(idx);
                        state.last_scrolled_lyric_idx = Some(idx);
                        dirty = true;
                    }

                    while let Some(ev) = state.audio.try_recv_event() {
                        match ev {
                            EngineEvent::TrackStarted(id) => {
                                if state.active_track.as_ref().map(|t| t.id) != Some(id) {
                                    state.ab_loop = None;
                                    if state.queue.peek_next() == Some(id) {
                                        state.queue.advance();
                                    }
                                    if let Some(t) = state.resolve_track(id) {
                                        let art = state.artwork_path_for(&t, ArtSize::Large);
                                        state.os_media.update_metadata(Some(&t), art.as_deref());
                                        state.active_track = Some(t.clone());
                                        state.preload_next_in_engine();
                                        state.load_or_compute_waveform(&t, cx);
                                        state.load_lyrics_for_track(&t, cx);
                                        state.load_cover_hues(&t, cx);
                                        if t.id.0 > 0
                                            && let Ok(db) = state.library.write()
                                        {
                                            let _ = db.record_play(t.id);
                                        }
                                        state.sync_tray_state();
                                        state.save_session();
                                    }
                                }
                                dirty = true;
                            }
                            EngineEvent::PlaybackFinished => {
                                state.playback_state = PlaybackState::Stopped;
                                state.position_ms = 0;
                                state.ab_loop = None;
                                if matches!(state.sleep_timer, Some(SleepTimerState::EndOfTrack)) {
                                    state.sleep_timer = None;
                                    state.audio.telemetry().set_fade_scale(1.0);
                                }
                                state.os_media.update_playback(PlaybackState::Stopped, 0);
                                state.sync_tray_state();
                                dirty = true;
                            }
                            EngineEvent::DevicesUpdated(devices) => {
                                state.audio_devices = devices;
                                dirty = true;
                            }
                            EngineEvent::DeviceRecovered {
                                device_name,
                                paused,
                            } => {
                                state.audio_status_notice = Some(if paused {
                                    format!("Switched to {device_name} (paused)")
                                } else {
                                    format!("Switched to {device_name}")
                                });
                                if let Ok(devs) = AudioEngine::list_devices() {
                                    state.audio_devices = devs;
                                }
                                dirty = true;
                            }
                            EngineEvent::Error(err) => {
                                tracing::error!("audio engine error: {err}");
                            }
                        }
                    }

                    while let Ok(conflicts) = state.hotkey_conflict_rx.try_recv() {
                        state.hotkey_conflicts = conflicts;
                        dirty = true;
                    }

                    while let Ok(action) = state.hotkey_rx.try_recv() {
                        match action {
                            HotkeyAction::PlayPause => state.toggle_play_pause(cx),
                            HotkeyAction::NextTrack => state.next_track(cx),
                            HotkeyAction::PrevTrack => state.prev_track(cx),
                            HotkeyAction::Mute => state.toggle_mute(cx),
                            HotkeyAction::ToggleFavorite => {
                                if let Some(id) = state.active_track.as_ref().map(|t| t.id) {
                                    state.toggle_favorite(id, cx);
                                }
                            }
                            HotkeyAction::ToggleMiniPlayer => {
                                state.pending_mini_player_toggle = true;
                                dirty = true;
                            }
                        }
                    }

                    while let Ok(cmd) = state.os_cmd_rx.try_recv() {
                        match cmd {
                            OsMediaCommand::Play => {
                                if state.playback_state != PlaybackState::Playing {
                                    state.toggle_play_pause(cx);
                                }
                            }
                            OsMediaCommand::Pause => {
                                if state.playback_state == PlaybackState::Playing {
                                    state.toggle_play_pause(cx);
                                }
                            }
                            OsMediaCommand::Toggle => state.toggle_play_pause(cx),
                            OsMediaCommand::Next => state.next_track(cx),
                            OsMediaCommand::Previous => state.prev_track(cx),
                            OsMediaCommand::Stop => {
                                state.audio.send(AudioCommand::Stop);
                                state.playback_state = PlaybackState::Stopped;
                                state.position_ms = 0;
                                dirty = true;
                            }
                            OsMediaCommand::SeekToMs(ms) => state.seek_ms(ms, cx),
                        }
                    }

                    if let Some(SleepTimerState::Countdown { ends_at }) = state.sleep_timer {
                        let now = Instant::now();
                        if now >= ends_at {
                            state.sleep_timer = None;
                            if state.playback_state == PlaybackState::Playing {
                                state.playback_state = PlaybackState::Paused;
                                state.audio.send(AudioCommand::Pause);
                                state
                                    .os_media
                                    .update_playback(PlaybackState::Paused, state.position_ms);
                                state.sync_tray_state();
                            }
                            state.audio.telemetry().set_fade_scale(1.0);
                            dirty = true;
                        } else {
                            let rem = ends_at.duration_since(now).as_secs_f32();
                            let scale = if rem < 10.0 {
                                (rem / 10.0).clamp(0.0, 1.0)
                            } else {
                                1.0
                            };
                            state.audio.telemetry().set_fade_scale(scale);
                            dirty = true;
                        }
                    }

                    if let Some(ref rx) = state.loudness_rx {
                        let mut finished = false;
                        while let Ok(prog) = rx.try_recv() {
                            finished = prog.finished;
                            state.loudness_progress = Some(prog);
                            dirty = true;
                        }
                        if finished {
                            state.loudness_rx = None;
                            state.loudness_progress = None;
                            state.reload_library_async(cx);
                            dirty = true;
                        }
                    }

                    if let Some(ref rx) = state.scan_rx {
                        let mut finished = false;
                        while let Ok(prog) = rx.try_recv() {
                            finished = prog.finished;
                            state.scan_progress = Some(prog);
                            dirty = true;
                        }
                        if finished {
                            state.scan_rx = None;
                            state.scan_progress = None;
                            state.reload_library_async(cx);
                            dirty = true;
                        }
                    }

                    let mut fs_changed = false;
                    if let Some(ref rx) = state.fs_change_rx {
                        while rx.try_recv().is_ok() {
                            fs_changed = true;
                        }
                    }
                    if fs_changed {
                        state.trigger_scan();
                    }

                    if dirty {
                        cx.notify();
                    }
                });

                if ok.is_err() {
                    break;
                }
            }
        });
        self._tick_task = Some(task);
    }

    pub fn toggle_global_hotkeys(&mut self, cx: &mut Context<Self>) {
        self.config.hotkeys.enabled = !self.config.hotkeys.enabled;
        self.hotkey_bridge.apply(self.config.hotkeys.clone());
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn start_recording_hotkey(&mut self, action: HotkeyAction, cx: &mut Context<Self>) {
        self.recording_hotkey = Some(action);
        cx.notify();
    }

    pub fn cancel_recording_hotkey(&mut self, cx: &mut Context<Self>) {
        if self.recording_hotkey.take().is_some() {
            cx.notify();
        }
    }

    pub fn set_hotkey_binding(
        &mut self,
        action: HotkeyAction,
        binding: Option<HotkeyBinding>,
        cx: &mut Context<Self>,
    ) {
        self.config.hotkeys.set(action, binding);
        self.recording_hotkey = None;
        self.hotkey_bridge.apply(self.config.hotkeys.clone());
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn reset_hotkeys_to_default(&mut self, cx: &mut Context<Self>) {
        let enabled = self.config.hotkeys.enabled;
        self.config.hotkeys = GlobalHotkeysConfig {
            enabled,
            ..GlobalHotkeysConfig::default()
        };
        self.recording_hotkey = None;
        self.hotkey_bridge.apply(self.config.hotkeys.clone());
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn toggle_file_associations(&mut self, cx: &mut Context<Self>) {
        if self.file_assoc_registered {
            match unregister_file_associations() {
                Ok(()) => {
                    self.file_assoc_registered = false;
                    self.file_assoc_notice =
                        Some("Removed per-user Windows file associations.".to_string());
                }
                Err(e) => {
                    self.file_assoc_notice = Some(format!("Failed to unregister: {e}"));
                }
            }
        } else {
            match register_file_associations() {
                Ok(()) => {
                    self.file_assoc_registered = true;
                    self.file_assoc_notice = Some(
                        "Registered audio formats with Windows (Open With / Default Apps)."
                            .to_string(),
                    );
                }
                Err(e) => {
                    self.file_assoc_notice = Some(format!("Failed to register: {e}"));
                }
            }
        }
        cx.notify();
    }
}

fn extract_win32_hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

pub fn lerp_hue_circular(from: f32, to: f32, alpha: f32) -> f32 {
    let delta = (to - from + 0.5).rem_euclid(1.0) - 0.5;
    (from + delta * alpha.clamp(0.0, 1.0)).rem_euclid(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circular_hue_lerp_takes_shortest_arc() {
        let mid = lerp_hue_circular(0.95, 0.05, 0.5);
        assert!(mid < 0.02 || mid > 0.98, "expected ~0.0, got {mid}");

        let step = lerp_hue_circular(0.10, 0.30, 0.5);
        assert!((step - 0.20).abs() < 1e-5);
    }
}
