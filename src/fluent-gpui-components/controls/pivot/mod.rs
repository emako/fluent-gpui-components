//! Horizontally arranged page headers with controlled selection and page lifecycle events.
use super::{interaction::focus_ring_overlay, selection::SelectionHandler};
use crate::{
    ActiveFluentTheme, ContentTransition, FlowDirection, SelectionChanged, anim_key, fluent_text,
};
use gpui::{
    AccessibleAction, AnyElement, App, ElementId, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, px,
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PivotHeaderFocusVisualPlacement {
    ItemHeaders,
    #[default]
    SelectedItemHeader,
}

pub struct PivotItem {
    pub key: SharedString,
    pub header: SharedString,
    pub enabled: bool,
    content: AnyElement,
}
impl PivotItem {
    /// Supply a unique stable key if headings can repeat or be edited.
    pub fn new(header: impl Into<SharedString>, content: impl IntoElement) -> Self {
        let header = header.into();
        Self {
            key: header.clone(),
            header,
            enabled: true,
            content: content.into_any_element(),
        }
    }
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = key.into();
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotItemEvent {
    pub key: SharedString,
    pub header: SharedString,
    pub index: usize,
}
type Template = Box<dyn Fn(&PivotItem) -> AnyElement>;
type Request = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type PageEvent = Box<dyn Fn(PivotItemEvent, &mut Window, &mut App)>;
#[derive(Default)]
struct Lifecycle {
    loading: Option<PageEvent>,
    loaded: Option<PageEvent>,
    unloading: Option<PageEvent>,
    unloaded: Option<PageEvent>,
    changed: Option<SelectionHandler>,
}
impl Lifecycle {
    fn dispatch(
        self,
        first: bool,
        old: Option<PivotItemEvent>,
        new: Option<PivotItemEvent>,
        w: &mut Window,
        cx: &mut App,
    ) {
        let replaced = old.as_ref().map(|p| &p.key) != new.as_ref().map(|p| &p.key);
        let before = old.as_ref().map(|p| p.index);
        let after = new.as_ref().map(|p| p.index);
        if !replaced && before == after {
            return;
        }
        w.defer(cx, move |w, cx| {
            if replaced {
                if let (Some(cb), Some(p)) = (self.unloading, &old) {
                    cb(p.clone(), w, cx)
                }
                if let (Some(cb), Some(p)) = (self.loading, &new) {
                    cb(p.clone(), w, cx)
                }
            }
            if !first && let Some(cb) = self.changed {
                let mut delta = SelectionChanged::between(before, after);
                if replaced && before == after {
                    delta.removed.extend(before);
                    delta.added.extend(after);
                }
                cb(delta, w, cx)
            }
            if replaced {
                if let (Some(cb), Some(p)) = (self.unloaded, old) {
                    cb(p, w, cx)
                }
                if let (Some(cb), Some(p)) = (self.loaded, new) {
                    cb(p, w, cx)
                }
            }
        });
    }
}

#[derive(IntoElement)]
pub struct Pivot {
    id: ElementId,
    items: Vec<PivotItem>,
    selected: Option<usize>,
    title: Option<AnyElement>,
    left: Option<AnyElement>,
    right: Option<AnyElement>,
    template: Option<Template>,
    locked: bool,
    carousel: bool,
    placement: PivotHeaderFocusVisualPlacement,
    direction: FlowDirection,
    on_select: Option<Request>,
    events: Lifecycle,
}
pub fn pivot(id: impl Into<ElementId>, items: Vec<PivotItem>, selected: usize) -> Pivot {
    Pivot::new(id, items, selected)
}
impl Pivot {
    pub fn new(id: impl Into<ElementId>, items: Vec<PivotItem>, selected: usize) -> Self {
        Self {
            id: id.into(),
            items,
            selected: Some(selected),
            title: None,
            left: None,
            right: None,
            template: None,
            locked: false,
            carousel: true,
            placement: Default::default(),
            direction: FlowDirection::Ltr,
            on_select: None,
            events: Default::default(),
        }
    }
    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }
    pub fn left_header(mut self, header: impl IntoElement) -> Self {
        self.left = Some(header.into_any_element());
        self
    }
    pub fn right_header(mut self, header: impl IntoElement) -> Self {
        self.right = Some(header.into_any_element());
        self
    }
    pub fn header_template<E: IntoElement>(
        mut self,
        template: impl Fn(&PivotItem) -> E + 'static,
    ) -> Self {
        self.template = Some(Box::new(move |i| template(i).into_any_element()));
        self
    }
    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }
    pub fn selected_item(mut self, key: &str) -> Self {
        self.selected = self.items.iter().position(|i| i.key.as_ref() == key);
        self
    }
    pub fn locked(mut self, value: bool) -> Self {
        self.locked = value;
        self
    }
    pub fn flow_direction(mut self, dir: FlowDirection) -> Self {
        self.direction = dir;
        self
    }
    pub fn header_focus_visual_placement(
        mut self,
        placement: PivotHeaderFocusVisualPlacement,
    ) -> Self {
        self.placement = placement;
        self
    }
    pub fn header_items_carousel_enabled(mut self, value: bool) -> Self {
        self.carousel = value;
        self
    }
    /// A request only. Lifecycle events observe the selection the host actually commits.
    pub fn on_select(mut self, cb: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(cb));
        self
    }
    pub fn on_selection_changed(
        mut self,
        cb: impl Fn(SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.changed = Some(Rc::new(cb));
        self
    }
    pub fn on_item_loading(
        mut self,
        cb: impl Fn(PivotItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.loading = Some(Box::new(cb));
        self
    }
    pub fn on_item_loaded(
        mut self,
        cb: impl Fn(PivotItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.loaded = Some(Box::new(cb));
        self
    }
    pub fn on_item_unloading(
        mut self,
        cb: impl Fn(PivotItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.unloading = Some(Box::new(cb));
        self
    }
    pub fn on_item_unloaded(
        mut self,
        cb: impl Fn(PivotItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.unloaded = Some(Box::new(cb));
        self
    }
}

struct Mounted {
    handle: FocusHandle,
    keyboard_focus: bool,
    focused: bool,
    first: bool,
    previous: Option<PivotItemEvent>,
}

fn next(
    enabled: &[usize],
    selected: Option<usize>,
    key: &str,
    wrap: bool,
    rtl: bool,
) -> Option<usize> {
    match key {
        "home" => enabled.first().copied(),
        "end" => enabled.last().copied(),
        "left" | "right" => {
            let forward = (key == "right") != rtl;
            if forward {
                enabled
                    .iter()
                    .copied()
                    .find(|&i| selected.is_none_or(|s| i > s))
                    .or_else(|| if wrap { enabled.first().copied() } else { None })
            } else {
                enabled
                    .iter()
                    .rev()
                    .copied()
                    .find(|&i| selected.is_none_or(|s| i < s))
                    .or_else(|| if wrap { enabled.last().copied() } else { None })
            }
        }
        "enter" | "space" => enabled.first().copied().filter(|_| selected.is_none()),
        _ => None,
    }
    .filter(|&n| Some(n) != selected)
}

impl RenderOnce for Pivot {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let base = anim_key(&self.id);
        let selected = self.selected.filter(|&i| i < self.items.len());
        let current = selected.map(|index| PivotItemEvent {
            index,
            key: self.items[index].key.clone(),
            header: self.items[index].header.clone(),
        });
        let enabled: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (!self.locked && item.enabled).then_some(i))
            .collect();
        let available = !enabled.is_empty();
        let state = w.use_keyed_state(("pivot", base), cx, |_, cx| Mounted {
            handle: cx.focus_handle().tab_stop(true),
            keyboard_focus: false,
            focused: false,
            first: true,
            previous: None,
        });
        let (old, first, focus, show) = state.update(cx, |st, _| {
            let focused = available && st.handle.is_focused(w);
            if focused != st.focused {
                st.keyboard_focus = focused && w.last_input_was_keyboard();
                st.focused = focused;
            }
            (
                std::mem::replace(&mut st.previous, current.clone()),
                std::mem::take(&mut st.first),
                st.handle.clone(),
                focused && st.keyboard_focus && w.last_input_was_keyboard(),
            )
        });
        let reveal = current != old;
        let forward = old
            .as_ref()
            .is_none_or(|e| selected.is_some_and(|i| i > e.index));
        self.events.dispatch(first, old, current, w, cx);

        let mut root = div().id(self.id).size_full().flex().flex_col().gap(px(8.));
        if let Some(title) = self.title {
            root = root.child(title);
        }
        let mut row = div().flex().items_center().flex_shrink_0().gap(px(10.));
        if let Some(left) = self.left {
            row = row.child(left);
        }
        let colors = cx.fluent_theme().colors.clone();
        let rtl = self.direction == FlowDirection::Rtl;
        let mut viewport = div()
            .id("headers")
            .relative()
            .flex_1()
            .min_w_0()
            .role(Role::TabList)
            .aria_size_of_set(self.items.len());
        if available {
            let (down, up, keys) = (state.clone(), state.clone(), state);
            let select = self.on_select.clone();
            viewport = viewport
                .track_focus(&focus)
                .capture_any_mouse_down(move |_, w, cx| {
                    down.update(cx, |s, _| s.keyboard_focus = false);
                    w.refresh()
                })
                .capture_any_mouse_up(move |_, w, cx| {
                    up.update(cx, |s, _| s.keyboard_focus = false);
                    w.refresh()
                })
                .on_key_down(move |e, w, cx| {
                    if let Some(i) = next(&enabled, selected, &e.keystroke.key, self.carousel, rtl)
                    {
                        cx.stop_propagation();
                        keys.update(cx, |s, _| s.keyboard_focus = true);
                        if let Some(select) = &select {
                            select(i, w, cx)
                        }
                        w.refresh()
                    }
                });
        }
        if show && self.placement == PivotHeaderFocusVisualPlacement::ItemHeaders {
            viewport = viewport.child(focus_ring_overlay(
                4.,
                0.,
                colors.focus_stroke_outer,
                colors.focus_stroke_inner,
            ));
        }
        let mut headers = div()
            .id("rail")
            .w_full()
            .flex()
            .items_center()
            .overflow_x_scroll()
            .gap(px(18.))
            .p(px(5.));
        if rtl {
            headers = headers.flex_row_reverse()
        }
        let mut panel = div()
            .flex_1()
            .min_h_0()
            .id("pivot-panel")
            .role(Role::TabPanel)
            .overflow_hidden();
        for (i, item) in self.items.into_iter().enumerate() {
            let active = selected == Some(i);
            let enabled = item.enabled && !self.locked;
            let ink = if !item.enabled || (self.locked && !active) {
                colors.text_disabled
            } else if active {
                colors.text_primary
            } else {
                colors.text_secondary
            };
            let label = if let Some(template) = &self.template {
                template(&item)
            } else {
                fluent_text(item.header.clone())
                    .size(21.)
                    .weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .color(ink)
                    .into_any_element()
            };
            let mut tab = div()
                .id(i)
                .role(Role::Tab)
                .aria_label(item.header.clone())
                .aria_position_in_set(i)
                .aria_selected(active)
                .relative()
                .flex_shrink_0()
                .px(px(3.))
                .py(px(4.))
                .text_color(ink)
                .child(label);
            if enabled {
                let (pointer, assistive) = (focus.clone(), focus.clone());
                let cb = self.on_select.clone();
                tab = tab
                    .cursor_pointer()
                    .hover(move |s| s.bg(colors.subtle_fill_secondary))
                    .on_mouse_down(MouseButton::Left, move |_, w, cx| w.focus(&pointer, cx))
                    .on_click(move |_, w, cx| {
                        if !active && let Some(f) = &cb {
                            f(i, w, cx)
                        }
                    })
                    .on_a11y_action(AccessibleAction::Focus, move |_, w, cx| {
                        w.focus(&assistive, cx)
                    });
            } else {
                tab = tab.a11y_synthetic_children(|s| s.parent_node().set_disabled());
            }
            if active {
                tab = tab.aria_active_descendant();
                if show && self.placement == PivotHeaderFocusVisualPlacement::SelectedItemHeader {
                    tab = tab.child(focus_ring_overlay(
                        4.,
                        0.,
                        colors.focus_stroke_outer,
                        colors.focus_stroke_inner,
                    ));
                }
                if reveal {
                    tab = tab.child(
                        canvas(|b, w, _| w.request_autoscroll(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    );
                }
                let pose = ContentTransition {
                    offset_x: if forward != rtl { 22. } else { -22. },
                    offset_y: 0.,
                    ..Default::default()
                }
                .frame(("pivot-slide", anim_key(&item.key.into()) ^ base), w, cx);
                panel = panel.aria_label(item.header).child(
                    div()
                        .relative()
                        .size_full()
                        .left(px(pose.x))
                        .opacity(pose.opacity)
                        .child(item.content),
                );
            }
            headers = headers.child(tab);
        }
        row = row.child(viewport.child(headers));
        if let Some(right) = self.right {
            row = row.child(right);
        }
        root.child(row).child(panel)
    }
}
