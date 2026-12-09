use crate::state::{AppState, Route};
use crate::views::track_table::TrackDragPayload;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, relative,
};
use orien_library::ScanPhase;
use orien_ui::{FONT_MONO, Icon, IconButton, Theme};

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
                .rounded(px(8.0))
                .border_1()
                .border_color(if active {
                    border
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .gap(px(10.0))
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
                        .font_weight(if active {
                            gpui::FontWeight::MEDIUM
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .text_color(if active { text_primary } else { text_secondary })
                        .child(label),
                )
        };

    div()
        .w(px(240.0))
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
                                .px(px(12.0))
                                .pb(px(4.0))
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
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
                                .px(px(12.0))
                                .pb(px(4.0))
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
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
                        let pl_name_owned = pl.name.clone();
                        let name: SharedString = pl.name.clone().into();
                        let count: SharedString = format!("{}", pl.track_count).into();
                        let e_nav = entity.clone();
                        let e_drop = entity.clone();
                        list = list.child(
                            div()
                                .id(("nav-pl", pid.0 as usize))
                                .h(px(32.0))
                                .px(px(12.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(if active {
                                    border
                                } else {
                                    gpui::transparent_black()
                                })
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
                                .drag_over::<TrackDragPayload>(move |style, _, _, _| {
                                    style.bg(active_bg).border_1().border_color(accent)
                                })
                                .on_drop::<TrackDragPayload>(move |dragged, _, cx| {
                                    let pl_title = pl_name_owned.clone();
                                    e_drop.update(cx, |s, cx| {
                                        s.add_tracks_to_playlist_direct(
                                            pid,
                                            &pl_title,
                                            &dragged.track_ids,
                                            cx,
                                        );
                                    });
                                })
                                .on_click(move |_, _, cx| {
                                    e_nav.update(cx, |s, cx| {
                                        s.set_route(Route::PlaylistDetail(pid), cx)
                                    });
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .min_w_0()
                                        .child(Icon::Playlist.svg(
                                            15.0,
                                            if active { text_primary } else { text_secondary },
                                        ))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(if active {
                                                    gpui::FontWeight::MEDIUM
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(if active {
                                                    text_primary
                                                } else {
                                                    text_secondary
                                                })
                                                .truncate()
                                                .child(name),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(text_muted)
                                        .child(count),
                                ),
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
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(text_muted)
                                        .child("Playlists"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            IconButton::new("btn-import-m3u", Icon::Import)
                                                .size(24.0)
                                                .icon_size(13.0)
                                                .on_click(move |_, _, cx| {
                                                    e_imp.update(cx, |s, cx| {
                                                        s.import_m3u_dialog(cx)
                                                    });
                                                }),
                                        )
                                        .child(
                                            IconButton::new("btn-new-playlist", Icon::Plus)
                                                .size(24.0)
                                                .icon_size(13.0)
                                                .on_click(move |_, win, cx| {
                                                    e_new.update(cx, |s, cx| {
                                                        s.open_create_playlist_modal(win, cx)
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .child(list)
                        .when_some(state.playlist_status_notice.as_ref(), |el, msg| {
                            el.child(
                                div()
                                    .px(px(12.0))
                                    .pt(px(2.0))
                                    .text_xs()
                                    .text_color(text_muted)
                                    .truncate()
                                    .child(msg.clone()),
                            )
                        })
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
                    let e_cancel = entity.clone();
                    let label: SharedString = match prog.phase {
                        ScanPhase::Discovering => "Discovering files...".into(),
                        ScanPhase::Scanning => {
                            if prog.total > 0 {
                                format!("Scanning {}/{}", prog.scanned, prog.total).into()
                            } else {
                                "Scanning...".into()
                            }
                        }
                        ScanPhase::Finalizing => "Finalizing library...".into(),
                        ScanPhase::Cancelled => "Cancelling scan...".into(),
                        ScanPhase::Done => "Scan complete".into(),
                    };
                    let pct = if prog.total > 0 {
                        (prog.scanned as f32 / prog.total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    el.child(
                        div()
                            .p(px(8.0))
                            .rounded(px(8.0))
                            .bg(theme.surface_recessed)
                            .border_1()
                            .border_color(border)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .text_color(text_primary)
                                            .truncate()
                                            .child(label),
                                    )
                                    .child(
                                        IconButton::new("sb-scan-cancel", Icon::Close)
                                            .size(18.0)
                                            .icon_size(11.0)
                                            .on_click(move |_, _, cx| {
                                                e_cancel.update(cx, |s, cx| s.cancel_scan(cx));
                                            }),
                                    ),
                            )
                            .when(prog.total > 0, |card| {
                                card.child(
                                    div()
                                        .w_full()
                                        .h(px(3.0))
                                        .rounded(px(1.5))
                                        .bg(theme.surface_elevated)
                                        .overflow_hidden()
                                        .child(div().h_full().w(relative(pct)).bg(accent)),
                                )
                            }),
                    )
                })
                .child({
                    let e_shortcuts = entity.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(div().flex_1().min_w_0().child(nav_item(
                            "nav-settings",
                            "Settings",
                            Icon::Settings,
                            Route::Settings,
                            state.route == Route::Settings,
                        )))
                        .child(
                            div()
                                .id("sb-shortcuts-btn")
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(8.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .bg(if state.show_shortcuts_modal {
                                    active_bg
                                } else {
                                    gpui::transparent_black()
                                })
                                .hover(move |s| s.bg(hover_bg))
                                .font_family(FONT_MONO)
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(if state.show_shortcuts_modal {
                                    text_primary
                                } else {
                                    text_secondary
                                })
                                .on_click(move |_, _, cx| {
                                    e_shortcuts.update(cx, |s, cx| s.open_shortcuts_modal(cx));
                                })
                                .child("?"),
                        )
                }),
        )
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
