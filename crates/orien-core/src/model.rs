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
    pub eq_preset_name: Option<String>,
    pub eq_preamp_db: f32,
    pub limiter_engaged: bool,
    pub limiter_reduction_db: f32,
    pub crossfade_enabled: bool,
    pub crossfade_duration_secs: f32,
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
    pub preamp_db: f32,
    pub bands_db: [f32; EQ_BAND_COUNT],
    pub active_preset: Option<String>,
    pub custom_presets: Vec<EqPreset>,
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands_db: [0.0; EQ_BAND_COUNT],
            active_preset: Some("Flat".to_string()),
            custom_presets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    #[default]
    Shared,
    Exclusive,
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
