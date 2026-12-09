use crate::state::{AppState, Route};
use crate::views::track_table::render_quick_filter_bar;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, uniform_list,
};
use orien_core::{ArtistId, ArtistSort};
use orien_library::ArtSize;
use orien_ui::{
    Button, FONT_MONO, Icon, IconButton, SegmentButton, SegmentedTray, Theme, format_duration_ms,
};

pub fn render_artist_grid(
    state: &AppState,
    entity: &Entity<AppState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let surface_base = theme.surface_base;
    let surface_elevated = theme.surface_elevated;
    let surface_hover = theme.surface_hover;
    let border = theme.border_subtle;
    let text_primary = theme.text_primary;
    let text_muted = theme.text_muted;
    let text_secondary = theme.text_secondary;

    let viewport_w: f32 = window.viewport_size().width.into();
    let sidebar_w = 240.0;
    let queue_w = if state.show_queue { 300.0 } else { 0.0 };
    let avail_w = (viewport_w - sidebar_w - queue_w - 48.0).max(240.0);
    let cols = ((avail_w / 195.0).floor() as usize).clamp(2, 8);
    let avatar_size = ((avail_w - 16.0 * (cols.saturating_sub(1) as f32)) / cols as f32 * 0.72)
        .floor()
        .clamp(96.0, 144.0);

    let total_unfiltered = state.artists.len();
    let artists = state.filtered_artists();
    let total_artists = artists.len();
    let row_count = total_artists.div_ceil(cols);
    let artwork = state.artwork.clone();
    let entity_clone = entity.clone();
    let cur_sort = state.config.artist_sort;

    let sort_pill = |id: &'static str,
                     label: &'static str,
                     asc: ArtistSort,
                     desc: ArtistSort,
                     next: ArtistSort| {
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
            e.update(cx, |s, cx| s.set_artist_sort(next, cx));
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
                                .child("Artists"),
                        )
                        .child(render_quick_filter_bar(
                            state,
                            entity,
                            total_artists,
                            total_unfiltered,
                            "artists",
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
                                    "art-sort-name",
                                    "Name",
                                    ArtistSort::NameAsc,
                                    ArtistSort::NameDesc,
                                    cur_sort.toggle_name(),
                                ))
                                .child(sort_pill(
                                    "art-sort-albums",
                                    "Albums",
                                    ArtistSort::AlbumsAsc,
                                    ArtistSort::AlbumsDesc,
                                    cur_sort.toggle_albums(),
                                ))
                                .child(sort_pill(
                                    "art-sort-tracks",
                                    "Tracks",
                                    ArtistSort::TracksAsc,
                                    ArtistSort::TracksDesc,
                                    cur_sort.toggle_tracks(),
                                )),
                        ),
                ),
        )
        .child(if artists.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(text_muted)
                .child("No artists indexed yet.")
                .into_any_element()
        } else {
            uniform_list("artist-grid", row_count, move |range, _win, _cx| {
                range
                    .map(|row_idx| {
                        let start = row_idx * cols;
                        let end = (start + cols).min(artists.len());
                        let mut cards = Vec::with_capacity(cols);
                        for (offset, art) in artists[start..end].iter().enumerate() {
                            let i = start + offset;
                            let art_id = art.id.clone();
                            let e = entity_clone.clone();
                            let art_path = art
                                .art_hash
                                .as_ref()
                                .map(|h| artwork.path_for(h, ArtSize::Large))
                                .filter(|p| p.exists());

                            let name: SharedString = art.name.clone().into();
                            let initials: SharedString = artist_initials(&art.name).into();
                            let album_label = if art.album_count == 1 {
                                "1 album".to_string()
                            } else {
                                format!("{} albums", art.album_count)
                            };
                            let track_label = if art.track_count == 1 {
                                "1 track".to_string()
                            } else {
                                format!("{} tracks", art.track_count)
                            };
                            let meta: SharedString =
                                format!("{album_label} / {track_label}").into();

                            cards.push(
                                div()
                                    .id(("artist-card", i))
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(8.0))
                                    .rounded(px(12.0))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(surface_hover))
                                    .on_click(move |_, _, cx| {
                                        e.update(cx, |s, cx| {
                                            s.set_route(Route::ArtistDetail(art_id.clone()), cx);
                                        });
                                    })
                                    .child(
                                        div()
                                            .w(px(avatar_size))
                                            .h(px(avatar_size))
                                            .rounded_full()
                                            .bg(surface_elevated)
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
                                                    .rounded_full()
                                                    .object_fit(gpui::ObjectFit::Cover)
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .text_2xl()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(text_secondary)
                                                    .child(initials)
                                                    .into_any_element()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_center()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(text_primary)
                                                    .truncate()
                                                    .child(name),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_center()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(11.0))
                                                    .text_color(text_muted)
                                                    .truncate()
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

pub fn render_artist_detail(
    state: &AppState,
    entity: &Entity<AppState>,
    artist_id: &ArtistId,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let artist_opt = state.artists.iter().find(|a| &a.id == artist_id);
    let name: SharedString = artist_opt
        .map(|a| a.name.clone())
        .unwrap_or_else(|| artist_id.0.clone())
        .into();
    let initials: SharedString = artist_initials(&artist_id.0).into();
    let art_path = artist_opt
        .and_then(|a| a.art_hash.as_ref())
        .map(|h| state.artwork.path_for(h, ArtSize::Large))
        .filter(|p| p.exists());

    let stats: SharedString = if let Some(a) = artist_opt {
        format!(
            "{} albums / {} tracks / {}",
            a.album_count,
            a.track_count,
            format_duration_ms(a.total_duration_ms)
        )
        .into()
    } else {
        "".into()
    };

    let tracks = state.artist_tracks.clone();
    let play_tracks = tracks.clone();
    let shuffle_tracks = tracks.clone();
    let back_entity = entity.clone();
    let play_entity = entity.clone();
    let shuffle_entity = entity.clone();

    let mut album_cards = Vec::new();
    for (idx, alb) in state.artist_albums.iter().enumerate() {
        let alb_id = alb.id.clone();
        let e = entity.clone();
        let alb_art = alb
            .art_hash
            .as_ref()
            .map(|h| state.artwork.path_for(h, ArtSize::Large))
            .filter(|p| p.exists());
        let alb_title: SharedString = alb.title.clone().into();
        let alb_meta: SharedString = match alb.year {
            Some(y) => format!("{y} / {} tracks", alb.track_count),
            None => format!("{} tracks", alb.track_count),
        }
        .into();

        album_cards.push(
            div()
                .id(("artist-alb", idx))
                .w(px(140.0))
                .flex_shrink_0()
                .p(px(4.0))
                .rounded(px(10.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, _, cx| {
                    e.update(cx, |s, cx| {
                        s.set_route(Route::AlbumDetail(alb_id.clone()), cx)
                    });
                })
                .child(
                    div()
                        .w(px(132.0))
                        .h(px(132.0))
                        .rounded(px(8.0))
                        .bg(theme.surface_recessed)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(if let Some(p) = alb_art {
                            img(p)
                                .w_full()
                                .h_full()
                                .rounded(px(8.0))
                                .object_fit(gpui::ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            orien_ui::Icon::Albums
                                .svg(28.0, theme.text_muted)
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(alb_title),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(alb_meta),
                ),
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
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            IconButton::new("back-to-artists", Icon::ChevronLeft)
                                .size(32.0)
                                .icon_size(16.0)
                                .on_click(move |_, _, cx| {
                                    back_entity.update(cx, |s, cx| s.set_route(Route::Artists, cx));
                                }),
                        )
                        .child(
                            div()
                                .w(px(56.0))
                                .h(px(56.0))
                                .rounded_full()
                                .bg(theme.surface_elevated)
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
                                    div()
                                        .text_base()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_secondary)
                                        .child(initials)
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
                                        .text_size(px(20.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(theme.text_secondary)
                                        .child(stats),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Button::new("shuffle-artist-btn", "Shuffle")
                                .compact(true)
                                .on_click(move |_, _, cx| {
                                    shuffle_entity.update(cx, |s, cx| {
                                        s.shuffle_play_tracks(&shuffle_tracks, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("play-artist-btn", "Play All")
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
        .when(!album_cards.is_empty(), |el| {
            el.child(
                div()
                    .px(px(20.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("Discography"),
                    )
                    .child(
                        div()
                            .id("artist-discography-strip")
                            .w_full()
                            .overflow_x_scroll()
                            .flex()
                            .gap(px(12.0))
                            .children(album_cards),
                    ),
            )
        })
        .child(crate::views::track_table::render_track_table(
            state, entity, &tracks, "Tracks", cx,
        ))
}

fn artist_initials(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace().take(2) {
        if let Some(ch) = word.chars().next() {
            out.push(ch.to_ascii_uppercase());
        }
    }
    if out.is_empty() { "?".to_string() } else { out }
}

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}
