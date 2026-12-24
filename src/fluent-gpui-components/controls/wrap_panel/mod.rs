//! Wrapping sequence with optional uniform slots and separate axis spacing.
use crate::PanelOrientation;
use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
    div, px,
};
#[derive(IntoElement)]
pub struct WrapPanel {
    panel: Div,
    children: Vec<AnyElement>,
    width: Option<f32>,
    height: Option<f32>,
}
pub fn wrap_panel() -> WrapPanel {
    WrapPanel {
        panel: div().flex().flex_row().flex_wrap(),
        children: vec![],
        width: None,
        height: None,
    }
}
impl WrapPanel {
    pub fn orientation(mut self, direction: PanelOrientation) -> Self {
        self.panel = match direction {
            PanelOrientation::Horizontal => self.panel.flex_row(),
            PanelOrientation::Vertical => self.panel.flex_col(),
        };
        self
    }
    pub fn item_width(mut self, width: f32) -> Self {
        self.width = Some(width.max(0.));
        self
    }
    pub fn item_height(mut self, height: f32) -> Self {
        self.height = Some(height.max(0.));
        self
    }
    pub fn spacing(self, gap: f32) -> Self {
        self.horizontal_spacing(gap).vertical_spacing(gap)
    }
    pub fn horizontal_spacing(mut self, gap: f32) -> Self {
        self.panel = self.panel.gap_x(px(gap.max(0.)));
        self
    }
    pub fn vertical_spacing(mut self, gap: f32) -> Self {
        self.panel = self.panel.gap_y(px(gap.max(0.)));
        self
    }
}
impl Styled for WrapPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl ParentElement for WrapPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}
impl RenderOnce for WrapPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.panel.children(self.children.into_iter().map(|child| {
            let mut cell = div().flex_shrink_0();
            if let Some(w) = self.width {
                cell = cell.w(px(w))
            }
            if let Some(h) = self.height {
                cell = cell.h(px(h))
            }
            cell.child(child)
        }))
    }
}
