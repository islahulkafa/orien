pub mod artwork;
pub mod db;
pub mod error;
pub mod lyrics;
pub mod m3u;
pub mod scanner;
pub mod service;
pub mod tags;
pub mod watcher;

pub use artwork::{ArtSize, ArtworkCache};
pub use db::{LibraryDb, NewTrackRow, PlaylistEntry, SearchResults, TrackSort};
pub use error::LibraryError;
pub use lyrics::{
    parse_lrc, parse_lrc_or_plain, resolve_lyrics_for_track, strip_inline_lrc_timestamps,
};
pub use m3u::{export_m3u8, import_m3u8, parse_m3u_entries};
pub use scanner::{ScanProgress, is_audio_file, probe_single_track, scan_library};
pub use service::LibraryService;
pub use tags::{
    AlbumTagUpdate, ArtworkEdit, AudioFileDetails, TrackTagUpdate, read_track_details,
    write_album_batch_tags, write_replay_gain_tags, write_track_tags,
};
pub use watcher::LibraryWatcher;
