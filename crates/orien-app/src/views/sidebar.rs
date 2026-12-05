use crate::state::{AppState, Route};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_ui::{Icon, IconButton, Theme};

pub fn render_sidebar(state: &AppState, entity: &Entity<AppState>, cx: &App) -> impl IntoElement {
    let theme = Theme::get(cx);
    let bg = theme.surface_sidebar;
    let border = theme.border_subtle;
    let text_primary = theme.text_primary;
    let text_secondary = theme.text_secondary;
    let text_muted = theme.text_muted;
    let hover_bg = theme.surface_hover;
    let active_bg = theme.surface_active;
    let accent = theme.accent_primary;

    let nav_item =
        |id: &'static str, label: &'static str, icon: Icon, target: Route, active: bool| {
            let entity = entity.clone();
            div()
                .id(id)
                .h(px(32.0))
                .px(px(12.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .bg(if active {
                    active_bg
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(if active { active_bg } else { hover_bg }))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |s, cx| s.set_route(target.clone(), cx));
                })
                .child(icon.svg(15.0, if active { text_primary } else { text_secondary }))
                .child(
                    div()
                        .text_sm()
                        .text_color(if active { text_primary } else { text_secondary })
                        .child(label),
                )
        };

    div()
        .w(px(232.0))
        .h_full()
        .bg(bg)
        .border_r_1()
        .border_color(border)
        .flex()
        .flex_col()
        .justify_between()
        .p(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .px(px(10.0))
                                .pb(px(4.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text_muted)
                                .child("Library"),
                        )
                        .child(nav_item(
                            "nav-tracks",
                            "Tracks",
                            Icon::Tracks,
                            Route::Tracks,
                            state.route == Route::Tracks,
                        ))
                        .child(nav_item(
                            "nav-albums",
                            "Albums",
                            Icon::Albums,
                            Route::Albums,
                            matches!(state.route, Route::Albums | Route::AlbumDetail(_)),
                        ))
                        .child(nav_item(
                            "nav-artists",
                            "Artists",
                            Icon::Artists,
                            Route::Artists,
                            matches!(state.route, Route::Artists | Route::ArtistDetail(_)),
                        ))
                        .child(nav_item(
                            "nav-folders",
                            "Folders",
                            Icon::Folders,
                            Route::Folders,
                            state.route == Route::Folders,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .px(px(10.0))
                                .pb(px(4.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text_muted)
                                .child("Collection"),
                        )
                        .child(nav_item(
                            "nav-favorites",
                            "Favorites",
                            Icon::Heart,
                            Route::Favorites,
                            state.route == Route::Favorites,
                        ))
                        .child(nav_item(
                            "nav-recent",
                            "Recently Played",
                            Icon::Clock,
                            Route::RecentlyPlayed,
                            state.route == Route::RecentlyPlayed,
                        )),
                )
                .child({
                    let e_new = entity.clone();
                    let e_imp = entity.clone();
                    let mut list = div()
                        .id("sidebar-playlists")
                        .max_h(px(220.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(2.0));
                    for pl in state.playlists.iter() {
                        let pid = pl.id;
                        let active = state.route == Route::PlaylistDetail(pid);
                        let name: SharedString = pl.name.clone().into();
                        let count: SharedString = format!("{}", pl.track_count).into();
                        let e_nav = entity.clone();
                        list = list.child(
                            div()
                                .id(("nav-pl", pid.0 as usize))
                                .h(px(32.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .bg(if active {
                                    active_bg
                                } else {
                                    gpui::transparent_black()
                                })
                                .hover(move |s| s.bg(if active { active_bg } else { hover_bg }))
                                .on_click(move |_, _, cx| {
                                    e_nav.update(cx, |s, cx| {
                                        s.set_route(Route::PlaylistDetail(pid), cx)
                                    });
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .min_w_0()
                                        .child(Icon::Playlist.svg(
                                            15.0,
                                            if active { text_primary } else { text_secondary },
                                        ))
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(if active {
                                                    text_primary
                                                } else {
                                                    text_secondary
                                                })
                                                .truncate()
                                                .child(name),
                                        ),
                                )
                                .child(div().text_xs().text_color(text_muted).child(count)),
                        );
                    }
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(text_muted)
                                        .child("Playlists"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(2.0))
                                        .child(
                                            IconButton::new("btn-import-m3u", Icon::Import)
                                                .size(20.0)
                                                .icon_size(12.0)
                                                .on_click(move |_, _, cx| {
                                                    e_imp.update(cx, |s, cx| {
                                                        s.import_m3u_dialog(cx)
                                                    });
                                                }),
                                        )
                                        .child(
                                            IconButton::new("btn-new-playlist", Icon::Plus)
                                                .size(20.0)
                                                .icon_size(12.0)
                                                .on_click(move |_, win, cx| {
                                                    e_new.update(cx, |s, cx| {
                                                        s.open_create_playlist_modal(win, cx)
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .child(list)
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(px(8.0))
                .border_t_1()
                .border_color(border)
                .when_some(state.scan_progress.as_ref(), |el, prog| {
                    let msg: SharedString =
                        format!("Scanning {}/{}...", prog.scanned, prog.total).into();
                    el.child(div().px(px(6.0)).text_xs().text_color(accent).child(msg))
                })
                .child(nav_item(
                    "nav-settings",
                    "Settings",
                    Icon::Settings,
                    Route::Settings,
                    state.route == Route::Settings,
                )),
        )
}

trait WhenExt: Sized {
    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        if let Some(v) = opt { f(self, v) } else { self }
    }
}

impl<T> WhenExt for T {}
