mod geometry;
mod input;
mod paint;
#[cfg(test)]
mod tests;

use crate::controls::callbacks::{UiEvent, UiPair};
use crate::motion::{
    ANIM_FAST_SECS, FluentAnimator, SCROLL_ACTIVITY_HOLD_SECS, SCROLLBAR_SMALL_CHANGE, anim_key,
    scroll_bar::{BarTransition, BarVisual},
};
use crate::theme::{ActiveFluentTheme, metrics};
use geometry::{Rail, Range};
use gpui::{
    App, Bounds, ElementId, HitboxBehavior, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, ScrollHandle, Styled, Window, canvas, div, px,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const BAR_SIZE: f32 = metrics::SCROLLBAR_SIZE;
// RepeatButton.Delay defaults to 500 ms. The scrollbar template sets Interval.
const REPEAT_DELAY: f64 = 0.500;
const REPEAT_INTERVAL: f64 = 0.050;
const LINE_DELTA: f32 = SCROLLBAR_SMALL_CHANGE / 3.;

/// WinUI 3 `ScrollBar` indicator mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBarIndicatorMode {
    None,
    Touch,
    #[default]
    Mouse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollEventKind {
    SmallDecrement,
    SmallIncrement,
    LargeDecrement,
    LargeIncrement,
    ThumbTrack,
    EndScroll,
}

#[derive(Clone, Copy)]
struct Press {
    kind: ScrollEventKind,
    started: f64,
    active_window: bool,
    origin: f32,
    value: f64,
    next_repeat: f64,
}

/// Per-window, per-axis state. No callbacks or handles survive unmount.
#[derive(Default)]
struct State {
    hover: Option<ScrollEventKind>,
    over_viewer: bool,
    window_hovered: bool,
    press: Option<Press>,
    preview: Option<f64>,
    last_position: Option<f64>,
    pinned: bool,
    transition: BarTransition,
    wake_at: Option<f64>,
    displayed: Option<ScrollBarIndicatorMode>,
    fade_start: Option<f64>,
}

type SharedState = Rc<RefCell<State>>;
/// ScrollViewer keeps both indicators visible while each axis expands independently.
/// Both hitboxes are available once prepaint has finished.
pub(super) type BarPair = Rc<[std::cell::Cell<Option<gpui::HitboxId>>; 2]>;

impl State {
    // On Windows WM_MOUSELEAVE changes window hover without updating
    // mouse_position. Discard the last in-window hit until the next input.
    fn window_exit(&mut self, hovered: bool) -> bool {
        let exited = self.window_hovered && !hovered && self.over_viewer;
        self.window_hovered = hovered;
        if exited {
            self.over_viewer = false;
        }
        exited
    }

    fn dragging(&self) -> bool {
        self.press
            .is_some_and(|p| p.kind == ScrollEventKind::ThumbTrack)
    }

    /// Only redraw continuously during a transition. Coalesce pointer
    /// activity into one pending wake-up during the long idle delays.
    fn schedule(state: &SharedState, now: f64, at: Option<f64>, window: &Window, cx: &mut App) {
        let Some(at) = at else { return };
        if at <= now {
            FluentAnimator::schedule_frame(window, cx);
            return;
        }
        let mut s = state.borrow_mut();
        if s.wake_at.is_some_and(|t| t > now && t <= at) {
            return;
        }
        s.wake_at = Some(at);
        let weak = Rc::downgrade(state);
        let delay = Duration::from_secs_f64(at - now);
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(delay).await;
                let Some(s) = weak.upgrade() else {
                    return;
                };
                if s.borrow().wake_at == Some(at) {
                    s.borrow_mut().wake_at = None;
                    let _ = cx.update(|w, _| w.refresh());
                }
            })
            .detach();
    }
}

/// A Fluent scrollbar for a numeric range or an existing GPUI scroll handle.
/// The two modes share geometry, hit testing and WinUI indicator storyboards.
/// An overlay follows the host viewport without reserving content space.
#[derive(IntoElement)]
pub struct ScrollBar {
    always_visible: Option<bool>,
    pair: Option<BarPair>,
    deferred: bool,
    scroll_event: Option<UiPair<ScrollEventKind, f64>>,
    id: ElementId,
    horizontal: bool,
    overlay: bool,
    minimum: f64,
    maximum: f64,
    value: f64,
    viewport_size: Option<f64>,
    viewport_ratio: f32,
    small_change: f64,
    large_change: f64,
    indicator_mode: ScrollBarIndicatorMode,
    enabled: bool,
    length: f32,
    scroll_key: Option<u64>,
    scroll_handle: Option<ScrollHandle>,
    content_len: f32,
    viewport_len: f32,
    on_change: Option<UiEvent<f64>>,
}

impl ScrollBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            horizontal: false,
            overlay: false,
            minimum: 0.0,
            maximum: 100.0,
            value: 0.0,
            viewport_size: None,
            viewport_ratio: 0.3,
            small_change: 1.0,
            large_change: 10.0,
            indicator_mode: ScrollBarIndicatorMode::Mouse,
            enabled: true,
            length: 200.0,
            scroll_key: None,
            scroll_handle: None,
            content_len: 0.0,
            viewport_len: 0.0,
            on_change: None,
            always_visible: None,
            pair: None,
            deferred: false,
            scroll_event: None,
        }
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Override the system scrollbar preference for this instance. With
    /// `false`, the bar stays slim until the pointer dwells on it.
    pub fn always_visible(mut self, enabled: bool) -> Self {
        self.always_visible = Some(enabled);
        self
    }
    pub(super) fn paired(mut self, pair: Option<BarPair>) -> Self {
        self.pair = pair;
        self
    }

    pub fn deferred_scrolling(mut self, enabled: bool) -> Self {
        self.deferred = enabled;
        self
    }
    pub fn on_scroll(
        mut self,
        f: impl Fn(ScrollEventKind, f64, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.scroll_event = Some(Rc::new(f));
        self
    }
    pub fn overlay(mut self, overlay: bool) -> Self {
        self.overlay = overlay;
        self
    }

    pub fn min(mut self, minimum: impl Into<f64>) -> Self {
        self.minimum = minimum.into();
        if self.maximum < self.minimum {
            self.maximum = self.minimum;
        }
        self
    }

    pub fn max(mut self, maximum: impl Into<f64>) -> Self {
        let m = maximum.into();
        self.maximum = if m > self.minimum { m } else { self.minimum };
        self
    }

    pub fn range(mut self, min: impl Into<f64>, max: impl Into<f64>) -> Self {
        let lo = min.into();
        let hi = max.into();
        self.minimum = lo;
        self.maximum = if hi > lo { hi } else { lo };
        self
    }

    pub fn value(mut self, value: impl Into<f64>) -> Self {
        self.value = value.into();
        self
    }

    pub fn viewport_size(mut self, viewport: impl Into<f64>) -> Self {
        self.viewport_size = Some(viewport.into().max(0.0));
        self
    }

    pub fn viewport_ratio(mut self, ratio: f32) -> Self {
        self.viewport_ratio = ratio.clamp(0.1, 0.9);
        self
    }

    pub fn small_change(mut self, change: impl Into<f64>) -> Self {
        self.small_change = change.into().max(0.0);
        self
    }

    pub fn large_change(mut self, change: impl Into<f64>) -> Self {
        self.large_change = change.into().max(0.0);
        self
    }

    pub fn indicator_mode(mut self, mode: ScrollBarIndicatorMode) -> Self {
        self.indicator_mode = mode;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Share a `SmoothScrollState` key with an owning `ScrollViewer` or popup container so
    /// wheel activity and smooth stepping stay synchronized.
    pub fn scroll_key(mut self, key: u64) -> Self {
        self.scroll_key = Some(key);
        self
    }

    /// Bind this `ScrollBar` directly to a GPUI `ScrollHandle` for real-time smooth wheel sync,
    /// smooth arrow/page stepping, and relative-offset pointer drag scrolling.
    pub fn scroll_handle(
        mut self,
        handle: ScrollHandle,
        content_len: f32,
        viewport_len: f32,
    ) -> Self {
        self.scroll_handle = Some(handle);
        self.content_len = content_len;
        self.viewport_len = viewport_len;
        self
    }

    pub fn length(mut self, length: f32) -> Self {
        self.length = length.max(1.0);
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl ScrollBar {
    fn range_now(&self) -> Range {
        if let Some(handle) = &self.scroll_handle {
            let size = handle.bounds().size;
            let limit = handle.max_offset();
            let offset = handle.offset();
            let (extent, viewport, value) = if self.horizontal {
                (limit.x, size.width, -offset.x)
            } else {
                (limit.y, size.height, -offset.y)
            };
            let viewport = if viewport > px(0.) {
                f32::from(viewport)
            } else {
                self.viewport_len
            };
            let max = if extent > px(0.) {
                f32::from(extent)
            } else {
                (self.content_len - viewport).max(0.)
            };
            return Range {
                min: 0.,
                max: max as f64,
                value: f32::from(value).clamp(0., max) as f64,
                viewport: viewport as f64,
            };
        }
        let ratio = self.viewport_ratio as f64;
        Range {
            min: self.minimum,
            max: self.maximum,
            value: self.value.clamp(self.minimum, self.maximum),
            viewport: self
                .viewport_size
                .unwrap_or_else(|| (self.maximum - self.minimum) * ratio / (1. - ratio)),
        }
    }

    fn peer_hovered(&self, window: &Window) -> bool {
        self.pair.as_ref().is_some_and(|pair| {
            pair[usize::from(!self.horizontal)]
                .get()
                .is_some_and(|id| id.is_hovered(window))
        })
    }

    fn paint_frame(
        self: &Rc<Self>,
        state: &SharedState,
        rail: Rail,
        mut range: Range,
        hits: Option<input::Hits>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let lost_activation = state
            .borrow()
            .press
            .is_some_and(|press| press.active_window && !window.is_window_active());
        if hits.is_none() || lost_activation {
            self.cancel(state, window, cx);
        }
        let animator = FluentAnimator::global(cx);
        let now = animator.now();
        let animate = animator.animations_enabled();
        let pinned = self
            .always_visible
            .unwrap_or_else(|| !animator.auto_hide_scroll_bars());
        let mut s = state.borrow_mut();
        if let Some(value) = s.preview {
            range.value = value.clamp(range.min, range.max);
        }

        let mut wake = None;
        let mut schedule = |t: f64| wake = Some(t.min(wake.unwrap_or(t)));
        let hidden = self.indicator_mode == ScrollBarIndicatorMode::None
            || (!self.enabled && self.indicator_mode == ScrollBarIndicatorMode::Mouse);
        let mode = if hidden {
            // A disabled mouse thumb fades away, while a disabled panning
            // indicator stays visible with the disabled brush.
            let Some(mode) = s.displayed else { return };
            let start = *s.fade_start.get_or_insert(now);
            if !animate || now - start >= ANIM_FAST_SECS {
                *s = State::default();
                return;
            }
            schedule(now);
            mode
        } else {
            // The mouse move that restored the interactive strips was delivered
            // to the viewer while the touch indicator had no hitbox.
            if s.displayed == Some(ScrollBarIndicatorMode::Touch)
                && let Some(h) = &hits
            {
                s.over_viewer = h.strip.is_hovered(window) || h.viewer.is_hovered(window);
            }
            s.displayed = Some(self.indicator_mode);
            s.fade_start = None;
            self.indicator_mode
        };

        let touch = mode == ScrollBarIndicatorMode::Touch;
        let parts = rail.parts(range, touch, window.scale_factor());
        let exited = s.window_exit(window.is_window_hovered());
        let has_pointer = s.window_hovered || s.over_viewer;
        let hover = hits
            .as_ref()
            .filter(|h| has_pointer && h.strip.is_hovered(window))
            .map(|_| parts.hit(rail.local(window.mouse_position())));
        let changed = s
            .last_position
            .replace(range.value)
            .is_some_and(|v| v != range.value);
        let entered_or_left = s.hover.is_some() != hover.is_some();
        if hover != s.hover
            && let Some(press) = &mut s.press
            && hover == Some(press.kind)
        {
            press.next_repeat = now + REPEAT_DELAY;
        }
        s.hover = hover;
        let active = hover.is_some() || s.press.is_some();
        let mut opacity = 1.;
        if let Some(key) = self.scroll_key {
            let entry = FluentAnimator::global_mut(cx)
                .scrolls
                .entry(key)
                .or_default();
            if changed || entered_or_left || exited || (s.pinned && !pinned) {
                entry.last_activity_time = now;
            }
            s.pinned = pinned;
            let peer_hovered = has_pointer && self.peer_hovered(window);
            let held =
                active || peer_hovered || entry.dragging || entry.dec_pressed || entry.inc_pressed;
            if !pinned && !held {
                let delay = if touch {
                    0.5
                } else {
                    SCROLL_ACTIVITY_HOLD_SECS
                };
                let (alpha, deadline) = entry.indicator_opacity(now, delay, animate);
                opacity = alpha;
                if let Some(t) = deadline {
                    schedule(t);
                }
            }
        }
        if let Some(start) = s.fade_start {
            opacity *= (1. - (now - start) / ANIM_FAST_SECS) as f32;
        }
        let visual = if touch {
            BarVisual::default()
        } else {
            s.transition
                .set_target(!hidden && (pinned || active), now, animate);
            if let Some(t) = s.transition.next_frame(now, animate) {
                schedule(t);
            }
            s.transition.sample(now, animate)
        };
        if let Some(press) = s.press
            && press.kind != ScrollEventKind::ThumbTrack
            && hover == Some(press.kind)
        {
            let scale_at = press.started + paint::PRESS_DELAY;
            schedule(if now < scale_at {
                scale_at
            } else {
                press.next_repeat
            });
        }

        paint::Chrome {
            colors: &cx.fluent_theme().colors,
            enabled: self.enabled,
            mode,
            visual,
            opacity,
        }
        .paint(rail, parts, &s, now, window);
        drop(s);
        if let Some(hits) = hits {
            self.listen(state, rail, parts, hits, window, cx);
        }
        State::schedule(state, now, wake, window, cx);
    }

    fn rail(&self, bounds: Bounds<Pixels>) -> Rail {
        let corner = self.pair.is_some()
            && self.scroll_handle.as_ref().is_some_and(|handle| {
                let max = handle.max_offset();
                if self.horizontal {
                    max.y > px(0.)
                } else {
                    max.x > px(0.)
                }
            });
        Rail::new(bounds, self.horizontal, self.overlay, corner)
    }
}

impl RenderOnce for ScrollBar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        if let Some(handle) = &self.scroll_handle {
            if self.scroll_key.is_none() {
                self.scroll_key = Some(key);
                FluentAnimator::bind_scroll_handle(key, handle.clone(), cx);
                FluentAnimator::step_scroll(key, window, cx);
            }
        } else {
            self.scroll_key = None;
        }
        let mut root = div().id(self.id.clone()).flex_shrink_0();
        root = if self.overlay {
            root.absolute().inset_0().size_full()
        } else if self.horizontal {
            root.relative().w(px(self.length)).h(px(BAR_SIZE))
        } else {
            root.relative().w(px(BAR_SIZE)).h(px(self.length))
        };
        let scroll_key = self.scroll_key;
        let state = window
            .use_keyed_state(("scrollbar", key), cx, move |_, cx| {
                if let Some(key) = scroll_key {
                    cx.on_release(move |state: &mut SharedState, cx| {
                        if state.borrow().press.is_some()
                            && cx.has_global::<FluentAnimator>()
                            && let Some(scroll) =
                                FluentAnimator::global_mut(cx).scrolls.get_mut(&key)
                        {
                            scroll.dragging = false;
                            scroll.dec_pressed = false;
                            scroll.inc_pressed = false;
                        }
                    })
                    .detach();
                }
                SharedState::default()
            })
            .read(cx)
            .clone();
        let bar = Rc::new(self);
        let layout = bar.clone();
        let prepaint_state = state.clone();
        root.child(
            canvas(
                move |bounds, window, _| {
                    let rail = layout.rail(bounds).layout_round(window.scale_factor());
                    let range = layout.range_now();
                    if (layout.scroll_handle.is_some() && range.span() <= 0.) || rail.length() <= 0.
                    {
                        return None;
                    }
                    let interactive =
                        layout.enabled && layout.indicator_mode == ScrollBarIndicatorMode::Mouse;
                    let hits = interactive.then(|| {
                        // A normal viewport hitbox observes movement without
                        // stealing input. Only the 12 DIP strip covers content.
                        let area = if layout.overlay { bounds } else { rail.bounds };
                        let viewer = window.insert_hitbox(area, HitboxBehavior::Normal);
                        let strip = window
                            .insert_hitbox(rail.bounds, HitboxBehavior::BlockMouseExceptScroll);
                        if let Some(pair) = &layout.pair {
                            pair[usize::from(layout.horizontal)].set(Some(strip.id));
                        }
                        let drag = prepaint_state.borrow().dragging().then(|| {
                            window.insert_hitbox(
                                Bounds::new(Default::default(), window.viewport_size()),
                                HitboxBehavior::Normal,
                            )
                        });
                        input::Hits {
                            viewer,
                            strip,
                            drag,
                        }
                    });
                    Some((rail, range, hits))
                },
                move |_, frame, window, cx| {
                    if let Some((rail, range, hits)) = frame {
                        bar.paint_frame(&state, rail, range, hits, window, cx);
                    } else {
                        bar.cancel(&state, window, cx);
                        *state.borrow_mut() = State::default();
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
    }
}

pub fn scroll_bar(id: impl Into<ElementId>) -> ScrollBar {
    ScrollBar::new(id)
}
