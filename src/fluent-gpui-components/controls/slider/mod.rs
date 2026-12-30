use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui::{
    AnyElement, App, DispatchPhase, ElementId, FocusHandle, Global, HitboxBehavior, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, px,
};

use super::range_selector::{
    self, RangeSelectorProperty, SelectorEvents, VerticalToolTipPlacement,
};
use crate::motion::{Easing, FluentAnimator, clamp01};
use crate::theme::{ActiveFluentTheme, metrics};

type FloatCallback = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type RangeCallback = Rc<dyn Fn(f32, f32, &mut Window, &mut App)>;

const SLIDER_DRAG_SLACK: f32 = 2.0;
const SLIDER_TRACK_THICK: f32 = 4.0;
const SLIDER_TICK_GAP: f32 = 4.0;
const SLIDER_TICK_BAR: f32 = 4.0;
const SLIDER_TICK_MIN_GAP: f32 = 20.0;

/// Where `Slider` tick marks sit, matching `oxent::TickPlacement`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TickPlacement {
    /// Drawn across the track itself.
    #[default]
    Inline,
    /// Above a horizontal slider, or to the left of a vertical one.
    TopLeft,
    /// Below a horizontal slider, or to the right of a vertical one.
    BottomRight,
    /// Both outer sides.
    Outside,
    /// No tick marks.
    None,
}

/// What a `Slider` snaps pointer movement to. Arrow keys follow the same choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SliderSnap {
    /// Snap drags to `step`. Arrow keys move by `small_change`.
    #[default]
    Step,
    /// Snap drags and arrow keys to the tick frequency.
    Ticks,
}

fn snap_slider(raw: f32, min: f32, max: f32, step: f32) -> f32 {
    let max = max.max(min);
    let span = max - min;
    let step = if step <= f32::EPSILON { span } else { step };
    if step <= f32::EPSILON {
        return min;
    }
    let steps = ((raw - min) / step).round();
    (min + steps * step).clamp(min, max)
}

fn slider_travel(length: f32, thumb: f32) -> f32 {
    (length - thumb).max(1.0)
}

fn slider_pointer_delta(snap: SliderSnap, step: f32, tick: f32) -> f32 {
    if snap == SliderSnap::Ticks && tick > f32::EPSILON {
        tick
    } else {
        step
    }
}

fn slider_key_delta(snap: SliderSnap, tick: f32, small: f32, large: f32, page: bool) -> f32 {
    if page {
        return if large > f32::EPSILON { large } else { small };
    }
    if snap == SliderSnap::Ticks && tick > f32::EPSILON {
        tick
    } else {
        small
    }
}

/// `min_center` is the window coordinate of the minimum thumb center.
/// A vertical slider grows upward, so the minimum sits at the bottom.
fn slider_fraction(pointer: f32, min_center: f32, travel: f32, vertical: bool) -> f32 {
    let delta = if vertical {
        min_center - pointer
    } else {
        pointer - min_center
    };
    (delta / travel.max(1.0)).clamp(0.0, 1.0)
}

fn slider_value_from_main(
    pointer: f32,
    min_center: f32,
    travel: f32,
    vertical: bool,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    let t = slider_fraction(pointer, min_center, travel, vertical);
    snap_slider(min + t * (max - min), min, max, step)
}

#[cfg(test)]
fn slider_value_from_x(
    pointer_x: f32,
    origin_x: f32,
    width: f32,
    thumb: f32,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    slider_value_from_main(
        pointer_x,
        origin_x + thumb * 0.5,
        slider_travel(width, thumb),
        false,
        min,
        max,
        step,
    )
}

#[cfg(test)]
fn slider_value_from_thumb_drag(
    pointer_x: f32,
    grab_x: f32,
    value_at_start: f32,
    width: f32,
    thumb: f32,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    let travel = slider_travel(width, thumb);
    let delta = (pointer_x - grab_x) / travel * (max - min);
    snap_slider(value_at_start + delta, min, max, step)
}

fn clamp_range_thumb(index: u8, value: f32, other: f32, min: f32, max: f32) -> f32 {
    let max = max.max(min);
    let other = other.clamp(min, max);
    if index == 0 {
        value.clamp(min, other)
    } else {
        value.clamp(other, max)
    }
}

fn slider_thumb_key(id: &ElementId, part: u8) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    part.hash(&mut hasher);
    hasher.finish()
}

/// Drive the same visual states as native VisualStateManager in the paired test.
#[cfg(feature = "test-support")]
pub fn set_slider_reference_state(
    id: ElementId,
    hover: bool,
    press: bool,
    w: &mut Window,
    cx: &mut App,
) {
    let key = slider_thumb_key(&id, 0);
    FluentAnimator::set_hovered(key, hover, w, cx);
    FluentAnimator::set_pressed(key, press, w, cx);
}

// Toolkit RangeSelector.xaml and ColorPickerSlider.xaml use
// ControlFastOutSlowInKeySpline. Each thumb owns its transition.
fn toolkit_scale(enabled: bool, hovered: bool, pressed: bool) -> (f32, f64) {
    if !enabled {
        (1.167, 0.167)
    } else if pressed {
        (0.71, 0.250)
    } else if hovered {
        (1.167, 0.250)
    } else {
        (0.86, 0.167)
    }
}

fn center_from_min_edge(pct: f32, main: f32, thumb: f32) -> f32 {
    thumb * 0.5 + pct.clamp(0.0, 1.0) * slider_travel(main, thumb)
}

/// Offsets from the minimum thumb center toward the maximum, in pixels.
/// Mirrors `slider_draw_ticks` in `flux_value_record.c`.
pub(super) fn slider_tick_offsets(span: f32, frequency: f32, travel: f32) -> Vec<f32> {
    if frequency <= f32::EPSILON || span <= f32::EPSILON || travel <= f32::EPSILON {
        return Vec::new();
    }
    if !span.is_finite() || !travel.is_finite() || !frequency.is_finite() {
        return vec![];
    }
    let num_intervals = (span / frequency).max(1.0);
    let mut count = num_intervals.floor() as i32;
    let mut interval_px = (travel / num_intervals).max(1.0);
    if interval_px < SLIDER_TICK_MIN_GAP {
        let ratio = (SLIDER_TICK_MIN_GAP / interval_px).ceil().max(1.0) as i32;
        interval_px *= ratio as f32;
        count /= ratio.max(1);
    }
    // Only iterate drawable ticks. The numeric interval count can exceed
    // i32::MAX for a small step on a wide value range.
    count = count
        .min((travel / interval_px).ceil() as i32)
        .saturating_add(1);
    let mut offsets = Vec::with_capacity(count.max(0) as usize);
    for j in 0..count.max(0) {
        let offset = j as f32 * interval_px;
        if offset <= travel + 0.01 {
            offsets.push(offset.min(travel));
        }
    }
    offsets
}

fn slider_pick_thumb(
    pointer_main: f32,
    min_center: f32,
    travel: f32,
    vertical: bool,
    range: bool,
    pct0: f32,
    pct1: f32,
) -> u8 {
    if !range {
        return 0;
    }
    let center = |pct: f32| {
        let along = pct.clamp(0.0, 1.0) * travel;
        if vertical {
            min_center - along
        } else {
            min_center + along
        }
    };
    let c0 = center(pct0);
    let c1 = center(pct1);
    let d0 = (pointer_main - c0).abs();
    let d1 = (pointer_main - c1).abs();
    if (d0 - d1).abs() > f32::EPSILON {
        if d1 < d0 { 1 } else { 0 }
    } else if vertical {
        if pointer_main < c0 { 1 } else { 0 }
    } else if pointer_main > c0 {
        1
    } else {
        0
    }
}

fn slider_on_key(
    name: &str,
    thumb: u8,
    range: bool,
    min: f32,
    max: f32,
    step: f32,
    tick: f32,
    snap: SliderSnap,
    small: f32,
    large: f32,
    v0: f32,
    v1: f32,
    on_change: &Option<FloatCallback>,
    on_range: &Option<RangeCallback>,
    selector: bool,
    vertical: bool,
    tip: &std::cell::Cell<Option<(u8, f64)>>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if selector {
        let direction = match (vertical, name) {
            (true, "down") | (false, "left") => -1.,
            (true, "up") | (false, "right") => 1.,
            _ => return false,
        };
        let value = if thumb == 0 { v0 } else { v1 };
        let next = range_selector::snap(value + direction * step, min, max, step);
        if value != next
            && let Some(f) = on_range
        {
            if thumb == 0 {
                f(next, v1.max(next), window, cx)
            } else {
                f(v0.min(next), next, window, cx)
            }
        }
        tip.set(Some((thumb, f64::INFINITY)));
        window.refresh();
        return true;
    }
    let (forward, page, jump) = match name {
        "left" | "down" => (Some(false), false, None),
        "right" | "up" => (Some(true), false, None),
        "pagedown" => (Some(false), true, None),
        "pageup" => (Some(true), true, None),
        "home" => (None, false, Some(min)),
        "end" => (None, false, Some(max)),
        _ => return false,
    };
    let current = if thumb == 0 { v0 } else { v1 };
    let other = if thumb == 0 { v1 } else { v0 };
    let delta = slider_key_delta(snap, tick, small, large, page);
    let raw = if let Some(end) = jump {
        snap_slider(end, min, max, slider_pointer_delta(snap, step, tick))
    } else {
        let next = if forward.unwrap_or(false) {
            current + delta
        } else {
            current - delta
        };
        snap_slider(next, min, max, delta.max(0.001))
    };
    let snapped = if range {
        clamp_range_thumb(thumb, raw, other, min, max)
    } else {
        raw
    };
    if range {
        let (lo, hi) = if thumb == 0 {
            (snapped, v1)
        } else {
            (v0, snapped)
        };
        if ((lo - v0).abs() > 1e-4 || (hi - v1).abs() > 1e-4)
            && let Some(cb) = on_range
        {
            cb(lo, hi, window, cx);
        }
    } else if (snapped - v0).abs() > 1e-4
        && let Some(cb) = on_change
    {
        cb(snapped, window, cx);
    }
    true
}

fn style_thumb<E>(
    el: E,
    left: f32,
    top: f32,
    thumb: f32,
    inner: f32,
    fill: Hsla,
    border: Hsla,
    accent: Hsla,
    toolkit: bool,
) -> E
where
    E: Styled + ParentElement,
{
    if toolkit {
        // Layout rounding a scaled div loses most of the 0.71 → 1.167
        // transition. Keep the physical circle's radius fractional in paint.
        return el
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(thumb))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| {
                        w.paint_quad(gpui::quad(
                            b,
                            gpui::Corners::all(px(10.)),
                            fill,
                            gpui::Edges::all(px(1.)),
                            border,
                            gpui::BorderStyle::Solid,
                        ));
                        let center = b.center();
                        super::primitives::paint_disc(
                            center.x.into(),
                            center.y.into(),
                            inner * 0.5,
                            accent,
                            w,
                        );
                    },
                )
                .size_full(),
            );
    }
    let el = el.shadow_xs();
    el.absolute()
        .left(px(left))
        .top(px(top))
        .size(px(thumb))
        .rounded_full()
        .bg(fill)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(inner)).rounded_full().bg(accent))
}

struct SliderCapture {
    selector: Option<SelectorEvents>,
    original: f32,
    key: u64,
    from_thumb: bool,
    origin_main: f32,
    value_at_start: f32,
    last: f32,
    tracking: bool,
    vertical: bool,
    thumb_index: u8,
    range: bool,
    other: f32,
    min: f32,
    max: f32,
    step: f32,
    on_change: Option<FloatCallback>,
    on_range: Option<RangeCallback>,
}

enum SliderChange {
    Value(f32, FloatCallback),
    Range(f32, f32, RangeCallback),
}

#[derive(Default)]
struct SliderPointer {
    capture: Option<SliderCapture>,
}

impl Global for SliderPointer {}

impl SliderPointer {
    fn global_mut(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn captured_thumb(key: u64, cx: &App) -> Option<u8> {
        cx.try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .filter(|cap| cap.key == key)
            .map(|cap| cap.thumb_index)
    }

    fn tracking_thumb(key: u64, cx: &App) -> Option<u8> {
        cx.try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .filter(|cap| cap.key == key && cap.tracking)
            .map(|cap| cap.thumb_index)
    }

    fn begin(
        key: u64,
        pointer_main: f32,
        pointer_cross: f32,
        min_center: f32,
        cross_center: f32,
        travel: f32,
        thumb: f32,
        vertical: bool,
        range: bool,
        pct0: f32,
        pct1: f32,
        v0: f32,
        v1: f32,
        min: f32,
        max: f32,
        step: f32,
        on_change: Option<FloatCallback>,
        on_range: Option<RangeCallback>,
        focus_lo: FocusHandle,
        focus_hi: FocusHandle,
        selector: Option<SelectorEvents>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let previous = cx
            .try_global::<Self>()
            .and_then(|state| state.capture.as_ref().map(|cap| cap.key))
            .filter(|prev| *prev != key);
        if let Some(prev) = previous {
            FluentAnimator::set_pressed(prev, false, window, cx);
        }

        let idx = slider_pick_thumb(
            pointer_main,
            min_center,
            travel,
            vertical,
            range,
            pct0,
            pct1,
        );
        let center = |pct: f32| {
            let along = pct.clamp(0.0, 1.0) * travel;
            if vertical {
                min_center - along
            } else {
                min_center + along
            }
        };
        let visual = if idx == 0 { pct0 } else { pct1 };
        let logical = if idx == 0 { v0 } else { v1 };
        let other = if idx == 0 { v1 } else { v0 };
        let at = center(visual);
        let on_thumb = (pointer_main - at).abs() <= thumb * 0.5
            && (pointer_cross - cross_center).abs() <= thumb * 0.5;
        let value_at_start = if on_thumb {
            min + visual.clamp(0.0, 1.0) * (max - min)
        } else {
            logical
        };
        Self::global_mut(cx).capture = Some(SliderCapture {
            selector: selector.clone(),
            original: logical,
            key,
            from_thumb: on_thumb,
            origin_main: pointer_main,
            value_at_start,
            last: logical,
            tracking: false,
            vertical,
            thumb_index: idx,
            range,
            other,
            min,
            max,
            step,
            on_change,
            on_range,
        });
        FluentAnimator::set_pressed(key, true, window, cx);
        let focus = if idx == 0 { &focus_lo } else { &focus_hi };
        window.focus(focus, cx);
        window.prevent_default();
        if on_thumb && let Some(f) = selector.as_ref().and_then(|s| s.started.as_ref()) {
            f(RangeSelectorProperty::from_thumb(idx), window, cx)
        }
        if !on_thumb {
            let raw = if selector.is_some() {
                range_selector::snap(
                    min + slider_fraction(pointer_main, min_center, travel, vertical) * (max - min),
                    min,
                    max,
                    step,
                )
            } else {
                slider_value_from_main(pointer_main, min_center, travel, vertical, min, max, step)
            };
            let snapped = if range {
                clamp_range_thumb(idx, raw, other, min, max)
            } else {
                raw
            };
            Self::emit(key, snapped, window, cx);
        }
    }

    fn drag_to(
        key: u64,
        pointer_main: f32,
        min_center: f32,
        travel: f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let armed = cx
            .try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .is_some_and(|cap| cap.key == key);
        if !armed {
            return;
        }

        let mut refresh = false;
        let mut snapped_out = None;
        {
            let cap = Self::global_mut(cx).capture.as_mut().unwrap();
            if !cap.tracking {
                if (pointer_main - cap.origin_main).abs() < SLIDER_DRAG_SLACK {
                    return;
                }
                cap.tracking = true;
                refresh = true;
            }
            let raw = if cap.from_thumb {
                let change = if cap.vertical {
                    cap.origin_main - pointer_main
                } else {
                    pointer_main - cap.origin_main
                };
                cap.value_at_start + change / travel.max(1.0) * (cap.max - cap.min)
            } else {
                let t = slider_fraction(pointer_main, min_center, travel, cap.vertical);
                cap.min + t * (cap.max - cap.min)
            };
            let mut snapped = if cap.selector.is_some() {
                range_selector::snap(raw, cap.min, cap.max, cap.step)
            } else {
                snap_slider(raw, cap.min, cap.max, cap.step)
            };
            if cap.range {
                snapped = clamp_range_thumb(cap.thumb_index, snapped, cap.other, cap.min, cap.max);
            }
            if (cap.last - snapped).abs() > 1e-4 {
                snapped_out = Some(snapped);
                refresh = true;
            }
        }
        if refresh {
            window.refresh();
        }
        if let Some(snapped) = snapped_out {
            Self::emit(key, snapped, window, cx);
        }
    }

    fn emit(key: u64, snapped: f32, window: &mut Window, cx: &mut App) {
        let change = {
            let Some(cap) = Self::global_mut(cx).capture.as_mut() else {
                return;
            };
            if cap.key != key || (cap.last - snapped).abs() <= 1e-4 {
                return;
            }
            cap.last = snapped;
            if cap.range {
                let (lo, hi) = if cap.thumb_index == 0 {
                    (snapped, cap.other)
                } else {
                    (cap.other, snapped)
                };
                cap.on_range
                    .clone()
                    .map(|cb| SliderChange::Range(lo, hi, cb))
            } else {
                cap.on_change
                    .clone()
                    .map(|cb| SliderChange::Value(snapped, cb))
            }
        };
        match change {
            Some(SliderChange::Value(value, cb)) => cb(value, window, cx),
            Some(SliderChange::Range(lo, hi, cb)) => cb(lo, hi, window, cx),
            None => {}
        }
    }

    fn end_any(window: &mut Window, cx: &mut App) {
        let key = {
            let Some(cap) = cx
                .try_global::<Self>()
                .and_then(|state| state.capture.as_ref())
            else {
                return;
            };
            cap.key
        };
        cx.global_mut::<Self>().capture = None;
        FluentAnimator::set_pressed(key, false, window, cx);
    }

    fn release(key: u64, hovered: bool, w: &mut Window, cx: &mut App) {
        if Self::captured_thumb(key, cx).is_none() {
            return;
        }
        let cap = Self::global_mut(cx).capture.take().unwrap();
        FluentAnimator::set_pressed(key, false, w, cx);
        if let Some(mut s) = cap.selector {
            // Balance a started drag on capture loss without committing a
            // value through a popup that has occluded the control.
            if !hovered {
                s.changed = None;
            }
            s.finish(
                cap.thumb_index,
                cap.from_thumb,
                cap.original,
                cap.last,
                w,
                cx,
            )
        }
    }
}

struct SliderFocus {
    handles: HashMap<u64, (FocusHandle, FocusHandle)>,
    hot: HashMap<u64, u8>,
}

impl Global for SliderFocus {}

impl SliderFocus {
    fn pair(key: u64, cx: &mut App) -> (FocusHandle, FocusHandle) {
        if let Some(pair) = cx
            .try_global::<Self>()
            .and_then(|state| state.handles.get(&key).cloned())
        {
            return pair;
        }
        let pair = (cx.focus_handle(), cx.focus_handle());
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                handles: HashMap::new(),
                hot: HashMap::new(),
            });
        }
        cx.global_mut::<Self>().handles.insert(key, pair.clone());
        pair
    }

    fn hot(key: u64, cx: &App) -> Option<u8> {
        cx.try_global::<Self>()
            .and_then(|state| state.hot.get(&key).copied())
    }

    fn set_hot(key: u64, thumb: u8, window: &mut Window, cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                handles: HashMap::new(),
                hot: HashMap::new(),
            });
        }
        let hot = &mut cx.global_mut::<Self>().hot;
        if hot.get(&key).copied() != Some(thumb) {
            hot.insert(key, thumb);
            window.refresh();
        }
    }
}

/// WinUI 3 `Slider` with the `flux_value_record.c` thumb scale
/// (`0.86` normal, `1.167` hover, `0.71` pressed).
///
/// A horizontal slider drags along x. A vertical slider grows upward, so the
/// minimum sits at the bottom. A range slider has two thumbs that cannot cross;
/// Tab reaches each thumb.
#[derive(IntoElement)]
pub struct Slider {
    selector: Option<SelectorEvents>,
    channel: Option<(AnyElement, Hsla, f32)>,
    accessible_name: Option<SharedString>,
    id: ElementId,
    header_placement: crate::ControlHeaderPlacement,
    header: Option<SharedString>,
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    range_start: f32,
    range_end: f32,
    is_range: bool,
    vertical: bool,
    width: f32,
    height: f32,
    tick: f32,
    tick_placement: TickPlacement,
    snap: SliderSnap,
    small_change: f32,
    large_change: f32,
    enabled: bool,
    show_value: bool,
    reversed: bool,
    thumb_tooltip: bool,
    tooltip_format: Option<Rc<dyn Fn(f32) -> String>>,
    intermediate: Option<FloatCallback>,
    custom_header: Option<gpui::AnyElement>,
    on_change: Option<FloatCallback>,
    on_range: Option<RangeCallback>,
    on_value_changed: Option<RangeCallback>,
}

impl Slider {
    pub(super) fn selector(mut self, selector: SelectorEvents) -> Self {
        self.selector = Some(selector);
        self
    }
    pub(super) fn channel(mut self, track: AnyElement, ink: Hsla, cross: f32) -> Self {
        self.channel = Some((track, ink, cross));
        self
    }
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            selector: None,
            channel: None,
            id: id.into(),
            accessible_name: None,
            header_placement: Default::default(),
            header: None,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            value: 50.0,
            range_start: 25.0,
            range_end: 75.0,
            is_range: false,
            vertical: false,
            width: 240.0,
            height: 180.0,
            tick: 0.0,
            tick_placement: TickPlacement::Inline,
            snap: SliderSnap::Step,
            small_change: 1.0,
            large_change: 10.0,
            enabled: true,
            show_value: true,
            reversed: false,
            thumb_tooltip: true,
            tooltip_format: None,
            intermediate: None,
            custom_header: None,
            on_change: None,
            on_range: None,
            on_value_changed: None,
        }
    }

    pub fn accessible_name(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_name = Some(label.into());
        self
    }
    pub fn header_placement(mut self, placement: crate::ControlHeaderPlacement) -> Self {
        self.header_placement = placement;
        self
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    // Normalize after all builder calls so range(), value(), and range_values()
    // are order independent. Pointer, keyboard, tooltip and paint use this copy.
    fn normalize(&mut self) {
        if !self.min.is_finite() {
            self.min = 0.;
        }
        if !self.max.is_finite() {
            self.max = 100.;
        }
        self.max = self.max.max(self.min);
        let limit = |x: f32| {
            if x.is_nan() {
                self.min
            } else {
                x.clamp(self.min, self.max)
            }
        };
        self.value = limit(self.value);
        self.range_start = limit(self.range_start);
        self.range_end = limit(self.range_end);
        if self.range_start > self.range_end {
            std::mem::swap(&mut self.range_start, &mut self.range_end);
        }
        if !self.step.is_finite() {
            self.step = 1.;
        }
        if !self.tick.is_finite() {
            self.tick = 0.;
        }
        if !self.small_change.is_finite() {
            self.small_change = 1.;
        }
        if !self.large_change.is_finite() {
            self.large_change = 10.;
        }
        if !self.width.is_finite() {
            self.width = 240.;
        }
        if !self.height.is_finite() {
            self.height = 180.;
        }
    }
    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.001);
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self
    }

    /// Two thumbs that cannot cross. `start` is the lower value.
    pub fn range_values(mut self, start: f32, end: f32) -> Self {
        self.is_range = true;
        if start <= end {
            self.range_start = start;
            self.range_end = end;
        } else {
            self.range_start = end;
            self.range_end = start;
        }
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn tick(mut self, frequency: f32) -> Self {
        self.tick = frequency.max(0.0);
        self
    }

    pub fn tick_placement(mut self, placement: TickPlacement) -> Self {
        self.tick_placement = placement;
        self
    }

    pub fn snap_to(mut self, snap: SliderSnap) -> Self {
        self.snap = snap;
        self
    }

    pub fn small_change(mut self, change: f32) -> Self {
        self.small_change = change.max(0.0);
        self
    }

    pub fn large_change(mut self, change: f32) -> Self {
        self.large_change = change.max(0.0);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn direction_reversed(mut self, value: bool) -> Self {
        self.reversed = value;
        self
    }
    pub fn thumb_tool_tip_enabled(mut self, value: bool) -> Self {
        self.thumb_tooltip = value;
        self
    }
    pub fn thumb_tool_tip_value_converter(mut self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.tooltip_format = Some(Rc::new(f));
        self
    }
    pub fn on_intermediate_value(
        mut self,
        f: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.intermediate = Some(Rc::new(f));
        self
    }
    pub fn header_element(mut self, h: impl IntoElement) -> Self {
        self.custom_header = Some(h.into_any_element());
        self
    }
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Observe the old and new effective values of a single-thumb slider,
    /// including programmatic changes. on_change is the user's requested value.
    pub fn on_value_changed(
        mut self,
        f: impl Fn(f32, f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_value_changed = Some(Rc::new(f));
        self
    }
    pub fn on_range(mut self, f: impl Fn(f32, f32, &mut Window, &mut App) + 'static) -> Self {
        self.is_range = true;
        self.on_range = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Slider {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.normalize();
        let key = slider_thumb_key(&self.id, 0);
        let key_hi = slider_thumb_key(&self.id, 1);
        let selector = self.selector.is_some();
        let toolkit = selector || self.channel.is_some();
        let left_tip = self
            .selector
            .as_ref()
            .is_some_and(|s| s.tip == VerticalToolTipPlacement::Left);
        let tip = window
            .use_keyed_state(("slider-tip", key), cx, |_, _| {
                std::rc::Rc::new(std::cell::Cell::<Option<(u8, f64)>>::new(None))
            })
            .read(cx)
            .clone();
        let keyboard = window.use_keyed_state(("slider-input", key), cx, |_, _| {
            (
                std::cell::Cell::new(false),
                std::cell::Cell::new(None::<u8>),
            )
        });
        if !self.is_range
            && let Some(observer) = self.on_value_changed.take()
        {
            let now = self.value;
            let old = window
                .use_keyed_state(("slider-value", key), cx, |_, _| std::cell::Cell::new(now))
                .read(cx)
                .replace(now);
            if old != now {
                window.defer(cx, move |w, cx| observer(old, now, w, cx));
            }
        }
        let id_label = self.id.to_string();
        let (focus_lo, focus_hi) = SliderFocus::pair(key, cx);
        let colors = cx.fluent_theme().colors.clone();
        let span = (self.max - self.min).max(1e-5);
        let v0 = if self.is_range {
            self.range_start
        } else {
            self.value
        };
        let v1 = if self.is_range {
            self.range_end
        } else {
            self.value
        };
        let pct0_target = clamp01((v0 - self.min) / span);
        let pct1_target = clamp01((v1 - self.min) / span);
        let tracking = SliderPointer::tracking_thumb(key, cx);
        let glide0 = if toolkit || tracking == Some(0) {
            0.0
        } else {
            0.110
        };
        let glide1 = if toolkit || tracking == Some(1) {
            0.0
        } else {
            0.110
        };
        let pct0 =
            FluentAnimator::step_scalar(key, pct0_target, glide0, Easing::OutQuad, window, cx);
        let pct1 = if self.is_range {
            FluentAnimator::step_scalar(key_hi, pct1_target, glide1, Easing::OutQuad, window, cx)
        } else {
            pct0
        };
        let hot = SliderPointer::captured_thumb(key, cx)
            .or_else(|| {
                if toolkit {
                    SliderFocus::hot(key, cx)
                } else {
                    None
                }
            })
            .or_else(|| focus_hi.is_focused(window).then_some(1))
            .or_else(|| focus_lo.is_focused(window).then_some(0))
            .or_else(|| SliderFocus::hot(key, cx))
            .unwrap_or(0);
        let (hovered, pressed) = super::interaction::control_hover_press(key, cx);
        let (scale0, scale1) = if toolkit {
            let mut scale = |i: u8| {
                let (target, duration) =
                    toolkit_scale(self.enabled, hovered && hot == i, pressed && hot == i);
                FluentAnimator::step_scalar(
                    slider_thumb_key(&self.id, 2 + i),
                    target,
                    duration,
                    Easing::Bezier(0., 0., 0., 1.),
                    window,
                    cx,
                )
            };
            (scale(0), if self.is_range { scale(1) } else { 0.86 })
        } else {
            let live = FluentAnimator::step_slider_scale(key, self.enabled, window, cx);
            let idle = if self.enabled { 0.86 } else { live };
            (
                if !self.is_range || hot == 0 {
                    live
                } else {
                    idle
                },
                if hot == 1 { live } else { idle },
            )
        };

        let accent = if !self.enabled {
            colors.accent_disabled
        } else if selector && pressed {
            colors.accent_tertiary
        } else if selector && hovered {
            colors.accent_secondary
        } else {
            colors.accent_default
        };
        let track_bg = if toolkit && self.enabled {
            colors.ctrl_strong_fill_default
        } else {
            colors.ctrl_strong_fill_disabled
        };
        let ink = self.channel.as_ref().map_or(accent, |(_, ink, _)| *ink);
        let thumb_outer = colors.ctrl_solid_fill_default;
        let thumb_border = colors.ctrl_stroke_secondary;
        let tick_color = track_bg;
        let vertical = self.vertical;
        let main = if vertical { self.height } else { self.width };
        let has_ticks = self.tick > f32::EPSILON && self.tick_placement != TickPlacement::None;
        let ticks_outside = has_ticks && self.tick_placement != TickPlacement::Inline;
        let cross = if let Some((_, _, cross)) = &self.channel {
            *cross
        } else if vertical || ticks_outside || selector {
            32.0
        } else {
            28.0
        };
        let thumb = if toolkit {
            18.
        } else {
            metrics::SLIDER_THUMB_OUTER
        };
        let outset = if toolkit { 2. } else { 0. };
        let travel = slider_travel(main, thumb);
        let inner0 = metrics::SLIDER_THUMB_INNER * scale0;
        let inner1 = metrics::SLIDER_THUMB_INNER * scale1;
        let reversed = self.reversed;
        let visual = |p: f32| if reversed { 1. - p } else { p };
        let along0 = visual(pct0) * travel;
        let along1 = visual(pct1) * travel;
        let intermediate = self.intermediate;
        let key_name = move |s: &str| match (reversed, s) {
            (true, "up") => "down",
            (true, "down") => "up",
            (true, "left") => "right",
            (true, "right") => "left",
            (true, "pageup") => "pagedown",
            (true, "pagedown") => "pageup",
            (_, "home") => "home",
            (_, "end") => "end",
            (_, "up") => "up",
            (_, "down") => "down",
            (_, "left") => "left",
            (_, "right") => "right",
            (_, "pageup") => "pageup",
            (_, "pagedown") => "pagedown",
            _ => "",
        };

        let min = self.min;
        let max = self.max;
        let snap_delta = slider_pointer_delta(self.snap, self.step, self.tick);
        let step = self.step;
        let tick = self.tick;
        let snap = self.snap;
        let small = self.small_change;
        let large = self.large_change;
        let enabled = self.enabled;
        let is_range = self.is_range;
        let on_change = self.on_change;
        let on_range = self.on_range;
        let placement = self.tick_placement;

        let pointer_layer = {
            let events = self.selector;
            let tip = tip.clone();
            let on_change = on_change.clone();
            let on_range = on_range.clone();
            let focus_lo = focus_lo.clone();
            let focus_hi = focus_hi.clone();
            canvas(
                |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _cx| {
                    let origin = f32::from(if vertical {
                        bounds.top()
                    } else {
                        bounds.left()
                    });
                    let logical = move |p| if reversed { origin * 2. + main - p } else { p };
                    let min_center = if vertical {
                        f32::from(bounds.origin.y) + main - thumb * 0.5
                    } else {
                        f32::from(bounds.origin.x) + thumb * 0.5
                    };
                    let cross_center = if vertical {
                        f32::from(bounds.origin.x) + cross * 0.5
                    } else {
                        f32::from(bounds.origin.y) + cross * 0.5
                    };
                    window.on_mouse_event({
                        let events = events.clone();
                        let tip = tip.clone();
                        let on_change = on_change.clone();
                        let on_range = on_range.clone();
                        let focus_lo = focus_lo.clone();
                        let focus_hi = focus_hi.clone();
                        let hitbox = hitbox.clone();
                        move |event: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble
                                || event.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            cx.stop_propagation();
                            tip.set(None);
                            if !enabled {
                                return;
                            }
                            let pointer_main = if vertical {
                                f32::from(event.position.y)
                            } else {
                                f32::from(event.position.x)
                            };
                            let pointer_main = logical(pointer_main);
                            let pointer_cross = if vertical {
                                f32::from(event.position.x)
                            } else {
                                f32::from(event.position.y)
                            };
                            SliderPointer::begin(
                                key,
                                pointer_main,
                                pointer_cross,
                                min_center,
                                cross_center,
                                travel,
                                thumb,
                                vertical,
                                is_range,
                                pct0,
                                pct1,
                                v0,
                                v1,
                                min,
                                max,
                                snap_delta,
                                on_change.clone(),
                                on_range.clone(),
                                focus_lo.clone(),
                                focus_hi.clone(),
                                events.clone(),
                                window,
                                cx,
                            );
                        }
                    });
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let pointer_main = if vertical {
                                f32::from(event.position.y)
                            } else {
                                f32::from(event.position.x)
                            };
                            let pointer_main = logical(pointer_main);
                            if !event.dragging() {
                                if is_range && hitbox.is_hovered(window) {
                                    let idx = slider_pick_thumb(
                                        pointer_main,
                                        min_center,
                                        travel,
                                        vertical,
                                        true,
                                        pct0,
                                        pct1,
                                    );
                                    SliderFocus::set_hot(key, idx, window, cx);
                                }
                                SliderPointer::end_any(window, cx);
                                return;
                            }
                            if !hitbox.is_hovered(window) {
                                return;
                            }
                            if SliderPointer::captured_thumb(key, cx).is_some()
                                && let Some(cb) = &intermediate
                            {
                                cb(
                                    min + slider_fraction(
                                        pointer_main,
                                        min_center,
                                        travel,
                                        vertical,
                                    ) * (max - min),
                                    window,
                                    cx,
                                )
                            }
                            SliderPointer::drag_to(
                                key,
                                pointer_main,
                                min_center,
                                travel,
                                window,
                                cx,
                            );
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if event.button == MouseButton::Left
                            && SliderPointer::captured_thumb(key, cx).is_some()
                            && (phase == DispatchPhase::Bubble || !hitbox.is_hovered(window))
                        {
                            // Always release capture. Covered gestures never emit a value.
                            SliderPointer::release(key, hitbox.is_hovered(window), window, cx);
                        }
                    });
                },
            )
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w(px(if vertical { cross } else { main }))
            .h(px(if vertical { main } else { cross }))
        };

        let pct0 = visual(pct0);
        let pct1 = visual(pct1);
        let track_cross = (cross - SLIDER_TRACK_THICK) * 0.5;
        let (rail, fill) = if vertical {
            let rail = div()
                .absolute()
                .left(px(track_cross))
                .top(px(0.0))
                .w(px(SLIDER_TRACK_THICK))
                .h(px(main))
                .rounded_full()
                .bg(track_bg);
            let (top, height) = if is_range {
                let t0 = main - center_from_min_edge(pct0, main, thumb);
                let t1 = main - center_from_min_edge(pct1, main, thumb);
                (t0.min(t1), (t0 - t1).abs())
            } else {
                let center = center_from_min_edge(pct0, main, thumb);
                if reversed {
                    (0., main - center)
                } else {
                    (main - center, center)
                }
            };
            let fill = div()
                .absolute()
                .left(px(track_cross))
                .top(px(top))
                .w(px(SLIDER_TRACK_THICK))
                .h(px(height.max(0.0)))
                .rounded_full()
                .bg(accent);
            (rail, fill)
        } else {
            let rail = div()
                .absolute()
                .left(px(0.0))
                .top(px(track_cross))
                .w(px(main))
                .h(px(SLIDER_TRACK_THICK))
                .rounded_full()
                .bg(track_bg);
            let (left, width) = if is_range {
                let c0 = center_from_min_edge(pct0, main, thumb);
                let c1 = center_from_min_edge(pct1, main, thumb);
                (c0.min(c1), (c0 - c1).abs())
            } else {
                let length = center_from_min_edge(pct0, main, thumb);
                if reversed {
                    (length, main - length)
                } else {
                    (0., length)
                }
            };
            let fill = div()
                .absolute()
                .left(px(left))
                .top(px(track_cross))
                .w(px(width.max(0.0)))
                .h(px(SLIDER_TRACK_THICK))
                .rounded_full()
                .bg(accent);
            (rail, fill)
        };

        let mut ticks: Vec<AnyElement> = Vec::new();
        if has_ticks {
            let (lead, trail) = {
                let near = track_cross;
                (
                    near - SLIDER_TICK_GAP - SLIDER_TICK_BAR,
                    near + SLIDER_TRACK_THICK + SLIDER_TICK_GAP,
                )
            };
            let draw_lead = matches!(
                placement,
                TickPlacement::TopLeft | TickPlacement::Outside | TickPlacement::Inline
            );
            let draw_trail = matches!(
                placement,
                TickPlacement::BottomRight | TickPlacement::Outside
            );
            let draw_inline = placement == TickPlacement::Inline;
            for offset in slider_tick_offsets(span, tick, travel) {
                let offset = if reversed { travel - offset } else { offset };
                let main_at = if vertical {
                    main - thumb * 0.5 - offset
                } else {
                    thumb * 0.5 + offset
                };
                let pos = main_at - 0.5;
                if vertical {
                    if draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(track_cross))
                                .top(px(pos))
                                .w(px(SLIDER_TRACK_THICK))
                                .h(px(1.0))
                                .bg(colors.ctrl_fill_input_active)
                                .into_any_element(),
                        );
                    }
                    if draw_lead && !draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(lead))
                                .top(px(pos))
                                .w(px(SLIDER_TICK_BAR))
                                .h(px(1.0))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                    if draw_trail {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(trail))
                                .top(px(pos))
                                .w(px(SLIDER_TICK_BAR))
                                .h(px(1.0))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                } else {
                    if draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(pos))
                                .top(px(track_cross))
                                .w(px(1.0))
                                .h(px(SLIDER_TRACK_THICK))
                                .bg(colors.ctrl_fill_input_active)
                                .into_any_element(),
                        );
                    }
                    if draw_lead && !draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(pos))
                                .top(px(lead))
                                .w(px(1.0))
                                .h(px(SLIDER_TICK_BAR))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                    if draw_trail {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(pos))
                                .top(px(trail))
                                .w(px(1.0))
                                .h(px(SLIDER_TICK_BAR))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                }
            }
        }

        let thumb_cross = (cross - thumb) * 0.5;
        let (left0, top0) = if vertical {
            (thumb_cross, main - thumb - along0)
        } else {
            (along0, thumb_cross)
        };
        let (left1, top1) = if vertical {
            (thumb_cross, main - thumb - along1)
        } else {
            (along1, thumb_cross)
        };

        let label = self.accessible_name.or_else(|| self.header.clone());
        let access = |thumb: u8, node: gpui::Stateful<gpui::Div>| {
            let upper = thumb == 1;
            let value = if upper { v1 } else { v0 };
            let low = if upper { v0 } else { min };
            let high = if is_range && !upper { v1 } else { max };
            let mut name = label.clone();
            if is_range {
                let part = if upper { "End" } else { "Start" };
                name = Some(format!("{} {part}", name.as_deref().unwrap_or("Range")).into());
            }
            let info = super::accessibility::NumericValue {
                name,
                enabled,
                value: Some(value.into()),
                min: low.into(),
                max: high.into(),
                step: slider_key_delta(snap, tick, small, large, false).into(),
            };
            let range = on_range.clone();
            let single = on_change.clone();
            let writable = if is_range {
                range.is_some()
            } else {
                single.is_some()
            };
            let update: super::callbacks::UiEvent<f64> = Rc::new(move |raw, w, cx| {
                let result = if selector {
                    range_selector::snap(raw as f32, min, max, snap_delta)
                } else {
                    snap_slider(raw as f32, min, max, snap_delta)
                }
                .clamp(low, high);
                if (result - value).abs() <= 1e-4 {
                    return;
                }
                if is_range {
                    if let Some(change) = &range {
                        if upper {
                            change(v0, result, w, cx)
                        } else {
                            change(result, v1, w, cx)
                        }
                    }
                } else if let Some(change) = &single {
                    change(result, w, cx)
                }
            });
            info.bind(node, gpui::Role::Slider, writable.then_some(update))
                .aria_orientation(if vertical {
                    gpui::Orientation::Vertical
                } else {
                    gpui::Orientation::Horizontal
                })
        };
        let rail = if let Some((channel, _, _)) = self.channel {
            channel
        } else {
            div()
                .absolute()
                .inset_0()
                .child(rail)
                .child(fill)
                .into_any_element()
        };
        #[cfg(feature = "test-support")]
        let anchor_key = crate::anim_key(&self.id);
        let mut track = access(0, div().id(self.id))
            .relative()
            .flex_shrink_0()
            .w(px(if vertical { cross } else { main }))
            .h(px(if vertical { main } else { cross }))
            .child(rail)
            .children(ticks)
            .child(pointer_layer)
            .child(style_thumb(
                div(),
                left0 - outset,
                top0 - outset,
                thumb + 2. * outset,
                inner0,
                thumb_outer,
                thumb_border,
                ink,
                toolkit,
            ));

        #[cfg(feature = "test-support")]
        {
            track = track.child(crate::anchor_bounds_tracker(anchor_key));
        }
        if is_range {
            let mut hi = style_thumb(
                access(
                    1,
                    div().id(ElementId::Name(format!("{id_label}-hi").into())),
                ),
                left1 - outset,
                top1 - outset,
                thumb + 2. * outset,
                inner1,
                thumb_outer,
                thumb_border,
                accent,
                toolkit,
            );
            if enabled {
                let tip = tip.clone();
                let on_change_hi = on_change.clone();
                let on_range_hi = on_range.clone();
                hi = hi
                    .track_focus(&focus_hi.clone().tab_stop(enabled).tab_index(1))
                    .tab_index(1)
                    .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                        if slider_on_key(
                            key_name(ev.keystroke.key.as_str()),
                            1,
                            true,
                            min,
                            max,
                            step,
                            tick,
                            snap,
                            small,
                            large,
                            v0,
                            v1,
                            &on_change_hi,
                            &on_range_hi,
                            selector,
                            vertical,
                            &tip,
                            window,
                            cx,
                        ) {
                            cx.stop_propagation();
                        }
                    });
            }
            track = track.child(hi);
        }

        let focused_thumb = if focus_lo.is_focused(window) {
            Some(0)
        } else if is_range && focus_hi.is_focused(window) {
            Some(1)
        } else {
            None
        };
        let focused = focused_thumb.is_some();
        let (keyboard_focus, last) = keyboard.read(cx);
        if last.replace(focused_thumb) != focused_thumb {
            keyboard_focus.set(focused && window.last_input_was_keyboard());
        }
        if focused && enabled && keyboard_focus.get() && window.last_input_was_keyboard() {
            if toolkit {
                let (x, y) = if focus_hi.is_focused(window) {
                    (left1, top1)
                } else {
                    (left0, top0)
                };
                track = track.child(
                    div()
                        .absolute()
                        .left(px(x - outset))
                        .top(px(y - outset))
                        .size(px(thumb + 2. * outset))
                        .child(super::interaction::focus_ring_overlay(
                            11.,
                            0.,
                            colors.focus_stroke_outer,
                            colors.focus_stroke_inner,
                        )),
                );
            } else {
                track = track.child(
                    div()
                        .absolute()
                        .inset(px(-3.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(accent),
                );
            }
        }

        if enabled {
            let tip = tip.clone();
            let on_release = tip.clone();
            let (down, up) = (keyboard.clone(), keyboard.clone());
            let on_change_key = on_change.clone();
            let on_range_key = on_range.clone();
            track = track
                .tab_group()
                .tab_index(0)
                .capture_any_mouse_down(move |_, _, cx| down.read(cx).0.set(false))
                .capture_any_mouse_up(move |_, _, cx| up.read(cx).0.set(false))
                .capture_key_down(move |event, w, cx| {
                    if !key_name(event.keystroke.key.as_str()).is_empty() {
                        keyboard.read(cx).0.set(true);
                        w.refresh()
                    }
                })
                .on_key_up(move |ev, w, cx| {
                    if selector
                        && matches!(ev.keystroke.key.as_str(), "left" | "right" | "up" | "down")
                        && let Some((i, _)) = on_release.get()
                    {
                        on_release.set(Some((i, FluentAnimator::global(cx).now() + 1.)));
                        w.refresh()
                    }
                })
                .track_focus(&focus_lo.clone().tab_stop(enabled))
                .on_hover(move |hovered, w, cx| FluentAnimator::set_hovered(key, *hovered, w, cx))
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    if slider_on_key(
                        key_name(ev.keystroke.key.as_str()),
                        0,
                        is_range,
                        min,
                        max,
                        step,
                        tick,
                        snap,
                        small,
                        large,
                        v0,
                        v1,
                        &on_change_key,
                        &on_range_key,
                        selector,
                        vertical,
                        &tip,
                        window,
                        cx,
                    ) {
                        cx.stop_propagation();
                    }
                });
        }

        let key_tip = tip.get().and_then(|(idx, until)| {
            if focused_thumb == Some(idx)
                && window.last_input_was_keyboard()
                && until > FluentAnimator::global(cx).now()
            {
                if until.is_finite() {
                    window.request_animation_frame();
                }
                Some(idx)
            } else {
                tip.set(None);
                None
            }
        });
        if enabled
            && self.thumb_tooltip
            && let Some(which) = SliderPointer::captured_thumb(key, cx).or(key_tip)
        {
            let (x, y, value) = if which == 0 {
                (left0, top0, v0)
            } else {
                (left1, top1, v1)
            };
            let label = self
                .tooltip_format
                .map_or_else(|| value.to_string(), |f| f(value));
            let tip = div()
                .occlude()
                .rounded(px(4.))
                .shadow_md()
                .py(px(4.))
                .px(px(8.))
                .bg(colors.flyout_background)
                .border_1()
                .border_color(colors.flyout_border)
                .text_size(px(12.))
                .text_color(colors.text_primary)
                .child(label);
            track = track.child(
                gpui::deferred(
                    div()
                        .absolute()
                        .left(px(if vertical && left_tip {
                            x - 48.
                        } else if vertical {
                            x + thumb + 8.
                        } else {
                            x - 6.
                        }))
                        .top(px(if vertical {
                            y - 4.
                        } else if selector {
                            -52.
                        } else {
                            -32.
                        }))
                        .child(tip),
                )
                .with_priority(10),
            );
        }
        let show_value = self.show_value;
        let mut header = self.custom_header.or_else(|| {
            self.header.map(|s| {
                div()
                    .text_color(colors.text_primary)
                    .child(s)
                    .into_any_element()
            })
        });
        let side = if self.header_placement == crate::ControlHeaderPlacement::Left {
            header
                .take()
                .map(|h| div().text_size(px(13.)).child(h).into_any_element())
        } else {
            None
        };
        let value_text = self.value;
        let range_start = self.range_start;
        let range_end = self.range_end;
        let step_display = self.step;
        let mut col = div().flex().flex_col().gap(px(4.0)).flex_shrink_0();
        if header.is_some() || show_value {
            let header_w = if vertical { cross } else { main };
            let mut hdr = div()
                .w(px(header_w))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(13.0));
            hdr = hdr.child(header.unwrap_or_else(|| div().into_any_element()));
            if show_value {
                let fmt = |value: f32| {
                    if (step_display - step_display.round()).abs() < 1e-4 {
                        format!("{}", value.round() as i32)
                    } else {
                        format!("{:.2}", value)
                    }
                };
                let formatted = if is_range {
                    format!("{} - {}", fmt(range_start), fmt(range_end))
                } else {
                    fmt(value_text)
                };
                hdr = hdr.child(div().text_color(colors.text_secondary).child(formatted));
            }
            col = col.child(hdr);
        }
        self.header_placement.wrap(side, col.child(track), 4.)
    }
}

pub fn slider(id: impl Into<ElementId>) -> Slider {
    Slider::new(id)
}

#[cfg(test)]
mod slider_tests {
    #[test]
    fn toolkit_spline_durations_match_range_selector_and_channel_templates() {
        assert_eq!(super::toolkit_scale(true, false, false), (0.86, 0.167));
        assert_eq!(super::toolkit_scale(true, true, false), (1.167, 0.250));
        assert_eq!(super::toolkit_scale(true, true, true), (0.71, 0.250));
        assert_eq!(super::toolkit_scale(false, true, true), (1.167, 0.167));
    }
    use super::{
        clamp_range_thumb, slider_tick_offsets, slider_value_from_main,
        slider_value_from_thumb_drag, slider_value_from_x, snap_slider,
    };

    #[test]
    fn snap_is_relative_to_min() {
        assert!((snap_slider(1.12, 0.0, 5.0, 0.25) - 1.0).abs() < 1e-4);
        assert!((snap_slider(100.0, 0.0, 100.0, 1.0) - 100.0).abs() < 1e-4);
        assert!((snap_slider(-10.0, 0.0, 100.0, 1.0) - 0.0).abs() < 1e-4);
    }

    #[test]
    fn absolute_x_maps_thumb_center_to_ends() {
        let thumb = 20.0;
        let width = 280.0;
        let origin = 10.0;
        let at_min =
            slider_value_from_x(origin + thumb * 0.5, origin, width, thumb, 0.0, 100.0, 1.0);
        let at_max = slider_value_from_x(
            origin + width - thumb * 0.5,
            origin,
            width,
            thumb,
            0.0,
            100.0,
            1.0,
        );
        assert!((at_min - 0.0).abs() < 1e-3);
        assert!((at_max - 100.0).abs() < 1e-3);
    }

    #[test]
    fn thumb_drag_keeps_grab_offset() {
        let thumb = 20.0;
        let width = 280.0;
        let moved = slider_value_from_thumb_drag(126.0, 100.0, 40.0, width, thumb, 0.0, 100.0, 1.0);
        // travel = 260px; 26px is 10% of the range.
        assert!((moved - 50.0).abs() < 1e-3);
    }

    #[test]
    fn vertical_minimum_sits_at_the_bottom() {
        let at_bottom = slider_value_from_main(200.0, 200.0, 160.0, true, 0.0, 100.0, 1.0);
        let at_top = slider_value_from_main(40.0, 200.0, 160.0, true, 0.0, 100.0, 1.0);
        assert!((at_bottom - 0.0).abs() < 1e-3);
        assert!((at_top - 100.0).abs() < 1e-3);
    }

    #[test]
    fn range_thumbs_cannot_cross() {
        assert!((clamp_range_thumb(0, 80.0, 70.0, 0.0, 100.0) - 70.0).abs() < 1e-4);
        assert!((clamp_range_thumb(1, 20.0, 30.0, 0.0, 100.0) - 30.0).abs() < 1e-4);
    }

    #[test]
    fn very_fine_ticks_do_not_allocate_per_logical_interval() {
        let ticks = slider_tick_offsets(1.0e30, 0.001, 200.);
        assert!(!ticks.is_empty() && ticks.len() <= 201);
        assert!(ticks.iter().all(|x| x.is_finite() && *x <= 200.));
    }
    #[test]
    fn tick_marks_include_both_ends() {
        let offsets = slider_tick_offsets(100.0, 20.0, 200.0);
        assert_eq!(offsets.len(), 6);
        assert!((offsets[0] - 0.0).abs() < 1e-3);
        assert!((offsets[5] - 200.0).abs() < 1e-3);
    }
}
