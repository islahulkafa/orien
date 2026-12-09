use gpui::{App, Global, Hsla, Window, WindowAppearance, hsla, rgb};
use orien_core::ThemeMode;

pub const FONT_SANS: &str = "Segoe UI";
pub const FONT_MONO: &str = "Cascadia Mono";

#[derive(Debug, Clone)]
pub struct Theme {
    pub mode: ThemeMode,
    pub is_dark: bool,
    pub surface_recessed: Hsla,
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
    pub action_primary_bg: Hsla,
    pub action_primary_fg: Hsla,
    pub accent_primary: Hsla,
    pub accent_fg: Hsla,
    pub accent_muted: Hsla,
    pub status_lossless: Hsla,
    pub status_warning: Hsla,
    pub status_danger: Hsla,
}

impl Global for Theme {}

impl Theme {
    pub fn dark(mode: ThemeMode) -> Self {
        Self {
            mode,
            is_dark: true,
            surface_recessed: rgb(0x0E0E10).into(),
            surface_sidebar: rgb(0x121214).into(),
            surface_base: rgb(0x151517).into(),
            surface_elevated: rgb(0x1C1C1F).into(),
            surface_hover: rgb(0x242428).into(),
            surface_active: rgb(0x2C2C31).into(),
            border_subtle: hsla(0.0, 0.0, 1.0, 0.07),
            border_strong: hsla(0.0, 0.0, 1.0, 0.14),
            text_primary: rgb(0xF1F1F3).into(),
            text_secondary: rgb(0xA2A2AB).into(),
            text_muted: rgb(0x767680).into(),
            action_primary_bg: rgb(0xECECEF).into(),
            action_primary_fg: rgb(0x121214).into(),
            accent_primary: rgb(0xD4783B).into(),
            accent_fg: rgb(0x121214).into(),
            accent_muted: rgb(0x2F2017).into(),
            status_lossless: rgb(0x3EA673).into(),
            status_warning: rgb(0xD49B3B).into(),
            status_danger: rgb(0xD95C5C).into(),
        }
    }

    pub fn light(mode: ThemeMode) -> Self {
        Self {
            mode,
            is_dark: false,
            surface_recessed: rgb(0xEAEAE6).into(),
            surface_sidebar: rgb(0xF1F1EE).into(),
            surface_base: rgb(0xF8F8F6).into(),
            surface_elevated: rgb(0xFFFFFF).into(),
            surface_hover: rgb(0xE8E8E3).into(),
            surface_active: rgb(0xDEDED8).into(),
            border_subtle: hsla(0.67, 0.05, 0.08, 0.08),
            border_strong: hsla(0.67, 0.05, 0.08, 0.16),
            text_primary: rgb(0x161618).into(),
            text_secondary: rgb(0x55555D).into(),
            text_muted: rgb(0x6C6C75).into(),
            action_primary_bg: rgb(0x18181B).into(),
            action_primary_fg: rgb(0xF8F8F6).into(),
            accent_primary: rgb(0xB85C22).into(),
            accent_fg: rgb(0xFFFFFF).into(),
            accent_muted: rgb(0xF3E4D9).into(),
            status_lossless: rgb(0x267B52).into(),
            status_warning: rgb(0xAD791C).into(),
            status_danger: rgb(0xC43E3E).into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Rgba;

    fn relative_luminance(c: Hsla) -> f32 {
        let rgba: Rgba = c.into();
        let linear = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgba.r) + 0.7152 * linear(rgba.g) + 0.0722 * linear(rgba.b)
    }

    fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn dark_and_light_themes_meet_wcag_contrast() {
        for theme in [Theme::dark(ThemeMode::Dark), Theme::light(ThemeMode::Light)] {
            assert!(contrast_ratio(theme.text_primary, theme.surface_base) >= 12.0);
            assert!(contrast_ratio(theme.text_secondary, theme.surface_elevated) >= 4.5);
            assert!(contrast_ratio(theme.action_primary_fg, theme.action_primary_bg) >= 12.0);
            assert!(contrast_ratio(theme.accent_fg, theme.accent_primary) >= 4.5);
        }
    }

    #[test]
    fn resolve_respects_mode_and_system_appearance() {
        assert!(Theme::resolve(ThemeMode::Dark, WindowAppearance::Light).is_dark);
        assert!(!Theme::resolve(ThemeMode::Light, WindowAppearance::Dark).is_dark);
        assert!(Theme::resolve(ThemeMode::System, WindowAppearance::Dark).is_dark);
        assert!(!Theme::resolve(ThemeMode::System, WindowAppearance::Light).is_dark);
    }
}
