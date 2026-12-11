use crate::{
    AlbumSort, ArtistSort, BufferProfile, CoreError, CrossfadeConfig, DeviceAudioProfile,
    DiscordRpcConfig, DitherMode, DspConfig, EqConfig, GlobalHotkeysConfig, OutputMode, RepeatMode,
    ReplayGainMode, ResamplerProfile, SavedIrProfile, ScrobbleConfig, UpdateCheckConfig,
    VisualizerStyle,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self, currently_dark: bool) -> Self {
        match self {
            Self::System => {
                if currently_dark {
                    Self::Light
                } else {
                    Self::Dark
                }
            }
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowBoundsConfig {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowBoundsConfig {
    fn default() -> Self {
        Self {
            x: 120.0,
            y: 80.0,
            width: 1280.0,
            height: 820.0,
            maximized: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme_mode: ThemeMode,
    pub library_roots: Vec<PathBuf>,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub replay_gain_mode: ReplayGainMode,
    pub replay_gain_preamp_db: f32,
    pub output_device: Option<String>,
    pub show_queue_drawer: bool,
    pub enable_online_lyrics: bool,
    pub eq: EqConfig,
    pub dsp: DspConfig,
    pub output_mode: OutputMode,
    pub dither_mode: DitherMode,
    pub buffer_profile: BufferProfile,
    pub resampler_profile: ResamplerProfile,
    pub crossfade: CrossfadeConfig,
    pub close_to_tray: bool,
    pub enable_taskbar_controls: bool,
    pub has_saved_window_bounds: bool,
    pub album_sort: AlbumSort,
    pub artist_sort: ArtistSort,
    pub enable_animated_gradient: bool,
    pub enable_visualizer: bool,
    pub visualizer_style: VisualizerStyle,
    pub show_now_playing_meters: bool,
    pub hotkeys: GlobalHotkeysConfig,
    pub scrobble: ScrobbleConfig,
    pub discord_rpc: DiscordRpcConfig,
    pub update_check: UpdateCheckConfig,
    pub window_bounds: WindowBoundsConfig,
    pub enable_device_profiles: bool,
    pub device_profiles: BTreeMap<String, DeviceAudioProfile>,
    pub saved_ir_profiles: Vec<SavedIrProfile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            library_roots: Vec::new(),
            volume: 0.85,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            replay_gain_mode: ReplayGainMode::Track,
            replay_gain_preamp_db: 0.0,
            output_device: None,
            show_queue_drawer: false,
            enable_online_lyrics: false,
            eq: EqConfig::default(),
            dsp: DspConfig::default(),
            output_mode: OutputMode::default(),
            dither_mode: DitherMode::default(),
            buffer_profile: BufferProfile::default(),
            resampler_profile: ResamplerProfile::default(),
            crossfade: CrossfadeConfig::default(),
            close_to_tray: false,
            enable_taskbar_controls: true,
            has_saved_window_bounds: false,
            album_sort: AlbumSort::default(),
            artist_sort: ArtistSort::default(),
            enable_animated_gradient: true,
            enable_visualizer: true,
            visualizer_style: VisualizerStyle::default(),
            show_now_playing_meters: false,
            hotkeys: GlobalHotkeysConfig::default(),
            scrobble: ScrobbleConfig::default(),
            discord_rpc: DiscordRpcConfig::default(),
            update_check: UpdateCheckConfig::default(),
            window_bounds: WindowBoundsConfig::default(),
            enable_device_profiles: true,
            device_profiles: BTreeMap::new(),
            saved_ir_profiles: Vec::new(),
        }
    }
}

impl Config {
    pub fn load_or_default(path: &Path) -> Result<Self, CoreError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        Ok(toml::from_str(&raw)?)
    }

    pub fn save(&self, path: &Path) -> Result<(), CoreError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, raw)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip() {
        let dir = std::env::temp_dir().join(format!("orien_cfg_test_{}", std::process::id()));
        let path = dir.join("config.toml");
        let cfg = Config {
            theme_mode: ThemeMode::Dark,
            volume: 0.65,
            library_roots: vec![PathBuf::from("C:/Music")],
            ..Config::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load_or_default(&path).unwrap();
        assert_eq!(cfg, loaded);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_config_loads_phase3_defaults() {
        let dir = std::env::temp_dir().join(format!("orien_legacy_cfg_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "theme_mode = \"dark\"\nvolume = 0.75\nreplay_gain_mode = \"Track\"\n",
        )
        .unwrap();
        let loaded = Config::load_or_default(&path).unwrap();
        assert_eq!(loaded.theme_mode, ThemeMode::Dark);
        assert!(!loaded.eq.enabled);
        assert_eq!(loaded.output_mode, OutputMode::Shared);
        assert!(!loaded.crossfade.enabled);
        assert!(loaded.crossfade.album_aware);
        assert!((loaded.crossfade.duration_secs - 4.0).abs() < 1e-6);
        assert!(!loaded.close_to_tray);
        assert!(!loaded.has_saved_window_bounds);
        assert!(loaded.enable_animated_gradient);
        assert!(loaded.enable_visualizer);
        assert_eq!(loaded.visualizer_style, VisualizerStyle::MirroredBars);
        assert!(!loaded.show_now_playing_meters);
        assert!(!loaded.scrobble.listenbrainz.enabled);
        assert_eq!(
            loaded.scrobble.listenbrainz.api_url,
            "https://api.listenbrainz.org"
        );
        assert!(!loaded.scrobble.lastfm.enabled);
        assert!(!loaded.discord_rpc.enabled);
        assert!(loaded.discord_rpc.fetch_online_artwork);
        assert_eq!(loaded.eq.mode, crate::EqMode::Graphic);
        assert!(!loaded.dsp.bypass_all);
        assert!(!loaded.dsp.bs2b.enabled);
        assert!(!loaded.dsp.mono_downmix);
        assert_eq!(loaded.dsp.balance, 0.0);
        assert_eq!(loaded.dither_mode, DitherMode::Auto);
        assert_eq!(loaded.buffer_profile, BufferProfile::Balanced);
        assert_eq!(loaded.resampler_profile, ResamplerProfile::Balanced);
        assert!(loaded.enable_taskbar_controls);
        assert_eq!(loaded.album_sort, AlbumSort::TitleAsc);
        assert_eq!(loaded.artist_sort, ArtistSort::NameAsc);
        assert!(loaded.update_check.check_on_startup);
        assert_eq!(
            loaded.update_check.include_prereleases,
            env!("CARGO_PKG_VERSION").contains('-')
        );
        assert!(loaded.update_check.skipped_version.is_none());
        assert!(loaded.enable_device_profiles);
        assert!(loaded.device_profiles.is_empty());
        assert!(!loaded.dsp.convolver.enabled);
        assert!(loaded.dsp.convolver.ir_path.is_none());
        assert!(loaded.dsp.convolver.auto_normalize);
        assert!((loaded.dsp.convolver.wet_mix - 1.0).abs() < 1e-6);
        assert!(loaded.saved_ir_profiles.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn device_profiles_round_trip_and_preserve_preset_libraries() {
        use crate::{Bs2bPreset, EqMode, EqPreset, ParametricBand, ParametricFilterType};

        let mut cfg = Config {
            volume: 0.90,
            ..Config::default()
        };
        cfg.eq.custom_presets.push(EqPreset {
            name: "MyPreset".to_string(),
            preamp_db: -2.0,
            bands_db: [1.0; crate::EQ_BAND_COUNT],
        });

        let mut profile = DeviceAudioProfile::safe_neutral(0.90);
        assert!((profile.volume - 0.50).abs() < 1e-6);
        profile.output_mode = OutputMode::Exclusive;
        profile.resampler_profile = ResamplerProfile::Reference;
        profile.eq.enabled = true;
        profile.eq.mode = EqMode::Parametric;
        profile.eq.active_parametric_profile = Some("HD 650".to_string());
        profile.eq.parametric_bands.push(ParametricBand {
            enabled: true,
            filter_type: ParametricFilterType::Peaking,
            freq_hz: 100.0,
            gain_db: 2.5,
            q: 1.4,
        });
        profile.dsp.bs2b.enabled = true;
        profile.dsp.bs2b.preset = Bs2bPreset::CMoy;

        cfg.device_profiles
            .insert("Headphones (USB-C DAC)".to_string(), profile.clone());

        let raw = toml::to_string_pretty(&cfg).unwrap();
        let decoded: Config = toml::from_str(&raw).unwrap();
        assert_eq!(decoded, cfg);

        let mut target = decoded.clone();
        profile.apply_to_config(&mut target);
        assert_eq!(target.eq.custom_presets.len(), 1);
        assert_eq!(target.eq.custom_presets[0].name, "MyPreset");
        assert!(profile.summary().contains("WASAPI Exclusive"));
        assert!(profile.summary().contains("Parametric EQ (HD 650)"));
        assert!(profile.summary().contains("BS2B (C. Moy)"));
        assert_eq!(target.resampler_profile, ResamplerProfile::Reference);
    }

    #[test]
    fn convolver_config_and_saved_ir_profiles_round_trip() {
        let mut cfg = Config::default();
        cfg.dsp.convolver.enabled = true;
        cfg.dsp.convolver.ir_path = Some(PathBuf::from("C:/IR/HD650_AutoEQ.wav"));
        cfg.dsp.convolver.ir_name = Some("HD 650 AutoEQ".to_string());
        cfg.dsp.convolver.auto_normalize = false;
        cfg.dsp.convolver.gain_db = -3.5;
        cfg.dsp.convolver.wet_mix = 0.75;
        cfg.saved_ir_profiles.push(SavedIrProfile {
            name: "HD 650 AutoEQ".to_string(),
            path: PathBuf::from("C:/IR/HD650_AutoEQ.wav"),
        });

        let raw = toml::to_string_pretty(&cfg).unwrap();
        let decoded: Config = toml::from_str(&raw).unwrap();
        assert_eq!(decoded, cfg);
        assert!(decoded.dsp.has_convolver_active());
        assert!(decoded.dsp.has_spatial_or_stereo_active());
    }
}
