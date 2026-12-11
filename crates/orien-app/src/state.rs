use crossbeam_channel::{Receiver, Sender};
use gpui::{
    AppContext, Context, Entity, Pixels, Point, ScrollHandle, SharedString, Task,
    UniformListScrollHandle, Window, WindowBounds,
};
use orien_audio::{
    AudioCommand, AudioEngine, AudioMeter, EngineEvent, LoudnessTrackStats, OSCILLOSCOPE_SAMPLES,
    SPECTRUM_BANDS, SpectrumAnalyzer, analyze_file_loudness, compute_album_gain_db,
    compute_waveform_peaks, probe_output_capabilities,
};
use orien_core::{
    AbLoop, Album, AlbumId, AlbumSort, Artist, ArtistId, ArtistSort, AudioDeviceInfo,
    AudioMeterSnapshot, Bs2bPreset, BufferProfile, CachedLyrics, Config, DacCapabilities,
    DeviceAudioProfile, DitherMode, EQ_BAND_COUNT, EqMode, EqPreset, FolderEntry,
    GlobalHotkeysConfig, HotkeyAction, HotkeyBinding, LrcLibCandidate, Lyrics, LyricsSource,
    OutputMode, ParametricBand, ParametricFilterType, ParametricProfile, PlaybackQueue,
    PlaybackState, Playlist, PlaylistId, ReplayGainMode, ResamplerProfile, SavedIrProfile,
    ScrobbleProvider, SessionState, SignalPath, ThemeMode, Track, TrackId, VisualizerStyle,
    WAVEFORM_BINS, active_lyric_index, format_equalizer_apo_txt, parse_equalizer_apo_txt,
};
use orien_library::{
    AlbumTagUpdate, ArtSize, ArtworkCache, ArtworkEdit, AudioFileDetails, BatchTrackTagUpdate,
    LibraryService, LibraryWatcher, PlaylistEntry, ScanOptions, ScanPhase, ScanProgress,
    SearchResults, TrackSort, TrackTagUpdate, WatchBatch, apply_incremental_paths,
    candidate_to_lyrics, export_m3u8, import_m3u8, is_audio_file, load_lyrics_from_file,
    probe_single_track, read_track_details, resolve_lyrics_with_source, save_sidecar_lrc,
    save_sidecar_ttml, scan_library_incremental, search_lrclib, write_album_batch_tags,
    write_replay_gain_tags, write_selection_batch_tags, write_track_tags,
};
use orien_platform::{
    AppPaths, DiscordActivity, DiscordRpcBridge, GlobalHotkeyBridge, IpcCommand, OsMediaBridge,
    OsMediaCommand, ScrobbleTracker, SingleInstanceGuard, SystemTrayBridge, TaskbarBridge,
    TaskbarCommand, TrayCommand, UpdateCheckOutcome, UpdateReleaseInfo, apply_window_icon,
    check_for_updates, is_file_associations_registered, lastfm_get_session, lastfm_get_token,
    lookup_itunes_artwork_url, open_url_in_browser, pick_artwork_image_file, pick_eq_export_file,
    pick_eq_import_file, pick_ir_file, pick_lrc_import_file, pick_m3u_export_file,
    pick_m3u_import_file, pick_music_folder, register_file_associations, submit_lastfm_now_playing,
    submit_lastfm_scrobble, submit_listenbrainz_now_playing, submit_listenbrainz_scrobble,
    tray_channel, unix_now_secs, unregister_file_associations, validate_listenbrainz_token,
};
use orien_ui::{TextInput, Theme, create_text_input};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderQueueAction {
    PlayNow,
    PlayNext,
    Enqueue,
}

#[derive(Debug, Clone)]
pub struct LyricsSearchModalState {
    pub target_track: Track,
    pub loading: bool,
    pub error: Option<String>,
    pub results: Vec<LrcLibCandidate>,
    pub selected_index: Option<usize>,
    pub request_seq: u64,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateReleaseInfo),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DspPopoverTab {
    #[default]
    Equalizer,
    Spatial,
    Convolver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Audio,
    Library,
    Desktop,
    Hotkeys,
    Integrations,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::Audio,
        Self::Library,
        Self::Desktop,
        Self::Hotkeys,
        Self::Integrations,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Library => "Library",
            Self::Desktop => "Desktop",
            Self::Hotkeys => "Hotkeys",
            Self::Integrations => "Integrations",
        }
    }
}

#[derive(Debug, Clone)]
pub enum TagEditorTarget {
    Single(Box<Track>),
    Album {
        tracks: Vec<Track>,
    },
    Selection {
        tracks: Vec<Track>,
        initial_artist: String,
        initial_album_artist: String,
        initial_album: String,
        initial_year: String,
        initial_genre: String,
    },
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
    pub tracks: Vec<Track>,
    pub position: Point<Pixels>,
    pub playlist_removal: Option<(PlaylistId, Vec<i64>)>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaletteFilter {
    #[default]
    All,
    Tracks,
    Albums,
    Artists,
}

impl PaletteFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Tracks, Self::Albums, Self::Artists];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Tracks => "Tracks",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Tracks,
            Self::Tracks => Self::Albums,
            Self::Albums => Self::Artists,
            Self::Artists => Self::All,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::All => Self::Artists,
            Self::Tracks => Self::All,
            Self::Albums => Self::Tracks,
            Self::Artists => Self::Albums,
        }
    }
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
    pub taskbar: Option<TaskbarBridge>,
    pub taskbar_rx: Receiver<TaskbarCommand>,
    pub ipc_rx: Option<Receiver<IpcCommand>>,
    pub hotkey_bridge: GlobalHotkeyBridge,
    pub hotkey_rx: Receiver<HotkeyAction>,
    pub hotkey_conflict_rx: Receiver<HashMap<HotkeyAction, String>>,
    pub hotkey_conflicts: HashMap<HotkeyAction, String>,
    pub recording_hotkey: Option<HotkeyAction>,
    pub pending_mini_player_toggle: bool,
    pub file_assoc_registered: bool,
    pub file_assoc_notice: Option<String>,
    pub scrobble_tracker: ScrobbleTracker,
    pub scrobble_notice: Option<String>,
    pub lastfm_pending_token: Option<String>,
    pub pending_scrobbles: usize,
    pub discord_rpc: DiscordRpcBridge,
    pub discord_status_rx: Receiver<String>,
    pub discord_status: String,
    last_scrobble_tick: Instant,
    last_scrobble_flush: Instant,
    _single_instance: Option<SingleInstanceGuard>,
    pub raw_hwnd: Option<isize>,
    pub force_quit: bool,
    pub next_ephemeral_id: i64,
    pub queue: PlaybackQueue,

    pub route: Route,
    pub settings_tab: SettingsTab,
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
    pub view_filter_input: Entity<TextInput>,
    pub view_filter_query: String,
    pub selected_track_index: Option<usize>,
    pub selected_track_indices: BTreeSet<usize>,
    pub selection_anchor_index: Option<usize>,
    pub show_queue: bool,
    pub show_signal_popover: bool,
    pub show_eq_popover: bool,
    pub dsp_popover_tab: DspPopoverTab,
    pub show_sleep_popover: bool,
    pub show_command_palette: bool,
    pub show_shortcuts_modal: bool,
    pub show_update_modal: bool,
    pub update_dismissed: bool,
    pub update_state: UpdateUiState,
    pub context_menu: Option<TrackContextMenu>,

    pub sleep_timer: Option<SleepTimerState>,
    pub ab_loop: Option<AbLoop>,
    pub loudness_progress: Option<LoudnessProgress>,
    pub loudness_rx: Option<Receiver<LoudnessProgress>>,

    pub active_track: Option<Track>,
    pub active_waveform: Vec<u8>,
    pub active_lyrics: Lyrics,
    pub active_lyrics_source: LyricsSource,
    pub active_lyrics_offset_ms: i64,
    pub show_lyric_sublines: bool,
    pub lyrics_status_notice: Option<String>,
    pub lyrics_search_modal: Option<LyricsSearchModalState>,
    pub lyrics_search_input: Entity<TextInput>,
    pub active_cover_hues: Option<[(f32, f32); 2]>,
    pub displayed_cover_hues: Option<[(f32, f32); 2]>,
    pub gradient_phase: f32,
    pub spectrum_bands: [f32; SPECTRUM_BANDS],
    spectrum_analyzer: SpectrumAnalyzer,
    audio_meter: AudioMeter,
    pub meter_snapshot: AudioMeterSnapshot,
    pub osc_left: [f32; OSCILLOSCOPE_SAMPLES],
    pub osc_right: [f32; OSCILLOSCOPE_SAMPLES],
    tap_scratch: Vec<[f32; 2]>,
    mono_tap_scratch: Vec<f32>,
    last_visual_frame: Option<Instant>,
    pub mini_player_active: bool,
    pub lyrics_scroll: ScrollHandle,
    pub last_scrolled_lyric_idx: Option<usize>,
    pub playback_state: PlaybackState,
    pub position_ms: u64,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub device_capabilities: HashMap<String, DacCapabilities>,
    pub probing_dac_capabilities: bool,
    pub active_profile_device: Option<String>,
    pub audio_status_notice: Option<String>,
    pub scan_progress: Option<ScanProgress>,
    pub last_scan_summary: Option<ScanProgress>,
    pub scan_rx: Option<Receiver<ScanProgress>>,
    scan_cancel: Option<Arc<AtomicBool>>,
    pub fs_change_rx: Option<Receiver<WatchBatch>>,
    pub _watcher: Option<LibraryWatcher>,

    pub palette_input: Entity<TextInput>,
    pub eq_preset_input: Entity<TextInput>,
    pub lb_url_input: Entity<TextInput>,
    pub lb_token_input: Entity<TextInput>,
    pub lfm_key_input: Entity<TextInput>,
    pub lfm_secret_input: Entity<TextInput>,
    pub discord_client_id_input: Entity<TextInput>,
    pub playlist_modal: Option<PlaylistModalState>,
    pub playlist_modal_input: Entity<TextInput>,
    pub playlist_status_notice: Option<String>,
    pub tag_editor: Option<TagEditorState>,
    pub palette_results: SearchResults,
    pub palette_filter: PaletteFilter,
    pub palette_selected_index: usize,
    pub palette_scroll: ScrollHandle,
    pub track_list_scroll: UniformListScrollHandle,
    pub playlist_list_scroll: UniformListScrollHandle,
    _search_task: Option<Task<()>>,
    _bounds_save_task: Option<Task<()>>,
    _playlist_notice_task: Option<Task<()>>,
    _lyrics_notice_task: Option<Task<()>>,
    _tick_task: Option<Task<()>>,
}

pub fn schedule_toggle_fullscreen(window: &Window, cx: &gpui::App) {
    window
        .spawn(cx, async move |cx| {
            let _ = cx.update(|win, _| win.toggle_fullscreen());
        })
        .detach();
}

impl AppState {
    pub fn init(
        single_instance: Option<SingleInstanceGuard>,
        initial_paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let paths = AppPaths::resolve();
        let mut config = Config::load_or_default(&paths.config_file).unwrap_or_default();
        Theme::apply(config.theme_mode, window, cx);

        let audio_devices = AudioEngine::list_devices().unwrap_or_default();
        let startup_device =
            Self::resolve_device_name(config.output_device.as_deref(), &audio_devices);
        if config.enable_device_profiles
            && let Some(ref dev_name) = startup_device
        {
            if let Some(profile) = config.device_profiles.get(dev_name).cloned() {
                profile.apply_to_config(&mut config);
            } else if config.device_profiles.is_empty() {
                let seeded = DeviceAudioProfile::capture_from_config(&config);
                config.device_profiles.insert(dev_name.clone(), seeded);
                let _ = config.save(&paths.config_file);
            } else {
                let seeded = DeviceAudioProfile::safe_neutral(config.volume);
                seeded.apply_to_config(&mut config);
                config.device_profiles.insert(dev_name.clone(), seeded);
                let _ = config.save(&paths.config_file);
            }
        }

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
            config.dsp.clone(),
            config.output_mode,
            config.dither_mode,
            config.buffer_profile,
            config.resampler_profile,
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
        let (taskbar, taskbar_rx) = TaskbarBridge::attach(raw_hwnd, config.enable_taskbar_controls);
        let ipc_rx = single_instance.as_ref().map(|g| g.rx.clone());
        let (hotkey_bridge, hotkey_rx, hotkey_conflict_rx) =
            GlobalHotkeyBridge::start(config.hotkeys.clone());
        let (discord_rpc, discord_status_rx) = DiscordRpcBridge::start(config.discord_rpc.clone());
        let pending_scrobbles = library.read(|db| db.pending_scrobble_count()).unwrap_or(0);

        let mut queue = PlaybackQueue::new();
        queue.set_shuffle(config.shuffle);
        queue.set_repeat(config.repeat);

        let palette_input = create_text_input(cx, "Search tracks, albums, artists...");
        palette_input.update(cx, |input, _| {
            input.set_leading_icon(Some(orien_ui::Icon::Search))
        });
        let view_filter_input = create_text_input(cx, "Filter view (Ctrl+F)...");
        view_filter_input.update(cx, |input, _| {
            input.set_leading_icon(Some(orien_ui::Icon::Search))
        });
        let eq_preset_input = create_text_input(cx, "New preset name...");
        let playlist_modal_input = create_text_input(cx, "Playlist name...");
        let lyrics_search_input = create_text_input(cx, "Search artist & track title...");
        lyrics_search_input.update(cx, |input, _| {
            input.set_leading_icon(Some(orien_ui::Icon::Search))
        });

        let lb_url_input = create_text_input(cx, "https://api.listenbrainz.org");
        lb_url_input.update(cx, |i, cx| {
            i.set_text(config.scrobble.listenbrainz.api_url.clone(), cx);
        });
        let lb_token_input = create_text_input(cx, "ListenBrainz user token...");
        lb_token_input.update(cx, |i, cx| {
            i.set_masked(true);
            i.set_text(config.scrobble.listenbrainz.token.clone(), cx);
        });
        let lfm_key_input = create_text_input(cx, "Last.fm API key...");
        lfm_key_input.update(cx, |i, cx| {
            i.set_text(config.scrobble.lastfm.api_key.clone(), cx);
        });
        let lfm_secret_input = create_text_input(cx, "Last.fm API secret...");
        lfm_secret_input.update(cx, |i, cx| {
            i.set_masked(true);
            i.set_text(config.scrobble.lastfm.api_secret.clone(), cx);
        });
        let discord_client_id_input =
            create_text_input(cx, "Custom Discord Client ID (optional)...");
        discord_client_id_input.update(cx, |i, cx| {
            i.set_text(config.discord_rpc.client_id.clone(), cx);
        });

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
            taskbar,
            taskbar_rx,
            ipc_rx,
            hotkey_bridge,
            hotkey_rx,
            hotkey_conflict_rx,
            hotkey_conflicts: HashMap::new(),
            recording_hotkey: None,
            pending_mini_player_toggle: false,
            file_assoc_registered: is_file_associations_registered(),
            file_assoc_notice: None,
            scrobble_tracker: ScrobbleTracker::default(),
            scrobble_notice: None,
            lastfm_pending_token: None,
            pending_scrobbles,
            discord_rpc,
            discord_status_rx,
            discord_status: String::new(),
            last_scrobble_tick: Instant::now(),
            last_scrobble_flush: Instant::now(),
            _single_instance: single_instance,
            raw_hwnd,
            force_quit: false,
            next_ephemeral_id: -1,
            queue,
            route: Route::Tracks,
            settings_tab: SettingsTab::Audio,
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
            view_filter_input,
            view_filter_query: String::new(),
            selected_track_index: None,
            selected_track_indices: BTreeSet::new(),
            selection_anchor_index: None,
            show_queue: false,
            show_signal_popover: false,
            show_eq_popover: false,
            dsp_popover_tab: DspPopoverTab::Equalizer,
            show_sleep_popover: false,
            show_command_palette: false,
            show_shortcuts_modal: false,
            show_update_modal: false,
            update_dismissed: false,
            update_state: UpdateUiState::Idle,
            context_menu: None,
            sleep_timer: None,
            ab_loop: None,
            loudness_progress: None,
            loudness_rx: None,
            active_track: None,
            active_waveform: vec![32; WAVEFORM_BINS],
            active_lyrics: Lyrics::None,
            active_lyrics_source: LyricsSource::None,
            active_lyrics_offset_ms: 0,
            show_lyric_sublines: true,
            lyrics_status_notice: None,
            lyrics_search_modal: None,
            lyrics_search_input,
            active_cover_hues: None,
            displayed_cover_hues: None,
            gradient_phase: 0.0,
            spectrum_bands: [0.0; SPECTRUM_BANDS],
            spectrum_analyzer: SpectrumAnalyzer::new(),
            audio_meter: AudioMeter::new(),
            meter_snapshot: AudioMeterSnapshot::default(),
            osc_left: [0.0; OSCILLOSCOPE_SAMPLES],
            osc_right: [0.0; OSCILLOSCOPE_SAMPLES],
            tap_scratch: Vec::with_capacity(4096),
            mono_tap_scratch: Vec::with_capacity(4096),
            last_visual_frame: None,
            mini_player_active: false,
            lyrics_scroll: ScrollHandle::new(),
            last_scrolled_lyric_idx: None,
            playback_state: PlaybackState::Stopped,
            position_ms: 0,
            audio_devices,
            device_capabilities: HashMap::new(),
            probing_dac_capabilities: false,
            active_profile_device: startup_device,
            audio_status_notice: None,
            scan_progress: None,
            last_scan_summary: None,
            scan_rx: None,
            scan_cancel: None,
            fs_change_rx: None,
            _watcher: None,
            palette_input,
            eq_preset_input,
            lb_url_input,
            lb_token_input,
            lfm_key_input,
            lfm_secret_input,
            discord_client_id_input,
            playlist_modal: None,
            playlist_modal_input,
            playlist_status_notice: None,
            tag_editor: None,
            palette_results: SearchResults::default(),
            palette_filter: PaletteFilter::All,
            palette_selected_index: 0,
            palette_scroll: ScrollHandle::new(),
            track_list_scroll: UniformListScrollHandle::new(),
            playlist_list_scroll: UniformListScrollHandle::new(),
            _search_task: None,
            _bounds_save_task: None,
            _playlist_notice_task: None,
            _lyrics_notice_task: None,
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
        if state.pending_scrobbles > 0 {
            state.flush_scrobble_queue(cx);
        }
        state.start_ticker(cx);
        state.probe_dac_capabilities(cx);
        if state.config.update_check.check_on_startup {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = this.update(cx, |s, cx| s.check_for_updates_now(false, cx));
            })
            .detach();
        }
        state
    }

    pub fn reload_library_async(&self, cx: &mut Context<Self>) {
        let lib = self.library.clone();
        let sort = self.sort;
        let album_sort = self.config.album_sort;
        let artist_sort = self.config.artist_sort;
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
                        let albums = db.query_albums_sorted(album_sort, q)?;
                        let artists = db.query_artists_sorted(artist_sort)?;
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
        self.taskbar.take();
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
        self.trigger_scan_with_options(false);
    }

    pub fn trigger_force_full_scan(&mut self, cx: &mut Context<Self>) {
        self.trigger_scan_with_options(true);
        cx.notify();
    }

    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(ref cancel) = self.scan_cancel {
            cancel.store(true, Ordering::Release);
            if let Some(ref mut prog) = self.scan_progress {
                prog.phase = ScanPhase::Cancelled;
            }
            cx.notify();
        }
    }

    fn trigger_scan_with_options(&mut self, force_full: bool) {
        if self.scan_rx.is_some() {
            return;
        }
        let roots = self.config.library_roots.clone();
        if roots.is_empty() {
            return;
        }
        let (tx, rx): (Sender<ScanProgress>, Receiver<ScanProgress>) =
            crossbeam_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        self.scan_rx = Some(rx);
        self.scan_cancel = Some(cancel);
        self.scan_progress = Some(ScanProgress {
            phase: ScanPhase::Discovering,
            scanned: 0,
            total: 0,
            added_or_updated: 0,
            removed: 0,
            unchanged: 0,
            offline_roots: 0,
            elapsed_ms: 0,
            finished: false,
            cancelled: false,
        });

        let lib = self.library.clone();
        let artwork = self.artwork.clone();
        std::thread::Builder::new()
            .name("orien-scanner".to_string())
            .spawn(move || {
                let _ = scan_library_incremental(
                    &lib,
                    &artwork,
                    &roots,
                    ScanOptions { force_full },
                    &cancel_bg,
                    Some(&tx),
                );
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
        schedule_toggle_fullscreen(window, cx);
        cx.notify();
    }

    pub fn set_route(&mut self, route: Route, cx: &mut Context<Self>) {
        self.clear_track_selection();
        if self.route != route {
            self.view_filter_query.clear();
            self.view_filter_input
                .update(cx, |input, cx| input.set_text(String::new(), cx));
        }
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
        self.clear_track_selection();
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

    pub fn perform_folder_action(
        &mut self,
        dir: PathBuf,
        action: FolderQueueAction,
        cx: &mut Context<Self>,
    ) {
        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let Ok(tracks) = cx
                .background_executor()
                .spawn(async move { lib.read(|db| db.query_folder_tracks_recursive(&dir)) })
                .await
            else {
                return;
            };
            if tracks.is_empty() {
                return;
            }
            let _ = this.update(cx, |s, cx| {
                for t in &tracks {
                    s.track_index.entry(t.id).or_insert_with(|| t.clone());
                }
                let ids: Vec<TrackId> = tracks.iter().map(|t| t.id).collect();
                match action {
                    FolderQueueAction::PlayNow => s.play_tracks_at(&tracks, 0, cx),
                    FolderQueueAction::PlayNext => s.play_next_tracks(&ids, cx),
                    FolderQueueAction::Enqueue => s.enqueue_tracks(&ids, cx),
                }
            });
        })
        .detach();
    }

    pub fn open_shortcuts_modal(&mut self, cx: &mut Context<Self>) {
        self.show_shortcuts_modal = true;
        cx.notify();
    }

    pub fn close_shortcuts_modal(&mut self, cx: &mut Context<Self>) {
        self.show_shortcuts_modal = false;
        cx.notify();
    }

    pub fn active_track_list(&self) -> Arc<Vec<Track>> {
        match &self.route {
            Route::Tracks => self.filtered_tracks(&self.tracks),
            Route::AlbumDetail(_) => Arc::clone(&self.album_detail_tracks),
            Route::ArtistDetail(_) => Arc::clone(&self.artist_tracks),
            Route::Folders => self.filtered_tracks(&self.folder_tracks),
            Route::Favorites => self.filtered_tracks(&self.favorite_tracks),
            Route::RecentlyPlayed => self.filtered_tracks(&self.recent_tracks),
            Route::PlaylistDetail(_) => Arc::new(
                self.playlist_detail_tracks
                    .iter()
                    .map(|e| e.track.clone())
                    .collect(),
            ),
            _ => Arc::new(Vec::new()),
        }
    }

    pub fn any_text_input_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        [
            &self.palette_input,
            &self.view_filter_input,
            &self.eq_preset_input,
            &self.lb_url_input,
            &self.lb_token_input,
            &self.lfm_key_input,
            &self.lfm_secret_input,
            &self.discord_client_id_input,
            &self.playlist_modal_input,
            &self.lyrics_search_input,
        ]
        .into_iter()
        .any(|inp| inp.read(cx).focus_handle.is_focused(window))
    }

    pub fn clear_track_selection(&mut self) {
        self.selected_track_index = None;
        self.selected_track_indices.clear();
        self.selection_anchor_index = None;
    }

    pub fn select_track_row(&mut self, idx: usize, ctrl: bool, shift: bool, total: usize) {
        select_row_in_set(
            &mut self.selected_track_indices,
            &mut self.selected_track_index,
            &mut self.selection_anchor_index,
            idx,
            ctrl,
            shift,
            total,
        );
    }

    pub fn prepare_context_menu_selection(&mut self, idx: usize, total: usize) {
        prepare_context_menu_in_set(
            &mut self.selected_track_indices,
            &mut self.selected_track_index,
            &mut self.selection_anchor_index,
            idx,
            total,
        );
    }

    pub fn step_track_selection(
        &mut self,
        delta: isize,
        shift: bool,
        total: usize,
    ) -> Option<usize> {
        step_selection_in_set(
            &mut self.selected_track_indices,
            &mut self.selected_track_index,
            &mut self.selection_anchor_index,
            delta,
            shift,
            total,
        )
    }

    pub fn select_all_visible_tracks(&mut self, cx: &mut Context<Self>) {
        let len = self.active_track_list().len();
        if len == 0 {
            return;
        }
        self.selected_track_indices = (0..len).collect();
        self.selected_track_index = Some(0);
        self.selection_anchor_index = Some(0);
        cx.notify();
    }

    pub fn selected_tracks(&self) -> Vec<Track> {
        let list = self.active_track_list();
        if !self.selected_track_indices.is_empty() {
            return self
                .selected_track_indices
                .iter()
                .filter_map(|&i| list.get(i).cloned())
                .collect();
        }
        self.selected_track_index
            .and_then(|i| list.get(i).cloned())
            .into_iter()
            .collect()
    }

    pub fn selected_playlist_item_ids(&self) -> Vec<i64> {
        if !matches!(self.route, Route::PlaylistDetail(_)) {
            return Vec::new();
        }
        if !self.selected_track_indices.is_empty() {
            return self
                .selected_track_indices
                .iter()
                .filter_map(|&i| self.playlist_detail_tracks.get(i).map(|e| e.item_id))
                .collect();
        }
        self.selected_track_index
            .and_then(|i| self.playlist_detail_tracks.get(i).map(|e| e.item_id))
            .into_iter()
            .collect()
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
        self.on_track_playing_started(&track, cx);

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
        self.active_lyrics_source = LyricsSource::None;
        self.active_lyrics_offset_ms = 0;
        self.last_scrolled_lyric_idx = None;
        self.lyrics_scroll.set_offset(Point::default());
        let track_clone = track.clone();
        let track_id = track.id;
        let allow_online = self.config.enable_online_lyrics;
        let lib = self.library.clone();

        cx.spawn(async move |this, cx| {
            let entry = cx
                .background_executor()
                .spawn(async move {
                    if track_id.0 > 0
                        && let Ok(Some(cached)) =
                            lib.read(|db| db.get_cached_lyrics_entry(track_id))
                        && (cached.lyrics != Lyrics::None || !allow_online)
                    {
                        let ttml_exists = track_clone.path.with_extension("ttml").is_file();
                        let stale_for_ttml = ttml_exists
                            && !matches!(
                                cached.source,
                                LyricsSource::SidecarTtml | LyricsSource::Imported
                            );
                        if !stale_for_ttml {
                            return cached;
                        }
                    }
                    let (lyrics, source) = resolve_lyrics_with_source(&track_clone, allow_online);
                    let resolved = CachedLyrics {
                        lyrics,
                        source,
                        offset_ms: 0,
                    };
                    if track_id.0 > 0
                        && let Ok(db) = lib.write()
                    {
                        let _ = db.save_cached_lyrics_entry(track_id, &resolved);
                    }
                    resolved
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                    state.active_lyrics = entry.lyrics;
                    state.active_lyrics_source = entry.source;
                    state.active_lyrics_offset_ms = entry.offset_ms;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn toggle_lyric_sublines(&mut self, cx: &mut Context<Self>) {
        self.show_lyric_sublines = !self.show_lyric_sublines;
        cx.notify();
    }

    fn set_lyrics_status_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.lyrics_status_notice = Some(message);
        self._lyrics_notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |s, cx| {
                s.lyrics_status_notice = None;
                cx.notify();
            });
        }));
    }

    fn persist_active_lyrics_entry(&self, track_id: TrackId, entry: CachedLyrics) {
        if track_id.0 <= 0 {
            return;
        }
        if let Ok(db) = self.library.write() {
            let _ = db.save_cached_lyrics_entry(track_id, &entry);
        }
    }

    pub fn nudge_lyrics_offset(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        if !matches!(self.active_lyrics, Lyrics::Synced(_)) {
            return;
        }
        let new_offset = (self.active_lyrics_offset_ms + delta_ms).clamp(-30_000, 30_000);
        if new_offset == self.active_lyrics_offset_ms {
            return;
        }
        self.active_lyrics_offset_ms = new_offset;
        self.last_scrolled_lyric_idx = None;
        if let Some(track_id) = self.active_track.as_ref().map(|t| t.id)
            && track_id.0 > 0
            && let Ok(db) = self.library.write()
        {
            let _ = db.set_lyrics_offset(track_id, new_offset);
        }
        cx.notify();
    }

    pub fn reset_lyrics_offset(&mut self, cx: &mut Context<Self>) {
        if self.active_lyrics_offset_ms == 0 {
            return;
        }
        self.active_lyrics_offset_ms = 0;
        self.last_scrolled_lyric_idx = None;
        if let Some(track_id) = self.active_track.as_ref().map(|t| t.id)
            && track_id.0 > 0
            && let Ok(db) = self.library.write()
        {
            let _ = db.set_lyrics_offset(track_id, 0);
        }
        cx.notify();
    }

    pub fn open_lyrics_search_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(track) = self.active_track.clone() else {
            return;
        };
        let query = if track.artist.trim().is_empty() {
            track.title.clone()
        } else {
            format!("{} {}", track.artist.trim(), track.title.trim())
        };
        self.lyrics_search_input
            .update(cx, |input, cx| input.set_text(query, cx));
        let fh = self.lyrics_search_input.read(cx).focus_handle.clone();
        fh.focus(window, cx);
        self.lyrics_search_modal = Some(LyricsSearchModalState {
            target_track: track,
            loading: false,
            error: None,
            results: Vec::new(),
            selected_index: None,
            request_seq: 0,
        });
        self.run_lyrics_search(cx);
    }

    pub fn close_lyrics_search_modal(&mut self, cx: &mut Context<Self>) {
        self.lyrics_search_modal = None;
        cx.notify();
    }

    pub fn run_lyrics_search(&mut self, cx: &mut Context<Self>) {
        let query = self.lyrics_search_input.read(cx).text().trim().to_string();
        let Some(ref mut modal) = self.lyrics_search_modal else {
            return;
        };
        if query.is_empty() {
            modal.loading = false;
            modal.error = Some("Enter an artist or track title to search LRCLIB.".to_string());
            modal.results.clear();
            modal.selected_index = None;
            cx.notify();
            return;
        }
        modal.request_seq = modal.request_seq.wrapping_add(1);
        let req_seq = modal.request_seq;
        modal.loading = true;
        modal.error = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { search_lrclib(&query) })
                .await;
            let _ = this.update(cx, |state, cx| {
                let Some(ref mut modal) = state.lyrics_search_modal else {
                    return;
                };
                if modal.request_seq != req_seq {
                    return;
                }
                modal.loading = false;
                match res {
                    Ok(results) => {
                        modal.selected_index = (!results.is_empty()).then_some(0);
                        modal.results = results;
                        modal.error = None;
                    }
                    Err(err) => {
                        modal.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_lyrics_search_candidate(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(ref mut modal) = self.lyrics_search_modal
            && idx < modal.results.len()
        {
            modal.selected_index = Some(idx);
            cx.notify();
        }
    }

    pub fn apply_lyrics_search_candidate(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(ref modal) = self.lyrics_search_modal else {
            return;
        };
        let Some(candidate) = modal.results.get(idx).cloned() else {
            return;
        };
        let target_id = modal.target_track.id;
        let lyrics = candidate_to_lyrics(&candidate);
        if lyrics == Lyrics::None {
            self.set_lyrics_status_notice("Candidate has no text lyrics.".to_string(), cx);
            cx.notify();
            return;
        }
        let entry = CachedLyrics {
            lyrics: lyrics.clone(),
            source: LyricsSource::LrcLib,
            offset_ms: 0,
        };
        self.persist_active_lyrics_entry(target_id, entry);
        if self.active_track.as_ref().map(|t| t.id) == Some(target_id) {
            self.active_lyrics = lyrics;
            self.active_lyrics_source = LyricsSource::LrcLib;
            self.active_lyrics_offset_ms = 0;
            self.last_scrolled_lyric_idx = None;
            self.lyrics_scroll.set_offset(Point::default());
        }
        self.lyrics_search_modal = None;
        self.set_lyrics_status_notice("Applied lyrics from LRCLIB".to_string(), cx);
        cx.notify();
    }

    pub fn reload_local_lyrics(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.active_track.clone() else {
            return;
        };
        let track_id = track.id;
        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let entry = cx
                .background_executor()
                .spawn(async move {
                    let (lyrics, source) = resolve_lyrics_with_source(&track, false);
                    let entry = CachedLyrics {
                        lyrics,
                        source,
                        offset_ms: 0,
                    };
                    if track_id.0 > 0
                        && let Ok(db) = lib.write()
                    {
                        let _ = db.save_cached_lyrics_entry(track_id, &entry);
                    }
                    entry
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                    state.active_lyrics = entry.lyrics.clone();
                    state.active_lyrics_source = entry.source;
                    state.active_lyrics_offset_ms = entry.offset_ms;
                    state.last_scrolled_lyric_idx = None;
                    state.lyrics_scroll.set_offset(Point::default());
                    let msg = if entry.lyrics == Lyrics::None {
                        "No local lyrics found"
                    } else {
                        "Reloaded local lyrics"
                    };
                    state.set_lyrics_status_notice(msg.to_string(), cx);
                    state.lyrics_search_modal = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn import_lrc_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(track_id) = self.active_track.as_ref().map(|t| t.id) else {
            return;
        };
        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let path = pick_lrc_import_file()?;
                    Some(load_lyrics_from_file(&path))
                })
                .await;
            let Some(load_res) = res else {
                return;
            };
            let _ = this.update(cx, |state, cx| {
                match load_res {
                    Ok(lyrics) => {
                        let entry = CachedLyrics {
                            lyrics: lyrics.clone(),
                            source: LyricsSource::Imported,
                            offset_ms: 0,
                        };
                        if track_id.0 > 0
                            && let Ok(db) = lib.write()
                        {
                            let _ = db.save_cached_lyrics_entry(track_id, &entry);
                        }
                        if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                            state.active_lyrics = lyrics;
                            state.active_lyrics_source = LyricsSource::Imported;
                            state.active_lyrics_offset_ms = 0;
                            state.last_scrolled_lyric_idx = None;
                            state.lyrics_scroll.set_offset(Point::default());
                            state.set_lyrics_status_notice("Imported lyrics file".to_string(), cx);
                        }
                    }
                    Err(err) => {
                        state.set_lyrics_status_notice(err, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_active_lyrics_sidecar(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.active_track.clone() else {
            return;
        };
        if self.active_lyrics == Lyrics::None {
            return;
        }
        let track_id = track.id;
        let lyrics = self.active_lyrics.clone();
        let offset_ms = self.active_lyrics_offset_ms;
        let save_as_ttml = lyrics.has_rich_ttml();
        let baked_lyrics = match &lyrics {
            Lyrics::Synced(lines) if offset_ms != 0 => {
                Lyrics::Synced(lines.iter().map(|l| l.with_offset(offset_ms)).collect())
            }
            _ => lyrics.clone(),
        };
        let lib = self.library.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    if save_as_ttml {
                        save_sidecar_ttml(&track, &lyrics, offset_ms)
                    } else {
                        save_sidecar_lrc(&track, &lyrics, offset_ms)
                    }
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                match res {
                    Ok(_) => {
                        let new_source = if save_as_ttml {
                            LyricsSource::SidecarTtml
                        } else {
                            LyricsSource::SidecarLrc
                        };
                        let entry = CachedLyrics {
                            lyrics: baked_lyrics.clone(),
                            source: new_source,
                            offset_ms: 0,
                        };
                        if track_id.0 > 0
                            && let Ok(db) = lib.write()
                        {
                            let _ = db.save_cached_lyrics_entry(track_id, &entry);
                        }
                        if state.active_track.as_ref().map(|t| t.id) == Some(track_id) {
                            state.active_lyrics = baked_lyrics;
                            state.active_lyrics_source = new_source;
                            state.active_lyrics_offset_ms = 0;
                            state.last_scrolled_lyric_idx = None;
                            let notice = if save_as_ttml {
                                "Saved .ttml"
                            } else {
                                "Saved .lrc"
                            };
                            state.set_lyrics_status_notice(notice.to_string(), cx);
                        }
                    }
                    Err(err) => {
                        state.set_lyrics_status_notice(err, cx);
                    }
                }
                cx.notify();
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

    pub fn set_favorites_batch(
        &mut self,
        track_ids: &[TrackId],
        favorite: bool,
        cx: &mut Context<Self>,
    ) {
        let lib_ids: Vec<TrackId> = track_ids.iter().copied().filter(|id| id.0 > 0).collect();
        if lib_ids.is_empty() {
            return;
        }
        if let Ok(mut db) = self.library.write() {
            if db.set_favorites_batch(&lib_ids, favorite).is_err() {
                return;
            }
        } else {
            return;
        }
        for &id in &lib_ids {
            if let Some(t) = self.track_index.get_mut(&id) {
                t.is_favorite = favorite;
            }
            if let Some(ref mut active) = self.active_track
                && active.id == id
            {
                active.is_favorite = favorite;
            }
        }
        self.reload_library_async(cx);
        cx.notify();
    }

    pub fn play_selected_tracks(&mut self, tracks: &[Track], cx: &mut Context<Self>) {
        if !tracks.is_empty() {
            self.play_tracks_at(tracks, 0, cx);
        }
    }

    pub fn play_next_tracks(&mut self, track_ids: &[TrackId], cx: &mut Context<Self>) {
        if track_ids.is_empty() {
            return;
        }
        self.queue.play_next_batch(track_ids);
        self.preload_next_in_engine();
        self.save_session();
        cx.notify();
    }

    pub fn enqueue_tracks(&mut self, track_ids: &[TrackId], cx: &mut Context<Self>) {
        if track_ids.is_empty() {
            return;
        }
        self.queue.enqueue_batch(track_ids);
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
                self.discord_rpc.clear();
                self.sync_tray_state();
                self.save_session();
            }
            PlaybackState::Paused => {
                self.playback_state = PlaybackState::Playing;
                self.audio.telemetry().set_fade_scale(1.0);
                self.audio.send(AudioCommand::Resume);
                self.os_media
                    .update_playback(PlaybackState::Playing, self.position_ms);
                self.sync_discord_presence(cx);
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
        if self.playback_state == PlaybackState::Playing {
            self.sync_discord_presence(cx);
        }
        self.save_session();
        cx.notify();
    }

    pub fn set_volume(&mut self, vol: f32, cx: &mut Context<Self>) {
        let clamped = vol.clamp(0.0, 1.0);
        self.config.volume = clamped;
        self.config.muted = false;
        self.audio.send(AudioCommand::SetVolume(clamped));
        self.audio.send(AudioCommand::SetMuted(false));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.config.muted = !self.config.muted;
        self.audio.send(AudioCommand::SetMuted(self.config.muted));
        self.sync_active_device_profile();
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

    pub fn resolve_device_name(
        preferred: Option<&str>,
        devices: &[AudioDeviceInfo],
    ) -> Option<String> {
        if let Some(name) = preferred {
            if devices.is_empty() || devices.iter().any(|d| d.name == name) {
                return Some(name.to_string());
            }
            return devices
                .iter()
                .find(|d| d.is_default)
                .or_else(|| devices.first())
                .map(|d| d.name.clone())
                .or_else(|| Some(name.to_string()));
        }
        devices
            .iter()
            .find(|d| d.is_default)
            .or_else(|| devices.first())
            .map(|d| d.name.clone())
    }

    fn sync_active_device_profile(&mut self) {
        if !self.config.enable_device_profiles {
            return;
        }
        if let Some(ref dev_name) = self.active_profile_device {
            self.config.device_profiles.insert(
                dev_name.clone(),
                DeviceAudioProfile::capture_from_config(&self.config),
            );
        }
    }

    fn send_apply_device_profile(&self, reopen_device: bool) {
        self.audio.send(AudioCommand::ApplyDeviceProfile {
            device_name: self.config.output_device.clone(),
            reopen_device,
            volume: self.config.volume,
            muted: self.config.muted,
            eq: self.config.eq.clone(),
            dsp: self.config.dsp.clone(),
            dither_mode: self.config.dither_mode,
            buffer_profile: self.config.buffer_profile,
            resampler_profile: self.config.resampler_profile,
            output_mode: self.config.output_mode,
        });
    }

    fn activate_device_profile(
        &mut self,
        target_name: String,
        preferred_override: Option<Option<String>>,
        reopen_device: bool,
        hotplug_paused: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        if let Some(pref) = preferred_override {
            self.config.output_device = pref;
        }
        if !self.config.enable_device_profiles {
            self.active_profile_device = Some(target_name.clone());
            if reopen_device {
                self.audio.send(AudioCommand::SelectDevice(
                    self.config.output_device.clone(),
                ));
            }
            if let Some(paused) = hotplug_paused {
                self.audio_status_notice = Some(if paused {
                    self.discord_rpc.clear();
                    format!("Switched to {target_name} (paused)")
                } else {
                    format!("Switched to {target_name}")
                });
            }
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
            return;
        }

        if self.active_profile_device.as_deref() != Some(target_name.as_str()) {
            self.sync_active_device_profile();
        }

        let (profile, created_new) =
            if let Some(existing) = self.config.device_profiles.get(&target_name).cloned() {
                (existing, false)
            } else {
                let seeded = DeviceAudioProfile::safe_neutral(self.config.volume);
                self.config
                    .device_profiles
                    .insert(target_name.clone(), seeded.clone());
                (seeded, true)
            };

        profile.apply_to_config(&mut self.config);
        self.active_profile_device = Some(target_name.clone());
        self.send_apply_device_profile(reopen_device);

        self.audio_status_notice = Some(match (created_new, hotplug_paused) {
            (true, Some(true)) => {
                self.discord_rpc.clear();
                format!("Created safe profile for {target_name} (paused)")
            }
            (true, _) => format!("Created safe profile for {target_name}"),
            (false, Some(true)) => {
                self.discord_rpc.clear();
                format!("Loaded profile for {target_name} (paused)")
            }
            (false, _) => format!("Loaded profile for {target_name}"),
        });
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn select_audio_device(&mut self, device_name: Option<String>, cx: &mut Context<Self>) {
        if let Some(target_name) =
            Self::resolve_device_name(device_name.as_deref(), &self.audio_devices)
        {
            self.activate_device_profile(target_name, Some(device_name), true, None, cx);
        } else {
            self.config.output_device = device_name.clone();
            self.audio.send(AudioCommand::SelectDevice(device_name));
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn set_enable_device_profiles(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.enable_device_profiles = enabled;
        if enabled {
            let resolved = Self::resolve_device_name(
                self.config.output_device.as_deref(),
                &self.audio_devices,
            );
            if let Some(target_name) = resolved {
                self.active_profile_device = Some(target_name.clone());
                if let Some(existing) = self.config.device_profiles.get(&target_name).cloned() {
                    existing.apply_to_config(&mut self.config);
                    self.send_apply_device_profile(false);
                    self.audio_status_notice = Some(format!("Loaded profile for {target_name}"));
                } else {
                    self.sync_active_device_profile();
                }
            }
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn reset_device_profile(&mut self, device_name: &str, cx: &mut Context<Self>) {
        let neutral = DeviceAudioProfile::safe_neutral(self.config.volume);
        self.config
            .device_profiles
            .insert(device_name.to_string(), neutral.clone());
        if self.config.enable_device_profiles
            && self.active_profile_device.as_deref() == Some(device_name)
        {
            neutral.apply_to_config(&mut self.config);
            self.send_apply_device_profile(false);
            self.audio_status_notice = Some(format!("Reset profile for {device_name}"));
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn delete_device_profile(&mut self, device_name: &str, cx: &mut Context<Self>) {
        self.config.device_profiles.remove(device_name);
        if self.active_profile_device.as_deref() == Some(device_name) {
            self.audio_status_notice = Some(format!("Removed saved profile for {device_name}"));
        }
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

    pub fn analyze_tracks_loudness(&mut self, tracks: Vec<Track>, cx: &mut Context<Self>) {
        if self.loudness_rx.is_some() || tracks.is_empty() {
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
            let updates: Vec<(TrackId, f32, Option<f32>, f32)> = tracks
                .into_par_iter()
                .filter_map(|track| {
                    let res = analyze_file_loudness(&track.path).ok();
                    let completed = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = tx.send(LoudnessProgress {
                        completed,
                        total,
                        finished: false,
                    });
                    res.map(|s| (track.id, s.track_gain_db, None, s.sample_peak))
                })
                .collect();

            if !updates.is_empty()
                && let Ok(mut db) = lib.write()
            {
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

    pub fn set_eq_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.eq.enabled = enabled;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_eq_band(&mut self, index: usize, db: f32, cx: &mut Context<Self>) {
        if index < EQ_BAND_COUNT {
            self.config.eq.bands_db[index] = db.clamp(-12.0, 12.0);
            self.config.eq.active_preset = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn set_eq_preamp(&mut self, db: f32, cx: &mut Context<Self>) {
        self.config.eq.preamp_db = db.clamp(-12.0, 12.0);
        self.config.eq.active_preset = None;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn apply_eq_preset(&mut self, preset: &EqPreset, cx: &mut Context<Self>) {
        self.config.eq.enabled = true;
        self.config.eq.preamp_db = preset.preamp_db.clamp(-12.0, 12.0);
        self.config.eq.bands_db = preset.bands_db;
        self.config.eq.active_preset = Some(preset.name.clone());
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn reset_eq(&mut self, cx: &mut Context<Self>) {
        self.config.eq.preamp_db = 0.0;
        self.config.eq.bands_db = [0.0; EQ_BAND_COUNT];
        self.config.eq.active_preset = Some("Flat".to_string());
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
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
        self.sync_active_device_profile();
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
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_dsp_popover_tab(&mut self, tab: DspPopoverTab, cx: &mut Context<Self>) {
        self.dsp_popover_tab = tab;
        cx.notify();
    }

    pub fn set_eq_mode(&mut self, mode: EqMode, cx: &mut Context<Self>) {
        self.config.eq.mode = mode;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_parametric_preamp(&mut self, db: f32, cx: &mut Context<Self>) {
        self.config.eq.parametric_preamp_db = db.clamp(-24.0, 12.0);
        self.config.eq.active_parametric_profile = None;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn add_parametric_band(&mut self, cx: &mut Context<Self>) {
        self.config.eq.enabled = true;
        self.config.eq.mode = EqMode::Parametric;
        self.config.eq.parametric_bands.push(ParametricBand {
            enabled: true,
            filter_type: ParametricFilterType::Peaking,
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.41,
        });
        self.config.eq.active_parametric_profile = None;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn remove_parametric_band(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.config.eq.parametric_bands.len() {
            self.config.eq.parametric_bands.remove(idx);
            self.config.eq.active_parametric_profile = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn toggle_parametric_band(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(band) = self.config.eq.parametric_bands.get_mut(idx) {
            band.enabled = !band.enabled;
            self.config.eq.active_parametric_profile = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn cycle_parametric_band_type(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(band) = self.config.eq.parametric_bands.get_mut(idx) {
            band.filter_type = band.filter_type.cycle();
            if !band.filter_type.uses_gain() {
                band.gain_db = 0.0;
            }
            self.config.eq.active_parametric_profile = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn nudge_parametric_band_freq(&mut self, idx: usize, factor: f32, cx: &mut Context<Self>) {
        if let Some(band) = self.config.eq.parametric_bands.get_mut(idx) {
            band.freq_hz = (band.freq_hz * factor).round().clamp(20.0, 20_000.0);
            self.config.eq.active_parametric_profile = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn nudge_parametric_band_gain(
        &mut self,
        idx: usize,
        delta_db: f32,
        cx: &mut Context<Self>,
    ) {
        if let Some(band) = self.config.eq.parametric_bands.get_mut(idx)
            && band.filter_type.uses_gain()
        {
            band.gain_db = ((band.gain_db + delta_db) * 2.0).round() * 0.5;
            band.gain_db = band.gain_db.clamp(-24.0, 24.0);
            self.config.eq.active_parametric_profile = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn nudge_parametric_band_q(&mut self, idx: usize, delta_q: f32, cx: &mut Context<Self>) {
        if let Some(band) = self.config.eq.parametric_bands.get_mut(idx) {
            band.q = (((band.q + delta_q) * 10.0).round() / 10.0).clamp(0.1, 20.0);
            self.config.eq.active_parametric_profile = None;
            self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
            self.sync_active_device_profile();
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn reset_parametric_eq(&mut self, cx: &mut Context<Self>) {
        self.config.eq.parametric_preamp_db = 0.0;
        self.config.eq.parametric_bands.clear();
        self.config.eq.active_parametric_profile = None;
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn apply_parametric_profile(
        &mut self,
        profile: &ParametricProfile,
        cx: &mut Context<Self>,
    ) {
        self.config.eq.enabled = true;
        self.config.eq.mode = EqMode::Parametric;
        self.config.eq.parametric_preamp_db = profile.preamp_db.clamp(-24.0, 12.0);
        self.config.eq.parametric_bands = profile.bands.clone();
        self.config.eq.active_parametric_profile = Some(profile.name.clone());
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn save_parametric_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.eq_preset_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.config
            .eq
            .parametric_profiles
            .retain(|p| !p.name.eq_ignore_ascii_case(&name));
        self.config.eq.parametric_profiles.push(ParametricProfile {
            name: name.clone(),
            preamp_db: self.config.eq.parametric_preamp_db,
            bands: self.config.eq.parametric_bands.clone(),
        });
        self.config.eq.active_parametric_profile = Some(name);
        self.eq_preset_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn delete_parametric_profile(&mut self, name: &str, cx: &mut Context<Self>) {
        self.config
            .eq
            .parametric_profiles
            .retain(|p| !p.name.eq_ignore_ascii_case(name));
        if self
            .config
            .eq
            .active_parametric_profile
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(name))
        {
            self.config.eq.active_parametric_profile = None;
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn import_parametric_eq_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_eq_import_file() })
                .await;
            if let Some(path) = picked {
                let _ = this.update(cx, |s, cx| s.import_parametric_eq_path(&path, cx));
            }
        })
        .detach();
    }

    pub fn import_parametric_eq_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let raw = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                self.audio_status_notice = Some(format!("EQ import failed: {err}"));
                cx.notify();
                return;
            }
        };
        let (preamp_db, bands) = match parse_equalizer_apo_txt(&raw) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.audio_status_notice = Some(err);
                cx.notify();
                return;
            }
        };
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Imported")
            .to_string();

        self.config
            .eq
            .parametric_profiles
            .retain(|p| !p.name.eq_ignore_ascii_case(&name));
        self.config.eq.parametric_profiles.push(ParametricProfile {
            name: name.clone(),
            preamp_db,
            bands: bands.clone(),
        });
        self.config.eq.enabled = true;
        self.config.eq.mode = EqMode::Parametric;
        self.config.eq.parametric_preamp_db = preamp_db;
        self.config.eq.parametric_bands = bands;
        self.config.eq.active_parametric_profile = Some(name.clone());
        self.audio_status_notice = Some(format!(
            "Imported '{}' ({} bands)",
            name,
            self.config.eq.parametric_bands.len()
        ));
        self.audio.send(AudioCommand::SetEq(self.config.eq.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn export_parametric_eq_dialog(&mut self, cx: &mut Context<Self>) {
        let default_name = self
            .config
            .eq
            .active_parametric_profile
            .clone()
            .unwrap_or_else(|| "orien-parametric-eq".to_string());
        let content = format_equalizer_apo_txt(
            self.config.eq.parametric_preamp_db,
            &self.config.eq.parametric_bands,
        );
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_eq_export_file(&default_name) })
                .await;
            if let Some(path) = picked {
                let res = std::fs::write(&path, content);
                let _ = this.update(cx, |s, cx| {
                    s.audio_status_notice = Some(match res {
                        Ok(()) => format!("Exported EQ to {}", path.display()),
                        Err(e) => format!("EQ export failed: {e}"),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn set_dsp_bypass_all(&mut self, bypass: bool, cx: &mut Context<Self>) {
        self.config.dsp.bypass_all = bypass;
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_bs2b_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.dsp.bs2b.enabled = enabled;
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_bs2b_preset(&mut self, preset: Bs2bPreset, cx: &mut Context<Self>) {
        self.config.dsp.bs2b.enabled = true;
        self.config.dsp.bs2b.preset = preset;
        if let Some((hz, db)) = preset.params() {
            self.config.dsp.bs2b.cutoff_hz = hz;
            self.config.dsp.bs2b.feed_db = db;
        }
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_bs2b_cutoff_hz(&mut self, cutoff_hz: u32, cx: &mut Context<Self>) {
        self.config.dsp.bs2b.enabled = true;
        self.config.dsp.bs2b.preset = Bs2bPreset::Custom;
        self.config.dsp.bs2b.cutoff_hz = cutoff_hz.clamp(300, 2_000);
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_bs2b_feed_db(&mut self, feed_db: f32, cx: &mut Context<Self>) {
        self.config.dsp.bs2b.enabled = true;
        self.config.dsp.bs2b.preset = Bs2bPreset::Custom;
        self.config.dsp.bs2b.feed_db = feed_db.clamp(1.0, 15.0);
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_mono_downmix(&mut self, mono: bool, cx: &mut Context<Self>) {
        self.config.dsp.mono_downmix = mono;
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_stereo_balance(&mut self, balance: f32, cx: &mut Context<Self>) {
        let clamped = balance.clamp(-1.0, 1.0);
        self.config.dsp.balance = if clamped.abs() < 0.025 { 0.0 } else { clamped };
        self.sync_dsp_change(cx);
    }

    fn sync_dsp_change(&mut self, cx: &mut Context<Self>) {
        self.audio
            .send(AudioCommand::SetDsp(self.config.dsp.clone()));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_convolver_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.dsp.convolver.enabled = enabled;
        self.sync_dsp_change(cx);
    }

    pub fn pick_convolver_ir_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_ir_file() })
                .await;
            if let Some(path) = picked {
                let _ = this.update(cx, |s, cx| s.load_convolver_ir_path(path, None, cx));
            }
        })
        .detach();
    }

    pub fn load_convolver_ir_path(
        &mut self,
        path: PathBuf,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let derived_name = name.filter(|n| !n.trim().is_empty()).or_else(|| {
            path.file_stem()
                .or_else(|| path.file_name())
                .map(|s| s.to_string_lossy().to_string())
        });
        self.config.dsp.convolver.ir_path = Some(path);
        self.config.dsp.convolver.ir_name = derived_name;
        self.config.dsp.convolver.enabled = true;
        self.sync_dsp_change(cx);
    }

    pub fn clear_convolver_ir(&mut self, cx: &mut Context<Self>) {
        self.config.dsp.convolver.enabled = false;
        self.config.dsp.convolver.ir_path = None;
        self.config.dsp.convolver.ir_name = None;
        self.sync_dsp_change(cx);
    }

    pub fn set_convolver_auto_normalize(&mut self, auto_normalize: bool, cx: &mut Context<Self>) {
        self.config.dsp.convolver.auto_normalize = auto_normalize;
        self.sync_dsp_change(cx);
    }

    pub fn set_convolver_gain_db(&mut self, gain_db: f32, cx: &mut Context<Self>) {
        let clamped = gain_db.clamp(-18.0, 18.0);
        self.config.dsp.convolver.gain_db = if clamped.abs() < 0.15 { 0.0 } else { clamped };
        self.sync_dsp_change(cx);
    }

    pub fn set_convolver_wet_mix(&mut self, wet_mix: f32, cx: &mut Context<Self>) {
        self.config.dsp.convolver.wet_mix = wet_mix.clamp(0.0, 1.0);
        self.sync_dsp_change(cx);
    }

    pub fn save_current_ir_profile(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.config.dsp.convolver.ir_path.clone() else {
            return;
        };
        let name = self
            .config
            .dsp
            .convolver
            .display_name()
            .unwrap_or_else(|| "Impulse Response".to_string());
        if let Some(existing) = self
            .config
            .saved_ir_profiles
            .iter_mut()
            .find(|p| p.path == path)
        {
            existing.name = name;
        } else {
            self.config
                .saved_ir_profiles
                .push(SavedIrProfile { name, path });
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn apply_saved_ir_profile(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(profile) = self.config.saved_ir_profiles.get(idx).cloned() {
            self.load_convolver_ir_path(profile.path, Some(profile.name), cx);
        }
    }

    pub fn delete_saved_ir_profile(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.config.saved_ir_profiles.len() {
            self.config.saved_ir_profiles.remove(idx);
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn set_output_mode(&mut self, mode: OutputMode, cx: &mut Context<Self>) {
        self.config.output_mode = mode;
        self.audio.send(AudioCommand::SetOutputMode(mode));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_dither_mode(&mut self, mode: DitherMode, cx: &mut Context<Self>) {
        self.config.dither_mode = mode;
        self.audio.send(AudioCommand::SetDitherMode(mode));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_buffer_profile(&mut self, profile: BufferProfile, cx: &mut Context<Self>) {
        self.config.buffer_profile = profile;
        self.audio.send(AudioCommand::SetBufferProfile(profile));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_resampler_profile(&mut self, profile: ResamplerProfile, cx: &mut Context<Self>) {
        self.config.resampler_profile = profile;
        self.audio.send(AudioCommand::SetResamplerProfile(profile));
        self.sync_active_device_profile();
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn probe_dac_capabilities(&mut self, cx: &mut Context<Self>) {
        if self.probing_dac_capabilities {
            return;
        }
        self.probing_dac_capabilities = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let caps = cx
                .background_executor()
                .spawn(async move { probe_output_capabilities() })
                .await;
            let _ = this.update(cx, |state, cx| {
                for (name, cap) in caps {
                    if let Some(existing) = state.device_capabilities.get_mut(&name) {
                        if cap.exclusive_available || !existing.exclusive_available {
                            *existing = cap;
                        } else if cap.shared_sample_rate.is_some() {
                            existing.shared_sample_rate = cap.shared_sample_rate;
                            existing.shared_bit_depth = cap.shared_bit_depth;
                        }
                    } else {
                        state.device_capabilities.insert(name, cap);
                    }
                }
                state.probing_dac_capabilities = false;
                cx.notify();
            });
        })
        .detach();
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
            self.osc_left = [0.0; OSCILLOSCOPE_SAMPLES];
            self.osc_right = [0.0; OSCILLOSCOPE_SAMPLES];
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_visualizer_style(&mut self, style: VisualizerStyle, cx: &mut Context<Self>) {
        if self.config.visualizer_style != style {
            self.config.visualizer_style = style;
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn cycle_visualizer_style(&mut self, cx: &mut Context<Self>) {
        let next = self.config.visualizer_style.cycle();
        self.set_visualizer_style(next, cx);
    }

    pub fn set_show_now_playing_meters(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.show_now_playing_meters != enabled {
            self.config.show_now_playing_meters = enabled;
            let _ = self.config.save(&self.paths.config_file);
            cx.notify();
        }
    }

    pub fn request_mini_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mini_player_active {
            return;
        }
        if self.is_fullscreen {
            self.is_fullscreen = false;
            schedule_toggle_fullscreen(window, cx);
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

        cx.spawn(async move |_, cx| {
            cx.update(|cx| {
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
                            move || {
                                orien_platform::show_and_focus_window(main_hwnd);
                            },
                            mini_win,
                            cx,
                        )
                    })
                })
                .detach();
            });

            orien_platform::hide_window(main_hwnd);
        })
        .detach();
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

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        self.queue.clear();
        self.preload_next_in_engine();
        self.save_session();
        cx.notify();
    }

    pub fn remove_queue_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        if self.queue.remove_at(idx).is_some() {
            self.preload_next_in_engine();
            self.save_session();
            cx.notify();
        }
    }

    pub fn insert_tracks_in_queue(
        &mut self,
        idx: usize,
        track_ids: &[TrackId],
        cx: &mut Context<Self>,
    ) {
        if track_ids.is_empty() {
            return;
        }
        self.queue.insert_batch_at(idx, track_ids);
        self.preload_next_in_engine();
        self.save_session();
        cx.notify();
    }

    pub fn clear_upcoming_queue(&mut self, cx: &mut Context<Self>) {
        if self.queue.clear_upcoming() > 0 {
            self.preload_next_in_engine();
            self.save_session();
            cx.notify();
        }
    }

    pub fn shuffle_remaining_queue(&mut self, cx: &mut Context<Self>) {
        if self.queue.shuffle_remaining() {
            self.preload_next_in_engine();
            self.save_session();
            cx.notify();
        }
    }

    pub fn deduplicate_queue(&mut self, cx: &mut Context<Self>) {
        if self.queue.deduplicate() > 0 {
            self.preload_next_in_engine();
            self.save_session();
            cx.notify();
        }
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
        self.remove_playlist_items(playlist_id, vec![item_id], cx);
    }

    pub fn remove_playlist_items(
        &mut self,
        playlist_id: PlaylistId,
        item_ids: Vec<i64>,
        cx: &mut Context<Self>,
    ) {
        if item_ids.is_empty() {
            return;
        }
        if let Ok(mut db) = self.library.write() {
            let _ = db.remove_playlist_items(playlist_id, &item_ids);
        }
        self.clear_track_selection();
        self.reload_library_async(cx);
        cx.notify();
    }

    fn set_playlist_status_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.playlist_status_notice = Some(message);
        self._playlist_notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |s, cx| {
                s.playlist_status_notice = None;
                cx.notify();
            });
        }));
    }

    pub fn add_tracks_to_playlist_direct(
        &mut self,
        playlist_id: PlaylistId,
        playlist_name: &str,
        track_ids: &[TrackId],
        cx: &mut Context<Self>,
    ) {
        let valid: Vec<TrackId> = track_ids.iter().copied().filter(|id| id.0 > 0).collect();
        if valid.is_empty() {
            return;
        }
        let added = self
            .library
            .write()
            .ok()
            .and_then(|mut db| db.add_tracks_to_playlist(playlist_id, &valid).ok())
            .unwrap_or(0);
        if added > 0 {
            let noun = if added == 1 { "track" } else { "tracks" };
            self.set_playlist_status_notice(format!("Added {added} {noun} to {playlist_name}"), cx);
            self.reload_library_async(cx);
            cx.notify();
        }
    }

    pub fn deduplicate_playlist(&mut self, playlist_id: PlaylistId, cx: &mut Context<Self>) {
        let removed = self
            .library
            .write()
            .ok()
            .and_then(|mut db| db.deduplicate_playlist(playlist_id).ok())
            .unwrap_or(0);
        if removed > 0 {
            let noun = if removed == 1 {
                "duplicate"
            } else {
                "duplicates"
            };
            self.set_playlist_status_notice(format!("Removed {removed} {noun}"), cx);
            self.clear_track_selection();
            self.reload_library_async(cx);
            cx.notify();
        }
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
                    let msg = if skipped > 0 {
                        format!("Imported {imported} tracks ({skipped} missing)")
                    } else {
                        format!("Imported {imported} tracks")
                    };
                    s.set_playlist_status_notice(msg, cx);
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
                        s.set_playlist_status_notice(format!("Exported {count} tracks"), cx);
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

    pub fn open_selection_tag_editor(
        &mut self,
        tracks: Vec<Track>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(first) = tracks.first().cloned() else {
            return;
        };
        let initial_artist = uniform_string(tracks.iter().map(|t| t.artist.as_str()));
        let initial_album_artist = uniform_string(tracks.iter().map(|t| t.album_artist.as_str()));
        let initial_album = uniform_string(tracks.iter().map(|t| t.album.as_str()));
        let initial_year = uniform_opt_string(tracks.iter().map(|t| t.year.map(|y| y.to_string())));
        let initial_genre = uniform_opt_string(
            tracks
                .iter()
                .map(|t| t.genre.as_deref().map(str::to_string)),
        );

        let title_in = create_text_input(cx, "Track title");
        let artist_in = create_text_input(cx, "Artist (mixed — leave blank to keep)");
        let album_artist_in = create_text_input(cx, "Album artist (mixed — leave blank to keep)");
        let album_in = create_text_input(cx, "Album (mixed — leave blank to keep)");
        let track_num_in = create_text_input(cx, "Track #");
        let disc_num_in = create_text_input(cx, "Disc #");
        let year_in = create_text_input(cx, "Year (mixed — leave blank to keep)");
        let genre_in = create_text_input(cx, "Genre (mixed — leave blank to keep)");

        artist_in.update(cx, |i, cx| i.set_text(initial_artist.clone(), cx));
        album_artist_in.update(cx, |i, cx| i.set_text(initial_album_artist.clone(), cx));
        album_in.update(cx, |i, cx| i.set_text(initial_album.clone(), cx));
        year_in.update(cx, |i, cx| i.set_text(initial_year.clone(), cx));
        genre_in.update(cx, |i, cx| i.set_text(initial_genre.clone(), cx));

        let fh = artist_in.read(cx).focus_handle.clone();
        fh.focus(window, cx);

        let all_same_art = tracks.iter().all(|t| t.art_hash == first.art_hash);
        let preview_art_path = if all_same_art {
            self.artwork_path_for(&first, ArtSize::Large)
        } else {
            None
        };

        self.tag_editor = Some(TagEditorState {
            target: TagEditorTarget::Selection {
                tracks,
                initial_artist,
                initial_album_artist,
                initial_album,
                initial_year,
                initial_genre,
            },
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
            (TagEditorTarget::Album { tracks }, Some(ap))
            | (TagEditorTarget::Selection { tracks, .. }, Some(ap)) => {
                tracks.iter().any(|t| &t.path == ap)
            }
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
            TagEditorTarget::Album { tracks } | TagEditorTarget::Selection { tracks, .. } => {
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
                        TagEditorTarget::Selection {
                            initial_artist,
                            initial_album_artist,
                            initial_album,
                            initial_year,
                            initial_genre,
                            ..
                        } => {
                            let cur_year = year.map(|y| y.to_string()).unwrap_or_default();
                            let cur_genre = genre.clone().unwrap_or_default();
                            let batch = BatchTrackTagUpdate {
                                artist: if artist.trim() != initial_artist.trim() {
                                    Some(artist)
                                } else {
                                    None
                                },
                                album_artist: if album_artist.trim() != initial_album_artist.trim()
                                {
                                    Some(album_artist)
                                } else {
                                    None
                                },
                                album: if album.trim() != initial_album.trim() {
                                    Some(album)
                                } else {
                                    None
                                },
                                year: if cur_year.trim() != initial_year.trim() {
                                    Some(year)
                                } else {
                                    None
                                },
                                genre: if cur_genre.trim() != initial_genre.trim() {
                                    Some(genre)
                                } else {
                                    None
                                },
                            };
                            write_selection_batch_tags(
                                &target_paths,
                                &batch,
                                &artwork_edit,
                                &artwork,
                            )?
                        }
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
        self.palette_filter = PaletteFilter::All;
        self.palette_selected_index = 0;
        self.palette_scroll.set_offset(Point::default());
        let q = self.palette_input.read(cx).text().to_string();
        self.update_palette_search(&q, cx);
        let focus = self.palette_input.read(cx).focus_handle.clone();
        focus.focus(window, cx);
        cx.notify();
    }

    pub fn set_palette_filter(&mut self, filter: PaletteFilter, cx: &mut Context<Self>) {
        if self.palette_filter != filter {
            self.palette_filter = filter;
            self.palette_selected_index = 0;
            self.palette_scroll.set_offset(Point::default());
            cx.notify();
        }
    }

    pub fn cycle_palette_filter(&mut self, backward: bool, cx: &mut Context<Self>) {
        let next = if backward {
            self.palette_filter.prev()
        } else {
            self.palette_filter.next()
        };
        self.set_palette_filter(next, cx);
    }

    pub fn step_visual_frame(&mut self) -> bool {
        let now_playing_active =
            !self.mini_player_active && (self.is_fullscreen || self.route == Route::NowPlaying);
        let meters_active =
            self.show_signal_popover || (now_playing_active && self.config.show_now_playing_meters);
        let visualizer_active = now_playing_active && self.config.enable_visualizer;
        if !now_playing_active && !self.show_signal_popover {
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

        if now_playing_active {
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

            if self.config.enable_animated_gradient && self.playback_state == PlaybackState::Playing
            {
                self.gradient_phase = (self.gradient_phase + dt * 0.72) % std::f32::consts::TAU;
                keep_animating = true;
            }
        }

        let need_tap =
            (meters_active || visualizer_active) && self.playback_state == PlaybackState::Playing;
        if need_tap {
            let tap_sr = self.audio.drain_audio_tap(&mut self.tap_scratch);
            let has_new = !self.tap_scratch.is_empty();
            if meters_active || self.config.visualizer_style == VisualizerStyle::StereoOscilloscope
            {
                self.meter_snapshot =
                    self.audio_meter
                        .process_frames(&self.tap_scratch, tap_sr, dt);
                if self.config.visualizer_style == VisualizerStyle::StereoOscilloscope {
                    self.audio_meter
                        .oscilloscope_slices(&mut self.osc_left, &mut self.osc_right);
                }
            }
            if visualizer_active
                && self.config.visualizer_style != VisualizerStyle::StereoOscilloscope
            {
                if has_new {
                    self.mono_tap_scratch.clear();
                    self.mono_tap_scratch
                        .extend(self.tap_scratch.iter().map(|&[l, r]| (l + r) * 0.5));
                    self.spectrum_analyzer.push_samples(&self.mono_tap_scratch);
                }
                self.spectrum_bands = self.spectrum_analyzer.compute_bands_dt(tap_sr, has_new, dt);
            }
            keep_animating = true;
        } else {
            if self.spectrum_bands.iter().any(|&v| v > 0.0) {
                self.spectrum_bands = self.spectrum_analyzer.decay_step();
                keep_animating = true;
            }
            if self.meter_snapshot.peak_l_db > -59.5
                || self.meter_snapshot.peak_r_db > -59.5
                || self.meter_snapshot.peak_hold_l_db > -59.5
                || self.meter_snapshot.peak_hold_r_db > -59.5
                || self.meter_snapshot.momentary_lufs > -69.5
                || self.osc_left.iter().any(|&s| s.abs() > 0.002)
            {
                self.meter_snapshot = self.audio_meter.decay_step(dt);
                self.audio_meter
                    .oscilloscope_slices(&mut self.osc_left, &mut self.osc_right);
                keep_animating = true;
            }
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
                    if !state.show_signal_popover
                        && (state.mini_player_active
                            || (!state.is_fullscreen && state.route != Route::NowPlaying))
                    {
                        let _ = state.audio.drain_audio_tap(&mut state.tap_scratch);
                    }

                    let now = Instant::now();
                    let dt_ms = now
                        .saturating_duration_since(state.last_scrobble_tick)
                        .as_millis() as u64;
                    state.last_scrobble_tick = now;

                    let rt_state = state.audio.telemetry().playback_state();
                    if rt_state != state.playback_state {
                        state.playback_state = rt_state;
                        state.sync_tray_state();
                        if rt_state == PlaybackState::Playing {
                            state.sync_discord_presence(cx);
                        } else {
                            state.discord_rpc.clear();
                        }
                        dirty = true;
                    }
                    if state.playback_state == PlaybackState::Playing {
                        let pos = state.audio.telemetry().position_ms();
                        if pos != state.position_ms {
                            state.position_ms = pos;
                            dirty = true;
                        }
                        if let Some(listened_at) = state.scrobble_tracker.tick_playing(dt_ms)
                            && let Some(track) = state.active_track.clone()
                        {
                            state.enqueue_track_scrobble(&track, listened_at, cx);
                        }
                    }

                    if state.pending_scrobbles > 0
                        && now.saturating_duration_since(state.last_scrobble_flush)
                            >= Duration::from_secs(60)
                    {
                        state.last_scrobble_flush = now;
                        state.flush_scrobble_queue(cx);
                    }

                    while let Ok(rpc_status) = state.discord_status_rx.try_recv() {
                        if state.discord_status != rpc_status {
                            state.discord_status = rpc_status;
                            dirty = true;
                        }
                    }

                    if (state.is_fullscreen || state.route == Route::NowPlaying)
                        && let Lyrics::Synced(ref lines) = state.active_lyrics
                        && !lines.is_empty()
                    {
                        let idx = active_lyric_index(
                            lines,
                            state.position_ms,
                            state.active_lyrics_offset_ms,
                        );
                        if state.last_scrolled_lyric_idx != Some(idx) {
                            state.lyrics_scroll.scroll_to_item(idx);
                            state.last_scrolled_lyric_idx = Some(idx);
                            dirty = true;
                        }
                    }

                    while let Some(ev) = state.audio.try_recv_event() {
                        match ev {
                            EngineEvent::TrackStarted(id) => {
                                let matches_queue = state.queue.current() == Some(id)
                                    || state.queue.peek_next() == Some(id);
                                if matches_queue
                                    && state.active_track.as_ref().map(|t| t.id) != Some(id)
                                {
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
                                        state.on_track_playing_started(&t, cx);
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
                                state.scrobble_tracker.reset();
                                state.discord_rpc.clear();
                                state.sync_tray_state();
                                dirty = true;
                            }
                            EngineEvent::DevicesUpdated(devices) => {
                                state.audio_devices = devices;
                                state.probe_dac_capabilities(cx);
                                if state.config.enable_device_profiles
                                    && state.config.output_device.is_none()
                                    && state.config.output_mode == OutputMode::Exclusive
                                    && state.playback_state != PlaybackState::Playing
                                    && let Some(def) =
                                        Self::resolve_device_name(None, &state.audio_devices)
                                    && state.active_profile_device.as_deref() != Some(def.as_str())
                                {
                                    state.activate_device_profile(def, None, false, None, cx);
                                }
                                dirty = true;
                            }
                            EngineEvent::DeviceRecovered {
                                device_name,
                                paused,
                            } => {
                                if let Ok(devs) = AudioEngine::list_devices() {
                                    state.audio_devices = devs;
                                }
                                if state.config.enable_device_profiles
                                    && state.active_profile_device.as_deref()
                                        != Some(device_name.as_str())
                                {
                                    state.activate_device_profile(
                                        device_name,
                                        None,
                                        false,
                                        Some(paused),
                                        cx,
                                    );
                                } else {
                                    state.audio_status_notice = Some(if paused {
                                        state.discord_rpc.clear();
                                        format!("Switched to {device_name} (paused)")
                                    } else {
                                        format!("Switched to {device_name}")
                                    });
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

                    while let Ok(cmd) = state.taskbar_rx.try_recv() {
                        match cmd {
                            TaskbarCommand::Prev => state.prev_track(cx),
                            TaskbarCommand::PlayPause => state.toggle_play_pause(cx),
                            TaskbarCommand::Next => state.next_track(cx),
                        }
                    }

                    let dur_ms = state
                        .active_track
                        .as_ref()
                        .map(|t| t.duration_ms)
                        .unwrap_or(0);
                    let tb_state = state.playback_state;
                    let tb_pos = state.position_ms;
                    if let Some(ref mut taskbar) = state.taskbar {
                        taskbar.update_playback(tb_state, tb_pos, dur_ms);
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
                        let mut finished_prog: Option<ScanProgress> = None;
                        while let Ok(prog) = rx.try_recv() {
                            if prog.finished {
                                finished_prog = Some(prog.clone());
                            }
                            state.scan_progress = Some(prog);
                            dirty = true;
                        }
                        if let Some(summary) = finished_prog {
                            let changed = summary.added_or_updated > 0 || summary.removed > 0;
                            state.last_scan_summary = Some(summary);
                            state.scan_rx = None;
                            state.scan_progress = None;
                            state.scan_cancel = None;
                            if changed {
                                state.reload_library_async(cx);
                            }
                            dirty = true;
                        }
                    }

                    let mut need_full_walk = false;
                    let mut changed_paths: Vec<PathBuf> = Vec::new();
                    if let Some(ref rx) = state.fs_change_rx {
                        while let Ok(batch) = rx.try_recv() {
                            if batch.full_rescan_needed {
                                need_full_walk = true;
                            }
                            changed_paths.extend(batch.changed_paths);
                        }
                    }
                    if need_full_walk {
                        state.trigger_scan();
                    } else if !changed_paths.is_empty() && state.scan_rx.is_none() {
                        let lib = state.library.clone();
                        let artwork = state.artwork.clone();
                        let roots = state.config.library_roots.clone();
                        cx.spawn(async move |this, cx| {
                            if let Ok((up, rm)) = cx
                                .background_executor()
                                .spawn(async move {
                                    apply_incremental_paths(&lib, &artwork, &roots, &changed_paths)
                                })
                                .await
                                && (up > 0 || rm > 0)
                            {
                                let _ = this.update(cx, |s, cx| s.reload_library_async(cx));
                            }
                        })
                        .detach();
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

    pub fn set_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.settings_tab != tab {
            self.settings_tab = tab;
            self.recording_hotkey = None;
            cx.notify();
        }
    }

    pub fn set_taskbar_controls_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.enable_taskbar_controls = enabled;
        let dur_ms = self
            .active_track
            .as_ref()
            .map(|t| t.duration_ms)
            .unwrap_or(0);
        if let Some(ref mut taskbar) = self.taskbar {
            taskbar.set_enabled(enabled, self.playback_state, self.position_ms, dur_ms);
        }
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_album_sort(&mut self, sort: AlbumSort, cx: &mut Context<Self>) {
        self.config.album_sort = sort;
        let _ = self.config.save(&self.paths.config_file);
        self.reload_library_async(cx);
    }

    pub fn set_artist_sort(&mut self, sort: ArtistSort, cx: &mut Context<Self>) {
        self.config.artist_sort = sort;
        let _ = self.config.save(&self.paths.config_file);
        self.reload_library_async(cx);
    }

    pub fn route_supports_quick_filter(&self) -> bool {
        matches!(
            self.route,
            Route::Tracks
                | Route::Albums
                | Route::Artists
                | Route::Folders
                | Route::Favorites
                | Route::RecentlyPlayed
        )
    }

    pub fn set_view_filter(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.view_filter_query != query {
            self.view_filter_query = query.to_string();
            self.clear_track_selection();
            cx.notify();
        }
    }

    pub fn clear_view_filter(&mut self, cx: &mut Context<Self>) {
        self.view_filter_query.clear();
        self.clear_track_selection();
        self.view_filter_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        cx.notify();
    }

    pub fn filtered_tracks(&self, source: &Arc<Vec<Track>>) -> Arc<Vec<Track>> {
        let q = self.view_filter_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Arc::clone(source);
        }
        let filtered = source
            .iter()
            .filter(|t| {
                t.title.to_ascii_lowercase().contains(&q)
                    || t.artist.to_ascii_lowercase().contains(&q)
                    || t.album.to_ascii_lowercase().contains(&q)
                    || t.codec.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        Arc::new(filtered)
    }

    pub fn filtered_albums(&self) -> Arc<Vec<Album>> {
        let q = self.view_filter_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Arc::clone(&self.albums);
        }
        let filtered = self
            .albums
            .iter()
            .filter(|a| {
                a.title.to_ascii_lowercase().contains(&q)
                    || a.album_artist.to_ascii_lowercase().contains(&q)
                    || a.year.is_some_and(|y| y.to_string().contains(&q))
            })
            .cloned()
            .collect();
        Arc::new(filtered)
    }

    pub fn filtered_artists(&self) -> Arc<Vec<Artist>> {
        let q = self.view_filter_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Arc::clone(&self.artists);
        }
        let filtered = self
            .artists
            .iter()
            .filter(|a| a.name.to_ascii_lowercase().contains(&q))
            .cloned()
            .collect();
        Arc::new(filtered)
    }

    pub fn filtered_folder_entries(&self) -> Vec<FolderEntry> {
        let q = self.view_filter_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.folder_entries.as_ref().clone();
        }
        self.folder_entries
            .iter()
            .filter(|e| e.name.to_ascii_lowercase().contains(&q))
            .cloned()
            .collect()
    }

    pub fn visible_update_badge(&self) -> Option<SharedString> {
        if self.update_dismissed {
            return None;
        }
        if let UpdateUiState::Available(ref info) = self.update_state {
            let skipped = self
                .config
                .update_check
                .skipped_version
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&info.version));
            if !skipped {
                return Some(format!("Update {}", info.tag_name).into());
            }
        }
        None
    }

    pub fn check_for_updates_now(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(self.update_state, UpdateUiState::Checking) {
            return;
        }
        self.update_state = UpdateUiState::Checking;
        if manual {
            self.update_dismissed = false;
        }
        cx.notify();

        let include_pre = self.config.update_check.include_prereleases;
        let current = env!("CARGO_PKG_VERSION").to_string();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { check_for_updates(&current, include_pre) })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.update_state = match outcome {
                    UpdateCheckOutcome::UpToDate { .. } => UpdateUiState::UpToDate,
                    UpdateCheckOutcome::UpdateAvailable(info) => UpdateUiState::Available(info),
                    UpdateCheckOutcome::Failed(err) => {
                        if manual {
                            UpdateUiState::Error(err)
                        } else {
                            UpdateUiState::Idle
                        }
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_update_modal(&mut self, cx: &mut Context<Self>) {
        if matches!(self.update_state, UpdateUiState::Available(_)) {
            self.show_update_modal = true;
            cx.notify();
        }
    }

    pub fn close_update_modal(&mut self, cx: &mut Context<Self>) {
        self.show_update_modal = false;
        cx.notify();
    }

    pub fn dismiss_update_pill(&mut self, cx: &mut Context<Self>) {
        self.show_update_modal = false;
        self.update_dismissed = true;
        cx.notify();
    }

    pub fn skip_update_version(&mut self, version: &str, cx: &mut Context<Self>) {
        self.config.update_check.skipped_version = Some(version.to_string());
        self.show_update_modal = false;
        self.update_dismissed = true;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn clear_skipped_update_version(&mut self, cx: &mut Context<Self>) {
        self.config.update_check.skipped_version = None;
        self.update_dismissed = false;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_check_updates_on_startup(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.update_check.check_on_startup = enabled;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn set_include_beta_updates(&mut self, include: bool, cx: &mut Context<Self>) {
        self.config.update_check.include_prereleases = include;
        let _ = self.config.save(&self.paths.config_file);
        self.check_for_updates_now(true, cx);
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

    fn on_track_playing_started(&mut self, track: &Track, cx: &mut Context<Self>) {
        let now = unix_now_secs();
        self.scrobble_tracker
            .start_track(track.id, track.duration_ms, now);
        self.last_scrobble_tick = Instant::now();
        self.submit_now_playing(track, cx);
        self.sync_discord_presence(cx);
    }

    fn submit_now_playing(&self, track: &Track, cx: &mut Context<Self>) {
        let lb = self.config.scrobble.listenbrainz.clone();
        let lfm = self.config.scrobble.lastfm.clone();
        if (!lb.enabled || lb.token.trim().is_empty())
            && (!lfm.enabled || lfm.session_key.trim().is_empty())
        {
            return;
        }
        let artist = track.artist.clone();
        let title = track.title.clone();
        let album = track.album.clone();
        let dur_secs = track.duration_ms / 1_000;
        cx.background_executor()
            .spawn(async move {
                if lb.enabled && !lb.token.trim().is_empty() {
                    let _ = submit_listenbrainz_now_playing(
                        &lb.api_url,
                        &lb.token,
                        &artist,
                        &title,
                        &album,
                        dur_secs,
                    );
                }
                if lfm.enabled && !lfm.session_key.trim().is_empty() {
                    let _ = submit_lastfm_now_playing(
                        &lfm.api_key,
                        &lfm.api_secret,
                        &lfm.session_key,
                        &artist,
                        &title,
                        &album,
                        dur_secs,
                    );
                }
            })
            .detach();
    }

    fn enqueue_track_scrobble(&mut self, track: &Track, listened_at: i64, cx: &mut Context<Self>) {
        let lb_ready = self.config.scrobble.listenbrainz.enabled
            && !self.config.scrobble.listenbrainz.token.trim().is_empty();
        let lfm_ready = self.config.scrobble.lastfm.enabled
            && !self.config.scrobble.lastfm.session_key.trim().is_empty();
        if !lb_ready && !lfm_ready {
            return;
        }
        let dur_secs = track.duration_ms / 1_000;
        if let Ok(db) = self.library.write() {
            if lb_ready {
                let _ = db.enqueue_scrobble(
                    ScrobbleProvider::ListenBrainz,
                    &track.artist,
                    &track.title,
                    &track.album,
                    dur_secs,
                    listened_at,
                );
            }
            if lfm_ready {
                let _ = db.enqueue_scrobble(
                    ScrobbleProvider::LastFm,
                    &track.artist,
                    &track.title,
                    &track.album,
                    dur_secs,
                    listened_at,
                );
            }
            self.pending_scrobbles = db.pending_scrobble_count().unwrap_or(0);
        }
        self.flush_scrobble_queue(cx);
        cx.notify();
    }

    pub fn flush_scrobble_queue(&mut self, cx: &mut Context<Self>) {
        let lb = self.config.scrobble.listenbrainz.clone();
        let lfm = self.config.scrobble.lastfm.clone();
        let lib = self.library.clone();
        self.last_scrobble_flush = Instant::now();

        cx.spawn(async move |this, cx| {
            let remaining = cx
                .background_executor()
                .spawn(async move {
                    let pending = lib
                        .read(|db| db.list_pending_scrobbles(50))
                        .unwrap_or_default();
                    for item in pending {
                        let res = match item.provider {
                            ScrobbleProvider::ListenBrainz => {
                                if !lb.enabled || lb.token.trim().is_empty() {
                                    continue;
                                }
                                submit_listenbrainz_scrobble(
                                    &lb.api_url,
                                    &lb.token,
                                    &item.artist,
                                    &item.title,
                                    &item.album,
                                    item.duration_secs,
                                    item.listened_at,
                                )
                            }
                            ScrobbleProvider::LastFm => {
                                if !lfm.enabled || lfm.session_key.trim().is_empty() {
                                    continue;
                                }
                                submit_lastfm_scrobble(
                                    &lfm.api_key,
                                    &lfm.api_secret,
                                    &lfm.session_key,
                                    &item.artist,
                                    &item.title,
                                    &item.album,
                                    item.duration_secs,
                                    item.listened_at,
                                )
                            }
                        };
                        if let Ok(db) = lib.write() {
                            match res {
                                Ok(()) => {
                                    let _ = db.delete_scrobble(item.id);
                                }
                                Err(err) => {
                                    let _ = db.record_scrobble_failure(item.id, &err);
                                }
                            }
                        }
                    }
                    lib.read(|db| db.pending_scrobble_count()).unwrap_or(0)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.pending_scrobbles = remaining;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn sync_discord_presence(&self, cx: &mut Context<Self>) {
        if !self.config.discord_rpc.enabled || self.playback_state != PlaybackState::Playing {
            self.discord_rpc.clear();
            return;
        }
        let Some(track) = self.active_track.clone() else {
            self.discord_rpc.clear();
            return;
        };
        let pos_ms = self.position_ms;
        let fetch_art = self.config.discord_rpc.fetch_online_artwork;
        let lib = self.library.clone();
        let track_id = track.id;

        if !fetch_art {
            self.discord_rpc.set_activity(DiscordActivity {
                title: track.title,
                artist: track.artist,
                album: track.album,
                position_ms: pos_ms,
                duration_ms: track.duration_ms,
                art_url: None,
            });
            return;
        }

        let artist_q = track.artist.clone();
        let album_q = track.album.clone();
        cx.spawn(async move |this, cx| {
            let art_url = cx
                .background_executor()
                .spawn(async move {
                    let key = format!(
                        "{}||{}",
                        artist_q.trim().to_ascii_lowercase(),
                        album_q.trim().to_ascii_lowercase()
                    );
                    if let Ok(Some(cached)) = lib.read(|db| db.get_remote_art_url(&key)) {
                        return cached;
                    }
                    let fetched = lookup_itunes_artwork_url(&artist_q, &album_q);
                    if let Ok(db) = lib.write() {
                        let _ = db.set_remote_art_url(&key, fetched.as_deref());
                    }
                    fetched
                })
                .await;

            let _ = this.update(cx, |s, _| {
                if s.config.discord_rpc.enabled
                    && s.playback_state == PlaybackState::Playing
                    && s.active_track.as_ref().map(|t| t.id) == Some(track_id)
                {
                    s.discord_rpc.set_activity(DiscordActivity {
                        title: track.title.clone(),
                        artist: track.artist.clone(),
                        album: track.album.clone(),
                        position_ms: s.position_ms,
                        duration_ms: track.duration_ms,
                        art_url,
                    });
                }
            });
        })
        .detach();
    }

    pub fn toggle_listenbrainz(&mut self, cx: &mut Context<Self>) {
        self.config.scrobble.listenbrainz.enabled = !self.config.scrobble.listenbrainz.enabled;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn save_and_verify_listenbrainz(&mut self, cx: &mut Context<Self>) {
        let api_url = self.lb_url_input.read(cx).text().trim().to_string();
        let token = self.lb_token_input.read(cx).text().trim().to_string();
        let url_to_save = if api_url.is_empty() {
            "https://api.listenbrainz.org".to_string()
        } else {
            api_url
        };
        self.config.scrobble.listenbrainz.api_url = url_to_save.clone();
        self.config.scrobble.listenbrainz.token = token.clone();
        let _ = self.config.save(&self.paths.config_file);
        self.scrobble_notice = Some("Verifying ListenBrainz token...".to_string());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { validate_listenbrainz_token(&url_to_save, &token) })
                .await;
            let _ = this.update(cx, |s, cx| {
                match res {
                    Ok(user) => {
                        s.config.scrobble.listenbrainz.enabled = true;
                        let _ = s.config.save(&s.paths.config_file);
                        s.scrobble_notice = Some(format!("ListenBrainz connected as {user}."));
                    }
                    Err(err) => {
                        s.scrobble_notice = Some(format!("ListenBrainz error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_lastfm(&mut self, cx: &mut Context<Self>) {
        self.config.scrobble.lastfm.enabled = !self.config.scrobble.lastfm.enabled;
        let _ = self.config.save(&self.paths.config_file);
        cx.notify();
    }

    pub fn begin_lastfm_auth(&mut self, cx: &mut Context<Self>) {
        let key = self.lfm_key_input.read(cx).text().trim().to_string();
        let secret = self.lfm_secret_input.read(cx).text().trim().to_string();
        self.config.scrobble.lastfm.api_key = key.clone();
        self.config.scrobble.lastfm.api_secret = secret.clone();
        let _ = self.config.save(&self.paths.config_file);
        self.scrobble_notice = Some("Requesting Last.fm auth token...".to_string());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (tok, url) = lastfm_get_token(&key, &secret)?;
                    open_url_in_browser(&url)?;
                    Ok::<String, String>(tok)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                match res {
                    Ok(tok) => {
                        s.lastfm_pending_token = Some(tok);
                        s.scrobble_notice = Some(
                            "Approve Orien in your browser, then click Complete Auth.".to_string(),
                        );
                    }
                    Err(err) => {
                        s.scrobble_notice = Some(format!("Last.fm auth failed: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn complete_lastfm_auth(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.lastfm_pending_token.clone() else {
            self.scrobble_notice = Some("Click Connect Last.fm first.".to_string());
            cx.notify();
            return;
        };
        let key = self.config.scrobble.lastfm.api_key.clone();
        let secret = self.config.scrobble.lastfm.api_secret.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { lastfm_get_session(&key, &secret, &token) })
                .await;
            let _ = this.update(cx, |s, cx| {
                match res {
                    Ok((sk, username)) => {
                        s.config.scrobble.lastfm.session_key = sk;
                        s.config.scrobble.lastfm.username = username.clone();
                        s.config.scrobble.lastfm.enabled = true;
                        s.lastfm_pending_token = None;
                        let _ = s.config.save(&s.paths.config_file);
                        s.scrobble_notice = Some(format!("Last.fm connected as {username}."));
                    }
                    Err(err) => {
                        s.scrobble_notice = Some(format!("Last.fm session error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn disconnect_lastfm(&mut self, cx: &mut Context<Self>) {
        self.config.scrobble.lastfm.session_key.clear();
        self.config.scrobble.lastfm.username.clear();
        self.config.scrobble.lastfm.enabled = false;
        self.lastfm_pending_token = None;
        let _ = self.config.save(&self.paths.config_file);
        self.scrobble_notice = Some("Disconnected from Last.fm.".to_string());
        cx.notify();
    }

    pub fn toggle_discord_rpc(&mut self, cx: &mut Context<Self>) {
        self.config.discord_rpc.enabled = !self.config.discord_rpc.enabled;
        self.config.discord_rpc.client_id = self
            .discord_client_id_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        self.discord_rpc
            .update_config(self.config.discord_rpc.clone());
        let _ = self.config.save(&self.paths.config_file);
        self.sync_discord_presence(cx);
        cx.notify();
    }

    pub fn toggle_discord_artwork(&mut self, cx: &mut Context<Self>) {
        self.config.discord_rpc.fetch_online_artwork =
            !self.config.discord_rpc.fetch_online_artwork;
        self.discord_rpc
            .update_config(self.config.discord_rpc.clone());
        let _ = self.config.save(&self.paths.config_file);
        self.sync_discord_presence(cx);
        cx.notify();
    }

    pub fn save_discord_client_id(&mut self, cx: &mut Context<Self>) {
        self.config.discord_rpc.client_id = self
            .discord_client_id_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        self.discord_rpc
            .update_config(self.config.discord_rpc.clone());
        let _ = self.config.save(&self.paths.config_file);
        self.sync_discord_presence(cx);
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

fn uniform_string<'a>(mut iter: impl Iterator<Item = &'a str>) -> String {
    let Some(first) = iter.next() else {
        return String::new();
    };
    if iter.all(|v| v == first) {
        first.to_string()
    } else {
        String::new()
    }
}

fn uniform_opt_string(mut iter: impl Iterator<Item = Option<String>>) -> String {
    let Some(first) = iter.next() else {
        return String::new();
    };
    if iter.all(|v| v == first) {
        first.unwrap_or_default()
    } else {
        String::new()
    }
}

pub fn select_row_in_set(
    indices: &mut BTreeSet<usize>,
    focused: &mut Option<usize>,
    anchor: &mut Option<usize>,
    idx: usize,
    ctrl: bool,
    shift: bool,
    total: usize,
) {
    if idx >= total {
        return;
    }
    if shift {
        let start = anchor.unwrap_or(idx).min(total - 1);
        let (lo, hi) = if start <= idx {
            (start, idx)
        } else {
            (idx, start)
        };
        if !ctrl {
            indices.clear();
        }
        for i in lo..=hi {
            indices.insert(i);
        }
        *focused = Some(idx);
        if anchor.is_none() {
            *anchor = Some(start);
        }
    } else if ctrl {
        if indices.contains(&idx) {
            indices.remove(&idx);
            *focused = indices.iter().next_back().copied();
        } else {
            indices.insert(idx);
            *focused = Some(idx);
        }
        *anchor = Some(idx);
    } else {
        indices.clear();
        indices.insert(idx);
        *focused = Some(idx);
        *anchor = Some(idx);
    }
}

pub fn prepare_context_menu_in_set(
    indices: &mut BTreeSet<usize>,
    focused: &mut Option<usize>,
    anchor: &mut Option<usize>,
    idx: usize,
    total: usize,
) {
    if idx >= total {
        return;
    }
    if indices.contains(&idx) && !indices.is_empty() {
        *focused = Some(idx);
    } else {
        indices.clear();
        indices.insert(idx);
        *focused = Some(idx);
        *anchor = Some(idx);
    }
}

pub fn step_selection_in_set(
    indices: &mut BTreeSet<usize>,
    focused: &mut Option<usize>,
    anchor: &mut Option<usize>,
    delta: isize,
    shift: bool,
    total: usize,
) -> Option<usize> {
    if total == 0 {
        return None;
    }
    let next_idx = match *focused {
        Some(cur) => (cur as isize + delta).clamp(0, (total - 1) as isize) as usize,
        None => {
            if delta >= 0 {
                0
            } else {
                total - 1
            }
        }
    };
    if shift {
        let start = anchor.or(*focused).unwrap_or(next_idx).min(total - 1);
        let (lo, hi) = if start <= next_idx {
            (start, next_idx)
        } else {
            (next_idx, start)
        };
        indices.clear();
        for i in lo..=hi {
            indices.insert(i);
        }
        *anchor = Some(start);
        *focused = Some(next_idx);
    } else {
        indices.clear();
        indices.insert(next_idx);
        *anchor = Some(next_idx);
        *focused = Some(next_idx);
    }
    Some(next_idx)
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

    #[test]
    fn multi_select_gestures_and_context_menu_work() {
        let mut set = BTreeSet::new();
        let mut focused = None;
        let mut anchor = None;

        // Plain click
        select_row_in_set(&mut set, &mut focused, &mut anchor, 2, false, false, 10);
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![2]);
        assert_eq!(focused, Some(2));
        assert_eq!(anchor, Some(2));

        // Shift+Click range 2..=5
        select_row_in_set(&mut set, &mut focused, &mut anchor, 5, false, true, 10);
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![2, 3, 4, 5]);
        assert_eq!(focused, Some(5));

        // Ctrl+Click toggles row 3 off and row 8 on
        select_row_in_set(&mut set, &mut focused, &mut anchor, 3, true, false, 10);
        select_row_in_set(&mut set, &mut focused, &mut anchor, 8, true, false, 10);
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![2, 4, 5, 8]);

        // Right-clicking inside selection preserves multi-selection
        prepare_context_menu_in_set(&mut set, &mut focused, &mut anchor, 4, 10);
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![2, 4, 5, 8]);
        assert_eq!(focused, Some(4));

        // Right-clicking outside selection collapses to that row
        prepare_context_menu_in_set(&mut set, &mut focused, &mut anchor, 1, 10);
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(focused, Some(1));

        // Shift+Down extends selection from anchor 1 -> 2
        let next = step_selection_in_set(&mut set, &mut focused, &mut anchor, 1, true, 10);
        assert_eq!(next, Some(2));
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![1, 2]);
    }
}
