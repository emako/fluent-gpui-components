//! WinUI 3 `LoopingSelector` ported 1-to-1 from `vendor/fluxent`:
//! - `src/render/flux_looping_geom.h`
//! - `src/controls/data/flux_looping_data.h`
//! - `src/controls/behavior/flux_looping_selector.c`
//! - `src/controls/draw/flux_looping_record.c`

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, ContentMask, ElementId, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, TextAlign, Window, canvas, div, px,
};

use crate::controls::datetime::{
    FRect, paint_fill_rounded, paint_focus_rect, paint_solid_caret, paint_text_in_rect,
};
use crate::motion::{FluentAnimator, SCROLLBAR_SMALL_CHANGE, anim_key, ease_out_cubic};
use crate::theme::{ActiveFluentTheme, metrics};

pub const FLUX_LOOPING_PANEL_SLOTS: i32 = 1001;
pub const FLUX_LOOPING_ITEM_HEIGHT: f32 = 40.0;
pub const FLUX_LOOPING_BUTTON_H: f32 = 34.0;

const LOOP_REPEAT_DELAY_MS: u64 = 500;
const LOOP_REPEAT_INTERVAL_MS: u64 = 33;
const LOOP_SCROLL_ANIM_S: f64 = 0.250;
const LOOP_WHEEL_IDLE_S: f64 = 0.120;
const LOOP_SNAP_EPSILON: f32 = 0.5;

const LOOP_GLYPH_SIZE: f32 = 8.0;
const LOOP_GLYPH_PRESSED: f32 = 7.0;
const LOOP_ITEM_MARGIN_X: f32 = 4.0;
const LOOP_ITEM_MARGIN_Y: f32 = 2.0;
const LOOP_ITEM_CONTENT_X: f32 = 2.0;

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub(crate) type KeyInterceptCallback = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App) -> bool>;

#[derive(Clone, Copy, Debug)]
struct LoopingMetrics {
    item_height: f32,
    viewport_h: f32,
    slots: i32,
}

impl LoopingMetrics {
    #[inline]
    fn pad(self) -> f32 {
        ((self.viewport_h - self.item_height) * 0.5).max(0.0)
    }

    #[inline]
    fn item_y(self, visual: i32) -> f32 {
        self.pad() + visual as f32 * self.item_height
    }

    #[inline]
    fn visual_at(self, offset: f32) -> i32 {
        if self.item_height <= 0.0 {
            return 0;
        }
        (offset / self.item_height + 0.5).floor() as i32
    }

    #[inline]
    fn first_visible(self, offset: f32) -> i32 {
        if self.item_height <= 0.0 {
            return 0;
        }
        ((offset - self.pad()) / self.item_height).floor() as i32
    }

    #[inline]
    fn visible_count(self) -> i32 {
        if self.item_height <= 0.0 || self.viewport_h <= 0.0 {
            return 0;
        }
        (self.viewport_h / self.item_height).ceil() as i32 + 2
    }

    #[inline]
    fn limit(self) -> f32 {
        ((self.slots - 1).max(0) as f32) * self.item_height
    }
}

#[inline]
fn looping_mod(x: i32, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    x.rem_euclid(n as i32) as usize
}

#[inline]
fn looping_up_rect(w: f32, h: f32) -> FRect {
    FRect::new(0.0, 0.0, w, h.min(FLUX_LOOPING_BUTTON_H))
}

#[inline]
fn looping_down_rect(w: f32, h: f32) -> FRect {
    let bh = h.min(FLUX_LOOPING_BUTTON_H);
    FRect::new(0.0, h - bh, w, bh)
}

#[inline]
fn off_grid(offset: f32, item_height: f32) -> bool {
    if item_height <= 0.0 {
        return false;
    }
    let rest = offset / item_height;
    (rest - (rest + 0.5).floor()).abs() * item_height > LOOP_SNAP_EPSILON
}

#[derive(Clone, Debug)]
struct LoopingState {
    initialized: bool,
    item_count: usize,
    item_height: f32,
    viewport_h: f32,
    should_loop: bool,
    selected: usize,
    midpoint: i32,
    scroll_y: f32,
    scrolling: bool,
    anim_active: bool,
    anim_from: f32,
    anim_to: f32,
    anim_start: f64,
    wheel_free: bool,
    wheel_last: f64,
    wheel_remainder: f32,
    pointer_inside: bool,
    hover_pos: Option<(f32, f32)>,
    hover_visual: Option<i32>,
    pressed_visual: Option<i32>,
    up_pressed: bool,
    down_pressed: bool,
    repeat_gen: u64,
    last_prop_selected: Option<usize>,
    last_bounds: Option<Bounds<Pixels>>,
    keyboard_focus: bool,
    focus_handle: FocusHandle,
}

impl LoopingState {
    fn new(cx: &mut App) -> Self {
        Self {
            initialized: false,
            item_count: 0,
            item_height: FLUX_LOOPING_ITEM_HEIGHT,
            viewport_h: 200.0,
            should_loop: false,
            selected: 0,
            midpoint: 0,
            scroll_y: 0.0,
            scrolling: false,
            anim_active: false,
            anim_from: 0.0,
            anim_to: 0.0,
            anim_start: 0.0,
            wheel_free: false,
            wheel_last: 0.0,
            wheel_remainder: 0.0,
            pointer_inside: false,
            hover_pos: None,
            hover_visual: None,
            pressed_visual: None,
            up_pressed: false,
            down_pressed: false,
            repeat_gen: 0,
            last_prop_selected: None,
            last_bounds: None,
            keyboard_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }

    fn metrics(&self) -> LoopingMetrics {
        let slots = if self.should_loop {
            FLUX_LOOPING_PANEL_SLOTS
        } else {
            self.item_count.max(1) as i32
        };
        LoopingMetrics {
            item_height: self.item_height,
            viewport_h: self.viewport_h,
            slots,
        }
    }

    fn jump_to_index(&mut self, index: usize) {
        if self.item_count == 0 {
            self.selected = 0;
            self.midpoint = 0;
            self.scroll_y = 0.0;
            self.anim_active = false;
            self.wheel_free = false;
            self.scrolling = false;
            return;
        }
        let idx = index.min(self.item_count - 1);
        let m = self.metrics();
        let middle = if self.should_loop { m.slots / 2 } else { 0 };
        let visual = if self.should_loop {
            middle - looping_mod(middle - idx as i32, self.item_count) as i32
        } else {
            idx as i32
        };
        self.anim_active = false;
        self.wheel_free = false;
        self.scrolling = false;
        self.selected = idx;
        self.midpoint = visual;
        self.scroll_y = (visual as f32 * self.item_height).clamp(0.0, m.limit());
    }

    fn normalize(&mut self) {
        if !self.should_loop || self.item_count == 0 {
            return;
        }
        let m = self.metrics();
        let middle = m.slots / 2;
        let visual = m.visual_at(self.scroll_y);
        let laps = ((middle - visual) as f32 / self.item_count as f32).round() as i32;
        if laps != 0 {
            self.scroll_y += (laps * self.item_count as i32) as f32 * self.item_height;
        }
    }

    fn settle(&mut self) -> Option<usize> {
        let m = self.metrics();
        self.midpoint = m.visual_at(self.scroll_y);
        self.scrolling = false;
        if self.item_count == 0 {
            return None;
        }
        let next = looping_mod(self.midpoint, self.item_count);
        if next != self.selected {
            self.selected = next;
            return Some(next);
        }
        None
    }

    fn scroll_to(&mut self, offset: f32, animate: bool, now: f64) -> Option<usize> {
        self.wheel_free = false;
        let m = self.metrics();
        let snapped = (offset / self.item_height + 0.5).floor() * self.item_height;
        let target = snapped.clamp(0.0, m.limit());
        if !animate {
            self.anim_active = false;
            self.scroll_y = target;
            self.normalize();
            return self.settle();
        }
        if (target - self.scroll_y).abs() < 0.01 && !self.anim_active {
            return None;
        }
        self.anim_from = self.scroll_y;
        self.anim_to = target;
        self.anim_start = now;
        self.anim_active = true;
        self.scrolling = true;
        None
    }

    fn step_delta(&mut self, delta: i32, animate: bool, now: f64) -> Option<usize> {
        if self.item_count == 0 {
            return None;
        }
        let m = self.metrics();
        let from = if self.anim_active {
            self.anim_to
        } else {
            self.scroll_y
        };
        let target = from + delta as f32 * self.item_height;
        if !self.should_loop && (target < -0.5 || target > m.limit() + 0.5) {
            let clamped = target.clamp(0.0, m.limit());
            if (clamped - from).abs() < 0.5 {
                return None;
            }
            return self.scroll_to(clamped, animate, now);
        }
        self.scroll_to(target, animate, now)
    }

    fn page(&mut self, sign: i32, animate: bool, now: f64) -> Option<usize> {
        let from = if self.anim_active {
            self.anim_to
        } else {
            self.scroll_y
        };
        self.scroll_to(from + sign as f32 * self.viewport_h * 0.5, animate, now)
    }

    fn go_to_index(&mut self, index: usize, animate: bool, now: f64) -> Option<usize> {
        if self.item_count == 0 {
            return None;
        }
        let idx = index.min(self.item_count - 1);
        let m = self.metrics();
        let middle = if self.should_loop { m.slots / 2 } else { 0 };
        let visual = if self.should_loop {
            middle - looping_mod(middle - idx as i32, self.item_count) as i32
        } else {
            idx as i32
        };
        self.scroll_to(visual as f32 * self.item_height, animate, now)
    }

    /// Advance scroll & free-wheel snap timers; returns `(needs_next_frame, newly_selected)`.
    fn step(&mut self, now: f64, animate: bool) -> (bool, Option<usize>) {
        if self.wheel_free {
            if now - self.wheel_last >= LOOP_WHEEL_IDLE_S {
                let m = self.metrics();
                let target = ((self.scroll_y / self.item_height + 0.5).floor() * self.item_height)
                    .clamp(0.0, m.limit());
                self.wheel_free = false;
                if animate && (target - self.scroll_y).abs() > 0.01 {
                    self.anim_from = self.scroll_y;
                    self.anim_to = target;
                    self.anim_start = now;
                    self.anim_active = true;
                    self.scrolling = true;
                    return (true, None);
                } else {
                    self.scroll_y = target;
                    self.normalize();
                    let changed = self.settle();
                    return (false, changed);
                }
            }
            self.scrolling = true;
            return (true, None);
        }

        if self.anim_active {
            let t = if !animate || LOOP_SCROLL_ANIM_S <= 0.0 {
                1.0
            } else {
                ((now - self.anim_start) / LOOP_SCROLL_ANIM_S).clamp(0.0, 1.0)
            };
            if t >= 1.0 {
                self.anim_active = false;
                self.scroll_y = self.anim_to;
                self.normalize();
                let changed = self.settle();
                return (false, changed);
            }
            self.scroll_y =
                self.anim_from + (self.anim_to - self.anim_from) * ease_out_cubic(t as f32);
            self.scrolling = true;
            return (true, None);
        }

        if off_grid(self.scroll_y, self.item_height) {
            let m = self.metrics();
            self.scroll_y = ((self.scroll_y / self.item_height + 0.5).floor() * self.item_height)
                .clamp(0.0, m.limit());
            self.normalize();
            let changed = self.settle();
            return (false, changed);
        }

        self.scrolling = false;
        (false, None)
    }

    fn hit_visual(&self, ly: f32) -> Option<i32> {
        if self.item_count == 0 || self.item_height <= 0.0 {
            return None;
        }
        let m = self.metrics();
        let visual = ((ly + self.scroll_y - m.pad()) / self.item_height).floor() as i32;
        if visual >= 0 && visual < m.slots {
            Some(visual)
        } else {
            None
        }
    }
}

#[derive(Default)]
struct LoopingStore {
    states: HashMap<u64, LoopingState>,
}

impl Global for LoopingStore {}

impl LoopingStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut LoopingState) -> R) -> R {
        Self::ensure(cx);
        let needs_insert = !cx.global::<Self>().states.contains_key(&key);
        if needs_insert {
            let st = LoopingState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Immediately reset a `LoopingSelector`'s wheel to `selected` without animation
/// (used by `PickerFlyout` when opening or updating the Day column).
pub(crate) fn looping_reset_wheel(
    key: u64,
    item_count: usize,
    selected: usize,
    should_loop: bool,
    cx: &mut App,
) {
    LoopingStore::with_state(key, cx, |st| {
        st.item_count = item_count;
        st.should_loop = should_loop;
        st.initialized = true;
        st.jump_to_index(selected);
        st.last_prop_selected = Some(st.selected);
    });
}

/// Obtain or create a `LoopingSelector`'s `FocusHandle` (used by `PickerFlyout` to focus columns).
pub(crate) fn looping_focus_handle(key: u64, cx: &mut App) -> FocusHandle {
    LoopingStore::with_state(key, cx, |st| st.focus_handle.clone())
}

/// Set keyboard focus visual flag on a `LoopingSelector` (used by `PickerFlyout` Left/Right navigation).
pub(crate) fn looping_set_keyboard_focus(key: u64, keyboard_focus: bool, cx: &mut App) {
    LoopingStore::with_state(key, cx, |st| {
        st.keyboard_focus = keyboard_focus;
    });
}

/// Read the settled or in-flight target index of a `LoopingSelector` so Accept commits
/// the target item even if the user clicks Check or presses Enter mid-scroll animation.
pub(crate) fn looping_target_index(key: u64, cx: &App) -> Option<usize> {
    if !cx.has_global::<LoopingStore>() {
        return None;
    }
    let st = cx.global::<LoopingStore>().states.get(&key)?;
    if st.item_count == 0 {
        return None;
    }
    let m = st.metrics();
    let target_offset = if st.anim_active {
        st.anim_to
    } else {
        st.scroll_y
    };
    let visual = m.visual_at(target_offset);
    Some(looping_mod(visual, st.item_count))
}

/// WinUI 3 `LoopingSelector` vertical wheel selector.
#[derive(IntoElement)]
pub struct LoopingSelector {
    id: ElementId,
    items: Vec<SharedString>,
    selected: usize,
    width: f32,
    height: f32,
    item_height: f32,
    should_loop: bool,
    enabled: bool,
    accent: bool,
    left_aligned: bool,
    on_select: Option<IndexCallback>,
    on_key_intercept: Option<KeyInterceptCallback>,
}

impl LoopingSelector {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: usize,
    ) -> Self {
        let list: Vec<SharedString> = items.into_iter().map(Into::into).collect();
        let sel = if list.is_empty() {
            0
        } else {
            selected % list.len()
        };
        Self {
            id: id.into(),
            items: list,
            selected: sel,
            width: 140.0,
            height: 200.0,
            item_height: FLUX_LOOPING_ITEM_HEIGHT,
            should_loop: true,
            enabled: true,
            accent: false,
            left_aligned: false,
            on_select: None,
            on_key_intercept: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn item_height(mut self, item_height: f32) -> Self {
        if item_height > 0.0 {
            self.item_height = item_height;
        }
        self
    }

    /// Whether spinning past the first/last item wraps around (`should_loop`).
    pub fn should_loop(mut self, should_loop: bool) -> Self {
        self.should_loop = should_loop;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Enable PickerFlyout center accent-band text clipping (`accent = true`).
    pub(crate) fn accent(mut self, accent: bool) -> Self {
        self.accent = accent;
        self
    }

    /// Left-align item labels with 9px inset (used by DatePicker's Month column).
    pub(crate) fn left_aligned(mut self, left: bool) -> Self {
        self.left_aligned = left;
        self
    }

    pub(crate) fn on_key_intercept(mut self, cb: KeyInterceptCallback) -> Self {
        self.on_key_intercept = Some(cb);
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

pub fn looping_selector(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
    selected: usize,
) -> LoopingSelector {
    LoopingSelector::new(id, items, selected)
}

fn spawn_repeat_timer(key: u64, token: u64, step: i32, window: &mut Window, cx: &mut App) {
    let executor = cx.background_executor().clone();
    window
        .spawn(cx, async move |cx| {
            executor
                .timer(Duration::from_millis(LOOP_REPEAT_DELAY_MS))
                .await;
            loop {
                let keep_going = cx
                    .update(|window, cx| {
                        let now = FluentAnimator::global(cx).now();
                        let animate = FluentAnimator::global(cx).animations_enabled();
                        let active = LoopingStore::with_state(key, cx, |st| {
                            if st.repeat_gen != token || (!st.up_pressed && !st.down_pressed) {
                                return false;
                            }
                            let _ = st.step_delta(step, animate, now);
                            true
                        });
                        if active {
                            FluentAnimator::schedule_frame(window, cx);
                            window.refresh();
                        }
                        active
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
                executor
                    .timer(Duration::from_millis(LOOP_REPEAT_INTERVAL_MS))
                    .await;
            }
        })
        .detach();
}

impl RenderOnce for LoopingSelector {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let enabled = self.enabled;
        let accent = self.accent;
        let left_aligned = self.left_aligned;
        let items = self.items;
        let n = items.len();
        let width = self.width;
        let height = self.height;
        let item_height = self.item_height;
        let should_loop = self.should_loop;

        let (focus_handle, needs_frame, settled_selection, snapshot) =
            LoopingStore::with_state(key, cx, |st| {
                let count_changed = st.item_count != n;
                let loop_changed = st.should_loop != should_loop;
                st.item_count = n;
                st.item_height = item_height;
                st.viewport_h = height;
                st.should_loop = should_loop;

                if !st.initialized {
                    st.initialized = true;
                    st.jump_to_index(self.selected);
                    st.last_prop_selected = Some(st.selected);
                } else if count_changed || loop_changed {
                    let clamped = self.selected.min(n.saturating_sub(1));
                    st.jump_to_index(clamped);
                    st.last_prop_selected = Some(st.selected);
                } else if st.last_prop_selected != Some(self.selected) && !st.scrolling {
                    let clamped = self.selected.min(n.saturating_sub(1));
                    st.last_prop_selected = Some(clamped);
                    if clamped != st.selected {
                        st.jump_to_index(clamped);
                    }
                }

                if !enabled {
                    st.pointer_inside = false;
                    st.up_pressed = false;
                    st.down_pressed = false;
                    st.hover_visual = None;
                    st.pressed_visual = None;
                    st.repeat_gen = st.repeat_gen.wrapping_add(1);
                }

                let (animating, newly_selected) = st.step(now, animate);
                if let Some(sel) = newly_selected {
                    st.last_prop_selected = Some(sel);
                }
                (
                    st.focus_handle.clone(),
                    animating,
                    newly_selected,
                    st.clone(),
                )
            });

        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        if let Some(sel) = settled_selection {
            if let Some(cb) = self.on_select.clone() {
                window.defer(cx, move |w, cx| cb(sel, w, cx));
            }
        }

        let focused = focus_handle.is_focused(window);
        let fh_down = focus_handle.clone();
        let on_select_key = self.on_select.clone();
        let on_key_intercept = self.on_key_intercept;
        let paint_items = items;
        let paint_colors = colors;
        let paint_st = snapshot;

        div()
            .id(self.id)
            .track_focus(&focus_handle)
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .cursor_default()
            .on_hover(move |hovered, window, cx| {
                if !enabled {
                    return;
                }
                let changed = LoopingStore::with_state(key, cx, |st| {
                    let old = st.pointer_inside;
                    st.pointer_inside = *hovered;
                    if !*hovered {
                        st.hover_pos = None;
                        st.hover_visual = None;
                        st.pressed_visual = None;
                        st.up_pressed = false;
                        st.down_pressed = false;
                        st.repeat_gen = st.repeat_gen.wrapping_add(1);
                    }
                    old != *hovered || !*hovered
                });
                if changed {
                    window.refresh();
                }
            })
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                if !enabled {
                    return;
                }
                let changed = LoopingStore::with_state(key, cx, |st| {
                    let Some(b) = st.last_bounds else {
                        return false;
                    };
                    let lx = f32::from(ev.position.x - b.origin.x);
                    let ly = f32::from(ev.position.y - b.origin.y);
                    let bw = f32::from(b.size.width);
                    let bh = f32::from(b.size.height);
                    st.pointer_inside = true;
                    let old_pos = st.hover_pos;
                    let old_vis = st.hover_visual;
                    st.hover_pos = Some((lx, ly));
                    let on_up = looping_up_rect(bw, bh).contains(lx, ly);
                    let on_down = looping_down_rect(bw, bh).contains(lx, ly);
                    if on_up || on_down {
                        st.hover_visual = None;
                    } else {
                        st.hover_visual = st.hit_visual(ly);
                    }
                    if let Some(pv) = st.pressed_visual {
                        if Some(pv) != st.hover_visual {
                            st.pressed_visual = None;
                        }
                    }
                    old_pos != st.hover_pos || old_vis != st.hover_visual
                });
                if changed {
                    window.refresh();
                }
            })
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                window.focus(&fh_down, cx);
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                let repeat_info = LoopingStore::with_state(key, cx, |st| {
                    st.keyboard_focus = false;
                    let Some(b) = st.last_bounds else {
                        return None;
                    };
                    let lx = f32::from(ev.position.x - b.origin.x);
                    let ly = f32::from(ev.position.y - b.origin.y);
                    let bw = f32::from(b.size.width);
                    let bh = f32::from(b.size.height);
                    let up = looping_up_rect(bw, bh);
                    let down = looping_down_rect(bw, bh);
                    if st.pointer_inside && up.contains(lx, ly) {
                        st.up_pressed = true;
                        st.down_pressed = false;
                        st.pressed_visual = None;
                        st.repeat_gen = st.repeat_gen.wrapping_add(1);
                        let token = st.repeat_gen;
                        let _ = st.step_delta(-1, animate, now);
                        return Some((token, -1));
                    }
                    if st.pointer_inside && down.contains(lx, ly) {
                        st.down_pressed = true;
                        st.up_pressed = false;
                        st.pressed_visual = None;
                        st.repeat_gen = st.repeat_gen.wrapping_add(1);
                        let token = st.repeat_gen;
                        let _ = st.step_delta(1, animate, now);
                        return Some((token, 1));
                    }
                    st.pressed_visual = st.hit_visual(ly);
                    None
                });
                if let Some((token, step)) = repeat_info {
                    spawn_repeat_timer(key, token, step, window, cx);
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                if !enabled {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                LoopingStore::with_state(key, cx, |st| {
                    st.keyboard_focus = false;
                    st.repeat_gen = st.repeat_gen.wrapping_add(1);
                    let was_btn = st.up_pressed || st.down_pressed;
                    st.up_pressed = false;
                    st.down_pressed = false;
                    let pressed = st.pressed_visual.take();
                    if was_btn {
                        return;
                    }
                    let Some(pv) = pressed else {
                        return;
                    };
                    let Some(b) = st.last_bounds else {
                        return;
                    };
                    let ly = f32::from(ev.position.y - b.origin.y);
                    let hit = st.hit_visual(ly);
                    if hit == Some(pv) && !st.scrolling && pv != st.midpoint {
                        let _ = st.scroll_to(pv as f32 * st.item_height, animate, now);
                    }
                });
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
            .on_scroll(move |ev: &ScrollEvent, window, cx| {
                if !enabled || n == 0 {
                    return;
                }
                let (delta, smooth_pan) = match ev.delta {
                    ScrollDelta::Lines(pt) | ScrollDelta::Pages(pt) => {
                        let d = -pt.y / 3.0;
                        let is_frac = (d - d.round()).abs() > 0.001;
                        (d, is_frac)
                    }
                    ScrollDelta::Pixels(pt) => (-f32::from(pt.y) / SCROLLBAR_SMALL_CHANGE, true),
                };
                if delta.abs() < 0.0001 {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                LoopingStore::with_state(key, cx, |st| {
                    let m = st.metrics();
                    if st.wheel_free || smooth_pan {
                        let next = (st.scroll_y + delta * st.item_height).clamp(0.0, m.limit());
                        st.scroll_y = next;
                        st.anim_active = false;
                        st.wheel_remainder = 0.0;
                        st.wheel_free = true;
                        st.wheel_last = now;
                        st.scrolling = true;
                        return;
                    }
                    st.wheel_remainder += delta;
                    let steps = st.wheel_remainder.trunc();
                    st.wheel_remainder -= steps;
                    if steps != 0.0 {
                        let from = if st.anim_active {
                            st.anim_to
                        } else {
                            st.scroll_y
                        };
                        let _ = st.scroll_to(from + steps * st.item_height, animate, now);
                    }
                });
                cx.stop_propagation();
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if !enabled || n == 0 {
                    return;
                }
                if let Some(ref intercept) = on_key_intercept {
                    if intercept(ev, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                }
                if ev.keystroke.modifiers.alt {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                let key_str = ev.keystroke.key.as_str();
                let (handled, immediate_sel) = LoopingStore::with_state(key, cx, |st| {
                    let res = match key_str {
                        "up" => Some(st.step_delta(-1, animate, now)),
                        "down" => Some(st.step_delta(1, animate, now)),
                        "pageup" => Some(st.page(-1, animate, now)),
                        "pagedown" => Some(st.page(1, animate, now)),
                        "home" => Some(st.go_to_index(0, false, now)),
                        "end" => Some(st.go_to_index(n - 1, false, now)),
                        _ => None,
                    };
                    if let Some(sel) = res {
                        st.keyboard_focus = true;
                        (true, sel)
                    } else {
                        (false, None)
                    }
                });
                if handled {
                    cx.stop_propagation();
                    if let Some(sel) = immediate_sel {
                        if let Some(ref cb) = on_select_key {
                            cb(sel, window, cx);
                        }
                    }
                    FluentAnimator::schedule_frame(window, cx);
                    window.refresh();
                }
            })
            .child(
                canvas(
                    move |bounds, _, cx| {
                        LoopingStore::with_state(key, cx, |st| {
                            st.last_bounds = Some(bounds);
                            let h = f32::from(bounds.size.height);
                            if h > 0.0 {
                                st.viewport_h = h;
                            }
                        });
                    },
                    move |bounds, _, window, cx| {
                        let ox = f32::from(bounds.origin.x);
                        let oy = f32::from(bounds.origin.y);
                        let bw = f32::from(bounds.size.width);
                        let bh = f32::from(bounds.size.height);
                        if bw <= 0.0 || bh <= 0.0 || paint_items.is_empty() {
                            return;
                        }

                        let m = LoopingMetrics {
                            item_height: paint_st.item_height,
                            viewport_h: bh,
                            slots: if paint_st.should_loop {
                                FLUX_LOOPING_PANEL_SLOTS
                            } else {
                                paint_items.len() as i32
                            },
                        };
                        let first = m.first_visible(paint_st.scroll_y);
                        let count = m.visible_count();
                        let band_top = m.pad();
                        let band_bottom = band_top + m.item_height;

                        let clip_mask = ContentMask { bounds };
                        window.with_content_mask(Some(clip_mask), |window| {
                            for i in 0..count {
                                let visual = first + i;
                                if visual < 0 || visual >= m.slots {
                                    continue;
                                }
                                let item_idx = looping_mod(visual, paint_items.len());
                                let label = paint_items[item_idx].as_ref();
                                let cell_y = m.item_y(visual) - paint_st.scroll_y;
                                let cell = FRect::new(0.0, cell_y, bw, m.item_height);
                                let root = cell.deflate(LOOP_ITEM_MARGIN_X, LOOP_ITEM_MARGIN_Y);
                                let content = root.deflate(LOOP_ITEM_CONTENT_X, 0.0);

                                let selected = !paint_st.scrolling && visual == paint_st.midpoint;
                                let hovered =
                                    enabled && !selected && paint_st.hover_visual == Some(visual);
                                let pressed =
                                    enabled && !selected && paint_st.pressed_visual == Some(visual);

                                // Background fill (`looping_item_fill`)
                                if pressed {
                                    paint_fill_rounded(
                                        root.to_bounds(ox, oy),
                                        metrics::CORNER_RADIUS,
                                        paint_colors.subtle_fill_tertiary,
                                        window,
                                    );
                                } else if hovered {
                                    paint_fill_rounded(
                                        root.to_bounds(ox, oy),
                                        metrics::CORNER_RADIUS,
                                        paint_colors.subtle_fill_secondary,
                                        window,
                                    );
                                } else if selected && !accent {
                                    paint_fill_rounded(
                                        content.to_bounds(ox, oy),
                                        metrics::CORNER_RADIUS,
                                        paint_colors.subtle_fill_secondary,
                                        window,
                                    );
                                }

                                let text_rect = FRect::new(
                                    content.x + if left_aligned { 9.0 } else { 0.0 },
                                    content.y + 3.0,
                                    (content.w - if left_aligned { 9.0 } else { 0.0 }).max(0.0),
                                    (content.h - 9.0).max(0.0),
                                );
                                let align = if left_aligned {
                                    TextAlign::Left
                                } else {
                                    TextAlign::Center
                                };
                                let normal_fg = if !enabled {
                                    paint_colors.text_disabled
                                } else if pressed {
                                    paint_colors.text_secondary
                                } else {
                                    paint_colors.text_primary
                                };

                                if accent {
                                    // 3-band pixel clip matching `looping_accent_text` in `flux_looping_record.c:67-85`
                                    let cell_top = cell.y;
                                    let cell_bottom = cell.y + cell.h;
                                    let bands = [
                                        (cell_top, band_top, normal_fg),
                                        (
                                            band_top,
                                            band_bottom,
                                            paint_colors.text_on_accent_primary,
                                        ),
                                        (band_bottom, cell_bottom, normal_fg),
                                    ];
                                    for (t, b, fg) in bands {
                                        let y0 = t.max(cell_top).max(0.0);
                                        let y1 = b.min(cell_bottom).min(bh);
                                        if y1 <= y0 {
                                            continue;
                                        }
                                        let seg_mask = ContentMask {
                                            bounds: FRect::new(0.0, y0, bw, y1 - y0)
                                                .to_bounds(ox, oy),
                                        };
                                        window.with_content_mask(Some(seg_mask), |window| {
                                            paint_text_in_rect(
                                                text_rect,
                                                ox,
                                                oy,
                                                label,
                                                metrics::FONT_SIZE_DEFAULT,
                                                FontWeight::NORMAL,
                                                align,
                                                fg,
                                                false,
                                                window,
                                                cx,
                                            );
                                        });
                                    }
                                } else {
                                    paint_text_in_rect(
                                        text_rect,
                                        ox,
                                        oy,
                                        label,
                                        metrics::FONT_SIZE_DEFAULT,
                                        FontWeight::NORMAL,
                                        align,
                                        normal_fg,
                                        true,
                                        window,
                                        cx,
                                    );
                                }
                            }

                            // Hover up/down repeat buttons (`flux_looping_record`)
                            if enabled && paint_st.pointer_inside {
                                let up = looping_up_rect(bw, bh);
                                let down = looping_down_rect(bw, bh);
                                let (hx, hy) = paint_st.hover_pos.unwrap_or((-1.0, -1.0));
                                let up_hov = up.contains(hx, hy);
                                let down_hov = down.contains(hx, hy);

                                for (rect, is_down, hov, prs) in [
                                    (up, false, up_hov, paint_st.up_pressed),
                                    (down, true, down_hov, paint_st.down_pressed),
                                ] {
                                    paint_fill_rounded(
                                        rect.to_bounds(ox, oy),
                                        0.0,
                                        paint_colors.flyout_background,
                                        window,
                                    );
                                    let fg = if hov || prs {
                                        paint_colors.text_primary
                                    } else {
                                        paint_colors.text_secondary
                                    };
                                    let sz = if prs {
                                        LOOP_GLYPH_PRESSED
                                    } else {
                                        LOOP_GLYPH_SIZE
                                    };
                                    paint_solid_caret(rect, ox, oy, sz, is_down, fg, window);
                                }
                            }
                        });

                        // Keyboard-only focus visual
                        if enabled && focused && paint_st.keyboard_focus {
                            paint_focus_rect(
                                FRect::new(0.0, 0.0, bw, bh),
                                ox,
                                oy,
                                metrics::CORNER_RADIUS,
                                &paint_colors,
                                window,
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
}
