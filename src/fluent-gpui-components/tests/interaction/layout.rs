use fluent_gpui_components::*;
use gpui::{
    Context, InteractiveElement, IntoElement, Modifiers, Render, StatefulInteractiveElement,
    Styled, TestAppContext, Window, div, point, px,
};
use std::{cell::Cell, rc::Rc};
#[test]
fn disabled_scope_suppresses_child_interaction_and_reports_the_change_once() {
    struct Root(Rc<Cell<bool>>, Rc<Cell<u32>>, Rc<Cell<u32>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.1.clone();
            let changes = self.2.clone();
            control(
                "wrapper",
                div()
                    .id("inner")
                    .size_full()
                    .on_click(move |_, _, _| count.set(count.get() + 1)),
            )
            .w(px(160.))
            .h(px(50.))
            .enabled(self.0.get())
            .on_enabled_changed(move |_, _, _| changes.set(changes.get() + 1))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let enabled = Rc::new(Cell::new(false));
    let fired = Rc::new(Cell::new(0));
    let changed = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| Root(enabled.clone(), fired.clone(), changed.clone()));
    cx.simulate_click(point(px(20.), px(12.)), Modifiers::default());
    assert_eq!(fired.get(), 0);
    enabled.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_click(point(px(20.), px(12.)), Modifiers::default());
    assert_eq!((fired.get(), changed.get()), (1, 1));
}
#[test]
fn frame_preserves_typed_parameters_and_cancellation_is_atomic() {
    let mut frame = Frame::new("home", 0usize);
    assert!(frame.navigate("details", 7));
    assert!(frame.navigate("edit", 8));
    assert!(frame.go_back());
    assert_eq!(frame.current().parameter, 7);
    assert!(frame.can_go_forward());
    frame.before_navigate(|event| event.target.page != "forbidden");
    assert!(!frame.navigate("forbidden", 9));
    assert!(frame.go_forward());
    assert_eq!(frame.current().page, "edit");
    assert!(frame.go_back());
    assert!(frame.navigate("other", 1));
    assert!(!frame.can_go_forward());
    assert_eq!(frame.back_stack().len(), 2);
}

#[test]
fn two_pane_resolves_breakpoints_and_preserves_priority() {
    let panes = two_pane_view("panes", div(), div())
        .min_wide_mode_width(700.)
        .min_tall_mode_height(900.);
    assert_eq!(panes.mode_for(640., 640.), TwoPaneMode::Single);
    assert_eq!(panes.mode_for(720., 920.), TwoPaneMode::Wide);
    assert_eq!(panes.mode_for(620., 920.), TwoPaneMode::Tall);
}

#[test]
fn swipe_execute_requires_threshold_and_does_not_leave_actions_open() {
    use gpui::MouseButton;
    struct Swipe(Rc<Cell<usize>>, SwipeHandle);
    impl Render for Swipe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.0.clone();
            swipe_control("swipe", div().size_full())
                .height(80.)
                .handle(self.1.clone())
                .left_items(SwipeItems::execute(FluentCommand::new(
                    "Archive",
                    move |_, _| count.set(count.get() + 1),
                )))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let count = Rc::new(Cell::new(0));
    let handle = SwipeHandle::default();
    let (_, cx) = app.add_window_view(|_, _| Swipe(count.clone(), handle.clone()));
    for (x, expected) in [(25., 0), (144., 1)] {
        let start = point(px(6.), px(32.));
        let end = point(px(x), px(32.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(count.get(), expected);
        assert!(handle.open_side().is_none());
    }
}

#[test]
fn content_transitions_respect_time_and_reduced_motion() {
    use std::time::Duration;
    let motion = ContentTransition {
        duration: Duration::from_millis(200),
        offset_x: 16.,
        offset_y: 8.,
        fade: true,
    };
    assert_eq!(
        motion.sample(Duration::ZERO, false),
        ContentPose {
            x: 16.,
            y: 8.,
            opacity: 0.
        }
    );
    assert_eq!(
        motion.sample(Duration::from_millis(100), false),
        ContentPose {
            x: 2.,
            y: 1.,
            opacity: 0.5
        }
    );
    let end = ContentPose {
        x: 0.,
        y: 0.,
        opacity: 1.,
    };
    assert_eq!(motion.sample(Duration::ZERO, true), end);
    assert_eq!(motion.sample(Duration::from_secs(4), false), end);
}

#[test]
fn tab_navigation_cycles_within_or_leaves_a_scope_once() {
    use gpui::{FocusHandle, ParentElement};
    struct Root(KeyboardNavigationMode, [FocusHandle; 3]);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let target = |i: usize| {
                div()
                    .id(("tab", i))
                    .track_focus(&self.1[i])
                    .tab_stop(true)
                    .h(px(24.))
            };
            div()
                .child(
                    control("tab-list", div().child(target(0)).child(target(1)))
                        .tab_navigation(self.0),
                )
                .child(target(2))
        }
    }
    for mode in [KeyboardNavigationMode::Once, KeyboardNavigationMode::Cycle] {
        let mut app = TestAppContext::single();
        app.update(init);
        let handles: [FocusHandle; 3] =
            app.update(|cx| std::array::from_fn(|_| cx.focus_handle().tab_stop(true)));
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&handles[0], cx);
            Root(mode, handles.clone())
        });
        cx.simulate_keystrokes("tab");
        if mode == KeyboardNavigationMode::Once {
            cx.update(|w, _| assert!(handles[2].is_focused(w)));
        } else {
            cx.update(|w, _| assert!(handles[1].is_focused(w)));
            cx.simulate_keystrokes("tab");
            cx.update(|w, _| assert!(handles[0].is_focused(w)));
            cx.simulate_keystrokes("shift-tab");
            cx.update(|w, _| assert!(handles[1].is_focused(w)));
        }
    }
}

#[test]
fn engagement_changes_pointer_requests_and_gates_sound_events() {
    use std::cell::RefCell;
    struct Root(
        ControlHandle,
        Rc<RefCell<Vec<bool>>>,
        Rc<RefCell<Vec<bool>>>,
    );
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let engaged = self.2.clone();
            control("engage", div().size_full())
                .w(px(180.))
                .h(px(38.))
                .handle(self.0.clone())
                .focus_engagement_enabled(true)
                .on_focus_engagement_changed(move |v, _, _| engaged.borrow_mut().push(v))
                .requires_pointer(RequiresPointer::WhenEngaged)
                .element_sound_mode(ElementSoundMode::FocusOnly)
                .on_click(|_, _| {})
                .on_pointer_required_changed(move |value, _, _| log.borrow_mut().push(value))
        }
    }
    let handle = ControlHandle::default();
    let events = Rc::new(RefCell::new(vec![]));
    let sound = Rc::new(RefCell::new(vec![]));
    let output = sound.clone();
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        ElementSoundPlayer::install(cx, move |cue, _, _| output.borrow_mut().push(cue))
    });
    let engagement = Rc::new(RefCell::new(vec![]));
    let (_, cx) =
        app.add_window_view(|_, _| Root(handle.clone(), events.clone(), engagement.clone()));
    cx.simulate_click(point(px(24.), px(14.)), Modifiers::default());
    assert_eq!(*sound.borrow(), [ElementSoundKind::Focus]);
    cx.simulate_keystrokes("enter");
    assert!(handle.state().pointer_required && handle.state().focus_engaged);
    cx.update(|w, _| handle.remove_focus_engagement(w));
    cx.run_until_parked();
    assert_eq!(*events.borrow(), [true, false]);
    assert_eq!(*engagement.borrow(), [true, false]);
}
