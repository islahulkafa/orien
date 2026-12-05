# <img src="docs/assets/orien-logo.svg" width="36" height="36" alt="Orien logo" align="absmiddle" /> Orien

[![Rust](https://img.shields.io/badge/Rust-1.90%2B-B85A1F?style=flat-square)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20WASAPI-2D3239?style=flat-square)](https://github.com/islahulkafa/orien)
[![License](https://img.shields.io/badge/License-MIT-3D9A6B?style=flat-square)](LICENSE)

A bit-accurate desktop music player and local library manager written in Rust and GPUI.
Built around a lock-free Symphonia and WASAPI Exclusive audio pipeline with EBU R128 loudness normalization, parametric EQ, and an FTS5-indexed SQLite library.

---

## Highlights

- **Bit-Accurate Audio Engine**: Gapless Symphonia decoding, WASAPI Exclusive event-driven output with automatic buffer alignment, Shared fallback via `cpal`, and `rubato` sinc FFT resampling.
- **Mastering-Grade DSP**: 10-band parametric EQ with lookahead soft limiter, album-aware equal-power crossfade, ReplayGain 2.0 preamp, and pure-Rust ITU-R BS.1770-4 / EBU R128 loudness scanning.
- **Playback Precision**: Sample-accurate A-B waveform loop markers, sleep timer with 10-second non-destructive fade-out, and a real-time 32-band `realfft` spectrum analyzer.
- **Fast Local Library**: SQLite WAL + FTS5 diacritic-insensitive search (`Ctrl+K`), incremental folder scanning with live filesystem watching, and LRU-cached album artwork.
- **Playlists & Tagging**: Curated SQLite playlists with drag-and-drop reordering, `#EXTM3U` / `.m3u8` import and export, LRC synced lyrics (local and LRCLIB), and `lofty` tag, artwork, and ReplayGain editing.
- **Desktop Integration**: GPU-accelerated GPUI interface with drifting cover-hue Now Playing, Always-on-Top Mini Player, Windows SMTC media controls, system tray, and single-instance IPC.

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
> When **WASAPI Exclusive** is enabled in Settings, Orien matches your DAC's native sample rate and bypasses the Windows mixer. If another application holds exclusive access to the device, playback automatically falls back to Shared mode.

---

## Audio Pipeline

```mermaid
flowchart LR
    Decoder["Symphonia Decoder"] --> RG["ReplayGain 2.0 & Crossfade"]
    RG --> Resampler["Sinc FFT Resampler (rubato)"]
    Resampler --> EQ["10-Band EQ & Lookahead Limiter"]
    EQ --> Ring["Lock-Free Ring Buffer (rtrb)"]
    Ring --> Output["WASAPI Exclusive / Shared (cpal)"]
    Ring --> Tap["32-Band FFT Spectrum Tap"]
```

---

## Reference

<details>
<summary><strong>Keyboard shortcuts</strong></summary>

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

</details>

<details>
<summary><strong>Supported audio formats and data paths</strong></summary>

- **Audio Codecs**: `FLAC`, `ALAC`, `M4A`, `MP3`, `WAV`, `AIFF`, `OGG`, `Opus`, `AAC`, `WavPack (WV)`
- **Playlists & Lyrics**: `.m3u`, `.m3u8` (`#EXTM3U` / `#EXTINF`), embedded and sidecar `.lrc`
- **Local Storage (Windows)**:
  - Config: `%APPDATA%\orien\Orien\config\config.toml`
  - Library DB: `%LOCALAPPDATA%\orien\Orien\data\library.db`
  - Artwork Cache: `%LOCALAPPDATA%\orien\Orien\cache\artwork`

</details>

---

## Documentation

- [Architecture](docs/architecture.md): Crate boundaries, lock-free audio DSP pipeline, WASAPI alignment, and SQLite WAL storage.
- [User Guides](docs/guides.md): Configuring WASAPI Exclusive, EBU R128 loudness analysis, playlists, tag editing, A-B loops, and sleep timer.
- [Configuration Reference](docs/configuration.md): `config.toml` schema, Windows data paths, keyboard shortcuts, and supported formats.

---

## License

Licensed under the [MIT License](LICENSE).
