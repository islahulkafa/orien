use crate::Theme;
use gpui::{App, Hsla, IntoElement, ParentElement, SharedString, Styled, div, px, relative, rgb};
use orien_core::AudioMeterSnapshot;

const METER_MIN_DB: f32 = -60.0;

fn db_to_ratio(db: f32) -> f32 {
    ((db - METER_MIN_DB) / (0.0 - METER_MIN_DB)).clamp(0.0, 1.0)
}

fn level_color(db: f32, theme: &Theme) -> Hsla {
    if db >= -1.0 {
        rgb(0xDC2626).into()
    } else if db >= -10.0 {
        rgb(0xD97706).into()
    } else {
        theme.status_lossless
    }
}

pub struct AudioMeterPanel;

impl AudioMeterPanel {
    pub fn full(snap: AudioMeterSnapshot, cx: &App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let tp_color = if snap.clip_detected || snap.true_peak_dbtp > 0.0 {
            rgb(0xDC2626).into()
        } else {
            theme.text_primary
        };
        let tp_text: SharedString = if snap.true_peak_dbtp <= -59.5 {
            "-inf dBTP".into()
        } else {
            format!("{:+.1} dBTP", snap.true_peak_dbtp).into()
        };
        let lufs_text: SharedString = if snap.momentary_lufs <= -69.5 {
            "-inf LUFS".into()
        } else {
            format!("{:.1} LUFS", snap.momentary_lufs).into()
        };
        let corr_text: SharedString = format!("{:+.2}", snap.correlation).into();
        let corr_pct = ((snap.correlation + 1.0) * 0.5).clamp(0.0, 1.0);
        let corr_color: Hsla = if snap.correlation < -0.2 {
            rgb(0xDC2626).into()
        } else if snap.correlation < 0.15 {
            rgb(0xD97706).into()
        } else {
            theme.status_lossless
        };

        let meter_row = |ch: &'static str, peak_db: f32, rms_db: f32, hold_db: f32| {
            let rms_ratio = db_to_ratio(rms_db);
            let peak_ratio = db_to_ratio(peak_db);
            let hold_ratio = db_to_ratio(hold_db);
            let bar_col = level_color(peak_db, theme);
            let rms_col = Hsla { a: 0.92, ..bar_col };
            let peak_col = Hsla { a: 0.42, ..bar_col };

            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(12.0))
                        .text_size(px(10.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(ch),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(7.0))
                        .rounded(px(3.5))
                        .bg(theme.surface_base)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .relative()
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(relative(peak_ratio))
                                .bg(peak_col),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(relative(rms_ratio))
                                .bg(rms_col),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(relative((hold_ratio * 0.985).clamp(0.0, 0.985)))
                                .w(px(2.0))
                                .bg(theme.text_primary),
                        ),
                )
                .child(
                    div()
                        .w(px(42.0))
                        .text_right()
                        .text_size(px(10.0))
                        .text_color(theme.text_muted)
                        .child(if peak_db <= -59.5 {
                            "-inf".to_string()
                        } else {
                            format!("{peak_db:.1}")
                        }),
                )
        };

        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(meter_row(
                "L",
                snap.peak_l_db,
                snap.rms_l_db,
                snap.peak_hold_l_db,
            ))
            .child(meter_row(
                "R",
                snap.peak_r_db,
                snap.rms_r_db,
                snap.peak_hold_r_db,
            ))
            .child(
                div()
                    .pt(px(2.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("TP"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(tp_color)
                                    .child(tp_text),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("M"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(lufs_text),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .w(px(36.0))
                                    .h(px(5.0))
                                    .rounded(px(2.5))
                                    .bg(theme.surface_base)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .relative()
                                    .child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .bottom_0()
                                            .left(relative((corr_pct * 0.88).clamp(0.0, 0.88)))
                                            .w(px(4.0))
                                            .rounded(px(2.0))
                                            .bg(corr_color),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child(corr_text),
                            ),
                    ),
            )
    }

    pub fn compact(snap: AudioMeterSnapshot, tint: Option<Hsla>, cx: &App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let l_ratio = db_to_ratio(snap.peak_l_db);
        let r_ratio = db_to_ratio(snap.peak_r_db);
        let l_col = level_color(snap.peak_l_db, theme);
        let r_col = level_color(snap.peak_r_db, theme);
        let tp_str: SharedString = if snap.true_peak_dbtp <= -59.5 {
            "TP -inf".into()
        } else {
            format!("TP {:+.1} dBTP", snap.true_peak_dbtp).into()
        };
        let lufs_str: SharedString = if snap.momentary_lufs <= -69.5 {
            "M -inf LUFS".into()
        } else {
            format!("M {:.1} LUFS", snap.momentary_lufs).into()
        };
        let corr_str: SharedString = format!("Ph {:+.2}", snap.correlation).into();

        let bg_color = tint.unwrap_or_else(|| theme.surface_elevated.opacity(0.75));
        let border_color = tint
            .map(|c| Hsla {
                a: (c.a * 1.6).clamp(0.12, 0.35),
                ..c
            })
            .unwrap_or(theme.border_subtle);

        div()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(bg_color)
            .border_1()
            .border_color(border_color)
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .w(px(140.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .h(px(4.0))
                            .rounded(px(2.0))
                            .bg(theme.surface_base)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(l_ratio)).bg(l_col)),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .rounded(px(2.0))
                            .bg(theme.surface_base)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(r_ratio)).bg(r_col)),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if snap.clip_detected {
                        rgb(0xDC2626).into()
                    } else {
                        theme.text_secondary
                    })
                    .child(tp_str),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(lufs_str),
            )
            .child(div().text_xs().text_color(theme.text_muted).child(corr_str))
    }
}
