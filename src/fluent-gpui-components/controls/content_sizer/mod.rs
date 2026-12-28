//! A controlled resize handle. Feed the reported width or height back into
//! the target element and the sizer on the next render.
use crate::{
    ActiveFluentTheme, anim_key,
    controls::{accessibility::NumericValue, callbacks::UiEvent, interaction::focus_target},
};
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    point, px,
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
    units_per_pixel: f64,
}
impl Range {
    fn resize(self, start: f64, delta: f64) -> f64 {
        let delta = if self.reversed { -delta } else { delta };
        (start + (delta / self.increment).round() * self.increment).clamp(self.min, self.max)
    }
}

#[derive(IntoElement)]
pub struct ContentSizer {
    id: ElementId,
    value: f64,
    range: Range,
    axis: ResizeAxis,
    thickness: f32,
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
            max: f64::INFINITY,
            reversed: false,
            increment: 1.,
            units_per_pixel: 1.,
        },
        axis: ResizeAxis::Width,
        thickness: 12.,
        enabled: true,
        name: None,
        changed: None,
    }
}
impl ContentSizer {
    pub(super) fn property(
        mut self,
        value: f64,
        min: f64,
        max: f64,
        units: f64,
        changed: Option<UiEvent<f64>>,
    ) -> Self {
        self.value = value;
        self.changed = changed;
        self.range.min = min;
        self.range.max = max;
        self.range.increment = units;
        self.range.units_per_pixel = units;
        self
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
    pub fn increment(mut self, step: f32) -> Self {
        self.range.increment = step.max(0.01).into();
        self
    }
    pub fn thickness(mut self, width: f32) -> Self {
        self.thickness = width.max(4.);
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
        let range = self.range;
        let value = self.value;
        let bar = div().rounded_full().bg(if !self.enabled {
            colors.text_disabled
        } else if start.is_some() {
            colors.accent_default
        } else {
            colors.text_secondary
        });
        let mut root = div()
            .id(self.id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.));
        root = match axis {
            ResizeAxis::Width => root
                .w(px(self.thickness))
                .h_full()
                .child(bar.w(px(3.)).h(px(28.)).max_h_full()),
            ResizeAxis::Height => root
                .h(px(self.thickness))
                .w_full()
                .child(bar.h(px(3.)).w(px(28.)).max_w_full()),
        };
        let info = NumericValue {
            name: self.name.or_else(|| {
                Some(match axis {
                    ResizeAxis::Width => "Resize width".into(),
                    ResizeAxis::Height => "Resize height".into(),
                })
            }),
            min: range.min,
            max: range.max,
            step: range.increment,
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
        root = match axis {
            ResizeAxis::Width => root.cursor_ew_resize(),
            ResizeAxis::Height => root.cursor_ns_resize(),
        };
        let down = drag.clone();
        let up = drag.clone();
        let change = self.changed.clone();
        let cancel = drag.clone();
        root = focus_target(root, key, Some(focus.clone()), w, cx)
            .hover(move |s| s.bg(colors.subtle_fill_secondary))
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                w.focus(&focus, cx);
                down.read(cx).set(Some((axis.position(ev.position), value)));
                cx.stop_propagation();
                w.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                if up.read(cx).take().is_some() {
                    w.refresh();
                }
            })
            .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                if cancel.read(cx).take().is_some() {
                    w.refresh();
                }
            })
            .on_key_down(move |ev, w, cx| {
                let Some(sign) = axis.direction(&ev.keystroke.key) else {
                    return;
                };
                let step = if ev.keystroke.modifiers.shift {
                    10.
                } else {
                    1.
                };
                let next = range.resize(value, sign * range.increment * step);
                if next != value
                    && let Some(f) = &change
                {
                    f(next, w, cx);
                }
                cx.stop_propagation();
            });
        if let Some((origin, initial)) = start {
            // Only while captured, keep receiving moves outside the narrow grip.
            let size = w.viewport_size();
            let layer = div().w(size.width).h(size.height).occlude();
            let layer = match axis {
                ResizeAxis::Width => layer.cursor_ew_resize(),
                ResizeAxis::Height => layer.cursor_ns_resize(),
            };
            let layer = layer.on_mouse_move(move |ev, w, cx| {
                if !ev.dragging() {
                    drag.read(cx).set(None);
                    w.refresh();
                    return;
                }
                if drag.read(cx).get().is_none() {
                    return;
                }
                let next = range.resize(
                    initial,
                    f64::from(axis.position(ev.position) - origin) * range.units_per_pixel,
                );
                if next != value
                    && let Some(f) = &self.changed
                {
                    f(next, w, cx);
                }
                cx.stop_propagation();
            });
            root = root.child(deferred(
                anchored().position(point(px(0.), px(0.))).child(layer),
            ));
        }
        root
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
            units_per_pixel: 1.,
        };
        assert_eq!(range.resize(42., 8.), 32.);
        assert_eq!(range.resize(42., -80.), 90.);
        assert_eq!(range.resize(42., 80.), 20.);
        assert_eq!(ResizeAxis::Height.direction("right"), None);
        assert_eq!(ResizeAxis::Height.direction("up"), Some(-1.));
    }
}
