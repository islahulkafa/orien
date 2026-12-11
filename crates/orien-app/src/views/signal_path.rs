use crate::state::AppState;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_core::{DitherMode, EqMode, OutputMode, ReplayGainMode, format_rate_khz};
use orien_ui::{AudioMeterPanel, Button, Icon, Theme};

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
            "{} / {} Hz / {} / {} ch",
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
            "{} ({} Hz -> {} Hz, {})",
            sp.resampler_profile.label(),
            sp.source_sample_rate,
            sp.device_sample_rate,
            sp.resampler_profile.spec_label()
        )
        .into()
    } else if sp.source_sample_rate > 0 {
        "Bypassed (Bit-Matched)".into()
    } else {
        format!("Standby ({})", sp.resampler_profile.label()).into()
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

    let buffer_desc: SharedString = if let Some(ms) = sp.output_buffer_ms {
        format!(
            "{} ({ms:.1} ms) / {:.0}% / {} underruns",
            sp.buffer_profile.label(),
            sp.buffer_fill_pct,
            sp.underrun_count
        )
        .into()
    } else {
        format!(
            "{} / {:.0}% / {} underruns",
            sp.buffer_profile.label(),
            sp.buffer_fill_pct,
            sp.underrun_count
        )
        .into()
    };

    let dither_desc: SharedString = if sp.exclusive_active && sp.device_bit_depth == Some(32) {
        "N/A (32-bit Float)".into()
    } else if sp.dither_mode == DitherMode::Auto {
        if sp.dither_active {
            "Auto (TPDF Active)".into()
        } else {
            "Auto (Bit-Exact)".into()
        }
    } else if sp.dither_active {
        format!("{} (Active)", sp.dither_mode.label()).into()
    } else {
        sp.dither_mode.label().into()
    };

    let rg_entity = entity.clone();
    let excl_entity = entity.clone();
    let is_exclusive_cfg = state.config.output_mode == OutputMode::Exclusive;

    let output_mode_desc: SharedString = if sp.exclusive_active {
        match (sp.device_bit_depth, sp.exclusive_negotiated_from) {
            (Some(bits), Some(from_sr)) => format!(
                "WASAPI Exclusive ({bits}-bit, {} -> {} kHz)",
                format_rate_khz(from_sr),
                format_rate_khz(sp.device_sample_rate)
            )
            .into(),
            (Some(bits), None) => format!("WASAPI Exclusive ({bits}-bit)").into(),
            (None, Some(from_sr)) => format!(
                "WASAPI Exclusive ({} -> {} kHz)",
                format_rate_khz(from_sr),
                format_rate_khz(sp.device_sample_rate)
            )
            .into(),
            (None, None) => "WASAPI Exclusive".into(),
        }
    } else if sp.exclusive_fallback_reason.is_some() {
        "Shared Mixer (Exclusive fallback)".into()
    } else {
        "Shared Mixer".into()
    };

    let eq_desc: SharedString = if sp.dsp_bypass_all {
        "Bypassed (Direct)".into()
    } else if sp.eq_active {
        let mode_lbl = match sp.eq_mode {
            EqMode::Graphic => "Graphic",
            EqMode::Parametric => "Parametric",
        };
        let label = sp.eq_preset_name.as_deref().unwrap_or("Custom");
        format!("{mode_lbl} ({label})").into()
    } else {
        "Bypassed".into()
    };

    let bs2b_desc: SharedString = if sp.dsp_bypass_all {
        "Bypassed (Direct)".into()
    } else if sp.bs2b_active {
        sp.bs2b_label
            .clone()
            .unwrap_or_else(|| "Active".to_string())
            .into()
    } else {
        "Bypassed".into()
    };

    let convolver_desc: SharedString = if sp.dsp_bypass_all {
        "Bypassed (Direct)".into()
    } else if let Some(ref err) = sp.convolver_error {
        format!("Error ({err})").into()
    } else if sp.convolver_active {
        let name = sp.convolver_label.as_deref().unwrap_or("IR");
        let wet_pct = (sp.convolver_wet_mix.clamp(0.0, 1.0) * 100.0).round() as u32;
        let resampled_tag = if sp.convolver_resampled {
            ", Resampled"
        } else {
            ""
        };
        format!(
            "{name} ({}ch, {} taps, {wet_pct}% wet{resampled_tag})",
            sp.convolver_channels, sp.convolver_taps
        )
        .into()
    } else {
        "Bypassed".into()
    };

    let stereo_desc: SharedString = if sp.dsp_bypass_all {
        "Bypassed (Direct)".into()
    } else {
        let bal_pct = (sp.stereo_balance * 100.0).round() as i32;
        match (sp.mono_downmix, bal_pct) {
            (true, 0) => "Mono Downmix".into(),
            (true, p) if p < 0 => format!("Mono / L {}%", p.abs()).into(),
            (true, p) => format!("Mono / R {p}%").into(),
            (false, 0) => "Stereo (Unity)".into(),
            (false, p) if p < 0 => format!("Balance L {}%", p.abs()).into(),
            (false, p) => format!("Balance R {p}%").into(),
        }
    };

    let limiter_desc: SharedString = if sp.dsp_bypass_all
        || (!sp.eq_active
            && !sp.convolver_active
            && !sp.bs2b_active
            && !sp.mono_downmix
            && sp.stereo_balance.abs() < 1e-3)
    {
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

        let has_profile = state.config.device_profiles.contains_key(&dev.name);

        device_rows.push(
            div()
                .id(("audio-dev", idx))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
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
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(if is_selected {
                            theme.text_primary
                        } else {
                            theme.text_secondary
                        })
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(has_profile, |el| {
                            el.child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(theme.surface_base)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("Profile"),
                            )
                        })
                        .when(is_selected, |el| {
                            el.child(Icon::Check.svg(12.0, theme.text_primary))
                        }),
                ),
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
        .p(px(16.0))
        .rounded(px(12.0))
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
        .child(kv_row("Convolver", convolver_desc, sp.convolver_active))
        .child(kv_row("Crossfeed", bs2b_desc, sp.bs2b_active))
        .child(kv_row(
            "Stereo",
            stereo_desc,
            !sp.dsp_bypass_all && (sp.mono_downmix || sp.stereo_balance.abs() >= 1e-3),
        ))
        .child(kv_row("Limiter", limiter_desc, false))
        .child(kv_row("Dithering", dither_desc, sp.dither_active))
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
                        .child("Output Metering (Post-DSP)"),
                )
                .child(AudioMeterPanel::full(state.meter_snapshot, cx)),
        )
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
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child("Output Device"),
                        )
                        .when(state.config.enable_device_profiles, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("Auto-Profiles On"),
                            )
                        }),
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
