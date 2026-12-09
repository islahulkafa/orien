use crate::state::{AppState, SleepTimerState};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use orien_ui::{Button, FONT_MONO, Theme};

pub fn render_sleep_popover(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let active_label = state.sleep_timer_label();
    let is_eot = matches!(state.sleep_timer, Some(SleepTimerState::EndOfTrack));

    let preset_btn = |mins: u64, label: &'static str| {
        let e = entity.clone();
        let id: SharedString = format!("sleep-preset-{mins}").into();
        div()
            .id(id)
            .flex_1()
            .h(px(28.0))
            .rounded(px(8.0))
            .bg(theme.surface_recessed)
            .border_1()
            .border_color(theme.border_subtle)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_hover))
            .on_click(move |_, _, cx| {
                e.update(cx, |s, cx| s.set_sleep_timer_minutes(mins, cx));
            })
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_primary)
                    .child(label),
            )
    };

    let e_eot = entity.clone();
    let e_cancel = entity.clone();

    div()
        .id("sleep-timer-popover")
        .w(px(240.0))
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Sleep Timer"),
                )
                .when_some(active_label, |el, lbl| {
                    el.child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(theme.surface_recessed)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .font_family(FONT_MONO)
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child(lbl),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .child(preset_btn(15, "15m"))
                .child(preset_btn(30, "30m"))
                .child(preset_btn(45, "45m"))
                .child(preset_btn(60, "60m")),
        )
        .child(
            div()
                .id("sleep-eot-btn")
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(if is_eot {
                    theme.surface_active
                } else {
                    theme.surface_recessed
                })
                .border_1()
                .border_color(if is_eot {
                    theme.border_strong
                } else {
                    theme.border_subtle
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, _, cx| {
                    e_eot.update(cx, |s, cx| s.set_sleep_timer_end_of_track(cx));
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_primary)
                        .child("End of Current Track"),
                ),
        )
        .when(state.sleep_timer.is_some(), |el| {
            el.child(
                Button::new("sleep-cancel-btn", "Cancel Timer").on_click(move |_, _, cx| {
                    e_cancel.update(cx, |s, cx| s.cancel_sleep_timer(cx));
                }),
            )
        })
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Fades out over 10s before pausing"),
        )
}
