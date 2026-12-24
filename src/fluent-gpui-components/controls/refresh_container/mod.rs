mod visualizer;
use std::collections::HashMap;
use std::rc::Rc;
pub use visualizer::{RefreshVisualizer, RefreshVisualizerOrientation, refresh_visualizer};

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, Global, HitboxBehavior, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, PathBuilder, Pixels, RenderOnce, Styled, Window, canvas, div, point, px,
};

use crate::motion::{FluentAnimator, anim_key};
use crate::theme::ActiveFluentTheme;

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// Pull axis matching `FluxPullDirection` (`flux_refresh_internal.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PullDirection {
    #[default]
    TopToBottom,
    LeftToRight,
    RightToLeft,
    BottomToTop,
}

const REFRESH_PULL: f32 = 100.0;
const REFRESH_EXECUTION: f32 = 0.8;
const REFRESH_MIN_OPACITY: f32 = 0.4;
const REFRESH_PARALLAX: f32 = 0.5;
const REFRESH_EDGE: f32 = 1.0;
const REFRESH_PAN_THRESHOLD: f32 = 10.0;
const REFRESH_SPIN_SECS: f64 = 0.5;
const REFRESH_POP_SECS: f64 = 0.3;
const REFRESH_SETTLE_SECS: f64 = 0.1;
const REFRESH_PIXEL: f32 = 0.5;
const REFRESH_SCROLLBAR_ZONE: f32 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RefreshState {
    #[default]
    Idle,
    Peeking,
    Interacting,
    Pending,
    Refreshing,
}

#[derive(Clone, Copy)]
struct RefreshCfg {
    size: f32,
    thr: f32,
    dir: PullDirection,
}

#[derive(Clone, Copy)]
struct RefreshGlyph {
    direction: PullDirection,
    revealed: f32,
    angle: f32,
    scale: f32,
    color: Hsla,
}

struct RefreshPointer {
    start_x: f32,
    start_y: f32,
    origin_sx: f32,
    origin_sy: f32,
    active: bool,
}

struct RefreshRt {
    state: RefreshState,
    interaction_ratio: f32,
    interacting_for_refresh: bool,
    was_at_zero: bool,
    pull_tracking: bool,
    content_offset: f32,
    pointer: Option<RefreshPointer>,
    spin_start: f64,
    pop_start: f64,
    offset_from: f32,
    offset_to: f32,
    offset_start: f64,
    offset_animating: bool,
    applied: Option<bool>,
}

impl Default for RefreshRt {
    fn default() -> Self {
        Self {
            state: RefreshState::Idle,
            interaction_ratio: 0.0,
            interacting_for_refresh: false,
            was_at_zero: true,
            pull_tracking: false,
            content_offset: 0.0,
            pointer: None,
            spin_start: 0.0,
            pop_start: 0.0,
            offset_from: 0.0,
            offset_to: 0.0,
            offset_start: 0.0,
            offset_animating: false,
            applied: None,
        }
    }
}

struct RefreshStore {
    entries: HashMap<u64, RefreshRt>,
}

impl Default for RefreshStore {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl Global for RefreshStore {}

fn refresh_store(cx: &mut App) -> &mut RefreshStore {
    if !cx.has_global::<RefreshStore>() {
        cx.set_global(RefreshStore::default());
    }
    cx.global_mut::<RefreshStore>()
}

fn refresh_offset_sign(dir: PullDirection) -> f32 {
    match dir {
        PullDirection::BottomToTop | PullDirection::RightToLeft => -1.0,
        PullDirection::TopToBottom | PullDirection::LeftToRight => 1.0,
    }
}

fn refresh_start_angle(dir: PullDirection) -> f32 {
    match dir {
        PullDirection::LeftToRight => -std::f32::consts::FRAC_PI_2,
        PullDirection::RightToLeft => std::f32::consts::FRAC_PI_2,
        PullDirection::TopToBottom | PullDirection::BottomToTop => 0.0,
    }
}

fn refresh_armed_next(state: RefreshState, r: f32, zero: bool, thr: f32) -> RefreshState {
    match state {
        RefreshState::Idle => {
            if zero && r > thr {
                RefreshState::Pending
            } else if zero && r > 0.0 {
                RefreshState::Interacting
            } else if r > 0.0 {
                RefreshState::Peeking
            } else {
                state
            }
        }
        RefreshState::Interacting => {
            if r <= 0.0 {
                RefreshState::Idle
            } else if r > thr {
                RefreshState::Pending
            } else {
                state
            }
        }
        RefreshState::Pending => {
            if r <= 0.0 {
                RefreshState::Idle
            } else if r <= thr {
                RefreshState::Interacting
            } else {
                state
            }
        }
        RefreshState::Peeking | RefreshState::Refreshing => state,
    }
}

fn refresh_enter(rt: &mut RefreshRt, state: RefreshState, now: f64) {
    if rt.state == state {
        return;
    }
    rt.state = state;
    if state == RefreshState::Pending {
        rt.pop_start = now;
    } else if state == RefreshState::Refreshing {
        rt.spin_start = now;
    }
}

fn refresh_animate_offset(rt: &mut RefreshRt, target: f32, now: f64, animate: bool) {
    rt.offset_from = rt.content_offset;
    rt.offset_to = target;
    rt.offset_start = now;
    rt.offset_animating = animate && (rt.offset_from - target).abs() > 0.01;
    if !rt.offset_animating {
        rt.content_offset = target;
    }
}

fn refresh_begin(rt: &mut RefreshRt, now: f64, cfg: RefreshCfg, animate: bool) {
    rt.interacting_for_refresh = false;
    rt.pull_tracking = false;
    rt.pointer = None;
    refresh_enter(rt, RefreshState::Refreshing, now);
    refresh_animate_offset(
        rt,
        refresh_offset_sign(cfg.dir) * cfg.size * cfg.thr,
        now,
        animate,
    );
}

fn refresh_complete(rt: &mut RefreshRt, now: f64, animate: bool) {
    rt.interaction_ratio = 0.0;
    rt.was_at_zero = true;
    rt.interacting_for_refresh = false;
    rt.pull_tracking = false;
    rt.pointer = None;
    refresh_enter(rt, RefreshState::Idle, now);
    refresh_animate_offset(rt, 0.0, now, animate);
}

fn refresh_on_ratio(rt: &mut RefreshRt, r: f32, cfg: RefreshCfg, now: f64) {
    let r = r.clamp(0.0, 1.0);
    if rt.interacting_for_refresh {
        let next = refresh_armed_next(rt.state, r, rt.was_at_zero, cfg.thr);
        refresh_enter(rt, next, now);
    } else if rt.state != RefreshState::Refreshing {
        let next = if r > 0.0 {
            RefreshState::Peeking
        } else {
            RefreshState::Idle
        };
        refresh_enter(rt, next, now);
    }
    rt.interaction_ratio = r;
    rt.was_at_zero = r == 0.0;
    rt.offset_animating = false;
    rt.content_offset = refresh_offset_sign(cfg.dir) * cfg.size * r;
}

fn refresh_on_lift(rt: &mut RefreshRt, now: f64, cfg: RefreshCfg, animate: bool) -> bool {
    let state = rt.state;
    rt.interacting_for_refresh = false;
    rt.pull_tracking = false;
    if state == RefreshState::Pending {
        refresh_begin(rt, now, cfg, animate);
        true
    } else if state != RefreshState::Refreshing {
        refresh_complete(rt, now, animate);
        false
    } else {
        false
    }
}

fn refresh_sync(rt: &mut RefreshRt, refreshing: bool, now: f64, cfg: RefreshCfg, animate: bool) {
    if rt.applied == Some(refreshing) {
        return;
    }
    let prev = rt.applied;
    rt.applied = Some(refreshing);
    if prev.is_none() && !refreshing {
        return;
    }
    if refreshing {
        if rt.state != RefreshState::Refreshing {
            refresh_begin(rt, now, cfg, animate);
        }
    } else if rt.state == RefreshState::Refreshing {
        refresh_complete(rt, now, animate);
    }
}

fn refresh_step(rt: &mut RefreshRt, now: f64, animate: bool) -> bool {
    if rt.offset_animating {
        let t = if animate {
            ((now - rt.offset_start) / REFRESH_SETTLE_SECS).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        rt.content_offset = rt.offset_from + (rt.offset_to - rt.offset_from) * t;
        rt.offset_animating = t < 1.0;
    }
    let spinning = rt.state == RefreshState::Refreshing && animate;
    let popping =
        rt.state == RefreshState::Pending && animate && (now - rt.pop_start) < REFRESH_POP_SECS;
    rt.offset_animating || spinning || popping
}

fn refresh_pop_scale(t: f32) -> f32 {
    if t < 0.5 {
        1.0 + 0.5 * (t / 0.5)
    } else {
        1.5 - 0.5 * ((t - 0.5) / 0.5)
    }
}

fn refresh_glyph_angle(
    state: RefreshState,
    ratio: f32,
    thr: f32,
    start: f32,
    spin_elapsed: f64,
) -> f32 {
    if state == RefreshState::Refreshing {
        let frac = (spin_elapsed.max(0.0) % REFRESH_SPIN_SECS) / REFRESH_SPIN_SECS;
        start + frac as f32 * std::f32::consts::TAU
    } else {
        let denom = if thr > 0.0 { thr } else { REFRESH_EXECUTION };
        start + std::f32::consts::TAU * (ratio.clamp(0.0, denom) / denom)
    }
}

fn refresh_reveal(state: RefreshState, ratio: f32, thr: f32) -> f32 {
    if state == RefreshState::Refreshing {
        thr
    } else {
        ratio.clamp(0.0, 1.0)
    }
}

fn refresh_glyph_opacity(state: RefreshState) -> f32 {
    match state {
        RefreshState::Peeking | RefreshState::Pending | RefreshState::Refreshing => 1.0,
        RefreshState::Idle | RefreshState::Interacting => REFRESH_MIN_OPACITY,
    }
}

fn refresh_visual(
    rt: &RefreshRt,
    now: f64,
    cfg: RefreshCfg,
    animate: bool,
    color: Hsla,
) -> RefreshGlyph {
    let revealed = refresh_reveal(rt.state, rt.interaction_ratio, cfg.thr) * cfg.size;
    let spin_elapsed = if rt.state == RefreshState::Refreshing && animate {
        now - rt.spin_start
    } else {
        0.0
    };
    let scale = if rt.state == RefreshState::Pending && animate {
        let t = ((now - rt.pop_start) / REFRESH_POP_SECS) as f32;
        if (0.0..1.0).contains(&t) {
            refresh_pop_scale(t)
        } else {
            1.0
        }
    } else {
        1.0
    };
    let mut color = color;
    color.a *= refresh_glyph_opacity(rt.state);
    RefreshGlyph {
        direction: cfg.dir,
        revealed,
        angle: refresh_glyph_angle(
            rt.state,
            rt.interaction_ratio,
            cfg.thr,
            refresh_start_angle(cfg.dir),
            spin_elapsed,
        ),
        scale,
        color,
    }
}

fn refresh_translation(dir: PullDirection, offset: f32) -> (f32, f32) {
    match dir {
        PullDirection::LeftToRight | PullDirection::RightToLeft => (offset, 0.0),
        PullDirection::TopToBottom | PullDirection::BottomToTop => (0.0, offset),
    }
}

fn refresh_glyph_center(
    dir: PullDirection,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    revealed: f32,
) -> (f32, f32) {
    let mid_x = x + w * 0.5;
    let mid_y = y + h * 0.5;
    let travel = revealed * REFRESH_PARALLAX;
    match dir {
        PullDirection::TopToBottom => (mid_x, y + travel),
        PullDirection::BottomToTop => (mid_x, y + h - travel),
        PullDirection::LeftToRight => (x + travel, mid_y),
        PullDirection::RightToLeft => (x + w - travel, mid_y),
    }
}

fn refresh_overpull(dir: PullDirection, new_sx: f32, new_sy: f32, max_x: f32, max_y: f32) -> f32 {
    match dir {
        PullDirection::TopToBottom => {
            if new_sy < 0.0 {
                -new_sy
            } else {
                0.0
            }
        }
        PullDirection::BottomToTop => {
            if new_sy > max_y {
                new_sy - max_y
            } else {
                0.0
            }
        }
        PullDirection::LeftToRight => {
            if new_sx < 0.0 {
                -new_sx
            } else {
                0.0
            }
        }
        PullDirection::RightToLeft => {
            if new_sx > max_x {
                new_sx - max_x
            } else {
                0.0
            }
        }
    }
}

fn refresh_at_edge(dir: PullDirection, sx: f32, sy: f32, max_x: f32, max_y: f32) -> bool {
    match dir {
        PullDirection::TopToBottom => sy < REFRESH_EDGE,
        PullDirection::BottomToTop => sy > max_y - REFRESH_EDGE,
        PullDirection::LeftToRight => sx < REFRESH_EDGE,
        PullDirection::RightToLeft => sx > max_x - REFRESH_EDGE,
    }
}

fn refresh_on_scrollbar(
    dir: PullDirection,
    bounds: Bounds<Pixels>,
    pos_x: f32,
    pos_y: f32,
) -> bool {
    let left = f32::from(bounds.origin.x);
    let top = f32::from(bounds.origin.y);
    let right = f32::from(bounds.right());
    let bottom = f32::from(bounds.bottom());
    match dir {
        PullDirection::LeftToRight | PullDirection::RightToLeft => {
            pos_y >= top && bottom - pos_y < REFRESH_SCROLLBAR_ZONE
        }
        PullDirection::TopToBottom | PullDirection::BottomToTop => {
            pos_x >= left && right - pos_x < REFRESH_SCROLLBAR_ZONE
        }
    }
}

/// `(scroll_x, scroll_y, max_x, max_y)` for a `ListView` viewport id `{list}-scroll`.
fn refresh_scroll_extents(key: Option<u64>, cx: &App) -> Option<(f32, f32, f32, f32)> {
    let key = key?;
    let entry = FluentAnimator::global(cx).scrolls.get(&key)?;
    let off = entry.handle.offset();
    let max = entry.handle.max_offset();
    Some((
        (-f32::from(off.x)).max(0.0),
        (-f32::from(off.y)).max(0.0),
        f32::from(max.x).max(0.0),
        f32::from(max.y).max(0.0),
    ))
}

fn refresh_list_scroll_key(list_id: &ElementId) -> u64 {
    anim_key(&ElementId::Name(format!("{list_id}-scroll").into()))
}

fn paint_refresh_glyph(window: &mut Window, bounds: Bounds<Pixels>, glyph: RefreshGlyph) {
    if glyph.revealed <= REFRESH_PIXEL || glyph.color.a <= 0.001 {
        return;
    }
    let x = f32::from(bounds.origin.x);
    let y = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let (cx, cy) = refresh_glyph_center(glyph.direction, x, y, w, h, glyph.revealed);
    let angle = glyph.angle;
    let scale = glyph.scale;
    let map = |lx: f32, ly: f32| {
        let c = scale * angle.cos();
        let s = scale * angle.sin();
        point(px(cx + c * lx - s * ly), px(cy + s * lx + c * ly))
    };

    // Upright Segoe Fluent "Refresh" (`E72C`): ring opening at the top, arrow pointing right.
    let end = -std::f32::consts::FRAC_PI_2;
    let start = end - (std::f32::consts::TAU - 1.15);
    let ring_end = end - 0.08;
    let r_out = 7.5;
    let r_in = 5.05;
    let n = 26i32;
    let mut pb = PathBuilder::fill();
    for i in 0..n {
        let t0 = i as f32 / n as f32;
        let t1 = (i + 1) as f32 / n as f32;
        let a0 = start + (ring_end - start) * t0;
        let a1 = start + (ring_end - start) * t1;
        pb.move_to(map(a0.cos() * r_out, a0.sin() * r_out));
        pb.line_to(map(a1.cos() * r_out, a1.sin() * r_out));
        pb.line_to(map(a1.cos() * r_in, a1.sin() * r_in));
        pb.line_to(map(a0.cos() * r_in, a0.sin() * r_in));
        pb.close();
    }
    let mid = (r_out + r_in) * 0.5;
    let tx = -end.sin();
    let ty = end.cos();
    let nx = end.cos();
    let ny = end.sin();
    let tip = 5.4;
    let flare = (r_out - r_in) * 0.5 + 2.6;
    let back = 0.4;
    pb.move_to(map(nx * mid + tx * tip, ny * mid + ty * tip));
    pb.line_to(map(
        nx * (mid + flare) - tx * back,
        ny * (mid + flare) - ty * back,
    ));
    pb.line_to(map(
        nx * (mid - flare) - tx * back,
        ny * (mid - flare) - ty * back,
    ));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, glyph.color);
    }
}

#[derive(Clone, Default)]
pub struct RefreshHandle {
    state: Rc<std::cell::Cell<RefreshState>>,
    queued: Rc<std::cell::Cell<bool>>,
    outstanding: Rc<std::cell::Cell<usize>>,
}
impl RefreshHandle {
    pub fn state(&self) -> RefreshState {
        self.state.get()
    }
    pub fn request_refresh(&self, w: &mut Window) -> bool {
        if self.is_refreshing() {
            return false;
        }
        self.queued.set(true);
        w.refresh();
        true
    }
    pub fn is_refreshing(&self) -> bool {
        self.queued.get() || self.outstanding.get() > 0
    }
    fn dispatch(&self, handler: &Option<Requested>, w: &mut Window, cx: &mut App) {
        if !self.queued.replace(false) {
            return;
        }
        let request = RefreshRequest(self.clone());
        let initial = request.get_deferral();
        if let Some(cb) = handler {
            cb(&request, w, cx)
        }
        initial.complete(w);
    }
}
pub struct RefreshRequest(RefreshHandle);
impl RefreshRequest {
    pub fn get_deferral(&self) -> RefreshDeferral {
        self.0.outstanding.set(self.0.outstanding.get() + 1);
        RefreshDeferral(self.0.outstanding.clone())
    }
}
#[must_use = "retain until the refresh operation has finished"]
pub struct RefreshDeferral(Rc<std::cell::Cell<usize>>);
impl Drop for RefreshDeferral {
    fn drop(&mut self) {
        self.0.set(self.0.get().saturating_sub(1));
    }
}
impl RefreshDeferral {
    pub fn complete(self, w: &mut Window) {
        drop(self);
        w.refresh()
    }
}
type Requested = Rc<dyn Fn(&RefreshRequest, &mut Window, &mut App)>;

/// WinUI 3 `RefreshContainer` / `PullToRefresh`.
///
/// Ported from `vendor/fluxent`:
/// - `src/controls/behavior/flux_refresh.c` (idle / peeking / interacting / pending / refreshing,
///   100ms linear settle, 300ms threshold pop, 500ms spin)
/// - `src/controls/draw/flux_container_record.c` (`flux_rec_refresh_overlay`: parallax 0.5,
///   indicator travels with the pull, opacity 0.4 until peeking / pending / refreshing)
/// - `src/input/flux_input_scroll.c` (mouse pull only once the linked scroll is already on the
///   pull edge, after a 10px drag)
#[derive(IntoElement)]
pub struct RefreshContainer {
    id: ElementId,
    height: f32,
    refreshing: bool,
    direction: PullDirection,
    visualizer_size: f32,
    threshold_ratio: f32,
    scroll_list: Option<ElementId>,
    content: Option<AnyElement>,
    on_refresh: Option<ClickCallback>,
    handle: Option<RefreshHandle>,
    requested: Option<Requested>,
    feedback: Option<RefreshVisualizer>,
    visualizer: Option<Box<dyn FnOnce(RefreshState, f32) -> AnyElement>>,
}

impl RefreshContainer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            height: 360.0,
            refreshing: false,
            direction: PullDirection::TopToBottom,
            visualizer_size: REFRESH_PULL,
            threshold_ratio: REFRESH_EXECUTION,
            scroll_list: None,
            content: None,
            on_refresh: None,
            handle: None,
            requested: None,
            feedback: None,
            visualizer: None,
        }
    }

    pub fn handle(mut self, h: RefreshHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn on_refresh_requested(
        mut self,
        f: impl Fn(&RefreshRequest, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.requested = Some(Rc::new(f));
        self
    }
    pub fn visualizer<E: IntoElement>(
        mut self,
        render: impl FnOnce(RefreshState, f32) -> E + 'static,
    ) -> Self {
        self.feedback = None;
        self.visualizer = Some(Box::new(move |state, ratio| {
            render(state, ratio).into_any_element()
        }));
        self
    }
    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }

    /// Viewport height. The child (typically a `ListView` of the same height) is translated
    /// inside this clip when the user pulls.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.0);
        self
    }

    pub fn direction(mut self, direction: PullDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn visualizer_size(mut self, size: f32) -> Self {
        if size > 0.0 {
            self.visualizer_size = size;
        }
        self
    }

    pub fn threshold_ratio(mut self, ratio: f32) -> Self {
        if ratio > 0.0 {
            self.threshold_ratio = ratio;
        }
        self
    }

    /// Bind pull detection to a `ListView` whose id is `list_id`.
    /// The list's scroll viewport is `{list_id}-scroll`. Pull starts only when that
    /// scroll is already on the pull edge.
    pub fn scroll_list(mut self, list_id: impl Into<ElementId>) -> Self {
        self.scroll_list = Some(list_id.into());
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_refresh(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_refresh = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RefreshContainer {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(v) = self.feedback.take() {
            self = self.attach(v);
        }
        let key = anim_key(&self.id);
        let cfg = RefreshCfg {
            size: self.visualizer_size,
            thr: self.threshold_ratio,
            dir: self.direction,
        };
        let scroll_key = self.scroll_list.as_ref().map(refresh_list_scroll_key);
        let managed = self.handle.is_some() || self.requested.is_some();
        let control = self.handle.unwrap_or_else(|| {
            window
                .use_keyed_state(("refresh", key), cx, |_, _| RefreshHandle::default())
                .read(cx)
                .clone()
        });
        let refreshing = self.refreshing || control.is_refreshing();
        if control.queued.get() {
            let h = control.clone();
            let requested = self.requested.clone();
            let on_refresh = self.on_refresh.clone();
            window.defer(cx, move |w, cx| {
                if !h.queued.get() {
                    return;
                }
                if let Some(cb) = on_refresh {
                    cb(w, cx);
                }
                h.dispatch(&requested, w, cx);
            });
        }
        let height = self.height;
        let on_refresh = self.on_refresh;
        let color = cx.fluent_theme().colors.text_primary;
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let (ox, oy, glyph, schedule) = {
            let rt = refresh_store(cx).entries.entry(key).or_default();
            refresh_sync(rt, refreshing, now, cfg, animate);
            let schedule = refresh_step(rt, now, animate);
            let glyph = refresh_visual(rt, now, cfg, animate, color);
            control.state.set(rt.state);
            let (ox, oy) = refresh_translation(cfg.dir, rt.content_offset);
            (ox, oy, glyph, schedule)
        };
        if schedule {
            FluentAnimator::schedule_frame(window, cx);
        }

        let mut shifted = match cfg.dir {
            PullDirection::LeftToRight | PullDirection::RightToLeft => {
                div().absolute().top_0().bottom_0().left(px(ox)).w_full()
            }
            PullDirection::TopToBottom | PullDirection::BottomToTop => div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(oy))
                .h(px(height)),
        };
        if let Some(content) = self.content {
            shifted = shifted.child(content);
        }

        let custom = self.visualizer.map(|render| {
            let rt = refresh_store(cx).entries.entry(key).or_default();
            let (state, ratio) = (rt.state, rt.interaction_ratio);
            let edge = div()
                .absolute()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden();
            let band = px(glyph.revealed.max(0.));
            let edge = match cfg.dir {
                PullDirection::TopToBottom => edge.top_0().left_0().right_0().h(band),
                PullDirection::BottomToTop => edge.bottom_0().left_0().right_0().h(band),
                PullDirection::LeftToRight => edge.left_0().top_0().bottom_0().w(band),
                PullDirection::RightToLeft => edge.right_0().top_0().bottom_0().w(band),
            };
            edge.opacity(if state == RefreshState::Idle { 0. } else { 1. })
                .child(render(state, ratio))
        });
        let default_visual = custom.is_none();
        let overlay = canvas(
            |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _cx| {
                if default_visual {
                    paint_refresh_glyph(window, bounds, glyph);
                }
                let bounds_down = bounds;
                let down_hit = hitbox.clone();
                let move_hit = hitbox.clone();
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || ev.button != MouseButton::Left
                        || !down_hit.is_hovered(window)
                    {
                        return;
                    }
                    let px_x = f32::from(ev.position.x);
                    let px_y = f32::from(ev.position.y);
                    if refresh_on_scrollbar(cfg.dir, bounds_down, px_x, px_y) {
                        return;
                    }
                    let (sx, sy, max_x, max_y) =
                        refresh_scroll_extents(scroll_key, cx).unwrap_or((0.0, 0.0, 0.0, 0.0));
                    if scroll_key.is_some() && !refresh_at_edge(cfg.dir, sx, sy, max_x, max_y) {
                        return;
                    }
                    let rt = refresh_store(cx).entries.entry(key).or_default();
                    if rt.state == RefreshState::Refreshing {
                        return;
                    }
                    rt.pointer = Some(RefreshPointer {
                        start_x: px_x,
                        start_y: px_y,
                        origin_sx: sx,
                        origin_sy: sy,
                        active: false,
                    });
                });

                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || !ev.dragging()
                        || !move_hit.is_hovered(window)
                    {
                        return;
                    }
                    let px_x = f32::from(ev.position.x);
                    let px_y = f32::from(ev.position.y);
                    let now = FluentAnimator::global(cx).now();
                    let animate = FluentAnimator::global(cx).animations_enabled();
                    let extents = refresh_scroll_extents(scroll_key, cx);
                    let (max_x, max_y) =
                        extents.map(|(_, _, mx, my)| (mx, my)).unwrap_or((0.0, 0.0));
                    let apply_scroll = {
                        let rt = refresh_store(cx).entries.entry(key).or_default();
                        if rt.state == RefreshState::Refreshing || rt.pointer.is_none() {
                            return;
                        }
                        let (start_x, start_y, origin_sx, origin_sy, was_active) = {
                            let pointer = rt.pointer.as_ref().unwrap();
                            (
                                pointer.start_x,
                                pointer.start_y,
                                pointer.origin_sx,
                                pointer.origin_sy,
                                pointer.active,
                            )
                        };
                        let dx = px_x - start_x;
                        let dy = px_y - start_y;
                        if !was_active
                            && dx * dx + dy * dy < REFRESH_PAN_THRESHOLD * REFRESH_PAN_THRESHOLD
                        {
                            return;
                        }
                        let new_sx = origin_sx - dx;
                        let new_sy = origin_sy - dy;
                        let over = refresh_overpull(cfg.dir, new_sx, new_sy, max_x, max_y);
                        if over > 0.0 {
                            if !rt.pull_tracking {
                                rt.interacting_for_refresh = true;
                                rt.was_at_zero = true;
                            }
                            rt.pull_tracking = true;
                            if let Some(pointer) = rt.pointer.as_mut() {
                                pointer.active = true;
                            }
                            refresh_on_ratio(rt, over / cfg.size, cfg, now);
                        } else if rt.pull_tracking {
                            refresh_on_ratio(rt, 0.0, cfg, now);
                        } else {
                            return;
                        }
                        let active = rt.pointer.as_ref().is_some_and(|p| p.active);
                        if !active {
                            return;
                        }
                        Some((new_sx.clamp(0.0, max_x), new_sy.clamp(0.0, max_y)))
                    };
                    if extents.is_some() {
                        if let Some(skey) = scroll_key {
                            if let Some((sx, sy)) = apply_scroll {
                                FluentAnimator::scroll_set_immediate(
                                    skey,
                                    Some(sx),
                                    Some(sy),
                                    window,
                                    cx,
                                );
                            }
                        }
                    }
                    if animate {
                        FluentAnimator::schedule_frame(window, cx);
                    }
                    window.refresh();
                });

                let on_refresh = on_refresh.clone();
                let control = control.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                    let over = hitbox.is_hovered(window);
                    if (phase != DispatchPhase::Bubble && over) || ev.button != MouseButton::Left {
                        return;
                    }
                    let now = FluentAnimator::global(cx).now();
                    let animate = FluentAnimator::global(cx).animations_enabled();
                    let (report, active) = {
                        let rt = refresh_store(cx).entries.entry(key).or_default();
                        let active = rt.pointer.as_ref().is_some_and(|p| p.active);
                        if rt.pointer.is_none() {
                            return;
                        }
                        rt.pointer = None;
                        let report = if active && !over {
                            refresh_complete(rt, now, animate);
                            false
                        } else if active {
                            refresh_on_lift(rt, now, cfg, animate)
                        } else {
                            false
                        };
                        (report, active)
                    };
                    if !active {
                        return;
                    }
                    if report {
                        if managed {
                            control.request_refresh(window);
                        } else if let Some(cb) = &on_refresh {
                            cb(window, cx);
                        }
                    }
                    if animate {
                        FluentAnimator::schedule_frame(window, cx);
                    }
                    window.refresh();
                });
            },
        )
        .absolute()
        .inset_0();

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .children(custom)
            .child(shifted)
            .child(overlay)
    }
}

pub fn refresh_container(id: impl Into<ElementId>) -> RefreshContainer {
    RefreshContainer::new(id)
}

#[cfg(test)]
mod refresh_tests {
    use super::{
        PullDirection, RefreshCfg, RefreshRt, RefreshState, refresh_armed_next, refresh_begin,
        refresh_glyph_angle, refresh_glyph_center, refresh_offset_sign, refresh_on_ratio,
        refresh_overpull, refresh_pop_scale, refresh_reveal, refresh_step,
    };

    fn cfg() -> RefreshCfg {
        RefreshCfg {
            size: 100.0,
            thr: 0.8,
            dir: PullDirection::TopToBottom,
        }
    }

    #[test]
    fn armed_transitions_match_flux_refresh() {
        let thr = 0.8;
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.0, true, thr),
            RefreshState::Idle
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.5, true, thr),
            RefreshState::Interacting
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.9, true, thr),
            RefreshState::Pending
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.5, false, thr),
            RefreshState::Peeking
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Interacting, 0.0, false, thr),
            RefreshState::Idle
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Interacting, 0.9, false, thr),
            RefreshState::Pending
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Pending, 0.5, false, thr),
            RefreshState::Interacting
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Pending, 0.0, true, thr),
            RefreshState::Idle
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Refreshing, 0.2, true, thr),
            RefreshState::Refreshing
        );
    }

    #[test]
    fn pull_offset_threshold_and_overpull_match_flux_refresh() {
        assert_eq!(refresh_offset_sign(PullDirection::TopToBottom), 1.0);
        assert_eq!(refresh_offset_sign(PullDirection::BottomToTop), -1.0);
        assert_eq!(
            refresh_overpull(PullDirection::TopToBottom, 0.0, -80.0, 0.0, 400.0),
            80.0
        );
        assert_eq!(
            refresh_overpull(PullDirection::TopToBottom, 0.0, 12.0, 0.0, 400.0),
            0.0
        );
        assert_eq!(
            refresh_overpull(PullDirection::BottomToTop, 0.0, 430.0, 0.0, 400.0),
            30.0
        );

        let mut rt = RefreshRt::default();
        rt.interacting_for_refresh = true;
        refresh_on_ratio(&mut rt, 0.8, cfg(), 1.0);
        assert_eq!(rt.state, RefreshState::Interacting);
        refresh_on_ratio(&mut rt, 0.9, cfg(), 1.0);
        assert_eq!(rt.state, RefreshState::Pending);
        assert!((rt.content_offset - 90.0).abs() < 0.01);
        refresh_on_ratio(&mut rt, 1.2, cfg(), 1.0);
        assert!((rt.interaction_ratio - 1.0).abs() < 0.01);
        assert!((rt.content_offset - 100.0).abs() < 0.01);

        refresh_begin(&mut rt, 2.0, cfg(), true);
        assert_eq!(rt.state, RefreshState::Refreshing);
        assert!((rt.offset_to - 80.0).abs() < 0.01);
        assert!(refresh_step(&mut rt, 2.05, true));
        // 100ms linear settle, halfway from 100px back to the 80px threshold hold.
        assert!((rt.content_offset - 90.0).abs() < 0.5);
    }

    #[test]
    fn glyph_motion_matches_flux_snap_refresh() {
        assert!((refresh_pop_scale(0.0) - 1.0).abs() < 0.001);
        assert!((refresh_pop_scale(0.5) - 1.5).abs() < 0.001);
        assert!((refresh_pop_scale(1.0) - 1.0).abs() < 0.001);
        let tau = std::f32::consts::TAU;
        let angle = refresh_glyph_angle(RefreshState::Interacting, 0.4, 0.8, 0.0, 0.0);
        assert!((angle - tau * 0.5).abs() < 0.001);
        let spun = refresh_glyph_angle(RefreshState::Refreshing, 1.0, 0.8, 0.0, 0.25);
        assert!((spun - tau * 0.5).abs() < 0.001);
        assert!((refresh_reveal(RefreshState::Refreshing, 1.0, 0.8) - 0.8).abs() < 0.001);
        let (cx, cy) =
            refresh_glyph_center(PullDirection::TopToBottom, 0.0, 10.0, 200.0, 360.0, 80.0);
        assert!((cx - 100.0).abs() < 0.01);
        assert!((cy - 50.0).abs() < 0.01);
    }
}
