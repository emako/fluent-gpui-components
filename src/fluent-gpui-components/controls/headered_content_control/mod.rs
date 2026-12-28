//! Group a header, content and optional footer on one axis.
use crate::PanelOrientation;
use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
    div, px,
};

#[derive(IntoElement)]
pub struct HeaderedContentControl {
    panel: Div,
    header: AnyElement,
    content: AnyElement,
    footer: Option<AnyElement>,
}
pub fn headered_content_control(
    header: impl IntoElement,
    content: impl IntoElement,
) -> HeaderedContentControl {
    HeaderedContentControl {
        panel: div().flex().flex_col().gap(px(6.)),
        header: header.into_any_element(),
        content: content.into_any_element(),
        footer: None,
    }
}
impl HeaderedContentControl {
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
    pub fn spacing(mut self, gap: f32) -> Self {
        self.panel = self.panel.gap(px(gap.max(0.)));
        self
    }
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.panel = match axis {
            PanelOrientation::Horizontal => self.panel.flex_row(),
            PanelOrientation::Vertical => self.panel.flex_col(),
        };
        self
    }
}
impl Styled for HeaderedContentControl {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl RenderOnce for HeaderedContentControl {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.panel
            .child(self.header)
            .child(self.content)
            .children(self.footer)
    }
}
