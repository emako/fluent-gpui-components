//! Community Toolkit EqualPanel. Fractional tracks use the largest intrinsic
//! demand on an indefinite axis and share the available length when stretched.
use crate::PanelOrientation;
use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
    div, px,
};

#[derive(IntoElement)]
pub struct EqualPanel {
    root: Div,
    orientation: PanelOrientation,
    count: usize,
}

pub fn equal_panel() -> EqualPanel {
    EqualPanel {
        root: div().grid(),
        orientation: PanelOrientation::Horizontal,
        count: 0,
    }
}

impl EqualPanel {
    pub fn orientation(mut self, orientation: PanelOrientation) -> Self {
        self.orientation = orientation;
        self
    }
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.root = self.root.gap(px(spacing.max(0.)));
        self
    }
    /// A collapsed element takes neither a track nor a spacing interval.
    pub fn item(mut self, visible: bool, child: impl IntoElement) -> Self {
        if visible {
            self = self.child(child);
        }
        self
    }
}
impl Styled for EqualPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl ParentElement for EqualPanel {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.root
            .extend(children.into_iter().inspect(|_| self.count += 1))
    }
}
impl RenderOnce for EqualPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let n = self.count.clamp(1, u16::MAX as usize) as u16;
        match self.orientation {
            PanelOrientation::Horizontal => self.root.grid_cols(n).grid_rows(1),
            PanelOrientation::Vertical => self.root.grid_cols(1).grid_rows(n),
        }
    }
}
