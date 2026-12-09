use crate::{Icon, Theme};
use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

type ActionHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type DismissHandler = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

pub enum MenuItem {
    Action {
        id: SharedString,
        label: SharedString,
        icon: Option<Icon>,
        on_click: ActionHandler,
    },
    Separator,
}

#[derive(IntoElement)]
pub struct ContextMenu {
    position: Point<Pixels>,
    items: Vec<MenuItem>,
    on_dismiss: Option<DismissHandler>,
}

impl ContextMenu {
    pub fn new(position: Point<Pixels>) -> Self {
        Self {
            position,
            items: Vec::new(),
            on_dismiss: None,
        }
    }

    pub fn action(
        mut self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: Option<Icon>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.items.push(MenuItem::Action {
            id: id.into(),
            label: label.into(),
            icon,
            on_click: Box::new(on_click),
        });
        self
    }

    pub fn separator(mut self) -> Self {
        self.items.push(MenuItem::Separator);
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx);
        let vp = window.viewport_size();
        let menu_w = px(208.0);
        let est_h = px((self.items.len() as f32) * 30.0 + 12.0);
        let left = self
            .position
            .x
            .min((vp.width - menu_w - px(8.0)).max(px(8.0)));
        let top = self
            .position
            .y
            .min((vp.height - est_h - px(8.0)).max(px(8.0)));

        let dismiss_rc = self.on_dismiss;

        let mut rows = Vec::with_capacity(self.items.len());
        for (idx, item) in self.items.into_iter().enumerate() {
            match item {
                MenuItem::Separator => {
                    rows.push(
                        div()
                            .my(px(4.0))
                            .h(px(1.0))
                            .w_full()
                            .bg(theme.border_subtle)
                            .into_any_element(),
                    );
                }
                MenuItem::Action {
                    id,
                    label,
                    icon,
                    on_click,
                } => {
                    let dismiss_item = dismiss_rc.clone();
                    rows.push(
                        div()
                            .id((id, idx))
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.surface_hover))
                            .on_click(move |ev, win, cx| {
                                on_click(ev, win, cx);
                                if let Some(ref d) = dismiss_item {
                                    d(win, cx);
                                }
                            })
                            .when_some(icon, |el, ic| el.child(ic.svg(13.0, theme.text_secondary)))
                            .child(div().text_xs().text_color(theme.text_primary).child(label))
                            .into_any_element(),
                    );
                }
            }
        }

        let dismiss_left = dismiss_rc.clone();
        let dismiss_right = dismiss_rc;

        div()
            .id("context-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                if let Some(ref d) = dismiss_left {
                    d(win, cx);
                }
            })
            .on_mouse_down(MouseButton::Right, move |_, win, cx| {
                if let Some(ref d) = dismiss_right {
                    d(win, cx);
                }
            })
            .child(
                div()
                    .id("context-menu-panel")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(menu_w)
                    .p(px(4.0))
                    .rounded(px(12.0))
                    .bg(theme.surface_elevated)
                    .border_1()
                    .border_color(theme.border_strong)
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }
}

trait WhenExt: Sized {
    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        if let Some(v) = opt { f(self, v) } else { self }
    }
}

impl<T> WhenExt for T {}
