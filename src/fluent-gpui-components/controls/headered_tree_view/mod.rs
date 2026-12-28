//! Header and footer remain outside the scrollable tree viewport.
use crate::{HeaderedContentControl, TreeView, headered_content_control};
use gpui::{App, IntoElement, RenderOnce, StyleRefinement, Styled, Window};

#[derive(IntoElement)]
pub struct HeaderedTreeView(HeaderedContentControl);
/// Pass a configured TreeView to keep its selection, keyboard and expansion behavior.
pub fn headered_tree_view(header: impl IntoElement, tree: TreeView) -> HeaderedTreeView {
    HeaderedTreeView(headered_content_control(header, tree))
}
impl HeaderedTreeView {
    pub fn footer(self, footer: impl IntoElement) -> Self {
        Self(self.0.footer(footer))
    }
    pub fn spacing(self, gap: f32) -> Self {
        Self(self.0.spacing(gap))
    }
}
impl Styled for HeaderedTreeView {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}
impl RenderOnce for HeaderedTreeView {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}
