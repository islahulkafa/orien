use crate::state::{AppState, Route};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_ui::{FONT_MONO, Icon, Theme, format_duration_ms};

pub fn palette_total_items(state: &AppState) -> usize {
    state.palette_results.tracks.len()
        + state.palette_results.albums.len()
        + state.palette_results.artists.len()
}

pub fn palette_row_index(state: &AppState, item_index: usize) -> Option<usize> {
    if item_index == 0 {
        return (palette_total_items(state) > 0).then_some(0);
    }
    let tracks_len = state.palette_results.tracks.len();
    let albums_len = state.palette_results.albums.len();
    let artists_len = state.palette_results.artists.len();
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
    let tracks_len = state.palette_results.tracks.len();
    let albums_len = state.palette_results.albums.len();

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
    } else {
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
    let results = &state.palette_results;
    let sel_idx = state.palette_selected_index;

    let mut rows = Vec::new();
    let mut flat_idx = 0_usize;

    if !results.tracks.is_empty() {
        rows.push(
            div()
                .px(px(12.0))
                .py(px(4.0))
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Tracks")
                .into_any_element(),
        );
        for (i, t) in results.tracks.iter().enumerate() {
            let cur_flat = flat_idx;
            flat_idx += 1;
            let is_sel = cur_flat == sel_idx;
            let title: SharedString = t.title.clone().into();
            let sub: SharedString = format!("{} — {}", t.artist, t.album).into();
            let dur: SharedString = format_duration_ms(t.duration_ms).into();
            let e = entity.clone();
            let list_snap = results.tracks.clone();

            rows.push(
                div()
                    .id(("palette-track", i))
                    .h(px(42.0))
                    .px(px(12.0))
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
                            .flex_1()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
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
                            .font_family(FONT_MONO)
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child(dur),
                    )
                    .into_any_element(),
            );
        }
    }

    if !results.albums.is_empty() {
        rows.push(
            div()
                .px(px(12.0))
                .pt(px(8.0))
                .pb(px(4.0))
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Albums")
                .into_any_element(),
        );
        for (i, alb) in results.albums.iter().enumerate() {
            let cur_flat = flat_idx;
            flat_idx += 1;
            let is_sel = cur_flat == sel_idx;
            let title: SharedString = alb.title.clone().into();
            let sub: SharedString = alb.album_artist.clone().into();
            let alb_id = alb.id.clone();
            let e = entity.clone();

            rows.push(
                div()
                    .id(("palette-album", i))
                    .h(px(38.0))
                    .px(px(12.0))
                    .rounded(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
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
                    .child(Icon::Albums.svg(14.0, theme.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(title),
                            )
                            .child(div().text_xs().text_color(theme.text_secondary).child(sub)),
                    )
                    .into_any_element(),
            );
        }
    }

    if !results.artists.is_empty() {
        rows.push(
            div()
                .px(px(12.0))
                .pt(px(8.0))
                .pb(px(4.0))
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Artists")
                .into_any_element(),
        );
        for (i, art) in results.artists.iter().enumerate() {
            let cur_flat = flat_idx;
            flat_idx += 1;
            let is_sel = cur_flat == sel_idx;
            let name: SharedString = art.name.clone().into();
            let art_id = art.id.clone();
            let e = entity.clone();

            rows.push(
                div()
                    .id(("palette-artist", i))
                    .h(px(36.0))
                    .px(px(12.0))
                    .rounded(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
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
                    .child(Icon::Artists.svg(14.0, theme.text_muted))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(name),
                    )
                    .into_any_element(),
            );
        }
    }

    div()
        .id("command-palette-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.45))
        .flex()
        .justify_center()
        .pt(px(80.0))
        .on_click(move |_, _, cx| {
            close_entity.update(cx, |s, cx| {
                s.show_command_palette = false;
                cx.notify();
            });
        })
        .child(
            div()
                .id("command-palette-modal")
                .w(px(560.0))
                .max_h(px(460.0))
                .occlude()
                .rounded(px(8.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border_strong)
                .shadow_lg()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(div().w_full().child(state.palette_input.clone()))
                .child(
                    div()
                        .id("palette-results-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .track_scroll(&state.palette_scroll)
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(rows),
                ),
        )
}
