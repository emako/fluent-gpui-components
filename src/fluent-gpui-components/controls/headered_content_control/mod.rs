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
    show_header: bool,
    content: AnyElement,
    footer: Option<AnyElement>,
}
pub fn headered_content_control(
    header: impl IntoElement,
    content: impl IntoElement,
) -> HeaderedContentControl {
    HeaderedContentControl {
        panel: div()
            .flex()
            .flex_col()
            .text_size(px(14.))
            .font_features(crate::typography::winui_text_features()),
        header: header.into_any_element(),
        show_header: true,
        content: content.into_any_element(),
        footer: None,
    }
}
impl HeaderedContentControl {
    /// Replace the header without rebuilding the content. Any element can serve as a template.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = header.into_any_element();
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = content.into_any_element();
        self
    }
    pub fn header_visible(mut self, visible: bool) -> Self {
        self.show_header = visible;
        self
    }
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
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let line = (18.62 * w.scale_factor()).ceil() / w.scale_factor();
        self.panel
            .line_height(px(line))
            .children(self.show_header.then_some(self.header))
            .child(self.content)
            .children(self.footer)
    }
}
