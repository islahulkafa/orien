use crate::Theme;
use gpui::{
    App, Bounds, Corners, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Style,
    Window, px, size,
};
use std::rc::Rc;

type ValueHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

pub struct Slider {
    id: ElementId,
    value: f32,
    width: Pixels,
    height: Pixels,
    on_change: Option<ValueHandler>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value: value.clamp(0.0, 1.0),
            width: px(96.0),
            height: px(20.0),
            on_change: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = px(width);
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

#[derive(Default)]
pub struct SliderState;

impl Element for Slider {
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
            size: size(self.width.into(), self.height.into()),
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
        let track_h = px(4.0);
        let track_y = bounds.origin.y + (bounds.size.height - track_h) * 0.5;
        let track_bounds = Bounds::new(
            Point::new(bounds.origin.x, track_y),
            size(bounds.size.width, track_h),
        );

        window.paint_quad(gpui::quad(
            track_bounds,
            Corners::all(px(2.0)),
            theme.surface_active,
            px(0.0),
            gpui::transparent_black(),
            gpui::BorderStyle::Solid,
        ));

        let fill_w = bounds.size.width * self.value;
        if fill_w > px(0.5) {
            let fill_bounds =
                Bounds::new(Point::new(bounds.origin.x, track_y), size(fill_w, track_h));
            window.paint_quad(gpui::quad(
                fill_bounds,
                Corners::all(px(2.0)),
                theme.accent_primary,
                px(0.0),
                gpui::transparent_black(),
                gpui::BorderStyle::Solid,
            ));
        }

        let thumb_r = px(5.5);
        let thumb_cx = bounds.origin.x + fill_w;
        let thumb_cy = bounds.origin.y + bounds.size.height * 0.5;
        let thumb_bounds = Bounds::new(
            Point::new(thumb_cx - thumb_r, thumb_cy - thumb_r),
            size(thumb_r * 2.0, thumb_r * 2.0),
        );
        window.paint_quad(gpui::quad(
            thumb_bounds,
            Corners::all(thumb_r),
            theme.text_primary,
            px(1.0),
            theme.surface_sidebar,
            gpui::BorderStyle::Solid,
        ));

        if let (Some(el_id), Some(on_change)) = (id, self.on_change.clone()) {
            let hitbox_id = hitbox.id;
            window.with_element_state(el_id, |state: Option<SliderState>, window| {
                let state = state.unwrap_or_default();
                let on_down = on_change.clone();
                let on_move = on_change;

                window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble()
                        && ev.button == MouseButton::Left
                        && hitbox_id.is_hovered(window)
                    {
                        let ratio =
                            ((ev.position.x - bounds.origin.x) / bounds.size.width).clamp(0.0, 1.0);
                        on_down(ratio, window, cx);
                        cx.stop_propagation();
                    }
                });

                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase.bubble()
                        && ev.pressed_button == Some(MouseButton::Left)
                        && hitbox_id.is_hovered(window)
                    {
                        let ratio =
                            ((ev.position.x - bounds.origin.x) / bounds.size.width).clamp(0.0, 1.0);
                        on_move(ratio, window, cx);
                    }
                });

                window.on_mouse_event(move |_ev: &MouseUpEvent, _phase, _window, _cx| {});

                ((), state)
            });
        }
    }
}
