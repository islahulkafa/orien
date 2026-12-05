use crate::{ArtworkCache, LibraryDb, LibraryError, NewTrackRow};
use crossbeam_channel::Sender;
use lofty::file::AudioFile;
use lofty::prelude::{Accessor, ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use orien_core::{ArtHash, Track, TrackId};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;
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

#[derive(Debug, Clone)]
pub struct ScanProgress {
    pub scanned: usize,
    pub total: usize,
    pub added_or_updated: usize,
    pub removed: usize,
    pub finished: bool,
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

pub fn scan_library(
    db: &mut LibraryDb,
    artwork: &ArtworkCache,
    roots: &[PathBuf],
    progress_tx: Option<&Sender<ScanProgress>>,
) -> Result<ScanProgress, LibraryError> {
    let existing = db.existing_file_stamps()?;
    let mut seen_paths = HashSet::new();
    let mut to_parse: Vec<(PathBuf, i64, i64)> = Vec::new();

    for root in roots {
        if !root.exists() {
            continue;
        }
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
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = meta.len() as i64;

            if let Some(&(old_mtime, old_size)) = existing.get(&norm)
                && old_mtime == mtime
                && old_size == size
            {
                continue;
            }

            to_parse.push((path.to_path_buf(), mtime, size));
        }
    }

    let total = to_parse.len();
    let counter = AtomicUsize::new(0);

    let parsed: Vec<NewTrackRow> = to_parse
        .par_iter()
        .filter_map(|(path, mtime, size)| {
            let row = extract_track_metadata(path, *mtime, *size, artwork);
            let done = counter.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(tx) = progress_tx
                && (done.is_multiple_of(32) || done == total)
            {
                let _ = tx.send(ScanProgress {
                    scanned: done,
                    total,
                    added_or_updated: done,
                    removed: 0,
                    finished: false,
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
        .filter(|p| !seen_paths.contains(*p))
        .cloned()
        .collect();
    let removed = db.delete_paths_batch(&stale)?;

    let summary = ScanProgress {
        scanned: total,
        total,
        added_or_updated: parsed.len(),
        removed,
        finished: true,
    };
    if let Some(tx) = progress_tx {
        let _ = tx.send(summary.clone());
    }
    Ok(summary)
}

fn extract_track_metadata(
    path: &Path,
    mtime_secs: i64,
    file_size: i64,
    artwork: &ArtworkCache,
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
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let size = meta.len() as i64;
    extract_track_metadata(path, mtime, size, artwork)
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
}
