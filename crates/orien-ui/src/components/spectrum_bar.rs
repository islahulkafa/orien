use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels,
    Point, Style, Window, px, size,
};

const BANDS: usize = 32;

/// Pure GPUI 32-band spectrum bar element painted in a single quad pass.
pub struct SpectrumBar {
    id: ElementId,
    bands: [f32; BANDS],
    height: Pixels,
    color: Hsla,
}

impl SpectrumBar {
    pub fn new(id: impl Into<ElementId>, bands: [f32; BANDS], color: Hsla) -> Self {
        Self {
            id: id.into(),
            bands,
            height: px(34.0),
            color,
        }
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
        let count = BANDS as f32;
        let total_w = f32::from(bounds.size.width);
        let total_h = f32::from(bounds.size.height);
        if total_w < 16.0 || total_h < 4.0 {
            return;
        }

        let gap = 3.0_f32;
        let bar_w = ((total_w - gap * (count - 1.0)) / count).max(2.0);
        let radius = px((bar_w * 0.5).min(3.0));
        let base_y = f32::from(bounds.origin.y) + total_h;
        let start_x = f32::from(bounds.origin.x);

        for (i, &raw) in self.bands.iter().enumerate() {
            let level = raw.clamp(0.0, 1.0);
            let bar_h = (3.0 + level * (total_h - 3.0)).max(3.0);
            let x = start_x + i as f32 * (bar_w + gap);
            let y = base_y - bar_h;
            let bar_color = Hsla {
                a: self.color.a.clamp(0.0, 1.0),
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
}
