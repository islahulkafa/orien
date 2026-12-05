use crate::state::AppState;
use crate::views::track_table;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_ui::{Button, Icon, Theme};

pub fn render_folder_view(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let e_root = entity.clone();
    let e_up = entity.clone();
    let e_play = entity.clone();
    let tracks = state.folder_tracks.clone();

    let current_label: SharedString = state
        .folder_current
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "All Music Folders".to_string())
        .into();

    let mut folder_rows = Vec::new();
    for (idx, entry) in state.folder_entries.iter().enumerate() {
        let e_nav = entity.clone();
        let target = entry.path.clone();
        let name: SharedString = entry.name.clone().into();
        let count: SharedString = if entry.track_count == 1 {
            "1 track".into()
        } else {
            format!("{} tracks", entry.track_count).into()
        };

        folder_rows.push(
            div()
                .id(("folder-entry", idx))
                .w_full()
                .h(px(36.0))
                .px(px(24.0))
                .border_b_1()
                .border_color(theme.border_subtle.opacity(0.45))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, _, cx| {
                    e_nav.update(cx, |s, cx| s.navigate_folder(Some(target.clone()), cx));
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(Icon::Folders.svg(15.0, theme.text_secondary))
                        .child(div().text_sm().text_color(theme.text_primary).child(name)),
                )
                .child(div().text_xs().text_color(theme.text_muted).child(count)),
        );
    }

    div()
        .flex_1()
        .h_full()
        .bg(theme.surface_base)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px(px(24.0))
                .py(px(16.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .overflow_hidden()
                        .when(state.folder_current.is_some(), |el| {
                            el.child(Button::new("folder-root-btn", "Roots").on_click(
                                move |_, _, cx| {
                                    e_root.update(cx, |s, cx| s.navigate_folder(None, cx));
                                },
                            ))
                            .child(
                                Button::new("folder-up-btn", "Up").on_click(move |_, _, cx| {
                                    e_up.update(cx, |s, cx| s.navigate_folder_up(cx));
                                }),
                            )
                        })
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(current_label),
                        ),
                )
                .when(!tracks.is_empty(), |el| {
                    let play_list = tracks.clone();
                    el.child(
                        Button::new("play-folder-btn", "Play Folder")
                            .primary(true)
                            .on_click(move |_, _, cx| {
                                e_play.update(cx, |s, cx| s.play_tracks_at(&play_list, 0, cx));
                            }),
                    )
                }),
        )
        .when(!folder_rows.is_empty(), |el| {
            el.child(div().w_full().flex().flex_col().children(folder_rows))
        })
        .child(track_table::render_track_table(
            state,
            entity,
            &tracks,
            "Folder Tracks",
            cx,
        ))
}

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}
