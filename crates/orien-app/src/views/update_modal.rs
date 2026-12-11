use crate::state::{AppState, UpdateUiState};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use orien_platform::open_url_in_browser;
use orien_ui::{Button, Icon, Theme};

fn launch_url(url: String, cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            let _ = open_url_in_browser(&url);
        })
        .detach();
}

pub fn render_update_modal(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let UpdateUiState::Available(ref info) = state.update_state else {
        return div().into_any_element();
    };

    let current_ver = env!("CARGO_PKG_VERSION");
    let version_line: SharedString = format!("v{current_ver} → {}", info.tag_name).into();
    let release_title: SharedString = info.name.clone().into();
    let notes_text: SharedString = if info.notes.is_empty() {
        "No release notes provided.".into()
    } else {
        info.notes.clone().into()
    };

    let e_backdrop = entity.clone();
    let e_close = entity.clone();
    let e_later = entity.clone();
    let e_skip = entity.clone();
    let skip_ver = info.version.clone();
    let installer_url = info.installer_url.clone();
    let portable_url = info.portable_url.clone();
    let html_url = info.html_url.clone();

    div()
        .id("update-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x0000_0088))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            e_backdrop.update(cx, |s, cx| s.close_update_modal(cx));
        })
        .child(
            div()
                .id("update-modal-card")
                .w(px(520.0))
                .max_w(px(560.0))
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
                        .pb(px(10.0))
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Update Available"),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(theme.accent_muted)
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(version_line),
                                )
                                .when(info.is_prerelease, |el| {
                                    el.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(theme.surface_base)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child("Beta"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("update-modal-close")
                                .w(px(26.0))
                                .h(px(26.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.surface_hover))
                                .on_click(move |_, _, cx| {
                                    e_close.update(cx, |s, cx| s.close_update_modal(cx));
                                })
                                .child(Icon::Close.svg(13.0, theme.text_muted)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child(release_title),
                )
                .child(
                    div()
                        .id("update-notes-scroll")
                        .max_h(px(250.0))
                        .overflow_y_scroll()
                        .p(px(12.0))
                        .rounded(px(6.0))
                        .bg(theme.surface_base)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .text_xs()
                        .text_color(theme.text_primary)
                        .child(notes_text),
                )
                .child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .when_some(installer_url, |el, url| {
                                    el.child(
                                        Button::new("upd-dl-exe", "Download Installer (.exe)")
                                            .primary(true)
                                            .on_click(move |_, _, cx| {
                                                launch_url(url.clone(), cx);
                                            }),
                                    )
                                })
                                .when_some(portable_url, |el, url| {
                                    el.child(Button::new("upd-dl-zip", "Portable (.zip)").on_click(
                                        move |_, _, cx| {
                                            launch_url(url.clone(), cx);
                                        },
                                    ))
                                })
                                .child(Button::new("upd-open-gh", "GitHub").on_click(
                                    move |_, _, cx| {
                                        launch_url(html_url.clone(), cx);
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(Button::new("upd-skip", "Skip Version").on_click(
                                    move |_, _, cx| {
                                        e_skip.update(cx, |s, cx| {
                                            s.skip_update_version(&skip_ver, cx)
                                        });
                                    },
                                ))
                                .child(Button::new("upd-later", "Later").on_click(
                                    move |_, _, cx| {
                                        e_later.update(cx, |s, cx| s.dismiss_update_pill(cx));
                                    },
                                )),
                        ),
                ),
        )
        .into_any_element()
}
