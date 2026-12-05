use gpui::{App, Global, Hsla, Window, WindowAppearance, rgb};
use orien_core::ThemeMode;

#[derive(Debug, Clone)]
pub struct Theme {
    pub mode: ThemeMode,
    pub is_dark: bool,
    pub surface_base: Hsla,
    pub surface_sidebar: Hsla,
    pub surface_elevated: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent_primary: Hsla,
    pub accent_fg: Hsla,
    pub accent_muted: Hsla,
    pub status_lossless: Hsla,
}

impl Global for Theme {}

impl Theme {
    pub fn dark(mode: ThemeMode) -> Self {
        Self {
            mode,
            is_dark: true,
            surface_base: rgb(0x111214).into(),
            surface_sidebar: rgb(0x16181B).into(),
            surface_elevated: rgb(0x1D2024).into(),
            surface_hover: rgb(0x25292F).into(),
            surface_active: rgb(0x2D3239).into(),
            border_subtle: rgb(0x262A30).into(),
            border_strong: rgb(0x383E47).into(),
            text_primary: rgb(0xECEEF1).into(),
            text_secondary: rgb(0x9CA3AF).into(),
            text_muted: rgb(0x7A828E).into(),
            accent_primary: rgb(0xD97736).into(),
            accent_fg: rgb(0x111214).into(),
            accent_muted: rgb(0x3A261A).into(),
            status_lossless: rgb(0x3D9A6B).into(),
        }
    }

    pub fn light(mode: ThemeMode) -> Self {
        Self {
            mode,
            is_dark: false,
            surface_base: rgb(0xF7F7F5).into(),
            surface_sidebar: rgb(0xEFEFEC).into(),
            surface_elevated: rgb(0xFFFFFF).into(),
            surface_hover: rgb(0xE6E6E1).into(),
            surface_active: rgb(0xDCDCD6).into(),
            border_subtle: rgb(0xE2E2DC).into(),
            border_strong: rgb(0xC8C8C0).into(),
            text_primary: rgb(0x17181A).into(),
            text_secondary: rgb(0x575B63).into(),
            text_muted: rgb(0x878C96).into(),
            accent_primary: rgb(0xB85A1F).into(),
            accent_fg: rgb(0xFFFFFF).into(),
            accent_muted: rgb(0xF4E4D8).into(),
            status_lossless: rgb(0x26734D).into(),
        }
    }

    pub fn resolve(mode: ThemeMode, appearance: WindowAppearance) -> Self {
        let dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        if dark {
            Self::dark(mode)
        } else {
            Self::light(mode)
        }
    }

    pub fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn apply(mode: ThemeMode, window: &Window, cx: &mut App) {
        let resolved = Self::resolve(mode, window.appearance());
        cx.set_global(resolved);
    }
}
