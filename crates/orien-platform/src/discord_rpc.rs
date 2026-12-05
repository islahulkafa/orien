use crate::scrobble::unix_now_secs;
use crossbeam_channel::{Receiver, Sender};
use orien_core::DiscordRpcConfig;
use serde_json::{Value, json};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordActivity {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub art_url: Option<String>,
}

#[derive(Debug, Clone)]
enum DiscordCommand {
    UpdateConfig(DiscordRpcConfig),
    SetActivity(DiscordActivity),
    Clear,
    Shutdown,
}

pub struct DiscordRpcBridge {
    cmd_tx: Sender<DiscordCommand>,
    worker: Option<JoinHandle<()>>,
}

impl DiscordRpcBridge {
    pub fn start(initial: DiscordRpcConfig) -> (Self, Receiver<String>) {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (status_tx, status_rx) = crossbeam_channel::unbounded();
        let worker = thread::Builder::new()
            .name("orien-discord-rpc".to_string())
            .spawn(move || run_rpc_loop(initial, cmd_rx, status_tx))
            .ok();
        (Self { cmd_tx, worker }, status_rx)
    }

    pub fn update_config(&self, config: DiscordRpcConfig) {
        let _ = self.cmd_tx.send(DiscordCommand::UpdateConfig(config));
    }

    pub fn set_activity(&self, activity: DiscordActivity) {
        let _ = self.cmd_tx.send(DiscordCommand::SetActivity(activity));
    }

    pub fn clear(&self) {
        let _ = self.cmd_tx.send(DiscordCommand::Clear);
    }
}

impl Drop for DiscordRpcBridge {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(DiscordCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

pub fn encode_ipc_frame(opcode: u32, payload: &Value) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    let len = body.len() as u32;
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&len.to_le_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

pub fn build_activity_payload(pid: u32, nonce: u64, activity: Option<&DiscordActivity>) -> Value {
    let activity_json = if let Some(act) = activity {
        let now = unix_now_secs();
        let elapsed_secs = (act.position_ms / 1_000) as i64;
        let total_secs = (act.duration_ms / 1_000) as i64;
        let start_ts = now.saturating_sub(elapsed_secs);
        let end_ts = start_ts.saturating_add(total_secs.max(1));

        let large_image = act
            .art_url
            .as_deref()
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
            .unwrap_or("orien_logo");

        let mut obj = json!({
            "type": 2,
            "details": act.title,
            "state": format!("by {}", act.artist),
            "timestamps": {
                "start": start_ts,
                "end": end_ts,
            },
            "assets": {
                "large_image": large_image,
            }
        });
        if !act.album.trim().is_empty()
            && let Some(assets) = obj.get_mut("assets").and_then(Value::as_object_mut)
        {
            assets.insert("large_text".to_string(), json!(act.album));
        }
        obj
    } else {
        Value::Null
    };

    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": activity_json,
        },
        "nonce": format!("orien-{nonce}"),
    })
}

pub fn lookup_itunes_artwork_url(artist: &str, album: &str) -> Option<String> {
    let query = format!("{} {}", artist.trim(), album.trim())
        .trim()
        .to_string();
    if query.is_empty() {
        return None;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .into();
    let resp = agent
        .get("https://itunes.apple.com/search")
        .query("media", "music")
        .query("entity", "album")
        .query("limit", "1")
        .query("term", &query)
        .call()
        .ok()?;
    let raw = resp.into_body().read_to_string().ok()?;
    let json: Value = serde_json::from_str(&raw).ok()?;
    let art = json
        .get("results")?
        .as_array()?
        .first()?
        .get("artworkUrl100")?
        .as_str()?;
    Some(art.replace("100x100bb", "600x600bb"))
}

struct IpcSocket {
    file: std::fs::File,
}

impl IpcSocket {
    fn connect(client_id: &str) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            for idx in 0..10 {
                let pipe_path = format!(r"\\.\pipe\discord-ipc-{idx}");
                if let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&pipe_path) {
                    let handshake = json!({
                        "v": 1,
                        "client_id": client_id,
                    });
                    let frame = encode_ipc_frame(0, &handshake)?;
                    file.write_all(&frame).map_err(|e| e.to_string())?;
                    file.flush().map_err(|e| e.to_string())?;
                    let mut sock = Self { file };
                    sock.read_frame()?;
                    return Ok(sock);
                }
            }
            Err("Discord Desktop IPC pipe not found".to_string())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = client_id;
            Err("Discord IPC is only supported on Windows".to_string())
        }
    }

    fn send_activity(
        &mut self,
        pid: u32,
        nonce: u64,
        activity: Option<&DiscordActivity>,
    ) -> Result<(), String> {
        let payload = build_activity_payload(pid, nonce, activity);
        let frame = encode_ipc_frame(1, &payload)?;
        self.file.write_all(&frame).map_err(|e| e.to_string())?;
        self.file.flush().map_err(|e| e.to_string())?;
        self.read_frame().map(|_| ())
    }

    fn read_frame(&mut self) -> Result<(u32, Value), String> {
        let mut hdr = [0_u8; 8];
        self.file.read_exact(&mut hdr).map_err(|e| e.to_string())?;
        let op = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
        if len > 1024 * 1024 {
            return Err("Discord IPC frame too large".to_string());
        }
        let mut buf = vec![0_u8; len];
        self.file.read_exact(&mut buf).map_err(|e| e.to_string())?;
        let val = serde_json::from_slice(&buf).unwrap_or(Value::Null);
        Ok((op, val))
    }
}

fn run_rpc_loop(
    mut config: DiscordRpcConfig,
    cmd_rx: Receiver<DiscordCommand>,
    status_tx: Sender<String>,
) {
    let pid = std::process::id();
    let mut nonce = 1_u64;
    let mut socket: Option<IpcSocket> = None;
    let mut current_activity: Option<DiscordActivity> = None;
    let mut last_status = String::new();

    let mut report = |msg: &str| {
        if last_status != msg {
            last_status = msg.to_string();
            let _ = status_tx.send(msg.to_string());
        }
    };

    if !config.enabled {
        report("Disabled");
    }

    loop {
        let wait = if config.enabled && socket.is_none() {
            Duration::from_secs(3)
        } else {
            Duration::from_secs(30)
        };

        match cmd_rx.recv_timeout(wait) {
            Ok(cmd) => match cmd {
                DiscordCommand::Shutdown => {
                    if let Some(ref mut sock) = socket {
                        let _ = sock.send_activity(pid, nonce, None);
                    }
                    return;
                }
                DiscordCommand::UpdateConfig(next) => {
                    let id_changed = next.effective_client_id() != config.effective_client_id();
                    if (!next.enabled || id_changed)
                        && let Some(ref mut sock) = socket.take()
                    {
                        let _ = sock.send_activity(pid, nonce, None);
                        nonce += 1;
                    }
                    config = next;
                    if !config.enabled {
                        report("Disabled");
                    }
                }
                DiscordCommand::SetActivity(act) => {
                    current_activity = Some(act);
                }
                DiscordCommand::Clear => {
                    current_activity = None;
                }
            },
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
        }

        // Drain any coalesced commands before sending
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                DiscordCommand::Shutdown => {
                    if let Some(ref mut sock) = socket {
                        let _ = sock.send_activity(pid, nonce, None);
                    }
                    return;
                }
                DiscordCommand::UpdateConfig(next) => {
                    if (!next.enabled || next.effective_client_id() != config.effective_client_id())
                        && let Some(ref mut sock) = socket.take()
                    {
                        let _ = sock.send_activity(pid, nonce, None);
                        nonce += 1;
                    }
                    config = next;
                }
                DiscordCommand::SetActivity(act) => current_activity = Some(act),
                DiscordCommand::Clear => current_activity = None,
            }
        }

        if !config.enabled {
            report("Disabled");
            continue;
        }
        let client_id = config.effective_client_id();

        if socket.is_none() {
            match IpcSocket::connect(client_id) {
                Ok(s) => {
                    socket = Some(s);
                    report("Connected to Discord");
                }
                Err(_) => {
                    report("Waiting for Discord Desktop...");
                    continue;
                }
            }
        }

        if let Some(ref mut sock) = socket {
            nonce += 1;
            if let Err(err) = sock.send_activity(pid, nonce, current_activity.as_ref()) {
                socket = None;
                report(&format!("Disconnected ({err})"));
            } else {
                report(if current_activity.is_some() {
                    "Connected (Sharing)"
                } else {
                    "Connected (Idle)"
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_ipc_frame_and_listening_activity() {
        let payload = build_activity_payload(
            42,
            7,
            Some(&DiscordActivity {
                title: "Clairvoyant".to_string(),
                artist: "The Story So Far".to_string(),
                album: "Split".to_string(),
                position_ms: 43_000,
                duration_ms: 181_000,
                art_url: Some("https://example.com/art.jpg".to_string()),
            }),
        );
        assert_eq!(payload["cmd"], "SET_ACTIVITY");
        assert_eq!(payload["args"]["pid"], 42);
        assert_eq!(payload["args"]["activity"]["type"], 2);
        assert_eq!(payload["args"]["activity"]["details"], "Clairvoyant");
        assert_eq!(payload["args"]["activity"]["state"], "by The Story So Far");
        assert_eq!(
            payload["args"]["activity"]["assets"]["large_image"],
            "https://example.com/art.jpg"
        );

        let frame = encode_ipc_frame(1, &payload).unwrap();
        let opcode = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let len = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
        assert_eq!(opcode, 1);
        assert_eq!(len, frame.len() - 8);
    }
}
