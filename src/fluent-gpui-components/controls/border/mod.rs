//! A single child with independent padding, brush and corner settings.
use gpui::{
    App, Div, Hsla, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window, div,
    px,
};
#[derive(IntoElement)]
pub struct Border(Div);
pub fn border(child: impl IntoElement) -> Border {
    Border::new(child)
}
impl Border {
    pub fn new(child: impl IntoElement) -> Self {
        Self(div().child(child))
    }
    pub fn background(mut self, fill: impl Into<Hsla>) -> Self {
        self.0 = self.0.bg(fill.into());
        self
    }
    pub fn border_brush(mut self, stroke: impl Into<Hsla>) -> Self {
        self.0 = self.0.border_color(stroke.into());
        self
    }
    pub fn border_thickness(mut self, width: f32) -> Self {
        self.0 = self.0.border(px(width.max(0.)));
        self
    }
    pub fn padding(mut self, value: f32) -> Self {
        self.0 = self.0.p(px(value.max(0.)));
        self
    }
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.0 = self.0.rounded(px(radius.max(0.)));
        self
    }
}
impl Styled for Border {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}
impl RenderOnce for Border {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}
