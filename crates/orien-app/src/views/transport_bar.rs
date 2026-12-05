use crate::state::{AppState, Route};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, div, img, prelude::FluentBuilder, px,
};
use orien_core::{PlaybackState, RepeatMode};
use orien_library::ArtSize;
use orien_ui::{Icon, IconButton, Slider, Theme, WaveformBar, format_duration_ms};

pub fn render_transport_bar(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let is_playing = state.playback_state == PlaybackState::Playing;

    let (title, artist, duration_ms, art_path, format_badge): (
        SharedString,
        SharedString,
        u64,
        Option<std::path::PathBuf>,
        SharedString,
    ) = if let Some(ref t) = state.active_track {
        (
            t.title.clone().into(),
            t.artist.clone().into(),
            t.duration_ms,
            state.artwork_path_for(t, ArtSize::Small),
            t.format_badge().into(),
        )
    } else {
        (
            "Not Playing".into(),
            "Select a track to start".into(),
            0,
            None,
            "Idle".into(),
        )
    };

    let progress = if duration_ms > 0 {
        (state.position_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let elapsed_str: SharedString = format_duration_ms(state.position_ms).into();
    let total_str: SharedString = format_duration_ms(duration_ms).into();

    let e_np = entity.clone();
    let e_shuffle = entity.clone();
    let e_prev = entity.clone();
    let e_play = entity.clone();
    let e_next = entity.clone();
    let e_repeat = entity.clone();
    let e_seek = entity.clone();
    let e_mute = entity.clone();
    let e_vol = entity.clone();
    let e_sig = entity.clone();
    let e_ab = entity.clone();
    let e_eq = entity.clone();
    let e_sleep = entity.clone();
    let e_queue = entity.clone();
    let e_mini = entity.clone();
    let e_fs = entity.clone();

    let repeat_icon = match state.queue.repeat() {
        RepeatMode::One => Icon::RepeatOne,
        _ => Icon::Repeat,
    };

    div()
        .h(px(80.0))
        .w_full()
        .bg(theme.surface_elevated)
        .border_t_1()
        .border_color(theme.border_subtle)
        .px(px(16.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        // Left: Now Playing Info (clickable to open Now Playing view)
        .child(
            div()
                .id("transport-now-playing-trigger")
                .w(px(260.0))
                .p(px(4.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .overflow_hidden()
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, _, cx| {
                    e_np.update(cx, |s, cx| {
                        let next = if s.route == Route::NowPlaying {
                            Route::Tracks
                        } else {
                            Route::NowPlaying
                        };
                        s.set_route(next, cx);
                    });
                })
                .child(
                    div()
                        .w(px(48.0))
                        .h(px(48.0))
                        .rounded(px(5.0))
                        .bg(theme.surface_sidebar)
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
                            Icon::Tracks.svg(20.0, theme.text_muted).into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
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
                                .child(artist),
                        ),
                ),
        )
        // Center: Transport + Waveform Scrubber
        .child(
            div()
                .flex_1()
                .max_w(px(640.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            IconButton::new("btn-shuffle", Icon::Shuffle)
                                .size(26.0)
                                .icon_size(14.0)
                                .active(state.queue.shuffle())
                                .on_click(move |_, _, cx| {
                                    e_shuffle.update(cx, |s, cx| s.toggle_shuffle(cx));
                                }),
                        )
                        .child(
                            IconButton::new("btn-prev", Icon::Prev)
                                .size(28.0)
                                .icon_size(16.0)
                                .on_click(move |_, _, cx| {
                                    e_prev.update(cx, |s, cx| s.prev_track(cx));
                                }),
                        )
                        .child(
                            div()
                                .id("btn-play-pause")
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(16.0))
                                .bg(theme.accent_primary)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.accent_primary.opacity(0.88)))
                                .on_click(move |_, _, cx| {
                                    e_play.update(cx, |s, cx| s.toggle_play_pause(cx));
                                })
                                .child(
                                    if is_playing { Icon::Pause } else { Icon::Play }
                                        .svg(15.0, theme.accent_fg),
                                ),
                        )
                        .child(
                            IconButton::new("btn-next", Icon::Next)
                                .size(28.0)
                                .icon_size(16.0)
                                .on_click(move |_, _, cx| {
                                    e_next.update(cx, |s, cx| s.next_track(cx));
                                }),
                        )
                        .child(
                            IconButton::new("btn-repeat", repeat_icon)
                                .size(26.0)
                                .icon_size(14.0)
                                .active(state.queue.repeat() != RepeatMode::Off)
                                .on_click(move |_, _, cx| {
                                    e_repeat.update(cx, |s, cx| s.cycle_repeat(cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(40.0))
                                .text_right()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(elapsed_str),
                        )
                        .child(
                            div().flex_1().child(
                                WaveformBar::new(
                                    "transport-waveform",
                                    state.active_waveform.clone(),
                                    progress,
                                )
                                .duration_ms(duration_ms)
                                .ab_loop(state.ab_loop_ratios())
                                .height(24.0)
                                .on_seek(move |ratio, _, cx| {
                                    e_seek.update(cx, |s, cx| s.seek_ratio(ratio, cx));
                                }),
                            ),
                        )
                        .child(
                            div()
                                .w(px(40.0))
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(total_str),
                        ),
                ),
        )
        // Right: Signal Path, A-B Loop, EQ, Sleep Timer, Volume, Queue Toggle, Mini Player, Fullscreen Toggle
        .child(
            div()
                .min_w(px(380.0))
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(
                    div()
                        .id("signal-path-trigger")
                        .px(px(8.0))
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .bg(if state.show_signal_popover {
                            theme.surface_active
                        } else {
                            theme.surface_sidebar
                        })
                        .border_1()
                        .border_color(if state.show_signal_popover {
                            theme.border_strong
                        } else {
                            theme.border_subtle
                        })
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(move |_, _, cx| {
                            e_sig.update(cx, |s, cx| {
                                s.show_signal_popover = !s.show_signal_popover;
                                if s.show_signal_popover {
                                    s.show_eq_popover = false;
                                    s.show_sleep_popover = false;
                                }
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(format_badge),
                        ),
                )
                .child(
                    div()
                        .id("btn-ab-loop")
                        .px(px(8.0))
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .bg(if state.ab_loop.is_some() {
                            theme.surface_active
                        } else {
                            theme.surface_sidebar
                        })
                        .border_1()
                        .border_color(if state.ab_loop.is_some() {
                            theme.border_strong
                        } else {
                            theme.border_subtle
                        })
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(move |_, _, cx| {
                            e_ab.update(cx, |s, cx| s.cycle_ab_loop(cx));
                        })
                        .child(Icon::LoopAb.svg(
                            12.0,
                            if state.ab_loop.is_some() {
                                theme.text_primary
                            } else {
                                theme.text_secondary
                            },
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(if state.ab_loop.is_some() {
                                    theme.text_primary
                                } else {
                                    theme.text_secondary
                                })
                                .child(match state.ab_loop {
                                    Some(ab) if ab.end_ms.is_none() => "A-",
                                    Some(_) => "A-B",
                                    None => "A-B",
                                }),
                        ),
                )
                .child(
                    IconButton::new("btn-eq-toggle", Icon::Equalizer)
                        .size(26.0)
                        .icon_size(14.0)
                        .active(state.show_eq_popover || state.config.eq.enabled)
                        .on_click(move |_, _, cx| {
                            e_eq.update(cx, |s, cx| s.toggle_eq_popover(cx));
                        }),
                )
                .child({
                    let sleep_lbl = state.sleep_timer_label();
                    let sleep_active = state.show_sleep_popover || sleep_lbl.is_some();
                    div()
                        .id("btn-sleep-timer")
                        .px(px(8.0))
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .bg(if sleep_active {
                            theme.surface_active
                        } else {
                            gpui::transparent_black()
                        })
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(move |_, _, cx| {
                            e_sleep.update(cx, |s, cx| s.toggle_sleep_popover(cx));
                        })
                        .child(Icon::Timer.svg(
                            14.0,
                            if sleep_active {
                                theme.text_primary
                            } else {
                                theme.text_secondary
                            },
                        ))
                        .when_some(sleep_lbl, |el, lbl| {
                            el.child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(lbl),
                            )
                        })
                })
                .child(
                    IconButton::new(
                        "btn-mute",
                        if state.config.muted || state.config.volume <= 0.001 {
                            Icon::Mute
                        } else {
                            Icon::Volume
                        },
                    )
                    .size(26.0)
                    .icon_size(14.0)
                    .on_click(move |_, _, cx| {
                        e_mute.update(cx, |s, cx| s.toggle_mute(cx));
                    }),
                )
                .child(
                    Slider::new(
                        "vol-slider",
                        if state.config.muted {
                            0.0
                        } else {
                            state.config.volume
                        },
                    )
                    .width(76.0)
                    .on_change(move |v, _, cx| {
                        e_vol.update(cx, |s, cx| s.set_volume(v, cx));
                    }),
                )
                .child(
                    IconButton::new("btn-queue-toggle", Icon::Queue)
                        .size(26.0)
                        .icon_size(15.0)
                        .active(state.show_queue && !state.is_fullscreen)
                        .on_click(move |_, _, cx| {
                            e_queue.update(cx, |s, cx| s.toggle_queue_drawer(cx));
                        }),
                )
                .child(
                    IconButton::new("btn-mini-player", Icon::MiniPlayer)
                        .size(26.0)
                        .icon_size(14.0)
                        .active(state.mini_player_active)
                        .on_click(move |_, win, cx| {
                            e_mini.update(cx, |s, cx| s.request_mini_player(win, cx));
                        }),
                )
                .child(
                    IconButton::new(
                        "btn-fullscreen-toggle",
                        if state.is_fullscreen {
                            Icon::ExitFullscreen
                        } else {
                            Icon::Fullscreen
                        },
                    )
                    .size(26.0)
                    .icon_size(15.0)
                    .active(state.is_fullscreen)
                    .on_click(move |_, win, cx| {
                        e_fs.update(cx, |s, cx| s.toggle_fullscreen(win, cx));
                    }),
                ),
        )
}
