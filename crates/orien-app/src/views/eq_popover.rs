use crate::state::{AppState, DspPopoverTab};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use orien_core::{Bs2bPreset, EQ_BAND_LABELS, EqMode, EqPreset};
use orien_ui::{
    Button, EqCurveGraph, FONT_MONO, Icon, SegmentButton, SegmentedTray, Slider, Theme,
    ToggleSwitch, VerticalSlider,
};

pub fn render_eq_popover(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let eq = &state.config.eq;
    let dsp = &state.config.dsp;
    let sp = state.signal_path();

    let any_dsp_enabled = eq.enabled || dsp.has_spatial_or_stereo_active();
    let status_label: SharedString = if dsp.bypass_all {
        "Direct Bypass".into()
    } else if !any_dsp_enabled {
        "Bypassed".into()
    } else if sp.limiter_engaged {
        format!("Limiting -{:.1} dB", sp.limiter_reduction_db).into()
    } else {
        "Headroom OK".into()
    };

    let status_color = if dsp.bypass_all || !any_dsp_enabled {
        theme.text_muted
    } else if sp.limiter_engaged {
        theme.accent_primary
    } else {
        theme.status_lossless
    };

    let e_bypass = entity.clone();
    let e_tab_eq = entity.clone();
    let e_tab_sp = entity.clone();
    let e_tab_conv = entity.clone();

    div()
        .id("eq-popover")
        .w(px(620.0))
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
        .gap(px(12.0))
        // Header with DSP title, tabs, status pill, and Direct Bypass toggle
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(10.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Audio DSP"),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(theme.surface_recessed)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(status_color)
                                .child(status_label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            SegmentedTray::new()
                                .child(
                                    SegmentButton::new(
                                        "dsp-tab-eq",
                                        "Equalizer",
                                        state.dsp_popover_tab == DspPopoverTab::Equalizer,
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            e_tab_eq.update(cx, |s, cx| {
                                                s.set_dsp_popover_tab(DspPopoverTab::Equalizer, cx)
                                            });
                                        },
                                    ),
                                )
                                .child(
                                    SegmentButton::new(
                                        "dsp-tab-spatial",
                                        "Spatial & Stereo",
                                        state.dsp_popover_tab == DspPopoverTab::Spatial,
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            e_tab_sp.update(cx, |s, cx| {
                                                s.set_dsp_popover_tab(DspPopoverTab::Spatial, cx)
                                            });
                                        },
                                    ),
                                )
                                .child(
                                    SegmentButton::new(
                                        "dsp-tab-convolver",
                                        "Convolver",
                                        state.dsp_popover_tab == DspPopoverTab::Convolver,
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            e_tab_conv.update(cx, |s, cx| {
                                                s.set_dsp_popover_tab(DspPopoverTab::Convolver, cx)
                                            });
                                        },
                                    ),
                                ),
                        )
                        .child(
                            Button::new(
                                "dsp-bypass-all",
                                if dsp.bypass_all {
                                    "Direct: On"
                                } else {
                                    "Direct"
                                },
                            )
                            .compact(true)
                            .primary(dsp.bypass_all)
                            .on_click(move |_, _, cx| {
                                e_bypass.update(cx, |s, cx| {
                                    s.set_dsp_bypass_all(!s.config.dsp.bypass_all, cx)
                                });
                            }),
                        ),
                ),
        )
        .when(state.dsp_popover_tab == DspPopoverTab::Equalizer, |el| {
            el.child(render_equalizer_tab(state, entity, cx))
        })
        .when(state.dsp_popover_tab == DspPopoverTab::Spatial, |el| {
            el.child(render_spatial_tab(state, entity, cx))
        })
        .when(state.dsp_popover_tab == DspPopoverTab::Convolver, |el| {
            el.child(render_convolver_tab(state, entity, cx))
        })
}

fn render_equalizer_tab(state: &AppState, entity: &Entity<AppState>, cx: &App) -> gpui::Div {
    let eq = &state.config.eq;
    let active_ui = eq.enabled && !state.config.dsp.bypass_all;

    let e_mode_g = entity.clone();
    let e_mode_p = entity.clone();
    let e_toggle = entity.clone();
    let e_reset = entity.clone();

    let controls_row = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            SegmentedTray::new()
                .child(
                    SegmentButton::new(
                        "eq-mode-graphic",
                        "10-Band Graphic",
                        eq.mode == EqMode::Graphic,
                    )
                    .on_click(move |_, _, cx| {
                        e_mode_g.update(cx, |s, cx| s.set_eq_mode(EqMode::Graphic, cx));
                    }),
                )
                .child(
                    SegmentButton::new(
                        "eq-mode-parametric",
                        "Parametric / AutoEQ",
                        eq.mode == EqMode::Parametric,
                    )
                    .on_click(move |_, _, cx| {
                        e_mode_p.update(cx, |s, cx| s.set_eq_mode(EqMode::Parametric, cx));
                    }),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(Button::new("eq-reset-btn", "Reset").compact(true).on_click(
                    move |_, _, cx| {
                        e_reset.update(cx, |s, cx| match s.config.eq.mode {
                            EqMode::Graphic => s.reset_eq(cx),
                            EqMode::Parametric => s.reset_parametric_eq(cx),
                        });
                    },
                ))
                .child(ToggleSwitch::new("eq-master-toggle", eq.enabled).on_toggle(
                    move |_, _, cx| {
                        e_toggle.update(cx, |s, cx| s.set_eq_enabled(!s.config.eq.enabled, cx));
                    },
                )),
        );

    let sample_rate = state.signal_path().device_sample_rate.max(48_000);
    let curve_box = render_eq_curve_section(eq, sample_rate, active_ui, cx);

    if eq.mode == EqMode::Graphic {
        render_graphic_eq_body(state, entity, active_ui, controls_row, curve_box, cx)
    } else {
        render_parametric_eq_body(state, entity, active_ui, controls_row, curve_box, cx)
    }
}

fn render_eq_curve_section(
    eq: &orien_core::EqConfig,
    sample_rate: u32,
    active_ui: bool,
    cx: &App,
) -> gpui::Div {
    let theme = Theme::get(cx);
    let axis_labels = ["31", "125", "500", "2k", "8k", "16k"];
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(EqCurveGraph::new("eq-curve-graph", eq.clone(), sample_rate, active_ui).height(88.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(6.0))
                .children(
                    axis_labels
                        .into_iter()
                        .map(|lbl| div().text_xs().text_color(theme.text_muted).child(lbl)),
                )
                .child(div().text_xs().text_color(theme.text_muted).child("±15 dB")),
        )
}

fn render_graphic_eq_body(
    state: &AppState,
    entity: &Entity<AppState>,
    active_ui: bool,
    controls_row: gpui::Div,
    curve_box: gpui::Div,
    cx: &App,
) -> gpui::Div {
    let theme = Theme::get(cx);
    let eq = &state.config.eq;
    let e_save = entity.clone();
    let e_preamp = entity.clone();

    let mut preset_chips = Vec::new();
    for (idx, preset) in EqPreset::builtins().into_iter().enumerate() {
        let is_active = eq
            .active_preset
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(&preset.name));
        let e = entity.clone();
        let p_clone = preset.clone();
        let name: SharedString = preset.name.into();
        preset_chips.push(
            Button::new(("eq-builtin", idx), name)
                .primary(is_active)
                .on_click(move |_, _, cx| {
                    e.update(cx, |s, cx| s.apply_eq_preset(&p_clone, cx));
                })
                .into_any_element(),
        );
    }

    for (idx, preset) in eq.custom_presets.iter().enumerate() {
        let is_active = eq
            .active_preset
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(&preset.name));
        let e_apply = entity.clone();
        let e_del = entity.clone();
        let p_clone = preset.clone();
        let del_name = preset.name.clone();
        let label: SharedString = preset.name.clone().into();
        preset_chips.push(
            div()
                .id(("eq-custom-wrap", idx))
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    Button::new(("eq-custom", idx), label)
                        .primary(is_active)
                        .on_click(move |_, _, cx| {
                            e_apply.update(cx, |s, cx| s.apply_eq_preset(&p_clone, cx));
                        }),
                )
                .child(
                    div()
                        .id(("eq-custom-del", idx))
                        .w(px(18.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(move |_, _, cx| {
                            e_del.update(cx, |s, cx| s.delete_custom_eq_preset(&del_name, cx));
                        })
                        .child(Icon::Close.svg(10.0, theme.text_muted)),
                )
                .into_any_element(),
        );
    }

    let preamp_norm = ((eq.preamp_db + 12.0) / 24.0).clamp(0.0, 1.0);
    let preamp_text: SharedString = format!("{:+.1}", eq.preamp_db).into();

    let mut band_cols = Vec::new();
    for (idx, &freq_label) in EQ_BAND_LABELS.iter().enumerate() {
        let db = eq.bands_db[idx];
        let norm = ((db + 12.0) / 24.0).clamp(0.0, 1.0);
        let db_text: SharedString = format!("{db:+.1}").into();
        let e_band = entity.clone();

        band_cols.push(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(if active_ui {
                            theme.text_secondary
                        } else {
                            theme.text_muted
                        })
                        .child(db_text),
                )
                .child(
                    VerticalSlider::new(("eq-band", idx), norm)
                        .height(132.0)
                        .enabled(active_ui)
                        .on_change(move |ratio, _, cx| {
                            let new_db = ((ratio * 24.0) - 12.0).round();
                            e_band.update(cx, |s, cx| s.set_eq_band(idx, new_db, cx));
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(freq_label),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(controls_row)
        .child(curve_box)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().flex().flex_wrap().gap(px(6.0)).children(preset_chips))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(state.eq_preset_input.clone()))
                        .child(Button::new("eq-save-preset", "Save Preset").on_click(
                            move |_, win, cx| {
                                e_save.update(cx, |s, cx| s.save_custom_eq_preset(win, cx));
                            },
                        )),
                ),
        )
        .child(
            div()
                .pt(px(6.0))
                .flex()
                .items_stretch()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(48.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(if active_ui {
                                    theme.text_secondary
                                } else {
                                    theme.text_muted
                                })
                                .child(preamp_text),
                        )
                        .child(
                            VerticalSlider::new("eq-preamp", preamp_norm)
                                .height(132.0)
                                .enabled(active_ui)
                                .on_change(move |ratio, _, cx| {
                                    let new_db = ((ratio * 24.0) - 12.0).round();
                                    e_preamp.update(cx, |s, cx| s.set_eq_preamp(new_db, cx));
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child("Pre"),
                        ),
                )
                .child(div().w(px(1.0)).bg(theme.border_subtle))
                .child(div().flex_1().flex().items_center().children(band_cols)),
        )
}

fn render_parametric_eq_body(
    state: &AppState,
    entity: &Entity<AppState>,
    _active_ui: bool,
    controls_row: gpui::Div,
    curve_box: gpui::Div,
    cx: &App,
) -> gpui::Div {
    let theme = Theme::get(cx);
    let eq = &state.config.eq;
    let e_import = entity.clone();
    let e_export = entity.clone();
    let e_save = entity.clone();
    let e_add = entity.clone();
    let e_preamp = entity.clone();

    let preamp_norm = ((eq.parametric_preamp_db + 24.0) / 36.0).clamp(0.0, 1.0);
    let preamp_label: SharedString = format!("{:+.1} dB", eq.parametric_preamp_db).into();

    let mut profile_chips = Vec::new();
    for (idx, profile) in eq.parametric_profiles.iter().enumerate() {
        let is_active = eq
            .active_parametric_profile
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(&profile.name));
        let e_apply = entity.clone();
        let e_del = entity.clone();
        let p_clone = profile.clone();
        let del_name = profile.name.clone();
        let label: SharedString = profile.name.clone().into();
        profile_chips.push(
            div()
                .id(("peq-prof-wrap", idx))
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    Button::new(("peq-prof", idx), label)
                        .primary(is_active)
                        .on_click(move |_, _, cx| {
                            e_apply.update(cx, |s, cx| s.apply_parametric_profile(&p_clone, cx));
                        }),
                )
                .child(
                    div()
                        .id(("peq-prof-del", idx))
                        .w(px(18.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(move |_, _, cx| {
                            e_del.update(cx, |s, cx| s.delete_parametric_profile(&del_name, cx));
                        })
                        .child(Icon::Close.svg(10.0, theme.text_muted)),
                )
                .into_any_element(),
        );
    }

    let mut band_rows = Vec::new();
    for (idx, band) in eq.parametric_bands.iter().enumerate() {
        let e_tog = entity.clone();
        let e_type = entity.clone();
        let e_f_dn = entity.clone();
        let e_f_up = entity.clone();
        let e_g_dn = entity.clone();
        let e_g_up = entity.clone();
        let e_q_dn = entity.clone();
        let e_q_up = entity.clone();
        let e_rm = entity.clone();

        let freq_text: SharedString = format!("{:.0} Hz", band.freq_hz).into();
        let gain_text: SharedString = if band.filter_type.uses_gain() {
            format!("{:+.1} dB", band.gain_db).into()
        } else {
            "—".into()
        };
        let q_text: SharedString = format!("Q {:.2}", band.q).into();

        band_rows.push(
            div()
                .id(("peq-band-row", idx))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(theme.surface_base)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    ToggleSwitch::new(("peq-band-on", idx), band.enabled).on_toggle(
                        move |_, _, cx| {
                            e_tog.update(cx, |s, cx| s.toggle_parametric_band(idx, cx));
                        },
                    ),
                )
                .child(
                    Button::new(("peq-type", idx), band.filter_type.short_label()).on_click(
                        move |_, _, cx| {
                            e_type.update(cx, |s, cx| s.cycle_parametric_band_type(idx, cx));
                        },
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            Button::new(("peq-fdn", idx), "-").on_click(move |_, _, cx| {
                                e_f_dn
                                    .update(cx, |s, cx| s.nudge_parametric_band_freq(idx, 0.9, cx));
                            }),
                        )
                        .child(
                            div()
                                .w(px(66.0))
                                .text_center()
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(freq_text),
                        )
                        .child(
                            Button::new(("peq-fup", idx), "+").on_click(move |_, _, cx| {
                                e_f_up
                                    .update(cx, |s, cx| s.nudge_parametric_band_freq(idx, 1.1, cx));
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            Button::new(("peq-gdn", idx), "-").on_click(move |_, _, cx| {
                                e_g_dn.update(cx, |s, cx| {
                                    s.nudge_parametric_band_gain(idx, -0.5, cx)
                                });
                            }),
                        )
                        .child(
                            div()
                                .w(px(56.0))
                                .text_center()
                                .text_xs()
                                .text_color(if band.filter_type.uses_gain() {
                                    theme.text_primary
                                } else {
                                    theme.text_muted
                                })
                                .child(gain_text),
                        )
                        .child(
                            Button::new(("peq-gup", idx), "+").on_click(move |_, _, cx| {
                                e_g_up
                                    .update(cx, |s, cx| s.nudge_parametric_band_gain(idx, 0.5, cx));
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            Button::new(("peq-qdn", idx), "-").on_click(move |_, _, cx| {
                                e_q_dn.update(cx, |s, cx| s.nudge_parametric_band_q(idx, -0.1, cx));
                            }),
                        )
                        .child(
                            div()
                                .w(px(46.0))
                                .text_center()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(q_text),
                        )
                        .child(
                            Button::new(("peq-qup", idx), "+").on_click(move |_, _, cx| {
                                e_q_up.update(cx, |s, cx| s.nudge_parametric_band_q(idx, 0.1, cx));
                            }),
                        ),
                )
                .child(
                    div()
                        .id(("peq-del", idx))
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(move |_, _, cx| {
                            e_rm.update(cx, |s, cx| s.remove_parametric_band(idx, cx));
                        })
                        .child(Icon::Close.svg(11.0, theme.text_muted)),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(controls_row)
        .child(curve_box)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            Button::new("peq-import-btn", "Import AutoEQ .txt")
                                .primary(true)
                                .on_click(move |_, _, cx| {
                                    e_import.update(cx, |s, cx| s.import_parametric_eq_dialog(cx));
                                }),
                        )
                        .child(
                            Button::new("peq-export-btn", "Export .txt").on_click(
                                move |_, _, cx| {
                                    e_export.update(cx, |s, cx| s.export_parametric_eq_dialog(cx));
                                },
                            ),
                        )
                        .child(Button::new("peq-add-band", "+ Add Band").on_click(
                            move |_, _, cx| {
                                e_add.update(cx, |s, cx| s.add_parametric_band(cx));
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().text_xs().text_color(theme.text_muted).child("Preamp"))
                        .child(
                            Slider::new("peq-preamp-slider", preamp_norm)
                                .width(110.0)
                                .on_change(move |v, _, cx| {
                                    let db = (((v * 36.0) - 24.0) * 2.0).round() * 0.5;
                                    e_preamp.update(cx, |s, cx| s.set_parametric_preamp(db, cx));
                                }),
                        )
                        .child(
                            div()
                                .w(px(52.0))
                                .text_right()
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(preamp_label),
                        ),
                ),
        )
        .when(!profile_chips.is_empty(), |el| {
            el.child(div().flex().flex_wrap().gap(px(6.0)).children(profile_chips))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(state.eq_preset_input.clone()))
                .child(Button::new("peq-save-profile", "Save Profile").on_click(
                    move |_, win, cx| {
                        e_save.update(cx, |s, cx| s.save_parametric_profile(win, cx));
                    },
                )),
        )
        .child(
            div()
                .id("peq-bands-scroll")
                .max_h(px(210.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .when(band_rows.is_empty(), |el| {
                    el.child(
                        div()
                            .p(px(14.0))
                            .rounded(px(6.0))
                            .bg(theme.surface_base)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("No parametric bands configured. Import an EqualizerAPO / AutoEQ .txt file or click + Add Band."),
                    )
                })
                .children(band_rows),
        )
}

fn render_spatial_tab(state: &AppState, entity: &Entity<AppState>, cx: &App) -> gpui::Div {
    let theme = Theme::get(cx);
    let dsp = &state.config.dsp;
    let bs2b = &dsp.bs2b;
    let (eff_hz, eff_feed) = bs2b.effective_params();

    let e_bs2b_en = entity.clone();
    let e_cutoff = entity.clone();
    let e_feed = entity.clone();
    let e_bal = entity.clone();
    let e_bal_reset = entity.clone();
    let e_mono = entity.clone();

    let cutoff_norm = ((eff_hz as f32 - 300.0) / 1700.0).clamp(0.0, 1.0);
    let feed_norm = ((eff_feed - 1.0) / 14.0).clamp(0.0, 1.0);
    let balance_norm = ((dsp.balance + 1.0) * 0.5).clamp(0.0, 1.0);
    let balance_pct = (dsp.balance * 100.0).round() as i32;
    let balance_label: SharedString = if balance_pct == 0 {
        "Center".into()
    } else if balance_pct < 0 {
        format!("L {}%", balance_pct.abs()).into()
    } else {
        format!("R {}%", balance_pct).into()
    };

    let cutoff_label: SharedString = format!("{eff_hz} Hz").into();
    let feed_label: SharedString = format!("{eff_feed:.1} dB").into();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // BS2B Headphone Crossfeed
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.surface_base)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Headphone Crossfeed (Bauer BS2B)"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("Reduces headphone listening fatigue with natural interaural blending; bypassed when Mono is active."),
                                ),
                        )
                        .child(
                            ToggleSwitch::new("dsp-bs2b-toggle", bs2b.enabled).on_toggle(
                                move |_, _, cx| {
                                    e_bs2b_en.update(cx, |s, cx| {
                                        s.set_bs2b_enabled(!s.config.dsp.bs2b.enabled, cx)
                                    });
                                },
                            ),
                        ),
                )
                .child(
                    SegmentedTray::new().children(
                        Bs2bPreset::ALL.into_iter().enumerate().map(|(idx, preset)| {
                            let e = entity.clone();
                            let active = bs2b.enabled && bs2b.preset == preset;
                            SegmentButton::new(("dsp-bs2b-preset", idx), preset.label(), active)
                                .on_click(move |_, _, cx| {
                                    e.update(cx, |s, cx| s.set_bs2b_preset(preset, cx));
                                })
                        }),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Cutoff"),
                                )
                                .child(
                                    Slider::new("dsp-bs2b-cutoff", cutoff_norm)
                                        .width(120.0)
                                        .on_change(move |v, _, cx| {
                                            let hz = (300.0 + v * 1700.0).round() as u32;
                                            e_cutoff.update(cx, |s, cx| {
                                                s.set_bs2b_cutoff_hz(hz, cx)
                                            });
                                        }),
                                )
                                .child(
                                    div()
                                        .w(px(54.0))
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(cutoff_label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Feed"),
                                )
                                .child(
                                    Slider::new("dsp-bs2b-feed", feed_norm)
                                        .width(120.0)
                                        .on_change(move |v, _, cx| {
                                            let db = ((1.0 + v * 14.0) * 2.0).round() * 0.5;
                                            e_feed.update(cx, |s, cx| s.set_bs2b_feed_db(db, cx));
                                        }),
                                )
                                .child(
                                    div()
                                        .w(px(46.0))
                                        .text_right()
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(feed_label),
                                ),
                        ),
                ),
        )
        // Stereo Balance & Mono Downmix
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.surface_base)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Stereo L / R Balance"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Slider::new("dsp-balance-slider", balance_norm)
                                        .width(160.0)
                                        .on_change(move |v, _, cx| {
                                            let bal = (v * 2.0) - 1.0;
                                            e_bal.update(cx, |s, cx| s.set_stereo_balance(bal, cx));
                                        }),
                                )
                                .child(
                                    div()
                                        .w(px(52.0))
                                        .text_right()
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(balance_label),
                                )
                                .child(
                                    Button::new("dsp-balance-center", "Center").on_click(
                                        move |_, _, cx| {
                                            e_bal_reset.update(cx, |s, cx| {
                                                s.set_stereo_balance(0.0, cx)
                                            });
                                        },
                                    ),
                                ),
                        ),
                )
                .child(
                    div()
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Mono Downmix"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("Sums L + R equally before channel balance for single-driver monitoring."),
                                ),
                        )
                        .child(
                            ToggleSwitch::new("dsp-mono-toggle", dsp.mono_downmix).on_toggle(
                                move |_, _, cx| {
                                    e_mono.update(cx, |s, cx| {
                                        s.set_mono_downmix(!s.config.dsp.mono_downmix, cx)
                                    });
                                },
                            ),
                        ),
                ),
        )
}

fn render_convolver_tab(state: &AppState, entity: &Entity<AppState>, cx: &App) -> gpui::Div {
    let theme = Theme::get(cx);
    let conv = &state.config.dsp.convolver;
    let sp = state.signal_path();

    let e_toggle = entity.clone();
    let e_load = entity.clone();
    let e_clear = entity.clone();
    let e_norm = entity.clone();
    let e_gain = entity.clone();
    let e_gain_reset = entity.clone();
    let e_wet = entity.clone();
    let e_save = entity.clone();

    let ir_title: SharedString = conv
        .display_name()
        .unwrap_or_else(|| "No Impulse Response Loaded".to_string())
        .into();

    let meta_line: SharedString = if let Some(ref err) = sp.convolver_error {
        err.clone().into()
    } else if conv.ir_path.is_none() {
        "Load a Mono (1ch), Stereo (2ch), or True Stereo (4ch) .wav / .flac / .aiff IR.".into()
    } else if sp.convolver_taps > 0 {
        let ch_lbl = match sp.convolver_channels {
            1 => "1ch Mono",
            2 => "2ch Stereo",
            4 => "4ch True Stereo",
            n => return_unknown_ch_label(n),
        };
        let dev_sr = sp.device_sample_rate.max(44_100);
        let dur_ms = (sp.convolver_taps as f32 / dev_sr as f32) * 1000.0;
        if sp.convolver_resampled {
            format!(
                "{ch_lbl} | {} -> {} Hz | {} taps ({dur_ms:.1} ms) | Resampled",
                sp.convolver_source_rate, dev_sr, sp.convolver_taps
            )
            .into()
        } else {
            format!(
                "{ch_lbl} | {} Hz | {} taps ({dur_ms:.1} ms)",
                sp.convolver_source_rate, sp.convolver_taps
            )
            .into()
        }
    } else {
        conv.ir_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
            .into()
    };

    let gain_norm = ((conv.gain_db + 18.0) / 36.0).clamp(0.0, 1.0);
    let gain_label: SharedString = format!("{:+.1} dB", conv.gain_db).into();
    let wet_norm = conv.wet_mix.clamp(0.0, 1.0);
    let wet_label: SharedString = format!("{}%", (wet_norm * 100.0).round() as u32).into();

    let saved_chips: Vec<_> = state
        .config
        .saved_ir_profiles
        .iter()
        .enumerate()
        .map(|(idx, prof)| {
            let e_apply = entity.clone();
            let e_del = entity.clone();
            let active = conv.ir_path.as_ref() == Some(&prof.path);
            let label = prof.name.clone();
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .bg(if active {
                    theme.accent_muted
                } else {
                    theme.surface_recessed
                })
                .border_1()
                .border_color(if active {
                    theme.accent_primary
                } else {
                    theme.border_subtle
                })
                .child(
                    div()
                        .id(("conv-prof-apply", idx))
                        .cursor_pointer()
                        .text_xs()
                        .font_weight(if active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(theme.text_primary)
                        .child(label)
                        .on_click(move |_, _, cx| {
                            e_apply.update(cx, |s, cx| s.apply_saved_ir_profile(idx, cx));
                        }),
                )
                .child(
                    div()
                        .id(("conv-prof-del", idx))
                        .cursor_pointer()
                        .px(px(3.0))
                        .text_xs()
                        .text_color(theme.text_muted)
                        .hover(|s| s.text_color(theme.status_danger))
                        .child("x")
                        .on_click(move |_, _, cx| {
                            e_del.update(cx, |s, cx| s.delete_saved_ir_profile(idx, cx));
                        }),
                )
        })
        .collect();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(ToggleSwitch::new("conv-enable-toggle", conv.enabled).on_toggle(
                            move |_, _, cx| {
                                e_toggle.update(cx, |s, cx| {
                                    s.set_convolver_enabled(!s.config.dsp.convolver.enabled, cx)
                                });
                            },
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Partitioned FFT Convolution (IR)"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            Button::new("conv-load-ir", "Load IR...")
                                .compact(true)
                                .on_click(move |_, _, cx| {
                                    e_load.update(cx, |s, cx| s.pick_convolver_ir_dialog(cx));
                                }),
                        )
                        .when(conv.ir_path.is_some(), |el| {
                            el.child(
                                Button::new("conv-clear-ir", "Clear")
                                    .compact(true)
                                    .on_click(move |_, _, cx| {
                                        e_clear.update(cx, |s, cx| s.clear_convolver_ir(cx));
                                    }),
                            )
                        }),
                ),
        )
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.surface_recessed)
                .border_1()
                .border_color(if sp.convolver_error.is_some() {
                    theme.status_danger
                } else {
                    theme.border_subtle
                })
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(ir_title),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(if sp.convolver_error.is_some() {
                            theme.status_danger
                        } else {
                            theme.text_muted
                        })
                        .child(meta_line),
                ),
        )
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.surface_recessed)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Auto-Normalize IR Energy"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("Scales impulse response RMS energy to unity while preserving L/R balance."),
                                ),
                        )
                        .child(
                            ToggleSwitch::new("conv-norm-toggle", conv.auto_normalize).on_toggle(
                                move |_, _, cx| {
                                    e_norm.update(cx, |s, cx| {
                                        s.set_convolver_auto_normalize(
                                            !s.config.dsp.convolver.auto_normalize,
                                            cx,
                                        )
                                    });
                                },
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Gain Trim"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Slider::new("conv-gain-slider", gain_norm)
                                        .width(180.0)
                                        .on_change(move |v, _, cx| {
                                            let db = (v * 36.0) - 18.0;
                                            e_gain.update(cx, |s, cx| s.set_convolver_gain_db(db, cx));
                                        }),
                                )
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .text_right()
                                        .font_family(FONT_MONO)
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(gain_label),
                                )
                                .child(
                                    Button::new("conv-gain-reset", "0 dB")
                                        .compact(true)
                                        .on_click(move |_, _, cx| {
                                            e_gain_reset.update(cx, |s, cx| {
                                                s.set_convolver_gain_db(0.0, cx)
                                            });
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Wet / Dry Mix"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Slider::new("conv-wet-slider", wet_norm)
                                        .width(180.0)
                                        .on_change(move |v, _, cx| {
                                            e_wet.update(cx, |s, cx| s.set_convolver_wet_mix(v, cx));
                                        }),
                                )
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .text_right()
                                        .font_family(FONT_MONO)
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(wet_label),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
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
                                .child("Saved IR Profiles"),
                        )
                        .when(conv.ir_path.is_some(), |el| {
                            el.child(
                                Button::new("conv-save-prof", "Save Current")
                                    .compact(true)
                                    .on_click(move |_, _, cx| {
                                        e_save.update(cx, |s, cx| s.save_current_ir_profile(cx));
                                    }),
                            )
                        }),
                )
                .when(saved_chips.is_empty(), |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("No saved IR profiles yet. Load an IR and click Save Current."),
                    )
                })
                .when(!saved_chips.is_empty(), |el| {
                    el.child(div().flex().flex_wrap().gap(px(6.0)).children(saved_chips))
                }),
        )
}

fn return_unknown_ch_label(ch: u16) -> &'static str {
    match ch {
        1 => "1ch Mono",
        2 => "2ch Stereo",
        4 => "4ch True Stereo",
        _ => "Multi-ch",
    }
}
