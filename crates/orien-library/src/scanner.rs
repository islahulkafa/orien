use crate::{ArtworkCache, LibraryDb, LibraryError, LibraryService, NewTrackRow};
use crossbeam_channel::Sender;
use lofty::file::AudioFile;
use lofty::prelude::{Accessor, ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use orien_core::{ArtHash, Track, TrackId};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;

const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "alac", "m4a", "mp3", "wav", "aiff", "aif", "ogg", "opus", "aac", "wv",
];

const FOLDER_COVER_NAMES: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "cover.webp",
    "folder.jpg",
    "folder.jpeg",
    "folder.png",
    "front.jpg",
    "front.png",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPhase {
    Discovering,
    Scanning,
    Finalizing,
    Done,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ScanOptions {
    pub force_full: bool,
}

#[derive(Debug, Clone)]
pub struct ScanProgress {
    pub phase: ScanPhase,
    pub scanned: usize,
    pub total: usize,
    pub added_or_updated: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub offline_roots: usize,
    pub elapsed_ms: u64,
    pub finished: bool,
    pub cancelled: bool,
}

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            AUDIO_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

pub fn is_folder_cover_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|name| {
            let lower = name.to_ascii_lowercase();
            FOLDER_COVER_NAMES.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

fn normalize_for_prefix(raw: &str) -> String {
    let unified = raw.replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

pub fn path_belongs_to_root(track_path: &str, root: &Path) -> bool {
    let track_norm = normalize_for_prefix(track_path);
    let root_norm = normalize_for_prefix(&root.to_string_lossy());
    if root_norm.is_empty() {
        return false;
    }
    track_norm == root_norm || track_norm.starts_with(&format!("{root_norm}/"))
}

pub fn scan_library(
    db: &mut LibraryDb,
    artwork: &ArtworkCache,
    roots: &[PathBuf],
    progress_tx: Option<&Sender<ScanProgress>>,
) -> Result<ScanProgress, LibraryError> {
    let started = Instant::now();
    let existing = db.existing_file_stamps()?;
    let (online_roots, offline_roots): (Vec<PathBuf>, Vec<PathBuf>) = roots
        .iter()
        .cloned()
        .partition(|r| r.exists() && r.is_dir());
    let mut seen_paths = HashSet::new();
    let mut to_parse: Vec<(PathBuf, i64, i64)> = Vec::new();
    let mut unchanged = 0usize;

    for root in &online_roots {
        for entry in WalkDir::new(root).follow_links(true).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() || !is_audio_file(path) {
                continue;
            }
            let norm = path.to_string_lossy().to_string();
            seen_paths.insert(norm.clone());

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let mtime = meta_mtime_secs(&meta);
            let size = meta.len() as i64;

            if let Some(&(old_mtime, old_size)) = existing.get(&norm)
                && old_mtime == mtime
                && old_size == size
            {
                unchanged += 1;
                continue;
            }

            to_parse.push((path.to_path_buf(), mtime, size));
        }
    }

    let total = to_parse.len();
    let counter = AtomicUsize::new(0);
    let dir_covers: Mutex<HashMap<PathBuf, Option<String>>> = Mutex::new(HashMap::new());

    let parsed: Vec<NewTrackRow> = to_parse
        .par_iter()
        .filter_map(|(path, mtime, size)| {
            let row =
                extract_track_metadata_cached(path, *mtime, *size, artwork, Some(&dir_covers));
            let done = counter.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(tx) = progress_tx
                && (done.is_multiple_of(32) || done == total)
            {
                let _ = tx.send(ScanProgress {
                    phase: ScanPhase::Scanning,
                    scanned: done,
                    total,
                    added_or_updated: done,
                    removed: 0,
                    unchanged,
                    offline_roots: offline_roots.len(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    finished: false,
                    cancelled: false,
                });
            }
            row
        })
        .collect();

    for chunk in parsed.chunks(250) {
        db.upsert_tracks_batch(chunk)?;
    }

    let stale: Vec<String> = existing
        .keys()
        .filter(|p| {
            !seen_paths.contains(*p) && !offline_roots.iter().any(|r| path_belongs_to_root(p, r))
        })
        .cloned()
        .collect();
    let removed = db.delete_paths_batch(&stale)?;

    let summary = ScanProgress {
        phase: ScanPhase::Done,
        scanned: total,
        total,
        added_or_updated: parsed.len(),
        removed,
        unchanged,
        offline_roots: offline_roots.len(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        finished: true,
        cancelled: false,
    };
    if let Some(tx) = progress_tx {
        let _ = tx.send(summary.clone());
    }
    Ok(summary)
}

pub fn scan_library_incremental(
    library: &LibraryService,
    artwork: &ArtworkCache,
    roots: &[PathBuf],
    options: ScanOptions,
    cancel: &AtomicBool,
    progress_tx: Option<&Sender<ScanProgress>>,
) -> Result<ScanProgress, LibraryError> {
    let started = Instant::now();
    let (online_roots, offline_roots): (Vec<PathBuf>, Vec<PathBuf>) = roots
        .iter()
        .cloned()
        .partition(|r| r.exists() && r.is_dir());

    if let Some(tx) = progress_tx {
        let _ = tx.send(ScanProgress {
            phase: ScanPhase::Discovering,
            scanned: 0,
            total: 0,
            added_or_updated: 0,
            removed: 0,
            unchanged: 0,
            offline_roots: offline_roots.len(),
            elapsed_ms: 0,
            finished: false,
            cancelled: false,
        });
    }

    let existing = library.read(|db| db.existing_file_stamps())?;
    let mut seen_paths = HashSet::new();
    let mut to_parse: Vec<(PathBuf, i64, i64)> = Vec::new();
    let mut unchanged = 0usize;
    let mut walked = 0usize;

    for root in &online_roots {
        for entry in WalkDir::new(root).follow_links(true).into_iter().flatten() {
            walked += 1;
            if walked.is_multiple_of(64) && cancel.load(Ordering::Acquire) {
                let cancelled = ScanProgress {
                    phase: ScanPhase::Cancelled,
                    scanned: 0,
                    total: 0,
                    added_or_updated: 0,
                    removed: 0,
                    unchanged,
                    offline_roots: offline_roots.len(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    finished: true,
                    cancelled: true,
                };
                if let Some(tx) = progress_tx {
                    let _ = tx.send(cancelled.clone());
                }
                return Ok(cancelled);
            }

            let path = entry.path();
            if !path.is_file() || !is_audio_file(path) {
                continue;
            }
            let norm = path.to_string_lossy().to_string();
            seen_paths.insert(norm.clone());

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let mtime = meta_mtime_secs(&meta);
            let size = meta.len() as i64;

            if !options.force_full
                && let Some(&(old_mtime, old_size)) = existing.get(&norm)
                && old_mtime == mtime
                && old_size == size
            {
                unchanged += 1;
                continue;
            }

            to_parse.push((path.to_path_buf(), mtime, size));
        }
    }

    let total = to_parse.len();
    let counter = AtomicUsize::new(0);
    let mut added_or_updated = 0usize;
    let dir_covers: Mutex<HashMap<PathBuf, Option<String>>> = Mutex::new(HashMap::new());

    if let Some(tx) = progress_tx {
        let _ = tx.send(ScanProgress {
            phase: ScanPhase::Scanning,
            scanned: 0,
            total,
            added_or_updated: 0,
            removed: 0,
            unchanged,
            offline_roots: offline_roots.len(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            finished: false,
            cancelled: false,
        });
    }

    for chunk in to_parse.chunks(250) {
        if cancel.load(Ordering::Acquire) {
            let cancelled = ScanProgress {
                phase: ScanPhase::Cancelled,
                scanned: counter.load(Ordering::Relaxed),
                total,
                added_or_updated,
                removed: 0,
                unchanged,
                offline_roots: offline_roots.len(),
                elapsed_ms: started.elapsed().as_millis() as u64,
                finished: true,
                cancelled: true,
            };
            if let Some(tx) = progress_tx {
                let _ = tx.send(cancelled.clone());
            }
            return Ok(cancelled);
        }

        let parsed: Vec<NewTrackRow> = chunk
            .par_iter()
            .filter_map(|(path, mtime, size)| {
                if cancel.load(Ordering::Acquire) {
                    return None;
                }
                let row =
                    extract_track_metadata_cached(path, *mtime, *size, artwork, Some(&dir_covers));
                let done = counter.fetch_add(1, Ordering::Relaxed) + 1;
                if let Some(tx) = progress_tx
                    && (done.is_multiple_of(32) || done == total)
                {
                    let _ = tx.send(ScanProgress {
                        phase: ScanPhase::Scanning,
                        scanned: done,
                        total,
                        added_or_updated: added_or_updated + done.min(chunk.len()),
                        removed: 0,
                        unchanged,
                        offline_roots: offline_roots.len(),
                        elapsed_ms: started.elapsed().as_millis() as u64,
                        finished: false,
                        cancelled: false,
                    });
                }
                row
            })
            .collect();

        if !parsed.is_empty() {
            added_or_updated += parsed.len();
            let mut db = library.write()?;
            db.upsert_tracks_batch(&parsed)?;
        }
    }

    if cancel.load(Ordering::Acquire) {
        let cancelled = ScanProgress {
            phase: ScanPhase::Cancelled,
            scanned: counter.load(Ordering::Relaxed),
            total,
            added_or_updated,
            removed: 0,
            unchanged,
            offline_roots: offline_roots.len(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            finished: true,
            cancelled: true,
        };
        if let Some(tx) = progress_tx {
            let _ = tx.send(cancelled.clone());
        }
        return Ok(cancelled);
    }

    if let Some(tx) = progress_tx {
        let _ = tx.send(ScanProgress {
            phase: ScanPhase::Finalizing,
            scanned: total,
            total,
            added_or_updated,
            removed: 0,
            unchanged,
            offline_roots: offline_roots.len(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            finished: false,
            cancelled: false,
        });
    }

    let stale: Vec<String> = existing
        .keys()
        .filter(|p| {
            !seen_paths.contains(*p) && !offline_roots.iter().any(|r| path_belongs_to_root(p, r))
        })
        .cloned()
        .collect();
    let removed = if stale.is_empty() {
        0
    } else {
        let mut db = library.write()?;
        db.delete_paths_batch(&stale)?
    };

    let summary = ScanProgress {
        phase: ScanPhase::Done,
        scanned: total,
        total,
        added_or_updated,
        removed,
        unchanged,
        offline_roots: offline_roots.len(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        finished: true,
        cancelled: false,
    };
    if let Some(tx) = progress_tx {
        let _ = tx.send(summary.clone());
    }
    Ok(summary)
}

pub fn apply_incremental_paths(
    library: &LibraryService,
    artwork: &ArtworkCache,
    roots: &[PathBuf],
    paths: &[PathBuf],
) -> Result<(usize, usize), LibraryError> {
    let mut seen = HashSet::new();
    let mut to_probe = Vec::new();
    let mut to_delete = Vec::new();

    for p in paths {
        if !seen.insert(p.clone()) || !is_audio_file(p) {
            continue;
        }
        if p.is_file() {
            to_probe.push(p.clone());
        } else if !p.exists() {
            let p_str = p.to_string_lossy().to_string();
            let owner_online = roots
                .iter()
                .find(|r| path_belongs_to_root(&p_str, r))
                .is_some_and(|r| r.exists() && r.is_dir());
            if owner_online {
                to_delete.push(p_str);
            }
        }
    }

    let dir_covers: Mutex<HashMap<PathBuf, Option<String>>> = Mutex::new(HashMap::new());
    let rows: Vec<NewTrackRow> = to_probe
        .par_iter()
        .filter_map(|p| {
            let meta = fs::metadata(p).ok()?;
            let mtime = meta_mtime_secs(&meta);
            let size = meta.len() as i64;
            extract_track_metadata_cached(p, mtime, size, artwork, Some(&dir_covers))
        })
        .collect();

    let upserted = rows.len();
    let removed = if rows.is_empty() && to_delete.is_empty() {
        0
    } else {
        let mut db = library.write()?;
        if !rows.is_empty() {
            db.upsert_tracks_batch(&rows)?;
        }
        if !to_delete.is_empty() {
            db.delete_paths_batch(&to_delete)?
        } else {
            0
        }
    };

    Ok((upserted, removed))
}

fn meta_mtime_secs(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn extract_track_metadata_cached(
    path: &Path,
    mtime_secs: i64,
    file_size: i64,
    artwork: &ArtworkCache,
    dir_covers: Option<&Mutex<HashMap<PathBuf, Option<String>>>>,
) -> Option<NewTrackRow> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let props = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Title")
        .to_string();

    let title = tag
        .and_then(|t| t.title().map(|s| s.into_owned()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_title);

    let artist = tag
        .and_then(|t| t.artist().map(|s| s.into_owned()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown Artist".to_string());

    let album_artist = tag
        .and_then(|t| t.get_string(ItemKey::AlbumArtist).map(str::to_string))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| artist.clone());

    let album = tag
        .and_then(|t| t.album().map(|s| s.into_owned()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown Album".to_string());

    let track_number = tag.and_then(|t| t.track());
    let disc_number = tag.and_then(|t| t.disk());
    let year = tag.and_then(|t| t.date().map(|d| d.year as u32));
    let genre = tag.and_then(|t| t.genre().map(|s| s.into_owned()));

    let replay_gain_track_db = tag
        .and_then(|t| t.get_string(ItemKey::ReplayGainTrackGain))
        .and_then(parse_db_value);
    let replay_gain_album_db = tag
        .and_then(|t| t.get_string(ItemKey::ReplayGainAlbumGain))
        .and_then(parse_db_value);
    let replay_gain_peak = tag
        .and_then(|t| t.get_string(ItemKey::ReplayGainTrackPeak))
        .and_then(|s| s.trim().parse::<f32>().ok());

    let embedded_pic = tag.and_then(|t| t.pictures().first()).map(|p| p.data());
    let art_hash = if let Some(bytes) = embedded_pic {
        artwork.store_if_missing(bytes).ok().map(|h| h.0)
    } else if let Some(cache_map) = dir_covers
        && let Some(dir) = path.parent()
    {
        let cached = cache_map.lock().ok().and_then(|g| g.get(dir).cloned());
        if let Some(hit) = cached {
            hit
        } else {
            let computed = find_folder_cover(path)
                .and_then(|bytes| artwork.store_if_missing(&bytes).ok().map(|h| h.0));
            if let Ok(mut g) = cache_map.lock() {
                g.insert(dir.to_path_buf(), computed.clone());
            }
            computed
        }
    } else {
        find_folder_cover(path).and_then(|bytes| artwork.store_if_missing(&bytes).ok().map(|h| h.0))
    };

    let codec = format!("{:?}", tagged.file_type()).to_uppercase();

    Some(NewTrackRow {
        path: path.to_string_lossy().to_string(),
        mtime_secs,
        file_size,
        title,
        artist,
        album_artist,
        album,
        track_number,
        disc_number,
        year,
        genre,
        duration_ms: props.duration().as_millis() as u64,
        codec,
        sample_rate: props.sample_rate().unwrap_or(44_100),
        bit_depth: props.bit_depth().map(|b| b as u16),
        bitrate_kbps: props.audio_bitrate(),
        channels: props.channels().unwrap_or(2) as u16,
        replay_gain_track_db,
        replay_gain_album_db,
        replay_gain_peak,
        art_hash,
    })
}

fn parse_db_value(raw: &str) -> Option<f32> {
    let trimmed = raw
        .trim()
        .trim_end_matches("dB")
        .trim_end_matches("db")
        .trim();
    trimmed.parse::<f32>().ok()
}

pub fn probe_track_row(path: &Path, artwork: &ArtworkCache) -> Option<NewTrackRow> {
    if !path.is_file() || !is_audio_file(path) {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    let mtime = meta_mtime_secs(&meta);
    let size = meta.len() as i64;
    extract_track_metadata_cached(path, mtime, size, artwork, None)
}

pub fn probe_single_track(
    path: &Path,
    artwork: &ArtworkCache,
    ephemeral_id: TrackId,
) -> Option<Track> {
    let row = probe_track_row(path, artwork)?;

    Some(Track {
        id: ephemeral_id,
        path: path.to_path_buf(),
        title: row.title,
        artist: row.artist,
        album_artist: row.album_artist,
        album: row.album,
        track_number: row.track_number,
        disc_number: row.disc_number,
        year: row.year,
        genre: row.genre,
        duration_ms: row.duration_ms,
        codec: row.codec,
        sample_rate: row.sample_rate,
        bit_depth: row.bit_depth,
        bitrate_kbps: row.bitrate_kbps,
        channels: row.channels,
        replay_gain_track_db: row.replay_gain_track_db,
        replay_gain_album_db: row.replay_gain_album_db,
        replay_gain_peak: row.replay_gain_peak,
        art_hash: row.art_hash.map(ArtHash),
        is_favorite: false,
        play_count: 0,
        last_played_at: None,
        date_added: 0,
    })
}

fn find_folder_cover(track_path: &Path) -> Option<Vec<u8>> {
    let dir = track_path.parent()?;
    for name in FOLDER_COVER_NAMES {
        let candidate = dir.join(name);
        if candidate.is_file()
            && let Ok(bytes) = fs::read(candidate)
        {
            return Some(bytes);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_synthetic_wav_track() {
        let dir = std::env::temp_dir().join(format!("orien_probe_test_{}", std::process::id()));
        let art_dir = dir.join("art");
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("sample_tone.wav");

        // Minimal valid PCM WAV (44.1kHz, 16-bit stereo, 100ms silence = 17640 data bytes)
        let data_bytes: u32 = 4410 * 4;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&2_u16.to_le_bytes()); // channels
        wav.extend_from_slice(&44_100_u32.to_le_bytes());
        wav.extend_from_slice(&(44_100_u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(wav.len() + data_bytes as usize, 0);
        fs::write(&wav_path, wav).unwrap();

        let cache = ArtworkCache::new(art_dir);
        let probed = probe_single_track(&wav_path, &cache, TrackId(-1)).unwrap();
        assert_eq!(probed.id, TrackId(-1));
        assert_eq!(probed.title, "sample_tone");
        assert_eq!(probed.sample_rate, 44_100);
        assert_eq!(probed.channels, 2);

        let _ = fs::remove_dir_all(dir);
    }

    fn write_test_wav(path: &Path) {
        let data_bytes: u32 = 4410 * 4;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&44_100_u32.to_le_bytes());
        wav.extend_from_slice(&(44_100_u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(wav.len() + data_bytes as usize, 0);
        fs::write(path, wav).unwrap();
    }

    #[test]
    fn incremental_scan_skips_unchanged_and_preserves_offline_roots() {
        let base = std::env::temp_dir().join(format!("orien_inc_scan_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root_online = base.join("online");
        let root_offline = base.join("offline_drive");
        fs::create_dir_all(&root_online).unwrap();
        fs::create_dir_all(&root_offline).unwrap();

        let w1 = root_online.join("a.wav");
        let w2 = root_offline.join("b.wav");
        write_test_wav(&w1);
        write_test_wav(&w2);

        let db_path = base.join("lib.db");
        let svc = LibraryService::open(&db_path).unwrap();
        let art = ArtworkCache::new(base.join("art"));
        let cancel = AtomicBool::new(false);
        let roots = vec![root_online.clone(), root_offline.clone()];

        let first = scan_library_incremental(
            &svc,
            &art,
            &roots,
            ScanOptions { force_full: false },
            &cancel,
            None,
        )
        .unwrap();
        assert_eq!(first.added_or_updated, 2);
        assert_eq!(first.unchanged, 0);
        assert_eq!(first.offline_roots, 0);

        // Second incremental scan skips both unchanged files
        let second = scan_library_incremental(
            &svc,
            &art,
            &roots,
            ScanOptions { force_full: false },
            &cancel,
            None,
        )
        .unwrap();
        assert_eq!(second.added_or_updated, 0);
        assert_eq!(second.unchanged, 2);

        // Force full rescan re-parses both
        let forced = scan_library_incremental(
            &svc,
            &art,
            &roots,
            ScanOptions { force_full: true },
            &cancel,
            None,
        )
        .unwrap();
        assert_eq!(forced.added_or_updated, 2);
        assert_eq!(forced.unchanged, 0);

        // Simulate offline_drive disconnected + w1 deleted on online drive
        fs::remove_dir_all(&root_offline).unwrap();
        fs::remove_file(&w1).unwrap();

        let after_disconnect = scan_library_incremental(
            &svc,
            &art,
            &roots,
            ScanOptions { force_full: false },
            &cancel,
            None,
        )
        .unwrap();
        assert_eq!(after_disconnect.removed, 1);
        assert_eq!(after_disconnect.offline_roots, 1);

        let remaining = svc
            .read(|db| db.query_tracks(crate::TrackSort::TitleAsc, None))
            .unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].path, w2);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn incremental_paths_and_cancellation_behave_safely() {
        let base = std::env::temp_dir().join(format!("orien_inc_paths_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("music");
        fs::create_dir_all(&root).unwrap();
        let w1 = root.join("track1.wav");
        write_test_wav(&w1);

        let svc = LibraryService::open(&base.join("lib.db")).unwrap();
        let art = ArtworkCache::new(base.join("art"));
        let roots = vec![root.clone()];

        let (upserted, removed) =
            apply_incremental_paths(&svc, &art, &roots, std::slice::from_ref(&w1)).unwrap();
        assert_eq!(upserted, 1);
        assert_eq!(removed, 0);

        // Pre-cancelled scan must not prune existing tracks
        let cancel = AtomicBool::new(true);
        let res = scan_library_incremental(
            &svc,
            &art,
            &roots,
            ScanOptions { force_full: false },
            &cancel,
            None,
        )
        .unwrap();
        assert!(res.cancelled);

        fs::remove_file(&w1).unwrap();
        let (up2, rm2) = apply_incremental_paths(&svc, &art, &roots, &[w1]).unwrap();
        assert_eq!(up2, 0);
        assert_eq!(rm2, 1);

        let _ = fs::remove_dir_all(base);
    }
}
