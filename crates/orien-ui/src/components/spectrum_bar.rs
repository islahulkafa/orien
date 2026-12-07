use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    PathBuilder, Pixels, Point, Style, Window, point, px, size,
};
use orien_core::VisualizerStyle;

const BANDS: usize = 32;
const OSC_SAMPLES: usize = 256;

/// Pure GPUI spectrum / waveform visualizer supporting Mirrored Bars, Smooth Wave, and Stereo Oscilloscope.
pub struct SpectrumBar {
    id: ElementId,
    bands: [f32; BANDS],
    osc_left: [f32; OSC_SAMPLES],
    osc_right: [f32; OSC_SAMPLES],
    style: VisualizerStyle,
    height: Pixels,
    color: Hsla,
}

impl SpectrumBar {
    pub fn new(id: impl Into<ElementId>, bands: [f32; BANDS], color: Hsla) -> Self {
        Self {
            id: id.into(),
            bands,
            osc_left: [0.0; OSC_SAMPLES],
            osc_right: [0.0; OSC_SAMPLES],
            style: VisualizerStyle::MirroredBars,
            height: px(34.0),
            color,
        }
    }

    pub fn style(mut self, style: VisualizerStyle) -> Self {
        self.style = style;
        self
    }

    pub fn oscilloscope(mut self, left: [f32; OSC_SAMPLES], right: [f32; OSC_SAMPLES]) -> Self {
        self.osc_left = left;
        self.osc_right = right;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = px(height);
        self
    }
}

impl Element for SpectrumBar {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let total_w = f32::from(bounds.size.width);
        let total_h = f32::from(bounds.size.height);
        if total_w < 16.0 || total_h < 4.0 {
            return;
        }

        match self.style {
            VisualizerStyle::MirroredBars => {
                self.paint_mirrored_bars(bounds, total_w, total_h, window)
            }
            VisualizerStyle::SmoothWave => self.paint_smooth_wave(bounds, total_w, total_h, window),
            VisualizerStyle::StereoOscilloscope => {
                self.paint_oscilloscope(bounds, total_w, total_h, window);
            }
        }
    }
}

impl SpectrumBar {
    fn paint_mirrored_bars(
        &self,
        bounds: Bounds<Pixels>,
        total_w: f32,
        total_h: f32,
        window: &mut Window,
    ) {
        let mirrored_count = BANDS * 2;
        let count = mirrored_count as f32;
        let gap = 3.0_f32;
        let bar_w = ((total_w - gap * (count - 1.0)) / count).clamp(2.0, 18.0);
        let used_w = count * bar_w + (count - 1.0) * gap;
        let radius = px((bar_w * 0.5).min(3.0));
        let base_y = f32::from(bounds.origin.y) + total_h;
        let start_x = f32::from(bounds.origin.x) + ((total_w - used_w) * 0.5).max(0.0);

        for i in 0..mirrored_count {
            let band_idx = if i < BANDS { BANDS - 1 - i } else { i - BANDS };
            let level = self.bands[band_idx].clamp(0.0, 1.0);
            let bar_h = (3.0 + level * (total_h - 3.0)).max(3.0);
            let x = start_x + i as f32 * (bar_w + gap);
            let y = base_y - bar_h;
            let edge_dist = i.min(mirrored_count - 1 - i) as f32;
            let edge_fade = (edge_dist / 6.0).clamp(0.35, 1.0);
            let bar_color = Hsla {
                a: (self.color.a * edge_fade).clamp(0.0, 1.0),
                ..self.color
            };

            let rect = Bounds::new(Point::new(px(x), px(y)), size(px(bar_w), px(bar_h)));
            window.paint_quad(gpui::quad(
                rect,
                gpui::Corners::all(radius),
                bar_color,
                px(0.0),
                gpui::transparent_black(),
                gpui::BorderStyle::Solid,
            ));
        }
    }

    fn paint_smooth_wave(
        &self,
        bounds: Bounds<Pixels>,
        total_w: f32,
        total_h: f32,
        window: &mut Window,
    ) {
        let mirrored_count = BANDS * 2;
        let left = f32::from(bounds.origin.x);
        let base_y = f32::from(bounds.origin.y) + total_h;
        let usable_h = (total_h - 6.0).max(4.0);

        let mut pts = Vec::with_capacity(mirrored_count + 2);
        pts.push(point(px(left), px(base_y)));
        for i in 0..mirrored_count {
            let band_idx = if i < BANDS { BANDS - 1 - i } else { i - BANDS };
            let t = i as f32 / (mirrored_count - 1) as f32;
            let edge_dist = i.min(mirrored_count - 1 - i) as f32;
            let taper = (edge_dist / 4.0).clamp(0.0, 1.0);
            let level = self.bands[band_idx].clamp(0.0, 1.0) * taper;
            let x = left + t * total_w;
            let y = base_y - 2.0 - level * usable_h;
            pts.push(point(px(x), px(y)));
        }
        pts.push(point(px(left + total_w), px(base_y)));

        let mut fill_builder = PathBuilder::fill();
        let mut stroke_builder = PathBuilder::stroke(px(1.75));
        for (idx, &pt) in pts.iter().enumerate() {
            if idx == 0 {
                fill_builder.move_to(pt);
                stroke_builder.move_to(pt);
            } else {
                fill_builder.line_to(pt);
                stroke_builder.line_to(pt);
            }
        }
        fill_builder.close();

        let fill_color = Hsla {
            a: (self.color.a * 0.85).clamp(0.08, 0.35),
            ..self.color
        };
        let stroke_color = Hsla {
            a: (self.color.a * 2.2).clamp(0.35, 0.85),
            ..self.color
        };
        if let Ok(path) = fill_builder.build() {
            window.paint_path(path, fill_color);
        }
        if let Ok(path) = stroke_builder.build() {
            window.paint_path(path, stroke_color);
        }
    }

    fn paint_oscilloscope(
        &self,
        bounds: Bounds<Pixels>,
        total_w: f32,
        total_h: f32,
        window: &mut Window,
    ) {
        let left = f32::from(bounds.origin.x);
        let mid_y = f32::from(bounds.origin.y) + total_h * 0.5;
        let amp = (total_h * 0.42).max(4.0);

        let guide_color = Hsla {
            a: 0.14,
            ..self.color
        };
        window.paint_quad(gpui::quad(
            Bounds::new(Point::new(px(left), px(mid_y)), size(px(total_w), px(1.0))),
            gpui::Corners::default(),
            guide_color,
            px(0.0),
            gpui::transparent_black(),
            gpui::BorderStyle::Solid,
        ));

        let paint_channel = |samples: &[f32; OSC_SAMPLES], color: Hsla, w: &mut Window| {
            let mut builder = PathBuilder::stroke(px(1.6));
            for (i, &s) in samples.iter().enumerate() {
                let t = i as f32 / (OSC_SAMPLES - 1) as f32;
                let x = left + t * total_w;
                let y = mid_y - s.clamp(-1.0, 1.0) * amp;
                let pt = point(px(x), px(y));
                if i == 0 {
                    builder.move_to(pt);
                } else {
                    builder.line_to(pt);
                }
            }
            if let Ok(path) = builder.build() {
                w.paint_path(path, color);
            }
        };

        let r_color = Hsla {
            h: (self.color.h + 0.14) % 1.0,
            a: 0.58,
            ..self.color
        };
        let l_color = Hsla {
            a: 0.82,
            ..self.color
        };
        paint_channel(&self.osc_right, r_color, window);
        paint_channel(&self.osc_left, l_color, window);
    }
}
