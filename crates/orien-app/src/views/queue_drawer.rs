use crate::state::AppState;
use crate::views::track_table::TrackDragPayload;
use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, uniform_list,
};
use orien_ui::{Button, Icon, IconButton, Theme, format_duration_ms};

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
    let upcoming_count = state.queue.upcoming_count();
    let dup_count = state.queue.duplicate_count();
    let track_map = state.track_index.clone();
    let entity_list = entity.clone();
    let save_entity = entity.clone();
    let clear_entity = entity.clone();
    let e_shuf_rem = entity.clone();
    let e_dedupe = entity.clone();
    let e_clear_up = entity.clone();
    let e_drop_append = entity.clone();

    let text_primary = theme.text_primary;
    let text_secondary = theme.text_secondary;
    let text_muted = theme.text_muted;
    let surface_hover = theme.surface_hover;
    let surface_active = theme.surface_active;
    let accent = theme.accent_primary;

    div()
        .id("queue-drawer")
        .w(px(300.0))
        .h_full()
        .bg(theme.surface_sidebar)
        .border_l_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_col()
        .overflow_hidden()
        .drag_over::<TrackDragPayload>(move |style, _, _, _| {
            style.border_l_2().border_color(accent)
        })
        .on_drop::<TrackDragPayload>(move |dragged, _, cx| {
            e_drop_append.update(cx, |s, cx| s.enqueue_tracks(&dragged.track_ids, cx));
        })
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
                                    clear_entity.update(cx, |s, cx| s.clear_queue(cx));
                                }),
                        ),
                ),
        )
        .when(
            !queue_ids.is_empty() && (upcoming_count > 0 || dup_count > 0),
            |el| {
                el.child(
                    div()
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .when(upcoming_count >= 2, |bar| {
                            bar.child(Button::new("q-shuffle-rem", "Shuffle Up Next").on_click(
                                move |_, _, cx| {
                                    e_shuf_rem.update(cx, |s, cx| s.shuffle_remaining_queue(cx));
                                },
                            ))
                        })
                        .when(dup_count > 0, |bar| {
                            bar.child(
                                Button::new("q-dedupe", format!("Dedupe ({dup_count})")).on_click(
                                    move |_, _, cx| {
                                        e_dedupe.update(cx, |s, cx| s.deduplicate_queue(cx));
                                    },
                                ),
                            )
                        })
                        .when(upcoming_count > 0, |bar| {
                            bar.child(Button::new("q-clear-up", "Clear Up Next").on_click(
                                move |_, _, cx| {
                                    e_clear_up.update(cx, |s, cx| s.clear_upcoming_queue(cx));
                                },
                            ))
                        }),
                )
            },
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
                        let drop_track_entity = entity_list.clone();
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
                            .drag_over::<TrackDragPayload>(move |style, _, _, _| {
                                style.border_t_2().border_color(accent)
                            })
                            .on_drop::<TrackDragPayload>(move |dragged, _, cx| {
                                cx.stop_propagation();
                                drop_track_entity.update(cx, |s, cx| {
                                    s.insert_tracks_in_queue(idx, &dragged.track_ids, cx);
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
                                                    s.remove_queue_item(idx, cx);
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

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}
