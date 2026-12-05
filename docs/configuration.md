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
| `show_queue_drawer` | `bool` | `false` | Restore Queue drawer open on startup |
| `enable_online_lyrics` | `bool` | `false` | Allow LRCLIB fallback when local `.lrc` / embedded lyrics are absent |
| `close_to_tray` | `bool` | `false` | Minimize to system tray instead of exiting on window close |
| `enable_animated_gradient` | `bool` | `true` | Animate cover-hue background drift in Now Playing |
| `enable_visualizer` | `bool` | `true` | Enable 32-band FFT spectrum visualizer in Now Playing |
| `has_saved_window_bounds` | `bool` | `false` | Whether window position and size have been persisted |

<details>
<summary><strong>Nested configuration sections ([eq], [crossfade], [hotkeys], [window_bounds])</strong></summary>

| Section / Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `eq.enabled` | `bool` | `false` | Enable 10-band parametric EQ and lookahead limiter |
| `eq.preamp_db` | `float` | `0.0` | EQ preamp (`-12.0` to `+12.0` dB) |
| `eq.bands_db` | `float[10]` | `[0.0; 10]` | Band gains (`32 Hz` to `16 kHz`) |
| `eq.active_preset` | `string?` | `null` | Active preset name |
| `eq.custom_presets` | `EqPreset[]` | `[]` | Saved user EQ presets |
| `crossfade.enabled` | `bool` | `false` | Enable equal-power crossfade |
| `crossfade.duration_secs` | `float` | `4.0` | Crossfade length (`1.0` to `12.0` s) |
| `crossfade.album_aware` | `bool` | `true` | Keep consecutive tracks from the same album gapless |
| `hotkeys.enabled` | `bool` | `true` | Enable global Windows system hotkeys (`RegisterHotKey`) |
| `hotkeys.play_pause` | `HotkeyBinding?` | `Ctrl+Alt+Space` | Global play/pause shortcut |
| `hotkeys.next_track` | `HotkeyBinding?` | `Ctrl+Alt+Right` | Global next track shortcut |
| `hotkeys.prev_track` | `HotkeyBinding?` | `Ctrl+Alt+Left` | Global previous track shortcut |
| `hotkeys.mute` | `HotkeyBinding?` | `Ctrl+Alt+M` | Global mute toggle shortcut |
| `hotkeys.toggle_favorite` | `HotkeyBinding?` | `Ctrl+Alt+F` | Global favorite toggle shortcut |
| `hotkeys.toggle_mini_player` | `HotkeyBinding?` | `Ctrl+Alt+P` | Global mini player toggle shortcut |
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
| `L` | Cycle A-B waveform loop (`Set A` / `Set B` / `Clear`) |
| `F` | Toggle favorite on selected or active track |
| `M` | Toggle mute |
| `S` / `R` | Toggle shuffle / Cycle repeat mode |
| `Q` | Toggle Queue drawer |
| `Ctrl+K` / `Ctrl+F` | Open Command Palette |
| `Ctrl+E` | Toggle Equalizer popover |
| `Ctrl+M` | Switch to Mini Player |
| `F11` | Toggle Fullscreen Now Playing |
| `Ctrl+,` | Open Settings |
| `Ctrl+Q` | Quit application |

## Supported formats

- **Audio**: `flac`, `alac`, `m4a`, `mp3`, `wav`, `aiff`, `aif`, `ogg`, `opus`, `aac`, `wv`
- **Playlists**: `.m3u`, `.m3u8` (`#EXTM3U`, `#PLAYLIST`, `#EXTINF`)
- **Lyrics**: Embedded tags and sidecar `.lrc` (standard and multi-timestamp synced lines, plus plain text fallback)
