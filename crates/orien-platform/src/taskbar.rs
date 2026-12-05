use crossbeam_channel::{Receiver, Sender};
use orien_core::PlaybackState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarCommand {
    Prev,
    PlayPause,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportGlyph {
    Prev,
    Play,
    Pause,
    Next,
}

/// Renders a 4x supersampled anti-aliased monochrome white glyph (`size x size` RGBA)
/// for Windows taskbar thumbnail buttons.
pub fn render_transport_glyph_rgba(glyph: TransportGlyph, size: u32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let mut out = vec![0_u8; s * s * 4];
    let ss = 4_usize;
    let inv = 1.0_f32 / (s as f32 * ss as f32);

    for py in 0..s {
        for px in 0..s {
            let mut cov = 0.0_f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let u = ((px * ss + sx) as f32 + 0.5) * inv;
                    let v = ((py * ss + sy) as f32 + 0.5) * inv;
                    if hit_glyph(glyph, u, v) {
                        cov += 1.0;
                    }
                }
            }
            let alpha = ((cov / (ss * ss) as f32) * 255.0).round().clamp(0.0, 255.0) as u8;
            if alpha > 0 {
                let idx = (py * s + px) * 4;
                out[idx] = 244;
                out[idx + 1] = 246;
                out[idx + 2] = 248;
                out[idx + 3] = alpha;
            }
        }
    }
    out
}

fn hit_glyph(glyph: TransportGlyph, u: f32, v: f32) -> bool {
    match glyph {
        TransportGlyph::Play => {
            // Right-pointing triangle centered in [0.24..0.82] x [0.18..0.82]
            if !(0.18..=0.82).contains(&v) || !(0.26..=0.82).contains(&u) {
                return false;
            }
            let t = (u - 0.26) / (0.82 - 0.26);
            let half_h = 0.32 * (1.0 - t);
            (v - 0.5).abs() <= half_h
        }
        TransportGlyph::Pause => {
            if !(0.20..=0.80).contains(&v) {
                return false;
            }
            (0.24..=0.41).contains(&u) || (0.59..=0.76).contains(&u)
        }
        TransportGlyph::Prev => {
            if !(0.22..=0.78).contains(&v) {
                return false;
            }
            let bar = (0.18..=0.29).contains(&u);
            let tri = if (0.33..=0.80).contains(&u) {
                let t = (0.80 - u) / (0.80 - 0.33);
                (v - 0.5).abs() <= 0.28 * (1.0 - t)
            } else {
                false
            };
            bar || tri
        }
        TransportGlyph::Next => {
            if !(0.22..=0.78).contains(&v) {
                return false;
            }
            let bar = (0.71..=0.82).contains(&u);
            let tri = if (0.20..=0.67).contains(&u) {
                let t = (u - 0.20) / (0.67 - 0.20);
                (v - 0.5).abs() <= 0.28 * (1.0 - t)
            } else {
                false
            };
            bar || tri
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{
        ITaskbarList3, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, THB_FLAGS, THB_ICON, THB_TOOLTIP,
        THBF_DISABLED, THBF_ENABLED, THBN_CLICKED, THUMBBUTTON, TaskbarList,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DestroyIcon, GWLP_WNDPROC, HICON, RegisterWindowMessageW,
        SetWindowLongPtrW, WM_COMMAND, WNDPROC,
    };
    use windows::core::PCWSTR;

    const BTN_PREV: u32 = 101;
    const BTN_PLAY_PAUSE: u32 = 102;
    const BTN_NEXT: u32 = 103;

    struct HookEntry {
        prev_wndproc: isize,
        cmd_tx: Sender<TaskbarCommand>,
        taskbar_created_msg: u32,
        reattach_flag: std::sync::Arc<AtomicBool>,
    }

    thread_local! {
        static HOOKS: RefCell<HashMap<isize, HookEntry>> = RefCell::new(HashMap::new());
    }

    unsafe extern "system" fn taskbar_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let key = hwnd.0 as isize;
        let mut prev_proc: isize = 0;
        let mut handled_cmd: Option<TaskbarCommand> = None;
        let mut tx_opt: Option<Sender<TaskbarCommand>> = None;

        HOOKS.with(|map| {
            if let Some(entry) = map.borrow().get(&key) {
                prev_proc = entry.prev_wndproc;
                if entry.taskbar_created_msg != 0 && msg == entry.taskbar_created_msg {
                    entry.reattach_flag.store(true, Ordering::Release);
                } else if msg == WM_COMMAND {
                    let hi = ((wparam.0 >> 16) & 0xFFFF) as u32;
                    let lo = (wparam.0 & 0xFFFF) as u32;
                    if hi == THBN_CLICKED {
                        handled_cmd = match lo {
                            BTN_PREV => Some(TaskbarCommand::Prev),
                            BTN_PLAY_PAUSE => Some(TaskbarCommand::PlayPause),
                            BTN_NEXT => Some(TaskbarCommand::Next),
                            _ => None,
                        };
                        if handled_cmd.is_some() {
                            tx_opt = Some(entry.cmd_tx.clone());
                        }
                    }
                }
            }
        });

        if let (Some(cmd), Some(tx)) = (handled_cmd, tx_opt) {
            let _ = tx.send(cmd);
            return LRESULT(0);
        }

        if prev_proc != 0 {
            let proc_fn: WNDPROC = unsafe { std::mem::transmute(prev_proc) };
            unsafe { CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam) }
        } else {
            LRESULT(0)
        }
    }

    pub struct TaskbarBridge {
        hwnd: HWND,
        taskbar: ITaskbarList3,
        reattach_flag: std::sync::Arc<AtomicBool>,
        buttons_added: bool,
        enabled: bool,
        last_state: Option<PlaybackState>,
        last_pct: u64,
        icon_prev: Option<HICON>,
        icon_play: Option<HICON>,
        icon_pause: Option<HICON>,
        icon_next: Option<HICON>,
    }

    impl TaskbarBridge {
        pub fn attach(
            raw_hwnd: Option<isize>,
            enabled: bool,
        ) -> (Option<Self>, Receiver<TaskbarCommand>) {
            let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
            let Some(raw) = raw_hwnd else {
                return (None, cmd_rx);
            };
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            let Ok(taskbar) = (unsafe {
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            }) else {
                return (None, cmd_rx);
            };
            if unsafe { taskbar.HrInit() }.is_err() {
                return (None, cmd_rx);
            }

            let reattach_flag = std::sync::Arc::new(AtomicBool::new(false));
            let msg_name: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
            let taskbar_created_msg = unsafe { RegisterWindowMessageW(PCWSTR(msg_name.as_ptr())) };

            let prev_wndproc = unsafe {
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, taskbar_wndproc as *const () as isize)
            };
            if prev_wndproc != 0 {
                HOOKS.with(|map| {
                    map.borrow_mut().insert(
                        raw,
                        HookEntry {
                            prev_wndproc,
                            cmd_tx,
                            taskbar_created_msg,
                            reattach_flag: std::sync::Arc::clone(&reattach_flag),
                        },
                    );
                });
            }

            let icon_prev = crate::app_icon::hicon_from_rgba(
                &render_transport_glyph_rgba(TransportGlyph::Prev, 20),
                20,
            );
            let icon_play = crate::app_icon::hicon_from_rgba(
                &render_transport_glyph_rgba(TransportGlyph::Play, 20),
                20,
            );
            let icon_pause = crate::app_icon::hicon_from_rgba(
                &render_transport_glyph_rgba(TransportGlyph::Pause, 20),
                20,
            );
            let icon_next = crate::app_icon::hicon_from_rgba(
                &render_transport_glyph_rgba(TransportGlyph::Next, 20),
                20,
            );

            let mut bridge = Self {
                hwnd,
                taskbar,
                reattach_flag,
                buttons_added: false,
                enabled,
                last_state: None,
                last_pct: u64::MAX,
                icon_prev,
                icon_play,
                icon_pause,
                icon_next,
            };
            bridge.ensure_buttons(PlaybackState::Stopped);
            (Some(bridge), cmd_rx)
        }

        fn build_buttons(&self, state: PlaybackState) -> [THUMBBUTTON; 3] {
            let is_playing = state == PlaybackState::Playing;
            let flags = if self.enabled {
                THBF_ENABLED
            } else {
                THBF_DISABLED
            };
            let mask = THB_ICON | THB_TOOLTIP | THB_FLAGS;

            let mut prev = THUMBBUTTON {
                dwMask: mask,
                iId: BTN_PREV,
                hIcon: self.icon_prev.unwrap_or_default(),
                dwFlags: flags,
                ..Default::default()
            };
            copy_tooltip(&mut prev.szTip, "Previous Track");

            let mut play = THUMBBUTTON {
                dwMask: mask,
                iId: BTN_PLAY_PAUSE,
                hIcon: if is_playing {
                    self.icon_pause
                } else {
                    self.icon_play
                }
                .unwrap_or_default(),
                dwFlags: flags,
                ..Default::default()
            };
            copy_tooltip(&mut play.szTip, if is_playing { "Pause" } else { "Play" });

            let mut next = THUMBBUTTON {
                dwMask: mask,
                iId: BTN_NEXT,
                hIcon: self.icon_next.unwrap_or_default(),
                dwFlags: flags,
                ..Default::default()
            };
            copy_tooltip(&mut next.szTip, "Next Track");

            [prev, play, next]
        }

        fn ensure_buttons(&mut self, state: PlaybackState) {
            let btns = self.build_buttons(state);
            unsafe {
                if !self.buttons_added {
                    if self.taskbar.ThumbBarAddButtons(self.hwnd, &btns).is_ok() {
                        self.buttons_added = true;
                    }
                } else {
                    let _ = self.taskbar.ThumbBarUpdateButtons(self.hwnd, &btns);
                }
            }
        }

        pub fn set_enabled(
            &mut self,
            enabled: bool,
            state: PlaybackState,
            pos_ms: u64,
            dur_ms: u64,
        ) {
            self.enabled = enabled;
            self.last_state = None;
            self.last_pct = u64::MAX;
            self.ensure_buttons(state);
            if !enabled {
                unsafe {
                    let _ = self.taskbar.SetProgressState(self.hwnd, TBPF_NOPROGRESS);
                }
            } else {
                self.update_playback(state, pos_ms, dur_ms);
            }
        }

        pub fn update_playback(
            &mut self,
            state: PlaybackState,
            position_ms: u64,
            duration_ms: u64,
        ) {
            if self.reattach_flag.swap(false, Ordering::AcqRel) {
                self.buttons_added = false;
                self.last_state = None;
                self.last_pct = u64::MAX;
                self.ensure_buttons(state);
            }
            if !self.enabled {
                return;
            }

            let pct = (position_ms.min(duration_ms) * 1000)
                .checked_div(duration_ms)
                .unwrap_or(0)
                .min(1000);
            let state_changed = self.last_state != Some(state);
            let pct_changed = self.last_pct != pct;
            if !state_changed && !pct_changed {
                return;
            }

            if state_changed {
                self.ensure_buttons(state);
                let tb_state = match state {
                    PlaybackState::Playing => TBPF_NORMAL,
                    PlaybackState::Paused => TBPF_PAUSED,
                    PlaybackState::Stopped => TBPF_NOPROGRESS,
                };
                unsafe {
                    let _ = self.taskbar.SetProgressState(self.hwnd, tb_state);
                }
                self.last_state = Some(state);
            }

            if (state_changed || pct_changed) && state != PlaybackState::Stopped && duration_ms > 0
            {
                unsafe {
                    let _ = self.taskbar.SetProgressValue(self.hwnd, pct, 1000);
                }
                self.last_pct = pct;
            } else if state == PlaybackState::Stopped {
                self.last_pct = 0;
            }
        }
    }

    impl Drop for TaskbarBridge {
        fn drop(&mut self) {
            let key = self.hwnd.0 as isize;
            HOOKS.with(|map| {
                if let Some(entry) = map.borrow_mut().remove(&key)
                    && entry.prev_wndproc != 0
                {
                    unsafe {
                        SetWindowLongPtrW(self.hwnd, GWLP_WNDPROC, entry.prev_wndproc);
                    }
                }
            });
            for icon in [
                self.icon_prev.take(),
                self.icon_play.take(),
                self.icon_pause.take(),
                self.icon_next.take(),
            ]
            .into_iter()
            .flatten()
            {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }

    fn copy_tooltip(dst: &mut [u16; 260], text: &str) {
        let mut i = 0;
        for ch in text.encode_utf16() {
            if i + 1 >= dst.len() {
                break;
            }
            dst[i] = ch;
            i += 1;
        }
        if i < dst.len() {
            dst[i] = 0;
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::*;

    pub struct TaskbarBridge;

    impl TaskbarBridge {
        pub fn attach(
            _raw_hwnd: Option<isize>,
            _enabled: bool,
        ) -> (Option<Self>, Receiver<TaskbarCommand>) {
            let (_tx, rx) = crossbeam_channel::unbounded();
            (None, rx)
        }

        pub fn set_enabled(&mut self, _enabled: bool, _state: PlaybackState, _pos: u64, _dur: u64) {
        }

        pub fn update_playback(&mut self, _state: PlaybackState, _pos: u64, _dur: u64) {}
    }
}

pub use imp::TaskbarBridge;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_monochrome_transport_glyphs_with_transparent_corners() {
        for glyph in [
            TransportGlyph::Prev,
            TransportGlyph::Play,
            TransportGlyph::Pause,
            TransportGlyph::Next,
        ] {
            let rgba = render_transport_glyph_rgba(glyph, 20);
            assert_eq!(rgba.len(), 20 * 20 * 4);
            // Top-left pixel should remain transparent
            assert_eq!(rgba[3], 0);
            // Should contain opaque white glyph pixels
            let opaque = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 200)
                .count();
            assert!(
                opaque > 15,
                "glyph {glyph:?} rendered too few pixels: {opaque}"
            );
        }
    }
}
