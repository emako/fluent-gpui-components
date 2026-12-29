//! A range dial in the Toolkit's 200 × 200 design space. Angles increase
//! clockwise from twelve o'clock. Geometry and input share the same scale.
use crate::{
    ActiveFluentTheme, Easing, FluentAnimator, anchor_bounds_tracker, anim_key,
    controls::{
        accessibility::NumericValue,
        callbacks::UiEvent,
        interaction::{capture_drag, focus_target},
        motion_surface::build_transformed_rounded_rect,
        progress_ring::paint_round_arc,
    },
    fluent_text,
};
use gpui::{
    App, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    PathBuilder, Pixels, Point, RenderOnce, SharedString, Styled, Window, canvas, div, px,
};
use std::{cell::Cell, rc::Rc};

/// A band of ticks. Padding is measured inward from the outer circle.
#[derive(Clone, Copy, Debug)]
pub struct GaugeTicks {
    pub width: f32,
    pub length: f32,
    pub radius: f32,
    pub padding: f32,
    pub brush: Option<Hsla>,
}
impl Default for GaugeTicks {
    fn default() -> Self {
        Self {
            width: 2.,
            length: 6.,
            radius: 2.,
            padding: 24.,
            brush: None,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct GaugeNeedle {
    pub width: f32,
    pub length: f32,
    pub border_thickness: f32,
    pub brush: Option<Hsla>,
    pub border_brush: Option<Hsla>,
}
impl Default for GaugeNeedle {
    fn default() -> Self {
        Self {
            width: 5.,
            length: 58.,
            border_thickness: 1.,
            brush: None,
            border_brush: None,
        }
    }
}
/// Optional brush overrides follow the current theme when unset.
#[derive(Clone, Copy, Debug)]
pub struct GaugeFace {
    pub scale_width: f32,
    pub scale_padding: f32,
    pub scale_brush: Option<Hsla>,
    pub trail_brush: Option<Hsla>,
    pub ticks: GaugeTicks,
    pub scale_ticks: GaugeTicks,
    pub needle: GaugeNeedle,
    pub foreground: Option<Hsla>,
    pub unit_foreground: Option<Hsla>,
}
impl Default for GaugeFace {
    fn default() -> Self {
        Self {
            scale_width: 12.,
            scale_padding: 0.,
            scale_brush: None,
            trail_brush: None,
            ticks: GaugeTicks::default(),
            scale_ticks: GaugeTicks {
                width: 0.,
                length: 12.,
                padding: 0.,
                ..Default::default()
            },
            needle: GaugeNeedle::default(),
            foreground: None,
            unit_foreground: None,
        }
    }
}
#[derive(Clone, Copy)]
struct Scale {
    min: f32,
    max: f32,
    start: f32,
    sweep: f32,
    step: f32,
    small: f32,
    large: f32,
}
impl Scale {
    fn snap(self, v: f32) -> f32 {
        if self.step <= 0. || v <= self.min || v >= self.max {
            return v.clamp(self.min, self.max);
        }
        ((v / self.step).round() * self.step).clamp(self.min, self.max)
    }
    fn adjust(self, current: f32, requested: f32) -> f32 {
        if self.step > 0. && current == self.max && requested == self.max - self.step {
            return (((self.max / self.step).ceil() - 1.) * self.step).max(self.min);
        }
        self.snap(requested)
    }
    fn fraction(self, value: f32) -> f32 {
        ((value - self.min) / (self.max - self.min).max(f32::EPSILON)).clamp(0., 1.)
    }
    fn at(self, x: f32, y: f32) -> Option<f32> {
        if x.hypot(y) < 1. {
            return None;
        }
        let relative = (x.atan2(-y).to_degrees() - self.start).rem_euclid(360.);
        if relative > self.sweep + 0.0001 {
            return None;
        }
        Some(self.snap(self.min + (self.max - self.min) * relative / self.sweep))
    }
}

#[derive(IntoElement)]
pub struct RadialGauge {
    id: ElementId,
    value: f32,
    scale: Scale,
    size: f32,
    tick_spacing: f32,
    intervals: Option<usize>,
    unit: SharedString,
    face: GaugeFace,
    transition: std::time::Duration,
    format: Option<Rc<dyn Fn(f32) -> SharedString>>,
    changed: Option<UiEvent<f32>>,
    name: Option<SharedString>,
    enabled: bool,
    interactive: bool,
}
pub fn radial_gauge(id: impl Into<ElementId>, value: f32) -> RadialGauge {
    RadialGauge::new(id, value)
}
impl RadialGauge {
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value,
            scale: Scale {
                min: 0.,
                max: 100.,
                start: -150.,
                sweep: 300.,
                step: 0.,
                small: 1.,
                large: 10.,
            },
            size: 200.,
            tick_spacing: 15.,
            intervals: None,
            unit: "".into(),
            face: GaugeFace::default(),
            transition: std::time::Duration::ZERO,
            format: None,
            changed: None,
            name: None,
            enabled: true,
            interactive: true,
        }
    }
    pub fn range(mut self, min: f32, max: f32) -> Self {
        if min.is_finite() && max.is_finite() {
            self.scale.min = min;
            self.scale.max = max.max(min);
        }
        self
    }
    /// Degrees clockwise from the top. Equal endpoints describe a full circle.
    pub fn angles(mut self, minimum: f32, maximum: f32) -> Self {
        if minimum.is_finite() && maximum.is_finite() {
            self.scale.start = (minimum + 180.).rem_euclid(360.) - 180.;
            let sweep = (maximum - minimum).rem_euclid(360.);
            self.scale.sweep = if sweep == 0. { 360. } else { sweep };
        }
        self
    }
    /// Compatibility form, measured from the positive x axis.
    pub fn arc(self, start: f32, sweep: f32) -> Self {
        self.angles(start + 90., start + 90. + sweep.clamp(1., 360.))
    }
    pub fn value(&self) -> f32 {
        self.scale.snap(if self.value.is_finite() {
            self.value
        } else {
            self.scale.min
        })
    }
    pub fn value_angle(&self) -> f32 {
        self.scale.start + self.scale.fraction(self.value()) * self.scale.sweep
    }
    /// Zero selects continuous pointer input. Positive steps snap to value multiples.
    pub fn step(mut self, value: f32) -> Self {
        if value.is_finite() {
            self.scale.step = value.max(0.);
        }
        self
    }
    pub fn small_change(mut self, v: f32) -> Self {
        self.scale.small = v.max(0.);
        self
    }
    pub fn large_change(mut self, v: f32) -> Self {
        self.scale.large = v.max(0.);
        self
    }
    pub fn size(mut self, value: f32) -> Self {
        self.size = value.max(1.);
        self
    }
    /// Distance in value units between consecutive ticks. Zero hides the ticks.
    pub fn tick_spacing(mut self, value: f32) -> Self {
        self.tick_spacing = value.max(0.);
        self.intervals = None;
        self
    }
    /// Use an explicit number of equal intervals instead of value spacing.
    pub fn ticks(mut self, count: usize) -> Self {
        self.intervals = Some(count.min(3600));
        self
    }
    pub fn face(mut self, face: GaugeFace) -> Self {
        self.face = face;
        self
    }
    pub fn needle(mut self, needle: GaugeNeedle) -> Self {
        self.face.needle = needle;
        self
    }
    pub fn scale_width(mut self, width: f32) -> Self {
        self.face.scale_width = width;
        self
    }
    pub fn scale_padding(mut self, padding: f32) -> Self {
        self.face.scale_padding = padding;
        self
    }
    pub fn unit(mut self, value: impl Into<SharedString>) -> Self {
        self.unit = value.into();
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.face.trail_brush = Some(color);
        self.face.needle.brush = Some(color);
        self
    }
    /// The Toolkit sets needle rotation and trail synchronously. Opt in to
    /// a smoothed reading when visualizing a sparse telemetry stream.
    pub fn transition_duration(mut self, duration: std::time::Duration) -> Self {
        self.transition = duration;
        self
    }
    pub fn value_formatter<S: Into<SharedString>>(
        mut self,
        format: impl Fn(f32) -> S + 'static,
    ) -> Self {
        self.format = Some(Rc::new(move |v| format(v).into()));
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
    pub fn interactive(mut self, value: bool) -> Self {
        self.interactive = value;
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
        let value = self.value();
        let progress = FluentAnimator::step_scalar(
            key,
            scale.fraction(value),
            self.transition.as_secs_f64(),
            Easing::OutCubic,
            w,
            cx,
        );
        let c = cx.fluent_theme().colors.clone();
        let face = self.face;
        let d = self.size / 200.;
        let spacing = self.intervals.map_or(self.tick_spacing, |count| {
            if count == 0 {
                0.
            } else {
                (scale.max - scale.min) / count as f32
            }
        });
        let dial = canvas(
            |_, _, _| (),
            move |b, _, w, _| {
                let (x, y) = (f32::from(b.center().x), f32::from(b.center().y));
                let sw = face.scale_width.clamp(0., 200.);
                let r = (100. - face.scale_padding.max(0.) - sw / 2.).max(0.) * d;
                paint_round_arc(
                    x,
                    y,
                    r,
                    sw * d,
                    scale.start - 90.,
                    scale.sweep,
                    face.scale_brush.unwrap_or(c.subtle_fill_secondary),
                    w,
                );
                paint_round_arc(
                    x,
                    y,
                    r,
                    sw * d,
                    scale.start - 90.,
                    scale.sweep * progress,
                    face.trail_brush.unwrap_or(c.accent_tertiary),
                    w,
                );
                let mut mark =
                    |angle: f32, pad: f32, width: f32, length: f32, radius: f32, ink: Hsla| {
                        if width <= 0. || length <= 0. {
                            return;
                        }
                        let mut path = PathBuilder::fill();
                        build_transformed_rounded_rect(
                            &mut path,
                            gpui::Bounds::new(
                                gpui::point(x - width * d * 0.5, y + (pad - 100.) * d),
                                gpui::size(width * d, length * d),
                            ),
                            radius * d,
                            gpui::point(x, y),
                            gpui::size(1., 1.),
                            angle,
                            gpui::point(0., 0.),
                        );
                        if let Ok(path) = path.build() {
                            w.paint_path(path, ink);
                        }
                    };
                if spacing > 0. && spacing.is_finite() {
                    let count =
                        (((scale.max - scale.min) / spacing + 0.00001).floor() as usize).min(3600);
                    for k in 0..=count {
                        let angle = scale.start
                            + scale.fraction(scale.min + k as f32 * spacing) * scale.sweep;
                        for (band, offset) in
                            [(face.ticks, 0.), (face.scale_ticks, face.scale_padding)]
                        {
                            mark(
                                angle,
                                band.padding + offset,
                                band.width,
                                band.length,
                                band.radius,
                                band.brush.unwrap_or(c.text_tertiary),
                            );
                        }
                    }
                }
                let n = face.needle;
                if n.width > 0. && n.length > 0. {
                    let angle = scale.start + progress * scale.sweep;
                    let stroke = n.border_thickness.max(0.);
                    let mut paint = |delta: f32, color| {
                        mark(
                            angle,
                            100. - n.length - delta * 0.5,
                            n.width + delta,
                            n.length + delta,
                            (n.width + delta) * 0.5,
                            color,
                        )
                    };
                    if stroke > 0. {
                        paint(stroke, n.border_brush.unwrap_or(c.ctrl_solid_fill_default));
                    }
                    paint(-stroke, n.brush.unwrap_or(c.accent_tertiary));
                }
            },
        )
        .absolute()
        .inset_0();
        let step = scale.step.max(scale.small);
        let info = NumericValue {
            name: self.name,
            value: Some(value.into()),
            min: scale.min.into(),
            max: scale.max.into(),
            enabled: self.enabled,
            step: step.into(),
        };
        let changed = self
            .changed
            .filter(|_| self.interactive && scale.min < scale.max);
        let update = changed.clone().map(|f| {
            let cb: UiEvent<f64> = Rc::new(move |v, w, cx| f(scale.adjust(value, v as f32), w, cx));
            cb
        });
        let label = self
            .format
            .map_or_else(|| format!("{value:.0}").into(), |f| f(value));
        let mut labels = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2. * d))
            .child(
                fluent_text(label)
                    .size(18. * d)
                    .weight(FontWeight::SEMIBOLD)
                    .line_height(24. * d)
                    .color(face.foreground.unwrap_or(c.text_primary)),
            );
        if !self.unit.is_empty() {
            labels = labels.child(
                fluent_text(self.unit)
                    .size(14. * d)
                    .line_height(19. * d)
                    .color(face.unit_foreground.unwrap_or(c.text_secondary)),
            );
        }
        let root = div()
            .id(self.id)
            .relative()
            .size(px(self.size))
            .flex_none()
            .opacity(if self.enabled { 1. } else { 0.4 })
            .child(dial)
            .child(labels)
            .child(anchor_bounds_tracker(key));
        let root = info.bind(root, gpui::Role::Slider, update);
        let Some(change) = changed.filter(|_| self.enabled) else {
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
                let delta = p - bounds.center();
                if let Some(v) = scale.at(delta.x.into(), delta.y.into())
                    && v != value
                {
                    f(v, w, cx);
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
                let amount = if e.keystroke.modifiers.control {
                    scale.large.max(scale.step)
                } else {
                    step
                };
                let v = match e.keystroke.key.as_str() {
                    "left" | "down" => value - amount,
                    "right" | "up" => value + amount,
                    "home" => scale.min,
                    "end" => scale.max,
                    _ => return,
                };
                let next = scale.adjust(value, v);
                if next != value {
                    change(next, w, cx);
                }
                cx.stop_propagation();
            });
        capture_drag(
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
    fn zero_is_up_and_outside_angles_do_not_change_the_value() {
        assert_eq!(
            radial_gauge("snap", 121.).range(0., 240.).step(30.).value(),
            120.
        );
        let s = radial_gauge("g", 0.).range(20., 80.).scale;
        assert_eq!(s.at(0., -10.), Some(50.));
        assert_eq!(s.at(-0.1, 1.), None);
        assert_eq!(s.at(0.1, 1.), None);
        let uneven = radial_gauge("u", 0.).range(0., 10.).step(3.).scale;
        assert_eq!(uneven.adjust(10., 7.), 9.);
        assert_eq!(radial_gauge("g", 50.).angles(90., 90.).value_angle(), 270.);
    }
}
