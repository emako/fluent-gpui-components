//! Local rem-based zoom. Absolute-pixel content can use zoom_content to
//! rebuild geometry at the requested scale. A window-wide DPI change would
//! invalidate sibling hitboxes and overlays.
use gpui::{
    AnyElement, App, Bounds, Element, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Point, Window,
};

#[derive(Clone, Copy)]
pub(super) struct Pivot {
    pub viewport: [f32; 2],
    pub content: [f32; 2],
}
impl Pivot {
    pub fn new(
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        offset: Point<Pixels>,
        zoom: f32,
    ) -> Self {
        let p = position - bounds.origin;
        let viewport = [f32::from(p.x), f32::from(p.y)];
        let content = [
            (viewport[0] - f32::from(offset.x)) / zoom,
            (viewport[1] - f32::from(offset.y)) / zoom,
        ];
        Self { viewport, content }
    }
    pub fn offset(self, axis: usize, zoom: f32, max: f32) -> f32 {
        (self.content[axis] * zoom - self.viewport[axis]).clamp(0., max)
    }
}

pub(super) struct ZoomChild {
    pub rem: Pixels,
    pub child: AnyElement,
}
impl IntoElement for ZoomChild {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for ZoomChild {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<gpui::ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (
            w.with_rem_size(Some(self.rem), |w| self.child.request_layout(w, cx)),
            (),
        )
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        w.with_rem_size(Some(self.rem), |w| {
            self.child.prepaint(w, cx);
        });
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        w.with_rem_size(Some(self.rem), |w| self.child.paint(w, cx));
    }
}
