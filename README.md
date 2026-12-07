# <img src="docs/assets/orien-logo.svg" width="36" height="36" alt="Orien logo" align="absmiddle" /> Orien

[![Rust](https://img.shields.io/badge/Rust-1.90%2B-B85A1F?style=flat-square)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20WASAPI-2D3239?style=flat-square)](https://github.com/islahulkafa/orien)
[![License](https://img.shields.io/badge/License-MIT-3D9A6B?style=flat-square)](LICENSE)

A bit-accurate desktop music player and local library manager written in Rust and GPUI.
Built around a lock-free Symphonia and WASAPI Exclusive audio pipeline with EBU R128 loudness normalization, dual-mode parametric EQ, BS2B crossfeed, real-time audio metering, and an FTS5-indexed SQLite library.

---

## Highlights

- **Bit-Accurate Audio Engine**: Gapless Symphonia decoding, WASAPI Exclusive event-driven output with automatic buffer alignment and smart clock-family rate negotiation, Shared fallback via `cpal`, configurable `Fast` / `Balanced` / `Reference` `rubato` FFT-Sinc resampling, zero-allocation TPDF / HP-TPDF dithering, and per-device WASAPI capability probing.
- **Mastering-Grade DSP & Per-Device Profiles**: 10-band graphic EQ and unlimited-band Parametric / AutoEQ (EqualizerAPO `.txt` import/export) with live frequency-response curve, Bauer BS2B headphone crossfeed, stereo balance / mono downmix, Direct DSP bypass, lookahead soft limiter, EBU R128 (`-18 LUFS`) loudness scanner, and automatic per-device audio profiles across output switches and hotplug events.
- **Real-Time Metering & Visualizers**: Post-DSP / pre-volume lock-free stereo tap driving Peak-RMS with Peak Hold, 4x Catmull-Rom True Peak (`dBTP`) with clip latch, ITU-R BS.1770-4 Momentary `LUFS`, Stereo Phase Correlation, and three visualizer modes (`Mirrored Bars`, `Smooth Wave`, `Stereo Oscilloscope`).
- **Fast Local Library & Curation**: SQLite WAL + FTS5 diacritic-insensitive search (`Ctrl+K`), inline Quick Filter (`Ctrl+F`), fast 250-track batched incremental scanner preserving offline USB/NAS roots, folder browser with breadcrumbs and recursive queue actions, multi-select batch editing/loudness, drag-to-playlist / drag-to-queue, `#EXTM3U` / `.m3u8` round-trip, and `lofty` tag/artwork editing.
- **Synced Lyrics Power-Up**: Sidecar `.lrc` / `.txt`, embedded tags, and on-demand LRCLIB search picker with duration delta preview, per-track SQLite timing offset (`±100ms` / `Shift ±500ms`), and one-click `.lrc` sidecar saving.
- **Desktop & Ecosystem Integration**: Drifting cover-hue Now Playing, Always-on-Top Mini Player, Windows SMTC media controls, `ITaskbarList3` progress & thumbnail transport controls, system tray, customizable global Windows hotkeys, Last.fm / ListenBrainz scrobbling with offline SQLite retry queue, Discord Rich Presence, and in-app GitHub Releases update checker.

---

## Preview

| Library | Fullscreen Now Playing |
| :---: | :---: |
| ![Orien Tracks View](docs/assets/tracks-preview.jpg) | ![Orien Fullscreen Now Playing](docs/assets/now-playing-preview.jpg) |

---

## Quickstart

### Prerequisites

- **Rust**: `1.90` or newer (`edition = "2024"`)
- **OS**: Windows 10 / 11 (MSVC toolchain)

### Build and Run

```bash
git clone https://github.com/islahulkafa/orien.git
cd orien
cargo run --release --bin orien
```

Run the workspace test suite:

```bash
cargo test --workspace
```

> [!NOTE]
> When **WASAPI Exclusive** is enabled in Settings, Orien attempts your track's native sample rate first for bit-matched output. If a DAC rejects that rate, Orien negotiates an integer clock-family multiple or nearest supported Exclusive rate (staying isolated from the Windows Shared mixer) and falls back to Shared mode only if the device is busy or rejects all exclusive formats.

---

## Audio Pipeline

```mermaid
flowchart LR
    Decoder["Symphonia Decoder"] --> RG["ReplayGain 2.0 & Crossfade"]
    RG --> Resampler["Rubato FFT-Sinc Resampler"]
    Resampler --> DSP["Graphic / Parametric EQ, BS2B & Stereo"]
    DSP --> Limiter["Soft Limiter"]
    Limiter --> Tap["Post-DSP Stereo Tap (FFT / LUFS / True Peak)"]
    Limiter --> Ring["Lock-Free Ring Buffer (rtrb)"]
    Ring --> Dither["TPDF / HP-TPDF Dithering"]
    Dither --> Output["WASAPI Exclusive / Shared (cpal)"]
```

---

## Reference

<details>
<summary><strong>Keyboard shortcuts (press ? or F1 in Orien)</strong></summary>

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play or pause |
| `Left` / `Right` | Seek -5s / +5s |
| `Ctrl+Left` / `Ctrl+Right` | Previous / Next track |
| `Up` / `Down` / `Shift+Up` / `Shift+Down` | Move or extend track selection |
| `Ctrl+A` / `Enter` | Select all visible tracks / Play selection |
| `F` / `Delete` | Toggle favorite / Remove selected items in playlist |
| `L` | Cycle A-B waveform loop (`Set A` / `Set B` / `Clear`) |
| `M` / `S` / `R` | Toggle mute / Toggle shuffle / Cycle repeat mode |
| `Q` | Toggle Queue drawer |
| `Ctrl+K` / `Ctrl+F` | Open Command Palette / Focus view Quick Filter |
| `Ctrl+E` | Toggle Audio DSP / Equalizer popover |
| `Ctrl+M` | Switch to Mini Player |
| `F11` | Toggle Fullscreen Now Playing |
| `Ctrl+,` | Open Settings |
| `?` / `Ctrl+/` / `F1` | Open Keyboard Shortcuts modal |
| `Esc` | Clear filter / selection / close active modal |
| `Ctrl+Q` | Quit application |

</details>

<details>
<summary><strong>Supported audio formats and data paths</strong></summary>

- **Audio Codecs**: `FLAC`, `ALAC`, `M4A`, `MP3`, `WAV`, `AIFF`, `OGG`, `Opus`, `AAC`, `WavPack (WV)`
- **Playlists & EQ**: `.m3u`, `.m3u8` (`#EXTM3U` / `#EXTINF`), EqualizerAPO / AutoEQ `.txt` parametric filters
- **Lyrics**: Embedded tags, sidecar `.lrc` (multi-timestamp, Enhanced LRC inline word stripping, `[offset:]`), `.txt`, and LRCLIB search/fetch
- **Local Storage (Windows)**:
  - Config: `%APPDATA%\orien\Orien\config\config.toml`
  - Library DB: `%LOCALAPPDATA%\orien\Orien\data\library.db`
  - Artwork Cache: `%LOCALAPPDATA%\orien\Orien\cache\artwork`

</details>

---

## Documentation

- [Architecture](docs/architecture.md): Crate boundaries, lock-free audio DSP pipeline, WASAPI rate negotiation, and SQLite WAL storage.
- [User Guides](docs/guides.md): Configuring WASAPI Exclusive & DAC capabilities, Parametric/AutoEQ, device profiles, EBU R128 loudness, playlists, tag editing, and synced lyrics.
- [Configuration Reference](docs/configuration.md): Complete `config.toml` schema, Windows data paths, keyboard shortcuts, and supported formats.

---

## License

Licensed under the [MIT License](LICENSE).
