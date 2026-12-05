use crate::Theme;
use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Style, Window, fill, px, size,
};
use std::rc::Rc;
use std::time::Instant;

type ValueHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// Vertical fader (`0.0` at bottom, `1.0` at top, `0.5` center detent for `0 dB`).
/// Supports click, drag, and double-click to reset to `0.5`.
pub struct VerticalSlider {
    id: ElementId,
    value: f32,
    width: Pixels,
    height: Pixels,
    enabled: bool,
    on_change: Option<ValueHandler>,
}

impl VerticalSlider {
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value: value.clamp(0.0, 1.0),
            width: px(28.0),
            height: px(132.0),
            enabled: true,
            on_change: None,
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = px(height);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

#[derive(Default)]
pub struct VerticalSliderState {
    initialized: bool,
    display_value: f32,
    last_frame: Option<Instant>,
}

impl Element for VerticalSlider {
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
        let pad_v = px(6.0);
        let usable_h = (bounds.size.height - pad_v * 2.0).max(px(12.0));
        let top_y = bounds.origin.y + pad_v;
        let center_x = bounds.origin.x + bounds.size.width * 0.5;
        let track_w = px(4.0);

        let mut display_val = self.value;
        if let Some(el_id) = id {
            let hitbox_id = hitbox.id;
            let target = self.value;
            let on_change = self.on_change.clone();
            display_val =
                window.with_element_state(el_id, |state: Option<VerticalSliderState>, window| {
                    let mut st = state.unwrap_or_default();
                    if !st.initialized {
                        st.initialized = true;
                        st.display_value = target;
                    } else {
                        let diff = target - st.display_value;
                        if diff.abs() > 0.003 {
                            let now = Instant::now();
                            let dt = st
                                .last_frame
                                .map(|p| now.duration_since(p).as_secs_f32().clamp(0.001, 0.05))
                                .unwrap_or(0.016);
                            st.last_frame = Some(now);
                            let alpha = 1.0 - (-dt / 0.045).exp();
                            st.display_value += diff * alpha;
                            window.request_animation_frame();
                        } else {
                            st.display_value = target;
                            st.last_frame = None;
                        }
                    }

                    if let Some(on_change) = on_change {
                        let on_down = on_change.clone();
                        let on_move = on_change;

                        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                            if phase.bubble()
                                && ev.button == MouseButton::Left
                                && hitbox_id.is_hovered(window)
                            {
                                let ratio = if ev.click_count >= 2 {
                                    0.5
                                } else {
                                    (1.0 - ((ev.position.y - top_y) / usable_h)).clamp(0.0, 1.0)
                                };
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
                                    (1.0 - ((ev.position.y - top_y) / usable_h)).clamp(0.0, 1.0);
                                on_move(ratio, window, cx);
                            }
                        });
                    }

                    let val = st.display_value;
                    (val, st)
                });
        }

        let track_bounds = Bounds::new(
            Point::new(center_x - track_w * 0.5, top_y),
            size(track_w, usable_h),
        );
        window.paint_quad(fill(track_bounds, theme.border_strong));

        // 0 dB center notch
        let mid_y = top_y + usable_h * 0.5;
        let notch_bounds = Bounds::new(
            Point::new(center_x - px(7.0), mid_y - px(0.5)),
            size(px(14.0), px(1.0)),
        );
        window.paint_quad(fill(notch_bounds, theme.border_subtle));

        // Bi-directional fill from 0.5 center
        let thumb_y = top_y + usable_h * (1.0 - display_val);
        let fill_color = if self.enabled {
            theme.accent_primary
        } else {
            theme.text_muted
        };
        let fill_top = thumb_y.min(mid_y);
        let fill_h = (thumb_y - mid_y).abs();
        if fill_h > px(0.5) {
            let fill_bounds = Bounds::new(
                Point::new(center_x - track_w * 0.5, fill_top),
                size(track_w, fill_h),
            );
            window.paint_quad(fill(fill_bounds, fill_color));
        }

        let thumb_r = px(5.5);
        let thumb_bounds = Bounds::new(
            Point::new(center_x - thumb_r, thumb_y - thumb_r),
            size(thumb_r * 2.0, thumb_r * 2.0),
        );
        window.paint_quad(gpui::quad(
            thumb_bounds,
            gpui::Corners::all(thumb_r),
            if self.enabled {
                theme.text_primary
            } else {
                theme.text_secondary
            },
            px(1.0),
            theme.surface_base,
            gpui::BorderStyle::Solid,
        ));
    }
}
