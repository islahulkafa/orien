use crate::state::{AppState, TrackContextMenu};
use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px, uniform_list,
};
use orien_core::{PlaybackState, PlaylistId, Track, TrackId};
use orien_ui::{Button, FONT_MONO, Icon, IconButton, Theme, format_duration_ms};
use std::sync::Arc;

#[derive(Clone)]
struct PlaylistDragItem {
    from_index: usize,
    title: SharedString,
    artist: SharedString,
}

struct PlaylistDragPreview {
    title: SharedString,
    artist: SharedString,
}

impl Render for PlaylistDragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        div()
            .w(px(300.0))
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

pub fn render_playlist_detail(
    state: &AppState,
    entity: &Entity<AppState>,
    playlist_id: PlaylistId,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let playlist = state.playlists.iter().find(|p| p.id == playlist_id);
    let pl_name_str = playlist
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Playlist".to_string());
    let pl_name: SharedString = pl_name_str.clone().into();
    let total_ms: u64 = state
        .playlist_detail_tracks
        .iter()
        .map(|e| e.track.duration_ms)
        .sum();
    let subtitle: SharedString = format!(
        "{} tracks / {}",
        state.playlist_detail_tracks.len(),
        format_duration_ms(total_ms)
    )
    .into();

    let entries = Arc::clone(&state.playlist_detail_tracks);
    let tracks_vec: Arc<Vec<Track>> = Arc::new(entries.iter().map(|e| e.track.clone()).collect());
    let dup_count = {
        let mut seen = std::collections::HashSet::with_capacity(entries.len());
        entries.iter().filter(|e| !seen.insert(e.track.id)).count()
    };
    let active_id: Option<TrackId> = state.active_track.as_ref().map(|t| t.id);
    let playback_playing = state.playback_state == PlaybackState::Playing;
    let position_ms = state.position_ms;
    let selected_idx = state.selected_track_index;
    let selected_indices = state.selected_track_indices.clone();
    let multi_selected = selected_indices.len() >= 2;
    let selected_bar_tracks: Vec<Track> = if multi_selected {
        selected_indices
            .iter()
            .filter_map(|&i| tracks_vec.get(i).cloned())
            .collect()
    } else {
        Vec::new()
    };
    let selected_item_ids: Vec<i64> = if multi_selected {
        selected_indices
            .iter()
            .filter_map(|&i| entries.get(i).map(|e| e.item_id))
            .collect()
    } else {
        Vec::new()
    };

    let e_play = entity.clone();
    let e_shuffle = entity.clone();
    let e_dedupe = entity.clone();
    let e_export = entity.clone();
    let e_rename = entity.clone();
    let e_delete = entity.clone();
    let e_list = entity.clone();

    let text_primary = theme.text_primary;
    let text_secondary = theme.text_secondary;
    let text_muted = theme.text_muted;
    let surface_hover = theme.surface_hover;
    let surface_active = theme.surface_active;
    let accent = theme.accent_primary;
    let border_subtle = theme.border_subtle;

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
                .border_color(border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(text_primary)
                                .truncate()
                                .child(pl_name),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(text_muted)
                                .child(subtitle),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Button::new("pl-play-btn", "Play")
                                .primary(true)
                                .compact(true)
                                .on_click(move |_, _, cx| {
                                    e_play.update(cx, |s, cx| s.play_playlist(cx));
                                }),
                        )
                        .child(
                            Button::new("pl-shuffle-btn", "Shuffle")
                                .compact(true)
                                .on_click(move |_, _, cx| {
                                    e_shuffle.update(cx, |s, cx| s.shuffle_playlist(cx));
                                }),
                        )
                        .when(dup_count > 0, |row| {
                            row.child(
                                Button::new("pl-dedupe-btn", format!("Deduplicate ({dup_count})"))
                                    .compact(true)
                                    .on_click(move |_, _, cx| {
                                        e_dedupe.update(cx, |s, cx| {
                                            s.deduplicate_playlist(playlist_id, cx)
                                        });
                                    }),
                            )
                        })
                        .child(
                            IconButton::new("pl-export-btn", Icon::Export)
                                .size(28.0)
                                .icon_size(14.0)
                                .on_click(move |_, _, cx| {
                                    e_export.update(cx, |s, cx| {
                                        s.export_playlist_dialog(playlist_id, cx)
                                    });
                                }),
                        )
                        .child(
                            IconButton::new("pl-rename-btn", Icon::Edit)
                                .size(28.0)
                                .icon_size(14.0)
                                .on_click(move |_, win, cx| {
                                    let cur = pl_name_str.clone();
                                    e_rename.update(cx, |s, cx| {
                                        s.open_rename_playlist_modal(playlist_id, &cur, win, cx)
                                    });
                                }),
                        )
                        .child(
                            IconButton::new("pl-delete-btn", Icon::Trash)
                                .size(28.0)
                                .icon_size(14.0)
                                .on_click(move |_, _, cx| {
                                    e_delete.update(cx, |s, cx| s.delete_playlist(playlist_id, cx));
                                }),
                        ),
                ),
        )
        .when(selected_bar_tracks.len() >= 2, |el| {
            el.child(
                crate::views::track_table::render_selection_action_bar(
                    state,
                    entity,
                    &selected_bar_tracks,
                    Some((playlist_id, selected_item_ids.clone())),
                    cx,
                ),
            )
        })
        .child(
            div()
                .w_full()
                .h(px(32.0))
                .px(px(24.0))
                .border_b_1()
                .border_color(border_subtle)
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(div().w(px(16.0)))
                .child(
                    div()
                        .w(px(28.0))
                        .text_xs()
                        .text_color(text_muted)
                        .child("#"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(text_muted)
                        .child("Title"),
                )
                .child(
                    div()
                        .w(px(180.0))
                        .text_xs()
                        .text_color(text_muted)
                        .child("Album"),
                )
                .child(
                    div()
                        .w(px(48.0))
                        .text_right()
                        .text_xs()
                        .text_color(text_muted)
                        .child("Time"),
                )
                .child(div().w(px(24.0))),
        )
        .child(if entries.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .px(px(24.0))
                .text_sm()
                .text_color(text_muted)
                .child("No tracks in this playlist")
                .into_any_element()
        } else {
            uniform_list(
                "playlist-track-list",
                entries.len(),
                move |range, _win, _cx| {
                    range
                        .map(|idx| {
                            let entry = &entries[idx];
                            let track = entry.track.clone();
                            let item_id = entry.item_id;
                            let is_playing = active_id == Some(track.id);
                            let is_selected =
                                selected_indices.contains(&idx) || selected_idx == Some(idx);
                            let title: SharedString = track.title.clone().into();
                            let artist: SharedString = track.artist.clone().into();
                            let album: SharedString = track.album.clone().into();
                            let dur: SharedString = format_duration_ms(track.duration_ms).into();

                            let drag_payload = PlaylistDragItem {
                                from_index: idx,
                                title: title.clone(),
                                artist: artist.clone(),
                            };

                            let e_play_row = e_list.clone();
                            let e_ctx = e_list.clone();
                            let e_drop = e_list.clone();
                            let e_rm = e_list.clone();
                            let tracks_snap = Arc::clone(&tracks_vec);
                            let entries_for_ctx = Arc::clone(&entries);

                            div()
                                .id(("pl-row", item_id as usize))
                                .w_full()
                                .h(px(44.0))
                                .px(px(24.0))
                                .border_b_1()
                                .border_color(border_subtle)
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .cursor_pointer()
                                .bg(if is_playing || is_selected {
                                    surface_active
                                } else {
                                    gpui::transparent_black()
                                })
                                .hover(move |s| {
                                    s.bg(if is_playing || is_selected {
                                        surface_active
                                    } else {
                                        surface_hover
                                    })
                                })
                                .on_drag(drag_payload, |item, _, _, cx| {
                                    cx.new(|_| PlaylistDragPreview {
                                        title: item.title.clone(),
                                        artist: item.artist.clone(),
                                    })
                                })
                                .drag_over::<PlaylistDragItem>(move |style, dragged, _, _| {
                                    if dragged.from_index == idx {
                                        style
                                    } else if dragged.from_index < idx {
                                        style.border_b_2().border_color(accent)
                                    } else {
                                        style.border_t_2().border_color(accent)
                                    }
                                })
                                .on_drop::<PlaylistDragItem>(move |dragged, _, cx| {
                                    e_drop.update(cx, |s, cx| {
                                        s.move_playlist_item(
                                            playlist_id,
                                            dragged.from_index,
                                            idx,
                                            cx,
                                        )
                                    });
                                })
                                .on_click(move |ev, _, cx| {
                                    let mods = ev.modifiers();
                                    let ctrl = mods.control || mods.platform;
                                    let shift = mods.shift;
                                    e_play_row.update(cx, |s, cx| {
                                        s.select_track_row(idx, ctrl, shift, tracks_snap.len());
                                        if !ctrl && !shift && ev.click_count() >= 2 {
                                            s.play_tracks_at(&tracks_snap, idx, cx);
                                        } else {
                                            cx.notify();
                                        }
                                    });
                                })
                                .on_mouse_down(MouseButton::Right, move |ev, _, cx| {
                                    e_ctx.update(cx, |s, cx| {
                                        s.prepare_context_menu_selection(
                                            idx,
                                            entries_for_ctx.len(),
                                        );
                                        let selected = s.selected_tracks();
                                        let item_ids = s.selected_playlist_item_ids();
                                        if !selected.is_empty() {
                                            s.context_menu = Some(TrackContextMenu {
                                                tracks: selected,
                                                position: ev.position,
                                                playlist_removal: Some((playlist_id, item_ids)),
                                            });
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(Icon::DragHandle.svg(13.0, text_muted))
                                .child(
                                    div()
                                        .w(px(28.0))
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(if is_playing { accent } else { text_muted })
                                        .child(if is_playing {
                                            crate::views::track_table::render_active_track_indicator(
                                                playback_playing,
                                                position_ms,
                                                accent,
                                            )
                                        } else {
                                            format!("{}", idx + 1).into_any_element()
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(if is_playing {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(if is_playing {
                                                    accent
                                                } else {
                                                    text_primary
                                                })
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
                                        .w(px(180.0))
                                        .text_xs()
                                        .text_color(text_muted)
                                        .truncate()
                                        .child(album),
                                )
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .text_right()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(text_muted)
                                        .child(dur),
                                )
                                .child(
                                    IconButton::new(("pl-rm", item_id as usize), Icon::Trash)
                                        .size(24.0)
                                        .icon_size(12.0)
                                        .on_click(move |_, _, cx| {
                                            e_rm.update(cx, |s, cx| {
                                                s.remove_playlist_item(playlist_id, item_id, cx)
                                            });
                                        }),
                                )
                        })
                        .collect()
                },
            )
            .track_scroll(&state.playlist_list_scroll)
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
