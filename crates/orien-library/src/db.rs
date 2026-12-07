use crate::LibraryError;
use orien_core::{
    Album, AlbumId, AlbumSort, ArtHash, Artist, ArtistId, ArtistSort, CachedLyrics, FolderEntry,
    Lyrics, LyricsSource, PendingScrobble, Playlist, PlaylistId, ScrobbleProvider, SessionState,
    Track, TrackId, WaveformPeaks,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const TRACK_COLUMNS: &str = "id, path, title, artist, album_artist, album,
    track_number, disc_number, year, genre, duration_ms,
    codec, sample_rate, bit_depth, bitrate_kbps, channels,
    replay_gain_track_db, replay_gain_album_db, replay_gain_peak,
    art_hash, is_favorite, play_count, last_played_at, date_added";

#[derive(Debug, Clone, Default)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
}

#[derive(Debug, Clone)]
pub struct PlaylistEntry {
    pub item_id: i64,
    pub position: usize,
    pub track: Track,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackSort {
    #[default]
    AlbumOrder,
    AlbumAsc,
    AlbumDesc,
    TitleAsc,
    TitleDesc,
    ArtistAsc,
    ArtistDesc,
    DurationAsc,
    DurationDesc,
    DateAddedDesc,
    PlayCountDesc,
}

#[derive(Debug, Clone)]
pub struct NewTrackRow {
    pub path: String,
    pub mtime_secs: i64,
    pub file_size: i64,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub codec: String,
    pub sample_rate: u32,
    pub bit_depth: Option<u16>,
    pub bitrate_kbps: Option<u32>,
    pub channels: u16,
    pub replay_gain_track_db: Option<f32>,
    pub replay_gain_album_db: Option<f32>,
    pub replay_gain_peak: Option<f32>,
    pub art_hash: Option<String>,
}

pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    pub fn open(path: &Path) -> Result<Self, LibraryError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(include_str!("schema.sql"))?;
        migrate_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_readonly(path: &Path) -> Result<Self, LibraryError> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(std::time::Duration::from_millis(500))?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self, LibraryError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(include_str!("schema.sql"))?;
        migrate_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn remove_root(&mut self, root: &Path) -> Result<usize, LibraryError> {
        let root_str = root.to_string_lossy().to_string();
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM library_roots WHERE path = ?1",
            params![root_str],
        )?;
        let prefix = format!("{}%", root.to_string_lossy());
        let deleted = tx.execute("DELETE FROM tracks WHERE path LIKE ?1", params![prefix])?;
        tx.commit()?;
        Ok(deleted)
    }

    pub fn add_root(&self, path: &Path) -> Result<(), LibraryError> {
        let now = unix_now();
        self.conn.execute(
            "INSERT OR IGNORE INTO library_roots (path, added_at) VALUES (?1, ?2)",
            params![path.to_string_lossy().as_ref(), now],
        )?;
        Ok(())
    }

    pub fn list_roots(&self) -> Result<Vec<PathBuf>, LibraryError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM library_roots ORDER BY added_at ASC")?;
        let rows = stmt.query_map([], |row| {
            let p: String = row.get(0)?;
            Ok(PathBuf::from(p))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn existing_file_stamps(&self) -> Result<HashMap<String, (i64, i64)>, LibraryError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, mtime_secs, file_size FROM tracks")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut map = HashMap::new();
        for r in rows {
            let (p, mtime, size) = r?;
            map.insert(p, (mtime, size));
        }
        Ok(map)
    }

    pub fn upsert_tracks_batch(&mut self, tracks: &[NewTrackRow]) -> Result<(), LibraryError> {
        if tracks.is_empty() {
            return Ok(());
        }
        let now = unix_now();
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO tracks (
                    path, mtime_secs, file_size, title, artist, album_artist, album,
                    track_number, disc_number, year, genre, duration_ms, codec,
                    sample_rate, bit_depth, bitrate_kbps, channels,
                    replay_gain_track_db, replay_gain_album_db, replay_gain_peak,
                    art_hash, date_added
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17,
                    ?18, ?19, ?20,
                    ?21, ?22
                )
                ON CONFLICT(path) DO UPDATE SET
                    mtime_secs = excluded.mtime_secs,
                    file_size = excluded.file_size,
                    title = excluded.title,
                    artist = excluded.artist,
                    album_artist = excluded.album_artist,
                    album = excluded.album,
                    track_number = excluded.track_number,
                    disc_number = excluded.disc_number,
                    year = excluded.year,
                    genre = excluded.genre,
                    duration_ms = excluded.duration_ms,
                    codec = excluded.codec,
                    sample_rate = excluded.sample_rate,
                    bit_depth = excluded.bit_depth,
                    bitrate_kbps = excluded.bitrate_kbps,
                    channels = excluded.channels,
                    replay_gain_track_db = COALESCE(excluded.replay_gain_track_db, tracks.replay_gain_track_db),
                    replay_gain_album_db = COALESCE(excluded.replay_gain_album_db, tracks.replay_gain_album_db),
                    replay_gain_peak = COALESCE(excluded.replay_gain_peak, tracks.replay_gain_peak),
                    art_hash = excluded.art_hash",
            )?;

            for t in tracks {
                stmt.execute(params![
                    t.path,
                    t.mtime_secs,
                    t.file_size,
                    t.title,
                    t.artist,
                    t.album_artist,
                    t.album,
                    t.track_number,
                    t.disc_number,
                    t.year,
                    t.genre,
                    t.duration_ms as i64,
                    t.codec,
                    t.sample_rate,
                    t.bit_depth,
                    t.bitrate_kbps,
                    t.channels,
                    t.replay_gain_track_db,
                    t.replay_gain_album_db,
                    t.replay_gain_peak,
                    t.art_hash,
                    now,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_paths_batch(&mut self, paths: &[String]) -> Result<usize, LibraryError> {
        if paths.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut deleted = 0;
        {
            let mut stmt = tx.prepare_cached("DELETE FROM tracks WHERE path = ?1")?;
            for p in paths {
                deleted += stmt.execute(params![p])?;
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn query_tracks(
        &self,
        sort: TrackSort,
        search_query: Option<&str>,
    ) -> Result<Vec<Track>, LibraryError> {
        let order_clause = match sort {
            TrackSort::AlbumOrder => {
                "ORDER BY t.album_artist COLLATE NOCASE ASC, t.album COLLATE NOCASE ASC, COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 0) ASC, t.title COLLATE NOCASE ASC"
            }
            TrackSort::AlbumAsc => {
                "ORDER BY t.album COLLATE NOCASE ASC, COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 0) ASC, t.title COLLATE NOCASE ASC"
            }
            TrackSort::AlbumDesc => {
                "ORDER BY t.album COLLATE NOCASE DESC, COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 0) ASC, t.title COLLATE NOCASE ASC"
            }
            TrackSort::TitleAsc => "ORDER BY t.title COLLATE NOCASE ASC",
            TrackSort::TitleDesc => "ORDER BY t.title COLLATE NOCASE DESC",
            TrackSort::ArtistAsc => {
                "ORDER BY t.artist COLLATE NOCASE ASC, t.album COLLATE NOCASE ASC, COALESCE(t.track_number, 0) ASC"
            }
            TrackSort::ArtistDesc => {
                "ORDER BY t.artist COLLATE NOCASE DESC, t.album COLLATE NOCASE ASC, COALESCE(t.track_number, 0) ASC"
            }
            TrackSort::DurationAsc => "ORDER BY t.duration_ms ASC",
            TrackSort::DurationDesc => "ORDER BY t.duration_ms DESC",
            TrackSort::DateAddedDesc => "ORDER BY t.date_added DESC, t.id DESC",
            TrackSort::PlayCountDesc => "ORDER BY t.play_count DESC, t.title COLLATE NOCASE ASC",
        };

        let fts = search_query.and_then(build_fts_prefix_query);
        let sql = if fts.is_some() {
            format!(
                "SELECT t.id, t.path, t.title, t.artist, t.album_artist, t.album,
                        t.track_number, t.disc_number, t.year, t.genre, t.duration_ms,
                        t.codec, t.sample_rate, t.bit_depth, t.bitrate_kbps, t.channels,
                        t.replay_gain_track_db, t.replay_gain_album_db, t.replay_gain_peak,
                        t.art_hash, t.is_favorite, t.play_count, t.last_played_at, t.date_added
                 FROM tracks t
                 JOIN tracks_fts f ON f.rowid = t.id
                 WHERE tracks_fts MATCH ?1
                 {order_clause}"
            )
        } else {
            format!(
                "SELECT {TRACK_COLUMNS}
                 FROM tracks t
                 {order_clause}"
            )
        };

        let mut stmt = self.conn.prepare(&sql)?;
        let mut out = Vec::new();
        if let Some(q) = fts {
            let rows = stmt.query_map(params![q], map_track_row)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let rows = stmt.query_map([], map_track_row)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    pub fn query_tracks_missing_replay_gain(&self) -> Result<Vec<Track>, LibraryError> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks WHERE replay_gain_track_db IS NULL
             ORDER BY album_artist COLLATE NOCASE ASC, album COLLATE NOCASE ASC, disc_number ASC, track_number ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], map_track_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_replay_gain_batch(
        &mut self,
        updates: &[(TrackId, f32, Option<f32>, f32)],
    ) -> Result<(), LibraryError> {
        if updates.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE tracks
                 SET replay_gain_track_db = ?2,
                     replay_gain_album_db = COALESCE(?3, replay_gain_album_db),
                     replay_gain_peak = ?4
                 WHERE id = ?1",
            )?;
            for &(id, track_db, album_db, peak) in updates {
                stmt.execute(params![id.0, track_db, album_db, peak])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_track(&self, id: TrackId) -> Result<Option<Track>, LibraryError> {
        let sql = format!("SELECT {TRACK_COLUMNS} FROM tracks WHERE id = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        stmt.query_row(params![id.0], map_track_row)
            .optional()
            .map_err(LibraryError::from)
    }

    pub fn get_track_by_path(&self, path: &Path) -> Result<Option<Track>, LibraryError> {
        let path_str = path.to_string_lossy().to_string();
        let sql = format!("SELECT {TRACK_COLUMNS} FROM tracks WHERE path = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        stmt.query_row(params![path_str], map_track_row)
            .optional()
            .map_err(LibraryError::from)
    }

    pub fn get_tracks_by_ids(
        &self,
        ids: &[TrackId],
    ) -> Result<HashMap<TrackId, Track>, LibraryError> {
        let mut out = HashMap::with_capacity(ids.len());
        let sql = format!("SELECT {TRACK_COLUMNS} FROM tracks WHERE id = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        for &id in ids {
            if let Some(t) = stmt.query_row(params![id.0], map_track_row).optional()? {
                out.insert(id, t);
            }
        }
        Ok(out)
    }

    pub fn query_albums(&self, search_query: Option<&str>) -> Result<Vec<Album>, LibraryError> {
        self.query_albums_sorted(AlbumSort::default(), search_query)
    }

    pub fn query_albums_sorted(
        &self,
        sort: AlbumSort,
        search_query: Option<&str>,
    ) -> Result<Vec<Album>, LibraryError> {
        let order_clause = match sort {
            AlbumSort::TitleAsc => "album COLLATE NOCASE ASC, album_artist COLLATE NOCASE ASC",
            AlbumSort::TitleDesc => "album COLLATE NOCASE DESC, album_artist COLLATE NOCASE ASC",
            AlbumSort::ArtistAsc => {
                "album_artist COLLATE NOCASE ASC, COALESCE(MAX(year), 0) ASC, album COLLATE NOCASE ASC"
            }
            AlbumSort::ArtistDesc => "album_artist COLLATE NOCASE DESC, album COLLATE NOCASE ASC",
            AlbumSort::YearDesc => "COALESCE(MAX(year), 0) DESC, album COLLATE NOCASE ASC",
            AlbumSort::YearAsc => {
                "CASE WHEN MAX(year) IS NULL THEN 1 ELSE 0 END ASC, COALESCE(MAX(year), 0) ASC, album COLLATE NOCASE ASC"
            }
            AlbumSort::RecentlyAddedDesc => "MAX(date_added) DESC, album COLLATE NOCASE ASC",
            AlbumSort::RecentlyAddedAsc => "MAX(date_added) ASC, album COLLATE NOCASE ASC",
            AlbumSort::TracksDesc => "COUNT(*) DESC, album COLLATE NOCASE ASC",
            AlbumSort::TracksAsc => "COUNT(*) ASC, album COLLATE NOCASE ASC",
        };
        let sql = format!(
            "SELECT album_artist || '::' || album AS id,
                    album,
                    album_artist,
                    MAX(year),
                    COUNT(*),
                    COALESCE(SUM(duration_ms), 0),
                    MAX(art_hash),
                    COALESCE(MAX(date_added), 0)
             FROM tracks
             GROUP BY album_artist, album
             ORDER BY {order_clause}"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            let art: Option<String> = row.get(6)?;
            Ok(Album {
                id: AlbumId(row.get(0)?),
                title: row.get(1)?,
                album_artist: row.get(2)?,
                year: row.get(3)?,
                track_count: row.get::<_, u32>(4)?,
                total_duration_ms: row.get::<_, i64>(5)? as u64,
                art_hash: art.map(ArtHash),
                date_added: row.get::<_, i64>(7)?,
            })
        })?;
        let needle = search_query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);
        let mut out = Vec::new();
        for r in rows {
            let album = r?;
            if let Some(ref q) = needle
                && !album.title.to_lowercase().contains(q)
                && !album.album_artist.to_lowercase().contains(q)
            {
                continue;
            }
            out.push(album);
        }
        Ok(out)
    }

    pub fn query_album_tracks(&self, album_id: &AlbumId) -> Result<Vec<Track>, LibraryError> {
        let Some((album_artist, album)) = album_id.0.split_once("::") else {
            return Ok(Vec::new());
        };
        let sql = format!(
            "SELECT {TRACK_COLUMNS}
             FROM tracks
             WHERE album_artist = ?1 AND album = ?2
             ORDER BY COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC, title COLLATE NOCASE ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![album_artist, album], map_track_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn query_artists(&self) -> Result<Vec<Artist>, LibraryError> {
        self.query_artists_sorted(ArtistSort::default())
    }

    pub fn query_artists_sorted(&self, sort: ArtistSort) -> Result<Vec<Artist>, LibraryError> {
        let order_clause = match sort {
            ArtistSort::NameAsc => "album_artist COLLATE NOCASE ASC",
            ArtistSort::NameDesc => "album_artist COLLATE NOCASE DESC",
            ArtistSort::AlbumsDesc => "COUNT(DISTINCT album) DESC, album_artist COLLATE NOCASE ASC",
            ArtistSort::AlbumsAsc => "COUNT(DISTINCT album) ASC, album_artist COLLATE NOCASE ASC",
            ArtistSort::TracksDesc => "COUNT(*) DESC, album_artist COLLATE NOCASE ASC",
            ArtistSort::TracksAsc => "COUNT(*) ASC, album_artist COLLATE NOCASE ASC",
        };
        let sql = format!(
            "SELECT album_artist,
                    COUNT(DISTINCT album),
                    COUNT(*),
                    COALESCE(SUM(duration_ms), 0),
                    MAX(art_hash)
             FROM tracks
             GROUP BY album_artist
             ORDER BY {order_clause}"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            let name: String = row.get(0)?;
            let art: Option<String> = row.get(4)?;
            Ok(Artist {
                id: ArtistId(name.clone()),
                name,
                album_count: row.get(1)?,
                track_count: row.get(2)?,
                total_duration_ms: row.get::<_, i64>(3)? as u64,
                art_hash: art.map(ArtHash),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn query_artist_albums(&self, artist: &ArtistId) -> Result<Vec<Album>, LibraryError> {
        let mut stmt = self.conn.prepare(
            "SELECT album_artist || '::' || album AS id,
                    album,
                    album_artist,
                    MAX(year),
                    COUNT(*),
                    COALESCE(SUM(duration_ms), 0),
                    MAX(art_hash),
                    COALESCE(MAX(date_added), 0)
             FROM tracks
             WHERE album_artist = ?1
             GROUP BY album_artist, album
             ORDER BY COALESCE(MAX(year), 0) DESC, album COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map(params![artist.0], |row| {
            let art: Option<String> = row.get(6)?;
            Ok(Album {
                id: AlbumId(row.get(0)?),
                title: row.get(1)?,
                album_artist: row.get(2)?,
                year: row.get(3)?,
                track_count: row.get::<_, u32>(4)?,
                total_duration_ms: row.get::<_, i64>(5)? as u64,
                art_hash: art.map(ArtHash),
                date_added: row.get::<_, i64>(7)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn query_artist_tracks(&self, artist: &ArtistId) -> Result<Vec<Track>, LibraryError> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS}
             FROM tracks
             WHERE album_artist = ?1
             ORDER BY COALESCE(year, 0) DESC, album COLLATE NOCASE ASC, COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![artist.0], map_track_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn record_play(&self, track_id: TrackId) -> Result<(), LibraryError> {
        let now = unix_now();
        self.conn.execute(
            "UPDATE tracks SET play_count = play_count + 1, last_played_at = ?2 WHERE id = ?1",
            params![track_id.0, now],
        )?;
        Ok(())
    }

    pub fn get_waveform(&self, track_id: TrackId) -> Result<Option<WaveformPeaks>, LibraryError> {
        let mut stmt = self
            .conn
            .prepare("SELECT peaks FROM waveforms WHERE track_id = ?1")?;
        let raw: Option<Vec<u8>> = stmt
            .query_row(params![track_id.0], |row| row.get(0))
            .optional()?;
        Ok(raw.map(|b| WaveformPeaks::from_bytes(&b)))
    }

    pub fn toggle_favorite(&self, track_id: TrackId) -> Result<bool, LibraryError> {
        self.conn.execute(
            "UPDATE tracks SET is_favorite = CASE WHEN is_favorite = 0 THEN 1 ELSE 0 END WHERE id = ?1",
            params![track_id.0],
        )?;
        let fav: i64 = self.conn.query_row(
            "SELECT is_favorite FROM tracks WHERE id = ?1",
            params![track_id.0],
            |row| row.get(0),
        )?;
        Ok(fav != 0)
    }

    pub fn set_favorites_batch(
        &mut self,
        track_ids: &[TrackId],
        favorite: bool,
    ) -> Result<(), LibraryError> {
        if track_ids.is_empty() {
            return Ok(());
        }
        let val = if favorite { 1i64 } else { 0i64 };
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare("UPDATE tracks SET is_favorite = ?1 WHERE id = ?2")?;
            for &id in track_ids {
                if id.0 > 0 {
                    stmt.execute(params![val, id.0])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn query_favorites(&self) -> Result<Vec<Track>, LibraryError> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS}
             FROM tracks
             WHERE is_favorite = 1
             ORDER BY album_artist COLLATE NOCASE ASC, album COLLATE NOCASE ASC, COALESCE(track_number, 0) ASC, title COLLATE NOCASE ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], map_track_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn query_recently_played(&self, limit: usize) -> Result<Vec<Track>, LibraryError> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS}
             FROM tracks
             WHERE last_played_at IS NOT NULL
             ORDER BY last_played_at DESC
             LIMIT ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit as i64], map_track_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn search_all(&self, query: &str, limit: usize) -> Result<SearchResults, LibraryError> {
        let trimmed = query.trim();
        let mut tracks = self.query_tracks(
            TrackSort::TitleAsc,
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            },
        )?;
        tracks.truncate(limit);

        let mut albums = self.query_albums(if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        })?;
        albums.truncate(limit);

        let needle = trimmed.to_lowercase();
        let mut artists: Vec<Artist> = self
            .query_artists()?
            .into_iter()
            .filter(|a| needle.is_empty() || a.name.to_lowercase().contains(&needle))
            .collect();
        artists.truncate(limit);

        Ok(SearchResults {
            tracks,
            albums,
            artists,
        })
    }

    pub fn query_folder_contents(
        &self,
        current_dir: Option<&Path>,
        roots: &[PathBuf],
    ) -> Result<(Vec<FolderEntry>, Vec<Track>), LibraryError> {
        let all_tracks = self.query_tracks(TrackSort::AlbumOrder, None)?;
        let mut folders: BTreeMap<PathBuf, u32> = BTreeMap::new();
        let mut direct_tracks = Vec::new();

        match current_dir {
            None => {
                for root in roots {
                    let count = all_tracks
                        .iter()
                        .filter(|t| t.path.starts_with(root))
                        .count() as u32;
                    folders.insert(root.clone(), count);
                }
            }
            Some(dir) => {
                for track in all_tracks {
                    let Ok(rel) = track.path.strip_prefix(dir) else {
                        continue;
                    };
                    let mut comps = rel.components();
                    let Some(first) = comps.next() else {
                        continue;
                    };
                    if comps.next().is_none() {
                        direct_tracks.push(track);
                    } else {
                        let sub = dir.join(first.as_os_str());
                        *folders.entry(sub).or_insert(0) += 1;
                    }
                }
            }
        }

        let entries = folders
            .into_iter()
            .map(|(path, track_count)| {
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                FolderEntry {
                    name,
                    path,
                    track_count,
                }
            })
            .collect();

        Ok((entries, direct_tracks))
    }

    pub fn query_folder_tracks_recursive(&self, dir: &Path) -> Result<Vec<Track>, LibraryError> {
        let all_tracks = self.query_tracks(TrackSort::AlbumOrder, None)?;
        Ok(all_tracks
            .into_iter()
            .filter(|t| t.path.starts_with(dir))
            .collect())
    }

    pub fn save_session(&self, session: &SessionState) -> Result<(), LibraryError> {
        let json = serde_json::to_string(session).unwrap_or_default();
        self.conn.execute(
            "INSERT OR REPLACE INTO session_state (id, payload, updated_at) VALUES (1, ?1, ?2)",
            params![json, unix_now()],
        )?;
        Ok(())
    }

    pub fn load_session(&self) -> Result<Option<SessionState>, LibraryError> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload FROM session_state WHERE id = 1")?;
        let raw: Option<String> = stmt.query_row([], |row| row.get(0)).optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn get_cached_lyrics(&self, track_id: TrackId) -> Result<Option<Lyrics>, LibraryError> {
        Ok(self.get_cached_lyrics_entry(track_id)?.map(|e| e.lyrics))
    }

    pub fn get_cached_lyrics_entry(
        &self,
        track_id: TrackId,
    ) -> Result<Option<CachedLyrics>, LibraryError> {
        let mut stmt = self.conn.prepare(
            "SELECT kind, payload, source, offset_ms FROM lyrics_cache WHERE track_id = ?1",
        )?;
        let row: Option<(String, String, String, i64)> = stmt
            .query_row(params![track_id.0], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        Ok(row.and_then(|(kind, payload, source, offset_ms)| {
            let lyrics = match kind.as_str() {
                "synced" => serde_json::from_str(&payload).ok().map(Lyrics::Synced)?,
                "plain" => Lyrics::Plain(payload),
                "none" => Lyrics::None,
                _ => return None,
            };
            Some(CachedLyrics {
                lyrics,
                source: LyricsSource::from_db_str(&source),
                offset_ms,
            })
        }))
    }

    pub fn save_cached_lyrics(
        &self,
        track_id: TrackId,
        lyrics: &Lyrics,
    ) -> Result<(), LibraryError> {
        self.save_cached_lyrics_entry(
            track_id,
            &CachedLyrics {
                lyrics: lyrics.clone(),
                source: LyricsSource::None,
                offset_ms: 0,
            },
        )
    }

    pub fn save_cached_lyrics_entry(
        &self,
        track_id: TrackId,
        entry: &CachedLyrics,
    ) -> Result<(), LibraryError> {
        let (kind, payload) = match &entry.lyrics {
            Lyrics::Synced(lines) => ("synced", serde_json::to_string(lines).unwrap_or_default()),
            Lyrics::Plain(text) => ("plain", text.clone()),
            Lyrics::None => ("none", String::new()),
        };
        self.conn.execute(
            "INSERT OR REPLACE INTO lyrics_cache (track_id, kind, payload, source, offset_ms, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                track_id.0,
                kind,
                payload,
                entry.source.as_db_str(),
                entry.offset_ms,
                unix_now()
            ],
        )?;
        Ok(())
    }

    pub fn set_lyrics_offset(&self, track_id: TrackId, offset_ms: i64) -> Result<(), LibraryError> {
        self.conn.execute(
            "UPDATE lyrics_cache SET offset_ms = ?2, updated_at = ?3 WHERE track_id = ?1",
            params![track_id.0, offset_ms, unix_now()],
        )?;
        Ok(())
    }

    pub fn save_waveform(
        &self,
        track_id: TrackId,
        peaks: &WaveformPeaks,
    ) -> Result<(), LibraryError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO waveforms (track_id, peaks) VALUES (?1, ?2)",
            params![track_id.0, peaks.bins.as_slice()],
        )?;
        Ok(())
    }

    pub fn list_playlists(&self) -> Result<Vec<Playlist>, LibraryError> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, COUNT(pi.id) AS track_count,
                    COALESCE(SUM(t.duration_ms), 0) AS total_duration_ms,
                    p.created_at, p.updated_at
             FROM playlists p
             LEFT JOIN playlist_items pi ON pi.playlist_id = p.id
             LEFT JOIN tracks t ON t.id = pi.track_id
             GROUP BY p.id
             ORDER BY p.updated_at DESC, p.id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Playlist {
                id: PlaylistId(row.get(0)?),
                name: row.get(1)?,
                track_count: row.get::<_, i64>(2)? as u32,
                total_duration_ms: row.get::<_, i64>(3)? as u64,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn create_playlist(&self, name: &str) -> Result<PlaylistId, LibraryError> {
        let trimmed = name.trim();
        let final_name = if trimmed.is_empty() {
            "Untitled Playlist"
        } else {
            trimmed
        };
        let now = unix_now();
        self.conn.execute(
            "INSERT INTO playlists (name, created_at, updated_at) VALUES (?1, ?2, ?3)",
            params![final_name, now, now],
        )?;
        Ok(PlaylistId(self.conn.last_insert_rowid()))
    }

    pub fn rename_playlist(&self, id: PlaylistId, name: &str) -> Result<(), LibraryError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![trimmed, unix_now(), id.0],
        )?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: PlaylistId) -> Result<(), LibraryError> {
        self.conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![id.0])?;
        Ok(())
    }

    pub fn get_playlist_tracks(&self, id: PlaylistId) -> Result<Vec<PlaylistEntry>, LibraryError> {
        let prefixed_cols = TRACK_COLUMNS
            .split(',')
            .map(|c| format!("t.{}", c.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT pi.id, pi.position, {prefixed_cols}
             FROM playlist_items pi
             INNER JOIN tracks t ON t.id = pi.track_id
             WHERE pi.playlist_id = ?1
             ORDER BY pi.position ASC, pi.id ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![id.0], |row| {
            let item_id: i64 = row.get(0)?;
            let position: i64 = row.get(1)?;
            let art: Option<String> = row.get(21)?;
            let fav: i64 = row.get(22)?;
            let track = Track {
                id: TrackId(row.get(2)?),
                path: PathBuf::from(row.get::<_, String>(3)?),
                title: row.get(4)?,
                artist: row.get(5)?,
                album_artist: row.get(6)?,
                album: row.get(7)?,
                track_number: row.get(8)?,
                disc_number: row.get(9)?,
                year: row.get(10)?,
                genre: row.get(11)?,
                duration_ms: row.get::<_, i64>(12)? as u64,
                codec: row.get(13)?,
                sample_rate: row.get(14)?,
                bit_depth: row.get(15)?,
                bitrate_kbps: row.get(16)?,
                channels: row.get(17)?,
                replay_gain_track_db: row.get(18)?,
                replay_gain_album_db: row.get(19)?,
                replay_gain_peak: row.get(20)?,
                art_hash: art.map(ArtHash),
                is_favorite: fav != 0,
                play_count: row.get::<_, i64>(23)? as u64,
                last_played_at: row.get(24)?,
                date_added: row.get(25)?,
            };
            Ok(PlaylistEntry {
                item_id,
                position: position.max(0) as usize,
                track,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_tracks_to_playlist(
        &mut self,
        id: PlaylistId,
        track_ids: &[TrackId],
    ) -> Result<usize, LibraryError> {
        if track_ids.is_empty() {
            return Ok(0);
        }
        let now = unix_now();
        let tx = self.conn.transaction()?;
        let start_pos: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_items WHERE playlist_id = ?1",
                params![id.0],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO playlist_items (playlist_id, track_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (offset, &tid) in track_ids.iter().enumerate() {
                if tid.0 <= 0 {
                    continue;
                }
                stmt.execute(params![id.0, tid.0, start_pos + offset as i64, now])?;
                inserted += 1;
            }
        }
        tx.execute(
            "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
            params![now, id.0],
        )?;
        tx.commit()?;
        Ok(inserted)
    }

    pub fn remove_playlist_item(
        &mut self,
        playlist_id: PlaylistId,
        item_id: i64,
    ) -> Result<(), LibraryError> {
        self.remove_playlist_items(playlist_id, &[item_id])
    }

    pub fn remove_playlist_items(
        &mut self,
        playlist_id: PlaylistId,
        item_ids: &[i64],
    ) -> Result<(), LibraryError> {
        if item_ids.is_empty() {
            return Ok(());
        }
        let now = unix_now();
        let tx = self.conn.transaction()?;
        {
            let mut del =
                tx.prepare("DELETE FROM playlist_items WHERE id = ?1 AND playlist_id = ?2")?;
            for &item_id in item_ids {
                del.execute(params![item_id, playlist_id.0])?;
            }
        }
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position ASC, id ASC",
            )?;
            let rows = stmt.query_map(params![playlist_id.0], |r| r.get(0))?;
            rows.filter_map(Result::ok).collect()
        };
        {
            let mut upd = tx.prepare("UPDATE playlist_items SET position = ?1 WHERE id = ?2")?;
            for (pos, iid) in ids.into_iter().enumerate() {
                upd.execute(params![pos as i64, iid])?;
            }
        }
        tx.execute(
            "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
            params![now, playlist_id.0],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn move_playlist_item(
        &mut self,
        playlist_id: PlaylistId,
        from_idx: usize,
        to_idx: usize,
    ) -> Result<(), LibraryError> {
        if from_idx == to_idx {
            return Ok(());
        }
        let now = unix_now();
        let tx = self.conn.transaction()?;
        let mut ids: Vec<i64> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position ASC, id ASC",
            )?;
            let rows = stmt.query_map(params![playlist_id.0], |r| r.get(0))?;
            rows.filter_map(Result::ok).collect()
        };
        if from_idx < ids.len() && to_idx < ids.len() {
            let moved = ids.remove(from_idx);
            ids.insert(to_idx, moved);
            let mut upd = tx.prepare("UPDATE playlist_items SET position = ?1 WHERE id = ?2")?;
            for (pos, iid) in ids.into_iter().enumerate() {
                upd.execute(params![pos as i64, iid])?;
            }
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
                params![now, playlist_id.0],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn deduplicate_playlist(&mut self, playlist_id: PlaylistId) -> Result<usize, LibraryError> {
        let now = unix_now();
        let tx = self.conn.transaction()?;
        let items: Vec<(i64, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT id, track_id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position ASC, id ASC",
            )?;
            let rows = stmt.query_map(params![playlist_id.0], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.filter_map(Result::ok).collect()
        };

        let mut seen = std::collections::HashSet::with_capacity(items.len());
        let mut keep_ids = Vec::with_capacity(items.len());
        let mut drop_ids = Vec::new();
        for (item_id, track_id) in items {
            if seen.insert(track_id) {
                keep_ids.push(item_id);
            } else {
                drop_ids.push(item_id);
            }
        }

        let removed = drop_ids.len();
        if removed > 0 {
            {
                let mut del =
                    tx.prepare("DELETE FROM playlist_items WHERE id = ?1 AND playlist_id = ?2")?;
                for iid in drop_ids {
                    del.execute(params![iid, playlist_id.0])?;
                }
            }
            {
                let mut upd =
                    tx.prepare("UPDATE playlist_items SET position = ?1 WHERE id = ?2")?;
                for (pos, iid) in keep_ids.into_iter().enumerate() {
                    upd.execute(params![pos as i64, iid])?;
                }
            }
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
                params![now, playlist_id.0],
            )?;
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn find_track_by_normalized_path(
        &self,
        path: &Path,
    ) -> Result<Option<Track>, LibraryError> {
        if let Some(exact) = self.get_track_by_path(path)? {
            return Ok(Some(exact));
        }
        let norm = path.to_string_lossy().replace('\\', "/").to_lowercase();
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks WHERE LOWER(REPLACE(path, '\\', '/')) = ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        stmt.query_row(params![norm], map_track_row)
            .optional()
            .map_err(LibraryError::from)
    }

    pub fn enqueue_scrobble(
        &self,
        provider: ScrobbleProvider,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: u64,
        listened_at: i64,
    ) -> Result<i64, LibraryError> {
        self.conn.execute(
            "INSERT INTO scrobble_queue (provider, artist, title, album, duration_secs, listened_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                provider.as_str(),
                artist,
                title,
                album,
                duration_secs as i64,
                listened_at,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_pending_scrobbles(
        &self,
        limit: usize,
    ) -> Result<Vec<PendingScrobble>, LibraryError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, provider, artist, title, album, duration_secs, listened_at, attempts, last_error
             FROM scrobble_queue
             ORDER BY listened_at ASC, id ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let prov_raw: String = row.get(1)?;
            let provider =
                ScrobbleProvider::parse(&prov_raw).unwrap_or(ScrobbleProvider::ListenBrainz);
            Ok(PendingScrobble {
                id: row.get(0)?,
                provider,
                artist: row.get(2)?,
                title: row.get(3)?,
                album: row.get(4)?,
                duration_secs: row.get::<_, i64>(5)?.max(0) as u64,
                listened_at: row.get(6)?,
                attempts: row.get::<_, i64>(7)?.max(0) as u32,
                last_error: row.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_scrobble(&self, id: i64) -> Result<(), LibraryError> {
        self.conn
            .execute("DELETE FROM scrobble_queue WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn record_scrobble_failure(&self, id: i64, error: &str) -> Result<(), LibraryError> {
        self.conn.execute(
            "UPDATE scrobble_queue SET attempts = attempts + 1, last_error = ?2 WHERE id = ?1",
            params![id, error],
        )?;
        Ok(())
    }

    pub fn pending_scrobble_count(&self) -> Result<usize, LibraryError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM scrobble_queue", [], |r| r.get(0))?;
        Ok(count.max(0) as usize)
    }

    pub fn get_remote_art_url(
        &self,
        cache_key: &str,
    ) -> Result<Option<Option<String>>, LibraryError> {
        self.conn
            .query_row(
                "SELECT image_url FROM remote_art_cache WHERE cache_key = ?1",
                params![cache_key],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .map_err(LibraryError::from)
    }

    pub fn set_remote_art_url(
        &self,
        cache_key: &str,
        image_url: Option<&str>,
    ) -> Result<(), LibraryError> {
        let now = unix_now();
        self.conn.execute(
            "INSERT INTO remote_art_cache (cache_key, image_url, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(cache_key) DO UPDATE SET
               image_url = excluded.image_url,
               updated_at = excluded.updated_at",
            params![cache_key, image_url, now],
        )?;
        Ok(())
    }
}

fn map_track_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    let art: Option<String> = row.get(19)?;
    let fav: i64 = row.get(20)?;
    Ok(Track {
        id: TrackId(row.get(0)?),
        path: PathBuf::from(row.get::<_, String>(1)?),
        title: row.get(2)?,
        artist: row.get(3)?,
        album_artist: row.get(4)?,
        album: row.get(5)?,
        track_number: row.get(6)?,
        disc_number: row.get(7)?,
        year: row.get(8)?,
        genre: row.get(9)?,
        duration_ms: row.get::<_, i64>(10)? as u64,
        codec: row.get(11)?,
        sample_rate: row.get(12)?,
        bit_depth: row.get(13)?,
        bitrate_kbps: row.get(14)?,
        channels: row.get(15)?,
        replay_gain_track_db: row.get(16)?,
        replay_gain_album_db: row.get(17)?,
        replay_gain_peak: row.get(18)?,
        art_hash: art.map(ArtHash),
        is_favorite: fav != 0,
        play_count: row.get::<_, i64>(21)? as u64,
        last_played_at: row.get(22)?,
        date_added: row.get(23)?,
    })
}

fn migrate_schema(conn: &Connection) -> Result<(), LibraryError> {
    let mut stmt = conn.prepare("PRAGMA table_info(tracks)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .collect();
    if !cols.iter().any(|c| c == "is_favorite") {
        conn.execute(
            "ALTER TABLE tracks ADD COLUMN is_favorite INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    let mut pl_stmt = conn.prepare("PRAGMA table_info(playlists)")?;
    let pl_cols: Vec<String> = pl_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .collect();
    if !pl_cols.is_empty() && !pl_cols.iter().any(|c| c == "updated_at") {
        conn.execute(
            "ALTER TABLE playlists ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
        conn.execute(
            "UPDATE playlists SET updated_at = created_at WHERE updated_at = 0",
            [],
        )?;
    }

    let mut pi_stmt = conn.prepare("PRAGMA table_info(playlist_items)")?;
    let pi_cols: Vec<String> = pi_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .collect();
    if !pi_cols.is_empty() && !pi_cols.iter().any(|c| c == "added_at") {
        conn.execute(
            "ALTER TABLE playlist_items ADD COLUMN added_at INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }

    let mut lc_stmt = conn.prepare("PRAGMA table_info(lyrics_cache)")?;
    let lc_cols: Vec<String> = lc_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .collect();
    if !lc_cols.is_empty() {
        if !lc_cols.iter().any(|c| c == "source") {
            conn.execute(
                "ALTER TABLE lyrics_cache ADD COLUMN source TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        if !lc_cols.iter().any(|c| c == "offset_ms") {
            conn.execute(
                "ALTER TABLE lyrics_cache ADD COLUMN offset_ms INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
    }

    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tracks_favorite ON tracks (is_favorite) WHERE is_favorite = 1;
         CREATE INDEX IF NOT EXISTS idx_tracks_last_played ON tracks (last_played_at DESC) WHERE last_played_at IS NOT NULL;
         CREATE TABLE IF NOT EXISTS playlists (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             name TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS playlist_items (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
             track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_playlist_items_order
             ON playlist_items (playlist_id, position, id);
         CREATE TABLE IF NOT EXISTS scrobble_queue (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             provider TEXT NOT NULL,
             artist TEXT NOT NULL,
             title TEXT NOT NULL,
             album TEXT NOT NULL,
             duration_secs INTEGER NOT NULL,
             listened_at INTEGER NOT NULL,
             attempts INTEGER NOT NULL DEFAULT 0,
             last_error TEXT
         );
         CREATE TABLE IF NOT EXISTS remote_art_cache (
             cache_key TEXT PRIMARY KEY NOT NULL,
             image_url TEXT,
             updated_at INTEGER NOT NULL
         );",
    )?;
    Ok(())
}

fn build_fts_prefix_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|word| {
            let cleaned: String = word
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{cleaned}\"*"))
            }
        })
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(path: &str, title: &str, artist: &str, album: &str, num: u32) -> NewTrackRow {
        NewTrackRow {
            path: path.to_string(),
            mtime_secs: 100,
            file_size: 2048,
            title: title.to_string(),
            artist: artist.to_string(),
            album_artist: artist.to_string(),
            album: album.to_string(),
            track_number: Some(num),
            disc_number: Some(1),
            year: Some(2024),
            genre: Some("Electronic".to_string()),
            duration_ms: 180_000,
            codec: "FLAC".to_string(),
            sample_rate: 96_000,
            bit_depth: Some(24),
            bitrate_kbps: None,
            channels: 2,
            replay_gain_track_db: Some(-4.2),
            replay_gain_album_db: Some(-4.0),
            replay_gain_peak: Some(0.95),
            art_hash: None,
        }
    }

    #[test]
    fn fts5_search_and_playlists_work() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        db.upsert_tracks_batch(&[
            sample_track("C:/music/01.flac", "Café Midnight", "Ólafur", "Solstice", 1),
            sample_track("C:/music/02.flac", "Dawn Chorus", "Nils", "Echoes", 2),
        ])
        .unwrap();

        // Diacritic-insensitive prefix search
        let res = db
            .query_tracks(TrackSort::AlbumOrder, Some("cafe"))
            .unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].title, "Café Midnight");

        let albums = db.query_albums(None).unwrap();
        assert_eq!(albums.len(), 2);

        let artists = db.query_artists().unwrap();
        assert_eq!(artists.len(), 2);

        // Favorites & recently played
        assert!(db.toggle_favorite(res[0].id).unwrap());
        let favs = db.query_favorites().unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, res[0].id);

        db.record_play(res[0].id).unwrap();
        let recent = db.query_recently_played(10).unwrap();
        assert_eq!(recent.len(), 1);

        // Session & lyrics cache
        let sess = SessionState {
            queue_track_ids: vec![res[0].id],
            current_index: Some(0),
            position_ms: 42_000,
        };
        db.save_session(&sess).unwrap();
        assert_eq!(db.load_session().unwrap(), Some(sess));

        let lyr = Lyrics::Plain("Hello world".to_string());
        db.save_cached_lyrics(res[0].id, &lyr).unwrap();
        assert_eq!(db.get_cached_lyrics(res[0].id).unwrap(), Some(lyr));

        // Folder tree
        let roots = vec![PathBuf::from("C:/music")];
        let (root_entries, _) = db.query_folder_contents(None, &roots).unwrap();
        assert_eq!(root_entries.len(), 1);
        assert_eq!(root_entries[0].track_count, 2);
        let (_, direct) = db
            .query_folder_contents(Some(Path::new("C:/music")), &roots)
            .unwrap();
        assert_eq!(direct.len(), 2);

        // Grouped search
        let grouped = db.search_all("cafe", 10).unwrap();
        assert_eq!(grouped.tracks.len(), 1);

        // Path lookup
        let by_path = db.get_track_by_path(Path::new("C:/music/01.flac")).unwrap();
        assert_eq!(by_path.map(|t| t.id), Some(res[0].id));
        assert!(
            db.get_track_by_path(Path::new("C:/music/missing.flac"))
                .unwrap()
                .is_none()
        );

        // Non-destructive ReplayGain update & rescan preservation
        let mut untagged = sample_track("C:/music/03.flac", "Untagged", "Nils", "Echoes", 3);
        untagged.replay_gain_track_db = None;
        untagged.replay_gain_album_db = None;
        untagged.replay_gain_peak = None;
        db.upsert_tracks_batch(&[untagged.clone()]).unwrap();

        let missing = db.query_tracks_missing_replay_gain().unwrap();
        assert_eq!(missing.len(), 1);
        let uid = missing[0].id;

        db.update_replay_gain_batch(&[(uid, -6.5, Some(-6.2), 0.91)])
            .unwrap();
        assert!(db.query_tracks_missing_replay_gain().unwrap().is_empty());

        db.upsert_tracks_batch(&[untagged]).unwrap();
        let reloaded = db.get_track(uid).unwrap().unwrap();
        assert!((reloaded.replay_gain_track_db.unwrap() - (-6.5)).abs() < 1e-4);
        assert!((reloaded.replay_gain_album_db.unwrap() - (-6.2)).abs() < 1e-4);
    }

    #[test]
    fn playlists_crud_and_reorder_work() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        db.upsert_tracks_batch(&[
            sample_track("C:/music/a.flac", "Alpha", "Artist", "Album", 1),
            sample_track("C:/music/b.flac", "Beta", "Artist", "Album", 2),
        ])
        .unwrap();
        let all = db.query_tracks(TrackSort::AlbumOrder, None).unwrap();
        let t1 = all[0].id;
        let t2 = all[1].id;

        let pid = db.create_playlist("Late Night").unwrap();
        assert_eq!(db.add_tracks_to_playlist(pid, &[t1, t2, t1]).unwrap(), 3);

        let lists = db.list_playlists().unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "Late Night");
        assert_eq!(lists[0].track_count, 3);
        assert_eq!(lists[0].total_duration_ms, 540_000);

        // Move index 2 (duplicate t1) to index 0
        db.move_playlist_item(pid, 2, 0).unwrap();
        let items = db.get_playlist_tracks(pid).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].track.id, t1);
        assert_eq!(items[1].track.id, t1);
        assert_eq!(items[2].track.id, t2);

        // Remove middle duplicate item
        db.remove_playlist_item(pid, items[1].item_id).unwrap();
        let after = db.get_playlist_tracks(pid).unwrap();
        assert_eq!(after.len(), 2);
        assert_eq!(after[0].track.id, t1);
        assert_eq!(after[1].track.id, t2);

        db.rename_playlist(pid, "Chill Mix").unwrap();
        assert_eq!(db.list_playlists().unwrap()[0].name, "Chill Mix");

        db.delete_playlist(pid).unwrap();
        assert!(db.list_playlists().unwrap().is_empty());
    }

    #[test]
    fn migrates_legacy_playlists_table_without_updated_at() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (
                id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE,
                mtime_secs INTEGER NOT NULL, file_size INTEGER NOT NULL,
                title TEXT NOT NULL, artist TEXT NOT NULL, album_artist TEXT NOT NULL,
                album TEXT NOT NULL, track_number INTEGER, disc_number INTEGER,
                year INTEGER, genre TEXT, duration_ms INTEGER NOT NULL,
                codec TEXT NOT NULL, sample_rate INTEGER NOT NULL, bit_depth INTEGER,
                bitrate_kbps INTEGER, channels INTEGER NOT NULL,
                replay_gain_track_db REAL, replay_gain_album_db REAL, replay_gain_peak REAL,
                art_hash TEXT, is_favorite INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0, last_played_at INTEGER,
                date_added INTEGER NOT NULL
            );
            CREATE TABLE playlists (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE playlist_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                position INTEGER NOT NULL
            );
            INSERT INTO tracks (path, mtime_secs, file_size, title, artist, album_artist, album, duration_ms, codec, sample_rate, channels, date_added)
            VALUES ('C:/music/legacy.flac', 1, 100, 'Legacy Track', 'Artist', 'Artist', 'Album', 180000, 'FLAC', 44100, 2, 1);
            INSERT INTO playlists (name, created_at) VALUES ('Legacy', 12345);",
        )
        .unwrap();
        migrate_schema(&conn).unwrap();
        let mut db = LibraryDb { conn };
        let pls = db.list_playlists().unwrap();
        assert_eq!(pls.len(), 1);
        assert_eq!(pls[0].name, "Legacy");
        assert_eq!(pls[0].updated_at, 12345);
        assert_eq!(
            db.add_tracks_to_playlist(pls[0].id, &[TrackId(1)]).unwrap(),
            1
        );
        assert_eq!(db.get_playlist_tracks(pls[0].id).unwrap().len(), 1);
    }

    #[test]
    fn lyrics_cache_migrates_and_persists_source_and_offset() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                mtime_secs INTEGER NOT NULL,
                file_size INTEGER NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album_artist TEXT NOT NULL,
                album TEXT NOT NULL,
                duration_ms INTEGER NOT NULL,
                codec TEXT NOT NULL,
                sample_rate INTEGER NOT NULL,
                channels INTEGER NOT NULL,
                last_played_at INTEGER,
                date_added INTEGER NOT NULL
            );
            CREATE TABLE playlists (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE playlist_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                position INTEGER NOT NULL,
                added_at INTEGER NOT NULL
            );
            CREATE TABLE lyrics_cache (
                track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                payload TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            INSERT INTO tracks (path, mtime_secs, file_size, title, artist, album_artist, album, duration_ms, codec, sample_rate, channels, date_added)
            VALUES ('C:/music/lyr.flac', 1, 100, 'Song', 'Artist', 'Artist', 'Album', 180000, 'FLAC', 44100, 2, 1);
            INSERT INTO lyrics_cache (track_id, kind, payload, updated_at)
            VALUES (1, 'plain', 'Old lyrics', 99);",
        )
        .unwrap();
        migrate_schema(&conn).unwrap();
        let db = LibraryDb { conn };
        let entry = db.get_cached_lyrics_entry(TrackId(1)).unwrap().unwrap();
        assert_eq!(entry.lyrics, Lyrics::Plain("Old lyrics".into()));
        assert_eq!(entry.source, LyricsSource::None);
        assert_eq!(entry.offset_ms, 0);

        db.save_cached_lyrics_entry(
            TrackId(1),
            &CachedLyrics {
                lyrics: Lyrics::Plain("New lyrics".into()),
                source: LyricsSource::LrcLib,
                offset_ms: -250,
            },
        )
        .unwrap();
        db.set_lyrics_offset(TrackId(1), 400).unwrap();
        let updated = db.get_cached_lyrics_entry(TrackId(1)).unwrap().unwrap();
        assert_eq!(updated.source, LyricsSource::LrcLib);
        assert_eq!(updated.offset_ms, 400);
    }

    #[test]
    fn scrobble_queue_and_remote_art_cache_work() {
        let db = LibraryDb::open_in_memory().unwrap();
        assert_eq!(db.pending_scrobble_count().unwrap(), 0);

        let id1 = db
            .enqueue_scrobble(
                ScrobbleProvider::ListenBrainz,
                "Daft Punk",
                "One More Time",
                "Discovery",
                320,
                1_700_000_000,
            )
            .unwrap();
        let id2 = db
            .enqueue_scrobble(
                ScrobbleProvider::LastFm,
                "Nirvana",
                "In Bloom",
                "Nevermind",
                254,
                1_700_000_400,
            )
            .unwrap();
        assert_eq!(db.pending_scrobble_count().unwrap(), 2);

        db.record_scrobble_failure(id1, "timeout").unwrap();
        let pending = db.list_pending_scrobbles(10).unwrap();
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].id, id1);
        assert_eq!(pending[0].attempts, 1);
        assert_eq!(pending[0].last_error.as_deref(), Some("timeout"));

        db.delete_scrobble(id1).unwrap();
        db.delete_scrobble(id2).unwrap();
        assert_eq!(db.pending_scrobble_count().unwrap(), 0);

        assert!(
            db.get_remote_art_url("daft punk||discovery")
                .unwrap()
                .is_none()
        );
        db.set_remote_art_url(
            "daft punk||discovery",
            Some("https://example.com/cover.jpg"),
        )
        .unwrap();
        assert_eq!(
            db.get_remote_art_url("daft punk||discovery").unwrap(),
            Some(Some("https://example.com/cover.jpg".to_string()))
        );
        db.set_remote_art_url("unknown||missing", None).unwrap();
        assert_eq!(
            db.get_remote_art_url("unknown||missing").unwrap(),
            Some(None)
        );
    }

    #[test]
    fn album_and_artist_sorting_work() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let mut t1 = sample_track("C:/a1.flac", "A1", "Zed", "Beta", 1);
        t1.year = Some(2005);
        let mut t2 = sample_track("C:/b1.flac", "B1", "Alpha", "Alpha", 1);
        t2.year = Some(2020);
        let mut t3 = sample_track("C:/b2.flac", "B2", "Alpha", "Alpha", 2);
        t3.year = Some(2020);

        db.upsert_tracks_batch(&[t1, t2, t3]).unwrap();

        let by_year = db.query_albums_sorted(AlbumSort::YearDesc, None).unwrap();
        assert_eq!(by_year[0].title, "Alpha");
        assert_eq!(by_year[1].title, "Beta");

        let by_tracks = db.query_albums_sorted(AlbumSort::TracksDesc, None).unwrap();
        assert_eq!(by_tracks[0].title, "Alpha");
        assert_eq!(by_tracks[0].track_count, 2);

        let artists_by_tracks = db.query_artists_sorted(ArtistSort::TracksDesc).unwrap();
        assert_eq!(artists_by_tracks[0].name, "Alpha");
        assert_eq!(artists_by_tracks[1].name, "Zed");
    }

    #[test]
    fn batch_favorites_and_playlist_item_removal_work() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let rows = vec![
            sample_track("C:/t1.flac", "T1", "Art", "Alb", 1),
            sample_track("C:/t2.flac", "T2", "Art", "Alb", 2),
            sample_track("C:/t3.flac", "T3", "Art", "Alb", 3),
        ];
        db.upsert_tracks_batch(&rows).unwrap();
        let tracks = db.query_tracks(TrackSort::AlbumOrder, None).unwrap();
        let ids: Vec<_> = tracks.iter().map(|t| t.id).collect();

        db.set_favorites_batch(&ids[..2], true).unwrap();
        let favs = db.query_favorites().unwrap();
        assert_eq!(favs.len(), 2);
        db.set_favorites_batch(&[ids[0]], false).unwrap();
        let favs = db.query_favorites().unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, ids[1]);

        let pid = db.create_playlist("Batch Test").unwrap();
        db.add_tracks_to_playlist(pid, &ids).unwrap();
        let entries = db.get_playlist_tracks(pid).unwrap();
        assert_eq!(entries.len(), 3);

        db.remove_playlist_items(pid, &[entries[0].item_id, entries[2].item_id])
            .unwrap();
        let remaining = db.get_playlist_tracks(pid).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].track.id, ids[1]);
        assert_eq!(remaining[0].position, 0);

        // Deduplicate playlist preserving first occurrence order
        db.add_tracks_to_playlist(pid, &[ids[0], ids[1], ids[2], ids[0], ids[2]])
            .unwrap();
        let removed_dups = db.deduplicate_playlist(pid).unwrap();
        assert_eq!(removed_dups, 3);
        let deduped = db.get_playlist_tracks(pid).unwrap();
        assert_eq!(
            deduped.iter().map(|e| e.track.id).collect::<Vec<_>>(),
            vec![ids[1], ids[0], ids[2]]
        );
        assert_eq!(
            deduped.iter().map(|e| e.position).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn query_folder_tracks_recursive_filters_nested_tree_cleanly() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let make_row = |path: &str, title: &str| NewTrackRow {
            path: path.to_string(),
            mtime_secs: 1,
            file_size: 100,
            title: title.to_string(),
            artist: "Artist".to_string(),
            album_artist: "Artist".to_string(),
            album: "Album".to_string(),
            track_number: Some(1),
            disc_number: Some(1),
            year: Some(2024),
            genre: None,
            duration_ms: 180_000,
            codec: "FLAC".to_string(),
            sample_rate: 44_100,
            bit_depth: Some(16),
            bitrate_kbps: None,
            channels: 2,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
            replay_gain_peak: None,
            art_hash: None,
        };
        db.upsert_tracks_batch(&[
            make_row("C:/Music/ArtistA/Alb1/01.flac", "A1"),
            make_row("C:/Music/ArtistA/Alb2/02.flac", "A2"),
            make_row("C:/Music/ArtistB/03.flac", "B1"),
        ])
        .unwrap();

        let a_tracks = db
            .query_folder_tracks_recursive(Path::new("C:/Music/ArtistA"))
            .unwrap();
        assert_eq!(a_tracks.len(), 2);
        assert!(
            a_tracks
                .iter()
                .all(|t| t.path.starts_with("C:/Music/ArtistA"))
        );

        let all_music = db
            .query_folder_tracks_recursive(Path::new("C:/Music"))
            .unwrap();
        assert_eq!(all_music.len(), 3);
    }
}
