use crate::parametric_eq::{EqMode, ParametricBand, ParametricProfile};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

pub const WAVEFORM_BINS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TrackId(pub i64);

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AlbumId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ArtistId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArtHash(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub codec: String,
    pub sample_rate: u32,
    pub bit_depth: Option<u16>,
    pub bitrate_kbps: Option<u32>,
    pub channels: u16,
    pub replay_gain_track_db: Option<f32>,
    pub replay_gain_album_db: Option<f32>,
    pub replay_gain_peak: Option<f32>,
    pub art_hash: Option<ArtHash>,
    pub is_favorite: bool,
    pub play_count: u64,
    pub last_played_at: Option<i64>,
    pub date_added: i64,
}

impl Track {
    /// Returns a concise format badge like `FLAC 96k/24b` or `MP3 320k`.
    pub fn format_badge(&self) -> String {
        let codec = self.codec.to_uppercase();
        if let Some(bits) = self.bit_depth {
            let sr = format_sample_rate_khz(self.sample_rate);
            format!("{codec} {sr}/{bits}b")
        } else if let Some(kbps) = self.bitrate_kbps {
            format!("{codec} {kbps}k")
        } else {
            let sr = format_sample_rate_khz(self.sample_rate);
            format!("{codec} {sr}")
        }
    }

    pub fn is_lossless(&self) -> bool {
        matches!(
            self.codec.to_ascii_lowercase().as_str(),
            "flac" | "alac" | "wav" | "aiff" | "pcm" | "ape" | "wavpack"
        )
    }
}

fn format_sample_rate_khz(hz: u32) -> String {
    if hz == 0 {
        return "0k".to_string();
    }
    if hz.is_multiple_of(1000) {
        format!("{}k", hz / 1000)
    } else {
        let khz = hz as f64 / 1000.0;
        format!("{khz:.1}k")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    pub id: AlbumId,
    pub title: String,
    pub album_artist: String,
    pub year: Option<u32>,
    pub track_count: u32,
    pub total_duration_ms: u64,
    pub art_hash: Option<ArtHash>,
    #[serde(default)]
    pub date_added: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlbumSort {
    #[default]
    TitleAsc,
    TitleDesc,
    ArtistAsc,
    ArtistDesc,
    YearDesc,
    YearAsc,
    RecentlyAddedDesc,
    RecentlyAddedAsc,
    TracksDesc,
    TracksAsc,
}

impl AlbumSort {
    pub const fn toggle_title(self) -> Self {
        match self {
            Self::TitleAsc => Self::TitleDesc,
            _ => Self::TitleAsc,
        }
    }

    pub const fn toggle_artist(self) -> Self {
        match self {
            Self::ArtistAsc => Self::ArtistDesc,
            _ => Self::ArtistAsc,
        }
    }

    pub const fn toggle_year(self) -> Self {
        match self {
            Self::YearDesc => Self::YearAsc,
            _ => Self::YearDesc,
        }
    }

    pub const fn toggle_added(self) -> Self {
        match self {
            Self::RecentlyAddedDesc => Self::RecentlyAddedAsc,
            _ => Self::RecentlyAddedDesc,
        }
    }

    pub const fn toggle_tracks(self) -> Self {
        match self {
            Self::TracksDesc => Self::TracksAsc,
            _ => Self::TracksDesc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtistSort {
    #[default]
    NameAsc,
    NameDesc,
    AlbumsDesc,
    AlbumsAsc,
    TracksDesc,
    TracksAsc,
}

impl ArtistSort {
    pub const fn toggle_name(self) -> Self {
        match self {
            Self::NameAsc => Self::NameDesc,
            _ => Self::NameAsc,
        }
    }

    pub const fn toggle_albums(self) -> Self {
        match self {
            Self::AlbumsDesc => Self::AlbumsAsc,
            _ => Self::AlbumsDesc,
        }
    }

    pub const fn toggle_tracks(self) -> Self {
        match self {
            Self::TracksDesc => Self::TracksAsc,
            _ => Self::TracksDesc,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artist {
    pub id: ArtistId,
    pub name: String,
    pub album_count: u32,
    pub track_count: u32,
    pub total_duration_ms: u64,
    pub art_hash: Option<ArtHash>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveformPeaks {
    pub bins: Vec<u8>,
}

impl WaveformPeaks {
    pub fn empty() -> Self {
        Self {
            bins: vec![0; WAVEFORM_BINS],
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            bins: bytes.to_vec(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplayGainMode {
    Off,
    #[default]
    Track,
    Album,
}

impl ReplayGainMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::Track,
            Self::Track => Self::Album,
            Self::Album => Self::Off,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub default_sample_rate: u32,
    pub max_channels: u16,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SignalPath {
    pub codec: String,
    pub source_sample_rate: u32,
    pub source_bit_depth: Option<u16>,
    pub source_channels: u16,
    pub bitrate_kbps: Option<u32>,
    pub device_name: String,
    pub device_sample_rate: u32,
    pub resampler_active: bool,
    pub replay_gain_mode: ReplayGainMode,
    pub replay_gain_applied_db: f32,
    pub peak_headroom_db: Option<f32>,
    pub buffer_fill_pct: f32,
    pub underrun_count: u64,
    pub exclusive_active: bool,
    pub exclusive_fallback_reason: Option<String>,
    pub device_bit_depth: Option<u16>,
    pub eq_active: bool,
    pub eq_mode: EqMode,
    pub eq_preset_name: Option<String>,
    pub eq_preamp_db: f32,
    pub limiter_engaged: bool,
    pub limiter_reduction_db: f32,
    pub crossfade_enabled: bool,
    pub crossfade_duration_secs: f32,
    pub dsp_bypass_all: bool,
    pub bs2b_active: bool,
    pub bs2b_label: Option<String>,
    pub mono_downmix: bool,
    pub stereo_balance: f32,
    pub dither_mode: DitherMode,
    pub dither_active: bool,
    pub buffer_profile: BufferProfile,
    pub output_buffer_ms: Option<f32>,
}

pub const EQ_BAND_COUNT: usize = 10;
pub const EQ_BAND_FREQUENCIES: [f32; EQ_BAND_COUNT] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const EQ_BAND_LABELS: [&str; EQ_BAND_COUNT] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    pub name: String,
    pub preamp_db: f32,
    pub bands_db: [f32; EQ_BAND_COUNT],
}

impl EqPreset {
    pub fn builtins() -> Vec<Self> {
        vec![
            Self {
                name: "Flat".to_string(),
                preamp_db: 0.0,
                bands_db: [0.0; EQ_BAND_COUNT],
            },
            Self {
                name: "Warm".to_string(),
                preamp_db: -1.5,
                bands_db: [2.5, 2.0, 1.5, 0.5, 0.0, -0.5, -1.0, -1.5, -1.5, -2.0],
            },
            Self {
                name: "Vocal".to_string(),
                preamp_db: -1.0,
                bands_db: [-2.0, -1.5, -0.5, 1.0, 2.5, 3.0, 2.5, 1.5, 0.0, -1.0],
            },
            Self {
                name: "Bass Boost".to_string(),
                preamp_db: -4.0,
                bands_db: [5.5, 4.5, 3.0, 1.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0],
            },
            Self {
                name: "Studio".to_string(),
                preamp_db: -1.5,
                bands_db: [1.5, 1.0, 0.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 1.5],
            },
            Self {
                name: "Acoustic".to_string(),
                preamp_db: -2.0,
                bands_db: [3.0, 2.0, 1.5, 0.5, 1.0, 1.0, 2.0, 2.5, 2.0, 1.5],
            },
            Self {
                name: "Electronic".to_string(),
                preamp_db: -3.5,
                bands_db: [4.5, 3.5, 1.5, -1.0, -1.5, 0.5, 1.5, 2.5, 3.5, 4.0],
            },
            Self {
                name: "Late Night".to_string(),
                preamp_db: -2.0,
                bands_db: [2.0, 1.5, 1.0, 0.5, 1.5, 2.0, 1.5, 0.5, -1.0, -2.0],
            },
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqConfig {
    pub enabled: bool,
    pub mode: EqMode,
    pub preamp_db: f32,
    pub bands_db: [f32; EQ_BAND_COUNT],
    pub active_preset: Option<String>,
    pub custom_presets: Vec<EqPreset>,
    pub parametric_preamp_db: f32,
    pub parametric_bands: Vec<ParametricBand>,
    pub active_parametric_profile: Option<String>,
    pub parametric_profiles: Vec<ParametricProfile>,
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: EqMode::Graphic,
            preamp_db: 0.0,
            bands_db: [0.0; EQ_BAND_COUNT],
            active_preset: Some("Flat".to_string()),
            custom_presets: Vec::new(),
            parametric_preamp_db: 0.0,
            parametric_bands: Vec::new(),
            active_parametric_profile: None,
            parametric_profiles: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bs2bPreset {
    #[default]
    Default,
    CMoy,
    JMeier,
    Custom,
}

impl Bs2bPreset {
    pub const ALL: [Self; 4] = [Self::Default, Self::CMoy, Self::JMeier, Self::Custom];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::CMoy => "C. Moy",
            Self::JMeier => "J. Meier",
            Self::Custom => "Custom",
        }
    }

    pub const fn params(self) -> Option<(u32, f32)> {
        match self {
            Self::Default => Some((700, 4.5)),
            Self::CMoy => Some((700, 6.0)),
            Self::JMeier => Some((650, 9.5)),
            Self::Custom => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bs2bConfig {
    pub enabled: bool,
    pub preset: Bs2bPreset,
    pub cutoff_hz: u32,
    pub feed_db: f32,
}

impl Default for Bs2bConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: Bs2bPreset::Default,
            cutoff_hz: 700,
            feed_db: 4.5,
        }
    }
}

impl Bs2bConfig {
    pub fn effective_params(&self) -> (u32, f32) {
        self.preset.params().unwrap_or((
            self.cutoff_hz.clamp(300, 2_000),
            self.feed_db.clamp(1.0, 15.0),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DspConfig {
    pub bypass_all: bool,
    pub bs2b: Bs2bConfig,
    pub mono_downmix: bool,
    pub balance: f32,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self {
            bypass_all: false,
            bs2b: Bs2bConfig::default(),
            mono_downmix: false,
            balance: 0.0,
        }
    }
}

impl DspConfig {
    pub fn has_spatial_or_stereo_active(&self) -> bool {
        !self.bypass_all && (self.bs2b.enabled || self.mono_downmix || self.balance.abs() >= 1e-3)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    #[default]
    Shared,
    Exclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DitherMode {
    Off,
    #[default]
    Auto,
    Tpdf,
    HighPassTpdf,
}

impl DitherMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Auto, Self::Tpdf, Self::HighPassTpdf];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Auto => "Auto",
            Self::Tpdf => "TPDF",
            Self::HighPassTpdf => "HP-TPDF",
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Auto => 1,
            Self::Tpdf => 2,
            Self::HighPassTpdf => 3,
        }
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Off,
            2 => Self::Tpdf,
            3 => Self::HighPassTpdf,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BufferProfile {
    LowLatency,
    #[default]
    Balanced,
    HighStability,
}

impl BufferProfile {
    pub const ALL: [Self; 3] = [Self::LowLatency, Self::Balanced, Self::HighStability];

    pub const fn label(self) -> &'static str {
        match self {
            Self::LowLatency => "Low Latency",
            Self::Balanced => "Balanced",
            Self::HighStability => "High Stability",
        }
    }

    pub const fn ring_duration_ms(self) -> usize {
        match self {
            Self::LowLatency => 150,
            Self::Balanced => 350,
            Self::HighStability => 700,
        }
    }

    pub const fn exclusive_period_target_ms(self) -> Option<u32> {
        match self {
            Self::LowLatency => None,
            Self::Balanced => None,
            Self::HighStability => Some(40),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrossfadeConfig {
    pub enabled: bool,
    pub duration_secs: f32,
    pub album_aware: bool,
}

impl Default for CrossfadeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            duration_secs: 4.0,
            album_aware: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lyrics {
    #[default]
    None,
    Plain(String),
    Synced(Vec<LyricLine>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SessionState {
    pub queue_track_ids: Vec<TrackId>,
    pub current_index: Option<usize>,
    pub position_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbLoop {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub path: PathBuf,
    pub track_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlaylistId(pub i64);

impl fmt::Display for PlaylistId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    pub track_count: u32,
    pub total_duration_ms: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HotkeyAction {
    PlayPause,
    NextTrack,
    PrevTrack,
    Mute,
    ToggleFavorite,
    ToggleMiniPlayer,
}

impl HotkeyAction {
    pub const ALL: [Self; 6] = [
        Self::PlayPause,
        Self::NextTrack,
        Self::PrevTrack,
        Self::Mute,
        Self::ToggleFavorite,
        Self::ToggleMiniPlayer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "Play / Pause",
            Self::NextTrack => "Next Track",
            Self::PrevTrack => "Previous Track",
            Self::Mute => "Toggle Mute",
            Self::ToggleFavorite => "Toggle Favorite",
            Self::ToggleMiniPlayer => "Toggle Mini Player",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: String,
}

impl HotkeyBinding {
    pub fn ctrl_alt(key: &str) -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            key: key.to_string(),
        }
    }

    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        let key_upper = match self.key.to_ascii_lowercase().as_str() {
            "space" => "Space".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            other => other.to_ascii_uppercase(),
        };
        parts.push(&key_upper);
        parts.join("+")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalHotkeysConfig {
    pub enabled: bool,
    pub play_pause: Option<HotkeyBinding>,
    pub next_track: Option<HotkeyBinding>,
    pub prev_track: Option<HotkeyBinding>,
    pub mute: Option<HotkeyBinding>,
    pub toggle_favorite: Option<HotkeyBinding>,
    pub toggle_mini_player: Option<HotkeyBinding>,
}

impl Default for GlobalHotkeysConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            play_pause: Some(HotkeyBinding::ctrl_alt("space")),
            next_track: Some(HotkeyBinding::ctrl_alt("right")),
            prev_track: Some(HotkeyBinding::ctrl_alt("left")),
            mute: Some(HotkeyBinding::ctrl_alt("m")),
            toggle_favorite: Some(HotkeyBinding::ctrl_alt("f")),
            toggle_mini_player: Some(HotkeyBinding::ctrl_alt("p")),
        }
    }
}

impl GlobalHotkeysConfig {
    pub fn get(&self, action: HotkeyAction) -> Option<&HotkeyBinding> {
        match action {
            HotkeyAction::PlayPause => self.play_pause.as_ref(),
            HotkeyAction::NextTrack => self.next_track.as_ref(),
            HotkeyAction::PrevTrack => self.prev_track.as_ref(),
            HotkeyAction::Mute => self.mute.as_ref(),
            HotkeyAction::ToggleFavorite => self.toggle_favorite.as_ref(),
            HotkeyAction::ToggleMiniPlayer => self.toggle_mini_player.as_ref(),
        }
    }

    pub fn set(&mut self, action: HotkeyAction, binding: Option<HotkeyBinding>) {
        match action {
            HotkeyAction::PlayPause => self.play_pause = binding,
            HotkeyAction::NextTrack => self.next_track = binding,
            HotkeyAction::PrevTrack => self.prev_track = binding,
            HotkeyAction::Mute => self.mute = binding,
            HotkeyAction::ToggleFavorite => self.toggle_favorite = binding,
            HotkeyAction::ToggleMiniPlayer => self.toggle_mini_player = binding,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenBrainzConfig {
    pub enabled: bool,
    pub api_url: String,
    pub token: String,
}

impl Default for ListenBrainzConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            api_url: "https://api.listenbrainz.org".to_string(),
            token: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LastFmConfig {
    pub enabled: bool,
    pub api_key: String,
    pub api_secret: String,
    pub session_key: String,
    pub username: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrobbleConfig {
    pub listenbrainz: ListenBrainzConfig,
    pub lastfm: LastFmConfig,
}

pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1578795213621563545";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordRpcConfig {
    pub enabled: bool,
    pub client_id: String,
    pub fetch_online_artwork: bool,
}

impl Default for DiscordRpcConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            client_id: String::new(),
            fetch_online_artwork: true,
        }
    }
}

impl DiscordRpcConfig {
    pub fn effective_client_id(&self) -> &str {
        let trimmed = self.client_id.trim();
        if trimmed.is_empty() {
            DEFAULT_DISCORD_CLIENT_ID
        } else {
            trimmed
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrobbleProvider {
    ListenBrainz,
    LastFm,
}

impl ScrobbleProvider {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ListenBrainz => "listenbrainz",
            Self::LastFm => "lastfm",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "listenbrainz" => Some(Self::ListenBrainz),
            "lastfm" => Some(Self::LastFm),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingScrobble {
    pub id: i64,
    pub provider: ScrobbleProvider,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: u64,
    pub listened_at: i64,
    pub attempts: u32,
    pub last_error: Option<String>,
}
