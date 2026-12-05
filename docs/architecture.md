# Orien architecture

This document explains how Orien separates audio DSP, library persistence, platform integration, and GPU rendering across workspace crates, and how audio samples flow from disk to hardware output without blocking the UI thread.

## Workspace crate boundaries

Orien splits responsibilities into six focused crates so the real-time audio pipeline and SQLite indexer have zero dependency on UI toolkits:

| Crate | Responsibility | Key dependencies |
| :--- | :--- | :--- |
| `orien-core` | Domain models, `Config`, `PlaybackQueue`, `MediaSource` | `serde`, `toml` |
| `orien-audio` | Decoding, DSP stages, EBU R128 scanner, WASAPI / `cpal` output | `symphonia`, `rubato`, `realfft`, `rtrb`, `wasapi`, `cpal` |
| `orien-library` | SQLite WAL + FTS5 database, scanner, `lofty` tagger, M3U8, lyrics | `rusqlite`, `lofty`, `notify`, `rayon`, `image`, `blake3` |
| `orien-platform` | Windows SMTC, system tray, single-instance IPC, native file dialogs | `souvlaki`, `rfd`, `directories` |
| `orien-ui` | Theme tokens (`Theme`), SVG asset bundle, custom GPUI elements | `gpui` |
| `orien-app` | Application state (`AppState`), views, ticker, and window lifecycle | `gpui`, `gpui_platform`, `crossbeam-channel` |

## Real-time audio pipeline

`AudioEngine` runs decoding, resampling, and DSP on a dedicated background thread (`orien-audio-decoder`) decoupled from the OS audio callback by bounded lock-free `rtrb` ring buffers.

```mermaid
flowchart LR
    File["LocalFileSource"] --> Decoder["SymphoniaDecoder"]
    Decoder --> RG["ReplayGainStage"]
    RG --> Xfade["CrossfadeMixer"]
    Xfade --> Resample["ResamplerPipeline (rubato)"]
    Resample --> EQ["GraphicEqStage (10-band)"]
    EQ --> Limiter["SoftLimiterStage"]
    Limiter --> Ring["rtrb PCM Ring"]
    Ring --> Out["WASAPI Exclusive / cpal Shared"]
    Out --> Tap["rtrb Mono Tap (32-band FFT)"]
```

### Lock-free telemetry and sleep fade

The output callback reads `AtomicTelemetry` lock-free atomics for playback state, frame-accurate position (`start_position_ms` across `TrackBoundary` transitions and A-B loop wraps), volume, mute, and `fade_scale`. Sleep timer fade-outs modulate `fade_scale` independently of user volume, so pausing or resuming restores the configured volume without mutation.

### WASAPI Exclusive alignment

When `output_mode` is set to `OutputMode::Exclusive`, `open_exclusive_stream` negotiates `F32`, `I32(24)`, `I24Packed`, or `I16` formats at the track's native sample rate. If `IAudioClient::Initialize` returns `0x88890019` (`AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`), Orien queries `get_buffer_size()`, computes the aligned 100-ns period, re-acquires `IAudioClient`, and retries initialization before falling back to Shared mode.

## Library persistence and concurrency

`LibraryService` uses SQLite in `WAL` mode (`PRAGMA journal_mode = WAL`) to allow concurrent read queries (`LibraryDb::open_readonly`) from background UI tasks while serializing writes through a single `Mutex<LibraryDb>`.

- **Full-Text Search**: `tracks_fts` (`unicode61 remove_diacritics 2`) stays synchronized with `tracks` via `AFTER INSERT`, `AFTER DELETE`, and `AFTER UPDATE` triggers.
- **Non-Destructive Rescans**: `upsert_tracks_batch` uses `COALESCE(excluded.replay_gain_*, tracks.replay_gain_*)` so EBU R128 gains computed inside Orien survive folder rescans.
- **Playlists**: `playlists` and `playlist_items` store user-curated track order by integer `position` with `ON DELETE CASCADE` cleanup.
