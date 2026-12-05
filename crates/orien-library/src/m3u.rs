use crate::{ArtworkCache, LibraryDb, LibraryError, is_audio_file, scanner::probe_track_row};
use orien_core::{PlaylistId, Track, TrackId};
use std::path::{Component, Path, PathBuf};

/// Parses `#EXTM3U` / `.m3u` / `.m3u8` file content into resolved filesystem paths.
pub fn parse_m3u_entries(content: &str, base_dir: &Path) -> Vec<PathBuf> {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut entries = Vec::new();
    for raw_line in stripped.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let candidate = PathBuf::from(line);
        let resolved = if candidate.is_absolute() {
            candidate
        } else {
            base_dir.join(candidate)
        };
        entries.push(normalize_lexical_path(&resolved));
    }
    entries
}

/// Exports a playlist as extended `#EXTM3U` UTF-8 (`.m3u8`), preferring relative paths
/// when `dest_path` shares a filesystem prefix/drive with the audio files.
pub fn export_m3u8(
    playlist_name: &str,
    tracks: &[Track],
    dest_path: &Path,
) -> Result<(), LibraryError> {
    let base_dir = dest_path.parent().unwrap_or_else(|| Path::new("."));
    let mut out = String::from("#EXTM3U\n");
    if !playlist_name.trim().is_empty() {
        out.push_str(&format!("#PLAYLIST:{}\n", playlist_name.trim()));
    }
    for track in tracks {
        let secs = (track.duration_ms + 500) / 1000;
        out.push_str(&format!(
            "#EXTINF:{secs},{} - {}\n",
            track.artist, track.title
        ));
        let written_path = relative_path(base_dir, &track.path)
            .unwrap_or_else(|| track.path.clone())
            .to_string_lossy()
            .replace('\\', "/");
        out.push_str(&written_path);
        out.push('\n');
    }
    std::fs::write(dest_path, out)?;
    Ok(())
}

/// Imports an `.m3u` or `.m3u8` playlist file into SQLite.
/// Returns `(playlist_id, imported_count, skipped_count)`.
pub fn import_m3u8(
    db: &mut LibraryDb,
    m3u_path: &Path,
    artwork: &ArtworkCache,
) -> Result<(PlaylistId, usize, usize), LibraryError> {
    let content = std::fs::read_to_string(m3u_path)?;
    let base_dir = m3u_path.parent().unwrap_or_else(|| Path::new("."));
    let paths = parse_m3u_entries(&content, base_dir);

    let mut resolved_ids: Vec<TrackId> = Vec::with_capacity(paths.len());
    let mut skipped = 0usize;

    for path in paths {
        if let Some(existing) = db.find_track_by_normalized_path(&path)? {
            resolved_ids.push(existing.id);
            continue;
        }
        let canon = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(existing) = db.find_track_by_normalized_path(&canon)? {
            resolved_ids.push(existing.id);
            continue;
        }
        if canon.is_file()
            && is_audio_file(&canon)
            && let Some(row) = probe_track_row(&canon, artwork)
        {
            db.upsert_tracks_batch(&[row])?;
            if let Some(inserted) = db.find_track_by_normalized_path(&canon)? {
                resolved_ids.push(inserted.id);
                continue;
            }
        }
        skipped += 1;
    }

    let name = m3u_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Imported Playlist");
    let pid = db.create_playlist(name)?;
    let imported = db.add_tracks_to_playlist(pid, &resolved_ids)?;
    Ok((pid, imported, skipped))
}

fn normalize_lexical_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            _ => out.push(comp.as_os_str()),
        }
    }
    out
}

fn relative_path(from_dir: &Path, target: &Path) -> Option<PathBuf> {
    let from_norm = normalize_lexical_path(from_dir);
    let target_norm = normalize_lexical_path(target);
    let from_comps: Vec<Component<'_>> = from_norm.components().collect();
    let target_comps: Vec<Component<'_>> = target_norm.components().collect();
    if from_comps.is_empty() || target_comps.is_empty() {
        return None;
    }
    match (from_comps[0], target_comps[0]) {
        (Component::Prefix(a), Component::Prefix(b))
            if !a
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy()) =>
        {
            return None;
        }
        (Component::Prefix(_), _) | (_, Component::Prefix(_))
            if from_comps[0] != target_comps[0] =>
        {
            return None;
        }
        _ => {}
    }

    let mut common = 0usize;
    while common < from_comps.len()
        && common < target_comps.len()
        && components_equal(from_comps[common], target_comps[common])
    {
        common += 1;
    }
    if common == 0 {
        return None;
    }

    let mut rel = PathBuf::new();
    for _ in common..from_comps.len() {
        rel.push("..");
    }
    for comp in &target_comps[common..] {
        rel.push(comp.as_os_str());
    }
    Some(rel)
}

fn components_equal(a: Component<'_>, b: Component<'_>) -> bool {
    if cfg!(windows) {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewTrackRow, TrackSort};

    #[test]
    fn parses_extended_m3u_and_resolves_relative_paths() {
        let content = "\u{feff}#EXTM3U\n#EXTINF:215,Artist - Track\nsub/../album/01.flac\n\n# comment\nC:/Other/02.mp3\n";
        let entries = parse_m3u_entries(content, Path::new("C:/Music/Playlists"));
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            PathBuf::from("C:/Music/Playlists/album/01.flac")
        );
        assert_eq!(entries[1], PathBuf::from("C:/Other/02.mp3"));
    }

    #[test]
    fn exports_and_imports_m3u8_round_trip() {
        let dir = std::env::temp_dir().join(format!("orien_m3u_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let music_dir = dir.join("Music");
        let pl_dir = dir.join("Playlists");
        std::fs::create_dir_all(&music_dir).unwrap();
        std::fs::create_dir_all(&pl_dir).unwrap();

        let track_path = music_dir.join("01.flac");
        let mut db = LibraryDb::open_in_memory().unwrap();
        db.upsert_tracks_batch(&[NewTrackRow {
            path: track_path.to_string_lossy().to_string(),
            mtime_secs: 10,
            file_size: 100,
            title: "Horizon".to_string(),
            artist: "Orien".to_string(),
            album_artist: "Orien".to_string(),
            album: "Test".to_string(),
            track_number: Some(1),
            disc_number: Some(1),
            year: Some(2026),
            genre: None,
            duration_ms: 120_000,
            codec: "FLAC".to_string(),
            sample_rate: 44_100,
            bit_depth: Some(16),
            bitrate_kbps: None,
            channels: 2,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
            replay_gain_peak: None,
            art_hash: None,
        }])
        .unwrap();

        let tracks = db.query_tracks(TrackSort::AlbumOrder, None).unwrap();
        let m3u_file = pl_dir.join("Roadtrip.m3u8");
        export_m3u8("Roadtrip", &tracks, &m3u_file).unwrap();

        let exported = std::fs::read_to_string(&m3u_file).unwrap();
        assert!(exported.contains("#EXTM3U"));
        assert!(exported.contains("#EXTINF:120,Orien - Horizon"));
        assert!(exported.contains("../Music/01.flac"));

        let art_cache = ArtworkCache::new(dir.join("art"));
        let (pid, imported, skipped) = import_m3u8(&mut db, &m3u_file, &art_cache).unwrap();
        assert_eq!(imported, 1);
        assert_eq!(skipped, 0);
        let pl_tracks = db.get_playlist_tracks(pid).unwrap();
        assert_eq!(pl_tracks.len(), 1);
        assert_eq!(pl_tracks[0].track.title, "Horizon");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
