use super::{
    LINE_DELTA, Press, REPEAT_DELAY, REPEAT_INTERVAL, ScrollBar, ScrollEventKind, SharedState,
    geometry::{Parts, Rail},
};
use crate::motion::FluentAnimator;
use gpui::{
    App, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Window,
};
use std::rc::Rc;

pub(super) struct Hits {
    pub viewer: Hitbox,
    pub strip: Hitbox,
    pub drag: Option<Hitbox>,
}

impl ScrollBar {
    fn report(&self, kind: ScrollEventKind, value: f64, w: &mut Window, cx: &mut App) {
        if let Some(cb) = &self.scroll_event {
            cb(kind, value, w, cx);
        }
        if kind != ScrollEventKind::EndScroll
            && let Some(cb) = &self.on_change
        {
            cb(value, w, cx);
        }
    }

    fn jump(&self, value: f64, w: &mut Window, cx: &mut App) {
        if let Some(key) = self.scroll_key {
            FluentAnimator::scroll_set_immediate(
                key,
                self.horizontal.then_some(value as f32),
                (!self.horizontal).then_some(value as f32),
                w,
                cx,
            );
        }
        self.report(ScrollEventKind::ThumbTrack, value, w, cx);
    }

    fn step(&self, state: &SharedState, kind: ScrollEventKind, w: &mut Window, cx: &mut App) {
        use ScrollEventKind::*;
        let range = self.range_now();
        let (small, large) = if self.scroll_handle.is_some() {
            (LINE_DELTA as f64, range.viewport)
        } else {
            (self.small_change, self.large_change)
        };
        let delta = match kind {
            SmallDecrement => -small,
            SmallIncrement => small,
            LargeDecrement => -large,
            LargeIncrement => large,
            _ => return,
        };
        if let Some(key) = self.scroll_key {
            let (dx, dy) = if self.horizontal {
                (delta as f32, 0.)
            } else {
                (0., delta as f32)
            };
            // Both offsets belong to the same handle. An arrow must
            // preserve the perpendicular offset in a two-axis viewport.
            FluentAnimator::scroll_wheel(key, dx, dy, true, true, true, w, cx);
        } else {
            let value = {
                let mut s = state.borrow_mut();
                let Some(press) = &mut s.press else { return };
                let next = (press.value + delta).clamp(range.min, range.max);
                if next == press.value {
                    return;
                }
                press.value = next;
                next
            };
            self.report(kind, value, w, cx);
        }
        w.refresh();
    }

    pub(super) fn cancel(&self, state: &SharedState, w: &mut Window, cx: &mut App) {
        let mut s = state.borrow_mut();
        s.preview = None;
        if let Some(press) = s.press.take()
            && let Some(key) = self.scroll_key
        {
            if press.kind == ScrollEventKind::ThumbTrack {
                FluentAnimator::scroll_set_dragging(key, false, 0., 0., w, cx);
            } else {
                FluentAnimator::scroll_set_button_pressed(key, false, false, w, cx);
            }
        }
    }

    fn press(
        &self,
        state: &SharedState,
        kind: ScrollEventKind,
        local: f32,
        w: &mut Window,
        cx: &mut App,
    ) {
        let value = self.range_now().value;
        let now = FluentAnimator::global(cx).now();
        state.borrow_mut().over_viewer = true;
        state.borrow_mut().press = Some(Press {
            kind,
            started: now,
            active_window: w.is_window_active(),
            origin: local,
            value,
            next_repeat: now + REPEAT_DELAY,
        });
        if kind == ScrollEventKind::ThumbTrack {
            if let Some(key) = self.scroll_key {
                FluentAnimator::scroll_set_dragging(key, true, local, value as f32, w, cx);
            }
        } else {
            if let Some(key) = self.scroll_key {
                let dec = matches!(
                    kind,
                    ScrollEventKind::SmallDecrement | ScrollEventKind::LargeDecrement
                );
                FluentAnimator::scroll_set_button_pressed(key, dec, !dec, w, cx);
            }
            self.step(state, kind, w, cx);
        }
        w.refresh();
    }

    fn drag(
        &self,
        state: &SharedState,
        press: Press,
        local: f32,
        travel: f32,
        w: &mut Window,
        cx: &mut App,
    ) {
        if travel <= 0. {
            return;
        }
        let range = self.range_now();
        let delta = (local - press.origin) as f64 / travel as f64 * range.span();
        let target = (press.value + delta).clamp(range.min, range.max);
        if !target.is_finite() || target == state.borrow().preview.unwrap_or(range.value) {
            return;
        }
        state.borrow_mut().preview = Some(target);
        if !self.deferred {
            self.jump(target, w, cx);
        }
        w.refresh();
    }

    pub(super) fn listen(
        self: &Rc<Self>,
        state: &SharedState,
        rail: Rail,
        parts: Parts,
        hits: Hits,
        window: &mut Window,
        cx: &mut App,
    ) {
        let now = FluentAnimator::global(cx).now();
        // The latest geometry decides whether a repeating page button
        // is still under the pointer as the thumb catches up with it.
        let repeat = {
            let mut s = state.borrow_mut();
            let hover = s.hover;
            s.press.as_mut().and_then(|p| {
                if p.kind == ScrollEventKind::ThumbTrack || now < p.next_repeat {
                    return None;
                }
                p.next_repeat = now + REPEAT_INTERVAL;
                (hover == Some(p.kind)).then_some(*p)
            })
        };
        if let Some(press) = repeat {
            let bar = self.clone();
            let state = state.clone();
            let strip = hits.strip.clone();
            window.defer(cx, move |w, cx| {
                if strip.is_hovered(w)
                    && state
                        .borrow()
                        .press
                        .is_some_and(|p| p.started == press.started)
                {
                    bar.step(&state, press.kind, w, cx);
                }
            });
        }
        window.on_mouse_event({
            let bar = self.clone();
            let state = state.clone();
            let strip = hits.strip.clone();
            move |ev: &MouseDownEvent, phase, w, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && strip.is_hovered(w)
                {
                    let local = rail.local(ev.position);
                    cx.stop_propagation();
                    bar.press(&state, parts.hit(local), local, w, cx);
                }
            }
        });
        window.on_mouse_event({
            let bar = self.clone();
            let state = state.clone();
            let strip = hits.strip.clone();
            let drag = hits.drag.clone();
            move |ev: &MouseMoveEvent, phase, w, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let local = rail.local(ev.position);
                let over = strip.is_hovered(w);
                let inside = over || hits.viewer.is_hovered(w) || bar.peer_hovered(w);
                let (press, refresh, exited) = {
                    let mut s = state.borrow_mut();
                    let exited = s.over_viewer && !inside;
                    s.over_viewer = inside;
                    (s.press, s.hover != over.then(|| parts.hit(local)), exited)
                };
                if (inside || exited)
                    && let Some(key) = bar.scroll_key
                {
                    let anim = FluentAnimator::global_mut(cx);
                    let now = anim.now();
                    let entry = anim.scrolls.entry(key).or_default();
                    let show = entry.activity_expansion(now) < 1.;
                    entry.last_activity_time = now;
                    if show {
                        w.refresh();
                    }
                }
                if refresh {
                    w.refresh();
                }
                if let Some(press) = press {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        bar.cancel(&state, w, cx);
                        w.refresh();
                    } else if press.kind == ScrollEventKind::ThumbTrack
                        && (inside || drag.as_ref().is_some_and(|hit| hit.is_hovered(w)))
                    {
                        bar.drag(&state, press, local, parts.travel, w, cx);
                    }
                }
            }
        });
        window.on_mouse_event({
            let bar = self.clone();
            let state = state.clone();
            move |ev: &MouseUpEvent, phase, w, cx| {
                if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                    return;
                }
                let Some(press) = state.borrow().press else {
                    return;
                };
                let allowed = hits.strip.is_hovered(w)
                    || hits.drag.as_ref().is_some_and(|hit| hit.is_hovered(w));
                let preview = state.borrow_mut().preview.take();
                bar.cancel(&state, w, cx);
                if allowed {
                    if bar.deferred
                        && let Some(value) = preview
                    {
                        bar.jump(value, w, cx);
                    }
                    let value = preview.unwrap_or_else(|| {
                        if press.kind == ScrollEventKind::ThumbTrack || bar.scroll_handle.is_some()
                        {
                            bar.range_now().value
                        } else {
                            press.value
                        }
                    });
                    bar.report(ScrollEventKind::EndScroll, value, w, cx);
                }
                w.refresh();
            }
        });
    }
}
