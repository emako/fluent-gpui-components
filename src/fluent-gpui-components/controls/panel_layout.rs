//! Shared post-layout placement for Grid and RelativePanel. The child
//! elements are measured and painted in place, once per parent frame.
use gpui::{
    AnyElement, App, Bounds, Element, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Size, Style, Window, relative, size,
};

pub(super) trait Arrange: 'static {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>>;
}
pub(super) struct PanelBody<T: Arrange> {
    pub algorithm: T,
    pub children: Vec<AnyElement>,
}
impl<T: Arrange> IntoElement for PanelBody<T> {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl<T: Arrange> Element for PanelBody<T> {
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
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(relative(1.).into(), relative(1.).into()),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self
            .algorithm
            .arrange(bounds.size, &mut self.children, window, cx);
        debug_assert_eq!(layout.len(), self.children.len());
        for (child, slot) in self.children.iter_mut().zip(layout) {
            child.prepaint_as_root(bounds.origin + slot.origin, slot.size.into(), window, cx);
        }
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for child in &mut self.children {
            child.paint(window, cx)
        }
    }
}
