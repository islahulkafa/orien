use crate::state::{AppState, TagEditorTab, TagEditorTarget};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, div, hsla, img, prelude::FluentBuilder, px,
};
use orien_library::ArtworkEdit;
use orien_platform::reveal_in_file_manager;
use orien_ui::{Button, Icon, Theme, format_duration_ms};

pub fn render_tag_editor_modal(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let Some(ref ed) = state.tag_editor else {
        return div().into_any_element();
    };

    let (heading, subtitle, hide_track_fields, hide_artist_field, is_selection_batch) = match &ed
        .target
    {
        TagEditorTarget::Single(t) => (
            SharedString::from("Properties & Tags"),
            SharedString::from(format!("{} - {}", t.artist, t.title)),
            false,
            false,
            false,
        ),
        TagEditorTarget::Album { tracks } => (
            SharedString::from("Edit Album Tags"),
            SharedString::from(format!("Applying shared tags to {} tracks", tracks.len())),
            true,
            true,
            false,
        ),
        TagEditorTarget::Selection { tracks, .. } => (
            SharedString::from(format!("Edit Tags ({} Tracks)", tracks.len())),
            SharedString::from(
                "Only modified fields are written; untouched mixed fields remain unchanged per file.",
            ),
            true,
            false,
            true,
        ),
    };

    let e_backdrop = entity.clone();
    let e_tab_tags = entity.clone();
    let e_tab_info = entity.clone();
    let e_pick_art = entity.clone();
    let e_rm_art = entity.clone();
    let e_cancel = entity.clone();
    let e_save = entity.clone();

    let labeled_field = |label: &'static str, input: Entity<orien_ui::TextInput>| {
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .flex_1()
            .min_w_0()
            .child(div().text_xs().text_color(theme.text_muted).child(label))
            .child(input)
    };

    let tab_btn = |id: &'static str, label: &'static str, tab: TagEditorTab, active: bool| {
        let e = if tab == TagEditorTab::Tags {
            e_tab_tags.clone()
        } else {
            e_tab_info.clone()
        };
        div()
            .id(id)
            .px(px(12.0))
            .h(px(28.0))
            .rounded(px(6.0))
            .bg(if active {
                theme.surface_active
            } else {
                theme.surface_sidebar
            })
            .border_1()
            .border_color(if active {
                theme.border_strong
            } else {
                theme.border_subtle
            })
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_hover))
            .on_click(move |_, _, cx| {
                e.update(cx, |s, cx| s.set_tag_editor_tab(tab, cx));
            })
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    })
                    .child(label),
            )
    };

    let art_status_label: SharedString = match &ed.artwork_edit {
        ArtworkEdit::Keep => "Embedded / Cached".into(),
        ArtworkEdit::Replace(p) => format!(
            "Pending: {}",
            p.file_name().and_then(|n| n.to_str()).unwrap_or("image")
        )
        .into(),
        ArtworkEdit::Remove => "Pending removal".into(),
    };

    let body = if ed.tab == TagEditorTab::Tags || hide_track_fields {
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(theme.surface_sidebar)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .size(px(80.0))
                            .rounded(px(6.0))
                            .bg(theme.surface_elevated)
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(ref path) = ed.preview_art_path {
                                img(path.clone())
                                    .size_full()
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                Icon::Image.svg(24.0, theme.text_muted).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child("Cover Artwork"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(art_status_label),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(Button::new("te-art-replace", "Replace...").on_click(
                                        move |_, _, cx| {
                                            e_pick_art.update(cx, |s, cx| {
                                                s.select_tag_editor_artwork(cx)
                                            });
                                        },
                                    ))
                                    .child(Button::new("te-art-remove", "Remove").on_click(
                                        move |_, _, cx| {
                                            e_rm_art
                                                .update(cx, |s, cx| s.clear_tag_editor_artwork(cx));
                                        },
                                    )),
                            ),
                    ),
            )
            .when(!hide_track_fields, |el| {
                el.child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(labeled_field("Title", ed.title.clone()))
                        .child(labeled_field("Artist", ed.artist.clone())),
                )
            })
            .when(is_selection_batch && !hide_artist_field, |el| {
                el.child(labeled_field("Artist", ed.artist.clone()))
            })
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(labeled_field("Album", ed.album.clone()))
                    .child(labeled_field("Album Artist", ed.album_artist.clone())),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .when(!hide_track_fields, |el| {
                        el.child(labeled_field("Track #", ed.track_number.clone()))
                            .child(labeled_field("Disc #", ed.disc_number.clone()))
                    })
                    .child(labeled_field("Year", ed.year.clone()))
                    .child(labeled_field("Genre", ed.genre.clone())),
            )
            .into_any_element()
    } else {
        let TagEditorTarget::Single(ref track) = ed.target else {
            return div().into_any_element();
        };
        let path_for_reveal = track.path.clone();
        let path_str: SharedString = track.path.to_string_lossy().to_string().into();
        let e_embed_rg = entity.clone();

        let kv = |k: &'static str, v: SharedString| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .py(px(4.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(div().text_xs().text_color(theme.text_muted).child(k))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(v),
                )
        };

        let details = ed.details.as_ref();
        let size_str: SharedString = details
            .map(|d| format!("{:.2} MB", d.file_size_bytes as f64 / (1024.0 * 1024.0)))
            .unwrap_or_else(|| "—".to_string())
            .into();
        let sr_str: SharedString = format!("{} Hz", track.sample_rate).into();
        let bit_str: SharedString = track
            .bit_depth
            .map(|b| format!("{b}-bit"))
            .unwrap_or_else(|| "Float / Lossy".to_string())
            .into();
        let br_str: SharedString = track
            .bitrate_kbps
            .map(|b| format!("{b} kbps"))
            .unwrap_or_else(|| "Variable / Lossless".to_string())
            .into();
        let ch_str: SharedString = format!("{} ch", track.channels).into();
        let dur_str: SharedString = format_duration_ms(track.duration_ms).into();
        let pic_str: SharedString = details
            .map(|d| format!("{}", d.embedded_art_count))
            .unwrap_or_else(|| "0".to_string())
            .into();
        let rg_track_str: SharedString = track
            .replay_gain_track_db
            .map(|g| format!("{g:+.2} dB"))
            .unwrap_or_else(|| "Not computed".to_string())
            .into();
        let rg_album_str: SharedString = track
            .replay_gain_album_db
            .map(|g| format!("{g:+.2} dB"))
            .unwrap_or_else(|| "—".to_string())
            .into();
        let rg_peak_str: SharedString = track
            .replay_gain_peak
            .map(|p| format!("{p:.6}"))
            .unwrap_or_else(|| "—".to_string())
            .into();

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(theme.surface_sidebar)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(path_str),
                    )
                    .child(
                        Button::new("te-reveal-file", "Reveal").on_click(move |_, _, _| {
                            reveal_in_file_manager(&path_for_reveal);
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(kv("Codec", track.codec.clone().into()))
                    .child(kv("Sample Rate", sr_str))
                    .child(kv("Bit Depth", bit_str))
                    .child(kv("Bitrate", br_str))
                    .child(kv("Channels", ch_str))
                    .child(kv("Duration", dur_str))
                    .child(kv("File Size", size_str))
                    .child(kv("Embedded Pictures", pic_str))
                    .child(kv("ReplayGain Track", rg_track_str))
                    .child(kv("ReplayGain Album", rg_album_str))
                    .child(kv("Track Peak", rg_peak_str)),
            )
            .when(track.replay_gain_track_db.is_some(), |el| {
                el.child(div().flex().justify_end().child(
                    Button::new("te-write-rg", "Write ReplayGain to File").on_click(
                        move |_, _, cx| {
                            e_embed_rg.update(cx, |s, cx| s.embed_active_track_replay_gain(cx));
                        },
                    ),
                ))
            })
            .into_any_element()
    };

    let save_label: SharedString = if ed.saving { "Saving..." } else { "Save Tags" }.into();

    div()
        .id("tag-editor-backdrop")
        .absolute()
        .inset_0()
        .bg(hsla(0.0, 0.0, 0.0, 0.5))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            e_backdrop.update(cx, |s, cx| s.close_tag_editor(cx));
        })
        .child(
            div()
                .id("tag-editor-card")
                .w(px(560.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .p(px(20.0))
                .rounded(px(12.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border_strong)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(heading),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .truncate()
                                        .child(subtitle),
                                ),
                        )
                        .when(!hide_track_fields, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(tab_btn(
                                        "te-tab-tags",
                                        "Tags & Artwork",
                                        TagEditorTab::Tags,
                                        ed.tab == TagEditorTab::Tags,
                                    ))
                                    .child(tab_btn(
                                        "te-tab-info",
                                        "Stream Info",
                                        TagEditorTab::StreamInfo,
                                        ed.tab == TagEditorTab::StreamInfo,
                                    )),
                            )
                        }),
                )
                .child(body)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme.accent_primary)
                                .truncate()
                                .child(ed.status_msg.clone().unwrap_or_default()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(Button::new("te-cancel", "Close").on_click(
                                    move |_, _, cx| {
                                        e_cancel.update(cx, |s, cx| s.close_tag_editor(cx));
                                    },
                                ))
                                .when(ed.tab == TagEditorTab::Tags || hide_track_fields, |el| {
                                    el.child(
                                        Button::new("te-save", save_label).primary(true).on_click(
                                            move |_, _, cx| {
                                                e_save.update(cx, |s, cx| s.save_tag_editor(cx));
                                            },
                                        ),
                                    )
                                }),
                        ),
                ),
        )
        .into_any_element()
}
