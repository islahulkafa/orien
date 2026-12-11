use crate::state::{AppState, Route};
use crate::views::{
    album_grid, artist_view, command_palette, eq_popover, folder_view, lyrics_search_modal,
    now_playing, playlist_modal, playlist_view, queue_drawer, settings_view, shortcuts_modal,
    sidebar, signal_path, sleep_popover, tag_editor_modal, track_table, transport_bar,
    update_modal,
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
use orien_ui::{ContextMenu, FONT_SANS, Icon, Theme, Titlebar};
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
                    let mut window_ops: Vec<(bool, Option<isize>)> = Vec::new();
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
                                    window_ops.push((false, raw));
                                } else {
                                    window_ops.push((true, raw));
                                }
                            }
                            TrayCommand::Show => {
                                let raw = shell.state.read(cx).raw_hwnd;
                                window_ops.push((true, raw));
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
                                return Vec::new();
                            }
                        }
                    }

                    for cmd in ipc_cmds {
                        match cmd {
                            IpcCommand::OpenPaths(paths) => {
                                let raw = shell.state.read(cx).raw_hwnd;
                                window_ops.push((true, raw));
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
                            window_ops.push((true, raw));
                        } else {
                            shell
                                .state
                                .update(cx, |s, cx| s.request_mini_player(win, cx));
                        }
                    }

                    window_ops
                });

                match res {
                    Ok(window_ops) => {
                        for (show, raw) in window_ops {
                            if show {
                                show_and_focus_window(raw);
                                let _ = cx.update(|win, _| win.activate_window());
                            } else {
                                hide_window(raw);
                            }
                        }
                    }
                    Err(_) => break,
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
                    crate::state::schedule_toggle_fullscreen(window, cx);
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

        if (mods.control || mods.platform) && key == "a" {
            let st = self.state.read(cx);
            let modal_open = st.show_command_palette
                || st.show_shortcuts_modal
                || st.tag_editor.is_some()
                || st.playlist_modal.is_some()
                || st.lyrics_search_modal.is_some()
                || st.show_update_modal
                || st.any_text_input_focused(window, cx);
            if !modal_open {
                self.state
                    .update(cx, |s, cx| s.select_all_visible_tracks(cx));
                return;
            }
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

        if ((mods.control || mods.platform) && key == "/") || key == "f1" {
            self.state.update(cx, |s, cx| {
                if s.show_shortcuts_modal {
                    s.close_shortcuts_modal(cx);
                } else {
                    s.open_shortcuts_modal(cx);
                }
            });
            return;
        }

        if key == "escape" {
            self.state.update(cx, |s, cx| {
                if s.context_menu.is_some() {
                    s.context_menu = None;
                } else if s.show_shortcuts_modal {
                    s.show_shortcuts_modal = false;
                } else if s.show_update_modal {
                    s.show_update_modal = false;
                } else if s.tag_editor.is_some() {
                    s.tag_editor = None;
                } else if s.playlist_modal.is_some() {
                    s.playlist_modal = None;
                } else if s.lyrics_search_modal.is_some() {
                    s.lyrics_search_modal = None;
                } else if s.show_command_palette {
                    s.show_command_palette = false;
                } else if s.show_eq_popover {
                    s.show_eq_popover = false;
                } else if s.show_sleep_popover {
                    s.show_sleep_popover = false;
                } else if s.show_signal_popover {
                    s.show_signal_popover = false;
                } else if s.selected_track_indices.len() > 1 {
                    s.clear_track_selection();
                } else if !s.view_filter_query.is_empty() && s.route_supports_quick_filter() {
                    s.clear_view_filter(cx);
                } else if s.is_fullscreen {
                    s.is_fullscreen = false;
                    crate::state::schedule_toggle_fullscreen(window, cx);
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

        if self.state.read(cx).lyrics_search_modal.is_some() {
            if key == "enter" {
                self.state.update(cx, |s, cx| s.run_lyrics_search(cx));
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
                "tab" => {
                    self.state.update(cx, |s, cx| {
                        s.cycle_palette_filter(mods.shift, cx);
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

        if self.state.read(cx).any_text_input_focused(window, cx) {
            return;
        }

        if self.state.read(cx).show_shortcuts_modal {
            return;
        }

        let is_question = key == "?"
            || (key == "/" && mods.shift)
            || ev.keystroke.key_char.as_deref() == Some("?");
        if is_question {
            self.state.update(cx, |s, cx| s.open_shortcuts_modal(cx));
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
                let shift = mods.shift;
                self.state.update(cx, |s, cx| {
                    let len = s.active_track_list().len();
                    if let Some(next_idx) = s.step_track_selection(-1, shift, len) {
                        if matches!(s.route, Route::PlaylistDetail(_)) {
                            s.playlist_list_scroll
                                .scroll_to_item(next_idx, gpui::ScrollStrategy::Nearest);
                        } else {
                            s.track_list_scroll
                                .scroll_to_item(next_idx, gpui::ScrollStrategy::Nearest);
                        }
                        cx.notify();
                    }
                });
            }
            "down" => {
                let shift = mods.shift;
                self.state.update(cx, |s, cx| {
                    let len = s.active_track_list().len();
                    if let Some(next_idx) = s.step_track_selection(1, shift, len) {
                        if matches!(s.route, Route::PlaylistDetail(_)) {
                            s.playlist_list_scroll
                                .scroll_to_item(next_idx, gpui::ScrollStrategy::Nearest);
                        } else {
                            s.track_list_scroll
                                .scroll_to_item(next_idx, gpui::ScrollStrategy::Nearest);
                        }
                        cx.notify();
                    }
                });
            }
            "enter" => {
                self.state.update(cx, |s, cx| {
                    if s.selected_track_indices.len() >= 2 {
                        let selected = s.selected_tracks();
                        s.play_selected_tracks(&selected, cx);
                    } else {
                        let list = s.active_track_list();
                        if let Some(idx) = s.selected_track_index
                            && idx < list.len()
                        {
                            s.play_tracks_at(&list, idx, cx);
                        }
                    }
                });
            }
            "f" => {
                self.state.update(cx, |s, cx| {
                    if s.selected_track_indices.len() >= 2 {
                        let selected = s.selected_tracks();
                        let all_fav =
                            !selected.is_empty() && selected.iter().all(|t| t.is_favorite);
                        let ids: Vec<_> = selected.into_iter().map(|t| t.id).collect();
                        s.set_favorites_batch(&ids, !all_fav, cx);
                    } else {
                        let list = s.active_track_list();
                        let target_id = s
                            .selected_track_index
                            .and_then(|i| list.get(i).map(|t| t.id))
                            .or_else(|| s.active_track.as_ref().map(|t| t.id));
                        if let Some(id) = target_id {
                            s.toggle_favorite(id, cx);
                        }
                    }
                });
            }
            "delete" | "backspace" => {
                self.state.update(cx, |s, cx| {
                    if let Route::PlaylistDetail(pid) = s.route {
                        let item_ids = s.selected_playlist_item_ids();
                        if !item_ids.is_empty() {
                            s.remove_playlist_items(pid, item_ids, cx);
                        }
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

        let context_menu_el = state.context_menu.as_ref().and_then(|menu| {
            let first = menu.tracks.first()?.clone();
            let is_multi = menu.tracks.len() > 1;
            let count = menu.tracks.len();
            let ids: Vec<_> = menu.tracks.iter().map(|t| t.id).collect();
            let all_fav = menu.tracks.iter().all(|t| t.is_favorite);
            let fav_label = if is_multi {
                if all_fav {
                    "Unfavorite Selected"
                } else {
                    "Favorite Selected"
                }
            } else if first.is_favorite {
                "Remove from Favorites"
            } else {
                "Add to Favorites"
            };
            let fav_icon = if all_fav {
                Icon::HeartFilled
            } else {
                Icon::Heart
            };

            let album_id = AlbumId(format!("{}::{}", first.album_artist, first.album));
            let artist_id = ArtistId(first.album_artist.clone());
            let path_for_reveal = first.path.clone();
            let tracks_play = menu.tracks.clone();
            let tracks_loudness = menu.tracks.clone();
            let tracks_tags = menu.tracks.clone();
            let single_track_tags = first.clone();
            let ids_next = ids.clone();
            let ids_q = ids.clone();
            let ids_pl = ids.clone();
            let ids_fav = ids;
            let pl_summary = if is_multi {
                format!("{count} tracks selected")
            } else {
                format!("{} - {}", first.artist, first.title)
            };

            let e_play = entity.clone();
            let e_next = entity.clone();
            let e_q = entity.clone();
            let e_pl = entity.clone();
            let e_fav = entity.clone();
            let e_alb = entity.clone();
            let e_art = entity.clone();
            let e_loudness = entity.clone();
            let e_tags = entity.clone();
            let e_rm_pl = entity.clone();
            let e_dismiss = entity.clone();

            let mut ctx_menu = ContextMenu::new(menu.position)
                .action(
                    "ctx-play",
                    if is_multi {
                        format!("Play {count} Selected")
                    } else {
                        "Play Now".to_string()
                    },
                    Some(Icon::Play),
                    move |_, _, cx| {
                        e_play.update(cx, |s, cx| s.play_selected_tracks(&tracks_play, cx));
                    },
                )
                .action(
                    "ctx-next",
                    if is_multi {
                        format!("Play {count} Next")
                    } else {
                        "Play Next".to_string()
                    },
                    Some(Icon::Next),
                    move |_, _, cx| {
                        e_next.update(cx, |s, cx| s.play_next_tracks(&ids_next, cx));
                    },
                )
                .action(
                    "ctx-queue",
                    if is_multi {
                        format!("Add {count} to Queue")
                    } else {
                        "Add to Queue".to_string()
                    },
                    Some(Icon::Queue),
                    move |_, _, cx| {
                        e_q.update(cx, |s, cx| s.enqueue_tracks(&ids_q, cx));
                    },
                )
                .action(
                    "ctx-add-playlist",
                    "Add to Playlist...",
                    Some(Icon::Playlist),
                    move |_, win, cx| {
                        e_pl.update(cx, |s, cx| {
                            s.open_add_to_playlist_modal(
                                ids_pl.clone(),
                                pl_summary.clone(),
                                win,
                                cx,
                            )
                        });
                    },
                )
                .separator()
                .action("ctx-fav", fav_label, Some(fav_icon), move |_, _, cx| {
                    e_fav.update(cx, |s, cx| {
                        if is_multi {
                            s.set_favorites_batch(&ids_fav, !all_fav, cx);
                        } else if let Some(&tid) = ids_fav.first() {
                            s.toggle_favorite(tid, cx);
                        }
                    });
                });

            if !is_multi {
                ctx_menu = ctx_menu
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
                    );
            }

            ctx_menu = ctx_menu
                .separator()
                .action(
                    "ctx-loudness",
                    if is_multi {
                        format!("Analyze Loudness ({count})")
                    } else {
                        "Analyze Loudness".to_string()
                    },
                    Some(Icon::Spectrum),
                    move |_, _, cx| {
                        e_loudness.update(cx, |s, cx| {
                            s.analyze_tracks_loudness(tracks_loudness.clone(), cx);
                        });
                    },
                )
                .action(
                    "ctx-properties",
                    if is_multi {
                        format!("Edit Tags ({count})...")
                    } else {
                        "Properties / Edit Tags...".to_string()
                    },
                    Some(Icon::Info),
                    move |_, win, cx| {
                        e_tags.update(cx, |s, cx| {
                            if is_multi {
                                s.open_selection_tag_editor(tracks_tags.clone(), win, cx);
                            } else {
                                s.open_track_tag_editor(single_track_tags.clone(), win, cx);
                            }
                        });
                    },
                );

            if !is_multi {
                ctx_menu = ctx_menu.action(
                    "ctx-reveal",
                    "Reveal in File Explorer",
                    Some(Icon::FolderOpen),
                    move |_, _, _| {
                        reveal_in_file_manager(&path_for_reveal);
                    },
                );
            }

            if let Some((pid, item_ids)) = menu.playlist_removal.clone()
                && !item_ids.is_empty()
            {
                ctx_menu = ctx_menu.separator().action(
                    "ctx-rm-playlist",
                    if is_multi {
                        format!("Remove {count} from Playlist")
                    } else {
                        "Remove from Playlist".to_string()
                    },
                    Some(Icon::Trash),
                    move |_, _, cx| {
                        e_rm_pl.update(cx, |s, cx| {
                            s.remove_playlist_items(pid, item_ids.clone(), cx);
                        });
                    },
                );
            }

            Some(ctx_menu.on_dismiss(move |_, cx| {
                e_dismiss.update(cx, |s, cx| {
                    s.context_menu = None;
                    cx.notify();
                });
            }))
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
            .font_family(FONT_SANS)
            .bg(theme.surface_base)
            .text_color(theme.text_primary)
            .flex()
            .flex_col()
            .relative()
            .when(!state.is_fullscreen, |el| {
                let e_upd = entity.clone();
                el.child(
                    Titlebar::new("Orien")
                        .update_badge(state.visible_update_badge())
                        .on_open_update(move |_, _, cx| {
                            e_upd.update(cx, |s, cx| s.open_update_modal(cx));
                        })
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
            .when(state.lyrics_search_modal.is_some(), |el| {
                el.child(lyrics_search_modal::render_lyrics_search_modal(
                    state, entity, cx,
                ))
            })
            .when(state.tag_editor.is_some(), |el| {
                el.child(tag_editor_modal::render_tag_editor_modal(state, entity, cx))
            })
            .when(state.show_update_modal, |el| {
                el.child(update_modal::render_update_modal(state, entity, cx))
            })
            .when(state.show_shortcuts_modal, |el| {
                el.child(shortcuts_modal::render_shortcuts_modal(state, entity, cx))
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
