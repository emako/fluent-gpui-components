use super::press;
use fluent_gpui_components::*;
use gpui::{
    Context, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement, Render,
    Styled, TestAppContext, Window, anchored, deferred, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[test]
fn hyperlink_checks_the_command_again_before_opening_a_url() {
    struct Link(Rc<Cell<bool>>, Rc<Cell<usize>>);
    impl Render for Link {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let enabled = self.0.clone();
            let log = self.1.clone();
            div().child(
                hyperlink_button("link", "Docs")
                    .url("https://example.test/docs")
                    .command(
                        FluentCommand::new("open", move |_, _| log.set(log.get() + 1))
                            .can_execute_when(move |_| enabled.get()),
                    ),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let enabled = Rc::new(Cell::new(true));
    let log = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| Link(enabled.clone(), log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    enabled.set(false);
    press(cx, "enter");
    assert_eq!(log.get(), 0);
    assert!(
        cx.opened_url().is_none(),
        "disabled command opened a hyperlink"
    );
    enabled.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|w, cx| {
        if w.focused(cx).is_none() {
            w.focus_next(cx)
        }
    });
    press(cx, "enter");
    assert_eq!(log.get(), 1);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.test/docs")
    );
}

#[test]
fn split_f4_and_alt_down_open_the_attached_flyout_without_toggling_primary() {
    struct Split(FlyoutHandle, Rc<RefCell<Vec<bool>>>, Rc<Cell<usize>>);
    impl Render for Split {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let states = self.1.clone();
            let clicks = self.2.clone();
            let checked = states.borrow().last().copied().unwrap_or(false);
            div().child(
                toggle_split_button("split", "Pin")
                    .checked(checked)
                    .command(FluentCommand::new("primary", move |_, _| {
                        clicks.set(clicks.get() + 1)
                    }))
                    .on_checked_changed(move |v, w, _| {
                        states.borrow_mut().push(v);
                        w.refresh()
                    })
                    .flyout(
                        flyout("menu", "More options")
                            .animations_enabled(false)
                            .handle(self.0.clone()),
                    ),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = FlyoutHandle::default();
    let states = Rc::new(RefCell::new(vec![]));
    let clicks = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| Split(handle.clone(), states.clone(), clicks.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    for key in ["f4", "alt-down"] {
        cx.simulate_keystrokes(key);
        assert!(handle.is_open(), "{key}");
        assert!(states.borrow().is_empty());
        assert_eq!(clicks.get(), 0);
        cx.simulate_keystrokes("escape");
        assert!(!handle.is_open());
    }
    press(cx, "space enter");
    assert_eq!(*states.borrow(), [true, false]);
    assert_eq!(clicks.get(), 2);
}

#[test]
fn three_state_toggle_and_switch_cycle_once_per_key_and_cannot_be_invoked_when_disabled() {
    struct Toggles(
        Rc<RefCell<Vec<CheckState>>>,
        Rc<RefCell<Vec<bool>>>,
        Rc<Cell<bool>>,
    );
    impl Render for Toggles {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let values = self.0.clone();
            let states = self.1.clone();
            let toggle = values
                .borrow()
                .last()
                .copied()
                .unwrap_or(CheckState::Unchecked);
            let on = states.borrow().last().copied().unwrap_or(false);
            div()
                .flex()
                .flex_col()
                .child(
                    toggle_button("t", "Select")
                        .state(toggle)
                        .enabled(self.2.get())
                        .three_state(true)
                        .on_state_change(move |next, w, _| {
                            values.borrow_mut().push(next);
                            w.refresh()
                        }),
                )
                .child(
                    toggle_switch("s")
                        .on(on)
                        .enabled(self.2.get())
                        .on_content("Enabled")
                        .off_content("Disabled")
                        .on_change(move |next, w, _| {
                            states.borrow_mut().push(next);
                            w.refresh()
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let values = Rc::new(RefCell::new(vec![]));
    let states = Rc::new(RefCell::new(vec![]));
    let enabled = Rc::new(Cell::new(true));
    let (_, cx) =
        app.add_window_view(|_, _| Toggles(values.clone(), states.clone(), enabled.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "space space enter");
    assert_eq!(
        *values.borrow(),
        [
            CheckState::Checked,
            CheckState::Indeterminate,
            CheckState::Unchecked
        ]
    );
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "enter space");
    assert_eq!(*states.borrow(), [true, false]);
    enabled.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    press(cx, "space");
    cx.simulate_click(point(px(18.), px(12.)), Modifiers::default());
    assert_eq!(states.borrow().len(), 2);
    assert_eq!(values.borrow().len(), 3);
}
struct Rating(Rc<RefCell<Vec<f64>>>, Rc<Cell<u8>>);
impl Render for Rating {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let values = self.0.clone();
        let current = values.borrow().last().copied().unwrap_or(-1.);
        let status = self.1.get();
        div()
            .relative()
            .child(
                rating_control("stars")
                    .value(current)
                    .max(5)
                    .initial_set_value(3)
                    .placeholder_value(2.5)
                    .clearable(true)
                    .read_only(status == 2)
                    .enabled(status != 3)
                    .caption("Score")
                    .item_info(|info| div().size(px(info.size)).bg(info.color))
                    .on_change(move |next, w, _| {
                        values.borrow_mut().push(next);
                        w.refresh()
                    }),
            )
            .children((status == 1).then(|| {
                deferred(
                    anchored()
                        .position(point(px(0.), px(0.)))
                        .child(div().w(px(320.)).h(px(120.)).occlude()),
                )
            }))
    }
}
#[test]
fn rating_drag_is_cancelled_when_covered_disabled_or_read_only() {
    for status in 1..=3 {
        let mut app = TestAppContext::single();
        app.update(init);
        let values = Rc::new(RefCell::new(vec![]));
        let state = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| Rating(values.clone(), state.clone()));
        let start = point(px(14.), px(14.));
        let end = point(px(70.), px(14.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        state.set(status);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert!(values.borrow().is_empty(), "status {status}");
        state.set(0);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert!(
            values.borrow().is_empty(),
            "stale press after status {status}"
        );
        cx.simulate_click(start, Modifiers::default());
        assert_eq!(*values.borrow(), [1.]);
    }
}
#[test]
fn rating_keyboard_uses_initial_value_and_never_reports_unchanged_edges() {
    let mut app = TestAppContext::single();
    app.update(init);
    let values = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Rating(values.clone(), Default::default()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("right end right end home home");
    assert_eq!(*values.borrow(), [3., 5., -1.]);
}

#[test]
fn button_press_release_and_hover_use_distinct_edges() {
    struct View(ClickMode, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let v = self.1.clone();
            div().child(
                button("invoke", "Buy")
                    .width(120.)
                    .click_mode(self.0)
                    .on_click(move |_, _| v.set(v.get() + 1)),
            )
        }
    }
    for mode in [ClickMode::Press, ClickMode::Release, ClickMode::Hover] {
        let mut app = TestAppContext::single();
        app.update(init);
        let log = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| View(mode, log.clone()));
        let p = point(px(25.), px(19.));
        let key = Modifiers::default();
        cx.simulate_mouse_move(point(px(300.), px(120.)), None, key);
        log.set(0);
        cx.simulate_mouse_move(p, None, key);
        assert_eq!(
            log.get(),
            usize::from(mode == ClickMode::Hover),
            "{mode:?} hover"
        );
        cx.simulate_mouse_down(p, MouseButton::Left, key);
        assert_eq!(
            log.get(),
            usize::from(mode != ClickMode::Release),
            "{mode:?} press"
        );
        cx.simulate_mouse_up(p, MouseButton::Left, key);
        assert_eq!(log.get(), 1, "{mode:?} release");
    }
}

#[test]
fn press_fires_on_key_down_once_while_hover_ignores_the_keyboard() {
    use gpui::{InputEvent, KeyUpEvent, Keystroke};
    struct View(ClickMode, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.1.clone();
            div().pt(px(40.)).child(
                button("a", "Click")
                    .click_mode(self.0)
                    .on_click(move |_, _| count.set(count.get() + 1)),
            )
        }
    }
    for mode in [ClickMode::Press, ClickMode::Release, ClickMode::Hover] {
        let mut app = TestAppContext::single();
        app.update(init);
        let count = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| View(mode, count.clone()));
        cx.update(|w, cx| w.focus_next(cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space");
        assert_eq!(
            count.get(),
            usize::from(mode == ClickMode::Press),
            "{mode:?} down"
        );
        cx.update(|w, cx| {
            w.dispatch_event(
                KeyUpEvent {
                    keystroke: Keystroke::parse("space").unwrap(),
                }
                .to_platform_input(),
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(
            count.get(),
            usize::from(mode != ClickMode::Hover),
            "{mode:?} up"
        );
    }
}

#[test]
fn base_activation_is_shared_by_derived_controls_and_rechecks_disabled_commands() {
    struct View(
        usize,
        ClickMode,
        Rc<Cell<usize>>,
        Rc<Cell<bool>>,
        FlyoutHandle,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let allowed = self.3.clone();
            let command =
                FluentCommand::new("Choose", |_, _| {}).can_execute_when(move |_| allowed.get());
            let n = self.2.clone();
            let callback = move |_: &mut Window, _: &mut gpui::App| n.set(n.get() + 1);
            let mode = self.1;
            let menu = flyout("pop", "Menu").handle(self.4.clone());
            let target = match self.0 {
                0 => checkbox("check", "")
                    .content("Check")
                    .command(command)
                    .click_mode(mode)
                    .on_click(callback)
                    .into_any_element(),
                1 => toggle_button("toggle", "")
                    .content("Toggle")
                    .command(command)
                    .click_mode(mode)
                    .on_click(callback)
                    .into_any_element(),
                2 => radio_button("radio", "Pick")
                    .group_name("group")
                    .command(command)
                    .click_mode(mode)
                    .on_click(callback)
                    .into_any_element(),
                3 => hyperlink_button("url", "")
                    .content("Open")
                    .command(command)
                    .click_mode(mode)
                    .on_click(callback)
                    .into_any_element(),
                4 => dropdown_button("drop", "")
                    .content("Menu")
                    .flyout(menu)
                    .command(command)
                    .click_mode(mode)
                    .on_click(callback)
                    .into_any_element(),
                _ => button("regular", "Menu")
                    .flyout(menu)
                    .command(command)
                    .click_mode(mode)
                    .on_click(callback)
                    .into_any_element(),
            };
            div().pt(px(50.)).w(px(180.)).child(target)
        }
    }
    for kind in 0..6 {
        for mode in [ClickMode::Release, ClickMode::Press, ClickMode::Hover] {
            let mut app = TestAppContext::single();
            app.update(|cx| {
                init(cx);
                FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
            });
            let count = Rc::new(Cell::new(0));
            let enabled = Rc::new(Cell::new(true));
            let h = FlyoutHandle::default();
            let (_, cx) = app.add_window_view(|_, _| {
                View(kind, mode, count.clone(), enabled.clone(), h.clone())
            });
            let target = point(px(18.), px(64.));
            let mods = Modifiers::default();
            for allowed in [false, true] {
                cx.simulate_mouse_move(point(px(360.), px(300.)), None, mods);
                enabled.set(allowed);
                if allowed {
                    cx.update(|w, _| w.refresh());
                    cx.run_until_parked();
                }
                cx.simulate_mouse_move(target, None, mods);
                assert_eq!(
                    count.get(),
                    usize::from(allowed && mode == ClickMode::Hover),
                    "hover {kind} {mode:?}"
                );
                cx.simulate_mouse_down(target, MouseButton::Left, mods);
                assert_eq!(
                    count.get(),
                    usize::from(allowed && mode != ClickMode::Release),
                    "down {kind} {mode:?}"
                );
                cx.simulate_mouse_up(target, MouseButton::Left, mods);
                assert_eq!(count.get(), usize::from(allowed), "up {kind} {mode:?}");
                assert_eq!(h.is_open(), allowed && kind >= 4, "flyout {kind} {mode:?}");
                assert_eq!(
                    cx.update(|w, cx| RadioButton::group_selection("group", w, cx))
                        .is_some(),
                    allowed && kind == 2
                );
            }
        }
    }
}

#[test]
fn checked_unchecked_and_indeterminate_follow_committed_values_including_programmatic_changes() {
    type Log = Rc<RefCell<Vec<&'static str>>>;
    struct View(Rc<Cell<CheckState>>, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let current = self.0.get();
            let record = |name| {
                let log = self.1.clone();
                move |_: &mut Window, _: &mut gpui::App| log.borrow_mut().push(name)
            };
            div()
                .flex()
                .flex_col()
                .child(
                    checkbox("c", "C")
                        .state(current)
                        .three_state(true)
                        .on_checked(record("c1"))
                        .on_unchecked(record("c0"))
                        .on_indeterminate(record("c?"))
                        .on_state_change(|_, w, _| w.refresh()),
                )
                .child(
                    toggle_button("t", "T")
                        .state(current)
                        .three_state(true)
                        .on_checked(record("t1"))
                        .on_unchecked(record("t0"))
                        .on_indeterminate(record("t?")),
                )
                .child(
                    radio_button("r", "R")
                        .checked(current.is_checked())
                        .on_checked(record("r1"))
                        .on_unchecked(record("r0")),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let current = Rc::new(Cell::new(CheckState::Unchecked));
    let log = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View(current.clone(), log.clone()));
    cx.simulate_click(point(px(14.), px(16.)), Modifiers::default());
    assert!(
        log.borrow().is_empty(),
        "a rejected change cannot fire committed events"
    );
    for v in [
        CheckState::Checked,
        CheckState::Checked,
        CheckState::Indeterminate,
        CheckState::Unchecked,
    ] {
        current.set(v);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    let mut events = log.borrow().clone();
    events.sort();
    assert_eq!(events, ["c0", "c1", "c?", "r0", "r1", "t0", "t1", "t?"]);
}

#[test]
fn repeat_button_uses_the_latest_rendered_handler_and_respects_release_and_hover() {
    use std::time::Duration;
    struct View(ClickMode, Rc<Cell<u32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let n = self.1.clone();
            let current = n.get();
            div().pt(px(35.)).child(
                repeat_button("tick", "")
                    .content("Repeat")
                    .click_mode(self.0)
                    .delay_ms(35)
                    .interval_ms(15)
                    .on_click(move |w, _| {
                        n.set(current + 1);
                        w.refresh()
                    }),
            )
        }
    }
    for mode in [ClickMode::Press, ClickMode::Hover, ClickMode::Release] {
        let mut app = TestAppContext::single();
        app.update(init);
        let n = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| View(mode, n.clone()));
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        let p = point(px(13.), px(49.));
        let mods = Modifiers::default();
        cx.simulate_mouse_move(p, None, mods);
        if mode != ClickMode::Hover {
            cx.simulate_mouse_down(p, MouseButton::Left, mods);
        }
        cx.run_until_parked();
        let initial = u32::from(mode != ClickMode::Release);
        assert_eq!(n.get(), initial, "initial {mode:?}");
        cx.executor().advance_clock(Duration::from_millis(40));
        cx.run_until_parked();
        assert_eq!(n.get(), initial + 1, "first tick {mode:?}");
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
        assert_eq!(n.get(), initial + 2, "second tick {mode:?}");
        if mode == ClickMode::Hover {
            cx.simulate_mouse_move(point(px(350.), px(150.)), None, mods);
        } else {
            cx.simulate_mouse_up(p, MouseButton::Left, mods);
        }
        cx.executor().advance_clock(Duration::from_millis(65));
        cx.run_until_parked();
        assert_eq!(n.get(), 3, "end {mode:?}");
    }
}
