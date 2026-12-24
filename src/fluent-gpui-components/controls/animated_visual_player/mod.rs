//! Frame-driven visual sources for GPUI. Playback and progress are UI-thread
//! state. The application supplies a Rust view for each normalized frame.
use crate::{ActiveFluentTheme, FluentAnimator, ImageStretch, anim_key, compute_image_dest};
use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Size,
    Styled, Window, div, px, size,
};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
pub struct AnimatedVisualFrame {
    pub progress: f64,
    pub size: Size<Pixels>,
    pub foreground: Hsla,
}
type FrameView = Rc<dyn Fn(AnimatedVisualFrame, &mut Window, &mut App) -> AnyElement>;
#[derive(Clone)]
pub struct AnimatedVisualSource {
    pub duration: Duration,
    pub natural_size: Size<Pixels>,
    render: FrameView,
}
impl AnimatedVisualSource {
    pub fn new<E: IntoElement>(
        width: f32,
        height: f32,
        duration: Duration,
        render: impl Fn(AnimatedVisualFrame, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            duration,
            natural_size: size(px(width), px(height)),
            render: Rc::new(move |frame, w, cx| render(frame, w, cx).into_any_element()),
        }
    }
    pub(crate) fn valid(&self) -> bool {
        [self.natural_size.width, self.natural_size.height]
            .iter()
            .all(|v| f32::from(*v).is_finite() && *v > px(0.))
    }
    pub(crate) fn draw(
        &self,
        frame: AnimatedVisualFrame,
        stretch: ImageStretch,
        w: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let bounds = compute_image_dest(
            Bounds::new(Default::default(), frame.size),
            self.natural_size.width.into(),
            self.natural_size.height.into(),
            stretch,
        );
        let image = (self.render)(
            AnimatedVisualFrame {
                size: bounds.size,
                ..frame
            },
            w,
            cx,
        );
        div()
            .relative()
            .flex_shrink_0()
            .w(frame.size.width)
            .h(frame.size.height)
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(bounds.left())
                    .top(bounds.top())
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .child(image),
            )
            .into_any_element()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualError {
    MissingSource,
    InvalidSize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackResult {
    Completed,
    Stopped,
    Replaced,
    Unavailable,
}
#[derive(Default)]
struct Completion {
    value: Cell<Option<PlaybackResult>>,
    waiter: RefCell<Option<Waker>>,
}
impl Completion {
    fn finish(&self, result: PlaybackResult) {
        self.value.set(Some(result));
        if let Some(waker) = self.waiter.take() {
            waker.wake()
        }
    }
}
/// Playback starts immediately. Dropping the future leaves the player running.
pub struct PlayFuture(Rc<Completion>);
impl Future for PlayFuture {
    type Output = PlaybackResult;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(result) = self.0.value.get() {
            return Poll::Ready(result);
        }
        self.0.waiter.replace(Some(cx.waker().clone()));
        Poll::Pending
    }
}
struct Segment {
    from: f64,
    to: f64,
    looped: bool,
    paused: bool,
    clock: Option<Instant>,
    completion: Rc<Completion>,
}
#[derive(Default)]
struct PlayerState {
    duration: Duration,
    loaded: bool,
    diagnostics: Option<VisualError>,
    progress: f64,
    segment: Option<Segment>,
    rate: Option<f64>,
    auto_play: bool,
}
fn unit(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0., 1.)
    } else {
        0.
    }
}
impl PlayerState {
    fn finish(&mut self, result: PlaybackResult) {
        if let Some(play) = self.segment.take() {
            play.completion.finish(result)
        }
    }
    fn begin(&mut self, from: f64, to: f64, looped: bool) -> PlayFuture {
        self.finish(PlaybackResult::Replaced);
        let from = unit(from);
        let to = unit(to);
        self.progress = if self.rate.unwrap_or(1.) < 0. {
            to
        } else {
            from
        };
        let completion = Rc::new(Completion::default());
        self.segment = Some(Segment {
            from,
            to,
            looped,
            paused: false,
            clock: None,
            completion: completion.clone(),
        });
        PlayFuture(completion)
    }
    fn tick(&mut self, now: Instant, animate: bool) -> bool {
        let Some(s) = &mut self.segment else {
            return false;
        };
        if s.paused {
            return false;
        }
        let previous = s.clock.replace(now);
        let dt = now
            .saturating_duration_since(previous.unwrap_or(now))
            .as_secs_f64();
        let rate = self.rate.unwrap_or(1.);
        let span = s.to - s.from;
        let end = if rate < 0. { s.from } else { s.to };
        if !animate || self.duration.is_zero() || span.abs() < f64::EPSILON {
            self.progress = end;
            self.finish(PlaybackResult::Completed);
            return false;
        }
        if rate == 0. {
            return false;
        }
        let at = (self.progress - s.from) / span
            + dt * rate / (span.abs() * self.duration.as_secs_f64());
        if !at.is_finite() || (!s.looped && (if rate < 0. { at <= 0. } else { at >= 1. })) {
            self.progress = end;
            self.finish(PlaybackResult::Completed);
            return false;
        }
        let at = if !(0.0..=1.0).contains(&at) {
            at.rem_euclid(1.)
        } else {
            at
        };
        self.progress = unit(s.from + span * at);
        true
    }
    fn detach(&mut self) {
        self.finish(PlaybackResult::Stopped);
        self.loaded = false;
        self.duration = Duration::ZERO;
        self.auto_play = false;
    }
}
impl Drop for PlayerState {
    fn drop(&mut self) {
        self.finish(PlaybackResult::Stopped)
    }
}
/// Keep one handle per mounted player. Progress and commands are normalized
/// over the full duration, including reversed subranges.
#[derive(Clone, Default)]
pub struct AnimatedVisualHandle(Rc<RefCell<PlayerState>>);
impl AnimatedVisualHandle {
    pub fn progress(&self) -> f64 {
        self.0.borrow().progress
    }
    pub fn duration(&self) -> Duration {
        self.0.borrow().duration
    }
    pub fn is_animated_visual_loaded(&self) -> bool {
        self.0.borrow().loaded
    }
    pub fn diagnostics(&self) -> Option<VisualError> {
        self.0.borrow().diagnostics
    }
    pub fn is_playing(&self) -> bool {
        let s = self.0.borrow();
        s.rate != Some(0.) && s.segment.as_ref().is_some_and(|a| !a.paused)
    }
    pub fn play_async(&self, from: f64, to: f64, looped: bool, w: &mut Window) -> PlayFuture {
        let future = self.0.borrow_mut().begin(from, to, looped);
        w.refresh();
        future
    }
    pub fn pause(&self, w: &mut Window) {
        if let Some(segment) = &mut self.0.borrow_mut().segment {
            segment.paused = true;
            w.refresh();
        }
    }
    pub fn resume(&self, w: &mut Window) {
        if let Some(segment) = &mut self.0.borrow_mut().segment
            && segment.paused
        {
            segment.paused = false;
            segment.clock = None;
            w.refresh();
        }
    }
    pub fn set_progress(&self, value: f64, w: &mut Window) {
        let mut state = self.0.borrow_mut();
        state.finish(PlaybackResult::Stopped);
        state.progress = unit(value);
        w.refresh();
    }
    pub fn stop(&self, w: &mut Window) {
        self.set_progress(0., w)
    }
    pub fn set_playback_rate(&self, rate: f64, w: &mut Window) {
        if rate.is_finite() {
            let mut state = self.0.borrow_mut();
            state.rate = Some(rate);
            if let Some(s) = &mut state.segment {
                s.clock = None;
            }
            w.refresh();
        }
    }
}
#[derive(Default)]
struct Mount {
    local: AnimatedVisualHandle,
    bound: RefCell<Option<AnimatedVisualHandle>>,
}
impl Mount {
    fn bind(&self, handle: Option<AnimatedVisualHandle>) -> AnimatedVisualHandle {
        let handle = handle.unwrap_or_else(|| self.local.clone());
        if let Some(old) = self.bound.replace(Some(handle.clone()))
            && !Rc::ptr_eq(&old.0, &handle.0)
        {
            old.0.borrow_mut().detach();
        }
        handle
    }
}
impl Drop for Mount {
    fn drop(&mut self) {
        if let Some(old) = self.bound.take() {
            old.0.borrow_mut().detach();
        }
    }
}

#[derive(IntoElement)]
pub struct AnimatedVisualPlayer {
    id: ElementId,
    source: Option<AnimatedVisualSource>,
    fallback: Option<AnyElement>,
    handle: Option<AnimatedVisualHandle>,
    size: Option<Size<Pixels>>,
    autoplay: bool,
    rate: Option<f64>,
    stretch: ImageStretch,
    foreground: Option<Hsla>,
}
pub fn animated_visual_player(id: impl Into<ElementId>) -> AnimatedVisualPlayer {
    AnimatedVisualPlayer {
        id: id.into(),
        source: None,
        fallback: None,
        handle: None,
        size: None,
        autoplay: true,
        rate: None,
        stretch: ImageStretch::Uniform,
        foreground: None,
    }
}
impl AnimatedVisualPlayer {
    pub fn handle(mut self, h: AnimatedVisualHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn source(mut self, v: AnimatedVisualSource) -> Self {
        self.source = Some(v);
        self
    }
    pub fn fallback_content(mut self, el: impl IntoElement) -> Self {
        self.fallback = Some(el.into_any_element());
        self
    }
    pub fn auto_play(mut self, active: bool) -> Self {
        self.autoplay = active;
        self
    }
    pub fn size(mut self, width: f32, height: f32) -> Self {
        if width.is_finite() && height.is_finite() {
            self.size = Some(size(px(width.max(0.)), px(height.max(0.))));
        }
        self
    }
    pub fn stretch(mut self, v: ImageStretch) -> Self {
        self.stretch = v;
        self
    }
    pub fn foreground(mut self, color: Hsla) -> Self {
        self.foreground = Some(color);
        self
    }
    pub fn playback_rate(mut self, rate: f64) -> Self {
        self.rate = rate.is_finite().then_some(rate);
        self
    }
}
impl RenderOnce for AnimatedVisualPlayer {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        // Keep the lease in the frame. An Entity may outlive the last frame
        // and strand the waiter of a paused animation when the view disappears.
        let handle = w.with_global_id(("animated-visual", anim_key(&self.id)).into(), |id, w| {
            w.with_element_state(id, |old: Option<Mount>, _| {
                let mount = old.unwrap_or_default();
                (mount.bind(self.handle), mount)
            })
        });
        let mut state = handle.0.borrow_mut();
        state.diagnostics = match &self.source {
            None => Some(VisualError::MissingSource),
            Some(s) if !s.valid() => Some(VisualError::InvalidSize),
            _ => None,
        };
        let Some(source) = self.source.filter(|_| state.diagnostics.is_none()) else {
            state.finish(PlaybackResult::Unavailable);
            state.detach();
            let mut fallback = div().children(self.fallback);
            if let Some(s) = self.size {
                fallback = fallback.w(s.width).h(s.height)
            }
            return fallback.into_any_element();
        };
        state.duration = source.duration;
        state.loaded = true;
        if let Some(rate) = self.rate {
            state.rate = Some(rate);
        }
        if self.autoplay && !state.auto_play && state.segment.is_none() {
            drop(state.begin(0., 1., true));
        } else if !self.autoplay && state.auto_play {
            state.finish(PlaybackResult::Stopped);
        }
        state.auto_play = self.autoplay;
        if state.tick(
            Instant::now(),
            FluentAnimator::global(cx).animations_enabled(),
        ) {
            FluentAnimator::schedule_frame(w, cx);
        }
        let frame = AnimatedVisualFrame {
            progress: state.progress,
            size: self.size.unwrap_or(source.natural_size),
            foreground: self
                .foreground
                .unwrap_or_else(|| cx.fluent_theme().colors.accent_default),
        };
        drop(state);
        source.draw(frame, self.stretch, w, cx)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversed_segments_loop_over_the_requested_interval_and_rate_controls_duration() {
        let mut state = PlayerState::default();
        state.duration = Duration::from_secs(2);
        let now = Instant::now();
        let play = state.begin(0.75, 0.25, false);
        assert!(state.tick(now, true));
        assert!(state.tick(now + Duration::from_millis(500), true));
        assert_eq!(state.progress, 0.5);
        assert!(!state.tick(now + Duration::from_secs(1), true));
        assert_eq!(state.progress, 0.25);
        assert_eq!(play.0.value.get(), Some(PlaybackResult::Completed));
        state.rate = Some(-2.);
        let playing = state.begin(0.25, 0.75, true);
        assert!(state.tick(now, true));
        assert_eq!(state.progress, 0.75);
        assert!(state.tick(now + Duration::from_millis(625), true));
        assert_eq!(state.progress, 0.625);
        assert!(playing.0.value.get().is_none());
        state.detach();
        assert_eq!(playing.0.value.get(), Some(PlaybackResult::Stopped));
    }
}
