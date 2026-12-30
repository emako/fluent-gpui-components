//! Programmatic control over a ScrollViewer's unadorned content viewport.
use super::*;

#[derive(IntoElement)]
pub struct ScrollContentPresenter {
    viewer: ScrollViewer,
    owner: ScrollViewerHandle,
}
pub fn scroll_content_presenter(
    id: impl Into<ElementId>,
    owner: ScrollViewerHandle,
) -> ScrollContentPresenter {
    ScrollContentPresenter {
        owner,
        viewer: scroll_viewer(id)
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Hidden)
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden),
    }
}
impl ScrollContentPresenter {
    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.viewer = self.viewer.child(el);
        self
    }
    pub fn scroll_owner(&self) -> ScrollViewerHandle {
        self.owner.clone()
    }
    pub fn can_horizontally_scroll(mut self, v: bool) -> Self {
        self.viewer = self.viewer.horizontal(v);
        self
    }
    pub fn can_vertically_scroll(mut self, v: bool) -> Self {
        self.viewer = self.viewer.vertical(v);
        self
    }
    pub fn can_content_render_outside_bounds(mut self, v: bool) -> Self {
        self.viewer = self.viewer.can_content_render_outside_bounds(v);
        self
    }
    pub fn sizes_content_to_templated_parent(mut self, v: bool) -> Self {
        self.viewer.fill = v;
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.viewer = self.viewer.h(h);
        self
    }
    pub fn view(&self) -> ScrollViewState {
        self.owner.view()
    }
}
impl RenderOnce for ScrollContentPresenter {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.viewer.handle(self.owner)
    }
}
fn reveal(start: f32, length: f32, current: f32, viewport: f32) -> f32 {
    if start < current && start + length > current + viewport {
        return current;
    }
    if start < current {
        return start;
    }
    if start + length > current + viewport {
        return (start + length - viewport).min(start);
    }
    current
}
impl ScrollViewerHandle {
    /// Bring a rectangle in content coordinates into view, moving only
    /// the axes where it is clipped. Returns the visible content rectangle.
    pub fn make_visible(
        &self,
        rect: gpui::Bounds<gpui::Pixels>,
        w: &mut Window,
    ) -> gpui::Bounds<gpui::Pixels> {
        let v = self.view();
        let x = reveal(
            rect.left().into(),
            rect.size.width.into(),
            v.horizontal_offset,
            v.viewport_width,
        )
        .clamp(0., v.scrollable_width());
        let y = reveal(
            rect.top().into(),
            rect.size.height.into(),
            v.vertical_offset,
            v.viewport_height,
        )
        .clamp(0., v.scrollable_height());
        self.scroll_to(x, y, w);
        let viewport = gpui::Bounds::new(
            gpui::point(px(x), px(y)),
            gpui::size(px(v.viewport_width), px(v.viewport_height)),
        );
        rect.intersect(&viewport)
    }
    fn scroll_by_units(&self, x: f32, y: f32, w: &mut Window) {
        let v = self.view();
        self.change_view(
            (x != 0.).then_some(v.horizontal_offset + x),
            (y != 0.).then_some(v.vertical_offset + y),
            None,
            w,
        )
    }
    pub fn line_up(&self, w: &mut Window) {
        self.scroll_by_units(0., -16., w)
    }
    pub fn line_down(&self, w: &mut Window) {
        self.scroll_by_units(0., 16., w)
    }
    pub fn line_left(&self, w: &mut Window) {
        self.scroll_by_units(-16., 0., w)
    }
    pub fn line_right(&self, w: &mut Window) {
        self.scroll_by_units(16., 0., w)
    }
    pub fn page_up(&self, w: &mut Window) {
        self.scroll_by_units(0., -self.view().viewport_height, w)
    }
    pub fn page_down(&self, w: &mut Window) {
        self.scroll_by_units(0., self.view().viewport_height, w)
    }
    pub fn page_left(&self, w: &mut Window) {
        self.scroll_by_units(-self.view().viewport_width, 0., w)
    }
    pub fn page_right(&self, w: &mut Window) {
        self.scroll_by_units(self.view().viewport_width, 0., w)
    }
    pub fn mouse_wheel_up(&self, w: &mut Window) {
        self.scroll_by_units(0., -48., w)
    }
    pub fn mouse_wheel_down(&self, w: &mut Window) {
        self.scroll_by_units(0., 48., w)
    }
    pub fn mouse_wheel_left(&self, w: &mut Window) {
        self.scroll_by_units(-48., 0., w)
    }
    pub fn mouse_wheel_right(&self, w: &mut Window) {
        self.scroll_by_units(48., 0., w)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn make_visible_moves_only_clipped_axes() {
        assert_eq!(reveal(20., 45., 15., 60.), 15.);
        assert_eq!(reveal(72., 32., 15., 60.), 44.);
        assert_eq!(reveal(2., 60., 15., 60.), 2.);
        assert_eq!(reveal(2., 120., 15., 60.), 15.);
    }
}
