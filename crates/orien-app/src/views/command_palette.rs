use crate::state::{AppState, PaletteFilter, Route};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, div, img, px,
};
use orien_library::ArtSize;
use orien_ui::{
    FONT_MONO, Icon, IconButton, SegmentButton, SegmentedTray, Theme, format_duration_ms,
};

fn visible_counts(state: &AppState) -> (usize, usize, usize) {
    let t = state.palette_results.tracks.len();
    let a = state.palette_results.albums.len();
    let r = state.palette_results.artists.len();
    match state.palette_filter {
        PaletteFilter::All => (t, a, r),
        PaletteFilter::Tracks => (t, 0, 0),
        PaletteFilter::Albums => (0, a, 0),
        PaletteFilter::Artists => (0, 0, r),
    }
}

pub fn palette_total_items(state: &AppState) -> usize {
    let (t, a, r) = visible_counts(state);
    t + a + r
}

pub fn palette_row_index(state: &AppState, item_index: usize) -> Option<usize> {
    let (tracks_len, albums_len, artists_len) = visible_counts(state);
    if tracks_len + albums_len + artists_len == 0 {
        return None;
    }
    if item_index == 0 {
        return Some(0);
    }

    let mut row_offset = 0_usize;
    let mut remaining = item_index;

    if tracks_len > 0 {
        row_offset += 1;
        if remaining < tracks_len {
            return Some(row_offset + remaining);
        }
        row_offset += tracks_len;
        remaining -= tracks_len;
    }
    if albums_len > 0 {
        row_offset += 1;
        if remaining < albums_len {
            return Some(row_offset + remaining);
        }
        row_offset += albums_len;
        remaining -= albums_len;
    }
    if artists_len > 0 && remaining < artists_len {
        row_offset += 1;
        return Some(row_offset + remaining);
    }
    None
}

pub fn activate_palette_index(
    state: &mut AppState,
    index: usize,
    cx: &mut gpui::Context<AppState>,
) {
    let (tracks_len, albums_len, artists_len) = visible_counts(state);

    if index < tracks_len {
        let snap = state.palette_results.tracks.clone();
        state.play_tracks_at(&snap, index, cx);
        state.show_command_palette = false;
        cx.notify();
    } else if index < tracks_len + albums_len {
        let alb_idx = index - tracks_len;
        if let Some(alb) = state.palette_results.albums.get(alb_idx).cloned() {
            state.set_route(Route::AlbumDetail(alb.id), cx);
            state.show_command_palette = false;
            cx.notify();
        }
    } else if index < tracks_len + albums_len + artists_len {
        let art_idx = index - tracks_len - albums_len;
        if let Some(art) = state.palette_results.artists.get(art_idx).cloned() {
            state.set_route(Route::ArtistDetail(art.id), cx);
            state.show_command_palette = false;
            cx.notify();
        }
    }
}

pub fn render_command_palette(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let close_entity = entity.clone();
    let e_clear = entity.clone();
    let results = &state.palette_results;
    let sel_idx = state.palette_selected_index;
    let (show_tracks, show_albums, show_artists) = visible_counts(state);
    let total_visible = show_tracks + show_albums + show_artists;
    let has_query = !state.palette_input.read(cx).text().trim().is_empty();

    let mut rows = Vec::new();
    let mut flat_idx = 0_usize;

    let section_header = |title: &'static str, count: usize, top_pad: f32| {
        div()
            .px(px(10.0))
            .pt(px(top_pad))
            .pb(px(4.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_muted)
                    .child(title),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(theme.text_muted)
                    .child(format!("{count}")),
            )
            .into_any_element()
    };

    if show_tracks > 0 {
        rows.push(section_header("Tracks", show_tracks, 2.0));
        for (i, t) in results.tracks.iter().enumerate() {
            let cur_flat = flat_idx;
            flat_idx += 1;
            let is_sel = cur_flat == sel_idx;
            let title: SharedString = t.title.clone().into();
            let sub: SharedString = format!("{} / {}", t.artist, t.album).into();
            let dur: SharedString = format_duration_ms(t.duration_ms).into();
            let art_path = state.artwork_path_for(t, ArtSize::Small);
            let tid = t.id;
            let e = entity.clone();
            let e_next = entity.clone();
            let e_queue = entity.clone();
            let list_snap = results.tracks.clone();

            rows.push(
                div()
                    .id(("palette-track", i))
                    .h(px(48.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .bg(if is_sel {
                        theme.surface_active
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(move |_, _, cx| {
                        e.update(cx, |s, cx| {
                            s.play_tracks_at(&list_snap, i, cx);
                            s.show_command_palette = false;
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .rounded(px(6.0))
                            .bg(theme.surface_recessed)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(p) = art_path {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded(px(6.0))
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                Icon::Tracks.svg(14.0, theme.text_muted).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(sub),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .flex_shrink_0()
                            .child(
                                IconButton::new(("palette-next", i), Icon::Next)
                                    .size(24.0)
                                    .icon_size(12.0)
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        e_next.update(cx, |s, cx| {
                                            s.play_next_tracks(&[tid], cx);
                                        });
                                    }),
                            )
                            .child(
                                IconButton::new(("palette-queue", i), Icon::Queue)
                                    .size(24.0)
                                    .icon_size(12.0)
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        e_queue.update(cx, |s, cx| {
                                            s.enqueue_tracks(&[tid], cx);
                                        });
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_right()
                                    .font_family(FONT_MONO)
                                    .text_size(px(11.0))
                                    .text_color(theme.text_muted)
                                    .child(dur),
                            ),
                    )
                    .into_any_element(),
            );
        }
    }

    if show_albums > 0 {
        let top_pad = if show_tracks > 0 { 8.0 } else { 2.0 };
        rows.push(section_header("Albums", show_albums, top_pad));
        for (i, alb) in results.albums.iter().enumerate() {
            let cur_flat = flat_idx;
            flat_idx += 1;
            let is_sel = cur_flat == sel_idx;
            let title: SharedString = alb.title.clone().into();
            let sub: SharedString = alb.album_artist.clone().into();
            let meta: SharedString = match alb.year {
                Some(y) => format!("{y} / {} tracks", alb.track_count),
                None => format!("{} tracks", alb.track_count),
            }
            .into();
            let art_path = alb
                .art_hash
                .as_ref()
                .map(|h| state.artwork.path_for(h, ArtSize::Small))
                .filter(|p| p.exists());
            let alb_id = alb.id.clone();
            let e = entity.clone();

            rows.push(
                div()
                    .id(("palette-album", i))
                    .h(px(48.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .bg(if is_sel {
                        theme.surface_active
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(move |_, _, cx| {
                        e.update(cx, |s, cx| {
                            s.set_route(Route::AlbumDetail(alb_id.clone()), cx);
                            s.show_command_palette = false;
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .rounded(px(6.0))
                            .bg(theme.surface_recessed)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(p) = art_path {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded(px(6.0))
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                Icon::Albums.svg(14.0, theme.text_muted).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(sub),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(FONT_MONO)
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child(meta),
                    )
                    .into_any_element(),
            );
        }
    }

    if show_artists > 0 {
        let top_pad = if show_tracks > 0 || show_albums > 0 {
            8.0
        } else {
            2.0
        };
        rows.push(section_header("Artists", show_artists, top_pad));
        for (i, art) in results.artists.iter().enumerate() {
            let cur_flat = flat_idx;
            flat_idx += 1;
            let is_sel = cur_flat == sel_idx;
            let name: SharedString = art.name.clone().into();
            let meta: SharedString =
                format!("{} albums / {} tracks", art.album_count, art.track_count).into();
            let art_path = art
                .art_hash
                .as_ref()
                .map(|h| state.artwork.path_for(h, ArtSize::Small))
                .filter(|p| p.exists());
            let art_id = art.id.clone();
            let e = entity.clone();

            rows.push(
                div()
                    .id(("palette-artist", i))
                    .h(px(44.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .bg(if is_sel {
                        theme.surface_active
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(move |_, _, cx| {
                        e.update(cx, |s, cx| {
                            s.set_route(Route::ArtistDetail(art_id.clone()), cx);
                            s.show_command_palette = false;
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(theme.surface_recessed)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(p) = art_path {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded_full()
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                Icon::Artists.svg(14.0, theme.text_muted).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(FONT_MONO)
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child(meta),
                    )
                    .into_any_element(),
            );
        }
    }

    let filter_label = |f: PaletteFilter| -> SharedString {
        let count = match f {
            PaletteFilter::All => {
                results.tracks.len() + results.albums.len() + results.artists.len()
            }
            PaletteFilter::Tracks => results.tracks.len(),
            PaletteFilter::Albums => results.albums.len(),
            PaletteFilter::Artists => results.artists.len(),
        };
        if count > 0 {
            format!("{} ({count})", f.label()).into()
        } else {
            f.label().into()
        }
    };

    let keycap = |keys: &'static str, desc: &'static str| {
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(theme.surface_recessed)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(theme.text_secondary)
                    .child(keys),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.text_muted)
                    .child(desc),
            )
    };

    div()
        .id("command-palette-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.5))
        .flex()
        .justify_center()
        .pt(px(72.0))
        .on_click(move |_, _, cx| {
            close_entity.update(cx, |s, cx| {
                s.show_command_palette = false;
                cx.notify();
            });
        })
        .child(
            div()
                .id("command-palette-modal")
                .w(px(640.0))
                .max_h(px(520.0))
                .occlude()
                .rounded(px(12.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border_strong)
                .shadow_lg()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(state.palette_input.clone()))
                        .when(has_query, |el| {
                            el.child(
                                IconButton::new("palette-clear-btn", Icon::Close)
                                    .size(28.0)
                                    .icon_size(13.0)
                                    .on_click(move |_, win, cx| {
                                        e_clear.update(cx, |s, cx| {
                                            s.palette_input.update(cx, |inp, cx| {
                                                inp.clear(win, cx);
                                            });
                                        });
                                    }),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(SegmentedTray::new().children(
                            PaletteFilter::ALL.into_iter().enumerate().map(|(idx, f)| {
                                let e = entity.clone();
                                SegmentButton::new(
                                    ("palette-filter", idx),
                                    filter_label(f),
                                    state.palette_filter == f,
                                )
                                .on_click(move |_, _, cx| {
                                    e.update(cx, |s, cx| s.set_palette_filter(f, cx));
                                })
                            }),
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(format!("{total_visible} results")),
                        ),
                )
                .child(if rows.is_empty() {
                    div()
                        .h(px(180.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .child(Icon::Search.svg(22.0, theme.text_muted))
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.text_muted)
                                .child(if has_query {
                                    "No matching items in this category"
                                } else {
                                    "Type to search tracks, albums, and artists"
                                }),
                        )
                        .into_any_element()
                } else {
                    div()
                        .id("palette-results-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .track_scroll(&state.palette_scroll)
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(rows)
                        .into_any_element()
                })
                .child(
                    div()
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(keycap("Up/Down", "Navigate"))
                                .child(keycap("Tab", "Category"))
                                .child(keycap("Enter", "Play / Open")),
                        )
                        .child(keycap("Esc", "Close")),
                ),
        )
}

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}
