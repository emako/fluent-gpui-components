//! Absolute child coordinates in logical pixels, relative to the parent.
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    StyleRefinement, Styled, Window, div, px,
};
#[derive(IntoElement)]
pub struct Canvas {
    inner: Div,
    items: Vec<(i32, AnyElement)>,
}
pub fn canvas_panel() -> Canvas {
    Canvas {
        inner: div().relative(),
        items: vec![],
    }
}
impl Canvas {
    pub fn at(self, left: f32, top: f32, child: impl IntoElement) -> Self {
        self.at_z(left, top, 0, child)
    }
    /// Equal z-values retain insertion order. Higher children intercept
    /// pointer input over their bounds, including transparent areas.
    pub fn at_z(mut self, left: f32, top: f32, z: i32, child: impl IntoElement) -> Self {
        self.items.push((
            z,
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .occlude()
                .child(child)
                .into_any_element(),
        ));
        self
    }
}
impl Styled for Canvas {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}
impl RenderOnce for Canvas {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.items.sort_by_key(|(z, _)| *z);
        self.inner
            .children(self.items.into_iter().map(|(_, child)| child))
    }
}
