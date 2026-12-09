use crate::state::AppState;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Subscription, Window, WindowControlArea, div, hsla, img, px, relative,
};
use orien_core::PlaybackState;
use orien_library::ArtSize;
use orien_platform::{apply_window_icon, set_window_topmost};
use orien_ui::{FONT_MONO, FONT_SANS, Icon, IconButton, Theme, format_duration_ms};
use std::rc::Rc;

type ExpandHandler = Rc<dyn Fn()>;

pub struct MiniPlayerView {
    state: Entity<AppState>,
    focus_handle: FocusHandle,
    on_expand: ExpandHandler,
    _obs: Subscription,
}

impl MiniPlayerView {
    pub fn new(
        state: Entity<AppState>,
        on_expand: impl Fn() + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let raw_hwnd = extract_hwnd(window);
        cx.spawn(async move |_, _| {
            apply_window_icon(raw_hwnd);
            set_window_topmost(raw_hwnd, true);
        })
        .detach();

        let on_expand: ExpandHandler = Rc::new(on_expand);
        let on_close = Rc::clone(&on_expand);
        let state_close = state.clone();
        window.on_window_should_close(cx, move |_win, cx| {
            state_close.update(cx, |s, _| {
                s.mini_player_active = false;
            });
            let on_close = Rc::clone(&on_close);
            cx.spawn(async move |_| {
                on_close();
            })
            .detach();
            true
        });

        let _obs = cx.observe(&state, |_, _, cx| cx.notify());
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        Self {
            state,
            focus_handle,
            on_expand,
            _obs,
        }
    }

    fn expand_and_close(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            s.mini_player_active = false;
            cx.notify();
        });
        let on_expand = Rc::clone(&self.on_expand);
        window
            .spawn(cx, async move |cx| {
                on_expand();
                let _ = cx.update(|win, _| win.remove_window());
            })
            .detach();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;

        if key == "escape" || ((mods.control || mods.platform) && key == "m") {
            self.expand_and_close(window, cx);
        } else if key == "space" {
            self.state.update(cx, |s, cx| s.toggle_play_pause(cx));
        }
    }
}

impl Focusable for MiniPlayerView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for MiniPlayerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let s = self.state.read(cx);
        let is_playing = s.playback_state == PlaybackState::Playing;

        let (title, artist, duration_ms, art_path, is_fav, track_id): (
            SharedString,
            SharedString,
            u64,
            Option<std::path::PathBuf>,
            bool,
            Option<orien_core::TrackId>,
        ) = if let Some(ref t) = s.active_track {
            (
                t.title.clone().into(),
                t.artist.clone().into(),
                t.duration_ms,
                s.artwork_path_for(t, ArtSize::Small),
                t.is_favorite,
                Some(t.id),
            )
        } else {
            ("Not Playing".into(), "Orien".into(), 0, None, false, None)
        };

        let progress = if duration_ms > 0 {
            (s.position_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let time_label: SharedString = format!(
            "{} / {}",
            format_duration_ms(s.position_ms),
            format_duration_ms(duration_ms)
        )
        .into();

        let bg = if let Some([(h1, s1), _]) = s.displayed_cover_hues.or(s.active_cover_hues) {
            if theme.is_dark {
                hsla(h1, s1.clamp(0.18, 0.36), 0.12, 1.0)
            } else {
                hsla(h1, s1.clamp(0.12, 0.24), 0.94, 1.0)
            }
        } else {
            theme.surface_elevated
        };

        let e_prev = self.state.clone();
        let e_play = self.state.clone();
        let e_next = self.state.clone();
        let e_fav = self.state.clone();
        let e_seek = self.state.clone();
        let expand_entity = cx.entity().clone();

        div()
            .id("mini-player-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .font_family(FONT_SANS)
            .bg(bg)
            .border_1()
            .border_color(theme.border_strong)
            .flex()
            .flex_col()
            .justify_between()
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .px(px(12.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .w(px(76.0))
                            .h(px(76.0))
                            .flex_shrink_0()
                            .window_control_area(WindowControlArea::Drag)
                            .rounded(px(8.0))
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
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                Icon::Tracks.svg(24.0, theme.text_muted).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(76.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .window_control_area(WindowControlArea::Drag)
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .truncate()
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_secondary)
                                                    .truncate()
                                                    .child(artist),
                                            ),
                                    )
                                    .child(
                                        IconButton::new("mini-expand", Icon::ExitFullscreen)
                                            .size(22.0)
                                            .icon_size(13.0)
                                            .on_click(move |_, win, cx| {
                                                expand_entity.update(cx, |v, cx| {
                                                    v.expand_and_close(win, cx);
                                                });
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .child(
                                                IconButton::new("mini-prev", Icon::Prev)
                                                    .size(24.0)
                                                    .icon_size(13.0)
                                                    .on_click(move |_, _, cx| {
                                                        e_prev.update(cx, |s, cx| s.prev_track(cx));
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id("mini-play")
                                                    .w(px(28.0))
                                                    .h(px(28.0))
                                                    .rounded(px(14.0))
                                                    .bg(theme.action_primary_bg)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .hover(|st| st.opacity(0.88))
                                                    .on_click(move |_, _, cx| {
                                                        e_play.update(cx, |s, cx| {
                                                            s.toggle_play_pause(cx)
                                                        });
                                                    })
                                                    .child(
                                                        if is_playing {
                                                            Icon::Pause
                                                        } else {
                                                            Icon::Play
                                                        }
                                                        .svg(13.0, theme.action_primary_fg),
                                                    ),
                                            )
                                            .child(
                                                IconButton::new("mini-next", Icon::Next)
                                                    .size(24.0)
                                                    .icon_size(13.0)
                                                    .on_click(move |_, _, cx| {
                                                        e_next.update(cx, |s, cx| s.next_track(cx));
                                                    }),
                                            )
                                            .when_some(track_id, |el, tid| {
                                                el.child(
                                                    IconButton::new(
                                                        "mini-fav",
                                                        if is_fav {
                                                            Icon::HeartFilled
                                                        } else {
                                                            Icon::Heart
                                                        },
                                                    )
                                                    .size(24.0)
                                                    .icon_size(12.0)
                                                    .active(is_fav)
                                                    .on_click(move |_, _, cx| {
                                                        e_fav.update(cx, |s, cx| {
                                                            s.toggle_favorite(tid, cx)
                                                        });
                                                    }),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(11.0))
                                            .text_color(theme.text_muted)
                                            .child(time_label),
                                    ),
                            ),
                    ),
            )
            // Slim interactive seek bar along the bottom edge
            .child(
                div()
                    .id("mini-seek-bar")
                    .w_full()
                    .h(px(5.0))
                    .bg(theme.border_subtle)
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |ev, win, cx| {
                        let width = f32::from(win.viewport_size().width).max(1.0);
                        let ratio = (f32::from(ev.position.x) / width).clamp(0.0, 1.0);
                        e_seek.update(cx, |s, cx| s.seek_ratio(ratio, cx));
                    })
                    .child(
                        div()
                            .h_full()
                            .w(relative(progress))
                            .bg(theme.accent_primary),
                    ),
            )
    }
}

trait WhenExt: Sized {
    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        if let Some(v) = opt { f(self, v) } else { self }
    }
}

impl<T> WhenExt for T {}

fn extract_hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}
