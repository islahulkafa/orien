use crate::state::AppState;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_core::{EQ_BAND_LABELS, EqPreset};
use orien_ui::{Button, Icon, Theme, ToggleSwitch, VerticalSlider};

pub fn render_eq_popover(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let eq = &state.config.eq;
    let sp = state.signal_path();

    let e_toggle = entity.clone();
    let e_reset = entity.clone();
    let e_save = entity.clone();
    let e_preamp = entity.clone();

    let limiter_label: SharedString = if !eq.enabled {
        "Bypassed".into()
    } else if sp.limiter_engaged {
        format!("Limiting -{:.1} dB", sp.limiter_reduction_db).into()
    } else {
        "Headroom OK".into()
    };

    let limiter_color = if !eq.enabled {
        theme.text_muted
    } else if sp.limiter_engaged {
        theme.accent_primary
    } else {
        theme.status_lossless
    };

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
                        .text_color(if eq.enabled {
                            theme.text_secondary
                        } else {
                            theme.text_muted
                        })
                        .child(db_text),
                )
                .child(
                    VerticalSlider::new(("eq-band", idx), norm)
                        .height(132.0)
                        .enabled(eq.enabled)
                        .on_change(move |ratio, _, cx| {
                            let new_db = ((ratio * 24.0) - 12.0).round() * 1.0;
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
        .id("eq-popover")
        .w(px(580.0))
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
        .gap(px(14.0))
        // Header
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(8.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Equalizer"),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(theme.surface_base)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .text_xs()
                                .text_color(limiter_color)
                                .child(limiter_label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            Button::new("eq-reset-btn", "Reset").on_click(move |_, _, cx| {
                                e_reset.update(cx, |s, cx| s.reset_eq(cx));
                            }),
                        )
                        .child(ToggleSwitch::new("eq-master-toggle", eq.enabled).on_toggle(
                            move |_, _, cx| {
                                e_toggle
                                    .update(cx, |s, cx| s.set_eq_enabled(!s.config.eq.enabled, cx));
                            },
                        )),
                ),
        )
        // Preset Chips + Save Custom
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
        // Preamp + 10 ISO Bands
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
                                .text_color(if eq.enabled {
                                    theme.text_secondary
                                } else {
                                    theme.text_muted
                                })
                                .child(preamp_text),
                        )
                        .child(
                            VerticalSlider::new("eq-preamp", preamp_norm)
                                .height(132.0)
                                .enabled(eq.enabled)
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
