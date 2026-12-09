use crate::Theme;
use gpui::{
    App, Bounds, ClickEvent, Element, ElementId, GlobalElementId, Hitbox, Hsla, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Style, Window, px, size,
};
use std::rc::Rc;
use std::time::Instant;

type ToggleHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub struct ToggleSwitch {
    id: ElementId,
    checked: bool,
    on_toggle: Option<ToggleHandler>,
}

impl ToggleSwitch {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            on_toggle: None,
        }
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

#[derive(Default)]
pub struct ToggleAnimState {
    initialized: bool,
    t: f32,
    last_frame: Option<Instant>,
}

impl Element for ToggleSwitch {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style {
            size: size(px(36.0).into(), px(20.0).into()),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = Theme::get(cx).clone();
        let target = if self.checked { 1.0_f32 } else { 0.0_f32 };
        let mut t = target;

        if let Some(el_id) = id {
            let hitbox_id = hitbox.id;
            let on_toggle = self.on_toggle.clone();
            t = window.with_element_state(el_id, |state: Option<ToggleAnimState>, window| {
                let mut st = state.unwrap_or_default();
                if !st.initialized {
                    st.initialized = true;
                    st.t = target;
                } else {
                    let diff = target - st.t;
                    if diff.abs() > 0.004 {
                        let now = Instant::now();
                        let dt = st
                            .last_frame
                            .map(|p| now.duration_since(p).as_secs_f32().clamp(0.001, 0.05))
                            .unwrap_or(0.016);
                        st.last_frame = Some(now);
                        let alpha = 1.0 - (-dt / 0.055).exp();
                        st.t += diff * alpha;
                        window.request_animation_frame();
                    } else {
                        st.t = target;
                        st.last_frame = None;
                    }
                }

                if let Some(handler) = on_toggle {
                    let h_up = handler;
                    window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble()
                            && ev.button == MouseButton::Left
                            && hitbox_id.is_hovered(window)
                        {
                            cx.stop_propagation();
                        }
                    });
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                        if phase.bubble()
                            && ev.button == MouseButton::Left
                            && hitbox_id.is_hovered(window)
                        {
                            let click = ClickEvent::default();
                            h_up(&click, window, cx);
                            cx.stop_propagation();
                        }
                    });
                }

                let cur = st.t;
                (cur, st)
            });
        }

        let off = theme.surface_active;
        let on = theme.accent_primary;
        let track_color = Hsla {
            h: lerp_hue(off.h, on.h, t),
            s: off.s + (on.s - off.s) * t,
            l: off.l + (on.l - off.l) * t,
            a: off.a + (on.a - off.a) * t,
        };
        let track_border = Hsla {
            h: theme.border_strong.h,
            s: theme.border_strong.s,
            l: theme.border_strong.l,
            a: theme.border_strong.a * (1.0 - t),
        };

        window.paint_quad(gpui::quad(
            bounds,
            gpui::Corners::all(px(10.0)),
            track_color,
            px(1.0),
            track_border,
            gpui::BorderStyle::Solid,
        ));

        let thumb_d = px(16.0);
        let travel = px(16.0);
        let thumb_x = bounds.origin.x + px(2.0) + travel * t;
        let thumb_y = bounds.origin.y + (bounds.size.height - thumb_d) * 0.5;
        let thumb_bounds = Bounds::new(Point::new(thumb_x, thumb_y), size(thumb_d, thumb_d));
        let thumb_color = if theme.is_dark {
            gpui::rgb(0xF4F4F6)
        } else {
            gpui::rgb(0xFFFFFF)
        };

        window.paint_quad(gpui::quad(
            thumb_bounds,
            gpui::Corners::all(px(8.0)),
            thumb_color,
            px(0.0),
            gpui::transparent_black(),
            gpui::BorderStyle::Solid,
        ));
    }
}

fn lerp_hue(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + 0.5).rem_euclid(1.0) - 0.5;
    (a + d * t).rem_euclid(1.0)
}
