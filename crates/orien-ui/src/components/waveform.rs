use crate::{FONT_MONO, Theme, format_duration_ms};
use gpui::{
    App, Bounds, Corners, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Style, TextRun, Window,
    fill, px, size,
};
use orien_core::WAVEFORM_BINS;
use std::rc::Rc;

type SeekHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

pub struct WaveformBar {
    id: ElementId,
    peaks: Vec<u8>,
    progress: f32,
    duration_ms: u64,
    ab_loop: Option<(f32, Option<f32>)>,
    height: Pixels,
    on_seek: Option<SeekHandler>,
}

impl WaveformBar {
    pub fn new(id: impl Into<ElementId>, peaks: Vec<u8>, progress: f32) -> Self {
        Self {
            id: id.into(),
            peaks,
            progress: progress.clamp(0.0, 1.0),
            duration_ms: 0,
            ab_loop: None,
            height: px(28.0),
            on_seek: None,
        }
    }

    pub fn ab_loop(mut self, loop_ratios: Option<(f32, Option<f32>)>) -> Self {
        self.ab_loop = loop_ratios;
        self
    }

    pub fn duration_ms(mut self, duration_ms: u64) -> Self {
        self.duration_ms = duration_ms;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = px(height);
        self
    }

    pub fn on_seek(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_seek = Some(Rc::new(handler));
        self
    }
}

impl Element for WaveformBar {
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
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = self.height.into();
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
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = Theme::get(cx).clone();
        let bin_count = if self.peaks.is_empty() {
            WAVEFORM_BINS
        } else {
            self.peaks.len()
        };

        let total_w = bounds.size.width;
        let max_h = bounds.size.height - px(4.0);
        let center_y = bounds.origin.y + bounds.size.height * 0.5;
        let step = total_w / bin_count as f32;
        let bar_w = (step * 0.62).max(px(1.5)).min(px(4.0));

        let played_x = bounds.origin.x + total_w * self.progress;

        if let Some((a_ratio, b_opt)) = self.ab_loop {
            let a_x = bounds.origin.x + total_w * a_ratio.clamp(0.0, 1.0);
            if let Some(b_ratio) = b_opt {
                let b_x = bounds.origin.x + total_w * b_ratio.clamp(0.0, 1.0);
                if b_x > a_x {
                    let span_bounds = Bounds::new(
                        Point::new(a_x, bounds.origin.y + px(1.0)),
                        size(b_x - a_x, bounds.size.height - px(2.0)),
                    );
                    window.paint_quad(fill(span_bounds, theme.accent_primary.opacity(0.14)));
                }
                let pin_b = Bounds::new(
                    Point::new(b_x - px(1.0), bounds.origin.y),
                    size(px(2.0), bounds.size.height),
                );
                window.paint_quad(fill(pin_b, theme.accent_primary.opacity(0.9)));
            }
            let pin_a = Bounds::new(
                Point::new(a_x - px(1.0), bounds.origin.y),
                size(px(2.0), bounds.size.height),
            );
            window.paint_quad(fill(pin_a, theme.accent_primary.opacity(0.9)));
        }

        for idx in 0..bin_count {
            let amp = self
                .peaks
                .get(idx)
                .map(|&v| (v as f32 / 255.0).max(0.08))
                .unwrap_or(0.14);

            let bar_h = (max_h * amp).max(px(3.0));
            let x = bounds.origin.x + step * idx as f32;
            let y = center_y - bar_h * 0.5;

            let color = if x <= played_x {
                theme.accent_primary
            } else {
                theme.border_strong
            };

            let bar_bounds = Bounds::new(Point::new(x, y), size(bar_w, bar_h));
            window.paint_quad(gpui::quad(
                bar_bounds,
                Corners::all(px(1.0)),
                color,
                px(0.0),
                gpui::transparent_black(),
                gpui::BorderStyle::Solid,
            ));
        }

        // Hover indicator line + timestamp tooltip
        if hitbox.is_hovered(window) {
            let mouse_x = window.mouse_position().x;
            if mouse_x >= bounds.origin.x && mouse_x <= bounds.origin.x + total_w {
                let cursor_bounds = Bounds::new(
                    Point::new(mouse_x, bounds.origin.y + px(2.0)),
                    size(px(1.5), bounds.size.height - px(4.0)),
                );
                window.paint_quad(fill(cursor_bounds, theme.text_primary.opacity(0.65)));

                if self.duration_ms > 0 {
                    let ratio = ((mouse_x - bounds.origin.x) / total_w).clamp(0.0, 1.0);
                    let hover_ms = (ratio * self.duration_ms as f32) as u64;
                    let label = format_duration_ms(hover_ms);
                    let font_size = px(11.0);
                    let mut font = window.text_style().font();
                    font.family = FONT_MONO.into();
                    let run = TextRun {
                        len: label.len(),
                        font,
                        color: theme.text_primary,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let shaped =
                        window
                            .text_system()
                            .shape_line(label.into(), font_size, &[run], None);
                    let pad_x = px(6.0);
                    let pill_w = shaped.width + pad_x * 2.0;
                    let pill_h = px(18.0);
                    let pill_x = (mouse_x - pill_w * 0.5)
                        .max(bounds.origin.x)
                        .min(bounds.origin.x + total_w - pill_w);
                    let pill_y = bounds.origin.y - pill_h - px(4.0);
                    let pill_bounds = Bounds::new(Point::new(pill_x, pill_y), size(pill_w, pill_h));
                    window.paint_quad(gpui::quad(
                        pill_bounds,
                        Corners::all(px(4.0)),
                        theme.surface_elevated,
                        px(1.0),
                        theme.border_strong,
                        gpui::BorderStyle::Solid,
                    ));
                    let _ = shaped.paint(
                        Point::new(pill_x + pad_x, pill_y + px(2.0)),
                        px(14.0),
                        gpui::TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
            }
        }

        if let Some(on_seek) = self.on_seek.clone() {
            let hitbox_id = hitbox.id;
            let on_down = on_seek.clone();
            let on_move = on_seek;

            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && ev.button == MouseButton::Left && hitbox_id.is_hovered(window)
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
        }
    }
}
