use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use orien_core::{LyricLine, Lyrics, Track};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

/// Resolves lyrics in priority order:
/// 1. Sidecar `.lrc` / `.txt` next to the audio file
/// 2. Embedded `ItemKey::Lyrics` tag via `lofty`
/// 3. Opt-in LRCLIB API lookup (only when `allow_online` is true)
pub fn resolve_lyrics_for_track(track: &Track, allow_online: bool) -> Lyrics {
    let lrc_path = track.path.with_extension("lrc");
    if lrc_path.is_file()
        && let Ok(raw) = fs::read_to_string(&lrc_path)
    {
        let parsed = parse_lrc_or_plain(&raw);
        if parsed != Lyrics::None {
            return parsed;
        }
    }

    let txt_path = track.path.with_extension("txt");
    if txt_path.is_file()
        && let Ok(raw) = fs::read_to_string(&txt_path)
    {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Lyrics::Plain(trimmed.to_string());
        }
    }

    if let Some(embedded) = read_embedded_lyrics(&track.path) {
        return embedded;
    }

    if allow_online && let Some(online) = fetch_lrclib(track) {
        return online;
    }

    Lyrics::None
}

fn read_embedded_lyrics(path: &Path) -> Option<Lyrics> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let raw = tag.get_string(ItemKey::Lyrics)?;
    let parsed = parse_lrc_or_plain(raw);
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

/// Parses standard `.lrc` content into time-sorted `LyricLine` entries.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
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
                // Metadata tag like [ar:...] or [ti:...]
                rest = "";
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }
        let text = strip_inline_lrc_timestamps(rest);
        for time_ms in timestamps {
            out.push(LyricLine {
                time_ms,
                text: text.clone(),
            });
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
}
