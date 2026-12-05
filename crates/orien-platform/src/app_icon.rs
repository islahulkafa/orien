pub use crate::icon_data::{encode_ico_multi_size, render_orien_icon_rgba};

#[cfg(target_os = "windows")]
pub fn create_win32_hicon(size: u32) -> Option<windows::Win32::UI::WindowsAndMessaging::HICON> {
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};

    let rgba = render_orien_icon_rgba(size);
    let dib = crate::icon_data::encode_dib_frame(&rgba, size);
    unsafe {
        CreateIconFromResourceEx(
            &dib,
            true,
            0x0003_0000,
            size as i32,
            size as i32,
            LR_DEFAULTCOLOR,
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_rgba_and_valid_multi_size_ico() {
        let rgba = render_orien_icon_rgba(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        let mid = (16 * 32 + 16) * 4;
        assert_eq!(rgba[mid + 3], 255);

        let (pixels, _) = rgba.as_chunks::<4>();
        let has_amber = pixels
            .iter()
            .any(|p| p[3] == 255 && p[0] > 200 && p[1] > 100 && p[1] < 140 && p[2] < 80);
        let has_ring = pixels
            .iter()
            .any(|p| p[3] == 255 && p[0] > 220 && p[1] > 220 && p[2] > 220);
        assert!(has_amber, "expected warm amber arc pixels");
        assert!(has_ring, "expected off-white ring pixels");

        let ico = encode_ico_multi_size();
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 4, 0]);
    }
}
