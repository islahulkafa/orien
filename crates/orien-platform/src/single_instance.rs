use crossbeam_channel::Receiver;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcCommand {
    OpenPaths(Vec<PathBuf>),
}

#[derive(Debug, Serialize, Deserialize)]
struct LockInfo {
    port: u16,
    token: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct IpcWirePayload {
    token: u64,
    paths: Vec<PathBuf>,
}

pub enum InstanceAcquisition {
    Primary(SingleInstanceGuard),
    Secondary,
}

pub struct SingleInstanceGuard {
    pub rx: Receiver<IpcCommand>,
    lock_path: PathBuf,
    port: u16,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SingleInstanceGuard {
    pub fn acquire(config_dir: &Path, cli_paths: &[PathBuf]) -> InstanceAcquisition {
        let _ = fs::create_dir_all(config_dir);
        let lock_path = config_dir.join("instance.json");

        if let Ok(raw) = fs::read_to_string(&lock_path)
            && let Ok(info) = serde_json::from_str::<LockInfo>(&raw)
            && try_forward_to_existing(&info, cli_paths)
        {
            return InstanceAcquisition::Secondary;
        }

        // Remove stale lockfile if unreachable and bind a fresh loopback port
        let _ = fs::remove_file(&lock_path);
        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("single-instance TCP bind failed: {e}");
                let (_tx, rx) = crossbeam_channel::unbounded();
                return InstanceAcquisition::Primary(Self {
                    rx,
                    lock_path,
                    port: 0,
                    shutdown: Arc::new(AtomicBool::new(false)),
                    worker: None,
                });
            }
        };

        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        let token = generate_session_token();
        let lock_tmp = lock_path.with_extension("json.tmp");
        if let Ok(json) = serde_json::to_string(&LockInfo { port, token })
            && fs::write(&lock_tmp, json).is_ok()
        {
            let _ = fs::rename(&lock_tmp, &lock_path);
        }

        let (tx, rx) = crossbeam_channel::unbounded();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_clone = Arc::clone(&shutdown);

        let worker = thread::Builder::new()
            .name("orien-ipc-listener".to_string())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    if shutdown_clone.load(Ordering::Acquire) {
                        break;
                    }
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok()
                        && let Ok(payload) = serde_json::from_str::<IpcWirePayload>(line.trim())
                        && payload.token == token
                    {
                        let _ = reader.get_mut().write_all(b"ok\n");
                        let _ = reader.get_mut().flush();
                        let _ = tx.send(IpcCommand::OpenPaths(payload.paths));
                    }
                }
            })
            .ok();

        InstanceAcquisition::Primary(Self {
            rx,
            lock_path,
            port,
            shutdown,
            worker,
        })
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if self.port != 0 {
            let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(100));
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.lock_path);
    }
}

fn try_forward_to_existing(info: &LockInfo, cli_paths: &[PathBuf]) -> bool {
    if info.port == 0 {
        return false;
    }
    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(150)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let payload = IpcWirePayload {
        token: info.token,
        paths: cli_paths.to_vec(),
    };
    let Ok(mut json) = serde_json::to_string(&payload) else {
        return false;
    };
    json.push('\n');
    if stream.write_all(json.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }

    let mut ack = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut ack).is_ok() && ack.trim() == "ok"
}

fn generate_session_token() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517C_C1B7_2722_0A95);
    let pid = std::process::id() as u64;
    nanos ^ (pid.rotate_left(19)) ^ 0x9E37_79B9_7F4A_7C15
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_receives_paths_from_secondary_and_recovers_stale_lock() {
        let dir = std::env::temp_dir().join(format!("orien_ipc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Plant stale lockfile on an unused port first
        fs::write(dir.join("instance.json"), r#"{"port":59999,"token":12345}"#).unwrap();

        let guard = match SingleInstanceGuard::acquire(&dir, &[]) {
            InstanceAcquisition::Primary(g) => g,
            InstanceAcquisition::Secondary => panic!("should recover from stale lock"),
        };

        let sample = vec![PathBuf::from("C:/music/test.flac")];
        match SingleInstanceGuard::acquire(&dir, &sample) {
            InstanceAcquisition::Secondary => {}
            InstanceAcquisition::Primary(_) => panic!("second acquire should be Secondary"),
        }

        let cmd = guard.rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(cmd, IpcCommand::OpenPaths(sample));

        drop(guard);
        assert!(!dir.join("instance.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
