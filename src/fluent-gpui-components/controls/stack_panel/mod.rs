//! A vertical or horizontal sequence. Children keep their natural extent.
pub use gpui::Orientation as PanelOrientation;
use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
    div, px,
};
#[derive(IntoElement)]
pub struct StackPanel(Div);
pub fn stack_panel() -> StackPanel {
    StackPanel(div().flex().flex_col())
}
impl StackPanel {
    pub fn orientation(mut self, direction: PanelOrientation) -> Self {
        self.0 = match direction {
            PanelOrientation::Horizontal => self.0.flex_row(),
            PanelOrientation::Vertical => self.0.flex_col(),
        };
        self
    }
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.0 = self.0.gap(px(spacing.max(0.)));
        self
    }
}
impl Styled for StackPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}
impl ParentElement for StackPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.0.extend(
            elements
                .into_iter()
                .map(|e| div().flex_shrink_0().child(e).into_any_element()),
        )
    }
}
impl RenderOnce for StackPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}
