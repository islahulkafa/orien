# Changelog

All notable changes to Orien are documented in this file.

## [Unreleased]

## [0.0.2-beta] - 2026-12-06

### Added
- Windows taskbar integration (`ITaskbarList3`) with hover thumbnail transport buttons (`Previous`, `Play / Pause`, `Next`), live taskbar progress bar, Explorer restart recovery, and a toggle in **Settings -> Desktop**.
- Per-view Quick Filter bar in `Tracks`, `Albums`, `Artists`, `Favorites`, and `Recently Played` headers (`Ctrl+F` to focus, `Escape` to clear, `Ctrl+K` for global Command Palette).
- Persistent Album sorting (`Title`, `Artist`, `Year`, `Added`, `Tracks`) and Artist sorting (`Name`, `Albums`, `Tracks`) with ascending/descending direction toggle.
- Live analytical EQ frequency-response curve (`20 Hz`–`20 kHz` log scale, `±15 dB`) in the Audio DSP popover for both `10-Band Graphic` and `Parametric / AutoEQ` modes.
- Zero-allocation TPDF and High-Pass TPDF output dithering (`Off`, `Auto`, `TPDF`, `HP-TPDF`) for `16-bit` and `24-bit` integer output with automatic bit-exact bypass when untouched.
- Configurable Output Buffer Latency profiles (`Low Latency`, `Balanced`, `High Stability`) scaling both `rtrb` ring capacity (`150 / 350 / 700 ms`) and WASAPI Exclusive hardware period with live latency telemetry in Signal Path.
- Dual-mode Equalizer (`10-Band Graphic` | `Parametric / AutoEQ`) with EqualizerAPO `.txt` import & export, saved named parametric headphone profiles, and per-band filter/frequency/gain/Q editing (`PK`, `LSC`, `HSC`, `LP`, `HP`).
- Bauer BS2B headphone crossfeed (`Default`, `C. Moy`, `J. Meier`, and `Custom` cutoff/feed controls), attenuative Stereo L/R Balance, Mono Downmix, and a master **Direct / Bypass All DSP** switch with Signal Path telemetry.
- ListenBrainz and Last.fm scrobbling with Playing Now updates, 50% / 4-minute actual-listen tracking, browser auth flow with pure-Rust MD5 signing, custom server URL support, and a persistent SQLite offline retry queue.
- Native Windows Discord Rich Presence (`\\.\pipe\discord-ipc`) with built-in default Client ID, live progress timestamps, clear-on-pause behavior, and SQLite-cached online album artwork lookup.
- Tabbed Settings navigation (`Audio`, `Library`, `Desktop`, `Hotkeys`, `Integrations`) and masked secret text inputs.

### Fixed & Improved
- Released the WASAPI Exclusive audio endpoint (`IAudioClient`) whenever playback is stopped, paused, finished, or restored in a paused state, preventing Orien from muting other Windows applications while idle.
- Fixed Windows SMTC metadata and cover thumbnail updates by initializing COM (`COINIT_MULTITHREADED`) on the media thread, correcting `file://` path formatting for WinRT, and retrying without cover on thumbnail errors.
- Scaled up Orien's app icon across the titlebar, taskbar, `.ico`, and a dedicated transparent-background system tray icon.
- Eliminated track-start ring underruns and `flush_ring` timeout races by priming the ring buffer before playback, extending `wait_for_ring_flush`, and pre-filling the initial WASAPI Exclusive buffer with silence.
- Fixed audio/metadata desync on track transitions by emitting `TrackBoundary` at crossfade completion, clearing the active stream on decode errors, and ignoring stale `TrackStarted` events.
- Smoothed crossfade transitions with S-curve equal-power easing, soft-limiter protection during overlap, and graceful completion when the outgoing track hits EOF early.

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
