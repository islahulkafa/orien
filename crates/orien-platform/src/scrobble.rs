use crate::md5::md5_hex;
use orien_core::TrackId;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LASTFM_API_URL: &str = "https://ws.audioscrobbler.com/2.0/";
const MIN_SCROBBLE_DURATION_MS: u64 = 30_000;
const MAX_SCROBBLE_THRESHOLD_MS: u64 = 240_000;

/// Tracks cumulative active playback time for the current track without being fooled by seeking.
#[derive(Debug, Default)]
pub struct ScrobbleTracker {
    track_id: Option<TrackId>,
    duration_ms: u64,
    started_at_unix: i64,
    accumulated_play_ms: u64,
    scrobbled: bool,
}

impl ScrobbleTracker {
    pub fn reset(&mut self) {
        self.track_id = None;
        self.duration_ms = 0;
        self.started_at_unix = 0;
        self.accumulated_play_ms = 0;
        self.scrobbled = false;
    }

    pub fn start_track(&mut self, track_id: TrackId, duration_ms: u64, started_at_unix: i64) {
        self.track_id = Some(track_id);
        self.duration_ms = duration_ms;
        self.started_at_unix = started_at_unix;
        self.accumulated_play_ms = 0;
        self.scrobbled = false;
    }

    /// Advances active playback time by `dt_ms` and returns `Some(started_at_unix)`
    /// once the track crosses the 50% / 4-minute scrobble threshold.
    pub fn tick_playing(&mut self, dt_ms: u64) -> Option<i64> {
        if self.track_id.is_none() || self.scrobbled || self.duration_ms < MIN_SCROBBLE_DURATION_MS
        {
            return None;
        }
        self.accumulated_play_ms = self.accumulated_play_ms.saturating_add(dt_ms);
        let threshold_ms = (self.duration_ms / 2).min(MAX_SCROBBLE_THRESHOLD_MS);
        if self.accumulated_play_ms >= threshold_ms {
            self.scrobbled = true;
            Some(self.started_at_unix)
        } else {
            None
        }
    }
}

pub fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into()
}

pub fn validate_listenbrainz_token(api_url: &str, token: &str) -> Result<String, String> {
    let base = api_url.trim().trim_end_matches('/');
    let tok = token.trim();
    if base.is_empty() || tok.is_empty() {
        return Err("server URL and user token are required".to_string());
    }
    let url = format!("{base}/1/validate-token");
    let resp = http_agent()
        .get(&url)
        .header("Authorization", &format!("Token {tok}"))
        .call()
        .map_err(|e| format!("request failed: {e}"))?;
    let raw = resp
        .into_body()
        .read_to_string()
        .map_err(|e| format!("read failed: {e}"))?;
    let json: Value = serde_json::from_str(&raw).map_err(|e| format!("invalid JSON: {e}"))?;
    let valid = json.get("valid").and_then(Value::as_bool).unwrap_or(false);
    if !valid {
        return Err("invalid ListenBrainz token".to_string());
    }
    let user = json
        .get("user_name")
        .and_then(Value::as_str)
        .unwrap_or("authenticated")
        .to_string();
    Ok(user)
}

pub fn submit_listenbrainz_now_playing(
    api_url: &str,
    token: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
) -> Result<(), String> {
    submit_listenbrainz(
        api_url,
        token,
        "playing_now",
        artist,
        title,
        album,
        duration_secs,
        None,
    )
}

pub fn submit_listenbrainz_scrobble(
    api_url: &str,
    token: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
    listened_at: i64,
) -> Result<(), String> {
    submit_listenbrainz(
        api_url,
        token,
        "single",
        artist,
        title,
        album,
        duration_secs,
        Some(listened_at),
    )
}

#[allow(clippy::too_many_arguments)]
fn submit_listenbrainz(
    api_url: &str,
    token: &str,
    listen_type: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
    listened_at: Option<i64>,
) -> Result<(), String> {
    let base = api_url.trim().trim_end_matches('/');
    let tok = token.trim();
    if base.is_empty() || tok.is_empty() {
        return Err("missing ListenBrainz URL or token".to_string());
    }

    let mut additional = json!({
        "media_player": "Orien",
        "submission_client": "Orien",
    });
    if duration_secs > 0
        && let Some(obj) = additional.as_object_mut()
    {
        obj.insert("duration".to_string(), json!(duration_secs));
    }

    let mut track_meta = json!({
        "artist_name": artist,
        "track_name": title,
        "additional_info": additional,
    });
    if !album.trim().is_empty()
        && let Some(obj) = track_meta.as_object_mut()
    {
        obj.insert("release_name".to_string(), json!(album));
    }

    let mut listen_entry = json!({
        "track_metadata": track_meta,
    });
    if let Some(ts) = listened_at
        && let Some(obj) = listen_entry.as_object_mut()
    {
        obj.insert("listened_at".to_string(), json!(ts));
    }

    let body = json!({
        "listen_type": listen_type,
        "payload": [listen_entry],
    });

    let body_str = serde_json::to_string(&body).map_err(|e| format!("serialize failed: {e}"))?;
    let url = format!("{base}/1/submit-listens");
    http_agent()
        .post(&url)
        .header("Authorization", &format!("Token {tok}"))
        .header("Content-Type", "application/json")
        .send(body_str)
        .map_err(|e| format!("ListenBrainz submit failed: {e}"))?;
    Ok(())
}

pub fn lastfm_sign(params: &BTreeMap<&str, String>, api_secret: &str) -> String {
    let mut raw = String::new();
    for (k, v) in params {
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(api_secret.trim());
    md5_hex(raw.as_bytes())
}

fn lastfm_call(
    method: &str,
    api_key: &str,
    api_secret: &str,
    extra: &[(&str, String)],
    post: bool,
) -> Result<Value, String> {
    let key = api_key.trim();
    let secret = api_secret.trim();
    if key.is_empty() || secret.is_empty() {
        return Err("Last.fm API key and secret are required".to_string());
    }

    let mut signed = BTreeMap::new();
    signed.insert("api_key", key.to_string());
    signed.insert("method", method.to_string());
    for (k, v) in extra {
        signed.insert(*k, v.clone());
    }
    let sig = lastfm_sign(&signed, secret);

    let mut form_params: Vec<(&str, &str)> = signed.iter().map(|(k, v)| (*k, v.as_str())).collect();
    form_params.push(("api_sig", sig.as_str()));
    form_params.push(("format", "json"));

    let agent = http_agent();
    let resp = if post {
        agent
            .post(LASTFM_API_URL)
            .send_form(form_params)
            .map_err(|e| format!("Last.fm request failed: {e}"))?
    } else {
        let mut req = agent.get(LASTFM_API_URL);
        for (k, v) in &form_params {
            req = req.query(k, v);
        }
        req.call()
            .map_err(|e| format!("Last.fm request failed: {e}"))?
    };

    let raw = resp
        .into_body()
        .read_to_string()
        .map_err(|e| format!("read Last.fm failed: {e}"))?;
    let json: Value =
        serde_json::from_str(&raw).map_err(|e| format!("invalid Last.fm JSON: {e}"))?;
    if let Some(msg) = json.get("message").and_then(Value::as_str) {
        return Err(format!("Last.fm error: {msg}"));
    }
    Ok(json)
}

pub fn lastfm_get_token(api_key: &str, api_secret: &str) -> Result<(String, String), String> {
    let json = lastfm_call("auth.getToken", api_key, api_secret, &[], false)?;
    let token = json
        .get("token")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing token in Last.fm response".to_string())?
        .to_string();
    let auth_url = format!(
        "https://www.last.fm/api/auth/?api_key={}&token={}",
        api_key.trim(),
        token
    );
    Ok((token, auth_url))
}

pub fn lastfm_get_session(
    api_key: &str,
    api_secret: &str,
    token: &str,
) -> Result<(String, String), String> {
    let json = lastfm_call(
        "auth.getSession",
        api_key,
        api_secret,
        &[("token", token.trim().to_string())],
        false,
    )?;
    let session = json
        .get("session")
        .ok_or_else(|| "missing session in Last.fm response".to_string())?;
    let sk = session
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing session key in Last.fm response".to_string())?
        .to_string();
    let name = session
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok((sk, name))
}

pub fn submit_lastfm_now_playing(
    api_key: &str,
    api_secret: &str,
    session_key: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
) -> Result<(), String> {
    if session_key.trim().is_empty() {
        return Err("Last.fm session key is missing".to_string());
    }
    let mut params = vec![
        ("artist", artist.to_string()),
        ("sk", session_key.trim().to_string()),
        ("track", title.to_string()),
    ];
    if !album.trim().is_empty() {
        params.push(("album", album.to_string()));
    }
    if duration_secs > 0 {
        params.push(("duration", duration_secs.to_string()));
    }
    lastfm_call("track.updateNowPlaying", api_key, api_secret, &params, true)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn submit_lastfm_scrobble(
    api_key: &str,
    api_secret: &str,
    session_key: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
    listened_at: i64,
) -> Result<(), String> {
    if session_key.trim().is_empty() {
        return Err("Last.fm session key is missing".to_string());
    }
    let mut params = vec![
        ("artist", artist.to_string()),
        ("sk", session_key.trim().to_string()),
        ("timestamp", listened_at.to_string()),
        ("track", title.to_string()),
    ];
    if !album.trim().is_empty() {
        params.push(("album", album.to_string()));
    }
    if duration_secs > 0 {
        params.push(("duration", duration_secs.to_string()));
    }
    lastfm_call("track.scrobble", api_key, api_secret, &params, true)?;
    Ok(())
}

pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("refusing to open non-HTTP(S) URL".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        };
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, w};

        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }

        let com_hr =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let _com_guard = ComGuard(com_hr.is_ok());

        let target = HSTRING::from(url);
        let hinst = unsafe { ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL) };
        if (hinst.0 as isize) <= 32 {
            return Err("failed to launch browser via ShellExecuteW".to_string());
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_url_in_browser_rejects_non_http_schemes() {
        assert!(open_url_in_browser("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(open_url_in_browser("javascript:alert(1)").is_err());
    }

    #[test]
    fn tracker_enforces_duration_threshold_and_ignores_seeks() {
        let mut tracker = ScrobbleTracker::default();
        // Tracks under 30s never scrobble
        tracker.start_track(TrackId(1), 25_000, 100);
        assert_eq!(tracker.tick_playing(25_000), None);

        // 3-minute track scrobbles at >= 90s actual playback, fires once
        tracker.start_track(TrackId(2), 180_000, 200);
        assert_eq!(tracker.tick_playing(60_000), None);
        assert_eq!(tracker.tick_playing(29_000), None);
        assert_eq!(tracker.tick_playing(1_000), Some(200));
        assert_eq!(tracker.tick_playing(30_000), None);

        // 12-minute track caps threshold at 4 minutes (240s)
        tracker.start_track(TrackId(3), 720_000, 300);
        assert_eq!(tracker.tick_playing(239_000), None);
        assert_eq!(tracker.tick_playing(1_000), Some(300));
    }

    #[test]
    fn lastfm_signature_sorts_keys_alphabetically() {
        let mut params = BTreeMap::new();
        params.insert("track", "One More Time".to_string());
        params.insert("artist", "Daft Punk".to_string());
        params.insert("method", "track.scrobble".to_string());
        params.insert("api_key", "key123".to_string());
        let expected =
            md5_hex(b"api_keykey123artistDaft Punkmethodtrack.scrobbletrackOne More Timesecret456");
        assert_eq!(lastfm_sign(&params, "secret456"), expected);
    }
}
