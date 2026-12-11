use std::path::PathBuf;

pub fn pick_music_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Add Music Folder")
        .pick_folder()
}

pub fn pick_m3u_import_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Import Playlist")
        .add_filter("Playlists", &["m3u8", "m3u"])
        .pick_file()
}

pub fn pick_m3u_export_file(default_name: &str) -> Option<PathBuf> {
    let sanitized: String = default_name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let file_name = if sanitized.trim().is_empty() {
        "playlist.m3u8".to_string()
    } else {
        format!("{}.m3u8", sanitized.trim())
    };
    rfd::FileDialog::new()
        .set_title("Export Playlist")
        .set_file_name(&file_name)
        .add_filter("M3U8 Playlist", &["m3u8"])
        .save_file()
}

pub fn pick_artwork_image_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select Cover Artwork")
        .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
        .pick_file()
}

pub fn pick_lrc_import_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Import Lyrics File")
        .add_filter("Lyrics", &["ttml", "lrc", "txt"])
        .pick_file()
}

pub fn pick_eq_import_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Import EqualizerAPO / AutoEQ Profile")
        .add_filter("EqualizerAPO Profiles", &["txt"])
        .pick_file()
}

pub fn pick_eq_export_file(default_name: &str) -> Option<PathBuf> {
    let sanitized: String = default_name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let file_name = if sanitized.trim().is_empty() {
        "parametric-eq.txt".to_string()
    } else {
        format!("{}.txt", sanitized.trim())
    };
    rfd::FileDialog::new()
        .set_title("Export EqualizerAPO Profile")
        .set_file_name(&file_name)
        .add_filter("EqualizerAPO Profile", &["txt"])
        .save_file()
}

pub fn pick_ir_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Load Impulse Response (IR)")
        .add_filter("Impulse Responses", &["wav", "flac", "aiff", "aif"])
        .pick_file()
}
