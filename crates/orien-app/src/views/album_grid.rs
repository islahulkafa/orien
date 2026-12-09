use crate::state::{AppState, Route};
use crate::views::track_table::render_quick_filter_bar;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, uniform_list,
};
use orien_core::{AlbumId, AlbumSort};
use orien_library::ArtSize;
use orien_ui::{Button, FONT_MONO, Icon, IconButton, SegmentButton, SegmentedTray, Theme};

pub fn render_album_grid(
    state: &AppState,
    entity: &Entity<AppState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let surface_base = theme.surface_base;
    let surface_recessed = theme.surface_recessed;
    let surface_hover = theme.surface_hover;
    let border = theme.border_subtle;
    let text_primary = theme.text_primary;
    let text_secondary = theme.text_secondary;
    let text_muted = theme.text_muted;

    let viewport_w: f32 = window.viewport_size().width.into();
    let sidebar_w = 240.0;
    let queue_w = if state.show_queue { 300.0 } else { 0.0 };
    let avail_w = (viewport_w - sidebar_w - queue_w - 48.0).max(240.0);
    let cols = ((avail_w / 200.0).floor() as usize).clamp(2, 8);
    let col_gap = 16.0;
    let tile_size = ((avail_w - col_gap * (cols.saturating_sub(1) as f32)) / cols as f32 - 8.0)
        .floor()
        .max(120.0);
    let total_unfiltered = state.albums.len();
    let albums = state.filtered_albums();
    let total_albums = albums.len();
    let row_count = total_albums.div_ceil(cols);
    let artwork = state.artwork.clone();
    let entity_clone = entity.clone();
    let cur_sort = state.config.album_sort;

    let sort_pill = |id: &'static str,
                     label: &'static str,
                     asc: AlbumSort,
                     desc: AlbumSort,
                     next: AlbumSort| {
        let is_asc = cur_sort == asc;
        let is_desc = cur_sort == desc;
        let active = is_asc || is_desc;
        let e = entity.clone();
        let pill_label: SharedString = if is_asc {
            format!("{label} ↑").into()
        } else if is_desc {
            format!("{label} ↓").into()
        } else {
            label.into()
        };
        SegmentButton::new(id, pill_label, active).on_click(move |_, _, cx| {
            e.update(cx, |s, cx| s.set_album_sort(next, cx));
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
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(text_primary)
                                .child("Albums"),
                        )
                        .child(render_quick_filter_bar(
                            state,
                            entity,
                            total_albums,
                            total_unfiltered,
                            "albums",
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().text_xs().text_color(text_muted).child("Sort"))
                        .child(
                            SegmentedTray::new()
                                .child(sort_pill(
                                    "alb-sort-title",
                                    "Title",
                                    AlbumSort::TitleAsc,
                                    AlbumSort::TitleDesc,
                                    cur_sort.toggle_title(),
                                ))
                                .child(sort_pill(
                                    "alb-sort-artist",
                                    "Artist",
                                    AlbumSort::ArtistAsc,
                                    AlbumSort::ArtistDesc,
                                    cur_sort.toggle_artist(),
                                ))
                                .child(sort_pill(
                                    "alb-sort-year",
                                    "Year",
                                    AlbumSort::YearAsc,
                                    AlbumSort::YearDesc,
                                    cur_sort.toggle_year(),
                                ))
                                .child(sort_pill(
                                    "alb-sort-added",
                                    "Added",
                                    AlbumSort::RecentlyAddedAsc,
                                    AlbumSort::RecentlyAddedDesc,
                                    cur_sort.toggle_added(),
                                ))
                                .child(sort_pill(
                                    "alb-sort-tracks",
                                    "Tracks",
                                    AlbumSort::TracksAsc,
                                    AlbumSort::TracksDesc,
                                    cur_sort.toggle_tracks(),
                                )),
                        ),
                ),
        )
        .child(if albums.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(text_muted)
                .child("No albums indexed yet")
                .into_any_element()
        } else {
            uniform_list("album-grid", row_count, move |range, _win, _cx| {
                range
                    .map(|row_idx| {
                        let start = row_idx * cols;
                        let end = (start + cols).min(albums.len());
                        let mut cards = Vec::with_capacity(cols);
                        for (offset, alb) in albums[start..end].iter().enumerate() {
                            let i = start + offset;
                            let alb_id = alb.id.clone();
                            let e = entity_clone.clone();
                            let art_path = alb
                                .art_hash
                                .as_ref()
                                .map(|h| artwork.path_for(h, ArtSize::Large))
                                .filter(|p| p.exists());

                            let title: SharedString = alb.title.clone().into();
                            let artist: SharedString = alb.album_artist.clone().into();
                            let meta: SharedString = match alb.year {
                                Some(y) => format!("{y} / {} tracks", alb.track_count),
                                None => format!("{} tracks", alb.track_count),
                            }
                            .into();

                            cards.push(
                                div()
                                    .id(("album-card", i))
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(4.0))
                                    .rounded(px(10.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(surface_hover))
                                    .on_click(move |_, _, cx| {
                                        e.update(cx, |s, cx| {
                                            s.set_route(Route::AlbumDetail(alb_id.clone()), cx);
                                        });
                                    })
                                    .child(
                                        div()
                                            .w(px(tile_size))
                                            .h(px(tile_size))
                                            .rounded(px(8.0))
                                            .bg(surface_recessed)
                                            .border_1()
                                            .border_color(border)
                                            .overflow_hidden()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(if let Some(p) = art_path {
                                                img(p)
                                                    .w_full()
                                                    .h_full()
                                                    .rounded(px(8.0))
                                                    .object_fit(gpui::ObjectFit::Cover)
                                                    .into_any_element()
                                            } else {
                                                Icon::Albums
                                                    .svg(36.0, text_muted)
                                                    .into_any_element()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(text_primary)
                                                    .truncate()
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(text_secondary)
                                                    .truncate()
                                                    .child(artist),
                                            )
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(11.0))
                                                    .text_color(text_muted)
                                                    .child(meta),
                                            ),
                                    )
                                    .into_any_element(),
                            );
                        }
                        while cards.len() < cols {
                            cards.push(div().flex_1().min_w_0().into_any_element());
                        }
                        div()
                            .w_full()
                            .px(px(20.0))
                            .py(px(8.0))
                            .flex()
                            .gap(px(16.0))
                            .children(cards)
                    })
                    .collect()
            })
            .flex_1()
            .into_any_element()
        })
}

pub fn render_album_detail(
    state: &AppState,
    entity: &Entity<AppState>,
    album_id: &AlbumId,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let album_opt = state.albums.iter().find(|a| &a.id == album_id);
    let title: SharedString = album_opt
        .map(|a| a.title.clone())
        .unwrap_or_else(|| "Album".to_string())
        .into();
    let artist: SharedString = album_opt
        .map(|a| a.album_artist.clone())
        .unwrap_or_default()
        .into();

    let tracks = state.album_detail_tracks.clone();
    let play_tracks = tracks.clone();
    let add_tracks = tracks.clone();
    let edit_tracks = tracks.clone();
    let alb_title_for_modal = title.clone();
    let back_entity = entity.clone();
    let edit_entity = entity.clone();
    let add_entity = entity.clone();
    let play_entity = entity.clone();

    div()
        .flex_1()
        .h_full()
        .bg(theme.surface_base)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(24.0))
                .py(px(16.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            IconButton::new("back-to-albums", Icon::ChevronLeft)
                                .size(32.0)
                                .icon_size(16.0)
                                .on_click(move |_, _, cx| {
                                    back_entity.update(cx, |s, cx| s.set_route(Route::Albums, cx));
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(20.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(artist),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Button::new("album-edit-tags-btn", "Edit Tags")
                                .compact(true)
                                .on_click(move |_, win, cx| {
                                    let snap = edit_tracks.as_ref().clone();
                                    edit_entity
                                        .update(cx, |s, cx| s.open_album_tag_editor(snap, win, cx));
                                }),
                        )
                        .child(
                            Button::new("album-add-playlist-btn", "Add to Playlist")
                                .compact(true)
                                .on_click(move |_, win, cx| {
                                    let ids: Vec<_> = add_tracks.iter().map(|t| t.id).collect();
                                    let summary = format!(
                                        "Album: {} ({} tracks)",
                                        alb_title_for_modal,
                                        ids.len()
                                    );
                                    add_entity.update(cx, |s, cx| {
                                        s.open_add_to_playlist_modal(ids, summary, win, cx)
                                    });
                                }),
                        )
                        .child(
                            Button::new("play-album-btn", "Play Album")
                                .primary(true)
                                .compact(true)
                                .on_click(move |_, _, cx| {
                                    play_entity.update(cx, |s, cx| {
                                        if !play_tracks.is_empty() {
                                            s.play_tracks_at(&play_tracks, 0, cx);
                                        }
                                    });
                                }),
                        ),
                ),
        )
        .child(crate::views::track_table::render_track_table(
            state,
            entity,
            &tracks,
            "Album Tracks",
            cx,
        ))
}
