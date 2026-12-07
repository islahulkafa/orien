use crate::{ArtworkCache, LibraryError, NewTrackRow, scanner::probe_track_row};
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{Picture, PictureType};
use lofty::prelude::{Accessor, ItemKey};
use lofty::probe::Probe;
use lofty::tag::Tag;
use orien_core::Track;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct TrackTagUpdate {
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AlbumTagUpdate {
    pub album: String,
    pub album_artist: String,
    pub year: Option<u32>,
    pub genre: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct BatchTrackTagUpdate {
    pub artist: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<Option<u32>>,
    pub genre: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ArtworkEdit {
    #[default]
    Keep,
    Replace(PathBuf),
    Remove,
}

#[derive(Debug, Clone)]
pub struct AudioFileDetails {
    pub file_size_bytes: u64,
    pub codec: String,
    pub sample_rate: u32,
    pub bit_depth: Option<u16>,
    pub bitrate_kbps: Option<u32>,
    pub channels: u16,
    pub duration_ms: u64,
    pub embedded_art_count: usize,
    pub replay_gain_track_db: Option<f32>,
    pub replay_gain_album_db: Option<f32>,
    pub replay_gain_peak: Option<f32>,
}

pub fn read_track_details(track: &Track) -> Result<AudioFileDetails, LibraryError> {
    let file_size_bytes = fs::metadata(&track.path).map(|m| m.len()).unwrap_or(0);
    let tagged = Probe::open(&track.path)
        .map_err(|e| LibraryError::Tag(e.to_string()))?
        .read()
        .map_err(|e| LibraryError::Tag(e.to_string()))?;
    let embedded_art_count = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .map(|t| t.pictures().len())
        .unwrap_or(0);

    Ok(AudioFileDetails {
        file_size_bytes,
        codec: track.codec.clone(),
        sample_rate: track.sample_rate,
        bit_depth: track.bit_depth,
        bitrate_kbps: track.bitrate_kbps,
        channels: track.channels,
        duration_ms: track.duration_ms,
        embedded_art_count,
        replay_gain_track_db: track.replay_gain_track_db,
        replay_gain_album_db: track.replay_gain_album_db,
        replay_gain_peak: track.replay_gain_peak,
    })
}

pub fn write_track_tags(
    path: &Path,
    update: &TrackTagUpdate,
    artwork_edit: &ArtworkEdit,
    artwork_cache: &ArtworkCache,
) -> Result<NewTrackRow, LibraryError> {
    let mut tagged = Probe::open(path)
        .map_err(|e| LibraryError::Tag(e.to_string()))?
        .read()
        .map_err(|e| LibraryError::Tag(e.to_string()))?;

    let pic_bytes = load_replacement_picture(artwork_edit)?;
    {
        let tag = ensure_primary_tag(&mut tagged);
        set_or_remove_text(tag, ItemKey::TrackTitle, &update.title);
        set_or_remove_text(tag, ItemKey::TrackArtist, &update.artist);
        set_or_remove_text(tag, ItemKey::AlbumArtist, &update.album_artist);
        set_or_remove_text(tag, ItemKey::AlbumTitle, &update.album);

        if let Some(num) = update.track_number {
            tag.set_track(num);
        } else {
            tag.remove_track();
        }
        if let Some(disc) = update.disc_number {
            tag.set_disk(disc);
        } else {
            tag.remove_disk();
        }
        if let Some(year) = update.year {
            let y_str = year.to_string();
            tag.insert_text(ItemKey::Year, y_str.clone());
            tag.insert_text(ItemKey::RecordingDate, y_str);
        } else {
            tag.remove_key(ItemKey::Year);
            tag.remove_key(ItemKey::RecordingDate);
        }
        if let Some(ref genre) = update.genre
            && !genre.trim().is_empty()
        {
            tag.set_genre(genre.trim().to_string());
        } else {
            tag.remove_genre();
        }

        apply_artwork_edit(tag, artwork_edit, pic_bytes.as_deref())?;
    }

    tagged
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| LibraryError::Tag(e.to_string()))?;

    probe_track_row(path, artwork_cache)
        .ok_or_else(|| LibraryError::Tag(format!("failed to re-probe {}", path.display())))
}

pub fn write_album_batch_tags(
    paths: &[PathBuf],
    update: &AlbumTagUpdate,
    artwork_edit: &ArtworkEdit,
    artwork_cache: &ArtworkCache,
) -> Result<Vec<NewTrackRow>, LibraryError> {
    let pic_bytes = load_replacement_picture(artwork_edit)?;
    let mut rows = Vec::with_capacity(paths.len());

    for path in paths {
        let mut tagged = Probe::open(path)
            .map_err(|e| LibraryError::Tag(e.to_string()))?
            .read()
            .map_err(|e| LibraryError::Tag(e.to_string()))?;
        {
            let tag = ensure_primary_tag(&mut tagged);
            set_or_remove_text(tag, ItemKey::AlbumTitle, &update.album);
            set_or_remove_text(tag, ItemKey::AlbumArtist, &update.album_artist);
            if let Some(year) = update.year {
                let y_str = year.to_string();
                tag.insert_text(ItemKey::Year, y_str.clone());
                tag.insert_text(ItemKey::RecordingDate, y_str);
            } else {
                tag.remove_key(ItemKey::Year);
                tag.remove_key(ItemKey::RecordingDate);
            }
            if let Some(ref genre) = update.genre
                && !genre.trim().is_empty()
            {
                tag.set_genre(genre.trim().to_string());
            } else {
                tag.remove_genre();
            }
            apply_artwork_edit(tag, artwork_edit, pic_bytes.as_deref())?;
        }
        tagged
            .save_to_path(path, WriteOptions::default())
            .map_err(|e| LibraryError::Tag(e.to_string()))?;
        if let Some(row) = probe_track_row(path, artwork_cache) {
            rows.push(row);
        }
    }

    Ok(rows)
}

pub fn write_selection_batch_tags(
    paths: &[PathBuf],
    update: &BatchTrackTagUpdate,
    artwork_edit: &ArtworkEdit,
    artwork_cache: &ArtworkCache,
) -> Result<Vec<NewTrackRow>, LibraryError> {
    let pic_bytes = load_replacement_picture(artwork_edit)?;
    let mut rows = Vec::with_capacity(paths.len());

    for path in paths {
        let mut tagged = Probe::open(path)
            .map_err(|e| LibraryError::Tag(e.to_string()))?
            .read()
            .map_err(|e| LibraryError::Tag(e.to_string()))?;

        {
            let tag = ensure_primary_tag(&mut tagged);
            if let Some(ref artist) = update.artist {
                set_or_remove_text(tag, ItemKey::TrackArtist, artist);
            }
            if let Some(ref album_artist) = update.album_artist {
                set_or_remove_text(tag, ItemKey::AlbumArtist, album_artist);
            }
            if let Some(ref album) = update.album {
                set_or_remove_text(tag, ItemKey::AlbumTitle, album);
            }
            if let Some(year_opt) = update.year {
                if let Some(y) = year_opt {
                    let y_str = y.to_string();
                    tag.insert_text(ItemKey::Year, y_str.clone());
                    tag.insert_text(ItemKey::RecordingDate, y_str);
                } else {
                    tag.remove_key(ItemKey::Year);
                    tag.remove_key(ItemKey::RecordingDate);
                }
            }
            if let Some(ref genre_opt) = update.genre {
                if let Some(genre) = genre_opt
                    && !genre.trim().is_empty()
                {
                    tag.set_genre(genre.trim().to_string());
                } else {
                    tag.remove_genre();
                }
            }
            apply_artwork_edit(tag, artwork_edit, pic_bytes.as_deref())?;
        }
        tagged
            .save_to_path(path, WriteOptions::default())
            .map_err(|e| LibraryError::Tag(e.to_string()))?;
        if let Some(row) = probe_track_row(path, artwork_cache) {
            rows.push(row);
        }
    }

    Ok(rows)
}

pub fn write_replay_gain_tags(
    path: &Path,
    track_gain_db: f32,
    album_gain_db: Option<f32>,
    track_peak: f32,
) -> Result<(), LibraryError> {
    let mut tagged = Probe::open(path)
        .map_err(|e| LibraryError::Tag(e.to_string()))?
        .read()
        .map_err(|e| LibraryError::Tag(e.to_string()))?;

    {
        let tag = ensure_primary_tag(&mut tagged);
        tag.insert_text(
            ItemKey::ReplayGainTrackGain,
            format!("{track_gain_db:+.2} dB"),
        );
        if let Some(alb) = album_gain_db {
            tag.insert_text(ItemKey::ReplayGainAlbumGain, format!("{alb:+.2} dB"));
        }
        tag.insert_text(ItemKey::ReplayGainTrackPeak, format!("{track_peak:.6}"));
    }

    tagged
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| LibraryError::Tag(e.to_string()))?;
    Ok(())
}

fn ensure_primary_tag(tagged: &mut lofty::file::TaggedFile) -> &mut Tag {
    if tagged.primary_tag().is_none() {
        let tag_type = tagged.primary_tag_type();
        tagged.insert_tag(Tag::new(tag_type));
    }
    tagged
        .primary_tag_mut()
        .expect("primary tag inserted if absent")
}

fn set_or_remove_text(tag: &mut Tag, key: ItemKey, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        tag.remove_key(key);
    } else {
        tag.insert_text(key, trimmed.to_string());
    }
}

fn load_replacement_picture(edit: &ArtworkEdit) -> Result<Option<Vec<u8>>, LibraryError> {
    match edit {
        ArtworkEdit::Replace(img_path) => Ok(Some(fs::read(img_path)?)),
        _ => Ok(None),
    }
}

fn apply_artwork_edit(
    tag: &mut Tag,
    edit: &ArtworkEdit,
    pic_bytes: Option<&[u8]>,
) -> Result<(), LibraryError> {
    match edit {
        ArtworkEdit::Keep => Ok(()),
        ArtworkEdit::Remove => {
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
            Ok(())
        }
        ArtworkEdit::Replace(_) => {
            let bytes = pic_bytes.unwrap_or(&[]);
            let mut pic = Picture::from_reader(&mut Cursor::new(bytes))
                .map_err(|e| LibraryError::Tag(e.to_string()))?;
            pic.set_pic_type(PictureType::CoverFront);
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
            tag.push_picture(pic);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_synthetic_wav(path: &Path) {
        let data_bytes = 32u32;
        let mut f = fs::File::create(path).unwrap();
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&2u16.to_le_bytes()).unwrap();
        f.write_all(&44100u32.to_le_bytes()).unwrap();
        f.write_all(&(44100u32 * 4).to_le_bytes()).unwrap();
        f.write_all(&4u16.to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_bytes.to_le_bytes()).unwrap();
        f.write_all(&vec![0u8; data_bytes as usize]).unwrap();
    }

    #[test]
    fn writes_reads_and_clears_tags_artwork_and_replay_gain() {
        let dir = std::env::temp_dir().join(format!("orien_tags_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let wav = dir.join("sample.wav");
        write_synthetic_wav(&wav);
        let art_src_dir = dir.join("art_src");
        fs::create_dir_all(&art_src_dir).unwrap();
        let png = art_src_dir.join("cover.png");
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([220, 100, 40, 255]));
        img.save(&png).unwrap();
        let cache = ArtworkCache::new(dir.join("art_cache"));

        let row = write_track_tags(
            &wav,
            &TrackTagUpdate {
                title: "Signal Path".to_string(),
                artist: "Orien".to_string(),
                album_artist: "Orien Collective".to_string(),
                album: "Phase Eight".to_string(),
                track_number: Some(3),
                disc_number: Some(1),
                year: Some(2026),
                genre: Some("Ambient".to_string()),
            },
            &ArtworkEdit::Replace(png),
            &cache,
        )
        .unwrap();

        assert_eq!(row.title, "Signal Path");
        assert_eq!(row.artist, "Orien");
        assert_eq!(row.album_artist, "Orien Collective");
        assert_eq!(row.album, "Phase Eight");
        assert_eq!(row.track_number, Some(3));
        assert_eq!(row.year, Some(2026));
        assert_eq!(row.genre.as_deref(), Some("Ambient"));
        assert!(row.art_hash.is_some());

        write_replay_gain_tags(&wav, -5.25, Some(-5.0), 0.875).unwrap();
        let reprobed = probe_track_row(&wav, &cache).unwrap();
        assert!((reprobed.replay_gain_track_db.unwrap() - (-5.25)).abs() < 0.01);
        assert!((reprobed.replay_gain_album_db.unwrap() - (-5.0)).abs() < 0.01);

        let cleared = write_track_tags(
            &wav,
            &TrackTagUpdate {
                title: "Signal Path".to_string(),
                artist: "Orien".to_string(),
                album_artist: "Orien Collective".to_string(),
                album: "Phase Eight".to_string(),
                track_number: Some(3),
                disc_number: Some(1),
                year: Some(2026),
                genre: Some("Ambient".to_string()),
            },
            &ArtworkEdit::Remove,
            &cache,
        )
        .unwrap();
        assert!(cleared.art_hash.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn selection_batch_tags_preserve_untouched_mixed_fields() {
        let dir = std::env::temp_dir().join(format!("orien_batch_tag_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cache = ArtworkCache::new(dir.join("art_cache"));

        let w1 = dir.join("one.wav");
        let w2 = dir.join("two.wav");
        write_synthetic_wav(&w1);
        write_synthetic_wav(&w2);

        write_track_tags(
            &w1,
            &TrackTagUpdate {
                title: "First".to_string(),
                artist: "Artist A".to_string(),
                album_artist: "Various".to_string(),
                album: "Album One".to_string(),
                track_number: Some(1),
                disc_number: None,
                year: Some(2020),
                genre: Some("Rock".to_string()),
            },
            &ArtworkEdit::Keep,
            &cache,
        )
        .unwrap();

        write_track_tags(
            &w2,
            &TrackTagUpdate {
                title: "Second".to_string(),
                artist: "Artist B".to_string(),
                album_artist: "Various".to_string(),
                album: "Album Two".to_string(),
                track_number: Some(2),
                disc_number: None,
                year: Some(2022),
                genre: Some("Jazz".to_string()),
            },
            &ArtworkEdit::Keep,
            &cache,
        )
        .unwrap();

        let updated = write_selection_batch_tags(
            &[w1, w2],
            &BatchTrackTagUpdate {
                artist: None,
                album_artist: None,
                album: None,
                year: Some(Some(2025)),
                genre: None,
            },
            &ArtworkEdit::Keep,
            &cache,
        )
        .unwrap();

        assert_eq!(updated.len(), 2);
        assert_eq!(updated[0].title, "First");
        assert_eq!(updated[0].artist, "Artist A");
        assert_eq!(updated[0].album, "Album One");
        assert_eq!(updated[0].year, Some(2025));
        assert_eq!(updated[0].genre.as_deref(), Some("Rock"));

        assert_eq!(updated[1].title, "Second");
        assert_eq!(updated[1].artist, "Artist B");
        assert_eq!(updated[1].album, "Album Two");
        assert_eq!(updated[1].year, Some(2025));
        assert_eq!(updated[1].genre.as_deref(), Some("Jazz"));

        let _ = fs::remove_dir_all(&dir);
    }
}
