use crate::state::{AppState, DspPopoverTab, SettingsTab, UpdateUiState};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, relative,
};
use orien_core::{
    Bs2bPreset, BufferProfile, DitherMode, EqMode, HotkeyAction, OutputMode, ReplayGainMode,
    ResamplerProfile, ThemeMode, VisualizerStyle,
};
use orien_library::ScanPhase;
use orien_ui::{
    Button, FONT_MONO, Icon, SegmentButton, SegmentedTray, Slider, Theme, ToggleSwitch,
};

pub fn render_settings_view(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);

    let e_add = entity.clone();
    let e_scan = entity.clone();
    let e_online = entity.clone();
    let e_preamp = entity.clone();
    let e_xfade_en = entity.clone();
    let e_xfade_dur = entity.clone();
    let e_xfade_alb = entity.clone();
    let e_eq_open = entity.clone();
    let e_close_tray = entity.clone();
    let e_file_assoc = entity.clone();
    let e_hotkeys_en = entity.clone();
    let e_hotkeys_reset = entity.clone();
    let e_discord_en = entity.clone();
    let e_discord_art = entity.clone();
    let e_discord_save = entity.clone();
    let e_lb_en = entity.clone();
    let e_lb_save = entity.clone();
    let e_lfm_en = entity.clone();
    let e_lfm_connect = entity.clone();
    let e_lfm_complete = entity.clone();
    let e_lfm_disconnect = entity.clone();
    let e_scrobble_flush = entity.clone();
    let e_anim_grad = entity.clone();
    let e_vis = entity.clone();

    let mut root_rows = Vec::new();
    for (idx, root) in state.config.library_roots.iter().enumerate() {
        let e_rm = entity.clone();
        let path_buf = root.clone();
        let is_online = root.exists() && root.is_dir();
        let path_str: SharedString = root.to_string_lossy().to_string().into();
        root_rows.push(
            div()
                .id(("settings-root", idx))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(theme.surface_recessed)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(path_str),
                        )
                        .when(!is_online, |el| {
                            el.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(theme.surface_elevated)
                                    .border_1()
                                    .border_color(theme.status_warning.opacity(0.4))
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.0))
                                    .text_color(theme.status_warning)
                                    .child("Offline"),
                            )
                        }),
                )
                .child(
                    Button::new(("rm-root", idx), "Remove")
                        .compact(true)
                        .on_click(move |_, _, cx| {
                            e_rm.update(cx, |s, cx| s.remove_music_folder(&path_buf, cx));
                        }),
                ),
        );
    }

    let rg_mode = state.config.replay_gain_mode;
    let preamp_db = state.config.replay_gain_preamp_db;
    let preamp_norm = ((preamp_db + 6.0) / 12.0).clamp(0.0, 1.0);
    let preamp_label: SharedString = format!("{preamp_db:+.1} dB").into();

    let output_mode = state.config.output_mode;
    let out_mode_btn = |id: &'static str, label: &'static str, target: OutputMode| {
        let e = entity.clone();
        SegmentButton::new(id, label, output_mode == target).on_click(move |_, _, cx| {
            e.update(cx, |s, cx| s.set_output_mode(target, cx));
        })
    };

    let xfade = &state.config.crossfade;
    let xfade_norm = ((xfade.duration_secs - 1.0) / 11.0).clamp(0.0, 1.0);
    let xfade_label: SharedString = format!("{:.1} s", xfade.duration_secs).into();
    let eq_status_label: SharedString = if state.config.dsp.bypass_all {
        "Direct Bypassed".into()
    } else if state.config.eq.enabled {
        match state.config.eq.mode {
            EqMode::Graphic => {
                let name = state.config.eq.active_preset.as_deref().unwrap_or("Custom");
                format!("Graphic ({name})").into()
            }
            EqMode::Parametric => {
                let name = state
                    .config
                    .eq
                    .active_parametric_profile
                    .as_deref()
                    .unwrap_or("Custom");
                format!(
                    "Parametric ({name}, {} bands)",
                    state.config.eq.parametric_bands.len()
                )
                .into()
            }
        }
    } else {
        "Bypassed".into()
    };

    let rg_btn = |id: &'static str, label: &'static str, target: ReplayGainMode| {
        let e = entity.clone();
        SegmentButton::new(id, label, rg_mode == target).on_click(move |_, _, cx| {
            e.update(cx, |s, cx| s.set_replay_gain_mode(target, cx));
        })
    };

    let theme_mode = state.config.theme_mode;
    let theme_btn = |id: &'static str, label: &'static str, target: ThemeMode| {
        let e = entity.clone();
        SegmentButton::new(id, label, theme_mode == target).on_click(move |_, win, cx| {
            e.update(cx, |s, cx| s.set_theme_mode(target, win, cx));
        })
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
        let cap_summary: Option<SharedString> = state
            .device_capabilities
            .get(&dev.name)
            .map(|c| c.format_summary().into());
        device_rows.push(
            div()
                .id(("settings-dev", idx))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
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
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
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
                        .when_some(cap_summary, |el, summary| {
                            el.child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(summary),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(has_profile, |el| {
                            el.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(theme.surface_base)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("Profile"),
                            )
                        })
                        .when(is_selected, |el| {
                            el.child(Icon::Check.svg(13.0, theme.text_primary))
                        }),
                ),
        );
    }

    let section = |title: &'static str| {
        div()
            .w_full()
            .p(px(20.0))
            .rounded(px(12.0))
            .bg(theme.surface_elevated)
            .border_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .pb(px(10.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title),
            )
    };

    let active_tab = state.settings_tab;
    let tab_bar =
        div()
            .flex()
            .items_center()
            .justify_center()
            .child(
                SegmentedTray::new().children(SettingsTab::ALL.into_iter().enumerate().map(
                    |(idx, tab)| {
                        let is_active = active_tab == tab;
                        let e_tab = entity.clone();
                        SegmentButton::new(("settings-tab", idx), tab.label(), is_active).on_click(
                            move |_, _, cx| {
                                e_tab.update(cx, |s, cx| s.set_settings_tab(tab, cx));
                            },
                        )
                    },
                )),
            );

    div()
        .flex_1()
        .h_full()
        .bg(theme.surface_base)
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .px(px(24.0))
                .pt(px(20.0))
                .pb(px(14.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .bg(theme.surface_base)
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .max_w(px(1080.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Settings"),
                        )
                        .child(tab_bar),
                ),
        )
        .child(
            div()
                .id("settings-scroll")
                .flex_1()
                .w_full()
                .overflow_y_scroll()
                .px(px(24.0))
                .py(px(20.0))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .max_w(px(1080.0))
                        .flex()
                        .flex_col()
                        .gap(px(18.0))
                .when(active_tab == SettingsTab::Library, |el| {
                    let e_full_scan = entity.clone();
                    let e_cancel_scan = entity.clone();
                    let is_scanning = state.scan_progress.is_some();
                    el.child(
                        section("Music Library")
                            .children(root_rows)
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        Button::new("settings-add-folder", "Add Music Folder")
                                            .primary(true)
                                            .on_click(move |_, _, cx| {
                                                e_add.update(cx, |s, cx| s.add_music_folder(cx));
                                            }),
                                    )
                                    .when(!is_scanning, |row| {
                                        row.child(
                                            Button::new("settings-rescan", "Rescan Library")
                                                .on_click(move |_, _, cx| {
                                                    e_scan.update(cx, |s, cx| {
                                                        s.trigger_scan();
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new(
                                                "settings-full-rescan",
                                                "Force Full Rescan",
                                            )
                                            .on_click(move |_, _, cx| {
                                                e_full_scan.update(cx, |s, cx| {
                                                    s.trigger_force_full_scan(cx);
                                                });
                                            }),
                                        )
                                    })
                                    .when(is_scanning, |row| {
                                        row.child(
                                            Button::new("settings-cancel-scan", "Cancel").on_click(
                                                move |_, _, cx| {
                                                    e_cancel_scan
                                                        .update(cx, |s, cx| s.cancel_scan(cx));
                                                },
                                            ),
                                        )
                                    }),
                            )
                            .when_some(state.scan_progress.as_ref(), |sec, prog| {
                                let status: SharedString = match prog.phase {
                                    ScanPhase::Discovering => "Discovering audio files...".into(),
                                    ScanPhase::Scanning => format!(
                                        "Scanning {}/{} ({} unchanged)",
                                        prog.scanned, prog.total, prog.unchanged
                                    )
                                    .into(),
                                    ScanPhase::Finalizing => "Finalizing and pruning removed files...".into(),
                                    ScanPhase::Cancelled => "Cancelling scan...".into(),
                                    ScanPhase::Done => "Scan complete".into(),
                                };
                                let pct = if prog.total > 0 {
                                    (prog.scanned as f32 / prog.total as f32).clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                sec.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(5.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child(status),
                                        )
                                        .when(prog.total > 0, |box_el| {
                                            box_el.child(
                                                div()
                                                    .w_full()
                                                    .h(px(4.0))
                                                    .rounded(px(2.0))
                                                    .bg(theme.surface_base)
                                                    .overflow_hidden()
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(relative(pct))
                                                            .bg(theme.accent_primary),
                                                    ),
                                            )
                                        }),
                                )
                            })
                            .when(
                                state.scan_progress.is_none()
                                    && state.last_scan_summary.is_some(),
                                |sec, | {
                                    let sum = state
                                        .last_scan_summary
                                        .as_ref()
                                        .expect("checked is_some");
                                    let secs = sum.elapsed_ms as f32 / 1_000.0;
                                    let prefix = if sum.cancelled {
                                        "Last scan cancelled"
                                    } else {
                                        "Last scan"
                                    };
                                    let offline_note = if sum.offline_roots > 0 {
                                        format!(
                                            ", {} offline folder(s) preserved",
                                            sum.offline_roots
                                        )
                                    } else {
                                        String::new()
                                    };
                                    let summary_text: SharedString = format!(
                                        "{prefix} in {secs:.1}s: {} updated, {} removed, {} unchanged{offline_note}",
                                        sum.added_or_updated, sum.removed, sum.unchanged
                                    )
                                    .into();
                                    sec.child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(summary_text),
                                    )
                                },
                            ),
                    )
                })
                .when(active_tab == SettingsTab::Audio, |el| {
                    el.child(
                        section("Audio Engine")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("ReplayGain Mode"),
                                )
                                .child(
                                    SegmentedTray::new()
                                        .child(rg_btn("rg-off", "Off", ReplayGainMode::Off))
                                        .child(rg_btn("rg-track", "Track", ReplayGainMode::Track))
                                        .child(rg_btn("rg-album", "Album", ReplayGainMode::Album)),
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
                                        .text_color(theme.text_secondary)
                                        .child("ReplayGain Preamp"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            Slider::new("preamp-slider", preamp_norm)
                                                .width(140.0)
                                                .on_change(move |v, _, cx| {
                                                    let db = ((v * 12.0) - 6.0).round();
                                                    e_preamp.update(cx, |s, cx| {
                                                        s.set_replay_gain_preamp(db, cx);
                                                    });
                                                }),
                                        )
                                        .child(
                                            div()
                                                .w(px(54.0))
                                                .text_right()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child(preamp_label),
                                        ),
                                ),
                        )
                        .child({
                            let e_loudness = entity.clone();
                            let loudness_label: SharedString =
                                if let Some(prog) = state.loudness_progress {
                                    format!("Analyzing {}/{}", prog.completed, prog.total).into()
                                } else {
                                    "Analyze Missing Loudness".into()
                                };
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Loudness Analysis (EBU R128)"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Scans tracks missing ReplayGain tags using ITU-R BS.1770-4 (-18 LUFS reference) without modifying audio files."),
                                        ),
                                )
                                .child(
                                    Button::new("btn-analyze-loudness", loudness_label).on_click(
                                        move |_, _, cx| {
                                            e_loudness.update(cx, |s, cx| {
                                                s.analyze_missing_loudness(cx)
                                            });
                                        },
                                    ),
                                )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Output Mode"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("WASAPI Exclusive bypasses the Windows mixer and matches native DAC sample rates, falling back to Shared if busy."),
                                        ),
                                )
                                .child(
                                    SegmentedTray::new()
                                        .child(out_mode_btn("out-shared", "Shared", OutputMode::Shared))
                                        .child(out_mode_btn(
                                            "out-exclusive",
                                            "WASAPI Exclusive",
                                            OutputMode::Exclusive,
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Output Dithering"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Auto applies 1-LSB TPDF dither on 16/24-bit integer output only when DSP, ReplayGain, resampling, or volume attenuation is active."),
                                        ),
                                )
                                .child(
                                    SegmentedTray::new().children(
                                        DitherMode::ALL.into_iter().enumerate().map(|(idx, mode)| {
                                            let e = entity.clone();
                                            SegmentButton::new(
                                                ("dither-mode", idx),
                                                mode.label(),
                                                state.config.dither_mode == mode,
                                            )
                                            .on_click(move |_, _, cx| {
                                                e.update(cx, |s, cx| s.set_dither_mode(mode, cx));
                                            })
                                        }),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Output Buffer Latency"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Scales ring buffer capacity (150 / 350 / 700 ms) and WASAPI Exclusive hardware period."),
                                        ),
                                )
                                .child(
                                    SegmentedTray::new().children(
                                        BufferProfile::ALL.into_iter().enumerate().map(
                                            |(idx, profile)| {
                                                let e = entity.clone();
                                                SegmentButton::new(
                                                    ("buffer-profile", idx),
                                                    profile.label(),
                                                    state.config.buffer_profile == profile,
                                                )
                                                .on_click(move |_, _, cx| {
                                                    e.update(cx, |s, cx| {
                                                        s.set_buffer_profile(profile, cx)
                                                    });
                                                })
                                            },
                                        ),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Resampler Quality"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Rubato FFT-Sinc anti-aliasing preset when sample rate conversion is needed (Blackman 512 / BlackmanHarris2 1024 / 4096)."),
                                        ),
                                )
                                .child(
                                    SegmentedTray::new().children(
                                        ResamplerProfile::ALL.into_iter().enumerate().map(
                                            |(idx, profile)| {
                                                let e = entity.clone();
                                                SegmentButton::new(
                                                    ("resampler-profile", idx),
                                                    profile.label(),
                                                    state.config.resampler_profile == profile,
                                                )
                                                .on_click(move |_, _, cx| {
                                                    e.update(cx, |s, cx| {
                                                        s.set_resampler_profile(profile, cx)
                                                    });
                                                })
                                            },
                                        ),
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
                                        .text_color(theme.text_secondary)
                                        .child("10-Band Equalizer"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(eq_status_label),
                                        )
                                        .child(
                                            Button::new("settings-open-eq", "Open DSP")
                                                .on_click(move |_, _, cx| {
                                                    e_eq_open.update(cx, |s, cx| {
                                                        s.dsp_popover_tab = DspPopoverTab::Equalizer;
                                                        s.show_eq_popover = true;
                                                        s.show_signal_popover = false;
                                                        cx.notify();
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
                                        .text_color(theme.text_secondary)
                                        .child("Crossfade Transitions"),
                                )
                                .child(
                                    ToggleSwitch::new("toggle-crossfade", xfade.enabled).on_toggle(
                                        move |_, _, cx| {
                                            e_xfade_en.update(cx, |s, cx| {
                                                s.set_crossfade_enabled(
                                                    !s.config.crossfade.enabled,
                                                    cx,
                                                )
                                            });
                                        },
                                    ),
                                ),
                        )
                        .when(xfade.enabled, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child("Crossfade Duration"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                Slider::new("xfade-dur-slider", xfade_norm)
                                                    .width(140.0)
                                                    .on_change(move |v, _, cx| {
                                                        let secs = (1.0 + v * 11.0).round();
                                                        e_xfade_dur.update(cx, |s, cx| {
                                                            s.set_crossfade_duration(secs, cx);
                                                        });
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .w(px(54.0))
                                                    .text_right()
                                                    .text_xs()
                                                    .text_color(theme.text_primary)
                                                    .child(xfade_label),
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
                                            .text_color(theme.text_secondary)
                                            .child("Preserve Gapless on Same Album"),
                                    )
                                    .child(
                                        ToggleSwitch::new(
                                            "toggle-xfade-album",
                                            xfade.album_aware,
                                        )
                                        .on_toggle(move |_, _, cx| {
                                            e_xfade_alb.update(cx, |s, cx| {
                                                s.set_crossfade_album_aware(
                                                    !s.config.crossfade.album_aware,
                                                    cx,
                                                )
                                            });
                                        }),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .pt(px(4.0))
                                .border_t_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child({
                                    let e_probe = entity.clone();
                                    let probe_label: SharedString = if state.probing_dac_capabilities {
                                        "Probing...".into()
                                    } else {
                                        "Probe DACs".into()
                                    };
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Output Device"),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .when_some(
                                                    state.audio_status_notice.as_ref(),
                                                    |el, msg| {
                                                        el.child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.text_primary)
                                                                .child(msg.clone()),
                                                        )
                                                    },
                                                )
                                                .child(
                                                    Button::new("settings-probe-dacs", probe_label)
                                                        .on_click(move |_, _, cx| {
                                                            e_probe.update(cx, |s, cx| {
                                                                s.probe_dac_capabilities(cx);
                                                            });
                                                        }),
                                                ),
                                        )
                                })
                                .children(device_rows),
                        ),
                    )
                    .child({
                        let dsp = &state.config.dsp;
                        let e_bypass = entity.clone();
                        let e_bs2b = entity.clone();
                        let e_bal = entity.clone();
                        let e_bal_reset = entity.clone();
                        let e_mono = entity.clone();
                        let e_open_spatial = entity.clone();

                        let bal_norm = ((dsp.balance + 1.0) * 0.5).clamp(0.0, 1.0);
                        let bal_pct = (dsp.balance * 100.0).round() as i32;
                        let bal_label: SharedString = if bal_pct == 0 {
                            "Center".into()
                        } else if bal_pct < 0 {
                            format!("L {}%", bal_pct.abs()).into()
                        } else {
                            format!("R {}%", bal_pct).into()
                        };

                        section("Audiophile DSP")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_secondary)
                                                    .child("Direct / Bypass All DSP"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("Cleanly bypasses EQ, Convolver, BS2B crossfeed, stereo balance, mono downmix, and limiter for bit-perfect output."),
                                            ),
                                    )
                                    .child(
                                        ToggleSwitch::new("settings-dsp-bypass", dsp.bypass_all)
                                            .on_toggle(move |_, _, cx| {
                                                e_bypass.update(cx, |s, cx| {
                                                    s.set_dsp_bypass_all(!s.config.dsp.bypass_all, cx)
                                                });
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
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child("Headphone Crossfeed (BS2B)"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                SegmentedTray::new().children(
                                                    Bs2bPreset::ALL.into_iter().enumerate().map(
                                                        |(idx, preset)| {
                                                            let e = entity.clone();
                                                            let active = dsp.bs2b.enabled
                                                                && dsp.bs2b.preset == preset;
                                                            SegmentButton::new(
                                                                ("settings-bs2b-preset", idx),
                                                                preset.label(),
                                                                active,
                                                            )
                                                            .on_click(move |_, _, cx| {
                                                                e.update(cx, |s, cx| {
                                                                    s.set_bs2b_preset(preset, cx)
                                                                });
                                                            })
                                                        },
                                                    ),
                                                ),
                                            )
                                            .child(
                                                ToggleSwitch::new("settings-bs2b-en", dsp.bs2b.enabled)
                                                    .on_toggle(move |_, _, cx| {
                                                        e_bs2b.update(cx, |s, cx| {
                                                            s.set_bs2b_enabled(!s.config.dsp.bs2b.enabled, cx)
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
                                            .text_color(theme.text_secondary)
                                            .child("Stereo L / R Balance"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                Slider::new("settings-bal-slider", bal_norm)
                                                    .width(140.0)
                                                    .on_change(move |v, _, cx| {
                                                        let bal = (v * 2.0) - 1.0;
                                                        e_bal.update(cx, |s, cx| s.set_stereo_balance(bal, cx));
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .w(px(54.0))
                                                    .text_right()
                                                    .text_xs()
                                                    .text_color(theme.text_primary)
                                                    .child(bal_label),
                                            )
                                            .child(
                                                Button::new("settings-bal-center", "Center").on_click(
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
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child("Mono Downmix"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                Button::new("settings-open-spatial", "Custom BS2B & AutoEQ").on_click(
                                                    move |_, _, cx| {
                                                        e_open_spatial.update(cx, |s, cx| {
                                                            s.dsp_popover_tab = DspPopoverTab::Spatial;
                                                            s.show_eq_popover = true;
                                                            s.show_signal_popover = false;
                                                            cx.notify();
                                                        });
                                                    },
                                                ),
                                            )
                                            .child(
                                                ToggleSwitch::new("settings-mono-en", dsp.mono_downmix)
                                                    .on_toggle(move |_, _, cx| {
                                                        e_mono.update(cx, |s, cx| {
                                                            s.set_mono_downmix(!s.config.dsp.mono_downmix, cx)
                                                        });
                                                    }),
                                            ),
                                    ),
                            )
                            .child({
                                let e_open_conv = entity.clone();
                                let conv_summary = if dsp.convolver.is_active() {
                                    format!(
                                        "Active ({})",
                                        dsp.convolver
                                            .display_name()
                                            .unwrap_or_else(|| "IR".to_string())
                                    )
                                } else if let Some(name) = dsp.convolver.display_name() {
                                    format!("Loaded ({name}, bypassed)")
                                } else {
                                    "Off (no IR loaded)".to_string()
                                };
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child("Convolution (IR)"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child(conv_summary),
                                            )
                                            .child(
                                                Button::new(
                                                    "settings-open-convolver",
                                                    "Open Convolver",
                                                )
                                                .on_click(move |_, _, cx| {
                                                    e_open_conv.update(cx, |s, cx| {
                                                        s.dsp_popover_tab = DspPopoverTab::Convolver;
                                                        s.show_eq_popover = true;
                                                        s.show_signal_popover = false;
                                                        cx.notify();
                                                    });
                                                }),
                                            ),
                                    )
                            })
                    })
                    .child({
                        let e_prof_toggle = entity.clone();
                        let profiles_enabled = state.config.enable_device_profiles;
                        let active_dev = state.active_profile_device.clone();

                        let profile_rows: Vec<_> = state
                            .config
                            .device_profiles
                            .iter()
                            .enumerate()
                            .map(|(idx, (dev_name, profile))| {
                                let is_active = active_dev.as_deref() == Some(dev_name.as_str());
                                let is_connected =
                                    state.audio_devices.iter().any(|d| d.name == *dev_name);
                                let status_text: &'static str = if is_active {
                                    "Active"
                                } else if is_connected {
                                    "Connected"
                                } else {
                                    "Disconnected"
                                };
                                let summary: SharedString = profile.summary().into();
                                let name_use = dev_name.clone();
                                let name_reset = dev_name.clone();
                                let name_del = dev_name.clone();
                                let e_use = entity.clone();
                                let e_reset = entity.clone();
                                let e_del = entity.clone();

                                div()
                                    .id(("dev-profile-row", idx))
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .rounded(px(6.0))
                                    .bg(if is_active {
                                        theme.surface_active
                                    } else {
                                        theme.surface_base
                                    })
                                    .border_1()
                                    .border_color(if is_active {
                                        theme.border_strong
                                    } else {
                                        theme.border_subtle
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(theme.text_primary)
                                                            .truncate()
                                                            .child(dev_name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(6.0))
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(theme.surface_elevated)
                                                            .text_size(px(10.0))
                                                            .text_color(if is_active {
                                                                theme.accent_primary
                                                            } else {
                                                                theme.text_muted
                                                            })
                                                            .child(status_text),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .truncate()
                                                    .child(summary),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .when(is_connected && !is_active, |el| {
                                                el.child(
                                                    Button::new(("dev-prof-use", idx), "Use")
                                                        .on_click(move |_, _, cx| {
                                                            e_use.update(cx, |s, cx| {
                                                                s.select_audio_device(
                                                                    Some(name_use.clone()),
                                                                    cx,
                                                                )
                                                            });
                                                        }),
                                                )
                                            })
                                            .child(
                                                Button::new(("dev-prof-reset", idx), "Reset")
                                                    .on_click(move |_, _, cx| {
                                                        e_reset.update(cx, |s, cx| {
                                                            s.reset_device_profile(&name_reset, cx)
                                                        });
                                                    }),
                                            )
                                            .child(
                                                Button::new(("dev-prof-del", idx), "Delete")
                                                    .on_click(move |_, _, cx| {
                                                        e_del.update(cx, |s, cx| {
                                                            s.delete_device_profile(&name_del, cx)
                                                        });
                                                    }),
                                            ),
                                    )
                            })
                            .collect();

                        section("Per-Device Audio Profiles")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_secondary)
                                                    .child("Auto-Switch Per-Device Profiles"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("Remembers volume, Output Mode, EQ, BS2B, dither, and buffer per device. New unseen devices start with safe neutral defaults (50% max volume)."),
                                            ),
                                    )
                                    .child(
                                        ToggleSwitch::new(
                                            "settings-device-profiles-en",
                                            profiles_enabled,
                                        )
                                        .on_toggle(move |_, _, cx| {
                                            e_prof_toggle.update(cx, |s, cx| {
                                                s.set_enable_device_profiles(
                                                    !s.config.enable_device_profiles,
                                                    cx,
                                                )
                                            });
                                        }),
                                    ),
                            )
                            .when(profile_rows.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("No saved device profiles yet. Select or adjust an output device to create one."),
                                )
                            })
                            .children(profile_rows)
                    })
                })
                .when(active_tab == SettingsTab::Desktop, |el| {
                    el.child(
                        section("Desktop Behavior")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("Close to System Tray"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Keep audio playing in the notification tray when clicking Close. Use Quit in the tray menu or Ctrl+Q to exit."),
                                        ),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-close-to-tray",
                                        state.config.close_to_tray,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_close_tray.update(cx, |s, cx| {
                                            s.set_close_to_tray(!s.config.close_to_tray, cx)
                                        });
                                    }),
                                ),
                        )
                        .child({
                            let e_tb = entity.clone();
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("Windows Taskbar Controls & Progress"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Show Previous, Play/Pause, and Next hover buttons and a live playback progress bar on the Windows taskbar icon."),
                                        ),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-taskbar-controls",
                                        state.config.enable_taskbar_controls,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_tb.update(cx, |s, cx| {
                                            s.set_taskbar_controls_enabled(
                                                !s.config.enable_taskbar_controls,
                                                cx,
                                            )
                                        });
                                    }),
                                )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("Windows File Associations"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Register Orien in Windows Open With and Default Apps for FLAC, MP3, M4A, WAV, OGG, Opus, and M3U8 (per-user, no admin required)."),
                                        )
                                        .when_some(state.file_assoc_notice.as_ref(), |el, msg| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.accent_primary)
                                                    .child(msg.clone()),
                                            )
                                        }),
                                )
                                .child(
                                    Button::new(
                                        "btn-file-assoc",
                                        if state.file_assoc_registered {
                                            "Unregister"
                                        } else {
                                            "Register"
                                        },
                                    )
                                    .on_click(move |_, _, cx| {
                                        e_file_assoc.update(cx, |s, cx| {
                                            s.toggle_file_associations(cx);
                                        });
                                    }),
                                ),
                        ),
                    )
                    .child({
                        let e_check = entity.clone();
                        let e_view_upd = entity.clone();
                        let e_clear_skip = entity.clone();
                        let e_startup = entity.clone();
                        let e_beta = entity.clone();
                        let current_ver = env!("CARGO_PKG_VERSION");

                        let (status_text, is_checking, has_update): (SharedString, bool, bool) =
                            match &state.update_state {
                                UpdateUiState::Idle => (
                                    format!("Current version: v{current_ver}").into(),
                                    false,
                                    false,
                                ),
                                UpdateUiState::Checking => (
                                    "Checking GitHub Releases...".into(),
                                    true,
                                    false,
                                ),
                                UpdateUiState::UpToDate => (
                                    format!("Up to date (v{current_ver})").into(),
                                    false,
                                    false,
                                ),
                                UpdateUiState::Available(info) => (
                                    format!(
                                        "Update available: {} (current v{current_ver})",
                                        info.tag_name
                                    )
                                    .into(),
                                    false,
                                    true,
                                ),
                                UpdateUiState::Error(err) => (err.clone().into(), false, false),
                            };

                        section("Updates")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_primary)
                                                    .child("Orien Release Updates"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(if has_update {
                                                        theme.accent_primary
                                                    } else {
                                                        theme.text_muted
                                                    })
                                                    .child(status_text),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .when_some(
                                                state.config.update_check.skipped_version.as_ref(),
                                                |el, skipped| {
                                                    el.child(
                                                        Button::new(
                                                            "btn-upd-unskip",
                                                            format!("Reset Skipped (v{skipped})"),
                                                        )
                                                        .on_click(move |_, _, cx| {
                                                            e_clear_skip.update(cx, |s, cx| {
                                                                s.clear_skipped_update_version(cx)
                                                            });
                                                        }),
                                                    )
                                                },
                                            )
                                            .when(has_update, |el| {
                                                el.child(
                                                    Button::new(
                                                        "btn-upd-view-notes",
                                                        "View Update",
                                                    )
                                                    .primary(true)
                                                    .on_click(move |_, _, cx| {
                                                        e_view_upd.update(cx, |s, cx| {
                                                            s.open_update_modal(cx)
                                                        });
                                                    }),
                                                )
                                            })
                                            .child(
                                                Button::new(
                                                    "btn-upd-check",
                                                    if is_checking {
                                                        "Checking..."
                                                    } else {
                                                        "Check for Updates"
                                                    },
                                                )
                                                .on_click(move |_, _, cx| {
                                                    e_check.update(cx, |s, cx| {
                                                        s.check_for_updates_now(true, cx)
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
                                            .text_color(theme.text_secondary)
                                            .child("Check for Updates on Startup"),
                                    )
                                    .child(
                                        ToggleSwitch::new(
                                            "toggle-upd-startup",
                                            state.config.update_check.check_on_startup,
                                        )
                                        .on_toggle(move |_, _, cx| {
                                            e_startup.update(cx, |s, cx| {
                                                s.set_check_updates_on_startup(
                                                    !s.config.update_check.check_on_startup,
                                                    cx,
                                                )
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
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_secondary)
                                                    .child("Include Beta Pre-releases"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("Receive notifications for -beta releases in addition to stable releases."),
                                            ),
                                    )
                                    .child(
                                        ToggleSwitch::new(
                                            "toggle-upd-beta",
                                            state.config.update_check.include_prereleases,
                                        )
                                        .on_toggle(move |_, _, cx| {
                                            e_beta.update(cx, |s, cx| {
                                                s.set_include_beta_updates(
                                                    !s.config.update_check.include_prereleases,
                                                    cx,
                                                )
                                            });
                                        }),
                                    ),
                            )
                    })
                })
                .when(active_tab == SettingsTab::Hotkeys, |el| {
                    el.child(
                        section("Global Hotkeys")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("Enable Global System Hotkeys"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Control playback from anywhere on Windows, even when Orien is minimized or unfocused."),
                                        ),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-global-hotkeys",
                                        state.config.hotkeys.enabled,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_hotkeys_en.update(cx, |s, cx| s.toggle_global_hotkeys(cx));
                                    }),
                                ),
                        )
                        .children(HotkeyAction::ALL.into_iter().enumerate().map(|(idx, action)| {
                            let is_recording = state.recording_hotkey == Some(action);
                            let binding = state.config.hotkeys.get(action);
                            let conflict = state.hotkey_conflicts.get(&action).cloned();
                            let pill_label = if is_recording {
                                "Press keys... (Esc to cancel)".to_string()
                            } else if let Some(b) = binding {
                                b.display_label()
                            } else {
                                "Unbound".to_string()
                            };
                            let e_rec = entity.clone();
                            let e_clr = entity.clone();

                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .py(px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child(action.label()),
                                        )
                                        .when_some(conflict, |el, err| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(gpui::rgb(0xE05252))
                                                    .child(format!("Conflict: {err}")),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .id(("hotkey-pill", idx))
                                                .px(px(10.0))
                                                .py(px(5.0))
                                                .rounded(px(6.0))
                                                .text_xs()
                                                .cursor_pointer()
                                                .bg(if is_recording {
                                                    theme.accent_muted
                                                } else {
                                                    theme.surface_elevated
                                                })
                                                .border_1()
                                                .border_color(if is_recording {
                                                    theme.accent_primary
                                                } else {
                                                    theme.border_subtle
                                                })
                                                .text_color(if is_recording {
                                                    theme.accent_primary
                                                } else if binding.is_some() {
                                                    theme.text_primary
                                                } else {
                                                    theme.text_muted
                                                })
                                                .hover(|s| s.bg(theme.surface_hover))
                                                .on_click(move |_, _, cx| {
                                                    e_rec.update(cx, |s, cx| {
                                                        if s.recording_hotkey == Some(action) {
                                                            s.cancel_recording_hotkey(cx);
                                                        } else {
                                                            s.start_recording_hotkey(action, cx);
                                                        }
                                                    });
                                                })
                                                .child(pill_label),
                                        )
                                        .when(binding.is_some(), |el| {
                                            el.child(
                                                Button::new(("hotkey-clear", idx), "Clear")
                                                    .on_click(move |_, _, cx| {
                                                        e_clr.update(cx, |s, cx| {
                                                            s.set_hotkey_binding(action, None, cx);
                                                        });
                                                    }),
                                            )
                                        }),
                                )
                        }))
                        .child({
                            let e_view_shortcuts = entity.clone();
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt(px(4.0))
                                .child(
                                    Button::new("hotkey-view-shortcuts", "View App Shortcuts (?)")
                                        .on_click(move |_, _, cx| {
                                            e_view_shortcuts
                                                .update(cx, |s, cx| s.open_shortcuts_modal(cx));
                                        }),
                                )
                                .child(
                                    Button::new("hotkey-reset-defaults", "Reset Defaults")
                                        .on_click(move |_, _, cx| {
                                            e_hotkeys_reset.update(cx, |s, cx| {
                                                s.reset_hotkeys_to_default(cx);
                                            });
                                        }),
                                )
                        }),
                    )
                })
                .when(active_tab == SettingsTab::Integrations, |el| {
                    el.child(
                        section("Scrobbling & Discord")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("Discord Rich Presence"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(if state.discord_status.is_empty() {
                                                    "Show currently playing track and live progress in Discord Desktop.".to_string()
                                                } else {
                                                    format!("Status: {}", state.discord_status)
                                                }),
                                        ),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-discord-rpc",
                                        state.config.discord_rpc.enabled,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_discord_en.update(cx, |s, cx| s.toggle_discord_rpc(cx));
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().flex_1().child(state.discord_client_id_input.clone()))
                                .child(Button::new("btn-discord-save", "Save ID").on_click(
                                    move |_, _, cx| {
                                        e_discord_save
                                            .update(cx, |s, cx| s.save_discord_client_id(cx));
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Fetch Online Album Artwork for Discord (cached in SQLite)"),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-discord-art",
                                        state.config.discord_rpc.fetch_online_artwork,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_discord_art
                                            .update(cx, |s, cx| s.toggle_discord_artwork(cx));
                                    }),
                                ),
                        )
                        .child(div().h(px(1.0)).bg(theme.border_subtle).my(px(4.0)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("ListenBrainz"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("Submit Now Playing and listens (also supports self-hosted Maloja/Koito endpoints)."),
                                        ),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-listenbrainz",
                                        state.config.scrobble.listenbrainz.enabled,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_lb_en.update(cx, |s, cx| s.toggle_listenbrainz(cx));
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(230.0)).child(state.lb_url_input.clone()))
                                .child(div().flex_1().child(state.lb_token_input.clone()))
                                .child(Button::new("btn-lb-verify", "Save & Verify").on_click(
                                    move |_, _, cx| {
                                        e_lb_save.update(cx, |s, cx| {
                                            s.save_and_verify_listenbrainz(cx);
                                        });
                                    },
                                )),
                        )
                        .child(div().h(px(1.0)).bg(theme.border_subtle).my(px(4.0)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_primary)
                                                .child("Last.fm"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(if state.config.scrobble.lastfm.session_key.is_empty() {
                                                    "Enter your Last.fm API key and secret, then authorize via browser.".to_string()
                                                } else if state.config.scrobble.lastfm.username.is_empty() {
                                                    "Connected to Last.fm.".to_string()
                                                } else {
                                                    format!("Connected as {}", state.config.scrobble.lastfm.username)
                                                }),
                                        ),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-lastfm",
                                        state.config.scrobble.lastfm.enabled,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_lfm_en.update(cx, |s, cx| s.toggle_lastfm(cx));
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().flex_1().child(state.lfm_key_input.clone()))
                                .child(div().flex_1().child(state.lfm_secret_input.clone())),
                        )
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
                                        .child(Button::new("btn-lfm-connect", "Connect Last.fm").on_click(
                                            move |_, _, cx| {
                                                e_lfm_connect.update(cx, |s, cx| {
                                                    s.begin_lastfm_auth(cx);
                                                });
                                            },
                                        ))
                                        .when(state.lastfm_pending_token.is_some(), |el| {
                                            el.child(
                                                Button::new("btn-lfm-complete", "Complete Auth")
                                                    .primary(true)
                                                    .on_click(move |_, _, cx| {
                                                        e_lfm_complete.update(cx, |s, cx| {
                                                            s.complete_lastfm_auth(cx);
                                                        });
                                                    }),
                                            )
                                        })
                                        .when(!state.config.scrobble.lastfm.session_key.is_empty(), |el| {
                                            el.child(Button::new("btn-lfm-disconnect", "Disconnect").on_click(
                                                move |_, _, cx| {
                                                    e_lfm_disconnect.update(cx, |s, cx| {
                                                        s.disconnect_lastfm(cx);
                                                    });
                                                },
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(format!("Offline queue: {}", state.pending_scrobbles)),
                                        )
                                        .child(Button::new("btn-scrobble-flush", "Flush Now").on_click(
                                            move |_, _, cx| {
                                                e_scrobble_flush.update(cx, |s, cx| {
                                                    s.flush_scrobble_queue(cx);
                                                });
                                            },
                                        )),
                                ),
                        )
                        .when_some(state.scrobble_notice.as_ref(), |el, msg| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.accent_primary)
                                    .child(msg.clone()),
                            )
                        }),
                    )
                })
                .when(active_tab == SettingsTab::Library, |el| {
                    el.child(
                        section("Lyrics").child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_primary)
                                            .child("Online Lyrics Lookup (LRCLIB)"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child("Opt-in fallback when no local .lrc or embedded tag exists. Cached in SQLite."),
                                    ),
                            )
                            .child(
                                ToggleSwitch::new(
                                    "toggle-online-lyrics",
                                    state.config.enable_online_lyrics,
                                )
                                .on_toggle(move |_, _, cx| {
                                    e_online.update(cx, |s, cx| s.toggle_online_lyrics(cx));
                                }),
                            ),
                        ),
                    )
                })
                .when(active_tab == SettingsTab::Desktop, |el| {
                    el.child(
                        section("Appearance")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Theme"),
                                )
                                .child(
                                    SegmentedTray::new()
                                        .child(theme_btn("theme-sys", "System", ThemeMode::System))
                                        .child(theme_btn("theme-dark", "Dark", ThemeMode::Dark))
                                        .child(theme_btn("theme-light", "Light", ThemeMode::Light)),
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
                                        .text_color(theme.text_secondary)
                                        .child("Animated Cover-Art Gradient"),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-animated-grad",
                                        state.config.enable_animated_gradient,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_anim_grad.update(cx, |s, cx| {
                                            s.set_animated_gradient(
                                                !s.config.enable_animated_gradient,
                                                cx,
                                            )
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
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Spectrum Visualizer"),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-visualizer",
                                        state.config.enable_visualizer,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_vis.update(cx, |s, cx| {
                                            s.set_visualizer_enabled(
                                                !s.config.enable_visualizer,
                                                cx,
                                            )
                                        });
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Visualizer Style"),
                                )
                                .child(
                                    SegmentedTray::new().children(
                                        VisualizerStyle::ALL.into_iter().enumerate().map(
                                            |(idx, style)| {
                                                let e = entity.clone();
                                                SegmentButton::new(
                                                    ("vis-style", idx),
                                                    style.label(),
                                                    state.config.visualizer_style == style,
                                                )
                                                .on_click(move |_, _, cx| {
                                                    e.update(cx, |s, cx| {
                                                        s.set_visualizer_style(style, cx)
                                                    });
                                                })
                                            },
                                        ),
                                    ),
                                ),
                        )
                        .child({
                            let e_np_meters = entity.clone();
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Now Playing Audio Meters"),
                                )
                                .child(
                                    ToggleSwitch::new(
                                        "toggle-np-meters",
                                        state.config.show_now_playing_meters,
                                    )
                                    .on_toggle(move |_, _, cx| {
                                        e_np_meters.update(cx, |s, cx| {
                                            s.set_show_now_playing_meters(
                                                !s.config.show_now_playing_meters,
                                                cx,
                                            )
                                        });
                                    }),
                                )
                        }),
                    )
                }),
                ),
        )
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
