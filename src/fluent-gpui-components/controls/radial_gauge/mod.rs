//! Animated dial with pointer and keyboard input.
use crate::{
    ActiveFluentTheme, Easing, FluentAnimator, anchor_bounds_tracker, anim_key,
    controls::{
        accessibility::NumericValue, callbacks::UiEvent, interaction::focus_target,
        progress_ring::paint_round_arc,
    },
    fluent_text,
};
use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, PathBuilder,
    Pixels, Point, RenderOnce, SharedString, Styled, Window, canvas, div, point, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
struct Scale {
    min: f32,
    max: f32,
    start: f32,
    sweep: f32,
    step: f32,
}
impl Scale {
    fn adjust(self, current: f32, requested: f32) -> f32 {
        if current == self.max && requested == self.max - self.step {
            let ticks = ((self.max - self.min) / self.step).ceil();
            return (self.min + (ticks - 1.) * self.step).max(self.min);
        }
        self.snap(requested)
    }
    fn snap(self, v: f32) -> f32 {
        if v >= self.max {
            return self.max;
        }
        (self.min + ((v - self.min) / self.step).round() * self.step).clamp(self.min, self.max)
    }
    fn at(self, x: f32, y: f32) -> f32 {
        let angle = (y.atan2(x).to_degrees() - self.start).rem_euclid(360.);
        let fraction = if angle > 180. + self.sweep * 0.5 {
            0.
        } else {
            (angle / self.sweep).min(1.)
        };
        self.snap(self.min + (self.max - self.min) * fraction)
    }
}
#[derive(IntoElement)]
pub struct RadialGauge {
    id: ElementId,
    value: f32,
    scale: Scale,
    size: f32,
    ticks: usize,
    unit: SharedString,
    color: Option<Hsla>,
    changed: Option<UiEvent<f32>>,
    name: Option<SharedString>,
    enabled: bool,
}
pub fn radial_gauge(id: impl Into<ElementId>, value: f32) -> RadialGauge {
    RadialGauge {
        id: id.into(),
        value,
        scale: Scale {
            min: 0.,
            max: 100.,
            start: 135.,
            sweep: 270.,
            step: 1.,
        },
        size: 184.,
        ticks: 10,
        unit: "".into(),
        color: None,
        changed: None,
        name: None,
        enabled: true,
    }
}
impl RadialGauge {
    pub fn range(mut self, min: f32, max: f32) -> Self {
        if !min.is_finite() || !max.is_finite() {
            return self;
        }
        self.scale.min = min;
        self.scale.max = max.max(min);
        self
    }
    /// Clockwise degrees from the positive x axis.
    pub fn arc(mut self, start: f32, sweep: f32) -> Self {
        self.scale.start = start;
        self.scale.sweep = sweep.clamp(1., 360.);
        self
    }
    pub fn step(mut self, value: f32) -> Self {
        self.scale.step = value.max(0.001);
        self
    }
    pub fn size(mut self, value: f32) -> Self {
        self.size = value.max(80.);
        self
    }
    pub fn ticks(mut self, value: usize) -> Self {
        self.ticks = value.min(360);
        self
    }
    pub fn unit(mut self, value: impl Into<SharedString>) -> Self {
        self.unit = value.into();
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for RadialGauge {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let scale = self.scale;
        let value = self.value.clamp(scale.min, scale.max);
        let fraction = (value - scale.min) / (scale.max - scale.min).max(f32::EPSILON);
        let progress = FluentAnimator::step_scalar(key, fraction, 0.18, Easing::OutCubic, w, cx);
        let colors = cx.fluent_theme().colors.clone();
        let ink = if self.enabled {
            self.color.unwrap_or(colors.accent_default)
        } else {
            colors.text_disabled
        };
        let r = self.size * 0.45;
        let dial = canvas(
            |_, _, _| (),
            move |b, _, w, _| {
                let (x, y) = (f32::from(b.center().x), f32::from(b.center().y));
                paint_round_arc(
                    x,
                    y,
                    r,
                    r * 0.095,
                    scale.start,
                    scale.sweep,
                    colors.subtle_fill_tertiary,
                    w,
                );
                paint_round_arc(
                    x,
                    y,
                    r,
                    r * 0.095,
                    scale.start,
                    progress * scale.sweep,
                    ink,
                    w,
                );
                let line =
                    |angle: f32, from: f32, to: f32, width: f32, color: Hsla, w: &mut Window| {
                        let (s, c) = angle.to_radians().sin_cos();
                        let p = |d: f32| point(px(x + r * c * d), px(y + r * s * d));
                        let mut path = PathBuilder::stroke(px(width));
                        path.move_to(p(from));
                        path.line_to(p(to));
                        if let Ok(path) = path.build() {
                            w.paint_path(path, color);
                        }
                    };
                if self.ticks > 0 {
                    for i in 0..=self.ticks {
                        line(
                            scale.start + scale.sweep * i as f32 / self.ticks as f32,
                            0.79,
                            0.88,
                            1.5,
                            colors.text_secondary,
                            w,
                        );
                    }
                }
                line(
                    scale.start + progress * scale.sweep,
                    -0.08,
                    0.75,
                    3.,
                    ink,
                    w,
                );
            },
        )
        .absolute()
        .inset_0();
        let info = NumericValue {
            name: self.name,
            value: Some(value.into()),
            min: scale.min.into(),
            max: scale.max.into(),
            enabled: self.enabled,
            step: scale.step.into(),
        };
        let update = self.changed.clone().map(|f| {
            let cb: UiEvent<f64> = Rc::new(move |v, w, cx| f(scale.adjust(value, v as f32), w, cx));
            cb
        });
        let root = div()
            .id(self.id)
            .relative()
            .size(px(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(dial)
            .child(div().size(px(r * 0.15)).rounded_full().bg(ink))
            .child(
                div()
                    .absolute()
                    .bottom(px(self.size * 0.09))
                    .child(fluent_text(format!("{} {}", value, self.unit)).size(self.size * 0.1)),
            )
            .child(anchor_bounds_tracker(key));
        let root = info.bind(root, gpui::Role::Slider, update);
        let Some(change) = self.changed.filter(|_| self.enabled) else {
            return root;
        };
        let focus = w
            .use_keyed_state(("gauge-focus", key), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let drag = w.use_keyed_state(("gauge-drag", key), cx, |_, _| Cell::new(None::<()>));
        let down = drag.clone();
        let f = change.clone();
        let set = move |p: Point<Pixels>, w: &mut Window, cx: &mut App| {
            if let Some(bounds) = FluentAnimator::anchor_bounds(key, cx) {
                let d = p - bounds.center();
                if d.x.abs() + d.y.abs() > px(4.) {
                    f(scale.at(d.x.into(), d.y.into()), w, cx);
                }
            }
        };
        let begin = set.clone();
        let root = focus_target(root, key, Some(focus.clone()), w, cx)
            .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                w.focus(&focus, cx);
                down.read(cx).set(Some(()));
                w.refresh();
                begin(e.position, w, cx);
                cx.stop_propagation();
            })
            .on_key_down(move |e, w, cx| {
                let v = match e.keystroke.key.as_str() {
                    "left" | "down" => value - scale.step,
                    "right" | "up" => value + scale.step,
                    "home" => scale.min,
                    "end" => scale.max,
                    _ => return,
                };
                change(scale.adjust(value, v), w, cx);
                cx.stop_propagation();
            });
        super::interaction::capture_drag(
            root,
            drag,
            gpui::CursorStyle::ClosedHand,
            w,
            cx,
            move |(), p, w, cx| set(p, w, cx),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dial_clamps_dead_zone_to_nearest_end() {
        let uneven = radial_gauge("uneven", 0.).range(0., 10.).step(3.).scale;
        assert_eq!(uneven.adjust(10., 7.), 9.);
        let s = radial_gauge("g", 0.).range(20., 80.).scale;
        assert_eq!(s.at(0., -1.), 50.);
        assert_eq!(s.at(-0.1, 1.), 20.);
        assert_eq!(s.at(0.1, 1.), 80.);
    }
}
