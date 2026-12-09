use crate::state::{AppState, Route, TrackContextMenu};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px, uniform_list,
};
use orien_core::{PlaybackState, PlaylistId, Track, TrackId};
use orien_library::TrackSort;
use orien_ui::{Button, FONT_MONO, Icon, IconButton, Theme, format_duration_ms};
use std::sync::Arc;

#[derive(Clone)]
pub struct TrackDragPayload {
    pub track_ids: Vec<TrackId>,
    pub label: SharedString,
    pub subtitle: SharedString,
}

struct TrackDragPreview {
    label: SharedString,
    subtitle: SharedString,
}

impl Render for TrackDragPreview {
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
                    .child(self.label.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .truncate()
                    .child(self.subtitle.clone()),
            )
    }
}

pub(crate) fn render_selection_action_bar(
    _state: &AppState,
    entity: &Entity<AppState>,
    selected: &[Track],
    playlist_context: Option<(PlaylistId, Vec<i64>)>,
    cx: &App,
) -> gpui::Div {
    let theme = Theme::get(cx);
    let count = selected.len();
    let all_fav = !selected.is_empty() && selected.iter().all(|t| t.is_favorite);
    let ids: Vec<TrackId> = selected.iter().map(|t| t.id).collect();
    let tracks_play = selected.to_vec();
    let tracks_tags = selected.to_vec();
    let tracks_loud = selected.to_vec();
    let summary: SharedString = format!("{count} tracks selected").into();

    let e_play = entity.clone();
    let e_next = entity.clone();
    let e_q = entity.clone();
    let e_pl = entity.clone();
    let e_fav = entity.clone();
    let e_tags = entity.clone();
    let e_loud = entity.clone();
    let e_rm = entity.clone();
    let e_clear = entity.clone();

    let ids_next = ids.clone();
    let ids_q = ids.clone();
    let ids_pl = ids.clone();
    let ids_fav = ids;

    div()
        .w_full()
        .px(px(24.0))
        .py(px(8.0))
        .bg(theme.surface_elevated)
        .border_b_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .bg(theme.surface_recessed)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(format!("{count} selected")),
                )
                .child(
                    Button::new("sel-play-btn", "Play")
                        .primary(true)
                        .compact(true)
                        .icon(Icon::Play)
                        .on_click(move |_, _, cx| {
                            e_play.update(cx, |s, cx| s.play_selected_tracks(&tracks_play, cx));
                        }),
                )
                .child(
                    Button::new("sel-next-btn", "Play Next")
                        .compact(true)
                        .icon(Icon::Next)
                        .on_click(move |_, _, cx| {
                            e_next.update(cx, |s, cx| s.play_next_tracks(&ids_next, cx));
                        }),
                )
                .child(
                    Button::new("sel-queue-btn", "Queue")
                        .compact(true)
                        .icon(Icon::Queue)
                        .on_click(move |_, _, cx| {
                            e_q.update(cx, |s, cx| s.enqueue_tracks(&ids_q, cx));
                        }),
                )
                .child(
                    Button::new("sel-pl-btn", "Add to Playlist")
                        .compact(true)
                        .icon(Icon::Playlist)
                        .on_click(move |_, win, cx| {
                            let s_text = summary.to_string();
                            e_pl.update(cx, |s, cx| {
                                s.open_add_to_playlist_modal(ids_pl.clone(), s_text, win, cx)
                            });
                        }),
                )
                .child(
                    Button::new(
                        "sel-fav-btn",
                        if all_fav { "Unfavorite" } else { "Favorite" },
                    )
                    .compact(true)
                    .icon(if all_fav {
                        Icon::HeartFilled
                    } else {
                        Icon::Heart
                    })
                    .on_click(move |_, _, cx| {
                        e_fav.update(cx, |s, cx| s.set_favorites_batch(&ids_fav, !all_fav, cx));
                    }),
                )
                .child(
                    Button::new("sel-tags-btn", "Edit Tags")
                        .compact(true)
                        .icon(Icon::Edit)
                        .on_click(move |_, win, cx| {
                            e_tags.update(cx, |s, cx| {
                                s.open_selection_tag_editor(tracks_tags.clone(), win, cx)
                            });
                        }),
                )
                .child(
                    Button::new("sel-loudness-btn", "Loudness")
                        .compact(true)
                        .icon(Icon::Spectrum)
                        .on_click(move |_, _, cx| {
                            e_loud.update(cx, |s, cx| {
                                s.analyze_tracks_loudness(tracks_loud.clone(), cx)
                            });
                        }),
                )
                .when_some(playlist_context, |el, (pid, item_ids)| {
                    el.child(
                        Button::new("sel-pl-rm-btn", "Remove")
                            .compact(true)
                            .icon(Icon::Trash)
                            .on_click(move |_, _, cx| {
                                e_rm.update(cx, |s, cx| {
                                    s.remove_playlist_items(pid, item_ids.clone(), cx)
                                });
                            }),
                    )
                }),
        )
        .child(
            Button::new("sel-clear-btn", "Clear")
                .compact(true)
                .icon(Icon::Close)
                .on_click(move |_, _, cx| {
                    e_clear.update(cx, |s, cx| {
                        s.clear_track_selection();
                        cx.notify();
                    });
                }),
        )
}

pub(crate) fn render_quick_filter_bar(
    state: &AppState,
    entity: &Entity<AppState>,
    matched: usize,
    total: usize,
    noun: &'static str,
    cx: &App,
) -> gpui::Div {
    let theme = Theme::get(cx);
    let has_filter = !state.view_filter_query.trim().is_empty();
    let count_text: SharedString = if has_filter {
        format!("{matched} of {total} {noun}").into()
    } else {
        format!("{total} {noun}").into()
    };
    let e_clear = entity.clone();

    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(11.0))
                .text_color(theme.text_muted)
                .child(count_text),
        )
        .child(div().w(px(210.0)).child(state.view_filter_input.clone()))
        .when(has_filter, |el| {
            el.child(
                IconButton::new("quick-filter-clear", Icon::Close)
                    .size(24.0)
                    .icon_size(12.0)
                    .on_click(move |_, _, cx| {
                        e_clear.update(cx, |s, cx| s.clear_view_filter(cx));
                    }),
            )
        })
}

pub fn render_track_table(
    state: &AppState,
    entity: &Entity<AppState>,
    tracks: &Arc<Vec<Track>>,
    title: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let text_primary = theme.text_primary;
    let text_secondary = theme.text_secondary;
    let text_muted = theme.text_muted;
    let border = theme.border_subtle;
    let surface_base = theme.surface_base;
    let surface_hover = theme.surface_hover;
    let surface_active = theme.surface_active;
    let accent = theme.accent_primary;

    let active_id: Option<TrackId> = state.active_track.as_ref().map(|t| t.id);
    let playback_playing = state.playback_state == PlaybackState::Playing;
    let position_ms = state.position_ms;
    let selected_idx = state.selected_track_index;
    let selected_indices = state.selected_track_indices.clone();
    let multi_selected = selected_indices.len() >= 2;
    let show_quick_filter = state.route_supports_quick_filter();
    let show_quick_filter_bar = show_quick_filter && !matches!(state.route, Route::Folders);
    let total_unfiltered = tracks.len();
    let filtered = if show_quick_filter {
        state.filtered_tracks(tracks)
    } else {
        Arc::clone(tracks)
    };
    let track_count = filtered.len();
    let selected_bar_tracks: Vec<Track> = if multi_selected {
        selected_indices
            .iter()
            .filter_map(|&i| filtered.get(i).cloned())
            .collect()
    } else {
        Vec::new()
    };
    let selected_drag_ids: Arc<Vec<TrackId>> =
        Arc::new(selected_bar_tracks.iter().map(|t| t.id).collect());
    let tracks_arc = Arc::clone(&filtered);
    let tracks_for_shuffle = Arc::clone(&filtered);
    let entity_for_list = entity.clone();
    let e_shuffle = entity.clone();
    let e_empty_add = entity.clone();

    let header_sort = |label: &'static str,
                       asc: TrackSort,
                       desc: TrackSort,
                       default_asc: bool,
                       flex_grow: bool,
                       align_right: bool| {
        let e = entity.clone();
        let is_asc = state.sort == asc;
        let is_desc = state.sort == desc;
        let is_cur = is_asc || is_desc;
        let next_sort = if default_asc {
            if is_asc {
                desc
            } else if is_desc {
                TrackSort::default()
            } else {
                asc
            }
        } else if is_desc {
            asc
        } else if is_asc {
            TrackSort::default()
        } else {
            desc
        };
        let col_color = if is_cur { text_primary } else { text_muted };
        div()
            .id(("sort-col", asc as u64))
            .when(flex_grow, |d| d.flex_1().min_w_0())
            .flex()
            .items_center()
            .when(align_right, |d| d.justify_end())
            .gap(px(4.0))
            .cursor_pointer()
            .text_xs()
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(col_color)
            .on_click(move |_, _, cx| {
                e.update(cx, |s, cx| {
                    s.sort = next_sort;
                    s.clear_track_selection();
                    s.reload_library_async(cx);
                    cx.notify();
                });
            })
            .child(label)
            .when(is_cur, |d| {
                d.child(
                    if is_asc {
                        Icon::ChevronUp
                    } else {
                        Icon::ChevronDown
                    }
                    .svg(12.0, col_color),
                )
            })
    };

    div()
        .flex_1()
        .h_full()
        .bg(surface_base)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px(px(24.0))
                .py(px(16.0))
                .border_b_1()
                .border_color(border)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(text_primary)
                        .child(title.into()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .when(show_quick_filter_bar, |el| {
                            el.child(render_quick_filter_bar(
                                state,
                                entity,
                                track_count,
                                total_unfiltered,
                                "tracks",
                                cx,
                            ))
                        })
                        .when(!show_quick_filter_bar, |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(11.0))
                                    .text_color(text_muted)
                                    .child(format!("{track_count} tracks")),
                            )
                        })
                        .when(track_count > 0, |el| {
                            el.child(
                                Button::new("tracks-shuffle-btn", "Shuffle")
                                    .compact(true)
                                    .icon(Icon::Shuffle)
                                    .on_click(move |_, _, cx| {
                                        e_shuffle.update(cx, |s, cx| {
                                            s.shuffle_play_tracks(&tracks_for_shuffle, cx);
                                        });
                                    }),
                            )
                        }),
                ),
        )
        .when(selected_bar_tracks.len() >= 2, |el| {
            el.child(render_selection_action_bar(
                state,
                entity,
                &selected_bar_tracks,
                None,
                cx,
            ))
        })
        .child(
            div()
                .w_full()
                .h(px(32.0))
                .px(px(24.0))
                .border_b_1()
                .border_color(border)
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(32.0))
                        .flex_shrink_0()
                        .text_right()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(text_muted)
                        .child("#"),
                )
                .child(header_sort(
                    "Title",
                    TrackSort::TitleAsc,
                    TrackSort::TitleDesc,
                    true,
                    true,
                    false,
                ))
                .child(div().w(px(160.0)).flex_shrink_0().child(header_sort(
                    "Artist",
                    TrackSort::ArtistAsc,
                    TrackSort::ArtistDesc,
                    true,
                    false,
                    false,
                )))
                .child(div().w(px(180.0)).flex_shrink_0().child(header_sort(
                    "Album",
                    TrackSort::AlbumAsc,
                    TrackSort::AlbumDesc,
                    true,
                    false,
                    false,
                )))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(text_muted)
                        .child("Format"),
                )
                .child(div().w(px(56.0)).flex_shrink_0().child(header_sort(
                    "Time",
                    TrackSort::DurationAsc,
                    TrackSort::DurationDesc,
                    false,
                    false,
                    true,
                )))
                .child(div().w(px(28.0)).flex_shrink_0()),
        )
        .child(if tracks_arc.is_empty() {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .text_color(text_muted)
                        .child("No tracks yet"),
                )
                .when(state.config.library_roots.is_empty(), |el| {
                    el.child(
                        Button::new("empty-add-folder", "Add Music Folder")
                            .primary(true)
                            .on_click(move |_, _, cx| {
                                e_empty_add.update(cx, |s, cx| s.add_music_folder(cx));
                            }),
                    )
                })
                .into_any_element()
        } else {
            uniform_list(
                "track-virtual-list",
                track_count,
                move |range, _win, _cx| {
                    range
                        .map(|idx| {
                            let t = &tracks_arc[idx];
                            let is_playing = active_id == Some(t.id);
                            let is_selected =
                                selected_indices.contains(&idx) || selected_idx == Some(idx);
                            let num_str: SharedString = t
                                .track_number
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| format!("{}", idx + 1))
                                .into();
                            let title_str: SharedString = t.title.clone().into();
                            let artist_str: SharedString = t.artist.clone().into();
                            let album_str: SharedString = t.album.clone().into();
                            let badge_str: SharedString = t.format_badge().into();
                            let dur_str: SharedString = format_duration_ms(t.duration_ms).into();
                            let is_fav = t.is_favorite;
                            let tid = t.id;

                            let row_entity = entity_for_list.clone();
                            let ctx_entity = entity_for_list.clone();
                            let fav_entity = entity_for_list.clone();
                            let tracks_for_play = Arc::clone(&tracks_arc);
                            let tracks_for_ctx = Arc::clone(&tracks_arc);

                            let drag_payload = if selected_drag_ids.len() >= 2
                                && selected_indices.contains(&idx)
                            {
                                TrackDragPayload {
                                    track_ids: selected_drag_ids.as_ref().clone(),
                                    label: format!("{} tracks", selected_drag_ids.len()).into(),
                                    subtitle: "Drop onto a playlist or queue".into(),
                                }
                            } else {
                                TrackDragPayload {
                                    track_ids: vec![tid],
                                    label: title_str.clone(),
                                    subtitle: artist_str.clone(),
                                }
                            };

                            let row_bg = if is_playing || is_selected {
                                surface_active
                            } else {
                                gpui::transparent_black()
                            };

                            div()
                                .id(("track-row", idx))
                                .w_full()
                                .h(px(40.0))
                                .px(px(24.0))
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .border_b_1()
                                .border_color(border.opacity(0.45))
                                .bg(row_bg)
                                .hover(move |s| {
                                    s.bg(if is_playing || is_selected {
                                        surface_active
                                    } else {
                                        surface_hover
                                    })
                                })
                                .cursor_pointer()
                                .on_drag(drag_payload, |item, _, _, cx| {
                                    cx.new(|_| TrackDragPreview {
                                        label: item.label.clone(),
                                        subtitle: item.subtitle.clone(),
                                    })
                                })
                                .on_click(move |ev, _, cx| {
                                    let mods = ev.modifiers();
                                    let ctrl = mods.control || mods.platform;
                                    let shift = mods.shift;
                                    row_entity.update(cx, |s, cx| {
                                        s.select_track_row(idx, ctrl, shift, tracks_for_play.len());
                                        if !ctrl && !shift && ev.click_count() >= 2 {
                                            s.play_tracks_at(&tracks_for_play, idx, cx);
                                        } else {
                                            cx.notify();
                                        }
                                    });
                                })
                                .on_mouse_down(MouseButton::Right, move |ev, _, cx| {
                                    ctx_entity.update(cx, |s, cx| {
                                        s.prepare_context_menu_selection(idx, tracks_for_ctx.len());
                                        let selected = s.selected_tracks();
                                        if !selected.is_empty() {
                                            s.context_menu = Some(TrackContextMenu {
                                                tracks: selected,
                                                position: ev.position,
                                                playlist_removal: None,
                                            });
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(
                                    div()
                                        .w(px(32.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(if is_playing { accent } else { text_muted })
                                        .child(if is_playing {
                                            render_active_track_indicator(
                                                playback_playing,
                                                position_ms,
                                                accent,
                                            )
                                        } else {
                                            num_str.into_any_element()
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_sm()
                                        .font_weight(if is_playing {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if is_playing { accent } else { text_primary })
                                        .truncate()
                                        .child(title_str),
                                )
                                .child(
                                    div()
                                        .w(px(160.0))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_color(text_secondary)
                                        .truncate()
                                        .child(artist_str),
                                )
                                .child(
                                    div()
                                        .w(px(180.0))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_color(text_secondary)
                                        .truncate()
                                        .child(album_str),
                                )
                                .child(
                                    div()
                                        .w(px(96.0))
                                        .flex_shrink_0()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(text_muted)
                                        .truncate()
                                        .child(badge_str),
                                )
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .flex_shrink_0()
                                        .text_right()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(text_muted)
                                        .child(dur_str),
                                )
                                .child(
                                    IconButton::new(
                                        ("row-fav", idx),
                                        if is_fav {
                                            Icon::HeartFilled
                                        } else {
                                            Icon::Heart
                                        },
                                    )
                                    .size(28.0)
                                    .icon_size(13.0)
                                    .active(is_fav)
                                    .on_click(
                                        move |_, _, cx| {
                                            fav_entity
                                                .update(cx, |s, cx| s.toggle_favorite(tid, cx));
                                        },
                                    ),
                                )
                        })
                        .collect()
                },
            )
            .track_scroll(&state.track_list_scroll)
            .flex_1()
            .into_any_element()
        })
}

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }

    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        if let Some(v) = opt { f(self, v) } else { self }
    }
}

impl<T> WhenExt for T {}

pub fn render_active_track_indicator(
    is_playing: bool,
    position_ms: u64,
    accent: Hsla,
) -> AnyElement {
    if !is_playing {
        return Icon::Pause.svg(12.0, accent).into_any_element();
    }

    let phase = (position_ms as f32) * 0.008;
    let bar_h = |offset: f32| -> f32 { 3.0 + 9.0 * (0.5 + 0.5 * (phase + offset).sin()) };

    div()
        .h(px(13.0))
        .flex()
        .items_end()
        .gap(px(2.0))
        .child(
            div()
                .w(px(2.5))
                .h(px(bar_h(0.0)))
                .rounded(px(1.0))
                .bg(accent),
        )
        .child(
            div()
                .w(px(2.5))
                .h(px(bar_h(2.1)))
                .rounded(px(1.0))
                .bg(accent),
        )
        .child(
            div()
                .w(px(2.5))
                .h(px(bar_h(4.2)))
                .rounded(px(1.0))
                .bg(accent),
        )
        .into_any_element()
}
