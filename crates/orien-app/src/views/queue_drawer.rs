use crate::state::AppState;
use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, uniform_list,
};
use orien_ui::{Icon, IconButton, Theme, format_duration_ms};

#[derive(Clone)]
struct QueueDragItem {
    from_index: usize,
    title: SharedString,
    artist: SharedString,
}

struct QueueDragPreview {
    title: SharedString,
    artist: SharedString,
}

impl Render for QueueDragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        div()
            .w(px(260.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .bg(theme.surface_elevated)
            .border_1()
            .border_color(theme.accent_primary)
            .shadow_md()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .truncate()
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .truncate()
                    .child(self.artist.clone()),
            )
    }
}

pub fn render_queue_drawer(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let queue_ids = state.queue.items().to_vec();
    let current_idx = state.queue.current_index();
    let track_map = state.track_index.clone();
    let entity_list = entity.clone();
    let save_entity = entity.clone();
    let clear_entity = entity.clone();

    let text_primary = theme.text_primary;
    let text_secondary = theme.text_secondary;
    let text_muted = theme.text_muted;
    let surface_hover = theme.surface_hover;
    let surface_active = theme.surface_active;
    let accent = theme.accent_primary;

    div()
        .w(px(300.0))
        .h_full()
        .bg(theme.surface_sidebar)
        .border_l_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(14.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(text_primary)
                        .child(format!("Queue ({})", queue_ids.len())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            IconButton::new("save-queue-btn", Icon::Playlist)
                                .size(28.0)
                                .icon_size(14.0)
                                .on_click(move |_, win, cx| {
                                    save_entity
                                        .update(cx, |s, cx| s.open_save_queue_modal(win, cx));
                                }),
                        )
                        .child(
                            IconButton::new("clear-queue-btn", Icon::Trash)
                                .size(28.0)
                                .icon_size(14.0)
                                .on_click(move |_, _, cx| {
                                    clear_entity.update(cx, |s, cx| {
                                        s.queue.clear();
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        )
        .child(if queue_ids.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .px(px(16.0))
                .text_xs()
                .text_color(text_muted)
                .child("Queue is empty")
                .into_any_element()
        } else {
            uniform_list("queue-list", queue_ids.len(), move |range, _win, _cx| {
                range
                    .map(|idx| {
                        let tid = queue_ids[idx];
                        let is_cur = current_idx == Some(idx);
                        let (title, artist, dur): (SharedString, SharedString, SharedString) =
                            if let Some(t) = track_map.get(&tid) {
                                (
                                    t.title.clone().into(),
                                    t.artist.clone().into(),
                                    format_duration_ms(t.duration_ms).into(),
                                )
                            } else {
                                (format!("Track #{}", tid.0).into(), "".into(), "0:00".into())
                            };

                        let jump_entity = entity_list.clone();
                        let rm_entity = entity_list.clone();
                        let drop_entity = entity_list.clone();
                        let drag_payload = QueueDragItem {
                            from_index: idx,
                            title: title.clone(),
                            artist: artist.clone(),
                        };

                        div()
                            .id(("queue-row", idx))
                            .w_full()
                            .h(px(46.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .bg(if is_cur {
                                surface_active
                            } else {
                                gpui::transparent_black()
                            })
                            .hover(move |s| {
                                s.bg(if is_cur {
                                    surface_active
                                } else {
                                    surface_hover
                                })
                            })
                            .on_drag(drag_payload, |item, _, _, cx| {
                                cx.new(|_| QueueDragPreview {
                                    title: item.title.clone(),
                                    artist: item.artist.clone(),
                                })
                            })
                            .drag_over::<QueueDragItem>(move |style, dragged, _, _| {
                                if dragged.from_index == idx {
                                    style
                                } else if dragged.from_index < idx {
                                    style.border_b_2().border_color(accent)
                                } else {
                                    style.border_t_2().border_color(accent)
                                }
                            })
                            .on_drop::<QueueDragItem>(move |dragged, _, cx| {
                                drop_entity.update(cx, |s, cx| {
                                    s.move_queue_item(dragged.from_index, idx, cx)
                                });
                            })
                            .on_click(move |_, _, cx| {
                                jump_entity.update(cx, |s, cx| s.jump_queue(idx, cx));
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if is_cur {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if is_cur { accent } else { text_primary })
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(text_secondary)
                                            .truncate()
                                            .child(artist),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(div().text_xs().text_color(text_muted).child(dur))
                                    .child(
                                        IconButton::new(("rm-q", idx), Icon::Trash)
                                            .size(22.0)
                                            .icon_size(12.0)
                                            .on_click(move |_, _, cx| {
                                                rm_entity.update(cx, |s, cx| {
                                                    s.queue.remove_at(idx);
                                                    cx.notify();
                                                });
                                            }),
                                    ),
                            )
                    })
                    .collect()
            })
            .flex_1()
            .into_any_element()
        })
}
