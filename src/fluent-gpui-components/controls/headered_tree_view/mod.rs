//! A TreeView with a header and optional footer. Use viewport_height()
//! for the Toolkit's single scrollable presenter. Without it the tree's
//! existing height describes the rows alone, with fixed outer captions.
use crate::{TreeView, headered_content_control};
use gpui::{
    AnyElement, App, IntoElement, ParentElement, Refineable, RenderOnce, StyleRefinement, Styled,
    Window, div, px,
};

#[derive(IntoElement)]
pub struct HeaderedTreeView {
    tree: TreeView,
    header: AnyElement,
    footer: Option<AnyElement>,
    spacing: f32,
    viewport: Option<f32>,
    header_height: Option<f32>,
    footer_height: Option<f32>,
    style: StyleRefinement,
}
pub fn headered_tree_view(header: impl IntoElement, tree: TreeView) -> HeaderedTreeView {
    HeaderedTreeView {
        tree,
        header: header.into_any_element(),
        footer: None,
        spacing: 0.,
        viewport: None,
        header_height: None,
        footer_height: None,
        style: Default::default(),
    }
}
impl HeaderedTreeView {
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = header.into_any_element();
        self
    }
    pub fn tree(mut self, tree: TreeView) -> Self {
        self.tree = tree;
        self
    }
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
    pub fn spacing(mut self, gap: f32) -> Self {
        self.spacing = gap.max(0.);
        self
    }
    /// Total height including captions. The footer sits at the bottom if
    /// the rows occupy less than the viewport, and scrolls with long lists.
    pub fn viewport_height(mut self, value: f32) -> Self {
        self.viewport = Some(value.max(1.));
        self
    }
    pub fn header_height(mut self, height: f32) -> Self {
        self.header_height = Some(height.max(0.));
        self
    }
    pub fn footer_height(mut self, height: f32) -> Self {
        self.footer_height = Some(height.max(0.));
        self
    }
}
impl Styled for HeaderedTreeView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl RenderOnce for HeaderedTreeView {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let tree = self.tree.with_header_metrics();
        if let Some(height) = self.viewport {
            let line = (18.62 * w.scale_factor()).ceil() / w.scale_factor();
            let head = self.header_height.unwrap_or(line) + self.spacing;
            let foot = self.footer_height.unwrap_or(line);
            let footer = self.footer.map(|el| {
                (
                    foot + self.spacing,
                    div().pt(px(self.spacing)).child(el).into_any_element(),
                )
            });
            let mut panel = div().w_full().text_size(px(14.)).line_height(px(line));
            panel.style().refine(&self.style);
            panel
                .child(tree.height(height).captions((head, self.header), footer))
                .into_any_element()
        } else {
            let mut panel = headered_content_control(self.header, tree).spacing(self.spacing);
            panel.style().refine(&self.style);
            if let Some(footer) = self.footer {
                panel = panel.footer(footer);
            }
            panel.into_any_element()
        }
    }
}
