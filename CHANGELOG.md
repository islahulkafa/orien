# Changelog

All notable changes to Orien are documented in this file.

## [0.0.1-beta] - 2026-12-05

Initial public beta release for Windows 10/11 (`x86_64`).

### Audio Engine & DSP
- Gapless Symphonia decoding (`FLAC`, `ALAC`, `M4A`, `MP3`, `WAV`, `AIFF`, `OGG`, `Opus`, `AAC`, `WavPack`) over lock-free `rtrb` ring buffers.
- WASAPI Exclusive event-driven output with automatic `AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED` recovery and Shared-mode `cpal` fallback.
- Real-time `rubato` sinc FFT resampling, 10-band parametric EQ with custom presets, lookahead soft limiter, and album-aware equal-power crossfade.
- Pure-Rust ITU-R BS.1770-4 / EBU R128 loudness scanner with ReplayGain 2.0 preamp and peak headroom telemetry.
- Automatic audio device hotplug detection and recovery: pauses and re-seeks onto the fallback default device on unplug, auto-switches back when the preferred device reconnects, and live-refreshes Settings.

### Playback & Library
- SQLite WAL + FTS5 diacritic-insensitive search (`Ctrl+K` Command Palette), incremental folder scanning, filesystem watching, and Blake3-deduplicated artwork caching.
- Curated playlists with drag-and-drop reordering, `.m3u` / `.m3u8` import and export, embedded and sidecar `.lrc` synced lyrics (plus optional LRCLIB lookup), and `lofty` tag/artwork editing.
- Sample-accurate A-B waveform loop markers, sleep timer with 10-second non-destructive fade-out, and a real-time 32-band `realfft` spectrum visualizer.

### Desktop & Packaging
- GPU-accelerated GPUI interface with dark/light themes, drifting cover-hue Now Playing, Always-on-Top Mini Player, Windows SMTC media controls, system tray, and single-instance IPC.
- Customizable global Windows system hotkeys (`RegisterHotKey`) with interactive shortcut recording and conflict detection in Settings.
- Per-user Windows audio file associations via both the Inno Setup installer and Settings, plus portable ZIP and signed SHA-256 checksum release builds.
