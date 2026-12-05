use crate::state::{AppState, Route};
use crate::views::{
    album_grid, artist_view, command_palette, eq_popover, folder_view, now_playing, playlist_modal,
    playlist_view, queue_drawer, settings_view, sidebar, signal_path, sleep_popover,
    tag_editor_modal, track_table, transport_bar,
};
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Styled, Subscription, Task, Window, div, px,
};
use orien_core::{AlbumId, ArtistId};
use orien_platform::{
    IpcCommand, SingleInstanceGuard, TrayCommand, hide_window, is_window_visible,
    reveal_in_file_manager, show_and_focus_window,
};
use orien_ui::{ContextMenu, Icon, Theme, Titlebar};
use std::path::PathBuf;
use std::time::Duration;

pub struct OrienShell {
    pub state: Entity<AppState>,
    focus_handle: FocusHandle,
    _bounds_sub: Subscription,
    _platform_task: Task<()>,
}

impl OrienShell {
    pub fn new(
        single_instance: Option<SingleInstanceGuard>,
        initial_paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| AppState::init(single_instance, initial_paths, window, cx));

        let palette_input = state.read(cx).palette_input.clone();
        let state_for_palette = state.clone();
        palette_input.update(cx, |input, cx| {
            let owned = std::mem::replace(
                input,
                orien_ui::TextInput::new(cx, "Search tracks, albums, artists..."),
            );
            let mut updated = owned.on_change(move |q, _, cx| {
                let q = q.to_string();
                state_for_palette.update(cx, |s, cx| s.update_palette_search(&q, cx));
            });
            updated.set_leading_icon(Some(orien_ui::Icon::Search));
            *input = updated;
        });

        let view_filter_input = state.read(cx).view_filter_input.clone();
        let state_for_filter = state.clone();
        view_filter_input.update(cx, |input, cx| {
            let owned = std::mem::replace(
                input,
                orien_ui::TextInput::new(cx, "Filter view (Ctrl+F)..."),
            );
            let mut updated = owned.on_change(move |q, _, cx| {
                let q = q.to_string();
                state_for_filter.update(cx, |s, cx| s.set_view_filter(&q, cx));
            });
            updated.set_leading_icon(Some(orien_ui::Icon::Search));
            *input = updated;
        });

        let state_bounds = state.clone();
        let _bounds_sub = cx.observe_window_bounds(window, move |_, win, cx| {
            state_bounds.update(cx, |s, cx| {
                s.update_window_bounds(win.window_bounds(), cx);
            });
        });

        let state_close = state.clone();
        window.on_window_should_close(cx, move |win, cx| {
            let should_hide = state_close.update(cx, |s, cx| {
                s.update_window_bounds(win.window_bounds(), cx);
                let _ = s.config.save(&s.paths.config_file);
                s.save_session_sync();
                if s.config.close_to_tray && !s.force_quit {
                    hide_window(s.raw_hwnd);
                    true
                } else {
                    s.prepare_shutdown();
                    false
                }
            });
            !should_hide
        });

        let _platform_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;

                let res = this.update_in(cx, |shell, win, cx| {
                    let mut tray_cmds = Vec::new();
                    let mut ipc_cmds = Vec::new();
                    shell.state.update(cx, |s, _cx| {
                        while let Ok(c) = s.tray_rx.try_recv() {
                            tray_cmds.push(c);
                        }
                        if let Some(ref rx) = s.ipc_rx {
                            while let Ok(c) = rx.try_recv() {
                                ipc_cmds.push(c);
                            }
                        }
                    });

                    for cmd in tray_cmds {
                        match cmd {
                            TrayCommand::ToggleVisibility => {
                                let raw = shell.state.read(cx).raw_hwnd;
                                if is_window_visible(raw) {
                                    hide_window(raw);
                                } else {
                                    show_and_focus_window(raw);
                                    win.activate_window();
                                }
                            }
                            TrayCommand::Show => {
                                let raw = shell.state.read(cx).raw_hwnd;
                                show_and_focus_window(raw);
                                win.activate_window();
                            }
                            TrayCommand::PlayPause => {
                                shell.state.update(cx, |s, cx| s.toggle_play_pause(cx));
                            }
                            TrayCommand::Next => {
                                shell.state.update(cx, |s, cx| s.next_track(cx));
                            }
                            TrayCommand::Previous => {
                                shell.state.update(cx, |s, cx| s.prev_track(cx));
                            }
                            TrayCommand::Quit => {
                                shell.state.update(cx, |s, cx| {
                                    s.force_quit = true;
                                    s.update_window_bounds(win.window_bounds(), cx);
                                    let _ = s.config.save(&s.paths.config_file);
                                    s.save_session_sync();
                                    s.prepare_shutdown();
                                });
                                cx.quit();
                                return;
                            }
                        }
                    }

                    for cmd in ipc_cmds {
                        match cmd {
                            IpcCommand::OpenPaths(paths) => {
                                let raw = shell.state.read(cx).raw_hwnd;
                                show_and_focus_window(raw);
                                win.activate_window();
                                if !paths.is_empty() {
                                    shell
                                        .state
                                        .update(cx, |s, cx| s.handle_external_paths(paths, cx));
                                }
                            }
                        }
                    }

                    let should_toggle_mini = shell.state.update(cx, |s, _| {
                        let v = s.pending_mini_player_toggle;
                        s.pending_mini_player_toggle = false;
                        v
                    });
                    if should_toggle_mini {
                        let mini_active = shell.state.read(cx).mini_player_active;
                        if mini_active {
                            let raw = shell.state.update(cx, |s, cx| {
                                s.mini_player_active = false;
                                cx.notify();
                                s.raw_hwnd
                            });
                            show_and_focus_window(raw);
                            win.activate_window();
                        } else {
                            shell
                                .state
                                .update(cx, |s, cx| s.request_mini_player(win, cx));
                        }
                    }
                });

                if res.is_err() {
                    break;
                }
            }
        });

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        Self {
            state,
            focus_handle,
            _bounds_sub,
            _platform_task,
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;

        if let Some(recording_action) = self.state.read(cx).recording_hotkey {
            if key == "escape" {
                self.state.update(cx, |s, cx| s.cancel_recording_hotkey(cx));
                return;
            }
            if matches!(
                key,
                "control" | "alt" | "shift" | "platform" | "meta" | "super"
            ) {
                return;
            }
            if let Some(key_name) = normalize_recorded_key(key) {
                let binding = orien_core::HotkeyBinding {
                    ctrl: mods.control,
                    alt: mods.alt,
                    shift: mods.shift,
                    win: mods.platform,
                    key: key_name,
                };
                self.state.update(cx, |s, cx| {
                    s.set_hotkey_binding(recording_action, Some(binding), cx)
                });
            }
            return;
        }

        if key == "f11" {
            self.state
                .update(cx, |s, cx| s.toggle_fullscreen(window, cx));
            return;
        }

        if (mods.control || mods.platform) && key == "," {
            self.state.update(cx, |s, cx| {
                if s.is_fullscreen {
                    s.is_fullscreen = false;
                    window.defer(cx, |win, _| win.toggle_fullscreen());
                }
                s.set_route(Route::Settings, cx);
            });
            return;
        }

        if (mods.control || mods.platform) && key == "k" {
            self.state
                .update(cx, |s, cx| s.open_command_palette(window, cx));
            return;
        }

        if (mods.control || mods.platform) && key == "f" {
            let supports_filter = self.state.read(cx).route_supports_quick_filter();
            if supports_filter {
                let fh = self
                    .state
                    .read(cx)
                    .view_filter_input
                    .read(cx)
                    .focus_handle
                    .clone();
                fh.focus(window, cx);
            } else {
                self.state
                    .update(cx, |s, cx| s.open_command_palette(window, cx));
            }
            return;
        }

        if (mods.control || mods.platform) && key == "e" {
            self.state.update(cx, |s, cx| s.toggle_eq_popover(cx));
            return;
        }

        if (mods.control || mods.platform) && key == "m" {
            self.state
                .update(cx, |s, cx| s.request_mini_player(window, cx));
            return;
        }

        if (mods.control || mods.platform) && key == "q" {
            self.state.update(cx, |s, cx| {
                s.force_quit = true;
                s.update_window_bounds(window.window_bounds(), cx);
                let _ = s.config.save(&s.paths.config_file);
                s.save_session_sync();
                s.prepare_shutdown();
            });
            cx.quit();
            return;
        }

        if key == "escape" {
            self.state.update(cx, |s, cx| {
                if s.context_menu.is_some() {
                    s.context_menu = None;
                } else if s.tag_editor.is_some() {
                    s.tag_editor = None;
                } else if s.playlist_modal.is_some() {
                    s.playlist_modal = None;
                } else if s.show_command_palette {
                    s.show_command_palette = false;
                } else if s.show_eq_popover {
                    s.show_eq_popover = false;
                } else if s.show_sleep_popover {
                    s.show_sleep_popover = false;
                } else if s.show_signal_popover {
                    s.show_signal_popover = false;
                } else if !s.view_filter_query.is_empty() && s.route_supports_quick_filter() {
                    s.clear_view_filter(cx);
                } else if s.is_fullscreen {
                    s.is_fullscreen = false;
                    window.defer(cx, |win, _| win.toggle_fullscreen());
                }
                cx.notify();
            });
            self.focus_handle.focus(window, cx);
            return;
        }

        if self.state.read(cx).tag_editor.is_some() {
            return;
        }

        if self.state.read(cx).playlist_modal.is_some() {
            if key == "enter" {
                self.state
                    .update(cx, |s, cx| s.submit_playlist_modal(window, cx));
                self.focus_handle.focus(window, cx);
            }
            return;
        }

        let palette_open = self.state.read(cx).show_command_palette;
        if palette_open {
            match key {
                "down" => {
                    self.state.update(cx, |s, cx| {
                        let total = command_palette::palette_total_items(s);
                        if total > 0 {
                            s.palette_selected_index = (s.palette_selected_index + 1) % total;
                            if let Some(row_idx) =
                                command_palette::palette_row_index(s, s.palette_selected_index)
                            {
                                s.palette_scroll.scroll_to_item(row_idx);
                            }
                            cx.notify();
                        }
                    });
                    return;
                }
                "up" => {
                    self.state.update(cx, |s, cx| {
                        let total = command_palette::palette_total_items(s);
                        if total > 0 {
                            s.palette_selected_index = if s.palette_selected_index == 0 {
                                total - 1
                            } else {
                                s.palette_selected_index - 1
                            };
                            if let Some(row_idx) =
                                command_palette::palette_row_index(s, s.palette_selected_index)
                            {
                                s.palette_scroll.scroll_to_item(row_idx);
                            }
                            cx.notify();
                        }
                    });
                    return;
                }
                "enter" => {
                    self.state.update(cx, |s, cx| {
                        let idx = s.palette_selected_index;
                        command_palette::activate_palette_index(s, idx, cx);
                    });
                    self.focus_handle.focus(window, cx);
                    return;
                }
                _ => {}
            }
        }

        let palette_focused = self
            .state
            .read(cx)
            .palette_input
            .read(cx)
            .focus_handle
            .is_focused(window);
        if palette_focused {
            return;
        }

        match key {
            "space" => self.state.update(cx, |s, cx| s.toggle_play_pause(cx)),
            "right" if mods.control || mods.platform => {
                self.state.update(cx, |s, cx| s.next_track(cx));
            }
            "left" if mods.control || mods.platform => {
                self.state.update(cx, |s, cx| s.prev_track(cx));
            }
            "right" => {
                self.state.update(cx, |s, cx| {
                    let target = s.position_ms.saturating_add(5_000);
                    s.seek_ms(target, cx);
                });
            }
            "left" => {
                self.state.update(cx, |s, cx| {
                    let target = s.position_ms.saturating_sub(5_000);
                    s.seek_ms(target, cx);
                });
            }
            "up" => {
                self.state.update(cx, |s, cx| {
                    let len = s.active_track_list().len();
                    if len > 0 {
                        s.selected_track_index = Some(match s.selected_track_index {
                            Some(i) if i > 0 => i - 1,
                            _ => 0,
                        });
                        cx.notify();
                    }
                });
            }
            "down" => {
                self.state.update(cx, |s, cx| {
                    let len = s.active_track_list().len();
                    if len > 0 {
                        s.selected_track_index = Some(match s.selected_track_index {
                            Some(i) if i + 1 < len => i + 1,
                            Some(i) => i,
                            None => 0,
                        });
                        cx.notify();
                    }
                });
            }
            "enter" => {
                self.state.update(cx, |s, cx| {
                    let list = s.active_track_list();
                    if let Some(idx) = s.selected_track_index
                        && idx < list.len()
                    {
                        s.play_tracks_at(&list, idx, cx);
                    }
                });
            }
            "f" => {
                self.state.update(cx, |s, cx| {
                    let list = s.active_track_list();
                    let target_id = s
                        .selected_track_index
                        .and_then(|i| list.get(i).map(|t| t.id))
                        .or_else(|| s.active_track.as_ref().map(|t| t.id));
                    if let Some(id) = target_id {
                        s.toggle_favorite(id, cx);
                    }
                });
            }
            "m" => self.state.update(cx, |s, cx| s.toggle_mute(cx)),
            "q" => self.state.update(cx, |s, cx| s.toggle_queue_drawer(cx)),
            "s" => self.state.update(cx, |s, cx| s.toggle_shuffle(cx)),
            "r" => self.state.update(cx, |s, cx| s.cycle_repeat(cx)),
            "l" => self.state.update(cx, |s, cx| s.cycle_ab_loop(cx)),
            _ => {}
        }
    }
}

impl Focusable for OrienShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OrienShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keep_animating = self.state.update(cx, |s, _| s.step_visual_frame());
        if keep_animating {
            window.request_animation_frame();
        }

        let theme = Theme::get(cx).clone();
        let state = self.state.read(cx);
        let entity = &self.state;

        let e_search = entity.clone();
        let e_theme = entity.clone();

        let main_pane = if state.is_fullscreen {
            now_playing::render_now_playing(state, entity, cx).into_any_element()
        } else {
            match &state.route {
                Route::Tracks => {
                    track_table::render_track_table(state, entity, &state.tracks, "All Tracks", cx)
                        .into_any_element()
                }
                Route::Albums => {
                    album_grid::render_album_grid(state, entity, window, cx).into_any_element()
                }
                Route::AlbumDetail(alb_id) => {
                    album_grid::render_album_detail(state, entity, alb_id, cx).into_any_element()
                }
                Route::Artists => {
                    artist_view::render_artist_grid(state, entity, window, cx).into_any_element()
                }
                Route::ArtistDetail(artist_id) => {
                    artist_view::render_artist_detail(state, entity, artist_id, cx)
                        .into_any_element()
                }
                Route::Folders => {
                    folder_view::render_folder_view(state, entity, cx).into_any_element()
                }
                Route::Favorites => track_table::render_track_table(
                    state,
                    entity,
                    &state.favorite_tracks,
                    "Favorites",
                    cx,
                )
                .into_any_element(),
                Route::RecentlyPlayed => track_table::render_track_table(
                    state,
                    entity,
                    &state.recent_tracks,
                    "Recently Played",
                    cx,
                )
                .into_any_element(),
                Route::PlaylistDetail(pid) => {
                    playlist_view::render_playlist_detail(state, entity, *pid, cx)
                        .into_any_element()
                }
                Route::NowPlaying => {
                    now_playing::render_now_playing(state, entity, cx).into_any_element()
                }
                Route::Settings => {
                    settings_view::render_settings_view(state, entity, cx).into_any_element()
                }
            }
        };

        let context_menu_el = state.context_menu.as_ref().map(|menu| {
            let t = menu.track.clone();
            let tid = t.id;
            let fav_label = if t.is_favorite {
                "Remove from Favorites"
            } else {
                "Add to Favorites"
            };
            let fav_icon = if t.is_favorite {
                Icon::HeartFilled
            } else {
                Icon::Heart
            };
            let album_id = AlbumId(format!("{}::{}", t.album_artist, t.album));
            let artist_id = ArtistId(t.album_artist.clone());
            let path_for_reveal = t.path.clone();
            let t_loudness = t.clone();
            let t_tags = t.clone();
            let t_pl_summary = format!("{} - {}", t.artist, t.title);

            let e_play = entity.clone();
            let e_next = entity.clone();
            let e_q = entity.clone();
            let e_pl = entity.clone();
            let e_fav = entity.clone();
            let e_alb = entity.clone();
            let e_art = entity.clone();
            let e_loudness = entity.clone();
            let e_tags = entity.clone();
            let e_dismiss = entity.clone();

            ContextMenu::new(menu.position)
                .action("ctx-play", "Play Now", Some(Icon::Play), move |_, _, cx| {
                    e_play.update(cx, |s, cx| {
                        s.play_tracks_at(std::slice::from_ref(&t), 0, cx)
                    });
                })
                .action(
                    "ctx-next",
                    "Play Next",
                    Some(Icon::Next),
                    move |_, _, cx| {
                        e_next.update(cx, |s, cx| s.play_next_track(tid, cx));
                    },
                )
                .action(
                    "ctx-queue",
                    "Add to Queue",
                    Some(Icon::Queue),
                    move |_, _, cx| {
                        e_q.update(cx, |s, cx| s.enqueue_track(tid, cx));
                    },
                )
                .action(
                    "ctx-add-playlist",
                    "Add to Playlist...",
                    Some(Icon::Playlist),
                    move |_, win, cx| {
                        e_pl.update(cx, |s, cx| {
                            s.open_add_to_playlist_modal(vec![tid], t_pl_summary.clone(), win, cx)
                        });
                    },
                )
                .separator()
                .action("ctx-fav", fav_label, Some(fav_icon), move |_, _, cx| {
                    e_fav.update(cx, |s, cx| s.toggle_favorite(tid, cx));
                })
                .action(
                    "ctx-alb",
                    "Go to Album",
                    Some(Icon::Albums),
                    move |_, _, cx| {
                        e_alb.update(cx, |s, cx| {
                            s.set_route(Route::AlbumDetail(album_id.clone()), cx);
                        });
                    },
                )
                .action(
                    "ctx-art",
                    "Go to Artist",
                    Some(Icon::Artists),
                    move |_, _, cx| {
                        e_art.update(cx, |s, cx| {
                            s.set_route(Route::ArtistDetail(artist_id.clone()), cx);
                        });
                    },
                )
                .separator()
                .action(
                    "ctx-loudness",
                    "Analyze Loudness",
                    Some(Icon::Spectrum),
                    move |_, _, cx| {
                        e_loudness.update(cx, |s, cx| {
                            s.analyze_track_loudness(t_loudness.clone(), cx);
                        });
                    },
                )
                .action(
                    "ctx-properties",
                    "Properties / Edit Tags...",
                    Some(Icon::Info),
                    move |_, win, cx| {
                        e_tags.update(cx, |s, cx| {
                            s.open_track_tag_editor(t_tags.clone(), win, cx);
                        });
                    },
                )
                .action(
                    "ctx-reveal",
                    "Reveal in File Explorer",
                    Some(Icon::FolderOpen),
                    move |_, _, _| {
                        reveal_in_file_manager(&path_for_reveal);
                    },
                )
                .on_dismiss(move |_, cx| {
                    e_dismiss.update(cx, |s, cx| {
                        s.context_menu = None;
                        cx.notify();
                    });
                })
        });

        let drop_accent = theme.accent_primary;

        div()
            .id("orien-shell")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_2().border_color(drop_accent)
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let list = paths.0.to_vec();
                this.state
                    .update(cx, |s, cx| s.handle_external_paths(list, cx));
            }))
            .size_full()
            .bg(theme.surface_base)
            .text_color(theme.text_primary)
            .flex()
            .flex_col()
            .relative()
            .when(!state.is_fullscreen, |el| {
                el.child(
                    Titlebar::new("Orien")
                        .on_open_search(move |_, win, cx| {
                            e_search.update(cx, |s, cx| s.open_command_palette(win, cx));
                        })
                        .on_toggle_theme(move |_, win, cx| {
                            e_theme.update(cx, |s, cx| s.toggle_theme(win, cx));
                        }),
                )
            })
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .when(!state.is_fullscreen, |el| {
                        el.child(sidebar::render_sidebar(state, entity, cx))
                    })
                    .child(main_pane)
                    .when(state.show_queue && !state.is_fullscreen, |el| {
                        el.child(queue_drawer::render_queue_drawer(state, entity, cx))
                    }),
            )
            .when(!state.is_fullscreen, |el| {
                el.child(transport_bar::render_transport_bar(state, entity, cx))
            })
            .when(state.show_signal_popover, |el| {
                let close_sig = entity.clone();
                el.child(
                    div()
                        .id("signal-popover-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            close_sig.update(cx, |s, cx| {
                                s.show_signal_popover = false;
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .absolute()
                                .bottom(px(88.0))
                                .right(px(16.0))
                                .child(signal_path::render_signal_path_popover(state, entity, cx)),
                        ),
                )
            })
            .when(state.show_eq_popover, |el| {
                let close_eq = entity.clone();
                el.child(
                    div()
                        .id("eq-popover-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            close_eq.update(cx, |s, cx| {
                                s.show_eq_popover = false;
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .absolute()
                                .bottom(px(88.0))
                                .right(px(16.0))
                                .child(eq_popover::render_eq_popover(state, entity, cx)),
                        ),
                )
            })
            .when(state.show_sleep_popover, |el| {
                let close_sleep = entity.clone();
                el.child(
                    div()
                        .id("sleep-popover-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            close_sleep.update(cx, |s, cx| {
                                s.show_sleep_popover = false;
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .absolute()
                                .bottom(px(88.0))
                                .right(px(16.0))
                                .child(sleep_popover::render_sleep_popover(state, entity, cx)),
                        ),
                )
            })
            .when_some(context_menu_el, |el, menu| el.child(menu))
            .when(state.playlist_modal.is_some(), |el| {
                el.child(playlist_modal::render_playlist_modal(state, entity, cx))
            })
            .when(state.tag_editor.is_some(), |el| {
                el.child(tag_editor_modal::render_tag_editor_modal(state, entity, cx))
            })
            .when(state.show_command_palette, |el| {
                el.child(command_palette::render_command_palette(state, entity, cx))
            })
    }
}

fn normalize_recorded_key(key: &str) -> Option<String> {
    let lower = key.trim().to_ascii_lowercase();
    let mapped = match lower.as_str() {
        " " | "space" => "Space".to_string(),
        "left" => "Left".to_string(),
        "right" => "Right".to_string(),
        "up" => "Up".to_string(),
        "down" => "Down".to_string(),
        "enter" | "return" => "Enter".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" => "Delete".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "plus" | "=" => "Plus".to_string(),
        "minus" | "-" => "Minus".to_string(),
        s if s.starts_with('f') && s[1..].parse::<u8>().is_ok() => s.to_ascii_uppercase(),
        s if s.len() == 1 && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) => {
            s.to_ascii_uppercase()
        }
        _ => return None,
    };
    Some(mapped)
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
