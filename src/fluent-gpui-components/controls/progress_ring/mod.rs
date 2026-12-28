use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, RenderOnce,
    Styled, Window, canvas, div, point, px,
};

use crate::controls::progress_bar::{ProgressStore, progress_unit};
use crate::motion::{Easing, FluentAnimator, MotionTween, anim_key, cubic_bezier};
use crate::theme::ActiveFluentTheme;

// Visual state codes matching `RING_*` enum in `flux_progress_record.c:204-209`.
const RING_INACTIVE: u32 = 0;
const RING_DETERMINATE: u32 = 1;
const RING_INDETERMINATE: u32 = 2;
const RING_DEFAULT_SIZE: f32 = 32.0;
const RING_LOOP_PERIOD_SECS: f64 = 2.0;

#[inline]
fn ring_ease(t: f32) -> f32 {
    cubic_bezier(progress_unit(t), 0.167, 0.167, 0.833, 1.0 - 0.167)
}

/// Exact port of `ring_determinate_trim` (`flux_progress_record.c:237-252`).
pub(crate) fn ring_determinate_trim(p: f32) -> f32 {
    const KEYS: [(f32, f32); 6] = [
        (0.0083333, 0.0001),
        (0.25, 0.25),
        (0.50, 0.50),
        (0.75, 0.75),
        (0.9833333, 0.9666667),
        (0.9916667, 1.0),
    ];
    if p < KEYS[0].0 {
        return 0.0001;
    }
    for i in 1..KEYS.len() {
        if p < KEYS[i].0 {
            let u = (p - KEYS[i - 1].0) / (KEYS[i].0 - KEYS[i - 1].0);
            return KEYS[i - 1].1 + (KEYS[i].1 - KEYS[i - 1].1) * ring_ease(u);
        }
    }
    1.0
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RingArc {
    pub from: f32,
    pub to: f32,
    pub rotation: f32,
    pub radius: f32,
    pub stroke: f32,
}

/// Exact port of `ring_indeterminate` (`flux_progress_record.c:227-235`).
pub(crate) fn eval_ring_indeterminate(phase: f64, size: f32) -> RingArc {
    let t = (phase.rem_euclid(RING_LOOP_PERIOD_SECS) / RING_LOOP_PERIOD_SECS) as f32;
    let late = t >= 0.5;
    let e = ring_ease((if late { t - 0.5 } else { t }) / 0.5);
    RingArc {
        from: if late { 0.5 * e } else { 0.0 },
        to: if late { 0.5 } else { 0.5 * e },
        rotation: (if late { 450.0 } else { 0.0 }) + 450.0 * e,
        radius: 35.0 * size / 80.0,
        stroke: 7.5 * size / 80.0,
    }
}

/// Exact port of `ring_determinate` tween update (`flux_progress_record.c:256-270`):
/// - Decreases snap immediately (`target < current`).
/// - Increases play linearly with proportional duration `|delta| * 2.0s`.
pub(crate) fn step_ring_determinate_tween(
    tw: &mut MotionTween,
    target: f32,
    now: f64,
    animate: bool,
) -> (f32, bool) {
    if tw.initialized && target < tw.current {
        tw.current = target;
        tw.start = target;
        tw.target = target;
        tw.active = false;
    }
    let dur = if tw.initialized {
        ((target - tw.current).abs() as f64) * 2.0
    } else {
        0.0
    };
    tw.update(target, dur, now, Easing::Linear, animate)
}

/// Paint a round-capped circular arc (`XENT_STROKE_CAP_ROUND`) as a single seamless filled
/// annular sector with semicircular endcaps so caps never show flat corners or seam artifacts.
pub(super) fn paint_round_arc(
    cx: f32,
    cy: f32,
    r: f32,
    sw: f32,
    start_deg: f32,
    sweep_deg: f32,
    color: Hsla,
    window: &mut Window,
) {
    if r < 1.0 || sw <= 0.0 || sweep_deg <= 0.01 || color.a <= 0.0 {
        return;
    }

    if sweep_deg >= 359.99 {
        let steps = 72usize;
        let mut pb = PathBuilder::stroke(px(sw));
        for i in 0..steps {
            let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
            let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
            if i == 0 {
                pb.move_to(pt);
            } else {
                pb.line_to(pt);
            }
        }
        pb.close();
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
        return;
    }

    let half = sw * 0.5;
    let r_out = r + half;
    let r_in = (r - half).max(0.0);
    let start_rad = start_deg.to_radians();
    let sweep_rad = sweep_deg.to_radians();
    let end_rad = start_rad + sweep_rad;

    let arc_steps = ((sweep_deg / 360.0) * 72.0).ceil().max(4.0) as usize;
    let cap_steps = 12usize;

    let mut pb = PathBuilder::fill();

    // 1. Outer arc: start_rad -> end_rad
    for i in 0..=arc_steps {
        let a = start_rad + (i as f32 / arc_steps as f32) * sweep_rad;
        let pt = point(px(cx + r_out * a.cos()), px(cy + r_out * a.sin()));
        if i == 0 {
            pb.move_to(pt);
        } else {
            pb.line_to(pt);
        }
    }

    // 2. End semicircular cap around `(cx + r*cos(end_rad), cy + r*sin(end_rad))`
    let end_cx = cx + r * end_rad.cos();
    let end_cy = cy + r * end_rad.sin();
    for j in 1..=cap_steps {
        let a = end_rad + (j as f32 / cap_steps as f32) * std::f32::consts::PI;
        pb.line_to(point(
            px(end_cx + half * a.cos()),
            px(end_cy + half * a.sin()),
        ));
    }

    // 3. Inner arc: end_rad -> start_rad
    for i in 1..=arc_steps {
        let a = end_rad - (i as f32 / arc_steps as f32) * sweep_rad;
        pb.line_to(point(px(cx + r_in * a.cos()), px(cy + r_in * a.sin())));
    }

    // 4. Start semicircular cap around `(cx + r*cos(start_rad), cy + r*sin(start_rad))`
    let start_cx = cx + r * start_rad.cos();
    let start_cy = cy + r * start_rad.sin();
    for j in 1..=cap_steps {
        let a =
            start_rad + std::f32::consts::PI + (j as f32 / cap_steps as f32) * std::f32::consts::PI;
        pb.line_to(point(
            px(start_cx + half * a.cos()),
            px(start_cy + half * a.sin()),
        ));
    }

    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// WinUI 3 `ProgressRing` ported 1-to-1 from
/// `vendor/fluxent/src/controls/draw/flux_progress_record.c:204-302` and
/// `vendor/fluxent/src/controls/factory/flux_factory.c:328-352`:
/// - Indeterminate: 2.0s dual-phase breathing arc rotating `900°` per cycle (`ring_indeterminate`).
/// - Determinate: immediate snap on decrease, proportional `|delta| * 2.0s` linear playback across
///   the 6-keyframe trim curve (`ring_determinate`).
/// - Round stroke caps (`XENT_STROKE_CAP_ROUND`), no background track circle in standard Light/Dark
///   themes, and `.active(bool)` support matching `inactive`.
#[derive(IntoElement)]
pub struct ProgressRing {
    accessible_name: Option<gpui::SharedString>,
    settings: Option<crate::TemplateSettingsHandle<ProgressRingTemplateSettings>>,
    id: ElementId,
    value: f32,
    min_value: f32,
    max_value: f32,
    indeterminate: bool,
    active: bool,
    size: f32,
    stroke_width: Option<f32>,
    color: Option<Hsla>,
    determinate_source: Option<crate::AnimatedVisualSource>,
    indeterminate_source: Option<crate::AnimatedVisualSource>,
}

impl ProgressRing {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<ProgressRingTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new() -> Self {
        Self {
            settings: None,
            accessible_name: None,
            id: ElementId::Name("fluent-progress-ring".into()),
            value: 0.0,
            min_value: 0.0,
            max_value: 1.0,
            indeterminate: true,
            active: true,
            size: RING_DEFAULT_SIZE,
            stroke_width: None,
            color: None,
            determinate_source: None,
            indeterminate_source: None,
        }
    }

    pub fn accessible_name(mut self, label: impl Into<gpui::SharedString>) -> Self {
        self.accessible_name = Some(label.into());
        self
    }
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn range(mut self, min_value: f32, max_value: f32) -> Self {
        self.min_value = min_value;
        self.max_value = max_value;
        self
    }

    pub fn min(mut self, min_value: f32) -> Self {
        self.min_value = min_value;
        self
    }

    pub fn max(mut self, max_value: f32) -> Self {
        self.max_value = max_value;
        self
    }

    /// Use WinUI's 0–100 range without changing the normalized range of existing callers.
    pub fn percentage(self, value: f32) -> Self {
        self.range(0., 100.).value(value)
    }

    pub fn fraction(&self) -> f32 {
        let span = self.max_value - self.min_value;
        if span > 0. {
            progress_unit((self.value - self.min_value) / span)
        } else {
            0.
        }
    }
    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self.indeterminate = false;
        self
    }

    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn stroke_width(mut self, width: f32) -> Self {
        self.stroke_width = Some(width);
        self
    }

    pub fn determinate_source(mut self, source: crate::AnimatedVisualSource) -> Self {
        self.determinate_source = Some(source);
        self
    }
    pub fn indeterminate_source(mut self, source: crate::AnimatedVisualSource) -> Self {
        self.indeterminate_source = Some(source);
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl Default for ProgressRing {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for ProgressRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let stroke_color = self
            .color
            .unwrap_or_else(|| cx.fluent_theme().colors.accent_default);
        let size = self.size;
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let diameter = size * 0.1 + if size <= 40. { 1. } else { 0. };
        if let Some(settings) = &self.settings {
            settings.publish(
                key,
                ProgressRingTemplateSettings {
                    ellipse_diameter: diameter,
                    ellipse_offset: size * 0.5 - diameter,
                    max_side_length: size,
                    progress: self.fraction(),
                    indeterminate: self.indeterminate,
                },
                window,
            );
        }
        if !self.active {
            let store = ProgressStore::ensure(cx);
            store
                .rings
                .entry(key)
                .or_default()
                .vstate
                .update(RING_INACTIVE, now);
            return div().size(px(size)).flex_shrink_0().into_any_element();
        }

        let state = if self.indeterminate {
            RING_INDETERMINATE
        } else {
            RING_DETERMINATE
        };
        let target = self.fraction();
        let (arc, keep_animating, progress) = {
            let store = ProgressStore::ensure(cx);
            let entry = store.rings.entry(key).or_default();
            entry.vstate.update(state, now);
            // Exact `progress_ring_phase` (`flux_progress_record.c:215`): start initial cycle at 0.
            if entry.vstate.since < 0.0 {
                entry.vstate.since = now;
            }
            let phase = (now - entry.vstate.since).max(0.0);

            if state == RING_INDETERMINATE {
                let mut a = eval_ring_indeterminate(if animate { phase } else { 0.65 }, size);
                if let Some(sw) = self.stroke_width {
                    a.stroke = sw;
                }
                let duration = self
                    .indeterminate_source
                    .as_ref()
                    .map_or(1., |v| v.duration.as_secs_f64());
                let progress = if animate && duration > 0. {
                    (phase / duration).fract()
                } else {
                    0.5
                };
                (a, animate && duration > 0., progress)
            } else {
                let (shown, active) =
                    step_ring_determinate_tween(&mut entry.tween, target, now, animate);
                let a = RingArc {
                    from: 0.0,
                    to: ring_determinate_trim(shown),
                    rotation: 0.0,
                    radius: 14.16 * size / 32.0,
                    stroke: self.stroke_width.unwrap_or(2.655 * size / 32.0),
                };
                (a, active, f64::from(shown))
            }
        };

        if keep_animating {
            FluentAnimator::schedule_frame(window, cx);
        }

        let source = if self.indeterminate {
            self.indeterminate_source
        } else {
            self.determinate_source
        };
        let info = super::accessibility::NumericValue {
            name: self.accessible_name,
            enabled: true,
            min: self.min_value.into(),
            max: self.max_value.into(),
            value: (!self.indeterminate).then_some(self.value.into()),
            step: 0.,
        };
        let node = info
            .bind(gpui::div().id(self.id), gpui::Role::ProgressIndicator, None)
            .flex_shrink_0();
        let node = node.size(px(size));
        if let Some(source) = source.filter(|s| s.valid()) {
            return node
                .child(source.draw(
                    crate::AnimatedVisualFrame {
                        progress,
                        size: gpui::size(px(size), px(size)),
                        foreground: stroke_color,
                    },
                    crate::ImageStretch::Uniform,
                    window,
                    cx,
                ))
                .into_any_element();
        }
        node.child(
            canvas(
                |_bounds, _window, _cx| (),
                move |bounds, _, window, _cx| {
                    let bw = f32::from(bounds.size.width);
                    let bh = f32::from(bounds.size.height);
                    let cx_pt = f32::from(bounds.origin.x) + bw * 0.5;
                    let cy_pt = f32::from(bounds.origin.y) + bh * 0.5;
                    let max_r = (bw.min(bh) - arc.stroke) * 0.5;
                    let r = arc.radius.min(max_r);
                    let sweep_deg = (arc.to - arc.from) * 360.0;
                    let start_deg = arc.from * 360.0 + arc.rotation - 90.0;
                    paint_round_arc(
                        cx_pt,
                        cy_pt,
                        r,
                        arc.stroke,
                        start_deg,
                        sweep_deg,
                        stroke_color,
                        window,
                    );
                },
            )
            .size(px(size))
            .flex_shrink_0(),
        )
        .into_any_element()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressRingTemplateSettings {
    pub ellipse_diameter: f32,
    pub ellipse_offset: f32,
    pub max_side_length: f32,
    pub progress: f32,
    pub indeterminate: bool,
}

pub fn progress_ring() -> ProgressRing {
    ProgressRing::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_ring_indeterminate_and_determinate_match_fluxent() {
        let a0 = eval_ring_indeterminate(0.0, 32.0);
        assert!((a0.from - 0.0).abs() < 1e-5);
        assert!((a0.to - 0.0).abs() < 1e-5);
        assert!((a0.rotation - 0.0).abs() < 1e-5);
        assert!((a0.radius - 14.0).abs() < 1e-4);
        assert!((a0.stroke - 3.0).abs() < 1e-4);

        let a_mid = eval_ring_indeterminate(1.0, 32.0);
        assert!((a_mid.from - 0.0).abs() < 1e-5);
        assert!((a_mid.to - 0.5).abs() < 1e-5);
        assert!((a_mid.rotation - 450.0).abs() < 1e-4);

        assert!((ring_determinate_trim(0.0) - 0.0001).abs() < 1e-6);
        assert!((ring_determinate_trim(0.5) - 0.5).abs() < 1e-4);
        assert!((ring_determinate_trim(1.0) - 1.0).abs() < 1e-6);

        // Determinate tween increases linearly at 0.5/s and snaps immediately on decrease.
        let mut tw = MotionTween::default();
        let (v0, act0) = step_ring_determinate_tween(&mut tw, 0.2, 0.0, true);
        assert!((v0 - 0.2).abs() < 1e-6);
        assert!(!act0);

        let (v1, act1) = step_ring_determinate_tween(&mut tw, 0.7, 1.0, true);
        assert!((v1 - 0.2).abs() < 1e-5);
        assert!(act1);
        let (v_mid, act_mid) = step_ring_determinate_tween(&mut tw, 0.7, 1.5, true);
        assert!((v_mid - 0.45).abs() < 1e-3);
        assert!(act_mid);
        let (v_done, act_done) = step_ring_determinate_tween(&mut tw, 0.7, 2.0, true);
        assert!((v_done - 0.7).abs() < 1e-5);
        assert!(!act_done);

        // Decrease snaps immediately (`flux_progress_record.c:265`).
        let (v_dec, act_dec) = step_ring_determinate_tween(&mut tw, 0.3, 2.5, true);
        assert!((v_dec - 0.3).abs() < 1e-6);
        assert!(!act_dec);
    }
}
