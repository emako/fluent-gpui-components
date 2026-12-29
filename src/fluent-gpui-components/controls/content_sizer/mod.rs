//! A controlled resize handle. Feed the reported width or height back into
//! the target element and the sizer on the next render.
use crate::{
    ActiveFluentTheme, Easing, FlowDirection, FluentAnimator, PanelOrientation, anim_key,
    controls::{
        accessibility::NumericValue,
        callbacks::UiEvent,
        interaction::{click_target_with_focus, control_hover_press},
    },
};
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResizeAxis {
    #[default]
    Width,
    Height,
}
impl ResizeAxis {
    fn position(self, p: Point<Pixels>) -> f32 {
        match self {
            Self::Width => p.x.into(),
            Self::Height => p.y.into(),
        }
    }
    fn direction(self, key: &str) -> Option<f64> {
        match (self, key) {
            (Self::Width, "left") | (Self::Height, "up") => Some(-1.),
            (Self::Width, "right") | (Self::Height, "down") => Some(1.),
            _ => None,
        }
    }
}
#[derive(Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
    reversed: bool,
    increment: f64,
    keyboard: f64,
    units_per_pixel: f64,
}
impl Range {
    fn resize(self, start: f64, delta: f64) -> f64 {
        self.apply(start, (delta / self.increment).trunc() * self.increment)
    }
    fn apply(self, start: f64, delta: f64) -> f64 {
        let delta = if self.reversed { -delta } else { delta };
        (start + delta * self.units_per_pixel).clamp(self.min, self.max)
    }
}

/// Shared visual attributes for ContentSizer, PropertySizer and GridSplitter.
/// The thumb stays centered when the hit target is made wider.
#[derive(Clone, Copy, Debug)]
pub struct SizerStyle {
    pub thumb_visible: bool,
    pub thumb_width: f32,
    pub thumb_length: f32,
    pub thumb_radius: f32,
    pub foreground: Option<gpui::Hsla>,
    pub background: Option<gpui::Hsla>,
    pub cursor: Option<gpui::CursorStyle>,
}
impl Default for SizerStyle {
    fn default() -> Self {
        Self {
            thumb_visible: true,
            thumb_width: 4.,
            thumb_length: 24.,
            thumb_radius: 2.,
            foreground: None,
            background: None,
            cursor: None,
        }
    }
}
#[derive(IntoElement)]
pub struct ContentSizer {
    id: ElementId,
    value: f64,
    range: Range,
    axis: ResizeAxis,
    pub(super) thickness: f32,
    style: SizerStyle,
    flow: FlowDirection,
    enabled: bool,
    name: Option<SharedString>,
    changed: Option<UiEvent<f64>>,
}

pub fn content_sizer(id: impl Into<ElementId>, value: f32) -> ContentSizer {
    ContentSizer {
        id: id.into(),
        value: value.max(0.).into(),
        range: Range {
            min: 0.,
            max: f32::MAX.into(),
            reversed: false,
            increment: 1.,
            keyboard: 8.,
            units_per_pixel: 1.,
        },
        axis: ResizeAxis::Width,
        thickness: 12.,
        style: SizerStyle::default(),
        flow: FlowDirection::Ltr,
        enabled: true,
        name: None,
        changed: None,
    }
}
impl ContentSizer {
    pub(super) fn set_property(&mut self, value: f64, bounds: std::ops::RangeInclusive<f64>) {
        self.value = value;
        (self.range.min, self.range.max) = bounds.into_inner();
    }
    pub(super) fn property_step(&mut self, step: f64) {
        self.range.units_per_pixel = step;
    }
    pub(super) fn on_property(&mut self, f: UiEvent<f64>) {
        self.changed = Some(f)
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn axis(mut self, axis: ResizeAxis) -> Self {
        self.axis = axis;
        self
    }
    pub fn limits(mut self, min: f32, max: f32) -> Self {
        self.range.min = min.max(0.).into();
        self.range.max = f64::from(max).max(self.range.min);
        self
    }
    /// Set for a handle on the top or left side of its target.
    pub fn reversed(mut self, reversed: bool) -> Self {
        self.range.reversed = reversed;
        self
    }
    /// Compatibility shortcut to set both increments.
    pub fn increment(self, step: f32) -> Self {
        self.drag_increment(step).keyboard_increment(step)
    }
    /// Snap displacement from the initial pointer location toward zero.
    pub fn drag_increment(mut self, step: f32) -> Self {
        if step.is_finite() && step > 0. {
            self.range.increment = step.into();
        }
        self
    }
    pub fn keyboard_increment(mut self, step: f32) -> Self {
        if step.is_finite() && step > 0. {
            self.range.keyboard = step.into();
        }
        self
    }
    /// The grip is perpendicular to the direction of movement.
    pub fn orientation(self, orientation: PanelOrientation) -> Self {
        self.axis(match orientation {
            PanelOrientation::Vertical => ResizeAxis::Width,
            PanelOrientation::Horizontal => ResizeAxis::Height,
        })
    }
    pub fn flow_direction(mut self, flow: FlowDirection) -> Self {
        self.flow = flow;
        self
    }
    pub fn style(mut self, style: SizerStyle) -> Self {
        self.style = style;
        self
    }
    pub fn thumb_visible(mut self, visible: bool) -> Self {
        self.style.thumb_visible = visible;
        self
    }
    pub(super) fn current(mut self, value: f32) -> Self {
        self.value = f64::from(value);
        self
    }
    pub fn thickness(mut self, width: f32) -> Self {
        self.thickness = width.max(8.);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn on_resize(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(move |v, w, cx| f(v as f32, w, cx)));
        self
    }
}
impl RenderOnce for ContentSizer {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let drag = w.use_keyed_state(("sizer-drag", key), cx, |_, _| {
            Cell::new(None::<(f32, f64)>)
        });
        let focus = w
            .use_keyed_state(("sizer-focus", key), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        if !self.enabled || !w.is_window_active() {
            drag.read(cx).set(None);
        }
        let start = drag.read(cx).get();
        let colors = cx.fluent_theme().colors.clone();
        let axis = self.axis;
        let mut range = self.range;
        range.reversed ^= self.flow == FlowDirection::Rtl && axis == ResizeAxis::Width;
        let value = self.value;
        let style = self.style;
        let (hovered, pressed) = control_hover_press(key, cx);
        let target = if !self.enabled {
            colors.ctrl_alt_fill_disabled
        } else if start.is_some() || pressed {
            colors.ctrl_alt_fill_quarternary
        } else if hovered {
            colors.ctrl_alt_fill_tertiary
        } else {
            style.background.unwrap_or_else(gpui::transparent_black)
        };
        let bg = FluentAnimator::step_color(key, target, 0.083, Easing::Linear, w, cx);
        let root = div()
            .id(self.id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(bg);
        let mut root = match axis {
            ResizeAxis::Width => root.w(px(self.thickness)).h_full(),
            ResizeAxis::Height => root.h(px(self.thickness)).w_full(),
        };
        if style.thumb_visible {
            let (short, long) = (
                px(style.thumb_width.max(0.).min(self.thickness)),
                px(style.thumb_length.max(0.)),
            );
            let bar = div()
                .opacity(if self.enabled { 1. } else { 0.45 })
                .rounded(px(style.thumb_radius.max(0.)))
                .bg(style.foreground.unwrap_or(colors.ctrl_strong_fill_default));
            root = root.child(match axis {
                ResizeAxis::Width => bar.w(short).h(long).max_h_full(),
                ResizeAxis::Height => bar.h(short).w(long).max_w_full(),
            });
        }
        #[cfg(feature = "test-support")]
        {
            root = root.relative().child(crate::anchor_bounds_tracker(key));
        }
        let info = NumericValue {
            name: self.name.or_else(|| {
                Some(match axis {
                    ResizeAxis::Width => "Resize width".into(),
                    ResizeAxis::Height => "Resize height".into(),
                })
            }),
            min: range.min,
            max: range.max,
            step: range.keyboard * range.units_per_pixel,
            value: Some(value),
            enabled: self.enabled,
        };
        let update = self.changed.clone().map(|f| {
            let update: UiEvent<f64> = Rc::new(move |next, w, cx| {
                if next != value {
                    f(next, w, cx)
                }
            });
            update
        });
        root = info
            .bind(root, gpui::Role::Splitter, update)
            .aria_orientation(match axis {
                ResizeAxis::Width => gpui::Orientation::Vertical,
                ResizeAxis::Height => gpui::Orientation::Horizontal,
            });
        if !self.enabled {
            return root;
        }
        let cursor = style.cursor.unwrap_or(match axis {
            ResizeAxis::Width => gpui::CursorStyle::ResizeLeftRight,
            ResizeAxis::Height => gpui::CursorStyle::ResizeUpDown,
        });
        root = root.cursor(cursor);
        let down = drag.clone();
        let keyboard = drag.clone();
        let change = self.changed.clone();
        root = click_target_with_focus(root, key, Some(focus.clone()), w, cx)
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                w.focus(&focus, cx);
                down.read(cx).set(Some((axis.position(ev.position), value)));
                cx.stop_propagation();
                w.refresh();
            })
            .on_key_down(move |ev, w, cx| {
                if keyboard.read(cx).get().is_some() {
                    return;
                }
                let Some(sign) = axis.direction(&ev.keystroke.key) else {
                    return;
                };
                let step = if ev.keystroke.modifiers.shift {
                    10.
                } else {
                    1.
                };
                let next = range.apply(value, sign * range.keyboard * step);
                if next != value
                    && let Some(f) = &change
                {
                    f(next, w, cx);
                }
                cx.stop_propagation();
            });
        super::interaction::capture_drag(
            root,
            drag,
            cursor,
            w,
            cx,
            move |(origin, initial), p, w, cx| {
                let next = range.resize(initial, f64::from(axis.position(p) - origin));
                if next != value
                    && let Some(f) = &self.changed
                {
                    f(next, w, cx);
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversed_drag_snaps_relative_to_origin_and_clamps() {
        let range = Range {
            min: 20.,
            max: 90.,
            reversed: true,
            increment: 5.,
            keyboard: 8.,
            units_per_pixel: 1.,
        };
        assert_eq!(range.resize(42., 8.), 37.);
        assert_eq!(range.resize(42., -80.), 90.);
        assert_eq!(range.resize(42., 80.), 20.);
        assert_eq!(ResizeAxis::Height.direction("right"), None);
        assert_eq!(ResizeAxis::Height.direction("up"), Some(-1.));
    }
}
