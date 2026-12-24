use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Render, Styled, TestAppContext, Window, div, px};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    rc::Rc,
    task::{Poll, Waker},
    time::Duration,
};
fn status(t: &mut PlayFuture) -> Poll<PlaybackResult> {
    std::pin::Pin::new(t).poll(&mut std::task::Context::from_waker(Waker::noop()))
}
#[test]
fn ring_uses_the_requested_visual_only_and_respects_inactive_and_reduced_motion() {
    type Log = Rc<RefCell<Vec<(&'static str, f64)>>>;
    struct View(Rc<Cell<u8>>, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let source = |name| {
                let log = self.1.clone();
                AnimatedVisualSource::new(20., 20., Duration::from_secs(2), move |frame, _, _| {
                    log.borrow_mut().push((name, frame.progress));
                    assert_eq!(frame.size.width, px(36.));
                    div().size_full()
                })
            };
            progress_ring()
                .id("custom")
                .range(20., 100.)
                .value(40.)
                .size(36.)
                .indeterminate(self.0.get() == 1)
                .active(self.0.get() != 2)
                .determinate_source(source("value"))
                .indeterminate_source(source("loop"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let mode = Rc::new(Cell::new(0));
    let log = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View(mode.clone(), log.clone()));
    assert_eq!(log.borrow().last(), Some(&("value", 0.25)));
    mode.set(1);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    let &("loop", phase) = log.borrow().last().unwrap() else {
        panic!("wrong source")
    };
    assert!(phase > 0. && phase < 1.);
    log.borrow_mut().clear();
    mode.set(2);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(log.borrow().is_empty());
}
#[test]
fn player_seek_stretch_reduced_motion_and_disposal_report_completion() {
    struct View(AnimatedVisualHandle, Rc<Cell<u8>>, Rc<Cell<f64>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if self.1.get() == 2 {
                return div().into_any_element();
            }
            let seen = self.2.clone();
            let player = animated_visual_player("player")
                .handle(self.0.clone())
                .auto_play(false)
                .size(80., 80.)
                .stretch(ImageStretch::Uniform)
                .fallback_content("No source");
            if self.1.get() == 1 {
                return player.into_any_element();
            }
            player
                .source(AnimatedVisualSource::new(
                    200.,
                    100.,
                    Duration::from_secs(2),
                    move |frame, _, _| {
                        assert_eq!(frame.size, gpui::size(px(80.), px(40.)));
                        seen.set(frame.progress);
                        div()
                    },
                ))
                .into_any_element()
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let player = AnimatedVisualHandle::default();
    let mode = Rc::new(Cell::new(0));
    let seen = Rc::new(Cell::new(0.));
    let (_, cx) = app.add_window_view(|_, _| View(player.clone(), mode.clone(), seen.clone()));
    assert!(player.is_animated_visual_loaded());
    assert_eq!(player.duration(), Duration::from_secs(2));
    cx.update(|w, _| player.set_progress(0.375, w));
    cx.run_until_parked();
    assert_eq!(seen.get(), 0.375);
    let mut play = cx.update(|w, _| player.play_async(0., 0.75, false, w));
    cx.run_until_parked();
    assert_eq!(status(&mut play), Poll::Ready(PlaybackResult::Completed));
    assert!(!player.is_playing());
    assert_eq!(seen.get(), 0.75);
    let (mut first, mut second) = cx.update(|w, _| {
        let one = player.play_async(0., 1., true, w);
        player.pause(w);
        assert!(!player.is_playing());
        player.resume(w);
        assert!(player.is_playing());
        let two = player.play_async(0.5, 0., false, w);
        player.stop(w);
        (one, two)
    });
    assert_eq!(status(&mut first), Poll::Ready(PlaybackResult::Replaced));
    assert_eq!(status(&mut second), Poll::Ready(PlaybackResult::Stopped));
    mode.set(1);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(!player.is_animated_visual_loaded());
    assert_eq!(player.diagnostics(), Some(VisualError::MissingSource));
    mode.set(0);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(player.is_animated_visual_loaded());
    let mut pending = cx.update(|w, _| {
        let t = player.play_async(0., 1., true, w);
        player.pause(w);
        t
    });
    mode.set(2);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(!player.is_animated_visual_loaded());
    assert_eq!(status(&mut pending), Poll::Ready(PlaybackResult::Stopped));
}
