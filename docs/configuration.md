# Configuration reference

This reference documents Orien's configuration file schema, default values, storage paths, keyboard shortcuts, and supported media formats.

## Configuration file (`config.toml`)

Orien stores user settings at `%APPDATA%\orien\Orien\config\config.toml`. Missing keys fall back to their struct defaults (`#[serde(default)]`).

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `theme_mode` | `string` | `"system"` | `"system"`, `"dark"`, or `"light"` |
| `library_roots` | `string[]` | `[]` | Indexed music folder paths |
| `volume` | `float` | `0.85` | Linear output volume (`0.0` to `1.0`) |
| `muted` | `bool` | `false` | Mute state |
| `shuffle` | `bool` | `false` | Queue shuffle enabled |
| `repeat` | `string` | `"Off"` | `"Off"`, `"All"`, or `"One"` |
| `replay_gain_mode` | `string` | `"Track"` | `"Off"`, `"Track"`, or `"Album"` |
| `replay_gain_preamp_db` | `float` | `0.0` | ReplayGain preamp offset (`-6.0` to `+6.0` dB) |
| `output_device` | `string?` | `null` | Preferred output device name (`null` uses system default) |
| `output_mode` | `string` | `"shared"` | `"shared"` or `"exclusive"` (WASAPI Exclusive) |
| `dither_mode` | `string` | `"auto"` | `"off"`, `"auto"`, `"tpdf"`, or `"high_pass_tpdf"` |
| `buffer_profile` | `string` | `"balanced"` | `"low_latency"` (`150 ms`), `"balanced"` (`350 ms`), or `"high_stability"` (`700 ms`) |
| `resampler_profile` | `string` | `"balanced"` | `"fast"` (`Blackman / 512`), `"balanced"` (`BlackmanHarris2 / 1024`), or `"reference"` (`BlackmanHarris2 / 4096`) |
| `show_queue_drawer` | `bool` | `false` | Restore Queue drawer open on startup |
| `enable_online_lyrics` | `bool` | `false` | Allow automatic LRCLIB fallback when local `.lrc` / embedded lyrics are absent |
| `album_sort` | `string` | `"title_asc"` | Persistent Albums grid sort order |
| `artist_sort` | `string` | `"name_asc"` | Persistent Artists grid sort order |
| `close_to_tray` | `bool` | `false` | Minimize to system tray instead of exiting on window close |
| `enable_taskbar_controls` | `bool` | `true` | Windows `ITaskbarList3` progress bar and thumbnail transport buttons |
| `enable_animated_gradient` | `bool` | `true` | Animate cover-hue background drift in Now Playing |
| `enable_visualizer` | `bool` | `true` | Enable live spectrum / oscilloscope visualizer in Now Playing |
| `visualizer_style` | `string` | `"mirrored_bars"` | `"mirrored_bars"`, `"smooth_wave"`, or `"stereo_oscilloscope"` |
| `show_now_playing_meters` | `bool` | `false` | Show compact Peak / True Peak / LUFS / Correlation strip in Now Playing |
| `enable_device_profiles` | `bool` | `true` | Automatically save and restore per-device audio profiles on output switch |
| `has_saved_window_bounds` | `bool` | `false` | Whether window position and size have been persisted |

<details>
<summary><strong>Nested configuration sections ([eq], [dsp], [crossfade], [hotkeys], [scrobble], [discord_rpc], [update_check], [device_profiles], [window_bounds])</strong></summary>

| Section / Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `eq.enabled` | `bool` | `false` | Enable EQ and lookahead limiter |
| `eq.mode` | `string` | `"graphic"` | `"graphic"` (10-band) or `"parametric"` (Parametric / AutoEQ) |
| `eq.preamp_db` | `float` | `0.0` | Graphic EQ preamp (`-12.0` to `+12.0` dB) |
| `eq.bands_db` | `float[10]` | `[0.0; 10]` | Graphic EQ band gains (`31 Hz` to `16 kHz`) |
| `eq.active_preset` | `string?` | `null` | Active Graphic EQ preset name |
| `eq.custom_presets` | `EqPreset[]` | `[]` | Saved user Graphic EQ presets |
| `eq.parametric_preamp_db` | `float` | `0.0` | Parametric EQ preamp |
| `eq.parametric_bands` | `ParametricBand[]` | `[]` | Variable-count parametric bands (`PK`, `LSC`, `HSC`, `LP`, `HP`) |
| `eq.active_parametric_profile` | `string?` | `null` | Active saved Parametric / AutoEQ profile name |
| `eq.parametric_profiles` | `ParametricProfile[]` | `[]` | Library of saved Parametric / AutoEQ profiles |
| `dsp.bypass_all` | `bool` | `false` | Direct bit-perfect bypass of EQ, BS2B, stereo balance, mono, and limiter |
| `dsp.bs2b.enabled` | `bool` | `false` | Enable Bauer BS2B headphone crossfeed |
| `dsp.bs2b.preset` | `string` | `"default"` | `"default"`, `"c_moy"`, `"j_meier"`, or `"custom"` |
| `dsp.bs2b.cutoff_hz` | `u32` | `700` | Custom BS2B crossfeed cutoff (`300`–`2000` Hz) |
| `dsp.bs2b.feed_db` | `float` | `4.5` | Custom BS2B feed level (`1.0`–`15.0` dB) |
| `dsp.mono_downmix` | `bool` | `false` | Sum stereo channels to mono |
| `dsp.balance` | `float` | `0.0` | Attenuative stereo L/R balance (`-1.0` to `+1.0`) |
| `crossfade.enabled` | `bool` | `false` | Enable S-curve equal-power crossfade |
| `crossfade.duration_secs` | `float` | `4.0` | Crossfade length (`1.0` to `12.0` s) |
| `crossfade.album_aware` | `bool` | `true` | Keep consecutive tracks from the same album gapless |
| `hotkeys.enabled` | `bool` | `true` | Enable global Windows system hotkeys (`RegisterHotKey`) |
| `hotkeys.play_pause` | `HotkeyBinding?` | `Ctrl+Alt+Space` | Global play/pause shortcut |
| `hotkeys.next_track` | `HotkeyBinding?` | `Ctrl+Alt+Right` | Global next track shortcut |
| `hotkeys.prev_track` | `HotkeyBinding?` | `Ctrl+Alt+Left` | Global previous track shortcut |
| `hotkeys.mute` | `HotkeyBinding?` | `Ctrl+Alt+M` | Global mute toggle shortcut |
| `hotkeys.toggle_favorite` | `HotkeyBinding?` | `Ctrl+Alt+F` | Global favorite toggle shortcut |
| `hotkeys.toggle_mini_player` | `HotkeyBinding?` | `Ctrl+Alt+P` | Global mini player toggle shortcut |
| `scrobble.listenbrainz.*` | `object` | disabled | `enabled`, `api_url` (`https://api.listenbrainz.org`), `token` |
| `scrobble.lastfm.*` | `object` | disabled | `enabled`, `api_key`, `api_secret`, `session_key`, `username` |
| `discord_rpc.*` | `object` | disabled | `enabled`, `client_id` (empty uses built-in ID), `fetch_online_artwork` (`true`) |
| `update_check.check_on_startup` | `bool` | `true` | Check GitHub Releases automatically on launch |
| `update_check.include_prereleases` | `bool` | `true` on `-beta` | Receive `-beta` pre-release notifications |
| `update_check.skipped_version` | `string?` | `null` | Release version dismissed via **Skip This Version** |
| `device_profiles.<device>` | `DeviceAudioProfile` | per device | Saved `volume`, `muted`, `output_mode`, `dither_mode`, `buffer_profile`, `resampler_profile`, `eq`, and `dsp` |
| `window_bounds.x` / `y` | `float` | `120.0` / `80.0` | Last windowed origin |
| `window_bounds.width` / `height` | `float` | `1280.0` / `820.0` | Last windowed dimensions |
| `window_bounds.maximized` | `bool` | `false` | Restore window maximized |

</details>

## Data and cache locations

| Purpose | Windows path |
| :--- | :--- |
| Config file | `%APPDATA%\orien\Orien\config\config.toml` |
| SQLite library database | `%LOCALAPPDATA%\orien\Orien\data\library.db` |
| Artwork thumbnail cache | `%LOCALAPPDATA%\orien\Orien\cache\artwork` |
| Single-instance lock | `%LOCALAPPDATA%\orien\Orien\orien.lock` |

## Keyboard shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play or pause |
| `Left` / `Right` | Seek -5s / +5s |
| `Ctrl+Left` / `Ctrl+Right` | Previous / Next track |
| `Up` / `Down` | Move track selection |
| `Shift+Up` / `Shift+Down` | Extend multi-selection range |
| `Ctrl+Click` / `Shift+Click` | Toggle row / Select contiguous range |
| `Ctrl+A` | Select all visible tracks |
| `Enter` | Play selected track(s) |
| `F` | Toggle favorite on selection or active track |
| `Delete` / `Backspace` | Remove selected items from current playlist |
| `L` | Cycle A-B waveform loop (`Set A` / `Set B` / `Clear`) |
| `M` | Toggle mute |
| `S` / `R` | Toggle shuffle / Cycle repeat mode |
| `Q` | Toggle Queue drawer |
| `Ctrl+K` | Open global Command Palette |
| `Ctrl+F` | Focus inline Quick Filter bar (or Command Palette if unsupported) |
| `Ctrl+E` | Toggle Audio DSP / Equalizer popover |
| `Ctrl+M` | Switch to Mini Player |
| `F11` | Toggle Fullscreen Now Playing |
| `Ctrl+,` | Open Settings |
| `?` / `Ctrl+/` / `F1` | Open Keyboard Shortcuts modal |
| `Esc` | Clear Quick Filter / multi-selection / close modals or fullscreen |
| `Ctrl+Q` | Quit application |

## Supported formats

- **Audio**: `flac`, `alac`, `m4a`, `mp3`, `wav`, `aiff`, `aif`, `ogg`, `opus`, `aac`, `wv`
- **Playlists**: `.m3u`, `.m3u8` (`#EXTM3U`, `#PLAYLIST`, `#EXTINF`)
- **Equalizer Profiles**: EqualizerAPO / AutoEQ `.txt` (`Preamp`, `Filter`, `GraphicEQ`)
- **Lyrics**: Embedded tags, sidecar `.lrc` / `.txt` (multi-timestamp, Enhanced LRC word tags, `[offset:]`), and LRCLIB lookup
