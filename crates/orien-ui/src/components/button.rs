use crate::{Icon, Theme};
use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Icon,
    size: f32,
    icon_size: f32,
    active: bool,
    disabled: bool,
    hover_bg: Option<Hsla>,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: Icon) -> Self {
        Self {
            id: id.into(),
            icon,
            size: 28.0,
            icon_size: 16.0,
            active: false,
            disabled: false,
            hover_bg: None,
            on_click: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn icon_size(mut self, icon_size: f32) -> Self {
        self.icon_size = icon_size;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn hover_bg(mut self, color: Hsla) -> Self {
        self.hover_bg = Some(color);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let icon_color = if self.disabled {
            theme.text_muted
        } else if self.active {
            theme.text_primary
        } else {
            theme.text_secondary
        };

        let bg = if self.active {
            self.hover_bg.unwrap_or(theme.surface_active)
        } else {
            gpui::transparent_black()
        };

        let mut el = div()
            .id(self.id)
            .w(px(self.size))
            .h(px(self.size))
            .rounded(px(8.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(bg)
            .child(self.icon.svg(self.icon_size, icon_color));

        if !self.disabled {
            let hover_bg = self.hover_bg.unwrap_or(theme.surface_hover);
            el = el
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.75));
            if let Some(handler) = self.on_click {
                el = el.on_click(move |ev, win, cx| handler(ev, win, cx));
            }
        }

        el
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Secondary,
    Primary,
    Ghost,
    Danger,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<Icon>,
    variant: ButtonVariant,
    compact: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            variant: ButtonVariant::Secondary,
            compact: false,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn primary(mut self, primary: bool) -> Self {
        self.variant = if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        };
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let (bg, fg, border, hover_bg) = match self.variant {
            ButtonVariant::Primary => (
                theme.action_primary_bg,
                theme.action_primary_fg,
                theme.action_primary_bg,
                theme.action_primary_bg.opacity(0.88),
            ),
            ButtonVariant::Secondary => (
                theme.surface_elevated,
                theme.text_primary,
                theme.border_subtle,
                theme.surface_hover,
            ),
            ButtonVariant::Ghost => (
                gpui::transparent_black(),
                theme.text_secondary,
                gpui::transparent_black(),
                theme.surface_hover,
            ),
            ButtonVariant::Danger => (
                theme.surface_elevated,
                theme.status_danger,
                theme.status_danger.opacity(0.35),
                theme.status_danger.opacity(0.14),
            ),
        };

        let height = if self.compact { px(28.0) } else { px(32.0) };
        let px_pad = if self.compact { px(10.0) } else { px(12.0) };

        let mut el = div()
            .id(self.id)
            .px(px_pad)
            .h(height)
            .rounded(px(8.0))
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .text_xs()
            .font_weight(if self.variant == ButtonVariant::Primary {
                gpui::FontWeight::MEDIUM
            } else {
                gpui::FontWeight::NORMAL
            })
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .active(|s| s.opacity(0.84));

        if let Some(icon) = self.icon {
            el = el.child(icon.svg(13.0, fg));
        }

        el = el.child(self.label);

        if let Some(handler) = self.on_click {
            el = el.on_click(move |ev, win, cx| handler(ev, win, cx));
        }

        el
    }
}
