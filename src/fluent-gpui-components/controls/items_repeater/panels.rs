//! The fixed-track panels share a bounded realization window with ItemsRepeater.
//! A horizontal stack scrolls horizontally. A horizontal wrap grid fills a
//! horizontal line first and scrolls vertically.
use super::*;
use crate::{PanelOrientation, ScrollViewState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelScrollingDirection {
    #[default]
    None,
    Forward,
    Backward,
}
impl ItemsRepeaterHandle {
    pub(super) fn record_direction(&self, offset: f32) {
        let prev = self.last_offset.replace(offset);
        if offset != prev {
            self.direction.set(if offset > prev {
                PanelScrollingDirection::Forward
            } else {
                PanelScrollingDirection::Backward
            })
        } else if !self.scroll.view().is_intermediate {
            self.direction.set(PanelScrollingDirection::None)
        }
    }
    pub fn scrolling_direction(&self) -> PanelScrollingDirection {
        self.direction.get()
    }
    pub fn first_cache_index(&self) -> Option<usize> {
        self.realized.borrow().keys().next().copied()
    }
    pub fn last_cache_index(&self) -> Option<usize> {
        self.realized.borrow().keys().next_back().copied()
    }
    pub fn first_visible_index(&self) -> Option<usize> {
        let view = self.scroll.view();
        self.realized
            .borrow()
            .values()
            .find(|i| intersects(view, i.bounds))
            .map(|i| i.index)
    }
    pub fn last_visible_index(&self) -> Option<usize> {
        let view = self.scroll.view();
        self.realized
            .borrow()
            .values()
            .rev()
            .find(|i| intersects(view, i.bounds))
            .map(|i| i.index)
    }
    pub fn container_from_index(&self, i: usize) -> Option<RealizedItem> {
        self.try_get_element(i)
    }
    pub fn container_from_item(&self, key: &str) -> Option<RealizedItem> {
        self.try_get_element(self.index_from_key(key)?)
    }
    pub fn index_from_container(&self, container: &RealizedItem) -> Option<usize> {
        self.index_from_key(&container.key)
    }
}
fn intersects(s: ScrollViewState, b: Bounds<Pixels>) -> bool {
    b.right() > px(s.horizontal_offset)
        && b.left() < px(s.horizontal_offset + s.viewport_width)
        && b.bottom() > px(s.vertical_offset)
        && b.top() < px(s.vertical_offset + s.viewport_height)
}

#[derive(Clone, Copy, Debug)]
pub struct ItemsStackPanel {
    orientation: PanelOrientation,
    extent: f32,
    cache: f32,
}
impl Default for ItemsStackPanel {
    fn default() -> Self {
        Self {
            orientation: PanelOrientation::Vertical,
            extent: 40.,
            cache: 4.,
        }
    }
}
impl ItemsStackPanel {
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.orientation = axis;
        self
    }
    pub fn item_extent(mut self, extent: f32) -> Self {
        self.extent = extent.max(1.);
        self
    }
    pub fn cache_length(mut self, pages: f32) -> Self {
        self.cache = pages.max(0.);
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ItemsWrapGrid {
    orientation: PanelOrientation,
    width: f32,
    height: f32,
    limit: usize,
    cache: f32,
}
impl Default for ItemsWrapGrid {
    fn default() -> Self {
        Self {
            orientation: PanelOrientation::Vertical,
            width: 96.,
            height: 96.,
            limit: 0,
            cache: 4.,
        }
    }
}
impl ItemsWrapGrid {
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.orientation = axis;
        self
    }
    pub fn item_width(mut self, v: f32) -> Self {
        self.width = v.max(1.);
        self
    }
    pub fn item_height(mut self, v: f32) -> Self {
        self.height = v.max(1.);
        self
    }
    pub fn maximum_rows_or_columns(mut self, n: usize) -> Self {
        self.limit = n;
        self
    }
    pub fn cache_length(mut self, pages: f32) -> Self {
        self.cache = pages.max(0.);
        self
    }
}
#[derive(Default, Clone, Copy, Debug)]
pub struct WrapGrid(ItemsWrapGrid);
impl WrapGrid {
    pub fn orientation(self, v: PanelOrientation) -> Self {
        Self(self.0.orientation(v))
    }
    pub fn item_width(self, v: f32) -> Self {
        Self(self.0.item_width(v))
    }
    pub fn item_height(self, v: f32) -> Self {
        Self(self.0.item_height(v))
    }
    pub fn maximum_rows_or_columns(self, v: usize) -> Self {
        Self(self.0.maximum_rows_or_columns(v))
    }
}
#[derive(Default, Clone, Copy, Debug)]
pub struct VirtualizingStackPanel {
    stack: ItemsStackPanel,
    pub are_scroll_snap_points_regular: bool,
}
impl VirtualizingStackPanel {
    pub fn orientation(mut self, v: PanelOrientation) -> Self {
        self.stack = self.stack.orientation(v);
        self
    }
    pub fn item_extent(mut self, v: f32) -> Self {
        self.stack = self.stack.item_extent(v);
        self
    }
    pub fn are_scroll_snap_points_regular(mut self, v: bool) -> Self {
        self.are_scroll_snap_points_regular = v;
        self
    }
}
#[derive(Clone, Copy, Debug)]
pub enum ItemsPanel {
    Carousel(CarouselPanel),
    Stack(ItemsStackPanel),
    Grid(ItemsWrapGrid),
    Wrap(WrapGrid),
    VirtualStack(VirtualizingStackPanel),
}
impl From<ItemsStackPanel> for ItemsPanel {
    fn from(v: ItemsStackPanel) -> Self {
        Self::Stack(v)
    }
}
impl From<ItemsWrapGrid> for ItemsPanel {
    fn from(v: ItemsWrapGrid) -> Self {
        Self::Grid(v)
    }
}
impl From<WrapGrid> for ItemsPanel {
    fn from(v: WrapGrid) -> Self {
        Self::Wrap(v)
    }
}
impl From<VirtualizingStackPanel> for ItemsPanel {
    fn from(v: VirtualizingStackPanel) -> Self {
        Self::VirtualStack(v)
    }
}
impl ItemsPanel {
    pub(super) fn regular_snap(self) -> bool {
        matches!(
            self,
            Self::Carousel(_)
                | Self::VirtualStack(VirtualizingStackPanel {
                    are_scroll_snap_points_regular: true,
                    ..
                })
        )
    }
    pub(super) fn sideways(&self) -> bool {
        match self {
            Self::Carousel(panel) => panel.horizontal,
            Self::Stack(s) | Self::VirtualStack(VirtualizingStackPanel { stack: s, .. }) => {
                s.orientation == PanelOrientation::Horizontal
            }
            Self::Grid(g) | Self::Wrap(WrapGrid(g)) => g.orientation == PanelOrientation::Vertical,
        }
    }
    pub(super) fn parameters(&self, length: f32, gap: f32) -> (f32, Option<f32>, usize, usize) {
        let (extent, cross, limit, pages) = match self {
            Self::Carousel(panel) => (panel.extent, None, 1, 2.),
            Self::Stack(s) | Self::VirtualStack(VirtualizingStackPanel { stack: s, .. }) => {
                (s.extent, None, 1, s.cache)
            }
            Self::Grid(g) | Self::Wrap(WrapGrid(g)) => {
                let limit = if g.limit == 0 { usize::MAX } else { g.limit };
                let (along, across) = if self.sideways() {
                    (g.width, g.height)
                } else {
                    (g.height, g.width)
                };
                (along, Some(across), limit, g.cache)
            }
        };
        (
            extent,
            cross,
            limit,
            (length * pages * 0.5 / (extent + gap)).ceil() as usize,
        )
    }
}

/// A snapping, one-dimensional items panel. Every item is a snap point.
#[derive(Clone, Copy, Debug)]
pub struct CarouselPanel {
    horizontal: bool,
    extent: f32,
}
impl Default for CarouselPanel {
    fn default() -> Self {
        Self {
            horizontal: false,
            extent: 40.,
        }
    }
}
impl CarouselPanel {
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.horizontal = axis == PanelOrientation::Horizontal;
        self
    }
    pub fn item_extent(mut self, value: f32) -> Self {
        self.extent = value.max(1.);
        self
    }
    pub fn can_horizontally_scroll(&self) -> bool {
        self.horizontal
    }
    pub fn can_vertically_scroll(&self) -> bool {
        !self.horizontal
    }
    pub fn scroll_owner(&self, handle: &ItemsRepeaterHandle) -> ScrollViewerHandle {
        handle.scroll_handle()
    }
    pub fn make_visible(&self, index: usize, handle: &ItemsRepeaterHandle, w: &mut Window) {
        handle.bring_into_view(index, w)
    }
    pub fn line(&self, delta: i32, handle: &ItemsRepeaterHandle, w: &mut Window) {
        let view = handle.scroll.view();
        if self.horizontal {
            handle
                .scroll
                .scroll_to_horizontal_offset(view.horizontal_offset + delta as f32 * self.extent, w)
        } else {
            handle
                .scroll
                .scroll_to_vertical_offset(view.vertical_offset + delta as f32 * self.extent, w)
        }
    }
    pub fn page(&self, delta: i32, handle: &ItemsRepeaterHandle, w: &mut Window) {
        let view = handle.scroll.view();
        let size = if self.horizontal {
            view.viewport_width
        } else {
            view.viewport_height
        };
        self.line(
            delta.saturating_mul((size / self.extent).floor().max(1.) as i32),
            handle,
            w,
        )
    }
}
impl From<CarouselPanel> for ItemsPanel {
    fn from(panel: CarouselPanel) -> Self {
        Self::Carousel(panel)
    }
}

/// Non-selecting collection with stable item keys and recycled containers.
/// The template and style selectors execute only for realized items.
#[derive(IntoElement)]
pub struct ItemsControl {
    repeater: ItemsRepeater,
    panel: ItemsPanel,
}
pub fn items_control<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    template: impl Fn(usize) -> E + 'static,
) -> ItemsControl {
    ItemsControl {
        repeater: items_repeater(id, count, template),
        panel: ItemsStackPanel::default().into(),
    }
}
impl ItemsControl {
    pub fn from_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<ItemsSourceView<T>>,
        item_template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        Self {
            repeater: ItemsRepeater::from_source(id, source, item_template),
            panel: ItemsStackPanel::default().into(),
        }
    }
    pub fn items_panel(mut self, v: impl Into<ItemsPanel>) -> Self {
        self.panel = v.into();
        self
    }
    pub fn item_key(mut self, key: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.repeater = self.repeater.item_key(key);
        self
    }
    pub fn item_container_style_selector<E: IntoElement>(
        mut self,
        style: impl Fn(usize, AnyElement) -> E + 'static,
    ) -> Self {
        let template = self.repeater.item;
        self.repeater.item = Rc::new(move |i| style(i, template(i)).into_any_element());
        self
    }
    pub fn handle(mut self, v: ItemsRepeaterHandle) -> Self {
        self.repeater = self.repeater.handle(v);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.repeater = self.repeater.height(h);
        self
    }
    pub fn gap(mut self, h: f32) -> Self {
        self.repeater = self.repeater.gap(h);
        self
    }
    pub fn on_prepare_container(
        mut self,
        f: impl Fn(RealizedItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.repeater = self.repeater.on_element_prepared(f);
        self
    }
    pub fn on_clean_up_virtualized_item(
        mut self,
        f: impl Fn(RealizedItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.repeater = self.repeater.on_element_clearing(f);
        self
    }
    pub fn on_container_index_changed(
        mut self,
        f: impl Fn(usize, RealizedItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.repeater = self.repeater.on_element_index_changed(f);
        self
    }
}
impl RenderOnce for ItemsControl {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.repeater.panel = Some(self.panel);
        self.repeater
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orientation_and_cache_are_measured_in_viewports() {
        let stack: ItemsPanel = ItemsStackPanel::default()
            .cache_length(2.)
            .item_extent(36.)
            .orientation(PanelOrientation::Horizontal)
            .into();
        assert!(stack.sideways());
        assert_eq!(stack.parameters(200., 4.), (36., None, 1, 5));
        let grid: ItemsPanel = ItemsWrapGrid::default()
            .orientation(PanelOrientation::Vertical)
            .item_width(64.)
            .item_height(48.)
            .maximum_rows_or_columns(3)
            .into();
        assert_eq!(grid.parameters(200., 0.), (64., Some(48.), 3, 7));
    }
    #[test]
    fn visible_indices_exclude_the_cache_and_edge_touches() {
        let s = ScrollViewState {
            horizontal_offset: 40.,
            vertical_offset: 20.,
            viewport_width: 64.,
            viewport_height: 100.,
            ..Default::default()
        };
        let test = |x, y| {
            intersects(
                s,
                Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(20.), px(20.))),
            )
        };
        assert!(!test(20., 20.) && !test(104., 20.) && !test(60., 120.));
        assert!(test(21., 1.) && test(103., 119.));
    }
}
