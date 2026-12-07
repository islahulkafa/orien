# AGENTS.md

## Tech Stack & Environment

- Language: Rust (`rust-version = "1.90"`, `edition = "2024"`)
- Build & Package Manager: Cargo workspace (`Cargo.toml`, `Cargo.lock`)
- UI Framework: GPUI (`gpui`, `gpui_platform` pinned to Zed rev `2593960ff06b1f3e6ad5338b607400621e523d49`)
- Target OS: Windows 10/11 (MSVC toolchain, WASAPI Exclusive + `cpal` Shared)
- Architecture & Docs: [docs/architecture.md](docs/architecture.md), [docs/configuration.md](docs/configuration.md)

| Path | Role |
| :--- | :--- |
| `crates/orien-core` | Domain models, `Config`, `PlaybackQueue`, `MediaSource` |
| `crates/orien-audio` | Symphonia decoder, DSP, EBU R128 loudness, WASAPI / `cpal`, FFT tap |
| `crates/orien-library` | SQLite WAL + FTS5 DB, scanner, `lofty` tagger, M3U8, lyrics, artwork cache |
| `crates/orien-platform` | Windows SMTC, tray, single-instance IPC, `rfd` dialogs, window helpers |
| `crates/orien-ui` | `Theme` tokens, SVG `Icon` assets, custom GPUI components |
| `crates/orien-app` | `AppState`, views, ticker loop, and binary entrypoint |

## Key Commands

- Build workspace: `cargo build --workspace`
- Build app binary: `cargo build --bin orien`
- Run application: `cargo run --bin orien`
- Run all workspace tests: `cargo test --workspace`
- Run crate tests: `cargo test -p orien-library`
- Run single test: `cargo test -p orien-library playlists_crud_and_reorder_work`
- Check formatting: `cargo fmt --all -- --check`
- Apply formatting: `cargo fmt --all`
- Run strict linter: `cargo clippy --workspace --all-targets -- -D warnings`

## Boundaries

- **Always:**
  - Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` before finishing any task.
  - Use `self.library.write()` for SQLite mutations (`INSERT`, `UPDATE`, `DELETE`) and drop the lock guard before mutating `AppState` or calling `set_route`.
  - Dispatch `rfd` file dialogs via `cx.background_executor()` and wrap `window.toggle_fullscreen()` / `win.remove_window()` in `window.defer(...)`.
  - Add idempotent `PRAGMA table_info(...)` checks in `migrate_schema` (`crates/orien-library/src/db.rs`) when adding columns to existing SQLite tables.
- **Ask First:**
  - Adding, upgrading, or removing dependencies in root `Cargo.toml`.
  - Changing the pinned `gpui` / `gpui_platform` Git revision.
  - Altering persisted `config.toml` keys or breaking SQLite table layouts.
- **Never:**
  - Never allocate, lock a `Mutex`, or perform file/network I/O on the real-time audio callback thread (`crates/orien-audio/src/output.rs`, `wasapi_exclusive.rs`).
  - Never call `rfd::FileDialog` or `window.toggle_fullscreen()` synchronously inside GPUI input handlers (`on_click`, `on_key_down`), which triggers re-entrant `RefCell` `App` borrows.
  - Never suppress Clippy lints (`#[allow(...)]`) or comment out failing tests to force a passing build.
  - Never commit `target/`, `.env*`, or `*.log` files.

## Code & Architecture Patterns

### SQLite Read vs Write Connections (`LibraryService`)

```rust
// Good: Acquire writer mutex, drop guard, then update UI state
let created_pid = self
    .library
    .write()
    .ok()
    .and_then(|db| db.create_playlist(&raw_name).ok());
if let Some(pid) = created_pid {
    self.set_route(Route::PlaylistDetail(pid), cx);
}

// Bad: library.read() opens SQLITE_OPEN_READ_ONLY and fails on writes
let _ = self.library.read(|db| db.create_playlist(&raw_name));
```

### GPUI Input Handlers & Win32 Re-Entrancy

```rust
// Good: Defer Win32 window state transitions and offload modal dialogs
window.defer(cx, |win, _| win.toggle_fullscreen());
cx.spawn(async move |this, cx| {
    let picked = cx.background_executor().spawn(async move { pick_m3u_import_file() }).await;
    if let Some(path) = picked {
        let _ = this.update(cx, |s, cx| s.import_m3u_path(path, cx));
    }
}).detach();

// Bad: Synchronous modal loop or SetWindowPos while App is mutably borrowed in dispatch_event
if let Some(path) = pick_m3u_import_file() { self.import_m3u_path(path, cx); }
```

## Release Cadence

- **Beta releases**: every **2 days** (`X.Y.Z-beta`).
- **Stable releases**: every **7 days** (weekly, `X.Y.Z`).
- When unreleased changes exist in `CHANGELOG.md` or the working tree, check recent tag dates (`git for-each-ref --sort=-creatordate --format="%(refname:short) %(creatordate:short)" refs/tags`). If 2+ days have elapsed since the latest beta tag (or 7+ days since the latest stable tag), proactively ask the user whether to prepare and tag the next release.

## Verification Protocol

All four checks must exit with code `0` before claiming a change is complete:

```powershell
cargo fmt --all; if ($?) { cargo clippy --workspace --all-targets -- -D warnings }; if ($?) { cargo test --workspace }; if ($?) { cargo build --bin orien }
```

- Commits must use a single-line imperative header (`<= 72` characters, no conventional prefixes, no body).
