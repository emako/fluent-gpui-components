//! Horizontally arranged page headers with controlled selection and page lifecycle events.
use super::{interaction::focus_ring_overlay, selection::SelectionHandler};
use crate::{
    ActiveFluentTheme, FlowDirection, FluentAnimator, SelectionChanged, anim_key, fluent_text,
    font_icon, motion::motion_seg,
};
use gpui::{
    AccessibleAction, AnyElement, App, ElementId, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, RenderOnce, Role, ScrollHandle, SharedString,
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
    rail: ScrollHandle,
    over_headers: bool,
    keyboard_focus: bool,
    focused: bool,
    first: bool,
    previous: Option<PivotItemEvent>,
    arrow: Option<(usize, bool)>,
    flight: Option<Flight>,
}

// PivotAnimator in dxaml/phone/lib/Pivot_Partial.cpp runs the two storyboards in sequence.
struct Flight {
    outgoing: SharedString,
    start: f64,
    direction: f32,
}

impl Flight {
    fn sample(&self, now: f64) -> (bool, f32, f32) {
        let t = (now - self.start).max(0.);
        if t < 0.083 {
            return (
                true,
                -self.direction * 7. * (t / 0.083) as f32,
                1. - (t / 0.067).min(1.) as f32,
            );
        }
        let progress = |duration| motion_seg(t, 0.083, duration, 0.1, 0.9, 0.2, 1.);
        (
            false,
            self.direction * 20. * (1. - progress(0.767)),
            progress(0.333),
        )
    }
}

#[test]
fn fly_out_precedes_fly_in_and_reverses_with_direction() {
    for direction in [-1., 1.] {
        let flight = Flight {
            outgoing: "old".into(),
            start: 0.,
            direction,
        };
        assert_eq!(flight.sample(0.), (true, 0., 1.));
        let (out, x, alpha) = flight.sample(0.067);
        assert!(out && x * direction < -5. && alpha == 0.);
        assert_eq!(flight.sample(0.083), (false, direction * 20., 0.));
        let (out, x, alpha) = flight.sample(0.417);
        assert!(!out && x * direction > 0. && alpha == 1.);
        assert_eq!(flight.sample(0.851), (false, 0., 1.));
    }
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
        let rtl = self.direction == FlowDirection::Rtl;
        let animator = FluentAnimator::global(cx);
        let now = animator.now();
        let animate = animator.animations_enabled();
        let state = w.use_keyed_state(("pivot", base), cx, |_, cx| Mounted {
            handle: cx.focus_handle().tab_stop(true),
            rail: ScrollHandle::new(),
            over_headers: false,
            keyboard_focus: false,
            focused: false,
            first: true,
            previous: None,
            arrow: None,
            flight: None,
        });
        let (old, first, focus, show, pose) = state.update(cx, |st, _| {
            let focused = available && st.handle.is_focused(w);
            if focused != st.focused {
                st.keyboard_focus = focused && w.last_input_was_keyboard();
                st.focused = focused;
            }
            let old = std::mem::replace(&mut st.previous, current.clone());
            let arrow = st.arrow.take();
            if !animate
                || st.flight.as_ref().is_some_and(|f| {
                    now - f.start >= 0.850 || !self.items.iter().any(|item| item.key == f.outgoing)
                })
            {
                st.flight = None;
            }
            if old != current {
                let previous = st.flight.take();
                st.flight = old.as_ref().zip(current.as_ref()).and_then(|(from, to)| {
                    // A second request during fly-out replaces the destination.
                    // The intermediate page hasn't been displayed yet.
                    if let Some(flight) = previous.filter(|f| now - f.start < 0.083) {
                        return (flight.outgoing != to.key).then_some(flight);
                    }
                    let forward = arrow
                        .filter(|(i, _)| *i == to.index)
                        .map_or(to.index > from.index, |(_, forward)| forward);
                    (animate
                        && from.key != to.key
                        && self.items.iter().any(|item| item.key == from.key))
                    .then(|| Flight {
                        outgoing: from.key.clone(),
                        start: now,
                        direction: if forward != rtl { 1. } else { -1. },
                    })
                });
            }
            let pose = st.flight.as_ref().map(|f| {
                let (out, x, opacity) = f.sample(now);
                (out.then(|| f.outgoing.clone()), x, opacity)
            });
            (
                old,
                std::mem::take(&mut st.first),
                st.handle.clone(),
                focused && st.keyboard_focus && w.last_input_was_keyboard(),
                pose,
            )
        });
        let reveal = current != old;
        if pose.is_some() {
            FluentAnimator::schedule_frame(w, cx);
        }
        let (outgoing, x, opacity) = pose.unwrap_or((None, 0., 1.));
        self.events.dispatch(first, old, current, w, cx);

        let mut root = div().id(self.id).size_full().flex().flex_col();
        if let Some(title) = self.title {
            root = root.child(
                div()
                    .flex_shrink_0()
                    .ml(px(12.))
                    .mt(px(14.))
                    .mb(px(13.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            );
        }
        let mut row = div().flex().items_center().flex_shrink_0();
        if let Some(left) = self.left {
            row = row.child(left);
        }
        let colors = cx.fluent_theme().colors.clone();
        let ink = gpui::Hsla {
            a: 1.,
            ..colors.text_primary
        };
        let rail = state.read(cx).rail.clone();
        let mut arrows = Vec::new();
        if available && state.read(cx).over_headers && rail.max_offset().x > px(0.) {
            for (key, glyph) in [("left", "ChevronLeft"), ("right", "ChevronRight")] {
                let Some(i) = next(&enabled, selected, key, self.carousel, rtl) else {
                    continue;
                };
                let arrow = state.clone();
                let handle = focus.clone();
                let select = self.on_select.clone();
                let forward = (key == "right") != rtl;
                let button = div()
                    .id(key)
                    .absolute()
                    .top(px(6.))
                    .w(px(20.))
                    .h(px(36.))
                    .occlude()
                    .role(Role::Button)
                    .aria_label(if forward {
                        "Next page"
                    } else {
                        "Previous page"
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(ink.opacity(0.4))
                    .hover(move |s| s.bg(ink.opacity(0.6)))
                    .active(move |s| s.bg(ink.opacity(0.8)))
                    .child(
                        font_icon(glyph)
                            .size(12.)
                            .color(colors.text_on_accent_primary.opacity(0.8)),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, w, cx| w.focus(&handle, cx))
                    .on_click(move |_, w, cx| {
                        arrow.update(cx, |s, _| {
                            s.keyboard_focus = false;
                            s.arrow = Some((i, forward));
                        });
                        if let Some(select) = &select {
                            select(i, w, cx);
                        }
                        w.refresh();
                    });
                arrows.push(if key == "left" {
                    button.left_0()
                } else {
                    button.right_0()
                });
            }
        }
        let hover = state.clone();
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
                        keys.update(cx, |s, _| {
                            s.keyboard_focus = true;
                            s.arrow = match e.keystroke.key.as_str() {
                                "right" => Some((i, !rtl)),
                                "left" => Some((i, rtl)),
                                _ => None,
                            };
                        });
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
            .flex()
            .items_center()
            .overflow_x_scroll()
            .track_scroll(&rail)
            // Leave room in the scroll clip for the outward keyboard focus stroke.
            .m(px(-3.))
            .p(px(3.));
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
            // BaseHigh, BaseMediumHigh, BaseMedium and BaseMediumLow in Pivot_themeresources.xaml.
            let alpha = if !item.enabled {
                0.4
            } else if active {
                1.
            } else {
                0.6
            };
            let label = if let Some(template) = &self.template {
                template(&item)
            } else {
                fluent_text(item.header.clone())
                    .size(24.)
                    .line_height(32.)
                    .weight(FontWeight(350.))
                    .character_spacing(-25)
                    .text_wrapping(false)
                    .color(ink)
                    .into_any_element()
            };
            let mut caption = div().id("caption").opacity(alpha).child(label);
            if enabled {
                caption = caption
                    .group_hover("pivot-header", |s| s.opacity(0.8))
                    .group_active("pivot-header", |s| s.opacity(0.8));
            } else if self.locked && !active {
                caption = caption.invisible();
            }
            let mut tab = div()
                .id(i)
                .group("pivot-header")
                .role(Role::Tab)
                .aria_label(item.header.clone())
                .aria_position_in_set(i)
                .aria_selected(active)
                .relative()
                .flex_shrink_0()
                .h(px(48.))
                .px(px(12.))
                .flex()
                .items_center()
                .text_color(ink)
                .child(caption);
            if enabled {
                let (pointer, assistive) = (focus.clone(), focus.clone());
                let cb = self.on_select.clone();
                tab = tab
                    .cursor_pointer()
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
                if item.enabled {
                    tab = tab.child(
                        div()
                            .absolute()
                            .left(px(12.))
                            .right(px(12.))
                            .bottom(px(2.))
                            .h(px(3.))
                            .rounded(px(1.5))
                            .bg(colors.accent_default),
                    );
                }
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
            }
            if outgoing.as_ref().map_or(active, |key| *key == item.key) {
                panel = panel.aria_label(item.header).child(
                    div()
                        .id(item.key)
                        .relative()
                        .size_full()
                        .px(px(12.))
                        .left(px(x))
                        .opacity(opacity)
                        .child(item.content),
                );
                if outgoing.is_some() {
                    panel = panel.child(div().absolute().inset_0().occlude());
                }
            }
            headers = headers.child(tab);
        }
        // Observe the whole strip above the occluding buttons so entering one
        // doesn't dismiss it or activate a header underneath.
        row = row.child(
            viewport.child(headers).children(arrows).child(
                div()
                    .id("header-hover")
                    .absolute()
                    .inset_0()
                    .on_hover(move |&over, w, cx| {
                        hover.update(cx, |s, _| {
                            s.over_headers = over && !w.last_input_was_touch()
                        });
                        w.refresh();
                    }),
            ),
        );
        if let Some(right) = self.right {
            row = row.child(right);
        }
        root.child(row).child(panel)
    }
}
