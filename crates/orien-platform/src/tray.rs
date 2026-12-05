use crossbeam_channel::{Receiver, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleVisibility,
    Show,
    PlayPause,
    Next,
    Previous,
    Quit,
}

#[cfg(target_os = "windows")]
mod imp {
    use super::TrayCommand;
    use crossbeam_channel::Sender;
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::thread::{self, JoinHandle};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
        DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, HMENU, IDI_APPLICATION,
        LoadIconW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
        SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TrackPopupMenu,
        TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY,
        WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
    const WM_UPDATE_TOOLTIP: u32 = WM_APP + 2;

    const MENU_SHOW: usize = 1001;
    const MENU_PLAY_PAUSE: usize = 1002;
    const MENU_NEXT: usize = 1003;
    const MENU_PREV: usize = 1004;
    const MENU_QUIT: usize = 1005;

    pub struct SystemTrayBridge {
        hwnd_raw: Arc<AtomicIsize>,
        is_playing: Arc<AtomicBool>,
        tooltip: Arc<std::sync::Mutex<String>>,
        worker: Option<JoinHandle<()>>,
    }

    impl SystemTrayBridge {
        pub fn start(cmd_tx: Sender<TrayCommand>) -> Self {
            let hwnd_raw = Arc::new(AtomicIsize::new(0));
            let is_playing = Arc::new(AtomicBool::new(false));
            let tooltip = Arc::new(std::sync::Mutex::new("Orien".to_string()));

            let hwnd_clone = Arc::clone(&hwnd_raw);
            let playing_clone = Arc::clone(&is_playing);
            let tip_clone = Arc::clone(&tooltip);

            let worker = thread::Builder::new()
                .name("orien-tray".to_string())
                .spawn(move || {
                    run_tray_loop(cmd_tx, hwnd_clone, playing_clone, tip_clone);
                })
                .ok();

            Self {
                hwnd_raw,
                is_playing,
                tooltip,
                worker,
            }
        }

        pub fn set_playing(&self, playing: bool) {
            self.is_playing.store(playing, Ordering::Release);
        }

        pub fn update_tooltip(&self, text: &str) {
            if let Ok(mut g) = self.tooltip.lock() {
                *g = text.to_string();
            }
            let raw = self.hwnd_raw.load(Ordering::Acquire);
            if raw != 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(raw as *mut c_void)),
                        WM_UPDATE_TOOLTIP,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }

    impl Drop for SystemTrayBridge {
        fn drop(&mut self) {
            let raw = self.hwnd_raw.load(Ordering::Acquire);
            if raw != 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(raw as *mut c_void)),
                        WM_CLOSE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    struct TrayContext {
        cmd_tx: Sender<TrayCommand>,
        is_playing: Arc<AtomicBool>,
        tooltip: Arc<std::sync::Mutex<String>>,
    }

    fn copy_tooltip(dst: &mut [u16; 128], text: &str) {
        dst.fill(0);
        for (slot, ch) in dst.iter_mut().take(127).zip(text.encode_utf16()) {
            *slot = ch;
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ctx_ptr = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            ) as *mut TrayContext
        };

        match msg {
            WM_TRAY_CALLBACK => {
                if !ctx_ptr.is_null() {
                    let ctx = unsafe { &*ctx_ptr };
                    let event = (lparam.0 as u32) & 0xFFFF;
                    if event == WM_LBUTTONUP {
                        let _ = ctx.cmd_tx.send(TrayCommand::ToggleVisibility);
                    } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                        show_context_menu(hwnd, ctx);
                    }
                }
                LRESULT(0)
            }
            WM_UPDATE_TOOLTIP => {
                if !ctx_ptr.is_null() {
                    let ctx = unsafe { &*ctx_ptr };
                    let tip_text = ctx
                        .tooltip
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_else(|_| "Orien".to_string());
                    let mut nid = NOTIFYICONDATAW {
                        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                        hWnd: hwnd,
                        uID: 1,
                        uFlags: NIF_TIP,
                        ..Default::default()
                    };
                    copy_tooltip(&mut nid.szTip, &tip_text);
                    unsafe {
                        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn show_context_menu(hwnd: HWND, ctx: &TrayContext) {
        unsafe {
            let Ok(menu): Result<HMENU, _> = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(menu, MF_STRING, MENU_SHOW, w!("Show / Hide Orien"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            if ctx.is_playing.load(Ordering::Acquire) {
                let _ = AppendMenuW(menu, MF_STRING, MENU_PLAY_PAUSE, w!("Pause"));
            } else {
                let _ = AppendMenuW(menu, MF_STRING, MENU_PLAY_PAUSE, w!("Play"));
            }
            let _ = AppendMenuW(menu, MF_STRING, MENU_NEXT, w!("Next Track"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_PREV, w!("Previous Track"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit Orien"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);

            match cmd.0 as usize {
                MENU_SHOW => {
                    let _ = ctx.cmd_tx.send(TrayCommand::ToggleVisibility);
                }
                MENU_PLAY_PAUSE => {
                    let _ = ctx.cmd_tx.send(TrayCommand::PlayPause);
                }
                MENU_NEXT => {
                    let _ = ctx.cmd_tx.send(TrayCommand::Next);
                }
                MENU_PREV => {
                    let _ = ctx.cmd_tx.send(TrayCommand::Previous);
                }
                MENU_QUIT => {
                    let _ = ctx.cmd_tx.send(TrayCommand::Quit);
                }
                _ => {}
            }
        }
    }

    fn run_tray_loop(
        cmd_tx: Sender<TrayCommand>,
        hwnd_out: Arc<AtomicIsize>,
        is_playing: Arc<AtomicBool>,
        tooltip: Arc<std::sync::Mutex<String>>,
    ) {
        unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("OrienTrayWindowClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("OrienTray"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance.into()),
                None,
            ) else {
                return;
            };

            let ctx = Box::new(TrayContext {
                cmd_tx,
                is_playing,
                tooltip,
            });
            let ctx_ptr = Box::into_raw(ctx);
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                ctx_ptr as isize,
            );
            hwnd_out.store(hwnd.0 as isize, Ordering::Release);

            let custom_icon = crate::app_icon::create_win32_tray_hicon(32);
            let hicon = custom_icon
                .or_else(|| LoadIconW(None, IDI_APPLICATION).ok())
                .unwrap_or_default();

            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY_CALLBACK,
                hIcon: hicon,
                ..Default::default()
            };
            copy_tooltip(&mut nid.szTip, "Orien");
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            hwnd_out.store(0, Ordering::Release);
            if let Some(icon) = custom_icon {
                let _ = DestroyIcon(icon);
            }
            drop(Box::from_raw(ctx_ptr));
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::TrayCommand;
    use crossbeam_channel::Sender;

    pub struct SystemTrayBridge;

    impl SystemTrayBridge {
        pub fn start(_cmd_tx: Sender<TrayCommand>) -> Self {
            Self
        }

        pub fn set_playing(&self, _playing: bool) {}

        pub fn update_tooltip(&self, _text: &str) {}
    }
}

pub use imp::SystemTrayBridge;

pub fn tray_channel() -> (Sender<TrayCommand>, Receiver<TrayCommand>) {
    crossbeam_channel::unbounded()
}
