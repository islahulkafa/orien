use crate::{FONT_MONO, Icon, IconButton, Theme};
use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, px,
};

type SimpleHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Titlebar {
    title: SharedString,
    search_placeholder: SharedString,
    update_badge: Option<SharedString>,
    on_open_search: Option<SimpleHandler>,
    on_toggle_theme: Option<SimpleHandler>,
    on_open_update: Option<SimpleHandler>,
}

impl Titlebar {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            search_placeholder: "Search library".into(),
            update_badge: None,
            on_open_search: None,
            on_toggle_theme: None,
            on_open_update: None,
        }
    }

    pub fn update_badge(mut self, badge: Option<impl Into<SharedString>>) -> Self {
        self.update_badge = badge.map(Into::into);
        self
    }

    pub fn on_open_update(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_update = Some(Box::new(handler));
        self
    }

    pub fn on_open_search(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_search = Some(Box::new(handler));
        self
    }

    pub fn on_toggle_theme(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_theme = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Titlebar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let is_dark = theme.is_dark;
        let bg = theme.surface_sidebar;
        let border = theme.border_subtle;
        let recessed = theme.surface_recessed;
        let elevated = theme.surface_elevated;
        let hover_bg = theme.surface_hover;
        let text_primary = theme.text_primary;
        let text_muted = theme.text_muted;
        let text_secondary = theme.text_secondary;

        let mut search_pill = div()
            .id("titlebar-search-trigger")
            .w(px(340.0))
            .h(px(28.0))
            .px(px(10.0))
            .rounded(px(8.0))
            .bg(recessed)
            .border_1()
            .border_color(border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(Icon::Search.svg(13.0, text_muted))
                    .child(
                        div()
                            .text_xs()
                            .text_color(text_muted)
                            .child(self.search_placeholder),
                    ),
            )
            .child(
                div()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(elevated)
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(text_muted)
                    .child("Ctrl+K"),
            );

        if let Some(handler) = self.on_open_search {
            search_pill = search_pill.on_click(move |ev, win, cx| handler(ev, win, cx));
        }

        let mut theme_btn = IconButton::new(
            "titlebar-theme-toggle",
            if is_dark { Icon::Sun } else { Icon::Moon },
        )
        .size(28.0)
        .icon_size(14.0);
        if let Some(handler) = self.on_toggle_theme {
            theme_btn = theme_btn.on_click(move |ev, win, cx| handler(ev, win, cx));
        }

        let update_pill = self.update_badge.map(|badge| {
            let accent = theme.accent_primary;
            let accent_bg = theme.accent_muted;
            let on_click = self.on_open_update;
            let mut pill = div()
                .id("titlebar-update-pill")
                .mr(px(8.0))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .bg(accent_bg)
                .border_1()
                .border_color(accent)
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(accent.opacity(0.22)))
                .child(badge);
            if let Some(handler) = on_click {
                pill = pill.on_click(move |ev, win, cx| handler(ev, win, cx));
            }
            pill
        });

        let is_mac = cfg!(target_os = "macos");

        div()
            .h(px(44.0))
            .w_full()
            .bg(bg)
            .border_b_1()
            .border_color(border)
            .flex()
            .items_center()
            .pl(px(12.0))
            .when(is_mac, |el| el.pr(px(12.0)))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(is_mac, |el| el.pl(px(64.0)))
                    .window_control_area(WindowControlArea::Drag)
                    .child(Icon::OrienMark.svg(18.0, text_primary))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(text_primary)
                            .child(self.title),
                    ),
            )
            .child(search_pill)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .when_some(update_pill, |el, pill| el.child(pill))
                    .child(div().mr(px(8.0)).child(theme_btn))
                    .when(!is_mac, |el| {
                        let is_max = window.is_maximized();
                        el.child(
                            div()
                                .id("win-min")
                                .w(px(40.0))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .window_control_area(WindowControlArea::Min)
                                .child(Icon::Minimize.svg(13.0, text_secondary)),
                        )
                        .child(
                            div()
                                .id("win-max")
                                .w(px(40.0))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .window_control_area(WindowControlArea::Max)
                                .child(
                                    Icon::Maximize
                                        .svg(if is_max { 12.0 } else { 13.0 }, text_secondary),
                                ),
                        )
                        .child(
                            div()
                                .id("win-close")
                                .w(px(40.0))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(gpui::rgb(0xC42B1C)).text_color(gpui::rgb(0xFFFFFF))
                                })
                                .window_control_area(WindowControlArea::Close)
                                .child(Icon::Close.svg(13.0, text_secondary)),
                        )
                    }),
            )
    }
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
