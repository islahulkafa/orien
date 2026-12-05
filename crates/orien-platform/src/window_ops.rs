#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL, IsIconic, IsWindowVisible, SW_HIDE,
    SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow,
    SetWindowPos, ShowWindowAsync, WM_SETICON,
};

#[cfg(target_os = "windows")]
fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut std::ffi::c_void)
}

pub fn hide_window(raw_hwnd: Option<isize>) {
    #[cfg(target_os = "windows")]
    if let Some(raw) = raw_hwnd {
        unsafe {
            let _ = ShowWindowAsync(to_hwnd(raw), SW_HIDE);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = raw_hwnd;
}

pub fn show_and_focus_window(raw_hwnd: Option<isize>) {
    #[cfg(target_os = "windows")]
    if let Some(raw) = raw_hwnd {
        let hwnd = to_hwnd(raw);
        unsafe {
            let cmd = if IsIconic(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindowAsync(hwnd, cmd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = raw_hwnd;
}

pub fn is_window_visible(raw_hwnd: Option<isize>) -> bool {
    #[cfg(target_os = "windows")]
    if let Some(raw) = raw_hwnd {
        return unsafe { IsWindowVisible(to_hwnd(raw)).as_bool() };
    }
    #[cfg(not(target_os = "windows"))]
    let _ = raw_hwnd;
    true
}

pub fn apply_window_icon(raw_hwnd: Option<isize>) {
    #[cfg(target_os = "windows")]
    if let Some(raw) = raw_hwnd {
        let hwnd = to_hwnd(raw);
        if let Some(small) = crate::app_icon::create_win32_hicon(16) {
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(small.0 as isize)),
                );
            }
        }
        if let Some(big) = crate::app_icon::create_win32_hicon(32) {
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(big.0 as isize)),
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = raw_hwnd;
}

pub fn set_window_topmost(raw_hwnd: Option<isize>, topmost: bool) {
    #[cfg(target_os = "windows")]
    if let Some(raw) = raw_hwnd {
        let hwnd = to_hwnd(raw);
        let insert_after = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (raw_hwnd, topmost);
}
