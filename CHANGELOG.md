# Changelog

All notable changes to Orien are documented in this file.

## [Unreleased]

### Added
- TTML Lyrics Support: pure-Rust zero-dependency XML/TTML parser and serializer supporting sidecar `.ttml` discovery, embedded TTML tags, file import, syllable/word karaoke highlights, `ttm:role="x-bg"` background vocals, right-aligned duet agents (`v2`), toggleable `<iTunesMetadata>` and inline translations/romanizations (`Sub` footer toggle), and offset-baked `.ttml` sidecar saving.
- Spotlight Search Library Redesign: upgraded the `Ctrl+K` Command Palette to a `640px` modal with `32x32` cover/avatar thumbnails, `SegmentedTray` category filters (`All`, `Tracks`, `Albums`, `Artists`) cycled via `Tab` / `Shift+Tab`, inline **Play Next** and **Enqueue** track actions, a clear button, and a keyboard hint footer.

### Fixed & Improved
- `TextInput` QoL Overhaul: added text selection (`Ctrl+A`, `Shift+Arrows`, click/drag, double-click word, triple-click all), clipboard `Ctrl+C` / `Ctrl+X` / `Ctrl+V` (blocking copy/cut on masked secrets), `Ctrl+Arrows` / `Ctrl+Backspace` / `Ctrl+Delete` word navigation and deletion, `Ctrl+Z` / `Ctrl+Y` undo/redo, horizontal auto-scroll keeping the caret visible, and proper key bubbling for `Up` / `Down` / `Tab` / `Enter` in the Command Palette and modals.
- Fixed Update Modal freeze and crash on clicking **Download Installer (.exe)**, **Portable (.zip)**, or **GitHub** by offloading `open_url_in_browser` (`ShellExecuteW`) onto `cx.background_executor()`, validating HTTP(S) schemes, and initializing COM on worker threads.

## [0.0.3-beta] - 2026-12-09

### Added
- Studio Reference Hardware UI/UX Redesign: warm-neutral graphite dark and light theme palettes with WCAG contrast verification, `Segoe UI` and `Cascadia Mono` tabular telemetry typography, quiet recessed `SegmentedTray` / `SegmentButton` controls, semantic `ButtonVariant` hierarchy, `240px` sidebar, grouped 3-cluster Transport Bar, frameless `1:1` Album and Artist grids with circular avatar clipping, `860px` max-width Settings layout, and cohesive `12px`/`8px` overlay and modal radii.
- Shortcuts Cheat-Sheet, Folder Browser Upgrades & Docs Sync: grouped two-column Keyboard Shortcuts modal (`?` / `Ctrl+/` / `F1`, Sidebar footer `?` button, and **View App Shortcuts** in **Settings -> Hotkeys**) showing local shortcuts and live Windows global hotkeys; clickable Folder Browser breadcrumbs, recursive **Play All** / **Play Next** / **Enqueue**, inline subfolder Play / Queue buttons, and `Ctrl+F` Quick Filter support; and full documentation sync across `README.md` and `docs/`.
- Audiophile Resampler Profiles & DAC Diagnostics: selectable `Fast` (`Blackman / 512`), `Balanced` (`BlackmanHarris2 / 1024`), and `Reference` (`BlackmanHarris2 / 4096`) `rubato` FFT-Sinc resampler profiles saved per audio device, smart integer-clock-family WASAPI Exclusive rate negotiation (avoiding Shared mixer fallback on sample rate mismatches), asynchronous DAC Exclusive capability probing under Output Devices in **Settings -> Audio**, and live filter/negotiation telemetry in **Signal Path**.
- Lyrics Power-Up: per-track SQLite timing offset (`-100ms` / `+100ms` or `Shift` + click `±500ms`, plus LRC `[offset:]` tag parsing), interactive LRCLIB search/preview/apply modal (works on demand even with auto-lookup off), one-click sidecar `.lrc` export with offset baking, background-offloaded `.lrc` / `.txt` import, and subtle adaptive-tinted Now Playing lyrics footer controls.
- Drag-to-Playlist / Drag-to-Queue & Queue Power Tools: drag single or multi-selected tracks directly from Track Tables onto Sidebar playlists or exact Queue Drawer positions, compact Queue Drawer action strip (`Shuffle Up Next`, `Dedupe`, `Clear Up Next`), atomic Playlist `Deduplicate`, and synchronized gapless preloading / session saving on queue edits.
- Fast Incremental Library Scanner & Scan UX: non-blocking 250-track batched SQLite writes during scans, per-directory folder cover caching, offline root protection preserving disconnected USB/NAS folders (badged `Offline` in **Settings -> Library**), targeted single-file incremental `LibraryWatcher` updates, cooperative scan cancellation, **Force Full Rescan**, compact **Sidebar** progress card, and post-scan summary in **Settings -> Library**.
- Audiophile Metering & Visualizer Modes powered by a lock-free Post-DSP / Pre-Volume stereo audio tap: live L/R Peak-RMS bars with Peak Hold, 4x Catmull-Rom True Peak (`dBTP`) with clip latch, ITU-R BS.1770-4 Momentary `LUFS`, and Stereo Phase Correlation in **Signal Path** and a toggleable compact strip in **Now Playing**, plus three selectable visualizer styles (`Mirrored Bars`, `Smooth Wave`, `Stereo Oscilloscope`) in **Now Playing** and **Settings -> Desktop**.
- Multi-Select Track Operations & Batch Actions across all track lists and playlists (`Click`, `Ctrl+Click`, `Shift+Click`, `Shift+Up/Down`, `Ctrl+A`, `Esc`, and `Delete` in playlists) with a slim selection action bar, batch right-click context menu, order-preserving `Play Next` / `Add to Queue`, batch `Add to Playlist`, batch `Favorite / Unfavorite`, safe mixed-field batch tag editing, and parallel batch EBU R128 loudness analysis.
- Per-Device Audio Profiles with automatic live saving and restoration of volume/mute, Output Mode (`Shared` / `WASAPI Exclusive`), dithering, buffer latency, active EQ/AutoEQ state, and Audiophile DSP across device switches, startup, and hotplug recovery, with safe neutral defaults (`50%` volume cap) for unseen devices, a manager card in **Settings -> Audio**, and profile badges in **Signal Path**.
- Background GitHub Releases update checker with SemVer + prerelease channel support (`Include Beta Pre-releases` toggle), Titlebar update pill, scrollable release notes modal with direct `.exe`/`.zip` download links, and an **Updates** card in **Settings -> Desktop**.

### Fixed & Improved
- Stability & UI Polish: resolved GPUI Win32 re-entrant `RefCell` borrows on fullscreen, mini-player, and tray transitions via `window.spawn` / `cx.spawn`, auto-dismissed `playlist_status_notice` after 4 seconds, switched the Folder Browser Up control to icon-only `ChevronUp`, hid the empty Folder Tracks table on the root folder view, and eliminated DirectWrite font-selection warnings.
- Centered and mirrored the Now Playing spectrum visualizer (`64` symmetric bars radiating outward) with perceptual pink-noise tilt compensation (`+2.8 dB/octave`) and smoother temporal ballistics (`55 ms` attack / `220 ms` decay) to eliminate right-side drop-off and flickering.
- Updated `TextInput` caret color to `theme.text_primary` (white in Dark Theme) instead of the accent color.
- Stopped `TextInput` keystroke bubbling so typing `Space` or pressing arrow keys inside Quick Filter, EQ, or Settings inputs no longer triggers playback or audio seeking, while preserving global `Escape` and `Ctrl` shortcuts.
- Improved Light Theme `text_muted` contrast (`#636872`, WCAG AA), added smooth `UniformListScrollHandle` tracking for keyboard `Up`/`Down` navigation across filtered and playlist track lists, made `Albums` / `Artists` headers responsive when the Queue Drawer is open, and added overflow clipping on `Playlist` and `Queue` columns.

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
