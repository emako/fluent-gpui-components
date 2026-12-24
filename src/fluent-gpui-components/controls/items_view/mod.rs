//! Data-driven item controls for hosts which need model selection, activation
//! and virtualized layout without managing recycled element indices.
use crate::controls::callbacks::UiEvent;
use crate::{
    ActiveFluentTheme, ItemsRepeater, ItemsRepeaterHandle, ItemsSourceView, ListSelectionMode,
    SelectionChanged, SelectionModel, anim_key,
    controls::{
        interaction::{control_hover_press, focus_ring_overlay},
        items_repeater::ItemKeys,
        list_view::step_selection_pill,
        selection::{SelectionHandler, announce},
    },
};
use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, Modifiers, MouseButton,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type Invoke = Rc<dyn Fn(usize, &mut Window, &mut App)>;
#[derive(Default, Clone)]
pub struct ItemsViewHandle {
    layout: ItemsRepeaterHandle,
    selection: Rc<RefCell<SelectionModel>>,
    current: Rc<Cell<Option<usize>>>,
    keyboard: Rc<Cell<bool>>,
    keys: Rc<RefCell<Option<Rc<ItemKeys>>>>,
}
impl ItemsViewHandle {
    pub fn layout(&self) -> &ItemsRepeaterHandle {
        &self.layout
    }
    pub fn current_item_index(&self) -> Option<usize> {
        self.current.get()
    }
    pub fn selected_indices(&self) -> Vec<usize> {
        self.selection.borrow().selected_indices()
    }
    pub fn is_selected(&self, index: usize) -> bool {
        self.selection.borrow().is_selected(index)
    }
    pub fn bring_into_view(&self, index: usize, w: &mut Window) {
        self.layout.bring_into_view(index, w);
    }
    pub fn try_get_item_index(&self, key: &str) -> Option<usize> {
        match self.keys.borrow().as_ref() {
            Some(keys) => keys.position(key),
            None => self.layout.index_from_key(key),
        }
    }
    pub fn selected_keys(&self) -> Vec<SharedString> {
        self.keys
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |keys| keys.for_selection(self.selected_indices()))
    }
    pub fn update_selection(
        &self,
        edit: impl FnOnce(&mut SelectionModel),
        w: &mut Window,
    ) -> SelectionChanged {
        let before = self.selected_indices();
        edit(&mut self.selection.borrow_mut());
        w.refresh();
        SelectionChanged::between(before, self.selected_indices())
    }
    pub fn select(&self, i: usize, w: &mut Window) -> SelectionChanged {
        self.update_selection(|s| s.select(i), w)
    }
    pub fn deselect(&self, i: usize, w: &mut Window) -> SelectionChanged {
        self.update_selection(|s| s.deselect(i), w)
    }
    pub fn select_all(&self, w: &mut Window) -> SelectionChanged {
        self.update_selection(SelectionModel::select_all, w)
    }
    pub fn deselect_all(&self, w: &mut Window) -> SelectionChanged {
        self.update_selection(SelectionModel::deselect_all, w)
    }
    pub fn invert_selection(&self, w: &mut Window) -> SelectionChanged {
        self.update_selection(SelectionModel::invert_selection, w)
    }
}

#[derive(IntoElement)]
pub struct ItemContainer {
    id: ElementId,
    child: AnyElement,
    selected: bool,
    focused: bool,
    enabled: bool,
    click: Option<UiEvent<Modifiers>>,
}
impl ItemContainer {
    pub fn new(id: impl Into<ElementId>, child: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            child: child.into_any_element(),
            selected: false,
            focused: false,
            enabled: true,
            click: None,
        }
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn on_invoked(mut self, f: impl Fn(Modifiers, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
}
pub fn item_container(id: impl Into<ElementId>, child: impl IntoElement) -> ItemContainer {
    ItemContainer::new(id, child)
}
impl RenderOnce for ItemContainer {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let (hover, press) = control_hover_press(key, cx);
        let pill = step_selection_pill(key, self.selected, press, 16., 10., w, cx);
        let mut root = div()
            .id(self.id)
            .size_full()
            .relative()
            .flex()
            .items_center()
            .rounded(px(4.))
            .role(gpui::Role::ListBoxOption)
            .aria_selected(self.selected)
            .bg(if press {
                colors.subtle_fill_tertiary
            } else if self.selected || hover {
                colors.subtle_fill_secondary
            } else {
                gpui::transparent_black()
            })
            .child(self.child);
        if pill.opacity > 0.001 {
            root = root.child(
                div()
                    .absolute()
                    .left_0()
                    .w(px(3.))
                    .h(px(pill.extent))
                    .rounded_full()
                    .opacity(pill.opacity)
                    .bg(colors.accent_default),
            );
        }
        if self.focused {
            root = root.child(focus_ring_overlay(
                4.,
                0.,
                colors.focus_stroke_outer,
                colors.focus_stroke_inner,
            ));
        }
        if self.enabled {
            root = root
                .on_hover(move |over, w, cx| crate::FluentAnimator::set_hovered(key, *over, w, cx))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    crate::FluentAnimator::set_pressed(key, true, w, cx)
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    crate::FluentAnimator::set_pressed(key, false, w, cx)
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    crate::FluentAnimator::set_pressed(key, false, w, cx)
                });
            if let Some(cb) = self.click {
                root = root.on_click(move |ev, w, cx| cb(ev.modifiers(), w, cx));
            }
        } else {
            root = root
                .opacity(0.5)
                .capture_key_down(|_, _, cx| cx.stop_propagation())
                .capture_key_up(|_, _, cx| cx.stop_propagation())
                .child(div().absolute().inset_0().occlude())
        }
        root
    }
}

#[derive(IntoElement)]
pub struct ItemsView {
    id: ElementId,
    count: usize,
    template: Rc<dyn Fn(usize) -> AnyElement>,
    handle: Option<ItemsViewHandle>,
    width: Option<f32>,
    height: f32,
    item_height: f32,
    columns: usize,
    gap: f32,
    enabled: bool,
    mode: ListSelectionMode,
    model: Option<SelectionModel>,
    invoke: Option<Invoke>,
    changed: Option<SelectionHandler>,
    keys: Option<Rc<ItemKeys>>,
    key_changed: Option<SelectionHandler<SharedString>>,
}
impl ItemsView {
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        template: impl Fn(usize) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            count,
            template: Rc::new(move |i| template(i).into_any_element()),
            handle: None,
            width: None,
            item_height: 40.,
            columns: 0,
            height: 320.,
            gap: 0.,
            enabled: true,
            mode: ListSelectionMode::Single,
            model: None,
            invoke: None,
            changed: None,
            keys: None,
            key_changed: None,
        }
    }
    pub fn from_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<ItemsSourceView<T>>,
        template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        let keys = source.index.clone();
        let mut view = Self::new(id, source.len(), move |i| template(source.get(i).unwrap()));
        view.keys = Some(keys);
        view
    }
    /// For large or frequently refreshed lists, use from_source to share
    /// its precomputed unique index instead of rebuilding the mapping.
    pub fn item_key(mut self, f: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.keys = ItemKeys::new((0..self.count).map(f).collect()).ok();
        self
    }
    pub fn on_selection_keys_changed(
        mut self,
        f: impl Fn(SelectionChanged<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.key_changed = Some(Rc::new(f));
        self
    }
    pub fn handle(mut self, h: ItemsViewHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h.max(1.);
        self
    }
    pub fn item_size(mut self, w: f32, h: f32) -> Self {
        self.width = Some(w.max(1.));
        self.item_height = h.max(1.);
        self
    }
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns;
        self
    }
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn selection_mode(mut self, mode: ListSelectionMode) -> Self {
        self.mode = mode;
        self
    }
    pub fn selected_indices(mut self, items: impl IntoIterator<Item = usize>) -> Self {
        self.model = Some(SelectionModel::from_indices(self.count, items));
        self
    }
    pub fn on_item_invoked(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.invoke = Some(Rc::new(f));
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
pub fn items_view<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    f: impl Fn(usize) -> E + 'static,
) -> ItemsView {
    ItemsView::new(id, count, f)
}

impl RenderOnce for ItemsView {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("items-view", id), cx, |_, _| ItemsViewHandle::default())
                .read(cx)
                .clone()
        });
        let focus = w
            .use_keyed_state(("items-focus", id), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let mode = self.mode;
        let old_keys = handle.keys.replace(self.keys.clone());
        let mut current = handle.current.get();
        {
            let mut model = handle.selection.borrow_mut();
            let prior = model.clone();
            let mut reindexed = false;
            if let (Some(old), Some(new)) = (&old_keys, &self.keys)
                && !Rc::ptr_eq(old, new)
            {
                current = current.and_then(|i| new.relocate(old, i));
                model.relocate(old, new, self.count);
                reindexed = true;
            }
            model.bind_items(self.count, mode, self.model);
            if reindexed || prior.item_count() > self.count {
                if let Some(cb) = self.changed.clone() {
                    let delta = SelectionChanged::between(
                        prior.selected_indices(),
                        model.selected_indices(),
                    );
                    if delta.changed() {
                        w.defer(cx, move |w, cx| cb(delta, w, cx));
                    }
                }
                if let (Some(old), Some(new), Some(cb)) =
                    (&old_keys, &self.keys, self.key_changed.clone())
                {
                    let delta = SelectionChanged::between(
                        old.for_selection(prior.selected_indices()),
                        new.for_selection(model.selected_indices()),
                    );
                    if delta.changed() {
                        w.defer(cx, move |w, cx| cb(delta, w, cx));
                    }
                }
            }
        }
        let current = current.filter(|&i| i < self.count);
        handle.current.set(current);
        let focused = self.enabled && focus.is_focused(w) && handle.keyboard.get();
        let key_changed = self.key_changed;
        let state = handle.clone();
        let changed = self.changed.clone();
        let act = Rc::new(
            move |index: usize, mods: Modifiers, invoke: bool, w: &mut Window, cx: &mut App| {
                state.current.set(Some(index));
                if invoke || (!mods.control && mode != ListSelectionMode::Multiple) {
                    let ev = state
                        .update_selection(|m| m.activate(mode, index, mods.control, mods.shift), w);
                    if ev.changed()
                        && let Some(cb) = &key_changed
                        && let Some(keys) = state.keys.borrow().clone()
                    {
                        cb(
                            SelectionChanged {
                                selected: keys.for_selection(ev.selected.iter().copied()),
                                added: keys.for_selection(ev.added.iter().copied()),
                                removed: keys.for_selection(ev.removed.iter().copied()),
                            },
                            w,
                            cx,
                        );
                    }
                    announce(&changed, ev, w, cx);
                }
                if invoke && let Some(cb) = &self.invoke {
                    cb(index, w, cx)
                }
                w.refresh();
            },
        );
        let click = act.clone();
        let focus_click = focus.clone();
        let mouse = handle.clone();
        let key_for = move |i: usize| {
            self.keys
                .as_ref()
                .and_then(|k| k.get(i))
                .cloned()
                .unwrap_or_else(|| i.to_string().into())
        };
        let item_key = key_for.clone();
        let mut list = ItemsRepeater::new(("items", id), self.count, move |i| {
            let focus = focus_click.clone();
            let handle = mouse.clone();
            let click = click.clone();
            let mut container = ItemContainer::new(
                ElementId::Name(format!("{id}-item-container-{}", item_key(i)).into()),
                (self.template)(i),
            )
            .selected(handle.is_selected(i))
            .enabled(self.enabled)
            .on_invoked(move |mods, w, cx| {
                handle.keyboard.set(false);
                w.focus(&focus, cx);
                click(i, mods, true, w, cx);
            });
            container.focused = focused && current == Some(i);
            container
        })
        .item_key(key_for)
        .height(self.height)
        .item_height(self.item_height)
        .gap(self.gap)
        .columns(self.columns)
        .handle(handle.layout.clone());
        if let Some(width) = self.width {
            list = list.item_size(width, self.item_height);
        }
        let mut root = div()
            .id(self.id)
            .w_full()
            .h(px(self.height))
            .role(gpui::Role::ListBox)
            .child(list);
        if !self.enabled {
            handle.keyboard.set(false);
            return crate::controls::interaction::disabled_scope(root, &focus, w, cx);
        }
        if self.count > 0 {
            let down = handle.keyboard.clone();
            let up = down.clone();
            root = root
                .capture_any_mouse_down(move |_, w, _| {
                    if down.replace(false) {
                        w.refresh()
                    }
                })
                .capture_any_mouse_up(move |_, w, _| {
                    if up.replace(false) {
                        w.refresh()
                    }
                })
                .track_focus(&focus)
                .on_key_down(move |event, w, cx| {
                    let current = handle.current.get().unwrap_or(0);
                    let key = event.keystroke.key.as_str();
                    let mods = event.keystroke.modifiers;
                    let step = handle.layout.columns();
                    let last = self.count - 1;
                    let next = match key {
                        "left" => current.saturating_sub(1),
                        "right" => (current + 1).min(last),
                        "up" => current.saturating_sub(step),
                        "down" => current.saturating_add(step).min(last),
                        "home" => 0,
                        "end" => last,
                        "space" | "enter" => current,
                        "a" if mods.control && mode.is_multi() => {
                            announce(&self.changed, handle.select_all(w), w, cx);
                            cx.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    handle.keyboard.set(true);
                    handle.bring_into_view(next, w);
                    act(next, mods, matches!(key, "enter" | "space"), w, cx);
                    cx.stop_propagation();
                });
        }
        root
    }
}
