//! Virtualized regular grids and vertical lists. Only the viewport and a bounded
//! cache are built, even when the data source contains millions of items.
pub(super) mod layout;
mod panels;
use crate::controls::callbacks::UiPair;
use crate::{ScrollViewerHandle, anim_key, scroll_viewer};
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, Styled, Window, div, px,
};
pub use layout::RepeaterLayout;
pub use panels::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

/// Immutable value/index mapping. Reject duplicate keys rather than guessing
/// which row should be selected when the source is filtered or sorted.
#[derive(Debug)]
pub struct ItemsSourceView<T> {
    values: Vec<T>,
    pub(crate) index: Rc<ItemKeys>,
}

/// Shared by all presenters. Moving a source only shares its immutable index,
/// without keeping old templates or values alive.
#[derive(Debug)]
pub(crate) struct ItemKeys {
    keys: Vec<SharedString>,
    indices: HashMap<SharedString, usize>,
}
impl ItemKeys {
    pub fn new(keys: Vec<SharedString>) -> Result<Rc<Self>, SharedString> {
        let mut indices = HashMap::with_capacity(keys.len());
        for (i, k) in keys.iter().enumerate() {
            if indices.insert(k.clone(), i).is_some() {
                return Err(k.clone());
            }
        }
        Ok(Rc::new(Self { keys, indices }))
    }
    /// Rebuilding a source during Render must not invalidate variable row
    /// measurements on every frame when its keys have not moved.
    pub fn same_order(&self, other: &Self) -> bool {
        std::ptr::eq(self, other) || self.keys == other.keys
    }
    pub fn get(&self, index: usize) -> Option<&SharedString> {
        self.keys.get(index)
    }
    pub fn position(&self, key: &str) -> Option<usize> {
        self.indices.get(key).copied()
    }
    pub fn relocate(&self, old: &Self, index: usize) -> Option<usize> {
        self.position(old.get(index)?)
    }
    pub fn for_selection(&self, indices: impl IntoIterator<Item = usize>) -> Vec<SharedString> {
        indices
            .into_iter()
            .filter_map(|i| self.get(i).cloned())
            .collect()
    }
}
impl<T> ItemsSourceView<T> {
    pub fn new<K: Into<SharedString>>(
        values: impl IntoIterator<Item = T>,
        key: impl Fn(&T) -> K,
    ) -> Result<Self, SharedString> {
        let values = values.into_iter().collect::<Vec<_>>();
        let index = ItemKeys::new(values.iter().map(|v| key(v).into()).collect())?;
        Ok(Self { values, index })
    }
    pub fn selected_items(&self, model: &crate::SelectionModel) -> Vec<&T> {
        model
            .selected_indices()
            .into_iter()
            .filter_map(|i| self.get(i))
            .collect()
    }
    pub fn len(&self) -> usize {
        self.values.len()
    }
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&T> {
        self.values.get(index)
    }
    pub fn key_from_index(&self, index: usize) -> Option<&SharedString> {
        self.index.get(index)
    }
    pub fn index_from_key(&self, key: &str) -> Option<usize> {
        self.index.position(key)
    }
    pub fn item_from_key(&self, key: &str) -> Option<&T> {
        self.get(self.index_from_key(key)?)
    }
    pub fn selected_indices(&self, keys: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<usize> {
        keys.into_iter()
            .filter_map(|k| self.index_from_key(k.as_ref()))
            .collect()
    }
    pub fn labels(&self, display: impl Fn(&T) -> SharedString) -> Vec<SharedString> {
        self.values.iter().map(display).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RealizedItem {
    pub index: usize,
    pub key: SharedString,
    /// Content-space rectangle, independent of scrolling.
    pub bounds: Bounds<Pixels>,
}
#[derive(Clone, Default)]
pub struct ItemsRepeaterHandle {
    direction: Rc<Cell<PanelScrollingDirection>>,
    last_offset: Rc<Cell<f32>>,
    invalidated: Rc<Cell<bool>>,
    panel: crate::TemplateSettingsHandle<ItemsPanelRoot>,
    realized: Rc<RefCell<BTreeMap<usize, RealizedItem>>>,
    scroll: ScrollViewerHandle,
    requested: Rc<Cell<Option<usize>>>,
    columns: Rc<Cell<usize>>,
}
/// Measured viewport and logical extent of a mounted items panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemsPanelRoot {
    pub viewport: Bounds<Pixels>,
    pub columns: usize,
    pub item_count: usize,
    pub extent_height: f32,
}
/// Live lookup on the repeater's realized containers. No views are retained.
pub struct ItemContainerGenerator<'a>(&'a ItemsRepeaterHandle);
impl ItemContainerGenerator<'_> {
    pub fn try_get_element(&self, index: usize) -> Option<RealizedItem> {
        self.0.items_panel_root()?;
        self.0.try_get_element(index)
    }
    pub fn index_from_key(&self, key: &str) -> Option<usize> {
        self.0.items_panel_root()?;
        self.0.index_from_key(key)
    }
    pub fn realized_items(&self) -> Vec<RealizedItem> {
        if self.0.items_panel_root().is_some() {
            self.0.realized_items()
        } else {
            vec![]
        }
    }
}
impl ItemsRepeaterHandle {
    /// Recompute variable item sizes when data changes in place while the
    /// callback, viewport and item count stay the same.
    pub fn invalidate_layout(&self, w: &mut Window) {
        self.invalidated.set(true);
        w.refresh();
    }
    pub fn items_panel_root(&self) -> Option<ItemsPanelRoot> {
        self.panel.get()
    }
    pub fn item_container_generator(&self) -> ItemContainerGenerator<'_> {
        ItemContainerGenerator(self)
    }
    pub fn try_get_element(&self, index: usize) -> Option<RealizedItem> {
        self.realized.borrow().get(&index).cloned()
    }
    pub fn index_from_key(&self, key: &str) -> Option<usize> {
        self.realized
            .borrow()
            .values()
            .find(|it| it.key.as_ref() == key)
            .map(|it| it.index)
    }
    pub fn realized_items(&self) -> Vec<RealizedItem> {
        self.realized.borrow().values().cloned().collect()
    }
    pub fn bring_into_view(&self, index: usize, w: &mut Window) {
        self.requested.set(Some(index));
        w.refresh();
    }
    pub fn columns(&self) -> usize {
        self.columns.get().max(1)
    }
    pub fn scroll_handle(&self) -> ScrollViewerHandle {
        self.scroll.clone()
    }
}
type ItemEvent = Rc<dyn Fn(RealizedItem, &mut Window, &mut App)>;
#[derive(IntoElement)]
pub struct ItemsRepeater {
    panel: Option<ItemsPanel>,
    id: ElementId,
    count: usize,
    item: Rc<dyn Fn(usize) -> AnyElement>,
    key: Rc<dyn Fn(usize) -> SharedString>,
    layout: Option<RepeaterLayout>,
    cols: Option<usize>,
    width: Option<f32>,
    height: f32,
    row: f32,
    gap: f32,
    cache: usize,
    handle: Option<ItemsRepeaterHandle>,
    prepared: Option<ItemEvent>,
    clearing: Option<ItemEvent>,
    reindexed: Option<UiPair<usize, RealizedItem>>,
}

pub fn items_repeater<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    item: impl Fn(usize) -> E + 'static,
) -> ItemsRepeater {
    ItemsRepeater::new(id, count, item)
}
impl ItemsRepeater {
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize) -> E + 'static,
    ) -> Self {
        Self {
            panel: None,
            id: id.into(),
            count,
            item: Rc::new(move |i| item(i).into_any_element()),
            key: Rc::new(|i| i.to_string().into()),
            layout: None,
            cols: None,
            width: None,
            height: 320.,
            row: 40.,
            gap: 0.,
            cache: 2,
            handle: None,
            prepared: None,
            clearing: None,
            reindexed: None,
        }
    }
    pub fn from_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<ItemsSourceView<T>>,
        template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        let keys = source.index.clone();
        Self::new(id, source.len(), move |idx| template(&source.values[idx]))
            .item_key(move |idx| keys.keys[idx].clone())
    }
    pub fn item_key(mut self, key: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.key = Rc::new(key);
        self
    }
    /// Clone the same layout across frames to reuse its geometry index.
    /// Supply a new layout when item measurements change.
    pub fn layout(mut self, layout: impl Into<RepeaterLayout>) -> Self {
        self.layout = Some(layout.into());
        self
    }
    pub fn item_size(mut self, w: f32, h: f32) -> Self {
        self.width = Some(w.max(1.));
        self.row = h.max(1.);
        self
    }
    pub fn item_height(mut self, h: f32) -> Self {
        self.row = h.max(1.);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h.max(1.);
        self
    }
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.);
        self
    }
    pub fn cache_rows(mut self, count: usize) -> Self {
        self.cache = count;
        self
    }
    pub fn columns(mut self, count: usize) -> Self {
        self.cols = (count > 0).then_some(count);
        self
    }
    pub fn handle(mut self, handle: ItemsRepeaterHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn on_element_prepared(
        mut self,
        f: impl Fn(RealizedItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.prepared = Some(Rc::new(f));
        self
    }
    pub fn on_element_clearing(
        mut self,
        f: impl Fn(RealizedItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clearing = Some(Rc::new(f));
        self
    }
    pub fn on_element_index_changed(
        mut self,
        f: impl Fn(usize, RealizedItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reindexed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for ItemsRepeater {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("repeater", id), cx, |_, _| ItemsRepeaterHandle::default())
                .read(cx)
                .clone()
        });
        let scroll = crate::FluentAnimator::scroll_handle(id, cx);
        let width = f32::from(scroll.bounds().size.width);
        let sideways = self.panel.as_ref().map_or_else(
            || self.layout.as_ref().is_some_and(RepeaterLayout::sideways),
            ItemsPanel::sideways,
        );
        let viewport_len = if sideways { width } else { self.height };
        let cross = if sideways { self.height } else { width }.max(1.);
        let (row, cell, limit, cache) = self
            .panel
            .as_ref()
            .map_or((self.row, self.width, usize::MAX, self.cache), |panel| {
                panel.parameters(viewport_len, self.gap)
            });
        let pitch = row + self.gap;
        let offset = move |p: gpui::Point<Pixels>| -f32::from(if sideways { p.x } else { p.y });
        let index = self.layout.as_ref().map(|layout| {
            let cache = w.use_keyed_state(("layout-index", id), cx, |_, _| {
                RefCell::new(None::<Rc<layout::Index>>)
            });
            let mut entry = cache.read(cx).borrow_mut();
            if !handle.invalidated.replace(false)
                && let Some(idx) = entry
                    .as_ref()
                    .filter(|idx| idx.matches(layout, cross, self.count))
            {
                return idx.clone();
            }
            let idx = Rc::new(layout.measure(cross, self.count));
            *entry = Some(idx.clone());
            idx
        });
        let cols = index
            .as_ref()
            .map(|idx| idx.columns)
            .or(self.cols)
            .unwrap_or_else(|| {
                cell.map_or(1, |item| {
                    (((cross + self.gap) / (item + self.gap)).floor().max(1.) as usize).min(limit)
                })
            });
        handle.columns.set(cols);
        let extent = index.as_ref().map_or_else(
            || (self.count.div_ceil(cols) as f32 * pitch - self.gap).max(0.),
            |idx| idx.extent(),
        );
        let mut y = offset(scroll.offset()).clamp(0., (extent - viewport_len).max(0.));
        if let Some(i) = handle.requested.get().filter(|i| *i < self.count)
            && (width > 0.
                || (!sideways && index.is_none() && (self.cols.is_some() || cell.is_none())))
        {
            let (start, end) = if let Some(idx) = &index {
                idx.span(idx.rects[i])
            } else {
                let start = (i / cols) as f32 * pitch;
                (start, start + row)
            };
            y = y.clamp((end - viewport_len).max(0.).min(start), start);
            handle
                .scroll
                .change_view(sideways.then_some(y), (!sideways).then_some(y), None, w);
            handle.requested.set(None);
        }
        if self.panel.is_some() {
            handle.record_direction(y)
        }
        let mut body = div().relative().flex_shrink_0();
        body = if sideways {
            body.w(px(extent)).h(px(self.height))
        } else {
            body.w_full().h(px(extent))
        };
        let mut next = BTreeMap::new();
        let visible: Box<dyn Iterator<Item = (usize, Bounds<Pixels>)> + '_> =
            if let Some(idx) = &index {
                let pad = cache as f32 * pitch;
                Box::new(idx.visible(y - pad, y + viewport_len + pad))
            } else {
                let first = ((y / pitch).floor() as usize)
                    .saturating_sub(cache)
                    .saturating_mul(cols);
                let end = (((y + viewport_len) / pitch).ceil() as usize)
                    .saturating_add(cache)
                    .saturating_mul(cols)
                    .min(self.count);
                let cell_width =
                    cell.unwrap_or(((cross - self.gap * (cols - 1) as f32) / cols as f32).max(1.));
                Box::new((first..end).map(move |i| {
                    let x = (i % cols) as f32 * (cell_width + self.gap);
                    let y = (i / cols) as f32 * pitch;
                    let (left, top, w, h) = if sideways {
                        (y, x, row, cell_width)
                    } else {
                        (x, y, cell_width, row)
                    };
                    (
                        i,
                        Bounds::new(gpui::point(px(left), px(top)), gpui::size(px(w), px(h))),
                    )
                }))
            };
        for (i, bounds) in visible {
            let key = (self.key)(i);
            next.insert(
                i,
                RealizedItem {
                    index: i,
                    key: key.clone(),
                    bounds,
                },
            );
            body = body.child(
                div()
                    .id(ElementId::Name(format!("{id}-item-{key}").into()))
                    .absolute()
                    .left(bounds.left())
                    .top(bounds.top())
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .child((self.item)(i)),
            );
        }
        let old = handle.realized.replace(next);
        if self.prepared.is_some() || self.clearing.is_some() || self.reindexed.is_some() {
            let mut by_key: HashMap<_, _> = old.into_values().map(|i| (i.key.clone(), i)).collect();
            let mut entering = vec![];
            let mut moved = vec![];
            for item in handle.realized.borrow().values() {
                if let Some(old) = by_key.remove(&item.key) {
                    if old.index != item.index {
                        moved.push((old.index, item.clone()));
                    }
                } else {
                    entering.push(item.clone())
                }
            }
            if !by_key.is_empty() || !entering.is_empty() || !moved.is_empty() {
                w.defer(cx, move |w, cx| {
                    if let Some(f) = self.clearing {
                        for item in by_key.into_values() {
                            f(item, w, cx)
                        }
                    }
                    if let Some(f) = self.reindexed {
                        for (i, item) in moved {
                            f(i, item, w, cx)
                        }
                    }
                    if let Some(f) = self.prepared {
                        for item in entering {
                            f(item, w, cx)
                        }
                    }
                });
            }
        }
        let measure = scroll.clone();
        let expected_width = width;
        let expected_y = y;
        let panel = handle.panel.bind(id, w);
        let mut viewer = scroll_viewer(self.id)
            .vertical(!sideways)
            .horizontal(sideways)
            .scroll_handle(scroll)
            .handle(handle.scroll)
            .h(self.height);
        if self.panel.is_some_and(|panel| panel.regular_snap()) {
            viewer = viewer.regular_snap(sideways, pitch);
        }
        div()
            .w_full()
            .h(px(self.height))
            .on_children_prepainted(move |_, w, _| {
                let viewport = measure.bounds();
                panel.set(ItemsPanelRoot {
                    viewport,
                    columns: cols,
                    item_count: self.count,
                    extent_height: if sideways { self.height } else { extent },
                });
                let actual = f32::from(viewport.size.width);
                if (expected_width - actual).abs() > 0.5
                    || (expected_y - offset(measure.offset())).abs() > 0.5
                {
                    w.request_animation_frame();
                }
            })
            .child(viewer.child(body))
    }
}
