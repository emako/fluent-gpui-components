//! Per-view selection requests and realized container notifications. Only
//! currently realized rows have a rectangle or a connected animation source.
use super::{ListItemState, SelectionModel};
use crate::{
    ConnectedFlightSample, ConnectedKind, ConnectedRect, FluentAnimator, SwipeItems, anim_key,
};
use gpui::{
    AnyElement, App, Bounds, ElementId, IntoElement, Pixels, SharedString, StyleRefinement, Window,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ops::Range,
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ListViewContainer {
    pub index: usize,
    pub key: SharedString,
    pub group: Option<usize>,
    /// Window-relative bounds measured during prepaint.
    pub bounds: Bounds<Pixels>,
    pub selected: bool,
    pub placeholder: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerContentChanging {
    pub container: ListViewContainer,
    pub in_recycle_queue: bool,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum IncrementalLoadingTrigger {
    None,
    #[default]
    Edge,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ListViewReorderMode {
    #[default]
    Disabled,
    Enabled,
}

#[derive(Clone, Default)]
pub struct CurrentItem(Rc<RefCell<Option<SharedString>>>);
impl CurrentItem {
    pub fn from_key(key: impl Into<SharedString>) -> Self {
        Self(Rc::new(RefCell::new(Some(key.into()))))
    }
    pub fn key(&self) -> Option<SharedString> {
        self.0.borrow().clone()
    }
    pub fn move_to(&self, key: Option<SharedString>, w: &mut Window) {
        if *self.0.borrow() != key {
            self.0.replace(key);
            w.refresh();
        }
    }
}
#[derive(Clone, Copy)]
pub struct PreparedListAnimation {
    id: u64,
    from: ConnectedRect,
}
fn rect(bounds: Bounds<Pixels>) -> ConnectedRect {
    ConnectedRect {
        x: bounds.left().into(),
        y: bounds.top().into(),
        w: bounds.size.width.into(),
        h: bounds.size.height.into(),
    }
}
impl PreparedListAnimation {
    /// Sample this on each frame while drawing the host's moving visual.
    pub fn try_start_connected_animation(
        &self,
        to: Bounds<Pixels>,
        kind: ConnectedKind,
        w: &Window,
        cx: &mut App,
    ) -> Option<ConnectedFlightSample> {
        if to.size.width <= gpui::px(0.) || to.size.height <= gpui::px(0.) {
            return None;
        }
        Some(FluentAnimator::step_connected(
            self.id,
            true,
            kind,
            self.from,
            rect(to),
            w,
            cx,
        ))
    }
}
#[derive(Clone, Default)]
pub struct ListViewHandle {
    rows: Rc<RefCell<BTreeMap<usize, ListViewContainer>>>,
    selection: Rc<RefCell<SelectionModel>>,
    edit: Rc<RefCell<Option<SelectionModel>>>,
    scroll: Rc<Cell<Option<usize>>>,
    drag: Rc<Cell<Option<usize>>>,
    mount: Rc<RefCell<std::rc::Weak<()>>>,
}
impl ListViewHandle {
    pub(in crate::controls) fn bind(&self, key: u64, w: &mut Window) {
        let token = w.with_global_id(("list-containers", key).into(), |id, w| {
            w.with_element_state(id, |old: Option<Rc<()>>, _| {
                let signal = old.unwrap_or_default();
                (Rc::downgrade(&signal), signal)
            })
        });
        let last = self.mount.replace(token);
        if !last.ptr_eq(&self.mount.borrow()) {
            self.rows.borrow_mut().clear();
            self.drag.set(None);
        }
    }
    fn mounted(&self) -> bool {
        self.mount.borrow().strong_count() != 0
    }
    pub fn container_from_index(&self, index: usize) -> Option<ListViewContainer> {
        if !self.mounted() {
            return None;
        }
        self.rows.borrow().get(&index).cloned()
    }
    pub fn group_header_container_from_item_container(&self, index: usize) -> Option<usize> {
        self.container_from_index(index)?.group
    }
    pub fn realized_items(&self) -> Vec<ListViewContainer> {
        if !self.mounted() {
            return vec![];
        }
        self.rows.borrow().values().cloned().collect()
    }
    pub fn selection(&self) -> SelectionModel {
        self.selection.borrow().clone()
    }
    pub fn selected_ranges(&self) -> Vec<Range<usize>> {
        self.selection.borrow().selected_ranges()
    }
    pub fn is_drag_source(&self, index: usize) -> bool {
        self.mounted() && self.drag.get() == Some(index)
    }
    pub fn scroll_into_view(&self, index: usize, w: &mut Window) {
        self.scroll.set(Some(index));
        w.refresh();
    }
    fn update(&self, op: impl FnOnce(&mut SelectionModel), w: &mut Window) {
        let mut model = self.edit.take().unwrap_or_else(|| self.selection());
        op(&mut model);
        self.edit.replace(Some(model));
        w.refresh()
    }
    pub fn select_range(&self, range: Range<usize>, w: &mut Window) {
        self.update(|m| m.select_range(range), w)
    }
    pub fn deselect_range(&self, range: Range<usize>, w: &mut Window) {
        self.update(|m| m.deselect_range(range), w)
    }
    pub fn select_all(&self, w: &mut Window) {
        self.update(SelectionModel::select_all, w)
    }
    pub fn deselect_all(&self, w: &mut Window) {
        self.update(SelectionModel::deselect_all, w)
    }
    pub fn prepare_connected_animation(
        &self,
        name: impl Into<ElementId>,
        index: usize,
        w: &Window,
        cx: &mut App,
    ) -> Option<PreparedListAnimation> {
        let item = self.container_from_index(index)?;
        if item.placeholder || item.bounds.size.height <= gpui::px(0.) {
            return None;
        }
        let from = rect(item.bounds);
        let id = anim_key(&name.into());
        FluentAnimator::step_connected(id, false, ConnectedKind::Direct, from, from, w, cx);
        Some(PreparedListAnimation { id, from })
    }
    pub(in crate::controls) fn pending(&self) -> Option<SelectionModel> {
        self.edit.take()
    }
    pub(in crate::controls) fn pending_scroll(&self) -> Option<usize> {
        self.scroll.get()
    }
    pub(in crate::controls) fn take_scroll(&self) -> Option<usize> {
        self.scroll.take()
    }
    pub(in crate::controls) fn sync(&self, model: &SelectionModel, drag: Option<usize>) {
        self.selection.replace(model.clone());
        self.drag.set(drag)
    }
    fn prepared(&self, index: usize, key: &str) -> bool {
        self.rows
            .borrow()
            .get(&index)
            .is_some_and(|row| row.key.as_ref() == key && !row.placeholder)
    }
    fn measured(
        &self,
        rows: Vec<ListViewContainer>,
        cb: Option<ContainerEvent>,
        w: &mut Window,
        cx: &mut App,
    ) {
        let next = rows
            .into_iter()
            .map(|row| (row.index, row))
            .collect::<BTreeMap<_, _>>();
        let old = self.rows.replace(next);
        let Some(cb) = cb else {
            return;
        };
        let next = self.rows.borrow();
        let mut changes = vec![];
        for (i, item) in &old {
            if next.get(i).is_none_or(|row| row.key != item.key) {
                changes.push(ContainerContentChanging {
                    container: item.clone(),
                    in_recycle_queue: true,
                });
            }
        }
        for (i, item) in next.iter() {
            if old.get(i).is_none_or(|old| {
                old.key != item.key
                    || old.selected != item.selected
                    || old.placeholder != item.placeholder
            }) {
                changes.push(ContainerContentChanging {
                    container: item.clone(),
                    in_recycle_queue: false,
                });
            }
        }
        if !changes.is_empty() {
            w.defer(cx, move |w, cx| {
                for change in changes {
                    cb(change, w, cx);
                }
            });
        }
    }
}

pub(in crate::controls) type ContainerEvent =
    Rc<dyn Fn(ContainerContentChanging, &mut Window, &mut App)>;
type ContainerStyle = Rc<dyn Fn(usize, ListItemState) -> StyleRefinement>;
type Choose = Rc<dyn Fn(usize, ListItemState, AnyElement) -> AnyElement>;
type Swipe = Rc<dyn Fn(usize) -> SwipeItems>;
#[derive(Default)]
pub(in crate::controls) struct Presenter {
    pub transitions: [Option<crate::ContentTransition>; 3],
    pub handle: Option<ListViewHandle>,
    pub name: Option<SharedString>,
    pub item_name: Option<Rc<dyn Fn(usize) -> SharedString>>,
    pub cursor: Option<CurrentItem>,
    pub change: Option<ContainerEvent>,
    pub style: Option<ContainerStyle>,
    pub choose: Option<Choose>,
    pub budget: Option<Duration>,
    pub placeholder: Option<Rc<dyn Fn(usize) -> AnyElement>>,
    pub swipe: Option<Swipe>,
    pub swipe_enabled: Option<bool>,
    pub trigger: IncrementalLoadingTrigger,
    pub fetch: Option<usize>,
}
impl super::ListView {
    pub fn accessible_name(mut self, name: impl Into<gpui::SharedString>) -> Self {
        self.presenter.name = Some(name.into());
        self
    }
    pub fn item_accessible_name(
        mut self,
        label: impl Fn(usize) -> gpui::SharedString + 'static,
    ) -> Self {
        self.presenter.item_name = Some(Rc::new(label));
        self
    }

    pub fn item_container_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.presenter.transitions[0] = Some(transition);
        self
    }
    pub fn header_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.presenter.transitions[1] = Some(transition);
        self
    }
    pub fn footer_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.presenter.transitions[2] = Some(transition);
        self
    }
    pub fn handle(mut self, handle: ListViewHandle) -> Self {
        self.presenter.handle = Some(handle);
        self
    }
    /// Share an item key with other selectors bound to the same source.
    pub fn synchronize_current_item(mut self, current: CurrentItem) -> Self {
        self.presenter.cursor = Some(current);
        self
    }
    pub fn on_container_content_changing(
        mut self,
        f: impl Fn(ContainerContentChanging, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.presenter.change = Some(Rc::new(f));
        self
    }
    pub fn item_container_style(self, style: StyleRefinement) -> Self {
        self.item_container_style_selector(move |_, _| style.clone())
    }
    pub fn item_container_style_selector(
        mut self,
        f: impl Fn(usize, ListItemState) -> StyleRefinement + 'static,
    ) -> Self {
        self.presenter.style = Some(Rc::new(f));
        self
    }
    pub fn choosing_item_container<E: IntoElement>(
        mut self,
        f: impl Fn(usize, ListItemState, AnyElement) -> E + 'static,
    ) -> Self {
        self.presenter.choose = Some(Rc::new(move |i, s, c| f(i, s, c).into_any_element()));
        self
    }
    pub fn choosing_group_header_container<E: IntoElement>(
        mut self,
        f: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.render_header = Some(Rc::new(move |i| f(i).into_any_element()));
        self
    }
    pub fn set_desired_container_update_duration(mut self, budget: Duration) -> Self {
        self.presenter.budget = Some(budget);
        self
    }
    pub fn scrolling_placeholder<E: IntoElement>(
        mut self,
        f: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.presenter.placeholder = Some(Rc::new(move |i| f(i).into_any_element()));
        self
    }
    pub fn swipe_enabled(mut self, enabled: bool) -> Self {
        self.presenter.swipe_enabled = Some(enabled);
        self
    }
    pub fn swipe_actions(mut self, f: impl Fn(usize) -> SwipeItems + 'static) -> Self {
        self.presenter.swipe = Some(Rc::new(f));
        self
    }
    pub fn reorder_mode(mut self, mode: ListViewReorderMode) -> Self {
        self.drag.reorder = mode == ListViewReorderMode::Enabled;
        self
    }
    pub fn data_fetch_size(mut self, count: usize) -> Self {
        self.presenter.fetch = Some(count.max(1));
        self
    }
    pub fn incremental_loading_trigger(mut self, trigger: IncrementalLoadingTrigger) -> Self {
        self.presenter.trigger = trigger;
        self
    }
}

/// Both tile and row layouts report the same realization lifecycle. Slots
/// include intervening group headers. Item indices always address the data.
pub(in crate::controls) struct Placement {
    pub slot: usize,
    pub index: usize,
    pub group: Option<usize>,
    pub height: f32,
    pub state: ListItemState,
}
pub(in crate::controls) struct ContainerBatch<'a> {
    config: &'a Presenter,
    name: &'a str,
    keys: Option<&'a crate::controls::items_repeater::ItemKeys>,
    enabled: bool,
    started: std::time::Instant,
    built: usize,
    output: Containers,
}
pub(in crate::controls) struct Containers {
    rows: Vec<(usize, ListViewContainer)>,
    handle: ListViewHandle,
    change: Option<ContainerEvent>,
    deferred: bool,
}
impl Containers {
    pub fn publish(&self, bounds: &[Bounds<Pixels>], w: &mut Window, cx: &mut App) {
        let measured = self
            .rows
            .iter()
            .filter_map(|(slot, item)| {
                let mut info = item.clone();
                info.bounds = *bounds.get(*slot)?;
                Some(info)
            })
            .collect();
        self.handle.measured(measured, self.change.clone(), w, cx);
        if self.deferred {
            w.defer(cx, |w, _| w.refresh())
        }
    }
}
impl<'a> ContainerBatch<'a> {
    pub fn new(
        config: &'a Presenter,
        handle: &ListViewHandle,
        name: &'a str,
        keys: Option<&'a crate::controls::items_repeater::ItemKeys>,
        enabled: bool,
    ) -> Self {
        Self {
            config,
            name,
            keys,
            enabled,
            started: std::time::Instant::now(),
            built: 0,
            output: Containers {
                rows: vec![],
                handle: handle.clone(),
                change: config.change.clone(),
                deferred: false,
            },
        }
    }
    pub fn build(
        &mut self,
        placement: Placement,
        render: impl FnOnce() -> AnyElement,
        w: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        use gpui::{ParentElement, Refineable, Styled, div};
        let Placement {
            index,
            group,
            slot,
            height,
            state,
        } = placement;
        let key = self
            .keys
            .and_then(|keys| keys.get(index))
            .cloned()
            .unwrap_or_else(|| index.to_string().into());
        let ready = self.output.handle.prepared(index, &key);
        // Always prepare at least one new cell per pass, even for a zero budget.
        let placeholder = self.config.placeholder.as_ref().filter(|_| {
            !ready
                && self.built > 0
                && self
                    .config
                    .budget
                    .is_some_and(|d| self.started.elapsed() > d)
        });
        let mut content = if let Some(f) = placeholder {
            self.output.deferred = true;
            f(index)
        } else {
            self.built += usize::from(!ready);
            render()
        };
        if let Some(choose) = &self.config.choose {
            content = choose(index, state, content);
        }
        if let Some(style) = &self.config.style {
            let mut wrapper = div();
            wrapper.style().refine(&style(index, state));
            content = wrapper.child(content).into_any_element();
        }
        if self.enabled
            && self.config.swipe_enabled != Some(false)
            && let Some(swipe) = &self.config.swipe
        {
            content = crate::swipe_control(
                ElementId::Name(format!("{}-swipe-{key}", self.name).into()),
                content,
            )
            .height(height)
            .right_items(swipe(index))
            .into_any_element();
        }
        if placeholder.is_none()
            && let Some(transition) = self.config.transitions[0]
        {
            let id = ElementId::Name(format!("{}-enter-{key}", self.name).into());
            content = transition.wrap(id, content, w, cx);
        }
        self.output.rows.push((
            slot,
            ListViewContainer {
                index,
                key,
                group,
                bounds: Bounds::default(),
                selected: state.selected,
                placeholder: placeholder.is_some(),
            },
        ));
        content
    }
    pub fn finish(self) -> Containers {
        self.output
    }
}
