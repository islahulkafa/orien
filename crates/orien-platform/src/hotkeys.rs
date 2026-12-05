use crossbeam_channel::{Receiver, Sender};
use orien_core::{GlobalHotkeysConfig, HotkeyAction, HotkeyBinding};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub struct GlobalHotkeyBridge {
    pending_config: Arc<Mutex<Option<GlobalHotkeysConfig>>>,
    #[cfg(target_os = "windows")]
    thread_id: u32,
    worker: Option<JoinHandle<()>>,
}

impl GlobalHotkeyBridge {
    pub fn start(
        initial: GlobalHotkeysConfig,
    ) -> (
        Self,
        Receiver<HotkeyAction>,
        Receiver<HashMap<HotkeyAction, String>>,
    ) {
        let (action_tx, action_rx) = crossbeam_channel::unbounded();
        let (conflict_tx, conflict_rx) = crossbeam_channel::unbounded();
        let pending_config = Arc::new(Mutex::new(Some(initial)));

        #[cfg(target_os = "windows")]
        {
            let pending_clone = Arc::clone(&pending_config);
            let (tid_tx, tid_rx) = crossbeam_channel::bounded::<u32>(1);
            let worker = thread::Builder::new()
                .name("orien-global-hotkeys".to_string())
                .spawn(move || {
                    run_win32_hotkey_loop(pending_clone, tid_tx, action_tx, conflict_tx);
                })
                .ok();
            let thread_id = tid_rx.recv().unwrap_or(0);
            (
                Self {
                    pending_config,
                    thread_id,
                    worker,
                },
                action_rx,
                conflict_rx,
            )
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (action_tx, conflict_tx);
            (
                Self {
                    pending_config,
                    worker: None,
                },
                action_rx,
                conflict_rx,
            )
        }
    }

    pub fn apply(&self, config: GlobalHotkeysConfig) {
        if let Ok(mut guard) = self.pending_config.lock() {
            *guard = Some(config);
        }
        #[cfg(target_os = "windows")]
        if self.thread_id != 0 {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    self.thread_id,
                    windows::Win32::UI::WindowsAndMessaging::WM_APP,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
        }
    }
}

impl Drop for GlobalHotkeyBridge {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if self.thread_id != 0 {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    self.thread_id,
                    windows::Win32::UI::WindowsAndMessaging::WM_QUIT,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

pub fn key_name_to_vk(key: &str) -> Option<u32> {
    let lower = key.trim().to_ascii_lowercase();
    if lower.len() == 1 {
        let ch = lower.bytes().next()?;
        if ch.is_ascii_lowercase() {
            return Some((ch - b'a' + b'A') as u32);
        }
        if ch.is_ascii_digit() {
            return Some(ch as u32);
        }
        return match ch {
            b',' => Some(0xBC),
            b'.' => Some(0xBE),
            b'/' => Some(0xBF),
            b'-' => Some(0xBD),
            b'=' => Some(0xBB),
            b'[' => Some(0xDB),
            b']' => Some(0xDD),
            b';' => Some(0xBA),
            b'\'' => Some(0xDE),
            _ => None,
        };
    }
    match lower.as_str() {
        "space" => Some(0x20),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        "backspace" => Some(0x08),
        "insert" => Some(0x2D),
        "delete" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn run_win32_hotkey_loop(
    pending_config: Arc<Mutex<Option<GlobalHotkeysConfig>>>,
    tid_tx: Sender<u32>,
    action_tx: Sender<HotkeyAction>,
    conflict_tx: Sender<HashMap<HotkeyAction, String>>,
) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
        UnregisterHotKey,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_APP, WM_HOTKEY,
    };

    unsafe {
        let mut init_msg = MSG::default();
        let _ = PeekMessageW(&mut init_msg, Some(HWND::default()), 0, 0, PM_NOREMOVE);
        let tid = GetCurrentThreadId();
        let _ = tid_tx.send(tid);

        let mut registered_ids: Vec<i32> = Vec::new();
        let apply_cfg = |cfg: &GlobalHotkeysConfig, reg_ids: &mut Vec<i32>| {
            for id in reg_ids.drain(..) {
                let _ = UnregisterHotKey(Some(HWND::default()), id);
            }
            let mut conflicts = HashMap::new();
            if !cfg.enabled {
                let _ = conflict_tx.send(conflicts);
                return;
            }
            for (idx, action) in HotkeyAction::ALL.into_iter().enumerate() {
                let Some(binding) = cfg.get(action) else {
                    continue;
                };
                if let Some(vk) = key_name_to_vk(&binding.key) {
                    let mods = build_modifiers(binding);
                    let id = (idx as i32) + 1;
                    if RegisterHotKey(Some(HWND::default()), id, mods, vk).is_ok() {
                        reg_ids.push(id);
                    } else {
                        conflicts.insert(
                            action,
                            format!("{} is in use by another app", binding.display_label()),
                        );
                    }
                } else {
                    conflicts.insert(action, format!("Unsupported key: {}", binding.key));
                }
            }
            let _ = conflict_tx.send(conflicts);
        };

        let initial_opt = pending_config.lock().ok().and_then(|mut g| g.take());
        if let Some(cfg) = initial_opt {
            apply_cfg(&cfg, &mut registered_ids);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, Some(HWND::default()), 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                let id = msg.wParam.0;
                if id >= 1 && id <= HotkeyAction::ALL.len() {
                    let _ = action_tx.send(HotkeyAction::ALL[id - 1]);
                }
            } else if msg.message == WM_APP {
                let next_opt = pending_config.lock().ok().and_then(|mut g| g.take());
                if let Some(cfg) = next_opt {
                    apply_cfg(&cfg, &mut registered_ids);
                }
            }
        }

        for id in registered_ids.drain(..) {
            let _ = UnregisterHotKey(Some(HWND::default()), id);
        }
    }

    fn build_modifiers(b: &HotkeyBinding) -> HOT_KEY_MODIFIERS {
        let mut m = MOD_NOREPEAT;
        if b.ctrl {
            m |= MOD_CONTROL;
        }
        if b.alt {
            m |= MOD_ALT;
        }
        if b.shift {
            m |= MOD_SHIFT;
        }
        if b.win {
            m |= MOD_WIN;
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keys_and_formats_labels() {
        assert_eq!(key_name_to_vk("space"), Some(0x20));
        assert_eq!(key_name_to_vk("right"), Some(0x27));
        assert_eq!(key_name_to_vk("m"), Some(b'M' as u32));
        assert_eq!(key_name_to_vk("f11"), Some(0x7A));

        let b = HotkeyBinding::ctrl_alt("space");
        assert_eq!(b.display_label(), "Ctrl+Alt+Space");
    }
}
