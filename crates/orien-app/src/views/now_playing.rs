use crate::state::{AppState, Route};
use gpui::{
    Animation, AnimationExt, App, Background, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage, div,
    ease_out_quint, hsla, img, linear_color_stop, linear_gradient, px,
};
use orien_core::{
    AlbumId, ArtistId, LyricSpan, Lyrics, PlaybackState, RepeatMode, active_lyric_index,
    effective_lyric_time_ms, span_progress,
};
use orien_library::{ArtSize, strip_inline_lrc_timestamps};
use orien_ui::{
    AudioMeterPanel, FONT_MONO, Icon, IconButton, Slider, SpectrumBar, Theme, WaveformBar,
    format_duration_ms,
};
use std::time::Duration;

pub fn render_now_playing(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);

    let Some(ref track) = state.active_track else {
        return div()
            .flex_1()
            .w_full()
            .h_full()
            .bg(theme.surface_base)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(Icon::Tracks.svg(48.0, theme.text_muted))
            .child(
                div()
                    .text_base()
                    .text_color(theme.text_secondary)
                    .child("Nothing is playing"),
            )
            .into_any_element();
    };

    let art_path = state.artwork_path_for(track, ArtSize::Large);
    let title: SharedString = track.title.clone().into();
    let artist: SharedString = track.artist.clone().into();
    let album: SharedString = track.album.clone().into();
    let badge: SharedString = track.format_badge().into();
    let is_fav = track.is_favorite;
    let tid = track.id;

    let artist_id = ArtistId(track.album_artist.clone());
    let album_id = AlbumId(format!("{}::{}", track.album_artist, track.album));

    let e_fav = entity.clone();
    let e_artist = entity.clone();
    let e_album = entity.clone();
    let e_exit_fs = entity.clone();
    let e_shuffle = entity.clone();
    let e_prev = entity.clone();
    let e_play = entity.clone();
    let e_next = entity.clone();
    let e_repeat = entity.clone();
    let e_seek = entity.clone();
    let e_mute = entity.clone();
    let e_vol = entity.clone();
    let e_vis = entity.clone();

    let is_playing = state.playback_state == PlaybackState::Playing;
    let progress = if track.duration_ms > 0 {
        (state.position_ms as f32 / track.duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let elapsed_str: SharedString = format_duration_ms(state.position_ms).into();
    let total_str: SharedString = format_duration_ms(track.duration_ms).into();
    let repeat_icon = match state.queue.repeat() {
        RepeatMode::One => Icon::RepeatOne,
        _ => Icon::Repeat,
    };

    let lyrics_el = match &state.active_lyrics {
        Lyrics::Synced(lines) => {
            let offset_ms = state.active_lyrics_offset_ms;
            let active_idx = active_lyric_index(lines, state.position_ms, offset_ms);
            let primary_agent = lines.iter().find_map(|l| l.agent.as_deref());
            let show_sublines = state.show_lyric_sublines;
            let position_ms = state.position_ms;

            let mut rows = Vec::with_capacity(7);
            for offset in -3_isize..=3_isize {
                let target_idx = active_idx as isize + offset;
                if target_idx < 0 || target_idx >= lines.len() as isize {
                    rows.push(div().w_full().h(px(30.0)).into_any_element());
                    continue;
                }

                let idx = target_idx as usize;
                let line = &lines[idx];
                let effective_ms = effective_lyric_time_ms(line.time_ms, offset_ms);
                let is_active = offset == 0 && position_ms >= effective_ms;
                let is_outgoing = offset == -1 && active_idx > 0;
                let abs_dist = offset.unsigned_abs();
                let is_duet_right = primary_agent
                    .zip(line.agent.as_deref())
                    .is_some_and(|(p, a)| a != p);

                let e_seek = entity.clone();
                let seek_ms = effective_ms;
                let cleaned = strip_inline_lrc_timestamps(&line.text);
                let text: SharedString = if cleaned.is_empty() {
                    "...".into()
                } else {
                    cleaned.into()
                };

                let bg_text_opt: Option<SharedString> = line
                    .bg_text
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string().into());
                let rom_opt: Option<SharedString> = if show_sublines {
                    line.romanization.clone().map(Into::into)
                } else {
                    None
                };
                let tr_opt: Option<SharedString> = if show_sublines {
                    line.translation.clone().map(Into::into)
                } else {
                    None
                };

                let row = div()
                    .id(("lyric-line", idx))
                    .w_full()
                    .py(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .when(is_duet_right, |el| el.items_end())
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        e_seek.update(cx, |s, cx| s.seek_ms(seek_ms, cx));
                    });

                let sub_alpha = if is_active {
                    0.78
                } else {
                    match abs_dist {
                        1 => 0.45,
                        2 => 0.25,
                        _ => 0.14,
                    }
                };
                let sub_color = theme.text_secondary.opacity(sub_alpha);

                let row_el = if is_active {
                    let text_primary = theme.text_primary;
                    let text_secondary = theme.text_secondary;
                    let line_spans = line.spans.clone();
                    let bg_spans = line.bg_spans.clone();
                    let has_word_spans = !line_spans.is_empty();
                    row.with_animation(
                        ("lyric-active-anim", idx),
                        Animation::new(Duration::from_millis(380)).with_easing(ease_out_quint()),
                        move |el, delta| {
                            let size_px = 19.0 + 13.0 * delta;
                            let main_el = if has_word_spans {
                                render_karaoke_spans(
                                    &line_spans,
                                    position_ms,
                                    offset_ms,
                                    size_px,
                                    gpui::FontWeight::BOLD,
                                    text_primary,
                                    is_duet_right,
                                )
                                .into_any_element()
                            } else {
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(size_px))
                                    .line_height(px(size_px * 1.25))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(text_primary)
                                    .when(is_duet_right, |d| d.text_right())
                                    .child(text.clone())
                                    .into_any_element()
                            };
                            el.opacity(0.6 + 0.4 * delta)
                                .child(main_el)
                                .when(!bg_spans.is_empty(), |d| {
                                    d.child(render_karaoke_spans(
                                        &bg_spans,
                                        position_ms,
                                        offset_ms,
                                        size_px * 0.62,
                                        gpui::FontWeight::MEDIUM,
                                        text_secondary,
                                        is_duet_right,
                                    ))
                                })
                                .when(bg_spans.is_empty(), |d| {
                                    d.when_some(bg_text_opt.clone(), |d, bg| {
                                        d.child(
                                            div()
                                                .w_full()
                                                .text_size(px(size_px * 0.62))
                                                .line_height(px(size_px * 0.8))
                                                .text_color(text_secondary.opacity(0.75))
                                                .when(is_duet_right, |x| x.text_right())
                                                .child(bg),
                                        )
                                    })
                                })
                                .when_some(rom_opt.clone(), |d, rm| {
                                    d.child(
                                        div()
                                            .w_full()
                                            .text_size(px(13.0))
                                            .line_height(px(18.0))
                                            .text_color(sub_color)
                                            .when(is_duet_right, |x| x.text_right())
                                            .child(rm),
                                    )
                                })
                                .when_some(tr_opt.clone(), |d, tr| {
                                    d.child(
                                        div()
                                            .w_full()
                                            .text_size(px(14.0))
                                            .line_height(px(20.0))
                                            .text_color(sub_color)
                                            .when(is_duet_right, |x| x.text_right())
                                            .child(tr),
                                    )
                                })
                        },
                    )
                    .into_any_element()
                } else if is_outgoing {
                    let text_secondary = theme.text_secondary;
                    let hover_color = theme.text_primary;
                    row.with_animation(
                        ("lyric-prev-anim", idx),
                        Animation::new(Duration::from_millis(380)).with_easing(ease_out_quint()),
                        move |el, delta| {
                            let size_px = 32.0 - 13.0 * delta;
                            el.opacity(1.0 - 0.42 * delta)
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .text_size(px(size_px))
                                        .line_height(px(size_px * 1.3))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(text_secondary)
                                        .when(is_duet_right, |x| x.text_right())
                                        .hover(move |s| s.text_color(hover_color))
                                        .child(text.clone()),
                                )
                                .when_some(bg_text_opt.clone(), |d, bg| {
                                    d.child(
                                        div()
                                            .w_full()
                                            .text_size(px(13.0))
                                            .text_color(text_secondary.opacity(0.6))
                                            .when(is_duet_right, |x| x.text_right())
                                            .child(bg),
                                    )
                                })
                                .when_some(tr_opt.clone(), |d, tr| {
                                    d.child(
                                        div()
                                            .w_full()
                                            .text_size(px(12.0))
                                            .text_color(sub_color)
                                            .when(is_duet_right, |x| x.text_right())
                                            .child(tr),
                                    )
                                })
                        },
                    )
                    .into_any_element()
                } else {
                    let (size_px, opacity) = match abs_dist {
                        1 => (19.0, 0.58),
                        2 => (17.0, 0.34),
                        _ => (16.0, 0.18),
                    };
                    let color = theme.text_secondary.opacity(opacity);
                    let hover_color = theme.text_primary;
                    row.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(px(size_px))
                            .line_height(px(size_px * 1.35))
                            .font_weight(if abs_dist == 1 {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(color)
                            .when(is_duet_right, |x| x.text_right())
                            .hover(move |s| s.text_color(hover_color))
                            .child(text),
                    )
                    .when_some(bg_text_opt, |d, bg| {
                        d.child(
                            div()
                                .w_full()
                                .text_size(px((size_px * 0.72).max(11.0)))
                                .text_color(color.opacity(0.8))
                                .when(is_duet_right, |x| x.text_right())
                                .child(bg),
                        )
                    })
                    .when_some(tr_opt, |d, tr| {
                        d.child(
                            div()
                                .w_full()
                                .text_size(px(12.0))
                                .text_color(sub_color)
                                .when(is_duet_right, |x| x.text_right())
                                .child(tr),
                        )
                    })
                    .into_any_element()
                };

                rows.push(row_el);
            }

            div()
                .id("synced-lyrics-window")
                .flex_1()
                .h_full()
                .overflow_hidden()
                .flex()
                .flex_col()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .children(rows)
                        .with_animation(
                            ("lyrics-glide", active_idx),
                            Animation::new(Duration::from_millis(380))
                                .with_easing(ease_out_quint()),
                            |el, delta| el.mt(px((1.0 - delta) * 44.0)),
                        ),
                )
                .into_any_element()
        }
        Lyrics::Plain(text) => {
            let content: SharedString = text.clone().into();
            div()
                .id("plain-lyrics-scroll")
                .flex_1()
                .h_full()
                .overflow_y_scroll()
                .px(px(16.0))
                .py(px(12.0))
                .text_xl()
                .line_height(px(34.0))
                .text_color(theme.text_secondary)
                .child(content)
                .into_any_element()
        }
        Lyrics::None => {
            let hint = if state.config.enable_online_lyrics {
                "No lyrics found locally or on LRCLIB for this track."
            } else {
                "No local .lrc file or embedded lyrics found. You can search LRCLIB or import a .lrc file."
            };
            let e_empty_search = entity.clone();
            let e_empty_import = entity.clone();
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .px(px(24.0))
                .child(Icon::Lyrics.svg(32.0, theme.text_muted))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_muted)
                        .text_center()
                        .child(hint),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .pt(px(4.0))
                        .child(
                            div()
                                .id("np-empty-search-lrc")
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .bg(theme.surface_elevated.opacity(0.45))
                                .hover(|s| s.bg(theme.surface_hover))
                                .text_xs()
                                .text_color(theme.text_primary)
                                .on_click(move |_, win, cx| {
                                    e_empty_search
                                        .update(cx, |s, cx| s.open_lyrics_search_modal(win, cx));
                                })
                                .child("Search LRCLIB"),
                        )
                        .child(
                            div()
                                .id("np-empty-import-lrc")
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .bg(theme.surface_elevated.opacity(0.45))
                                .hover(|s| s.bg(theme.surface_hover))
                                .text_xs()
                                .text_color(theme.text_primary)
                                .on_click(move |_, _, cx| {
                                    e_empty_import.update(cx, |s, cx| s.import_lrc_dialog(cx));
                                })
                                .child("Import Lyrics"),
                        ),
                )
                .into_any_element()
        }
    };

    let phase = if state.config.enable_animated_gradient {
        state.gradient_phase
    } else {
        0.0
    };

    let [(h1, s1), (h2, s2)] = state.displayed_cover_hues.unwrap_or_else(|| {
        let base_h = theme.accent_primary.h;
        [(base_h, 0.38), ((base_h + 0.10) % 1.0, 0.28)]
    });

    let drift_angle_1 = (135.0 + phase.to_degrees()).rem_euclid(360.0);
    let drift_angle_2 = (315.0 - phase.to_degrees() * 0.7).rem_euclid(360.0);
    let drift_angle_3 = (45.0 + 60.0 * (phase * 0.5).sin()).rem_euclid(360.0);
    let l_breath = 0.025 * (phase * 0.8).sin();
    let stop_start = 0.12 + 0.12 * phase.sin();
    let stop_end = 0.88 + 0.10 * phase.cos();

    let (bg, overlay_bg, sweep_bg, bar_color, hover_tint): (
        Background,
        Option<Background>,
        Option<Background>,
        gpui::Hsla,
        gpui::Hsla,
    ) = if theme.is_dark {
        let c1 = hsla(h1, s1.clamp(0.32, 0.58), 0.21 + l_breath, 1.0);
        let c2 = hsla(h2, s2.clamp(0.24, 0.48), 0.06 - l_breath * 0.4, 1.0);
        let base = linear_gradient(
            drift_angle_1,
            linear_color_stop(c1, 0.0),
            linear_color_stop(c2, 1.0),
        );
        let o1 = hsla(h2, s2.clamp(0.35, 0.65), 0.26, 0.46);
        let o2 = hsla(h1, s1.clamp(0.20, 0.44), 0.05, 0.0);
        let overlay = linear_gradient(
            drift_angle_2,
            linear_color_stop(o1, stop_start),
            linear_color_stop(o2, stop_end),
        );
        let w1 = hsla(h1, s1.clamp(0.35, 0.62), 0.28, 0.28);
        let w2 = hsla(h2, s2.clamp(0.20, 0.40), 0.06, 0.0);
        let sweep = linear_gradient(
            drift_angle_3,
            linear_color_stop(w1, 0.0),
            linear_color_stop(w2, 0.85),
        );
        let accent = hsla(h1, s1.clamp(0.45, 0.78), 0.64, 0.24);
        let hover = hsla(h1, s1.clamp(0.24, 0.52), 0.76, 0.14);
        (base, Some(overlay), Some(sweep), accent, hover)
    } else {
        let c1 = hsla(h1, s1.clamp(0.20, 0.38), 0.85 + l_breath, 1.0);
        let c2 = hsla(h2, s2.clamp(0.14, 0.30), 0.97 - l_breath * 0.4, 1.0);
        let base = linear_gradient(
            drift_angle_1,
            linear_color_stop(c1, 0.0),
            linear_color_stop(c2, 1.0),
        );
        let o1 = hsla(h2, s2.clamp(0.24, 0.42), 0.80, 0.36);
        let o2 = hsla(h1, s1.clamp(0.14, 0.28), 0.97, 0.0);
        let overlay = linear_gradient(
            drift_angle_2,
            linear_color_stop(o1, stop_start),
            linear_color_stop(o2, stop_end),
        );
        let w1 = hsla(h1, s1.clamp(0.24, 0.40), 0.82, 0.24);
        let w2 = hsla(h2, s2.clamp(0.14, 0.28), 0.96, 0.0);
        let sweep = linear_gradient(
            drift_angle_3,
            linear_color_stop(w1, 0.0),
            linear_color_stop(w2, 0.85),
        );
        let accent = hsla(h1, s1.clamp(0.45, 0.75), 0.44, 0.16);
        let hover = hsla(h1, s1.clamp(0.20, 0.42), 0.24, 0.10);
        (base, Some(overlay), Some(sweep), accent, hover)
    };

    div()
        .flex_1()
        .w_full()
        .h_full()
        .bg(bg)
        .px(px(136.0))
        .py(px(40.0))
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(36.0))
        .overflow_hidden()
        .when_some(overlay_bg, |el, ov| {
            el.child(div().absolute().inset_0().bg(ov))
        })
        .when_some(sweep_bg, |el, sw| {
            el.child(div().absolute().inset_0().bg(sw))
        })
        .when(state.config.show_now_playing_meters, |el| {
            el.child(
                div()
                    .absolute()
                    .bottom(if state.config.enable_visualizer {
                        px(158.0)
                    } else {
                        px(16.0)
                    })
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(AudioMeterPanel::compact(
                        state.meter_snapshot,
                        Some(hover_tint),
                        cx,
                    )),
            )
        })
        .when(state.config.enable_visualizer, |el| {
            el.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .px(px(12.0))
                    .child(
                        SpectrumBar::new("np-spectrum", state.spectrum_bands, bar_color)
                            .style(state.config.visualizer_style)
                            .oscilloscope(state.osc_left, state.osc_right)
                            .height(150.0),
                    ),
            )
        })
        .when(state.is_fullscreen, |el| {
            el.child(
                div().absolute().top(px(20.0)).right(px(20.0)).child(
                    IconButton::new("fs-exit-btn", Icon::ExitFullscreen)
                        .size(32.0)
                        .icon_size(16.0)
                        .hover_bg(hover_tint)
                        .on_click(move |_, win, cx| {
                            e_exit_fs.update(cx, |s, cx| s.toggle_fullscreen(win, cx));
                        }),
                ),
            )
        })
        // Left: Artwork + Metadata (+ integrated controls in fullscreen)
        .child(
            div()
                .w(px(340.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .w(px(340.0))
                        .h(px(340.0))
                        .rounded(px(8.0))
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
                                .object_fit(gpui::ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            Icon::Albums.svg(64.0, theme.text_muted).into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .id("np-artist-link")
                                        .text_sm()
                                        .text_color(theme.text_secondary)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(theme.accent_primary))
                                        .truncate()
                                        .on_click(move |_, win, cx| {
                                            e_artist.update(cx, |s, cx| {
                                                if s.is_fullscreen {
                                                    s.is_fullscreen = false;
                                                    crate::state::schedule_toggle_fullscreen(
                                                        win, cx,
                                                    );
                                                }
                                                s.set_route(
                                                    Route::ArtistDetail(artist_id.clone()),
                                                    cx,
                                                );
                                            });
                                        })
                                        .child(artist),
                                )
                                .child(
                                    div()
                                        .id("np-album-link")
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(theme.accent_primary))
                                        .truncate()
                                        .on_click(move |_, win, cx| {
                                            e_album.update(cx, |s, cx| {
                                                if s.is_fullscreen {
                                                    s.is_fullscreen = false;
                                                    crate::state::schedule_toggle_fullscreen(
                                                        win, cx,
                                                    );
                                                }
                                                s.set_route(
                                                    Route::AlbumDetail(album_id.clone()),
                                                    cx,
                                                );
                                            });
                                        })
                                        .child(album),
                                ),
                        )
                        .child(
                            IconButton::new(
                                "np-fav-btn",
                                if is_fav {
                                    Icon::HeartFilled
                                } else {
                                    Icon::Heart
                                },
                            )
                            .size(32.0)
                            .icon_size(16.0)
                            .active(is_fav)
                            .hover_bg(hover_tint)
                            .on_click(move |_, _, cx| {
                                e_fav.update(cx, |s, cx| s.toggle_favorite(tid, cx));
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
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(badge),
                        )
                        .child({
                            let e_vis_style = entity.clone();
                            let e_np_meters = entity.clone();
                            let meters_active = state.config.show_now_playing_meters;
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .when(state.config.enable_visualizer, |el| {
                                    el.child(
                                        div()
                                            .id("np-vis-style-btn")
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .rounded(px(4.0))
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .bg(gpui::transparent_black())
                                            .hover(move |s| s.bg(hover_tint))
                                            .active(|s| s.opacity(0.75))
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .on_click(move |_, _, cx| {
                                                e_vis_style.update(cx, |s, cx| {
                                                    s.cycle_visualizer_style(cx)
                                                });
                                            })
                                            .child(state.config.visualizer_style.short_label()),
                                    )
                                })
                                .child(
                                    div()
                                        .id("np-meters-btn")
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .rounded(px(4.0))
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .bg(if meters_active {
                                            hover_tint
                                        } else {
                                            gpui::transparent_black()
                                        })
                                        .hover(move |s| s.bg(hover_tint))
                                        .active(|s| s.opacity(0.75))
                                        .text_xs()
                                        .text_color(if meters_active {
                                            theme.text_primary
                                        } else {
                                            theme.text_secondary
                                        })
                                        .on_click(move |_, _, cx| {
                                            e_np_meters.update(cx, |s, cx| {
                                                s.set_show_now_playing_meters(
                                                    !s.config.show_now_playing_meters,
                                                    cx,
                                                )
                                            });
                                        })
                                        .child("Meters"),
                                )
                                .child(
                                    IconButton::new("np-vis-toggle", Icon::Spectrum)
                                        .size(24.0)
                                        .icon_size(13.0)
                                        .active(state.config.enable_visualizer)
                                        .hover_bg(hover_tint)
                                        .on_click(move |_, _, cx| {
                                            e_vis.update(cx, |s, cx| {
                                                s.set_visualizer_enabled(
                                                    !s.config.enable_visualizer,
                                                    cx,
                                                )
                                            });
                                        }),
                                )
                        }),
                )
                .when(state.is_fullscreen, |el| {
                    el.child(
                        div()
                            .pt(px(6.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        WaveformBar::new(
                                            "fs-waveform",
                                            state.active_waveform.clone(),
                                            progress,
                                        )
                                        .duration_ms(track.duration_ms)
                                        .ab_loop(state.ab_loop_ratios())
                                        .height(26.0)
                                        .on_seek(
                                            move |ratio, _, cx| {
                                                e_seek.update(cx, |s, cx| s.seek_ratio(ratio, cx));
                                            },
                                        ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(elapsed_str)
                                            .child(total_str),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                IconButton::new("fs-shuffle", Icon::Shuffle)
                                                    .size(28.0)
                                                    .icon_size(14.0)
                                                    .active(state.queue.shuffle())
                                                    .hover_bg(hover_tint)
                                                    .on_click(move |_, _, cx| {
                                                        e_shuffle.update(cx, |s, cx| {
                                                            s.toggle_shuffle(cx);
                                                        });
                                                    }),
                                            )
                                            .child(
                                                IconButton::new("fs-prev", Icon::Prev)
                                                    .size(30.0)
                                                    .icon_size(16.0)
                                                    .hover_bg(hover_tint)
                                                    .on_click(move |_, _, cx| {
                                                        e_prev.update(cx, |s, cx| s.prev_track(cx));
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id("fs-play-pause")
                                                    .w(px(36.0))
                                                    .h(px(36.0))
                                                    .rounded(px(18.0))
                                                    .bg(theme.accent_primary)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .hover(|s| {
                                                        s.bg(theme.accent_primary.opacity(0.88))
                                                    })
                                                    .on_click(move |_, _, cx| {
                                                        e_play.update(cx, |s, cx| {
                                                            s.toggle_play_pause(cx);
                                                        });
                                                    })
                                                    .child(
                                                        if is_playing {
                                                            Icon::Pause
                                                        } else {
                                                            Icon::Play
                                                        }
                                                        .svg(16.0, gpui::rgb(0xFFFFFF).into()),
                                                    ),
                                            )
                                            .child(
                                                IconButton::new("fs-next", Icon::Next)
                                                    .size(30.0)
                                                    .icon_size(16.0)
                                                    .hover_bg(hover_tint)
                                                    .on_click(move |_, _, cx| {
                                                        e_next.update(cx, |s, cx| s.next_track(cx));
                                                    }),
                                            )
                                            .child(
                                                IconButton::new("fs-repeat", repeat_icon)
                                                    .size(28.0)
                                                    .icon_size(14.0)
                                                    .active(state.queue.repeat() != RepeatMode::Off)
                                                    .hover_bg(hover_tint)
                                                    .on_click(move |_, _, cx| {
                                                        e_repeat.update(cx, |s, cx| {
                                                            s.cycle_repeat(cx);
                                                        });
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                IconButton::new(
                                                    "fs-mute",
                                                    if state.config.muted
                                                        || state.config.volume <= 0.001
                                                    {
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
                                                    "fs-vol",
                                                    if state.config.muted {
                                                        0.0
                                                    } else {
                                                        state.config.volume
                                                    },
                                                )
                                                .width(64.0)
                                                .on_change(move |v, _, cx| {
                                                    e_vol.update(cx, |s, cx| s.set_volume(v, cx));
                                                }),
                                            ),
                                    ),
                            ),
                    )
                }),
        )
        // Center Spacer
        .child(div().flex_1().min_w(px(24.0)))
        // Right: Lyrics Pane
        .child(
            div()
                .w(px(580.0))
                .flex_shrink_0()
                .h_full()
                .max_h(px(680.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().flex_1().min_h_0().flex().flex_col().child(lyrics_el))
                .child(render_lyrics_footer(state, entity, hover_tint, theme)),
        )
        .into_any_element()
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

fn render_karaoke_spans(
    spans: &[LyricSpan],
    position_ms: u64,
    offset_ms: i64,
    font_size: f32,
    weight: gpui::FontWeight,
    base_color: gpui::Hsla,
    is_right: bool,
) -> gpui::Div {
    let mut words: Vec<Vec<(String, f32)>> = Vec::new();
    let mut current_word: Vec<(String, f32)> = Vec::new();

    for span in spans {
        let p = span_progress(span, position_ms, offset_ms);
        let has_trailing_space = span.text.ends_with(' ');
        let trimmed = span.text.trim_end_matches(' ');
        if !trimmed.is_empty() {
            current_word.push((trimmed.to_string(), p));
        }
        if has_trailing_space && !current_word.is_empty() {
            words.push(std::mem::take(&mut current_word));
        }
    }
    if !current_word.is_empty() {
        words.push(current_word);
    }

    let word_gap = (font_size * 0.28).max(4.0);
    let mut container = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(px(word_gap))
        .gap_y(px(2.0));
    if is_right {
        container = container.justify_end();
    }

    for word in words {
        let mut word_row = div().flex().items_baseline();
        for (syllable, p) in word {
            let alpha = 0.28 + 0.72 * p;
            word_row = word_row.child(
                div()
                    .text_size(px(font_size))
                    .line_height(px(font_size * 1.25))
                    .font_weight(weight)
                    .text_color(base_color.opacity(alpha))
                    .child(syllable),
            );
        }
        container = container.child(word_row);
    }

    container
}

fn render_lyrics_footer(
    state: &AppState,
    entity: &Entity<AppState>,
    hover_tint: gpui::Hsla,
    theme: &Theme,
) -> impl IntoElement {
    let has_lyrics = state.active_lyrics != Lyrics::None;
    let is_synced = matches!(state.active_lyrics, Lyrics::Synced(_));
    let has_sublines = state.active_lyrics.has_sublines();
    let save_label = if state.active_lyrics.has_rich_ttml() {
        "Save .ttml"
    } else {
        "Save .lrc"
    };
    let offset_ms = state.active_lyrics_offset_ms;
    let source_or_notice: SharedString = state
        .lyrics_status_notice
        .clone()
        .unwrap_or_else(|| state.active_lyrics_source.label().to_string())
        .into();

    let offset_label: SharedString = if offset_ms == 0 {
        "0.0s".into()
    } else {
        format!("{:+.1}s", offset_ms as f64 / 1000.0).into()
    };

    let e_minus = entity.clone();
    let e_reset = entity.clone();
    let e_plus = entity.clone();
    let e_sub = entity.clone();
    let e_search = entity.clone();
    let e_import = entity.clone();
    let e_save = entity.clone();

    let action_btn = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .h(px(24.0))
            .px(px(8.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .bg(gpui::transparent_black())
            .hover(move |s| s.bg(hover_tint))
            .active(|s| s.opacity(0.75))
            .text_xs()
            .text_color(theme.text_secondary)
            .child(label)
    };

    div()
        .w_full()
        .flex_shrink_0()
        .pt(px(6.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .min_w_0()
                .text_xs()
                .text_color(theme.text_muted)
                .truncate()
                .child(source_or_notice),
        )
        .when(is_synced, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .rounded(px(4.0))
                    .bg(hover_tint)
                    .px(px(2.0))
                    .child(action_btn("np-lrc-minus", "-").on_click(move |ev, _, cx| {
                        let step = if ev.modifiers().shift { -500 } else { -100 };
                        e_minus.update(cx, |s, cx| s.nudge_lyrics_offset(step, cx));
                    }))
                    .child(
                        div()
                            .id("np-lrc-offset")
                            .h(px(24.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_tint))
                            .text_xs()
                            .text_color(if offset_ms != 0 {
                                theme.text_primary
                            } else {
                                theme.text_secondary
                            })
                            .on_click(move |_, _, cx| {
                                e_reset.update(cx, |s, cx| s.reset_lyrics_offset(cx));
                            })
                            .child(offset_label),
                    )
                    .child(action_btn("np-lrc-plus", "+").on_click(move |ev, _, cx| {
                        let step = if ev.modifiers().shift { 500 } else { 100 };
                        e_plus.update(cx, |s, cx| s.nudge_lyrics_offset(step, cx));
                    })),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .when(has_sublines, |el| {
                    el.child(
                        div()
                            .id("np-lrc-sublines")
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .bg(if state.show_lyric_sublines {
                                hover_tint
                            } else {
                                gpui::transparent_black()
                            })
                            .hover(move |s| s.bg(hover_tint))
                            .active(|s| s.opacity(0.75))
                            .text_xs()
                            .text_color(if state.show_lyric_sublines {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .on_click(move |_, _, cx| {
                                e_sub.update(cx, |s, cx| s.toggle_lyric_sublines(cx));
                            })
                            .child("Sub"),
                    )
                })
                .child(
                    action_btn("np-lrc-search", "Search").on_click(move |_, win, cx| {
                        e_search.update(cx, |s, cx| s.open_lyrics_search_modal(win, cx));
                    }),
                )
                .child(
                    action_btn("np-lrc-import", "Import").on_click(move |_, _, cx| {
                        e_import.update(cx, |s, cx| s.import_lrc_dialog(cx));
                    }),
                )
                .when(has_lyrics, |el| {
                    el.child(
                        action_btn("np-lrc-save", save_label).on_click(move |_, _, cx| {
                            e_save.update(cx, |s, cx| s.save_active_lyrics_sidecar(cx));
                        }),
                    )
                }),
        )
}
