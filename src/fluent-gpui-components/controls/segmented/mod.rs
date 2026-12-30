//! Windows Community Toolkit Segmented. The caller owns selection; the group owns focus.

use std::rc::Rc;

pub use gpui::Orientation as SegmentedOrientation;
use gpui::{
    AccessibleAction, App, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, px, transparent_black,
};

use crate::controls::interaction::{control_hover_press, focus_ring_overlay, measure_text_w};
use crate::controls::primitives::control_chrome_layer;
use crate::controls::tooltip::with_tooltip;
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, ANIM_NORMAL_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, ContrastColors, FlowDirection, FluentThemeColors, metrics};
use crate::typography::UI_FONT_FAMILY;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentedStyle {
    #[default]
    Default,
    Pivot,
    Button,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentedSelectionMode {
    #[default]
    Single,
    Multiple,
}

#[derive(Clone, Debug, Default)]
pub struct SegmentedItem {
    pub text: SharedString,
    pub icon: Option<SharedString>,
    pub tooltip: Option<SharedString>,
    pub disabled: bool,
}

impl SegmentedItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn icon_only(icon: impl Into<SharedString>, tooltip: impl Into<SharedString>) -> Self {
        Self::default().icon(icon).tooltip(tooltip)
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn tooltip_text(&self) -> Option<SharedString> {
        self.tooltip.clone().filter(|t| !t.is_empty()).or_else(|| {
            self.icon
                .as_ref()
                .filter(|_| self.text.is_empty())
                .map(|icon| icon.replace('_', " ").into())
        })
    }

    fn size(&self, style: SegmentedStyle, window: &Window) -> (f32, f32) {
        let text = !self.text.is_empty();
        let mut width = measure_text_w(
            window,
            &self.text,
            metrics::FONT_SIZE_DEFAULT,
            FontWeight::NORMAL,
        )
        .ceil();
        if self.icon.is_some() {
            width += if text { 24.0 } else { 16.0 };
        }
        // A 20px text line or a 16px icon, plus the template's margins and border.
        match style {
            SegmentedStyle::Default => (width + 24.0, if text { 33.0 } else { 32.0 }),
            SegmentedStyle::Pivot => (width + 24.0, if text { 39.0 } else { 38.0 }),
            SegmentedStyle::Button => (width + 22.0, if text { 42.0 } else { 38.0 }),
        }
    }
}

type SelectCallback = Box<dyn Fn(Vec<usize>, &mut Window, &mut App)>;

/// A compact, non-overflowing group for 2–5 choices. By default nothing is selected.
/// Feed the indices from `on_select` back through `selected_indices` on the next render.
#[derive(IntoElement)]
pub struct Segmented {
    item_width: Option<f32>,
    id: ElementId,
    name: SharedString,
    items: Vec<SegmentedItem>,
    style: SegmentedStyle,
    orientation: SegmentedOrientation,
    direction: FlowDirection,
    mode: SegmentedSelectionMode,
    selected: Vec<usize>,
    enabled: bool,
    on_select: Option<SelectCallback>,
}

pub fn segmented(id: impl Into<ElementId>, items: Vec<SegmentedItem>) -> Segmented {
    Segmented::new(id, items)
}

impl Segmented {
    pub fn new(id: impl Into<ElementId>, items: Vec<SegmentedItem>) -> Self {
        Self {
            id: id.into(),
            name: "Segmented".into(),
            item_width: None,
            items,
            style: SegmentedStyle::Default,
            orientation: SegmentedOrientation::Horizontal,
            direction: FlowDirection::Ltr,
            mode: SegmentedSelectionMode::Single,
            selected: Vec::new(),
            enabled: true,
            on_select: None,
        }
    }

    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn style(mut self, style: SegmentedStyle) -> Self {
        self.style = style;
        self
    }
    pub fn item_width(mut self, width: f32) -> Self {
        self.item_width = Some(width.max(1.));
        self
    }

    pub fn orientation(mut self, orientation: SegmentedOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn flow_direction(mut self, direction: FlowDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn selection_mode(mut self, mode: SegmentedSelectionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn selected(self, index: impl Into<Option<usize>>) -> Self {
        self.selected_indices(index.into())
    }

    pub fn selected_indices(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        self.selected = indices
            .into_iter()
            .filter(|&i| i < self.items.len())
            .collect();
        self.selected.sort_unstable();
        self.selected.dedup();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Reports the proposed selection, sorted in logical order, only when it changes.
    pub fn on_select(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    fn selectable(&self, i: usize) -> bool {
        self.enabled && self.items.get(i).is_some_and(|item| !item.disabled)
    }

    fn next_selection(&self, i: usize) -> Option<Vec<usize>> {
        if !self.selectable(i) {
            return None;
        }
        if self.mode == SegmentedSelectionMode::Single {
            return (self.selected != [i]).then(|| vec![i]);
        }
        let mut next = self.selected.clone();
        match next.binary_search(&i) {
            Ok(pos) => {
                next.remove(pos);
            }
            Err(pos) => next.insert(pos, i),
        }
        Some(next)
    }

    fn activate(&self, i: usize, window: &mut Window, cx: &mut App) {
        if let Some(callback) = &self.on_select
            && let Some(next) = self.next_selection(i)
        {
            callback(next, window, cx);
        }
    }

    fn entry_index(&self) -> Option<usize> {
        self.selected
            .iter()
            .copied()
            .chain(0..self.items.len())
            .find(|&i| self.selectable(i))
    }

    fn move_focus(&self, current: usize, key: &str) -> Option<usize> {
        let rtl = self.direction == FlowDirection::Rtl;
        let n = self.items.len();
        let next = match key {
            "home" => (0..n).find(|&i| self.selectable(i)),
            "end" => (0..n).rev().find(|&i| self.selectable(i)),
            "left" | "right" | "up" | "down" => {
                let forward = key == "down" || key == if rtl { "left" } else { "right" };
                if forward {
                    (current + 1..n).find(|&i| self.selectable(i))
                } else {
                    (0..current).rev().find(|&i| self.selectable(i))
                }
            }
            _ => return None,
        };
        Some(next.unwrap_or(current))
    }
}

struct GroupFocus {
    handle: FocusHandle,
    index: Option<usize>,
    keyboard_focus: bool,
    last_focused: Option<usize>,
}

struct Brushes {
    fill: Hsla,
    hover: Hsla,
    foreground: Hsla,
    pill: Hsla,
}

impl SegmentedStyle {
    fn brushes(
        self,
        c: &FluentThemeColors,
        contrast: Option<ContrastColors>,
        selected: bool,
        hovered: bool,
        pressed: bool,
        enabled: bool,
    ) -> Brushes {
        let clear = transparent_black();
        if let Some(hc) = contrast {
            let (fill, foreground) = match self {
                _ if !enabled => (hc.face, hc.disabled),
                Self::Button if selected && pressed => (hc.highlight_text, hc.highlight),
                Self::Button if hovered || pressed => (hc.text, hc.face),
                Self::Button if !selected => (clear, hc.text),
                _ if selected || hovered || pressed => (hc.highlight, hc.highlight_text),
                _ => (hc.face, hc.text),
            };
            return Brushes {
                fill,
                hover: clear,
                foreground,
                pill: foreground,
            };
        }
        let accent = if pressed {
            c.accent_tertiary
        } else if hovered {
            c.accent_secondary
        } else {
            c.accent_default
        };
        let subtle = if pressed {
            c.subtle_fill_tertiary
        } else if hovered {
            c.subtle_fill_secondary
        } else {
            clear
        };
        let mut brushes = Brushes {
            fill: clear,
            hover: clear,
            foreground: c.text_primary,
            pill: accent,
        };
        match self {
            Self::Default if selected => brushes.fill = c.ctrl_fill_default,
            Self::Pivot => {
                brushes.foreground = if pressed {
                    c.text_tertiary
                } else if hovered {
                    c.text_secondary
                } else {
                    c.text_primary
                };
            }
            Self::Button if selected => {
                brushes.fill = accent;
                brushes.foreground = if pressed {
                    c.text_on_accent_secondary
                } else {
                    c.text_on_accent_primary
                };
            }
            _ => {
                if self == Self::Default {
                    brushes.hover = subtle;
                } else {
                    brushes.fill = subtle;
                }
                if pressed {
                    brushes.foreground = c.text_secondary;
                }
            }
        }
        brushes
    }
}

const SCALE: Easing = Easing::Bezier(0.0, 0.0, 0.0, 1.0);

fn pill_length(selected: bool, pressed: bool) -> f32 {
    if !selected {
        4.0
    } else if pressed {
        8.0
    } else {
        16.0
    }
}

impl RenderOnce for Segmented {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let multiple = self.mode == SegmentedSelectionMode::Multiple;
        let item_width = self.item_width;
        if !multiple {
            self.selected.truncate(1);
        }
        let group = Rc::new(self);
        let vertical = group.orientation == SegmentedOrientation::Vertical;
        let rtl = group.direction == FlowDirection::Rtl;
        let default_style = group.style == SegmentedStyle::Default;
        let button = group.style == SegmentedStyle::Button;
        let gap = if button { 2.0 } else { 1.0 };
        let n = group.items.len();
        let colors = cx.fluent_theme().colors.clone();
        let dark = cx.fluent_theme().is_dark();
        let contrast = ContrastColors::system();
        let entry = group.entry_index();
        let state = window.use_keyed_state(group.id.clone(), cx, |_, cx| GroupFocus {
            handle: cx.focus_handle().tab_stop(true),
            index: None,
            keyboard_focus: false,
            last_focused: None,
        });
        let (handle, current, show_focus, reveal) = state.update(cx, |s, _| {
            let focused = entry.is_some() && s.handle.is_focused(window);
            if !focused || !s.index.is_some_and(|i| group.selectable(i)) {
                s.index = entry;
            }
            if !focused || s.last_focused.is_none() {
                s.keyboard_focus = focused && window.last_input_was_keyboard();
            }
            let show_focus = focused && s.keyboard_focus && window.last_input_was_keyboard();
            let reveal = show_focus && s.last_focused != s.index;
            s.last_focused = if focused { s.index } else { None };
            (s.handle.clone(), s.index, show_focus, reveal)
        });
        let mut host = div()
            .id(group.id.clone())
            .role(Role::ListBox)
            .aria_label(group.name.clone())
            .aria_orientation(group.orientation)
            .aria_size_of_set(n)
            .a11y_synthetic_children(move |tree| {
                if multiple {
                    tree.parent_node().set_multiselectable();
                }
                if entry.is_none() {
                    tree.parent_node().set_disabled();
                }
            })
            .relative()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(gap));
        if vertical {
            host = host.flex_col();
        } else if rtl {
            host = host.flex_row_reverse();
        }
        if default_style {
            host = host.child(control_chrome_layer(
                contrast.map_or(colors.ctrl_alt_fill_secondary, |hc| hc.face),
                contrast.map_or(colors.ctrl_stroke_default, |hc| hc.highlight),
                metrics::CORNER_RADIUS,
                false,
                false,
                dark,
                colors.clone(),
            ));
        }
        if entry.is_some() {
            let keys = group.clone();
            let keyboard = state.clone();
            let down = state.clone();
            let up = state.clone();
            host = host
                .track_focus(&handle)
                .tab_stop(true)
                .capture_any_mouse_down(move |_, window, cx| {
                    down.update(cx, |s, _| s.keyboard_focus = false);
                    window.refresh();
                })
                .capture_any_mouse_up(move |_, window, cx| {
                    up.update(cx, |s, _| s.keyboard_focus = false);
                    window.refresh();
                })
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let Some(index) = keyboard.read(cx).index else {
                        return;
                    };
                    let key = ev.keystroke.key.as_str();
                    let activate = matches!(key, "enter" | "space");
                    let target = if activate {
                        index
                    } else if let Some(next) = keys.move_focus(index, key) {
                        next
                    } else {
                        return;
                    };
                    cx.stop_propagation();
                    keyboard.update(cx, |s, _| {
                        s.keyboard_focus = true;
                        s.index = Some(target);
                    });
                    if activate && !ev.is_held {
                        keys.activate(index, window, cx);
                    }
                    window.refresh();
                });
        }

        let sizes: Vec<_> = group
            .items
            .iter()
            .map(|item| item.size(group.style, window))
            .collect();
        let (max_w, max_h) = sizes
            .iter()
            .fold((0f32, 0f32), |(w, h), &(x, y)| (w.max(x), h.max(y)));
        let mut offset = 0.0;
        let mut focus = None;
        for (i, item) in group.items.iter().enumerate() {
            let (w, h) = sizes[i];
            let w = item_width.unwrap_or(if default_style || vertical { max_w } else { w });
            let h = if default_style || !vertical { max_h } else { h };
            let enabled = group.selectable(i);
            let selected = group.selected.contains(&i);
            let tooltip = item.tooltip_text();
            let label = if item.text.is_empty() {
                tooltip.clone().unwrap_or_default()
            } else {
                item.text.clone()
            };
            let id = format!("{}-segment-{i}", group.id);
            let key = anim_key(&ElementId::Name(id.clone().into()));
            let (hovered, pressed) = control_hover_press(key, cx);
            let pressed = enabled && pressed;
            let b = group.style.brushes(
                &colors,
                contrast,
                selected,
                enabled && hovered,
                pressed,
                enabled,
            );
            let fill =
                FluentAnimator::step_color(key, b.fill, ANIM_FAST_SECS, Easing::Linear, window, cx);
            let opacity = FluentAnimator::step_scalar(
                key,
                if enabled { 1.0 } else { 0.55 },
                ANIM_FAST_SECS,
                Easing::Linear,
                window,
                cx,
            );
            let mut segment = div()
                .id(i)
                .role(Role::ListBoxOption)
                .aria_label(label)
                .aria_selected(selected)
                .aria_position_in_set(i)
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .w(px(w))
                .h(px(h))
                .flex_shrink_0()
                .rounded(px(metrics::CORNER_RADIUS))
                .opacity(opacity);
            #[cfg(feature = "test-support")]
            {
                segment = segment.child(crate::anchor_bounds_tracker(key));
            }
            if rtl {
                segment = segment.flex_row_reverse();
            }
            if default_style {
                segment = segment.child(control_chrome_layer(
                    fill,
                    transparent_black(),
                    metrics::CORNER_RADIUS,
                    selected && contrast.is_none(),
                    false,
                    dark,
                    colors.clone(),
                ));
                let hover_key = key.wrapping_add(1);
                let hover = FluentAnimator::step_color(
                    hover_key,
                    b.hover,
                    ANIM_FAST_SECS,
                    Easing::Linear,
                    window,
                    cx,
                );
                let scale = FluentAnimator::step_scalar(
                    hover_key,
                    if pressed && !selected { 0.96 } else { 1.0 },
                    ANIM_NORMAL_SECS,
                    SCALE,
                    window,
                    cx,
                );
                let pos = if rtl { n - 1 - i } else { i };
                let left = if pos == 0 { 3.0 } else { 1.0 };
                let right = if pos + 1 == n { 3.0 } else { 1.0 };
                let dx = (w - left - right) * (1.0 - scale) / 2.0;
                let dy = (h - 6.0) * (1.0 - scale) / 2.0;
                segment = segment.child(
                    div()
                        .absolute()
                        .left(px(left + dx))
                        .right(px(right + dx))
                        .top(px(3.0 + dy))
                        .bottom(px(3.0 + dy))
                        .rounded(px(metrics::CORNER_RADIUS))
                        .bg(hover),
                );
            } else {
                segment = segment.bg(fill);
            }
            if let Some(icon) = &item.icon {
                segment = segment.child(
                    div()
                        .size(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(font_icon(icon.clone()).size(16.0).color(b.foreground)),
                );
            }
            if !item.text.is_empty() {
                segment = segment.child(
                    div()
                        .font_family(UI_FONT_FAMILY)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(metrics::FONT_SIZE_DEFAULT))
                        .line_height(px(20.0))
                        .mb(px(if button { 0.0 } else { 1.0 }))
                        .text_color(b.foreground)
                        .whitespace_nowrap()
                        .child(item.text.clone()),
                );
            }
            if !button {
                let length = FluentAnimator::step_scalar(
                    key.wrapping_add(2),
                    pill_length(selected, pressed),
                    ANIM_NORMAL_SECS,
                    SCALE,
                    window,
                    cx,
                );
                let alpha = FluentAnimator::step_scalar(
                    key.wrapping_add(3),
                    if selected { 1.0 } else { 0.0 },
                    ANIM_NORMAL_SECS,
                    SCALE,
                    window,
                    cx,
                );
                let pill = div().absolute().rounded(px(1.0)).bg(b.pill.opacity(alpha));
                segment = segment.child(if vertical {
                    pill.left_0()
                        .top(px((h - length) / 2.0))
                        .w(px(3.0))
                        .h(px(length))
                } else {
                    pill.bottom_0()
                        .left(px((w - length) / 2.0))
                        .w(px(length))
                        .h(px(3.0))
                });
            }
            if enabled {
                let pointer = state.clone();
                let assistive = state.clone();
                let select = group.clone();
                segment = segment
                    .on_hover(move |&hovered, window, cx| {
                        FluentAnimator::set_hovered(key, hovered, window, cx);
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        pointer.update(cx, |s, cx| {
                            s.index = Some(i);
                            s.keyboard_focus = false;
                            window.focus(&s.handle, cx);
                        });
                        FluentAnimator::set_pressed(key, true, window, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        FluentAnimator::set_pressed(key, false, window, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        FluentAnimator::set_pressed(key, false, window, cx);
                    })
                    .on_click(move |_, window, cx| select.activate(i, window, cx))
                    .on_a11y_action(AccessibleAction::Focus, move |_, window, cx| {
                        assistive.update(cx, |s, cx| {
                            s.index = Some(i);
                            window.focus(&s.handle, cx);
                        });
                        window.refresh();
                    });
            } else {
                segment = segment.a11y_synthetic_children(|tree| tree.parent_node().set_disabled());
            }
            if current == Some(i) {
                segment = segment.aria_active_descendant();
                if reveal {
                    segment = segment.child(
                        canvas(
                            |bounds, window, _| window.request_autoscroll(bounds),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    );
                }
                if show_focus {
                    // Paint after all siblings so the next selected item cannot cover this ring.
                    let overlay = div().absolute().w(px(w)).h(px(h)).child(focus_ring_overlay(
                        metrics::CORNER_RADIUS,
                        0.0,
                        contrast.map_or(colors.focus_stroke_outer, |hc| hc.text),
                        contrast.map_or(colors.focus_stroke_inner, |hc| hc.face),
                    ));
                    focus = Some(if vertical {
                        overlay.top(px(offset)).left_0()
                    } else if rtl {
                        overlay.right(px(offset)).top_0()
                    } else {
                        overlay.left(px(offset)).top_0()
                    });
                }
            }
            offset += if vertical { h } else { w } + gap;
            host = if let Some(tip) = tooltip {
                host.child(with_tooltip(id, segment, tip))
            } else {
                host.child(segment)
            };
        }
        // Preserve intrinsic width even under a stretching column parent.
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(host.children(focus))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> Segmented {
        segmented(
            "test",
            vec![
                SegmentedItem::new("A"),
                SegmentedItem::new("B").disabled(true),
                SegmentedItem::new("C"),
            ],
        )
    }

    #[test]
    fn focus_does_not_force_or_change_selection() {
        let g = group();
        assert_eq!(g.entry_index(), Some(0));
        assert_eq!(g.move_focus(0, "right"), Some(2));
        assert!(g.selected.is_empty());
        let g = g.selected(2);
        assert_eq!(g.entry_index(), Some(2));
        assert_eq!(g.move_focus(2, "up"), Some(0));
        assert_eq!(g.next_selection(0), Some(vec![0]));
        assert_eq!(g.next_selection(2), None);
        assert_eq!(g.selected, [2]);
    }

    #[test]
    fn rtl_only_reverses_horizontal_navigation_and_never_wraps() {
        let g = group().flow_direction(FlowDirection::Rtl);
        assert_eq!(g.move_focus(0, "left"), Some(2));
        assert_eq!(g.move_focus(2, "right"), Some(0));
        assert_eq!(g.move_focus(0, "down"), Some(2));
        assert_eq!(g.move_focus(2, "down"), Some(2));
        assert_eq!(g.move_focus(0, "right"), Some(0));
        assert_eq!(g.move_focus(0, "tab"), None);
    }

    #[test]
    fn multiple_toggles_are_controlled_sorted_and_can_clear() {
        let g = group()
            .selection_mode(SegmentedSelectionMode::Multiple)
            .selected_indices([2, 2, 8]);
        assert_eq!(g.next_selection(0), Some(vec![0, 2]));
        assert_eq!(g.next_selection(2), Some(Vec::new()));
        assert_eq!(g.next_selection(1), None);
        assert_eq!(g.next_selection(8), None);
        assert_eq!(g.selected, [2]);
        assert_eq!(g.enabled(false).entry_index(), None);
        assert_eq!(segmented("empty", vec![]).entry_index(), None);
    }

    #[test]
    fn icon_only_names_and_pill_targets_match_the_template() {
        assert_eq!(
            SegmentedItem::icon_only("calendar_day", "Day view")
                .tooltip_text()
                .as_deref(),
            Some("Day view")
        );
        assert_eq!(
            SegmentedItem::new("")
                .icon("calendar_day")
                .tooltip_text()
                .as_deref(),
            Some("calendar day")
        );
        assert_eq!(pill_length(false, false), 4.0);
        assert_eq!(pill_length(true, false), 16.0);
        assert_eq!(pill_length(true, true), 8.0);
    }

    #[test]
    fn selected_surfaces_and_contrast_follow_the_style() {
        use SegmentedStyle::{Button, Default, Pivot};
        for c in [FluentThemeColors::light(), FluentThemeColors::dark()] {
            let selected = |style: SegmentedStyle| style.brushes(&c, None, true, true, true, true);
            assert_eq!(selected(Default).fill, c.ctrl_fill_default);
            assert_eq!(selected(Default).pill, c.accent_tertiary);
            assert_eq!(selected(Pivot).fill, transparent_black());
            assert_eq!(selected(Button).fill, c.accent_tertiary);
            assert_eq!(selected(Button).foreground, c.text_on_accent_secondary);

            let hc = ContrastColors {
                face: c.ctrl_solid_fill_default,
                text: c.text_primary,
                highlight: c.accent_default,
                highlight_text: c.text_on_accent_primary,
                disabled: c.text_disabled,
            };
            for style in [Default, Pivot, Button] {
                let b = style.brushes(&c, Some(hc), true, false, false, true);
                assert_eq!((b.fill, b.foreground), (hc.highlight, hc.highlight_text));
            }
        }
    }
}
