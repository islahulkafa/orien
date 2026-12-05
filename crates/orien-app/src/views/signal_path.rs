use crate::state::AppState;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_core::{OutputMode, ReplayGainMode};
use orien_ui::{Button, Icon, Theme};

pub fn render_signal_path_popover(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let sp = state.signal_path();

    let source_desc: SharedString = if sp.source_sample_rate > 0 {
        let bits = sp
            .source_bit_depth
            .map(|b| format!("{b}-bit"))
            .unwrap_or_else(|| "Float".to_string());
        format!(
            "{} · {} Hz · {} · {} ch",
            sp.codec.to_uppercase(),
            sp.source_sample_rate,
            bits,
            sp.source_channels
        )
        .into()
    } else {
        "Idle (no active stream)".into()
    };

    let resampler_desc: SharedString = if sp.resampler_active {
        format!(
            "Sinc FFT ({} Hz → {} Hz)",
            sp.source_sample_rate, sp.device_sample_rate
        )
        .into()
    } else if sp.source_sample_rate > 0 {
        "Bypassed (Bit-Matched)".into()
    } else {
        "Standby".into()
    };

    let rg_label = match sp.replay_gain_mode {
        ReplayGainMode::Off => "Off",
        ReplayGainMode::Track => "Track",
        ReplayGainMode::Album => "Album",
    };
    let rg_desc: SharedString = if sp.replay_gain_mode == ReplayGainMode::Off {
        "Off".into()
    } else {
        format!("{rg_label} ({:+.2} dB)", sp.replay_gain_applied_db).into()
    };

    let buffer_desc: SharedString = format!(
        "{:.0}% filled · {} underruns",
        sp.buffer_fill_pct, sp.underrun_count
    )
    .into();

    let rg_entity = entity.clone();
    let excl_entity = entity.clone();
    let is_exclusive_cfg = state.config.output_mode == OutputMode::Exclusive;

    let output_mode_desc: SharedString = if sp.exclusive_active {
        match sp.device_bit_depth {
            Some(bits) => format!("WASAPI Exclusive ({bits}-bit)").into(),
            None => "WASAPI Exclusive".into(),
        }
    } else if sp.exclusive_fallback_reason.is_some() {
        "Shared Mixer (Exclusive fallback)".into()
    } else {
        "Shared Mixer".into()
    };

    let eq_desc: SharedString = if sp.eq_active {
        let label = sp.eq_preset_name.as_deref().unwrap_or("Custom");
        format!("Active ({label})").into()
    } else {
        "Bypassed".into()
    };

    let limiter_desc: SharedString = if !sp.eq_active {
        "Standby".into()
    } else if sp.limiter_engaged {
        format!("Active (-{:.1} dB)", sp.limiter_reduction_db).into()
    } else {
        "Transparent".into()
    };

    let xfade_desc: SharedString = if sp.crossfade_enabled {
        if state.config.crossfade.album_aware {
            format!("Smart {:.1}s", sp.crossfade_duration_secs).into()
        } else {
            format!("{:.1}s", sp.crossfade_duration_secs).into()
        }
    } else {
        "Off (Gapless)".into()
    };

    let mut device_rows = Vec::new();
    for (idx, dev) in state.audio_devices.iter().enumerate() {
        let is_selected = state
            .config
            .output_device
            .as_deref()
            .map(|d| d == dev.name)
            .unwrap_or(dev.is_default);
        let dev_name = dev.name.clone();
        let e = entity.clone();
        let label: SharedString = format!("{} ({} Hz)", dev.name, dev.default_sample_rate).into();

        device_rows.push(
            div()
                .id(("audio-dev", idx))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .bg(if is_selected {
                    theme.surface_active
                } else {
                    gpui::transparent_black()
                })
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, _, cx| {
                    e.update(cx, |s, cx| {
                        s.select_audio_device(Some(dev_name.clone()), cx)
                    });
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(if is_selected {
                            theme.text_primary
                        } else {
                            theme.text_secondary
                        })
                        .truncate()
                        .child(label),
                )
                .when(is_selected, |el| {
                    el.child(Icon::Check.svg(12.0, theme.accent_primary))
                }),
        );
    }

    let kv_row = |k: &'static str, v: SharedString, highlight: bool| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(div().text_xs().text_color(theme.text_muted).child(k))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if highlight {
                        theme.status_lossless
                    } else {
                        theme.text_primary
                    })
                    .child(v),
            )
    };

    div()
        .id("signal-path-popover")
        .w(px(340.0))
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .p(px(14.0))
        .rounded(px(8.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(6.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Audio Signal Path"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            Button::new(
                                "excl-toggle-btn",
                                if is_exclusive_cfg {
                                    "Exclusive"
                                } else {
                                    "Shared"
                                },
                            )
                            .primary(is_exclusive_cfg)
                            .on_click(move |_, _, cx| {
                                let next = if is_exclusive_cfg {
                                    OutputMode::Shared
                                } else {
                                    OutputMode::Exclusive
                                };
                                excl_entity.update(cx, |s, cx| s.set_output_mode(next, cx));
                            }),
                        )
                        .child(
                            Button::new("rg-cycle-btn", format!("RG: {rg_label}")).on_click(
                                move |_, _, cx| {
                                    rg_entity.update(cx, |s, cx| s.cycle_replay_gain(cx));
                                },
                            ),
                        ),
                ),
        )
        .child(kv_row("Source", source_desc, false))
        .child(kv_row("Output Mode", output_mode_desc, sp.exclusive_active))
        .child(kv_row("ReplayGain", rg_desc, false))
        .child(kv_row("Equalizer", eq_desc, sp.eq_active))
        .child(kv_row("Limiter", limiter_desc, false))
        .child(kv_row("Crossfade", xfade_desc, false))
        .child(kv_row(
            "Resampler",
            resampler_desc,
            !sp.resampler_active && sp.source_sample_rate > 0,
        ))
        .child(kv_row("Ring Buffer", buffer_desc, false))
        .child(
            div()
                .pt(px(6.0))
                .border_t_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child("Output Device"),
                )
                .children(device_rows),
        )
}

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}
