use crate::state::{AppState, PlaylistModalState};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, hsla, prelude::FluentBuilder, px,
};
use orien_ui::{Button, Icon, Theme};

pub fn render_playlist_modal(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let Some(ref mode) = state.playlist_modal else {
        return div().into_any_element();
    };

    let (title, subtitle, confirm_label): (SharedString, Option<SharedString>, SharedString) =
        match mode {
            PlaylistModalState::Create => ("New Playlist".into(), None, "Create".into()),
            PlaylistModalState::Rename { .. } => ("Rename Playlist".into(), None, "Save".into()),
            PlaylistModalState::SaveQueue => (
                "Save Queue as Playlist".into(),
                Some(format!("{} tracks in queue", state.queue.items().len()).into()),
                "Save".into(),
            ),
            PlaylistModalState::AddTracks { summary, .. } => (
                "Add to Playlist".into(),
                Some(summary.clone().into()),
                "Create & Add".into(),
            ),
        };

    let is_picker = matches!(mode, PlaylistModalState::AddTracks { .. });
    let e_backdrop = entity.clone();
    let e_cancel = entity.clone();
    let e_submit = entity.clone();

    div()
        .id("playlist-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(hsla(0.0, 0.0, 0.0, 0.45))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            e_backdrop.update(cx, |s, cx| s.close_playlist_modal(cx));
        })
        .child(
            div()
                .id("playlist-modal-card")
                .w(px(380.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .p(px(20.0))
                .rounded(px(12.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border_strong)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(title),
                        )
                        .when_some(subtitle, |el, sub| {
                            el.child(div().text_xs().text_color(theme.text_muted).child(sub))
                        }),
                )
                .when(is_picker && !state.playlists.is_empty(), |el| {
                    let mut list = div()
                        .id("playlist-picker-list")
                        .max_h(px(200.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(4.0));
                    for pl in state.playlists.iter() {
                        let pid = pl.id;
                        let pl_name: SharedString = pl.name.clone().into();
                        let count: SharedString = format!("{} tracks", pl.track_count).into();
                        let e_pick = entity.clone();
                        list = list.child(
                            div()
                                .id(("pick-pl", pid.0 as usize))
                                .px(px(10.0))
                                .h(px(34.0))
                                .rounded(px(6.0))
                                .bg(theme.surface_sidebar)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.surface_hover))
                                .on_click(move |_, _, cx| {
                                    e_pick.update(cx, |s, cx| s.assign_tracks_to_playlist(pid, cx));
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .min_w_0()
                                        .child(Icon::Playlist.svg(14.0, theme.text_secondary))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.text_primary)
                                                .truncate()
                                                .child(pl_name),
                                        ),
                                )
                                .child(div().text_xs().text_color(theme.text_muted).child(count)),
                        );
                    }
                    el.child(list)
                })
                .child(state.playlist_modal_input.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .child(Button::new("playlist-modal-cancel", "Cancel").on_click(
                            move |_, _, cx| {
                                e_cancel.update(cx, |s, cx| s.close_playlist_modal(cx));
                            },
                        ))
                        .child(
                            Button::new("playlist-modal-confirm", confirm_label)
                                .primary(true)
                                .on_click(move |_, win, cx| {
                                    e_submit.update(cx, |s, cx| s.submit_playlist_modal(win, cx));
                                }),
                        ),
                ),
        )
        .into_any_element()
}
