use crate::state::AppState;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_core::HotkeyAction;
use orien_ui::{Button, FONT_MONO, Icon, Theme};

pub fn render_shortcuts_modal(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let e_backdrop = entity.clone();
    let e_close = entity.clone();
    let e_cancel = entity.clone();

    let keycap = |keys: &'static str| {
        div()
            .px(px(7.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(theme.surface_recessed)
            .border_1()
            .border_color(theme.border_subtle)
            .font_family(FONT_MONO)
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.text_primary)
            .child(keys)
    };

    let row = |keys: &'static str, action: &'static str| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .py(px(3.0))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(action),
            )
            .child(keycap(keys))
    };

    let group_card = |title: &'static str, items: Vec<(&'static str, &'static str)>| {
        div()
            .p(px(12.0))
            .rounded(px(10.0))
            .bg(theme.surface_recessed)
            .border_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .pb(px(4.0))
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title),
            )
            .children(items.into_iter().map(|(k, a)| row(k, a)))
    };

    let global_rows: Vec<(String, &'static str)> = HotkeyAction::ALL
        .into_iter()
        .map(|action| {
            let key_label = if !state.config.hotkeys.enabled {
                "Disabled".to_string()
            } else if let Some(b) = state.config.hotkeys.get(action) {
                b.display_label()
            } else {
                "Unbound".to_string()
            };
            (key_label, action.label())
        })
        .collect();

    div()
        .id("shortcuts-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x0000_0088))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            e_backdrop.update(cx, |s, cx| s.close_shortcuts_modal(cx));
        })
        .child(
            div()
                .id("shortcuts-modal-card")
                .w(px(700.0))
                .max_w(px(740.0))
                .max_h(px(620.0))
                .p(px(20.0))
                .rounded(px(12.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border_strong)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Keyboard Shortcuts"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("Quick reference for in-app playback, navigation, selection, and Windows global hotkeys."),
                                ),
                        )
                        .child(
                            div()
                                .id("shortcuts-modal-close")
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.surface_hover))
                                .on_click(move |_, _, cx| {
                                    e_close.update(cx, |s, cx| s.close_shortcuts_modal(cx));
                                })
                                .child(Icon::Close.svg(14.0, theme.text_secondary)),
                        ),
                )
                .child(
                    div()
                        .id("shortcuts-modal-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(group_card(
                                    "Playback & Audio",
                                    vec![
                                        ("Space", "Play or pause"),
                                        ("Left / Right", "Seek -5s / +5s"),
                                        ("Ctrl+Left / Ctrl+Right", "Previous / Next track"),
                                        ("M", "Toggle mute"),
                                        ("S / R", "Shuffle / Cycle repeat mode"),
                                        ("L", "Cycle A-B loop (A / B / Clear)"),
                                        ("Ctrl+E", "Toggle Equalizer / DSP popover"),
                                    ],
                                ))
                                .child(group_card(
                                    "Navigation & Window",
                                    vec![
                                        ("Ctrl+K", "Open Command Palette"),
                                        ("Ctrl+F", "Focus Quick Filter bar"),
                                        ("Q", "Toggle Queue drawer"),
                                        ("F11", "Toggle Fullscreen Now Playing"),
                                        ("Ctrl+M", "Switch to Mini Player"),
                                        ("Ctrl+,", "Open Settings"),
                                        ("? / Ctrl+/ / F1", "Open Keyboard Shortcuts"),
                                        ("Ctrl+Q", "Quit application"),
                                    ],
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(group_card(
                                    "Tracks, Playlists & Lyrics",
                                    vec![
                                        ("Up / Down", "Move selection"),
                                        ("Shift+Up / Shift+Down", "Extend selection range"),
                                        ("Ctrl+Click / Shift+Click", "Toggle / Range select rows"),
                                        ("Ctrl+A", "Select all visible tracks"),
                                        ("Enter", "Play selected track(s)"),
                                        ("F", "Toggle favorite on selection"),
                                        ("Delete / Backspace", "Remove selected playlist items"),
                                        ("Esc", "Clear filter / selection / modals"),
                                    ],
                                ))
                                .child(
                                    div()
                                        .p(px(12.0))
                                        .rounded(px(8.0))
                                        .bg(theme.surface_base)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .pb(px(4.0))
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child("Global System Hotkeys (Windows)"),
                                        )
                                        .children(global_rows.into_iter().map(|(keys, action)| {
                                            let key_str: SharedString = keys.into();
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(12.0))
                                                .py(px(3.0))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.text_secondary)
                                                        .child(action),
                                                )
                                                .child(
                                                    div()
                                                        .px(px(7.0))
                                                        .py(px(2.0))
                                                        .rounded(px(4.0))
                                                        .bg(theme.surface_elevated)
                                                        .border_1()
                                                        .border_color(theme.border_subtle)
                                                        .text_size(px(11.0))
                                                        .text_color(theme.text_primary)
                                                        .child(key_str),
                                                )
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(Button::new("shortcuts-modal-done", "Close").on_click(
                            move |_, _, cx| {
                                e_cancel.update(cx, |s, cx| s.close_shortcuts_modal(cx));
                            },
                        )),
                ),
        )
        .into_any_element()
}
