use crate::Theme;
use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    PathBuilder, Pixels, Point, Style, Window, fill, point, px, size,
};
use orien_core::{EqConfig, EqMode, evaluate_eq_response_db};

const CURVE_POINTS: usize = 160;
const MIN_FREQ_HZ: f32 = 20.0;
const MAX_FREQ_HZ: f32 = 20_000.0;
const MAX_DB_RANGE: f32 = 15.0;
const FREQ_GRID_HZ: [f32; 9] = [
    62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
const DB_GRID: [f32; 5] = [12.0, 6.0, 0.0, -6.0, -12.0];

/// Analytical live EQ frequency-response curve (20 Hz - 20 kHz, log scale).
pub struct EqCurveGraph {
    id: ElementId,
    eq: EqConfig,
    sample_rate: u32,
    active: bool,
    height: Pixels,
}

impl EqCurveGraph {
    pub fn new(id: impl Into<ElementId>, eq: EqConfig, sample_rate: u32, active: bool) -> Self {
        Self {
            id: id.into(),
            eq,
            sample_rate: sample_rate.max(8_000),
            active,
            height: px(96.0),
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = px(height);
        self
    }
}

fn freq_to_x(freq_hz: f32, left: f32, width: f32) -> f32 {
    let min_log = MIN_FREQ_HZ.ln();
    let max_log = MAX_FREQ_HZ.ln();
    let t = ((freq_hz.clamp(MIN_FREQ_HZ, MAX_FREQ_HZ).ln() - min_log) / (max_log - min_log))
        .clamp(0.0, 1.0);
    left + t * width
}

fn db_to_y(db: f32, top: f32, height: f32) -> f32 {
    let norm = ((MAX_DB_RANGE - db.clamp(-MAX_DB_RANGE, MAX_DB_RANGE)) / (2.0 * MAX_DB_RANGE))
        .clamp(0.0, 1.0);
    top + norm * height
}

impl Element for EqCurveGraph {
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
        cx: &mut App,
    ) {
        let theme = Theme::get(cx).clone();
        let total_w = f32::from(bounds.size.width);
        let total_h = f32::from(bounds.size.height);
        if total_w < 40.0 || total_h < 24.0 {
            return;
        }

        window.paint_quad(gpui::quad(
            bounds,
            gpui::Corners::all(px(6.0)),
            theme.surface_base,
            px(1.0),
            theme.border_subtle,
            gpui::BorderStyle::Solid,
        ));

        let pad_x = 8.0_f32;
        let pad_y = 6.0_f32;
        let plot_left = f32::from(bounds.origin.x) + pad_x;
        let plot_top = f32::from(bounds.origin.y) + pad_y;
        let plot_w = (total_w - pad_x * 2.0).max(1.0);
        let plot_h = (total_h - pad_y * 2.0).max(1.0);

        // Horizontal dB gridlines (+12, +6, 0, -6, -12)
        for &db in &DB_GRID {
            let y = db_to_y(db, plot_top, plot_h);
            let is_zero = db.abs() < 0.01;
            let color = if is_zero {
                theme.border_strong
            } else {
                Hsla {
                    a: 0.45,
                    ..theme.border_subtle
                }
            };
            window.paint_quad(fill(
                Bounds::new(Point::new(px(plot_left), px(y)), size(px(plot_w), px(1.0))),
                color,
            ));
        }

        // Vertical log-frequency gridlines
        let v_color = Hsla {
            a: 0.40,
            ..theme.border_subtle
        };
        for &freq in &FREQ_GRID_HZ {
            let x = freq_to_x(freq, plot_left, plot_w);
            window.paint_quad(fill(
                Bounds::new(Point::new(px(x), px(plot_top)), size(px(1.0), px(plot_h))),
                v_color,
            ));
        }

        // Sample analytical frequency response across 160 log-spaced bins
        let min_log = MIN_FREQ_HZ.ln();
        let max_log = MAX_FREQ_HZ.ln();
        let mut freqs = Vec::with_capacity(CURVE_POINTS);
        for i in 0..CURVE_POINTS {
            let t = i as f32 / (CURVE_POINTS - 1) as f32;
            freqs.push((min_log + t * (max_log - min_log)).exp());
        }
        let dbs = evaluate_eq_response_db(&self.eq, self.sample_rate, &freqs);

        let zero_y = db_to_y(0.0, plot_top, plot_h);
        let line_color = if self.active {
            theme.accent_primary
        } else {
            theme.text_muted
        };
        let fill_color = Hsla {
            a: if self.active { 0.18 } else { 0.08 },
            ..line_color
        };

        let mut fill_builder = PathBuilder::fill();
        let mut stroke_builder = PathBuilder::stroke(px(2.0));

        for (i, (&f, &db)) in freqs.iter().zip(dbs.iter()).enumerate() {
            let pt = point(
                px(freq_to_x(f, plot_left, plot_w)),
                px(db_to_y(db, plot_top, plot_h)),
            );
            if i == 0 {
                fill_builder.move_to(point(pt.x, px(zero_y)));
                fill_builder.line_to(pt);
                stroke_builder.move_to(pt);
            } else {
                fill_builder.line_to(pt);
                stroke_builder.line_to(pt);
            }
        }
        if let Some(&last_f) = freqs.last() {
            fill_builder.line_to(point(px(freq_to_x(last_f, plot_left, plot_w)), px(zero_y)));
        }
        fill_builder.close();

        if let Ok(path) = fill_builder.build() {
            window.paint_path(path, fill_color);
        }
        if let Ok(path) = stroke_builder.build() {
            window.paint_path(path, line_color);
        }

        // Parametric band center markers
        if self.eq.mode == EqMode::Parametric {
            let band_freqs: Vec<f32> = self
                .eq
                .parametric_bands
                .iter()
                .filter(|b| b.enabled)
                .map(|b| b.freq_hz)
                .collect();
            if !band_freqs.is_empty() {
                let band_dbs = evaluate_eq_response_db(&self.eq, self.sample_rate, &band_freqs);
                let marker_r = 3.0_f32;
                for (&f, &db) in band_freqs.iter().zip(band_dbs.iter()) {
                    let cx_pos = freq_to_x(f, plot_left, plot_w);
                    let cy_pos = db_to_y(db, plot_top, plot_h);
                    let marker_bounds = Bounds::new(
                        Point::new(px(cx_pos - marker_r), px(cy_pos - marker_r)),
                        size(px(marker_r * 2.0), px(marker_r * 2.0)),
                    );
                    window.paint_quad(gpui::quad(
                        marker_bounds,
                        gpui::Corners::all(px(marker_r)),
                        line_color,
                        px(1.0),
                        theme.surface_base,
                        gpui::BorderStyle::Solid,
                    ));
                }
            }
        }
    }
}
