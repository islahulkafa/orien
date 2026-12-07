# Orien architecture

This document explains how Orien separates audio DSP, library persistence, platform integration, and GPU rendering across workspace crates, and how audio samples flow from disk to hardware output without blocking the UI thread.

## Workspace crate boundaries

Orien splits responsibilities into six focused crates so the real-time audio pipeline and SQLite indexer have zero dependency on UI toolkits:

| Crate | Responsibility | Key dependencies |
| :--- | :--- | :--- |
| `orien-core` | Domain models, `Config`, `PlaybackQueue`, EqualizerAPO parser, `MediaSource` | `serde`, `toml` |
| `orien-audio` | Decoding, DSP stages, EBU R128 scanner, metering, dithering, WASAPI / `cpal` output | `symphonia`, `rubato`, `realfft`, `rtrb`, `wasapi`, `cpal` |
| `orien-library` | SQLite WAL + FTS5 database, incremental scanner, `lofty` tagger, M3U8, lyrics, artwork | `rusqlite`, `lofty`, `notify`, `rayon`, `walkdir`, `image`, `blake3`, `ureq` |
| `orien-platform` | Windows SMTC, taskbar `ITaskbarList3`, tray, hotkeys, scrobbling, Discord RPC, updater, dialogs | `souvlaki`, `windows`, `tray-icon`, `rfd`, `directories`, `ureq` |
| `orien-ui` | Theme tokens (`Theme`), SVG `Icon` bundle, Spectrum/Oscilloscope, Audio Meters, GPUI controls | `gpui` |
| `orien-app` | Application state (`AppState`), views, 60 FPS ticker, and desktop entrypoint | `gpui`, `gpui_platform`, `crossbeam-channel` |

## Real-time audio pipeline

`AudioEngine` runs decoding, resampling, and DSP on a dedicated background thread (`orien-audio-decoder`) decoupled from the OS audio callback by bounded lock-free `rtrb` ring buffers (`150 / 350 / 700 ms` via `BufferProfile`).

```mermaid
flowchart LR
    File["LocalFileSource"] --> Decoder["SymphoniaDecoder"]
    Decoder --> RG["ReplayGainStage"]
    RG --> Xfade["CrossfadeMixer (S-Curve)"]
    Xfade --> Resample["ResamplerPipeline (rubato FFT-Sinc)"]
    Resample --> EQ["Graphic / Parametric EQ"]
    EQ --> BS2B["BS2B Crossfeed & Stereo Stage"]
    BS2B --> Limiter["SoftLimiterStage"]
    Limiter --> Ring["rtrb PCM Ring"]
    Ring --> Tap["rtrb Stereo Tap (FFT / True Peak / LUFS)"]
    Ring --> Out["TPDF Dither + WASAPI Exclusive / cpal Shared"]
```

### Resampler profiles and DSP chain

- **Resampler Profiles**: `ResamplerPipeline` uses `rubato::Fft<f32>::new_custom` with `FixedSync::Both` across three curated presets (`Fast`: `Blackman / 512`, `Balanced`: `BlackmanHarris2 / 1024`, `Reference`: `BlackmanHarris2 / 4096`). When source and device sample rates match, resampling is bypassed for bit-matched playback.
- **DSP & Direct Bypass**: `DspChain` sequences 10-band `GraphicEqStage` or variable-band `ParametricEqStage` (`PK`, `LSC`, `HSC`, `LP`, `HP`), Bauer `Bs2bStage` headphone crossfeed, attenuative `StereoStage` balance/mono downmix, and `SoftLimiterStage`. Enabling `dsp.bypass_all` bypasses all non-linear processing bit-identically.
- **Zero-Allocation Dithering**: `TpdfDitherer` quantizes `f32` samples directly inside the audio callback into `i16`, packed 24-bit `I24Packed`, or `I32(24)` with flat TPDF or first-order High-Pass TPDF noise shaping when `dither_mode` requires it (`Auto` enables TPDF whenever DSP, ReplayGain, resampling, or volume attenuation is active).

### Lock-free telemetry and post-DSP metering

- **Playback Telemetry**: The real-time output callback reads `AtomicTelemetry` lock-free atomics for playback state, frame-accurate position (`start_position_ms` across `TrackBoundary` transitions and A-B loop wraps), volume, mute, and `fade_scale`. Sleep timer fade-outs modulate `fade_scale` independently of user volume.
- **Post-DSP / Pre-Volume Stereo Tap**: Both `cpal` Shared and WASAPI Exclusive callbacks push stereo `[f32; 2]` samples post-DSP / pre-volume into a lock-free `rtrb` tap drained on the UI ticker to feed `SpectrumAnalyzer` (`SPECTRUM_BANDS = 32` rendered as 64 symmetric bars, waveform, or triggered stereo oscilloscope) and `AudioMeter` (L/R Peak-RMS, 4x Catmull-Rom True Peak `dBTP`, 400 ms Momentary `LUFS` via BS.1770-4 K-weighting, and phase correlation).

### WASAPI Exclusive negotiation and alignment

When `output_mode` is set to `OutputMode::Exclusive`:
1. `open_exclusive_stream` tries `32-bit Float`, `24-in-32`, `I24Packed`, and `16-bit Int` at the track's native sample rate first for bit-matched playback.
2. If the DAC rejects the track's native rate, Orien probes supported standard audiophile rates (`44.1`–`384 kHz`) on `IAudioClient` and chooses the best clock-family multiple/divisor or nearest supported Exclusive rate before falling back to Shared mode (preventing unnecessary Windows Shared mixer resampling on 48/96 kHz-locked hardware).
3. If `IAudioClient::Initialize` returns `0x88890019` (`AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`), Orien queries `get_buffer_size()`, computes the aligned 100-ns period, re-acquires `IAudioClient`, and retries initialization.
4. When playback pauses, stops, finishes, or restores in a paused state, Orien releases the exclusive `IAudioClient` cleanly so other applications are not muted while idle.

## Library persistence and concurrency

`LibraryService` uses SQLite in `WAL` mode (`PRAGMA journal_mode = WAL`) to allow concurrent read queries (`LibraryDb::open_readonly`) from background tasks while serializing writes through a single `Mutex<LibraryDb>`:

- **Incremental Scanning & Offline Roots**: `scan_library_incremental` walks directories with `WalkDir`, hashes artwork via `blake3` with per-directory folder cover caching, probes metadata in parallel with `rayon`, commits 250-track batches asynchronously, skips unchanged files (`mtime_secs` + `file_size`), preserves disconnected USB/NAS roots during pruning (`Offline` badge), and checks a cooperative `AtomicBool` cancel flag. `LibraryWatcher` batches filesystem events for targeted single-file upserts/deletions.
- **Full-Text Search**: `tracks_fts` (`unicode61 remove_diacritics 2`) stays synchronized with `tracks` via SQL triggers.
- **Non-Destructive Rescans**: `upsert_tracks_batch` uses `COALESCE(excluded.replay_gain_*, tracks.replay_gain_*)` so computed EBU R128 gains survive folder rescans.
- **Playlists & Lyrics Cache**: `playlists` and `playlist_items` store ordered track entries (`ON DELETE CASCADE`). `lyrics_cache` persists resolved `Lyrics`, `LyricsSource`, and per-track `offset_ms` timing shifts alongside `scrobble_queue` and `remote_art_cache`.
