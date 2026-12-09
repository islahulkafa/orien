use crate::Theme;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct SegmentedTray {
    children: Vec<gpui::AnyElement>,
}

impl SegmentedTray {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.children.push(el.into_any_element());
        self
    }

    pub fn children<I, E>(mut self, els: I) -> Self
    where
        I: IntoIterator<Item = E>,
        E: IntoElement,
    {
        for el in els {
            self.children.push(el.into_any_element());
        }
        self
    }
}

impl Default for SegmentedTray {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for SegmentedTray {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx);
        div()
            .p(px(2.0))
            .rounded(px(8.0))
            .bg(theme.surface_recessed)
            .border_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(2.0))
            .children(self.children)
    }
}

#[derive(IntoElement)]
pub struct SegmentButton {
    id: ElementId,
    label: SharedString,
    active: bool,
    on_click: Option<ClickHandler>,
}

impl SegmentButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            active,
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for SegmentButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let active_bg = if theme.is_dark {
            theme.surface_active
        } else {
            theme.surface_elevated
        };
        let (bg, fg, border, hover_bg) = if self.active {
            (
                active_bg,
                theme.text_primary,
                theme.border_strong,
                active_bg,
            )
        } else {
            (
                gpui::transparent_black(),
                theme.text_secondary,
                gpui::transparent_black(),
                theme.surface_hover,
            )
        };

        let mut el = div()
            .id(self.id)
            .h(px(24.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_xs()
            .font_weight(if self.active {
                gpui::FontWeight::MEDIUM
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(fg)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg).text_color(theme.text_primary));

        el = el.child(self.label);
        if let Some(handler) = self.on_click {
            el = el.on_click(move |ev, win, cx| handler(ev, win, cx));
        }
        el
    }
}
