use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use orien_core::{
    LrcLibCandidate, LyricLine, Lyrics, LyricsSource, Track, effective_lyric_time_ms,
};
use serde::Deserialize;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

/// Resolves lyrics in priority order:
/// 1. Sidecar `.ttml` / `.lrc` / `.txt` next to the audio file
/// 2. Embedded `ItemKey::Lyrics` tag via `lofty` (TTML, LRC, or plain)
/// 3. Opt-in LRCLIB API lookup (only when `allow_online` is true)
pub fn resolve_lyrics_for_track(track: &Track, allow_online: bool) -> Lyrics {
    resolve_lyrics_with_source(track, allow_online).0
}

pub fn resolve_lyrics_with_source(track: &Track, allow_online: bool) -> (Lyrics, LyricsSource) {
    let ttml_path = track.path.with_extension("ttml");
    if ttml_path.is_file()
        && let Ok(raw) = fs::read_to_string(&ttml_path)
    {
        let lines = crate::ttml::parse_ttml(&raw);
        if !lines.is_empty() {
            return (Lyrics::Synced(lines), LyricsSource::SidecarTtml);
        }
    }

    let lrc_path = track.path.with_extension("lrc");
    if lrc_path.is_file()
        && let Ok(raw) = fs::read_to_string(&lrc_path)
    {
        let parsed = parse_lrc_or_plain(&raw);
        if parsed != Lyrics::None {
            return (parsed, LyricsSource::SidecarLrc);
        }
    }

    let txt_path = track.path.with_extension("txt");
    if txt_path.is_file()
        && let Ok(raw) = fs::read_to_string(&txt_path)
    {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return (Lyrics::Plain(trimmed.to_string()), LyricsSource::SidecarTxt);
        }
    }

    if let Some(embedded) = read_embedded_lyrics(&track.path) {
        return (embedded, LyricsSource::Embedded);
    }

    if allow_online && let Some(online) = fetch_lrclib(track) {
        return (online, LyricsSource::LrcLib);
    }

    (Lyrics::None, LyricsSource::None)
}

pub fn candidate_to_lyrics(candidate: &LrcLibCandidate) -> Lyrics {
    if let Some(ref synced) = candidate.synced_lyrics {
        let parsed = parse_lrc_or_plain(synced);
        if parsed != Lyrics::None {
            return parsed;
        }
    }
    if let Some(ref plain) = candidate.plain_lyrics {
        let trimmed = plain.trim();
        if !trimmed.is_empty() {
            return Lyrics::Plain(trimmed.to_string());
        }
    }
    Lyrics::None
}

pub fn search_lrclib(query: &str) -> Result<Vec<LrcLibCandidate>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .build()
        .new_agent();
    let resp = agent
        .get("https://lrclib.net/api/search")
        .query("q", trimmed)
        .call()
        .map_err(|e| format!("LRCLIB request failed: {e}"))?;
    let raw = resp
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Failed reading LRCLIB response: {e}"))?;
    let mut results: Vec<LrcLibCandidate> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid LRCLIB payload: {e}"))?;
    results.retain(|c| candidate_to_lyrics(c) != Lyrics::None || c.instrumental);
    results.sort_by_key(|c| !c.is_synced());
    Ok(results)
}

pub fn load_lyrics_from_file(path: &Path) -> Result<Lyrics, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Could not read lyrics file: {e}"))?;
    let is_ttml_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ttml"));
    let parsed = if is_ttml_ext {
        let lines = crate::ttml::parse_ttml(&raw);
        if lines.is_empty() {
            Lyrics::None
        } else {
            Lyrics::Synced(lines)
        }
    } else {
        parse_lyrics_auto(&raw)
    };
    if parsed == Lyrics::None {
        return Err("Selected file contains no lyrics.".to_string());
    }
    Ok(parsed)
}

pub fn format_lrc_content(track: &Track, lyrics: &Lyrics, offset_ms: i64) -> Option<String> {
    match lyrics {
        Lyrics::None => None,
        Lyrics::Plain(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(format!("{trimmed}\n"))
            }
        }
        Lyrics::Synced(lines) => {
            if lines.is_empty() {
                return None;
            }
            let mut out = String::new();
            if !track.title.trim().is_empty() {
                let _ = writeln!(out, "[ti:{}]", track.title.trim());
            }
            if !track.artist.trim().is_empty() {
                let _ = writeln!(out, "[ar:{}]", track.artist.trim());
            }
            if !track.album.trim().is_empty() {
                let _ = writeln!(out, "[al:{}]", track.album.trim());
            }
            for line in lines {
                let ms = effective_lyric_time_ms(line.time_ms, offset_ms);
                let total_cs = (ms + 5) / 10;
                let cs = total_cs % 100;
                let total_secs = total_cs / 100;
                let secs = total_secs % 60;
                let mins = total_secs / 60;
                let _ = writeln!(out, "[{mins:02}:{secs:02}.{cs:02}]{}", line.text);
            }
            Some(out)
        }
    }
}

pub fn save_sidecar_lrc(track: &Track, lyrics: &Lyrics, offset_ms: i64) -> Result<PathBuf, String> {
    let content = format_lrc_content(track, lyrics, offset_ms)
        .ok_or_else(|| "No lyrics available to save.".to_string())?;
    let dest = track.path.with_extension("lrc");
    let tmp = dest.with_extension("lrc.tmp");
    fs::write(&tmp, content.as_bytes()).map_err(|e| format!("Failed writing .lrc file: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed finalizing .lrc file: {e}")
    })?;
    Ok(dest)
}

pub fn save_sidecar_ttml(
    track: &Track,
    lyrics: &Lyrics,
    offset_ms: i64,
) -> Result<PathBuf, String> {
    let Lyrics::Synced(lines) = lyrics else {
        return Err("TTML export requires synced lyrics.".to_string());
    };
    let content = crate::ttml::format_ttml_content(lines, offset_ms)
        .ok_or_else(|| "No lyrics available to save.".to_string())?;
    let dest = track.path.with_extension("ttml");
    let tmp = dest.with_extension("ttml.tmp");
    fs::write(&tmp, content.as_bytes()).map_err(|e| format!("Failed writing .ttml file: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed finalizing .ttml file: {e}")
    })?;
    Ok(dest)
}

fn read_embedded_lyrics(path: &Path) -> Option<Lyrics> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let raw = tag.get_string(ItemKey::Lyrics)?;
    let parsed = parse_lyrics_auto(raw);
    if parsed == Lyrics::None {
        None
    } else {
        Some(parsed)
    }
}

fn fetch_lrclib(track: &Track) -> Option<Lyrics> {
    let duration_secs = (track.duration_ms / 1_000).max(1).to_string();
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4)))
        .build()
        .new_agent();

    let resp = agent
        .get("https://lrclib.net/api/get")
        .query("track_name", &track.title)
        .query("artist_name", &track.artist)
        .query("album_name", &track.album)
        .query("duration", &duration_secs)
        .call()
        .ok()?;

    let raw = resp.into_body().read_to_string().ok()?;
    let body: LrcLibResponse = serde_json::from_str(&raw).ok()?;
    if let Some(synced) = body.synced_lyrics {
        let parsed = parse_lrc_or_plain(&synced);
        if parsed != Lyrics::None {
            return Some(parsed);
        }
    }
    if let Some(plain) = body.plain_lyrics {
        let trimmed = plain.trim();
        if !trimmed.is_empty() {
            return Some(Lyrics::Plain(trimmed.to_string()));
        }
    }
    None
}

/// Auto-detects TTML XML, LRC, or plain text lyrics.
pub fn parse_lyrics_auto(raw: &str) -> Lyrics {
    if crate::ttml::looks_like_ttml(raw) {
        let lines = crate::ttml::parse_ttml(raw);
        if !lines.is_empty() {
            return Lyrics::Synced(lines);
        }
    }
    parse_lrc_or_plain(raw)
}

pub fn parse_lrc_or_plain(raw: &str) -> Lyrics {
    let lines = parse_lrc(raw);
    if !lines.is_empty() {
        Lyrics::Synced(lines)
    } else {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            Lyrics::None
        } else {
            Lyrics::Plain(trimmed.to_string())
        }
    }
}

/// Parses standard `.lrc` content into time-sorted `LyricLine` entries, honoring `[offset:ms]`.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    let mut file_offset_ms: i64 = 0;

    for raw_line in raw.lines() {
        let mut rest = raw_line.trim();
        let mut timestamps = Vec::new();

        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
                rest = rest[close + 1..].trim_start();
            } else {
                if let Some((key, val)) = tag.split_once(':')
                    && key.trim().eq_ignore_ascii_case("offset")
                    && let Ok(parsed_offset) = val.trim().parse::<i64>()
                {
                    file_offset_ms = parsed_offset;
                }
                rest = "";
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }
        let text = strip_inline_lrc_timestamps(rest);
        for time_ms in timestamps {
            out.push(LyricLine::simple(time_ms, text.clone()));
        }
    }

    if file_offset_ms != 0 {
        for line in &mut out {
            // LRC [offset:+ms] means timestamps fire earlier by offset_ms (or later if negative).
            line.time_ms = effective_lyric_time_ms(line.time_ms, -file_offset_ms);
        }
    }

    out.sort_by_key(|l| l.time_ms);
    out
}

/// Strips Enhanced LRC inline word timestamps like `<01:40.06>` from lyric text.
pub fn strip_inline_lrc_timestamps(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('>') {
            let inside = &after_open[..close];
            if parse_lrc_timestamp(inside).is_some() {
                rest = &after_open[close + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after_open;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (min_str, sec_part) = tag.split_once(':')?;
    let mins: u64 = min_str.trim().parse().ok()?;
    let (sec_str, frac_ms) = if let Some((s, f)) = sec_part.split_once('.') {
        let f_trimmed = f.trim();
        let ms = match f_trimmed.len() {
            0 => 0,
            1 => f_trimmed.parse::<u64>().ok()? * 100,
            2 => f_trimmed.parse::<u64>().ok()? * 10,
            _ => f_trimmed[..3].parse::<u64>().ok()?,
        };
        (s, ms)
    } else {
        (sec_part, 0)
    };
    let secs: u64 = sec_str.trim().parse().ok()?;
    Some((mins * 60 + secs) * 1_000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_multi_timestamp_lrc() {
        let lrc = "\
[ti:Test Song]
[00:12.50]First line
[00:05.125]Intro line
[00:20.00][01:02.30]Chorus line
";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].time_ms, 5_125);
        assert_eq!(lines[0].text, "Intro line");
        assert_eq!(lines[1].time_ms, 12_500);
        assert_eq!(lines[1].text, "First line");
        assert_eq!(lines[2].time_ms, 20_000);
        assert_eq!(lines[2].text, "Chorus line");
        assert_eq!(lines[3].time_ms, 62_300);
        assert_eq!(lines[3].text, "Chorus line");
    }

    #[test]
    fn falls_back_to_plain_text_when_no_timestamps() {
        let lyrics = parse_lrc_or_plain("Line one\nLine two");
        assert_eq!(lyrics, Lyrics::Plain("Line one\nLine two".to_string()));
    }

    #[test]
    fn strips_enhanced_lrc_inline_word_timestamps() {
        let lrc = "[01:40.06]<01:40.06>Let's <01:40.34>start <01:40.75>this <01:41.98>again";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].time_ms, 100_060);
        assert_eq!(lines[0].text, "Let's start this again");
    }

    #[test]
    fn parses_offset_tag_and_formats_lrc_round_trip() {
        let raw = "[offset:500]\n[00:10.00]First\n[00:00.30]Intro\n";
        let parsed = parse_lrc(raw);
        assert_eq!(parsed[0].time_ms, 0);
        assert_eq!(parsed[0].text, "Intro");
        assert_eq!(parsed[1].time_ms, 9_500);
        assert_eq!(parsed[1].text, "First");

        let track = Track {
            id: orien_core::TrackId(1),
            path: PathBuf::from("C:/music/song.flac"),
            title: "Song".into(),
            artist: "Artist".into(),
            album_artist: "Artist".into(),
            album: "Album".into(),
            track_number: None,
            disc_number: None,
            year: None,
            genre: None,
            duration_ms: 180_000,
            codec: "FLAC".into(),
            sample_rate: 44_100,
            bit_depth: Some(16),
            bitrate_kbps: None,
            channels: 2,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
            replay_gain_peak: None,
            art_hash: None,
            is_favorite: false,
            play_count: 0,
            last_played_at: None,
            date_added: 0,
        };

        let formatted =
            format_lrc_content(&track, &Lyrics::Synced(parsed), 500).expect("formatted lrc");
        let reparsed = parse_lrc(&formatted);
        assert_eq!(reparsed.len(), 2);
        assert_eq!(reparsed[0].time_ms, 500);
        assert_eq!(reparsed[1].time_ms, 10_000);
    }

    #[test]
    fn lrclib_candidate_prefers_synced_and_converts() {
        let json = r#"{
            "id": 42,
            "trackName": "Demo",
            "artistName": "Band",
            "albumName": "Record",
            "duration": 185.0,
            "instrumental": false,
            "syncedLyrics": "[00:01.00]Hello",
            "plainLyrics": "Hello"
        }"#;
        let cand: LrcLibCandidate = serde_json::from_str(json).unwrap();
        assert!(cand.is_synced());
        assert_eq!(
            candidate_to_lyrics(&cand),
            Lyrics::Synced(vec![LyricLine::simple(1_000, "Hello".into())])
        );
    }

    #[test]
    fn resolves_ttml_sidecar_before_lrc_and_auto_detects_ttml() {
        // Legacy JSON rows without TTML fields must deserialize cleanly.
        let legacy_json = r#"[{"time_ms":1000,"text":"Legacy"}]"#;
        let decoded: Vec<LyricLine> = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(decoded, vec![LyricLine::simple(1_000, "Legacy".into())]);
        let dir = std::env::temp_dir().join(format!(
            "orien_ttml_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("song.flac");
        let lrc = dir.join("song.lrc");
        let ttml = dir.join("song.ttml");
        fs::write(&audio, b"").unwrap();
        fs::write(&lrc, "[00:01.00]From LRC").unwrap();
        fs::write(
            &ttml,
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"00:02.000\" end=\"00:04.000\">From TTML</p></div></body></tt>",
        )
        .unwrap();

        let track = Track {
            id: orien_core::TrackId(1),
            path: audio,
            title: "Song".into(),
            artist: "Artist".into(),
            album_artist: "Artist".into(),
            album: "Album".into(),
            track_number: None,
            disc_number: None,
            year: None,
            genre: None,
            duration_ms: 180_000,
            codec: "FLAC".into(),
            sample_rate: 44_100,
            bit_depth: Some(16),
            bitrate_kbps: None,
            channels: 2,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
            replay_gain_peak: None,
            art_hash: None,
            is_favorite: false,
            play_count: 0,
            last_played_at: None,
            date_added: 0,
        };

        let (resolved, source) = resolve_lyrics_with_source(&track, false);
        assert_eq!(source, LyricsSource::SidecarTtml);
        match resolved {
            Lyrics::Synced(lines) => {
                assert_eq!(lines.len(), 1);
                assert_eq!(lines[0].text, "From TTML");
                assert_eq!(lines[0].time_ms, 2_000);
            }
            other => panic!("expected Synced TTML, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
