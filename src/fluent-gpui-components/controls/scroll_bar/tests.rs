use super::*;
use crate::{ReducedMotionOverride, ScrollBarVisibility, ScrollViewerHandle, scroll_viewer};
use gpui::{
    Context, IntoElement, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext,
    div, point, px,
};
use std::{cell::Cell, rc::Rc};

struct ScrollArea {
    handle: ScrollViewerHandle,
    deferred: bool,
    two_axes: bool,
}

impl Render for ScrollArea {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(240.)).h(px(200.)).child(
            scroll_viewer("sheet")
                .handle(self.handle.clone())
                .horizontal(self.two_axes)
                .deferred_scrolling_enabled(self.deferred)
                .h(200.)
                .child(
                    div()
                        .w(px(if self.two_axes { 960. } else { 240. }))
                        .h(px(800.)),
                ),
        )
    }
}

fn test_app() -> TestAppContext {
    let app = TestAppContext::single();
    app.update(|cx| {
        crate::init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
        FluentAnimator::global_mut(cx).scroll_bar_auto_hide_override = Some(true);
    });
    app
}

#[test]
fn leaving_the_window_clears_the_cached_pointer_hit_once() {
    let mut state = State {
        over_viewer: true,
        ..State::default()
    };
    assert!(!state.window_exit(true));
    assert!(state.window_exit(false));
    assert!(!state.over_viewer);
    assert!(!state.window_exit(false));
}

#[test]
fn deactivating_the_window_stops_a_held_arrow() {
    struct Other;
    impl Render for Other {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let mut app = test_app();
    app.update(|cx| FluentAnimator::hold_reference_frame(true, cx));
    let other = app.add_window(|_, _| Other);
    let handle = ScrollViewerHandle::default();
    let (_, cx) = app.add_window_view(|_, _| ScrollArea {
        handle: handle.clone(),
        deferred: false,
        two_axes: false,
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    assert!(cx.update(|w, _| w.is_window_active()));
    let arrow = point(px(233.), px(191.));
    cx.simulate_mouse_move(arrow, None, Modifiers::default());
    cx.simulate_mouse_down(arrow, MouseButton::Left, Modifiers::default());
    advance(cx, 10);
    assert_eq!(handle.view().vertical_offset, 16.);
    cx.update(|_, cx| other.update(cx, |_, w, _| w.activate_window()).unwrap());
    cx.run_until_parked();
    assert!(!cx.update(|w, _| w.is_window_active()));
    advance(cx, 900);
    advance(cx, 100);
    assert_eq!(handle.view().vertical_offset, 16.);
    assert!(!handle.view().is_intermediate);
}

#[test]
fn arrows_preserve_the_other_axis_and_the_corner_is_inert() {
    let mut app = test_app();
    let handle = ScrollViewerHandle::default();
    let (_, cx) = app.add_window_view(|_, _| ScrollArea {
        handle: handle.clone(),
        deferred: false,
        two_axes: true,
    });
    cx.update(|w, _| handle.scroll_to(100., 200., w));
    cx.run_until_parked();
    let offset = || {
        (
            handle.view().horizontal_offset,
            handle.view().vertical_offset,
        )
    };
    assert_eq!(offset(), (100., 200.));
    for (x, y, expected) in [
        (233., 177., (100., 216.)),
        (217., 193., (116., 216.)),
        (233., 193., (116., 216.)),
        (233., 9., (116., 200.)),
        (9., 193., (100., 200.)),
        (233., 150., (100., 400.)),
    ] {
        cx.simulate_click(point(px(x), px(y)), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(offset(), expected, "at {x}, {y}");
        assert!(!handle.view().is_intermediate);
    }
}

#[test]
fn thumb_stays_captured_across_the_viewport_and_deferred_scrolling_commits_once() {
    for deferred in [false, true] {
        let mut app = test_app();
        let handle = ScrollViewerHandle::default();
        let (_, cx) = app.add_window_view(|_, _| ScrollArea {
            handle: handle.clone(),
            deferred,
            two_axes: false,
        });
        let start = point(px(235.), px(24.));
        let end = point(px(130.), px(180.));
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.run_until_parked();
        let expected = if deferred { 0. } else { 600. };
        assert_eq!(handle.view().vertical_offset, expected);
        assert!(handle.view().is_intermediate);
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(handle.view().vertical_offset, 600.);
        assert!(!handle.view().is_intermediate);
    }
}

#[test]
fn only_a_visible_scrollable_axis_intercepts_underlying_input() {
    struct Surface(ScrollBarVisibility, f32, Rc<Cell<i32>>);
    impl Render for Surface {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.2.clone();
            div().w(px(240.)).h(px(200.)).child(
                scroll_viewer("viewport")
                    .h(200.)
                    .vertical_scroll_bar_visibility(self.0)
                    .child(
                        div()
                            .w_full()
                            .h(px(self.1))
                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                clicks.set(clicks.get() + 1)
                            }),
                    ),
            )
        }
    }
    for (vis, height, clicks) in [
        (ScrollBarVisibility::Hidden, 800., 1),
        (ScrollBarVisibility::Auto, 180., 1),
        (ScrollBarVisibility::Auto, 800., 0),
    ] {
        let mut app = test_app();
        let hits = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| Surface(vis, height, hits.clone()));
        cx.simulate_click(point(px(233.), px(30.)), Modifiers::default());
        assert_eq!(hits.get(), clicks);
    }
}

#[test]
fn repeat_uses_the_winui_delay_and_interval_and_stops_on_release() {
    struct Bar(Rc<RefCell<Vec<(ScrollEventKind, f64)>>>);
    impl Render for Bar {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.0.clone();
            scroll_bar("line")
                .horizontal(true)
                .length(200.)
                .small_change(5.)
                .on_scroll(move |kind, value, _, _| log.borrow_mut().push((kind, value)))
        }
    }
    let mut app = test_app();
    app.update(|cx| FluentAnimator::hold_reference_frame(true, cx));
    let events = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Bar(events.clone()));
    let arrow = point(px(192.), px(6.));
    cx.simulate_mouse_move(arrow, None, Modifiers::default());
    cx.simulate_mouse_down(arrow, MouseButton::Left, Modifiers::default());
    advance(cx, 499);
    assert_eq!(events.borrow().len(), 1);
    advance(cx, 2);
    assert_eq!(events.borrow().len(), 2);
    advance(cx, 49);
    assert_eq!(events.borrow().len(), 2);
    advance(cx, 2);
    cx.simulate_mouse_up(arrow, MouseButton::Left, Modifiers::default());
    advance(cx, 501);
    use ScrollEventKind::*;
    assert_eq!(
        *events.borrow(),
        [
            (SmallIncrement, 5.),
            (SmallIncrement, 10.),
            (SmallIncrement, 15.),
            (EndScroll, 15.)
        ]
    );
}

fn advance(cx: &mut gpui::VisualTestContext, ms: u64) {
    cx.update(|w, cx| {
        FluentAnimator::advance_reference_frame(Duration::from_millis(ms), cx);
        w.refresh();
        w.draw(cx).clear(cx);
    });
    cx.run_until_parked();
}

fn sizes(cx: &mut gpui::VisualTestContext) -> Vec<(f32, f32)> {
    cx.update(|w, _| {
        let scale = w.scale_factor();
        w.painted_quads()
            .into_iter()
            .filter(|q| q.background.as_solid().is_some_and(|c| c.a > 0.))
            .map(|q| {
                (
                    q.bounds.size.width.0 / scale,
                    q.bounds.size.height.0 / scale,
                )
            })
            .collect::<Vec<_>>()
    })
}

#[test]
fn touch_pan_uses_both_rails_then_mouse_takes_over() {
    use gpui::{TouchEvent, TouchId, TouchPhase};
    let mut app = test_app();
    app.update(|cx| FluentAnimator::hold_reference_frame(true, cx));
    let handle = ScrollViewerHandle::default();
    let (_, cx) = app.add_window_view(|_, _| ScrollArea {
        handle: handle.clone(),
        two_axes: true,
        deferred: false,
    });
    advance(cx, 3000);
    let finger = |phase, y| TouchEvent {
        id: TouchId(1),
        phase,
        position: point(px(90.), px(y)),
        predicted_position: None,
        force: None,
    };
    for (phase, y) in [
        (TouchPhase::Started, 150.),
        (TouchPhase::Moved, 90.),
        (TouchPhase::Moved, 60.),
    ] {
        cx.simulate_event(finger(phase, y));
    }
    advance(cx, 10);
    assert!(handle.view().vertical_offset > 0.);
    let touch = sizes(cx);
    assert!(
        touch.contains(&(2., 46.)) && touch.contains(&(56., 2.)),
        "{touch:?}"
    );
    cx.simulate_event(finger(TouchPhase::Cancelled, 60.));
    advance(cx, 450);
    assert_eq!(sizes(cx), touch);
    advance(cx, 100);
    assert!(sizes(cx).is_empty());
    cx.simulate_mouse_move(point(px(233.), px(50.)), None, Modifiers::default());
    advance(cx, 5);
    advance(cx, 410);
    let mouse = sizes(cx);
    assert!(mouse.contains(&(12., 184.)), "{mouse:?}");
}

#[test]
fn precision_pointer_scroll_keeps_mouse_priority_until_hidden() {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource};
    let mut app = test_app();
    app.update(|cx| FluentAnimator::hold_reference_frame(true, cx));
    let (_, cx) = app.add_window_view(|_, _| ScrollArea {
        handle: ScrollViewerHandle::default(),
        two_axes: true,
        deferred: false,
    });
    advance(cx, 3000);
    let scroll = |source| ScrollEvent {
        source,
        position: point(px(90.), px(90.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-20.))),
        ..Default::default()
    };
    cx.simulate_event(scroll(ScrollSource::Pointer));
    advance(cx, 600);
    let mouse = sizes(cx);
    assert!(!mouse.is_empty() && !mouse.contains(&(2., 46.)));
    cx.simulate_event(scroll(ScrollSource::Touch));
    advance(cx, 600);
    assert_eq!(sizes(cx), mouse);
    advance(cx, 1500);
    assert!(sizes(cx).is_empty());
    cx.simulate_event(scroll(ScrollSource::Touch));
    assert!(sizes(cx).contains(&(2., 46.)));
    cx.simulate_event(scroll(ScrollSource::Pointer));
    assert_eq!(sizes(cx), mouse);
}

#[test]
fn viewer_overrides_preserve_scrolling_and_control_hit_testing() {
    struct Area(ScrollViewerHandle, Option<ScrollBarIndicatorMode>);
    impl Render for Area {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut viewer = scroll_viewer("fixed-mode")
                .handle(self.0.clone())
                .auto_hide_scroll_bars(false)
                .h(200.);
            if let Some(mode) = self.1 {
                viewer = viewer.indicator_mode(mode);
            }
            div().w(px(240.)).child(viewer.child(div().h(px(800.))))
        }
    }
    for mode in [
        None,
        Some(ScrollBarIndicatorMode::Touch),
        Some(ScrollBarIndicatorMode::None),
    ] {
        let mut app = test_app();
        let handle = ScrollViewerHandle::default();
        let (_, cx) = app.add_window_view(|_, _| Area(handle.clone(), mode));
        cx.simulate_event(gpui::ScrollEvent {
            source: gpui::ScrollSource::Touch,
            position: point(px(90.), px(90.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-40.))),
            ..Default::default()
        });
        assert_eq!(handle.view().vertical_offset, 40.);
        cx.simulate_click(point(px(233.), px(191.)), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            handle.view().vertical_offset,
            if mode.is_none() { 56. } else { 40. }
        );
        match mode {
            Some(ScrollBarIndicatorMode::Touch) => {
                let quads = sizes(cx);
                assert!(
                    quads
                        .iter()
                        .any(|&(w, h)| w == 2. && (h - 49.5).abs() <= 0.5),
                    "{quads:?}"
                );
            }
            Some(ScrollBarIndicatorMode::None) => assert!(sizes(cx).is_empty()),
            _ => {}
        }
    }
}

#[test]
fn holding_one_axis_keeps_the_peer_indicator_slim_and_visible() {
    let mut app = test_app();
    app.update(|cx| FluentAnimator::hold_reference_frame(true, cx));
    let (_, cx) = app.add_window_view(|_, _| ScrollArea {
        handle: ScrollViewerHandle::default(),
        two_axes: true,
        deferred: false,
    });
    cx.simulate_mouse_move(point(px(233.), px(23.)), None, Modifiers::default());
    advance(cx, 10);
    advance(cx, 3000);
    let vertical = sizes(cx);
    assert!(vertical.contains(&(12., 184.)), "{vertical:?}");
    assert!(
        vertical.iter().any(|&(w, h)| w > 20. && h == 2.),
        "{vertical:?}"
    );
    assert!(!vertical.contains(&(224., 12.)));
    cx.simulate_mouse_move(point(px(40.), px(193.)), None, Modifiers::default());
    advance(cx, 10);
    advance(cx, 3000);
    let horizontal = sizes(cx);
    assert!(horizontal.contains(&(224., 12.)), "{horizontal:?}");
    assert!(
        horizontal.iter().any(|&(w, h)| w == 2. && h > 20.),
        "{horizontal:?}"
    );
    assert!(!horizontal.contains(&(12., 184.)));
    cx.simulate_mouse_move(point(px(120.), px(100.)), None, Modifiers::default());
    advance(cx, 1);
    advance(cx, 2100);
    assert!(sizes(cx).is_empty());
}

#[test]
fn touch_and_none_modes_do_not_capture_mouse_input() {
    for mode in [
        ScrollBarIndicatorMode::None,
        ScrollBarIndicatorMode::Touch,
        ScrollBarIndicatorMode::Mouse,
    ] {
        struct Bar(ScrollBarIndicatorMode, Rc<Cell<bool>>);
        impl Render for Bar {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let changed = self.1.clone();
                scroll_bar("indicator")
                    .horizontal(true)
                    .length(200.)
                    .indicator_mode(self.0)
                    .on_change(move |_, _, _| changed.set(true))
            }
        }
        let mut app = test_app();
        let changed = Rc::new(Cell::new(false));
        let (_, cx) = app.add_window_view(|_, _| Bar(mode, changed.clone()));
        cx.simulate_click(point(px(192.), px(6.)), Modifiers::default());
        assert_eq!(changed.get(), mode == ScrollBarIndicatorMode::Mouse);
    }
}
