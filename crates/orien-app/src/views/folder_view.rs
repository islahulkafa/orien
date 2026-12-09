use crate::state::{AppState, FolderQueueAction};
use crate::views::track_table;
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orien_ui::{Button, FONT_MONO, Icon, IconButton, Theme};
use std::path::{Path, PathBuf};

fn folder_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

pub fn build_folder_breadcrumbs(
    current: Option<&Path>,
    roots: &[PathBuf],
) -> Vec<(String, PathBuf)> {
    let Some(cur) = current else {
        return Vec::new();
    };
    let matched_root = roots
        .iter()
        .filter(|r| cur.starts_with(r))
        .max_by_key(|r| r.as_os_str().len());

    let mut crumbs = Vec::new();
    if let Some(root) = matched_root {
        crumbs.push((folder_display_name(root), root.clone()));
        if let Ok(rel) = cur.strip_prefix(root) {
            let mut running = root.clone();
            for comp in rel.components() {
                running.push(comp.as_os_str());
                crumbs.push((
                    comp.as_os_str().to_string_lossy().to_string(),
                    running.clone(),
                ));
            }
        }
    } else {
        crumbs.push((folder_display_name(cur), cur.to_path_buf()));
    }
    crumbs
}

pub fn render_folder_view(
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = Theme::get(cx);
    let e_root = entity.clone();
    let e_up = entity.clone();
    let e_play = entity.clone();
    let e_next = entity.clone();
    let e_enqueue = entity.clone();

    let entries = state.filtered_folder_entries();
    let filtered_tracks = state.filtered_tracks(&state.folder_tracks);
    let matched_count = entries.len() + filtered_tracks.len();
    let total_count = state.folder_entries.len() + state.folder_tracks.len();
    let breadcrumbs =
        build_folder_breadcrumbs(state.folder_current.as_deref(), &state.config.library_roots);
    let has_current = state.folder_current.is_some();

    let mut folder_rows = Vec::new();
    for (idx, entry) in entries.into_iter().enumerate() {
        let e_nav = entity.clone();
        let e_row_play = entity.clone();
        let e_row_enqueue = entity.clone();
        let target = entry.path.clone();
        let play_target = entry.path.clone();
        let queue_target = entry.path.clone();
        let name: SharedString = entry.name.clone().into();
        let count: SharedString = if entry.track_count == 1 {
            "1 track".into()
        } else {
            format!("{} tracks", entry.track_count).into()
        };

        folder_rows.push(
            div()
                .id(("folder-entry", idx))
                .w_full()
                .h(px(40.0))
                .px(px(24.0))
                .border_b_1()
                .border_color(theme.border_subtle.opacity(0.45))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, _, cx| {
                    e_nav.update(cx, |s, cx| s.navigate_folder(Some(target.clone()), cx));
                })
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(Icon::Folders.svg(15.0, theme.text_secondary))
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(name),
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
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(count),
                        )
                        .when(entry.track_count > 0, |row| {
                            row.child(
                                IconButton::new(("folder-row-play", idx), Icon::Play)
                                    .size(24.0)
                                    .icon_size(12.0)
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        e_row_play.update(cx, |s, cx| {
                                            s.perform_folder_action(
                                                play_target.clone(),
                                                FolderQueueAction::PlayNow,
                                                cx,
                                            );
                                        });
                                    }),
                            )
                            .child(
                                IconButton::new(("folder-row-queue", idx), Icon::Queue)
                                    .size(24.0)
                                    .icon_size(12.0)
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        e_row_enqueue.update(cx, |s, cx| {
                                            s.perform_folder_action(
                                                queue_target.clone(),
                                                FolderQueueAction::Enqueue,
                                                cx,
                                            );
                                        });
                                    }),
                            )
                        }),
                ),
        );
    }

    div()
        .flex_1()
        .h_full()
        .bg(theme.surface_base)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px(px(24.0))
                .py(px(16.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(4.0))
                                .when(has_current, |el| {
                                    el.child(
                                        IconButton::new("folder-up-btn", Icon::ChevronUp)
                                            .size(26.0)
                                            .icon_size(14.0)
                                            .on_click(move |_, _, cx| {
                                                e_up.update(cx, |s, cx| s.navigate_folder_up(cx));
                                            }),
                                    )
                                })
                                .child(
                                    div()
                                        .id("folder-crumb-root")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(8.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.surface_hover))
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(if has_current {
                                            theme.text_secondary
                                        } else {
                                            theme.text_primary
                                        })
                                        .on_click(move |_, _, cx| {
                                            e_root.update(cx, |s, cx| s.navigate_folder(None, cx));
                                        })
                                        .child("All Music Folders"),
                                )
                                .children(breadcrumbs.into_iter().enumerate().map(
                                    |(idx, (label, path))| {
                                        let e_crumb = entity.clone();
                                        let is_last = state.folder_current.as_ref() == Some(&path);
                                        let seg: SharedString = label.into();
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("/"),
                                            )
                                            .child(
                                                div()
                                                    .id(("folder-crumb", idx))
                                                    .px(px(8.0))
                                                    .py(px(4.0))
                                                    .rounded(px(8.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.surface_hover))
                                                    .text_sm()
                                                    .font_weight(if is_last {
                                                        gpui::FontWeight::MEDIUM
                                                    } else {
                                                        gpui::FontWeight::NORMAL
                                                    })
                                                    .text_color(if is_last {
                                                        theme.text_primary
                                                    } else {
                                                        theme.text_secondary
                                                    })
                                                    .on_click(move |_, _, cx| {
                                                        e_crumb.update(cx, |s, cx| {
                                                            s.navigate_folder(
                                                                Some(path.clone()),
                                                                cx,
                                                            );
                                                        });
                                                    })
                                                    .child(seg),
                                            )
                                    },
                                )),
                        )
                        .when_some(state.folder_current.as_ref(), |el, current_dir| {
                            let p1 = current_dir.clone();
                            let p2 = current_dir.clone();
                            let p3 = current_dir.clone();
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_shrink_0()
                                    .child(
                                        Button::new("play-folder-btn", "Play All")
                                            .primary(true)
                                            .compact(true)
                                            .on_click(move |_, _, cx| {
                                                e_play.update(cx, |s, cx| {
                                                    s.perform_folder_action(
                                                        p1.clone(),
                                                        FolderQueueAction::PlayNow,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("folder-play-next", "Play Next")
                                            .compact(true)
                                            .on_click(move |_, _, cx| {
                                                e_next.update(cx, |s, cx| {
                                                    s.perform_folder_action(
                                                        p2.clone(),
                                                        FolderQueueAction::PlayNext,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("folder-enqueue", "Enqueue")
                                            .compact(true)
                                            .on_click(move |_, _, cx| {
                                                e_enqueue.update(cx, |s, cx| {
                                                    s.perform_folder_action(
                                                        p3.clone(),
                                                        FolderQueueAction::Enqueue,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    ),
                            )
                        }),
                )
                .child(track_table::render_quick_filter_bar(
                    state,
                    entity,
                    matched_count,
                    total_count,
                    "items",
                    cx,
                )),
        )
        .when(!folder_rows.is_empty(), |el| {
            el.child(div().w_full().flex().flex_col().children(folder_rows))
        })
        .when(!filtered_tracks.is_empty() || has_current, |el| {
            el.child(track_table::render_track_table(
                state,
                entity,
                &filtered_tracks,
                "Folder Tracks",
                cx,
            ))
        })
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

#[cfg(test)]
mod tests {
    use super::build_folder_breadcrumbs;
    use std::path::{Path, PathBuf};

    #[test]
    fn folder_breadcrumbs_resolve_roots_and_nested_segments() {
        let roots = vec![PathBuf::from("C:/Music"), PathBuf::from("D:/HiRes/DSD")];
        assert!(build_folder_breadcrumbs(None, &roots).is_empty());

        let crumbs = build_folder_breadcrumbs(Some(Path::new("C:/Music/Artist/Album")), &roots);
        assert_eq!(
            crumbs,
            vec![
                ("Music".to_string(), PathBuf::from("C:/Music")),
                ("Artist".to_string(), PathBuf::from("C:/Music/Artist")),
                ("Album".to_string(), PathBuf::from("C:/Music/Artist/Album")),
            ]
        );

        let root_only = build_folder_breadcrumbs(Some(Path::new("D:/HiRes/DSD")), &roots);
        assert_eq!(
            root_only,
            vec![("DSD".to_string(), PathBuf::from("D:/HiRes/DSD"))]
        );
    }
}
