use crate::state::AppState;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_core::{HotkeyAction, OutputMode, ReplayGainMode, ThemeMode};
use orien_ui::{Button, Icon, Slider, Theme, ToggleSwitch};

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
    let e_anim_grad = entity.clone();
    let e_vis = entity.clone();

    let mut root_rows = Vec::new();
    for (idx, root) in state.config.library_roots.iter().enumerate() {
        let e_rm = entity.clone();
        let path_buf = root.clone();
        let path_str: SharedString = root.to_string_lossy().to_string().into();
        root_rows.push(
            div()
                .id(("settings-root", idx))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(5.0))
                .bg(theme.surface_base)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(path_str),
                )
                .child(
                    Button::new(("rm-root", idx), "Remove").on_click(move |_, _, cx| {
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
        Button::new(id, label)
            .primary(output_mode == target)
            .on_click(move |_, _, cx| {
                e.update(cx, |s, cx| s.set_output_mode(target, cx));
            })
    };

    let xfade = &state.config.crossfade;
    let xfade_norm = ((xfade.duration_secs - 1.0) / 11.0).clamp(0.0, 1.0);
    let xfade_label: SharedString = format!("{:.1} s", xfade.duration_secs).into();
    let eq_status_label: SharedString = if state.config.eq.enabled {
        let name = state.config.eq.active_preset.as_deref().unwrap_or("Custom");
        format!("Active ({name})").into()
    } else {
        "Bypassed".into()
    };

    let rg_btn = |id: &'static str, label: &'static str, target: ReplayGainMode| {
        let e = entity.clone();
        Button::new(id, label)
            .primary(rg_mode == target)
            .on_click(move |_, _, cx| {
                e.update(cx, |s, cx| s.set_replay_gain_mode(target, cx));
            })
    };

    let theme_mode = state.config.theme_mode;
    let theme_btn = |id: &'static str, label: &'static str, target: ThemeMode| {
        let e = entity.clone();
        Button::new(id, label)
            .primary(theme_mode == target)
            .on_click(move |_, win, cx| {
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

        device_rows.push(
            div()
                .id(("settings-dev", idx))
                .px(px(10.0))
                .py(px(6.0))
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
                    el.child(Icon::Check.svg(13.0, theme.text_primary))
                }),
        );
    }

    let section = |title: &'static str| {
        div()
            .p(px(16.0))
            .rounded(px(6.0))
            .bg(theme.surface_elevated)
            .border_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title),
            )
    };

    div()
        .id("settings-scroll")
        .flex_1()
        .h_full()
        .bg(theme.surface_base)
        .overflow_y_scroll()
        .p(px(28.0))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .text_xl()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Settings"),
                )
                .child(
                    section("Music Library")
                        .children(root_rows)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Button::new("settings-add-folder", "Add Music Folder")
                                        .primary(true)
                                        .on_click(move |_, _, cx| {
                                            e_add.update(cx, |s, cx| s.add_music_folder(cx));
                                        }),
                                )
                                .child(Button::new("settings-rescan", "Rescan Library").on_click(
                                    move |_, _, cx| {
                                        e_scan.update(cx, |s, cx| {
                                            s.trigger_scan();
                                            cx.notify();
                                        });
                                    },
                                )),
                        ),
                )
                .child(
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
                                    div()
                                        .flex()
                                        .gap(px(6.0))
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
                                    div()
                                        .flex()
                                        .gap(px(6.0))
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
                                            Button::new("settings-open-eq", "Open Equalizer")
                                                .on_click(move |_, _, cx| {
                                                    e_eq_open.update(cx, |s, cx| {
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
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child("Output Device"),
                                        )
                                        .when_some(state.audio_status_notice.as_ref(), |el, msg| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.accent_primary)
                                                    .child(msg.clone()),
                                            )
                                        }),
                                )
                                .children(device_rows),
                        ),
                )
                .child(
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
                .child(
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
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .pt(px(4.0))
                                .child(
                                    Button::new("hotkey-reset-defaults", "Reset Defaults")
                                        .on_click(move |_, _, cx| {
                                            e_hotkeys_reset.update(cx, |s, cx| {
                                                s.reset_hotkeys_to_default(cx);
                                            });
                                        }),
                                ),
                        ),
                )
                .child(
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
                .child(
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
                                    div()
                                        .flex()
                                        .gap(px(6.0))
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
                        ),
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
