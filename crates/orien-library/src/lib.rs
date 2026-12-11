pub mod artwork;
pub mod db;
pub mod error;
pub mod lyrics;
pub mod m3u;
pub mod scanner;
pub mod service;
pub mod tags;
pub mod ttml;
pub mod watcher;

pub use artwork::{ArtSize, ArtworkCache};
pub use db::{LibraryDb, NewTrackRow, PlaylistEntry, SearchResults, TrackSort};
pub use error::LibraryError;
pub use lyrics::{
    candidate_to_lyrics, format_lrc_content, load_lyrics_from_file, parse_lrc, parse_lrc_or_plain,
    parse_lyrics_auto, resolve_lyrics_for_track, resolve_lyrics_with_source, save_sidecar_lrc,
    save_sidecar_ttml, search_lrclib, strip_inline_lrc_timestamps,
};
pub use m3u::{export_m3u8, import_m3u8, parse_m3u_entries};
pub use scanner::{
    ScanOptions, ScanPhase, ScanProgress, apply_incremental_paths, is_audio_file,
    is_folder_cover_file, probe_single_track, scan_library, scan_library_incremental,
};
pub use service::LibraryService;
pub use tags::{
    AlbumTagUpdate, ArtworkEdit, AudioFileDetails, BatchTrackTagUpdate, TrackTagUpdate,
    read_track_details, write_album_batch_tags, write_replay_gain_tags, write_selection_batch_tags,
    write_track_tags,
};
pub use ttml::{format_ttml_content, looks_like_ttml, parse_ttml};
pub use watcher::{LibraryWatcher, WatchBatch};
