use std::collections::HashMap;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, ElementId, Global, Hsla, IntoElement,
    PathBuilder, RenderOnce, Styled, Window, canvas, div, point, px, quad,
};

use crate::motion::{
    ColorTween, Easing, FluentAnimator, MotionTween, anim_key, clamp01, cubic_bezier,
};
use crate::theme::ActiveFluentTheme;

/// Progress bar visual state matching `FluxProgressState` (`flux_progress_data.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressState {
    #[default]
    Normal,
    Paused,
    Error,
}

// Visual state codes matching `PB_*` enum in `flux_progress_record.c:18-26`.
const PB_DETERMINATE: u32 = 0;
const PB_PAUSED: u32 = 1;
const PB_ERROR: u32 = 2;
const PB_INDETERMINATE: u32 = 3;
const PB_IND_PAUSED: u32 = 4;
const PB_IND_ERROR: u32 = 5;

const PB_BAR_HEIGHT: f32 = 3.0;
const PB_BAR_RADIUS: f32 = 1.5;
const PB_REPOSITION_SECS: f64 = 0.367;
const PB_COLOR_TWEEN_SECS: f64 = 0.167;
const PB_TRACK_FADE_SECS: f64 = 0.167;
const PB_HOLD_SECS: f64 = 0.75;
const PB_INDET_RESUME_SECS: f64 = 0.5;
const PB_INDET_EXIT_SECS: f64 = 0.333;
const PB_LOOP_PERIOD_SECS: f64 = 2.0;

// Visual state codes matching `RING_*` enum in `flux_progress_record.c:204-209`.
const RING_INACTIVE: u32 = 0;
const RING_DETERMINATE: u32 = 1;
const RING_INDETERMINATE: u32 = 2;
const RING_DEFAULT_SIZE: f32 = 32.0;
const RING_LOOP_PERIOD_SECS: f64 = 2.0;

/// Exact port of `FluxVisualState` (`flux_rec_chrome.c:8-19`).
/// Initialized with `since = -1e9` so controls mounted in a resting state (such as
/// `PB_IND_PAUSED` / `PB_IND_ERROR`) do not play spurious transition animations on first frame.
#[derive(Clone, Copy, Debug, Default)]
struct VisualState {
    initialized: bool,
    state: u32,
    prev: u32,
    since: f64,
}

impl VisualState {
    fn update(&mut self, state: u32, now: f64) -> (u32, f64) {
        if !self.initialized {
            self.initialized = true;
            self.state = state;
            self.prev = state;
            self.since = -1e9;
        } else if self.state != state {
            self.prev = self.state;
            self.state = state;
            self.since = now;
        }
        (self.prev, (now - self.since).max(0.0))
    }
}

#[derive(Default)]
struct ProgressBarEntry {
    vstate: VisualState,
    color: ColorTween,
    repo_init: bool,
    repo_target_pct: f32,
    repo_start_delta: f32,
    repo_start_time: f64,
}

#[derive(Default)]
struct ProgressRingEntry {
    vstate: VisualState,
    tween: MotionTween,
}

#[derive(Default)]
struct ProgressStore {
    bars: HashMap<u64, ProgressBarEntry>,
    rings: HashMap<u64, ProgressRingEntry>,
}

impl Global for ProgressStore {}

impl ProgressStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }
}

#[inline]
fn progress_unit(value: f32) -> f32 {
    clamp01(value)
}

/// Exact port of `progress_hold_offset` (`flux_progress_record.c:108-113`).
pub(crate) fn progress_hold_offset(age: f64) -> f32 {
    if age < 0.167 {
        0.996 * cubic_bezier((age / 0.167) as f32, 1.0, 1.0, 0.0, 1.0)
    } else if age >= PB_HOLD_SECS {
        0.0
    } else {
        let u = ((age - 0.167) / (PB_HOLD_SECS - 0.167)) as f32;
        -0.9 * (1.0 - cubic_bezier(u, 0.0, 0.0, 0.0, 1.0))
    }
}

/// Exact port of `progress_loop` dual-bar normalized `(left_frac, width_frac)` spans
/// (`flux_progress_record.c:56-66`).
pub(crate) fn progress_indeterminate_spans(phase: f64) -> [(f32, f32); 2] {
    let p = phase.rem_euclid(PB_LOOP_PERIOD_SECS);
    let t1 = cubic_bezier(progress_unit((p / 1.5) as f32), 0.4, 0.0, 0.6, 1.0);
    let t2 = cubic_bezier(
        progress_unit(((p - 0.75) / 1.25) as f32),
        0.4,
        0.0,
        0.6,
        1.0,
    );
    [
        (0.4 * (-1.0 + 4.0 * t1), 0.4),
        (0.6 * (-1.5 + 3.16 * t2), 0.6),
    ]
}

/// Exact port of `progress_reposition` (`flux_progress_record.c:122-139`), evaluated in normalized
/// width fractions so layout resize does not trigger spurious value-change slides.
pub(crate) fn eval_progress_reposition(
    entry_init: &mut bool,
    target_pct: &mut f32,
    start_delta: &mut f32,
    start_time: &mut f64,
    pct: f32,
    state: u32,
    now: f64,
    animate: bool,
) -> (f32, bool) {
    if !*entry_init {
        *entry_init = true;
        *target_pct = pct;
        *start_delta = 0.0;
        *start_time = now;
        return (0.0, false);
    }
    if (pct - *target_pct).abs() > 1e-6 {
        *start_delta = if state == PB_PAUSED || !animate {
            0.0
        } else {
            *target_pct - pct
        };
        *start_time = now;
        *target_pct = pct;
    }
    if !animate || *start_delta == 0.0 {
        return (0.0, false);
    }
    let elapsed = (now - *start_time).max(0.0);
    if elapsed >= PB_REPOSITION_SECS {
        return (0.0, false);
    }
    let prog = cubic_bezier((elapsed / PB_REPOSITION_SECS) as f32, 0.1, 0.9, 0.2, 1.0);
    (*start_delta * (1.0 - prog), true)
}

#[derive(Clone, Copy)]
enum BarPaintPlan {
    IndeterminateExit {
        left_frac: f32,
        width_frac: f32,
        color: Hsla,
    },
    IndeterminateLoop {
        spans: [(f32, f32); 2],
        color: Hsla,
    },
    Hold {
        offset_frac: f32,
        color: Hsla,
    },
    Determinate {
        pct: f32,
        shift_frac: f32,
        track_color: Hsla,
        fill_color: Hsla,
    },
}

/// WinUI 3 `ProgressBar` ported 1-to-1 from
/// `vendor/fluxent/src/controls/draw/flux_progress_record.c:12-203` and
/// `vendor/fluxent/src/controls/factory/flux_factory.c:287-326`:
/// - Dual-bar 2.0s indeterminate wave (`bezier(0.4, 0, 0.6, 1)`) + `0.333s`/`0.5s` resume from hold.
/// - `0.75s` indeterminate Pause/Error hold sweep (resting immediately when initially mounted).
/// - `0.367s` `(0.1, 0.9, 0.2, 1.0)` `RepositionThemeTransition` sliding bar on determinate value change
///   (instant snap while `Paused`).
/// - `0.167s` track opacity fade-in when switching from indeterminate to determinate.
/// - `0.167s` premultiplied linear-sRGB state color crossfade.
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    value: f32,
    min_value: f32,
    max_value: f32,
    indeterminate: bool,
    state: ProgressState,
    width: Option<f32>,
    padding: Edges<f32>,
    border_width: f32,
}

impl ProgressBar {
    /// Creates a `ProgressBar` with default range `0.0..=1.0`. Call `.range(0.0, 100.0)`
    /// (or `.min(...)` / `.max(...)`) to use percentage or arbitrary numeric bounds.
    pub fn new(value: f32) -> Self {
        Self {
            id: ElementId::Name("fluent-progress-bar".into()),
            value,
            min_value: 0.0,
            max_value: 1.0,
            indeterminate: false,
            state: ProgressState::Normal,
            width: None,
            padding: Edges::all(0.0),
            border_width: 0.0,
        }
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

    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn state(mut self, state: ProgressState) -> Self {
        self.state = state;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn padding(mut self, padding: Edges<f32>) -> Self {
        self.padding = padding;
        self
    }

    pub fn border_width(mut self, width: f32) -> Self {
        self.border_width = width.max(0.0);
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let state_code = match (self.indeterminate, self.state) {
            (false, ProgressState::Normal) => PB_DETERMINATE,
            (false, ProgressState::Paused) => PB_PAUSED,
            (false, ProgressState::Error) => PB_ERROR,
            (true, ProgressState::Normal) => PB_INDETERMINATE,
            (true, ProgressState::Paused) => PB_IND_PAUSED,
            (true, ProgressState::Error) => PB_IND_ERROR,
        };

        let target_fill = match self.state {
            ProgressState::Normal => colors.accent_default,
            ProgressState::Paused => colors.info_warning.icon_bg,
            ProgressState::Error => colors.info_error.icon_bg,
        };
        let fg_accent = colors.accent_default;
        let track_base = colors.ctrl_strong_stroke_default;
        let outline_color = colors.ctrl_stroke_default;

        let range = self.max_value - self.min_value;
        let pct = if range > 0.0 {
            progress_unit((self.value - self.min_value) / range)
        } else {
            0.0
        };

        let (plan, keep_animating) = {
            let store = ProgressStore::ensure(cx);
            let entry = store.bars.entry(key).or_default();
            let (prev_state, age) = entry.vstate.update(state_code, now);
            let (fill_color, color_active) = entry.color.update(
                target_fill,
                PB_COLOR_TWEEN_SECS,
                now,
                Easing::Linear,
                animate,
            );
            let mut active = color_active;

            let plan = if state_code == PB_INDETERMINATE {
                if animate {
                    active = true;
                }
                let from_hold = prev_state == PB_IND_PAUSED || prev_state == PB_IND_ERROR;
                if from_hold && age < PB_INDET_RESUME_SECS && animate {
                    let u = cubic_bezier(
                        progress_unit((age / PB_INDET_EXIT_SECS) as f32),
                        1.0,
                        0.0,
                        1.0,
                        1.0,
                    );
                    BarPaintPlan::IndeterminateExit {
                        left_frac: 1.2 * u,
                        width_frac: 0.6,
                        color: fg_accent,
                    }
                } else {
                    let since = if !animate {
                        0.75
                    } else if entry.vstate.since < 0.0 {
                        now.max(0.0)
                    } else {
                        (age - if from_hold { PB_INDET_RESUME_SECS } else { 0.0 }).max(0.0)
                    };
                    BarPaintPlan::IndeterminateLoop {
                        spans: progress_indeterminate_spans(since),
                        color: fg_accent,
                    }
                }
            } else if state_code > PB_INDETERMINATE {
                let offset_frac = if animate {
                    if age < PB_HOLD_SECS {
                        active = true;
                    }
                    progress_hold_offset(age)
                } else {
                    0.0
                };
                BarPaintPlan::Hold {
                    offset_frac,
                    color: fill_color,
                }
            } else {
                let (shift_frac, repo_active) = eval_progress_reposition(
                    &mut entry.repo_init,
                    &mut entry.repo_target_pct,
                    &mut entry.repo_start_delta,
                    &mut entry.repo_start_time,
                    pct,
                    state_code,
                    now,
                    animate,
                );
                if repo_active {
                    active = true;
                }
                let track_opacity =
                    if prev_state == PB_INDETERMINATE && animate && age < PB_TRACK_FADE_SECS {
                        active = true;
                        clamp01((age / PB_TRACK_FADE_SECS) as f32)
                    } else {
                        1.0
                    };
                BarPaintPlan::Determinate {
                    pct,
                    shift_frac,
                    track_color: track_base.opacity(track_opacity),
                    fill_color,
                }
            };

            (plan, active)
        };

        if keep_animating {
            FluentAnimator::schedule_frame(window, cx);
        }

        let padding = self.padding;
        let border_w = self.border_width;
        let total_h = PB_BAR_HEIGHT + padding.top + padding.bottom + 2.0 * border_w;

        let mut el = canvas(
            |_bounds, _window, _cx| (),
            move |bounds, _, window, _cx| {
                let bx = f32::from(bounds.origin.x);
                let by = f32::from(bounds.origin.y);
                let bw = f32::from(bounds.size.width);
                let bh = f32::from(bounds.size.height);
                if bw <= 0.0 || bh <= 0.0 {
                    return;
                }

                let border = border_w.min(bw.min(bh) * 0.5);
                if border > 0.0 {
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(PB_BAR_RADIUS)),
                        gpui::transparent_black(),
                        Edges::all(px(border)),
                        outline_color,
                        BorderStyle::Solid,
                    ));
                }

                let cx0 = bx + padding.left + border;
                let cy0 = by + padding.top + border;
                let cw = (bw - padding.left - padding.right - 2.0 * border).max(0.0);
                let ch = (bh - padding.top - padding.bottom - 2.0 * border).max(0.0);
                if cw <= 0.0 || ch <= 0.0 {
                    return;
                }

                let content = Bounds::from_corners(
                    point(px(cx0), px(cy0)),
                    point(px(cx0 + cw), px(cy0 + ch)),
                );
                let bar_y = cy0 + (ch - PB_BAR_HEIGHT) * 0.5;
                let paint_clipped_bars = |bars: &[(f32, f32)], color: Hsla, window: &mut Window| {
                    if color.a <= 0.0 {
                        return;
                    }
                    window.with_content_mask(Some(ContentMask { bounds: content }), |window| {
                        for &(x, w) in bars {
                            if w <= 0.0 {
                                continue;
                            }
                            window.paint_quad(quad(
                                Bounds::from_corners(
                                    point(px(cx0 + x), px(bar_y)),
                                    point(px(cx0 + x + w), px(bar_y + PB_BAR_HEIGHT)),
                                ),
                                Corners::all(px(PB_BAR_RADIUS)),
                                color,
                                Edges::default(),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                        }
                    });
                };

                match plan {
                    BarPaintPlan::IndeterminateExit {
                        left_frac,
                        width_frac,
                        color,
                    } => {
                        paint_clipped_bars(&[(cw * left_frac, cw * width_frac)], color, window);
                    }
                    BarPaintPlan::IndeterminateLoop { spans, color } => {
                        paint_clipped_bars(
                            &[
                                (cw * spans[0].0, cw * spans[0].1),
                                (cw * spans[1].0, cw * spans[1].1),
                            ],
                            color,
                            window,
                        );
                    }
                    BarPaintPlan::Hold { offset_frac, color } => {
                        paint_clipped_bars(&[(cw * offset_frac, cw)], color, window);
                    }
                    BarPaintPlan::Determinate {
                        pct,
                        shift_frac,
                        track_color,
                        fill_color,
                    } => {
                        let track_h = ch.min(1.0);
                        let track_y = cy0 + (ch - track_h) * 0.5;
                        if track_color.a > 0.0 {
                            window.paint_quad(quad(
                                Bounds::from_corners(
                                    point(px(cx0), px(track_y)),
                                    point(px(cx0 + cw), px(track_y + track_h)),
                                ),
                                Corners::all(px(0.5)),
                                track_color,
                                Edges::default(),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                        }
                        let fill_w = cw * pct;
                        if fill_w > 0.0 {
                            paint_clipped_bars(&[(cw * shift_frac, fill_w)], fill_color, window);
                        }
                    }
                }
            },
        )
        .h(px(total_h))
        .min_h(px(total_h))
        .flex_shrink_0();

        el = if let Some(w) = self.width {
            el.w(px(w)).max_w_full()
        } else {
            el.w_full()
        };
        el
    }
}

pub fn progress_bar(value: f32) -> ProgressBar {
    ProgressBar::new(value)
}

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
fn paint_round_arc(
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
    id: ElementId,
    value: f32,
    min_value: f32,
    max_value: f32,
    indeterminate: bool,
    active: bool,
    size: f32,
    stroke_width: Option<f32>,
    color: Option<Hsla>,
}

impl ProgressRing {
    pub fn new() -> Self {
        Self {
            id: ElementId::Name("fluent-progress-ring".into()),
            value: 0.0,
            min_value: 0.0,
            max_value: 1.0,
            indeterminate: true,
            active: true,
            size: RING_DEFAULT_SIZE,
            stroke_width: None,
            color: None,
        }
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
        let range = self.max_value - self.min_value;
        let target = if range > 0.0 {
            progress_unit((self.value - self.min_value) / range)
        } else {
            0.0
        };

        let (arc, keep_animating) = {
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
                (a, animate)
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
                (a, active)
            }
        };

        if keep_animating {
            FluentAnimator::schedule_frame(window, cx);
        }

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
        .flex_shrink_0()
        .into_any_element()
    }
}

pub fn progress_ring() -> ProgressRing {
    ProgressRing::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_state_starts_settled_at_minus_1e9_like_flux_rec_vstate() {
        let mut vs = VisualState::default();
        let (prev, age) = vs.update(PB_IND_PAUSED, 10.0);
        assert_eq!(prev, PB_IND_PAUSED);
        assert!(
            age > 1e8,
            "initial state must be settled (no intro hold sweep)"
        );

        let (prev2, age2) = vs.update(PB_IND_ERROR, 10.5);
        assert_eq!(prev2, PB_IND_PAUSED);
        assert!((age2 - 0.0).abs() < 1e-9);
    }

    #[test]
    fn progress_hold_offset_matches_fluxent_keyframes() {
        assert!((progress_hold_offset(0.0) - 0.0).abs() < 1e-4);
        assert!(progress_hold_offset(0.166) > 0.9);
        assert!(progress_hold_offset(0.167) < -0.89);
        assert!((progress_hold_offset(0.75) - 0.0).abs() < 1e-6);
        assert!((progress_hold_offset(10.0) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn progress_indeterminate_dual_bar_wave_matches_fluxent() {
        let s0 = progress_indeterminate_spans(0.0);
        assert!((s0[0].0 - (-0.4)).abs() < 1e-4);
        assert!((s0[0].1 - 0.4).abs() < 1e-6);
        assert!((s0[1].0 - (-0.9)).abs() < 1e-4);
        assert!((s0[1].1 - 0.6).abs() < 1e-6);

        let s15 = progress_indeterminate_spans(1.5);
        assert!((s15[0].0 - 1.2).abs() < 1e-4);
        assert!(s15[1].0 > -0.9 && s15[1].0 < 0.996);
    }

    #[test]
    fn progress_reposition_slides_on_normal_and_snaps_on_paused() {
        let (mut init, mut target, mut delta, mut t0) = (false, 0.0, 0.0, 0.0);
        let (s0, a0) = eval_progress_reposition(
            &mut init,
            &mut target,
            &mut delta,
            &mut t0,
            0.6,
            PB_DETERMINATE,
            1.0,
            true,
        );
        assert_eq!(s0, 0.0);
        assert!(!a0);

        // Increase 0.6 -> 0.8: shift starts at -0.2 and decays to 0 over 0.367s.
        let (s1, a1) = eval_progress_reposition(
            &mut init,
            &mut target,
            &mut delta,
            &mut t0,
            0.8,
            PB_DETERMINATE,
            2.0,
            true,
        );
        assert!((s1 - (-0.2)).abs() < 1e-5);
        assert!(a1);

        let (s_end, a_end) = eval_progress_reposition(
            &mut init,
            &mut target,
            &mut delta,
            &mut t0,
            0.8,
            PB_DETERMINATE,
            2.367,
            true,
        );
        assert_eq!(s_end, 0.0);
        assert!(!a_end);

        // Paused snaps immediately with zero shift (`flux_progress_record.c:128`).
        let (sp, ap) = eval_progress_reposition(
            &mut init,
            &mut target,
            &mut delta,
            &mut t0,
            0.3,
            PB_PAUSED,
            3.0,
            true,
        );
        assert_eq!(sp, 0.0);
        assert!(!ap);
    }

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
