use crate::state::AppState;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use orien_core::LrcLibCandidate;
use orien_library::{candidate_to_lyrics, strip_inline_lrc_timestamps};
use orien_ui::{Button, Icon, Theme, format_duration_ms};

pub fn render_lyrics_search_modal(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let Some(ref modal) = state.lyrics_search_modal else {
        return div().into_any_element();
    };

    let track_subtitle: SharedString = format!(
        "{} - {} ({})",
        modal.target_track.artist,
        modal.target_track.title,
        format_duration_ms(modal.target_track.duration_ms)
    )
    .into();
    let target_secs = (modal.target_track.duration_ms / 1_000) as i64;

    let e_backdrop = entity.clone();
    let e_close = entity.clone();
    let e_search = entity.clone();
    let e_reload = entity.clone();
    let e_cancel = entity.clone();

    let preview_lines: Vec<String> = modal
        .selected_index
        .and_then(|idx| modal.results.get(idx))
        .map(|cand| build_preview_lines(cand, 5))
        .unwrap_or_default();

    div()
        .id("lyrics-search-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x0000_0088))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            e_backdrop.update(cx, |s, cx| s.close_lyrics_search_modal(cx));
        })
        .child(
            div()
                .id("lyrics-search-modal-card")
                .w(px(580.0))
                .max_w(px(620.0))
                .max_h(px(580.0))
                .p(px(20.0))
                .rounded(px(12.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border_strong)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Search Lyrics (LRCLIB)"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .truncate()
                                        .child(track_subtitle),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(Button::new("lrc-reload-local", "Reload Local").on_click(
                                    move |_, _, cx| {
                                        e_reload.update(cx, |s, cx| s.reload_local_lyrics(cx));
                                    },
                                ))
                                .child(
                                    div()
                                        .id("lyrics-modal-close")
                                        .w(px(28.0))
                                        .h(px(28.0))
                                        .rounded(px(6.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.surface_hover))
                                        .on_click(move |_, _, cx| {
                                            e_close.update(cx, |s, cx| {
                                                s.close_lyrics_search_modal(cx)
                                            });
                                        })
                                        .child(Icon::Close.svg(14.0, theme.text_secondary)),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(state.lyrics_search_input.clone()))
                        .child(
                            Button::new("lrc-search-submit", "Search")
                                .primary(true)
                                .on_click(move |_, _, cx| {
                                    e_search.update(cx, |s, cx| s.run_lyrics_search(cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .id("lyrics-search-results")
                        .flex_1()
                        .min_h(px(180.0))
                        .max_h(px(260.0))
                        .overflow_y_scroll()
                        .rounded(px(8.0))
                        .bg(theme.surface_base)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .p(px(6.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .when(modal.loading, |el| {
                            el.child(
                                div()
                                    .p(px(16.0))
                                    .text_sm()
                                    .text_color(theme.text_muted)
                                    .child("Searching LRCLIB..."),
                            )
                        })
                        .when(!modal.loading && modal.error.is_some(), |el| {
                            let err_msg: SharedString =
                                modal.error.clone().unwrap_or_default().into();
                            el.child(
                                div()
                                    .p(px(16.0))
                                    .text_sm()
                                    .text_color(gpui::rgb(0xE05252))
                                    .child(err_msg),
                            )
                        })
                        .when(
                            !modal.loading && modal.error.is_none() && modal.results.is_empty(),
                            |el| {
                                el.child(
                                    div()
                                        .p(px(16.0))
                                        .text_sm()
                                        .text_color(theme.text_muted)
                                        .child("No matching lyrics found on LRCLIB."),
                                )
                            },
                        )
                        .when(!modal.loading && modal.error.is_none(), |el| {
                            el.children(modal.results.iter().enumerate().map(|(idx, cand)| {
                                let selected = modal.selected_index == Some(idx);
                                let e_sel = entity.clone();
                                let e_apply = entity.clone();

                                let cand_secs = cand.duration.round() as i64;
                                let delta = cand_secs - target_secs;
                                let dur_label = format_duration_ms(
                                    (cand.duration.max(0.0) * 1000.0).round() as u64,
                                );
                                let delta_label = if delta == 0 {
                                    "exact".to_string()
                                } else {
                                    format!("{delta:+}s")
                                };
                                let meta: SharedString = if cand.album_name.trim().is_empty() {
                                    format!("{} | {dur_label} ({delta_label})", cand.artist_name)
                                } else {
                                    format!(
                                        "{} - {} | {dur_label} ({delta_label})",
                                        cand.artist_name, cand.album_name
                                    )
                                }
                                .into();
                                let title: SharedString = cand.track_name.clone().into();
                                let kind_label: &'static str = if cand.instrumental {
                                    "Instrumental"
                                } else if cand.is_synced() {
                                    "Synced"
                                } else {
                                    "Plain"
                                };

                                div()
                                    .id(("lrc-cand", idx))
                                    .w_full()
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .bg(if selected {
                                        theme.surface_active
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .hover(|s| s.bg(theme.surface_hover))
                                    .on_click(move |_, _, cx| {
                                        e_sel.update(cx, |s, cx| {
                                            s.select_lyrics_search_candidate(idx, cx);
                                        });
                                    })
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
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
                                                    .text_color(theme.text_muted)
                                                    .truncate()
                                                    .child(meta),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .px(px(6.0))
                                                    .py(px(2.0))
                                                    .rounded(px(4.0))
                                                    .bg(theme.surface_elevated)
                                                    .border_1()
                                                    .border_color(theme.border_subtle)
                                                    .text_xs()
                                                    .text_color(theme.text_primary)
                                                    .child(kind_label),
                                            )
                                            .child(
                                                Button::new(("lrc-apply", idx), "Apply").on_click(
                                                    move |_, _, cx| {
                                                        e_apply.update(cx, |s, cx| {
                                                            s.apply_lyrics_search_candidate(
                                                                idx, cx,
                                                            );
                                                        });
                                                    },
                                                ),
                                            ),
                                    )
                            }))
                        }),
                )
                .when(!preview_lines.is_empty(), |el| {
                    el.child(
                        div()
                            .rounded(px(8.0))
                            .bg(theme.surface_base)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .px(px(12.0))
                            .py(px(8.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(preview_lines.into_iter().map(|line| {
                                let text: SharedString = line.into();
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(text)
                            })),
                    )
                })
                .child(div().flex().items_center().justify_end().child(
                    Button::new("lrc-modal-close-btn", "Close").on_click(move |_, _, cx| {
                        e_cancel.update(cx, |s, cx| s.close_lyrics_search_modal(cx));
                    }),
                )),
        )
        .into_any_element()
}

fn build_preview_lines(cand: &LrcLibCandidate, max_lines: usize) -> Vec<String> {
    match candidate_to_lyrics(cand) {
        orien_core::Lyrics::Synced(lines) => lines
            .into_iter()
            .map(|l| strip_inline_lrc_timestamps(&l.text))
            .filter(|l| !l.trim().is_empty())
            .take(max_lines)
            .collect(),
        orien_core::Lyrics::Plain(text) => text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(max_lines)
            .map(str::to_string)
            .collect(),
        orien_core::Lyrics::None => Vec::new(),
    }
}
