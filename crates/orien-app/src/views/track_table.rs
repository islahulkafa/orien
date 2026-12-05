use crate::state::{AppState, TrackContextMenu};
use gpui::{
    AnyElement, App, Entity, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px, uniform_list,
};
use orien_core::{PlaybackState, Track, TrackId};
use orien_library::TrackSort;
use orien_ui::{Button, Icon, IconButton, Theme, format_duration_ms};
use std::sync::Arc;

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
                .text_xs()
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
    let show_quick_filter = state.route_supports_quick_filter();
    let total_unfiltered = tracks.len();
    let filtered = if show_quick_filter {
        state.filtered_tracks(tracks)
    } else {
        Arc::clone(tracks)
    };
    let track_count = filtered.len();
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
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_lg()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(text_primary)
                        .child(title.into()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .when(show_quick_filter, |el| {
                            el.child(render_quick_filter_bar(
                                state,
                                entity,
                                track_count,
                                total_unfiltered,
                                "tracks",
                                cx,
                            ))
                        })
                        .when(!show_quick_filter, |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(text_muted)
                                    .child(format!("{track_count} tracks")),
                            )
                        })
                        .when(track_count > 0, |el| {
                            el.child(
                                Button::new("tracks-shuffle-btn", "Shuffle")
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
                        .text_xs()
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
                .child(div().w(px(52.0)).flex_shrink_0().child(header_sort(
                    "Time",
                    TrackSort::DurationAsc,
                    TrackSort::DurationDesc,
                    false,
                    false,
                    true,
                )))
                .child(div().w(px(26.0)).flex_shrink_0()),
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
                            let is_selected = selected_idx == Some(idx);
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
                            let track_for_ctx = t.clone();

                            let row_bg = if is_playing || is_selected {
                                surface_active
                            } else {
                                gpui::transparent_black()
                            };

                            div()
                                .id(("track-row", idx))
                                .w_full()
                                .h(px(36.0))
                                .px(px(20.0))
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
                                .on_click(move |ev, _, cx| {
                                    row_entity.update(cx, |s, cx| {
                                        s.selected_track_index = Some(idx);
                                        if ev.click_count() >= 2 {
                                            s.play_tracks_at(&tracks_for_play, idx, cx);
                                        } else {
                                            cx.notify();
                                        }
                                    });
                                })
                                .on_mouse_down(MouseButton::Right, move |ev, _, cx| {
                                    ctx_entity.update(cx, |s, cx| {
                                        s.selected_track_index = Some(idx);
                                        s.context_menu = Some(TrackContextMenu {
                                            track: track_for_ctx.clone(),
                                            position: ev.position,
                                        });
                                        cx.notify();
                                    });
                                })
                                .child(
                                    div()
                                        .w(px(32.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .text_xs()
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
                                        .text_xs()
                                        .text_color(text_muted)
                                        .truncate()
                                        .child(badge_str),
                                )
                                .child(
                                    div()
                                        .w(px(52.0))
                                        .flex_shrink_0()
                                        .text_right()
                                        .text_xs()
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
                                    .size(26.0)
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
