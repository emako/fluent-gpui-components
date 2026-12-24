//! Virtualized regular grids and vertical lists. Only the viewport and a bounded
//! cache are built, even when the data source contains millions of items.
use crate::controls::callbacks::UiPair;
use crate::{ScrollViewerHandle, anim_key, scroll_viewer};
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, Styled, Window, div, px,
};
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
    id: ElementId,
    count: usize,
    item: Rc<dyn Fn(usize) -> AnyElement>,
    key: Rc<dyn Fn(usize) -> SharedString>,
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
            id: id.into(),
            count,
            item: Rc::new(move |i| item(i).into_any_element()),
            key: Rc::new(|i| i.to_string().into()),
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
        let pitch = self.row + self.gap;
        let width = f32::from(scroll.bounds().size.width);
        let cols = self.cols.unwrap_or_else(|| {
            self.width.map_or(1, |item| {
                ((width + self.gap) / (item + self.gap)).floor().max(1.) as usize
            })
        });
        handle.columns.set(cols);
        let row_count = self.count.div_ceil(cols);
        let extent = (row_count as f32 * pitch - self.gap).max(0.);
        let mut y = (-f32::from(scroll.offset().y)).clamp(0., (extent - self.height).max(0.));
        if let Some(index) = handle.requested.get().filter(|i| *i < self.count)
            && (width > 0. || self.cols.is_some() || self.width.is_none())
        {
            let start = (index / cols) as f32 * pitch;
            y = y.clamp((start + self.row - self.height).max(0.).min(start), start);
            handle.scroll.change_view(None, Some(y), None, w);
            handle.requested.set(None);
        }
        let first = ((y / pitch).floor() as usize)
            .saturating_sub(self.cache)
            .saturating_mul(cols);
        let end = (((y + self.height) / pitch).ceil() as usize)
            .saturating_add(self.cache)
            .saturating_mul(cols)
            .min(self.count);
        let cell_width = self
            .width
            .unwrap_or(((width - self.gap * (cols - 1) as f32) / cols as f32).max(1.));
        let mut body = div().relative().w_full().h(px(extent)).flex_shrink_0();
        let mut next = BTreeMap::new();
        for i in first..end {
            let x = (i % cols) as f32 * (cell_width + self.gap);
            let y = (i / cols) as f32 * pitch;
            let key = (self.key)(i);
            next.insert(
                i,
                RealizedItem {
                    index: i,
                    key: key.clone(),
                    bounds: Bounds::new(
                        gpui::point(px(x), px(y)),
                        gpui::size(px(cell_width), px(self.row)),
                    ),
                },
            );
            body = body.child(
                div()
                    .id(ElementId::Name(format!("{id}-item-{key}").into()))
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(cell_width))
                    .h(px(self.row))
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
        div()
            .w_full()
            .h(px(self.height))
            .on_children_prepainted(move |_, w, _| {
                let viewport = measure.bounds();
                panel.set(ItemsPanelRoot {
                    viewport,
                    columns: cols,
                    item_count: self.count,
                    extent_height: extent,
                });
                let actual = f32::from(viewport.size.width);
                if (expected_width - actual).abs() > 0.5
                    || (expected_y + f32::from(measure.offset().y)).abs() > 0.5
                {
                    w.request_animation_frame();
                }
            })
            .child(
                scroll_viewer(self.id)
                    .scroll_handle(scroll)
                    .handle(handle.scroll)
                    .h(self.height)
                    .child(body),
            )
    }
}
