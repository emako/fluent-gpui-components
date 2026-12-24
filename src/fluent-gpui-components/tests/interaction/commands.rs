use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
use std::{cell::Cell, rc::Rc};
#[test]
fn shared_command_rechecks_can_execute_and_keeps_its_parameter() {
    let enabled = Rc::new(Cell::new(true));
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let available = enabled.clone();
    let command =
        FluentCommand::with_parameter("Add", 3, move |value, _, _| count.set(count.get() + value))
            .can_execute_when(move |_| available.get());
    struct Root(FluentCommand);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            button("add", "").width(100.).command(self.0.clone())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| Root(command.clone()));
    cx.simulate_click(point(px(15.), px(15.)), Modifiers::default());
    assert_eq!(calls.get(), 3);
    enabled.set(false);
    cx.simulate_click(point(px(15.), px(15.)), Modifiers::default());
    cx.update(|w, cx| assert!(!command.execute(w, cx)));
    assert_eq!(calls.get(), 3);
}

#[test]
fn radio_group_starts_empty_and_skips_disabled_items() {
    let group = radio_buttons("g", ["A", "B", "C"]).max_columns(2);
    assert_eq!(group.selected_index(), None);
    struct Group(Rc<Cell<Option<usize>>>);
    impl Render for Group {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let selected = self.0.clone();
            radio_buttons("group", ["red", "green", "blue"])
                .selected_opt(selected.get())
                .item_enabled(|i| i != 1)
                .on_select(move |i, w, _| {
                    selected.set(Some(i));
                    w.refresh();
                })
        }
    }
    let state = Rc::new(Cell::new(None));
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| Group(state.clone()));
    cx.simulate_click(point(px(15.), px(15.)), Modifiers::default());
    assert_eq!(state.get(), Some(0));
    cx.simulate_keystrokes("down");
    assert_eq!(state.get(), Some(2));
    cx.simulate_keystrokes("home");
    assert_eq!(state.get(), Some(0));
}
#[test]
fn pager_handles_empty_finite_wrapped_and_unknown_counts() {
    assert_eq!(pips_pager("p", 0, 0).visible_pages(), 0..0);
    assert_eq!(pips_pager("p", 20, 8).visible_pages(), 6..11);
    assert_eq!(
        pips_pager("p", 3, 2)
            .wrap_mode(PipsPagerWrapMode::Wrap)
            .next_page(),
        Some(0)
    );
    assert_eq!(PipsPager::unbounded("p", 100).next_page(), Some(101));
}

#[test]
fn submenu_keyboard_resolves_a_path_and_skips_a_disabled_command() {
    use std::cell::RefCell;
    struct Menu(Rc<RefCell<Vec<Vec<usize>>>>);
    impl Render for Menu {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.0.clone();
            menu_flyout(
                "nested",
                vec![
                    MenuFlyoutEntry::item("Skip").disabled(true),
                    MenuFlyoutEntry::submenu(
                        "Open",
                        vec![
                            MenuFlyoutEntry::command(
                                FluentCommand::new("Disabled", |_, _| panic!("disabled"))
                                    .can_execute_when(|_| false),
                            ),
                            MenuFlyoutEntry::item("File").icon("Document"),
                        ],
                    ),
                ],
            )
            .corner_radius(6.)
            .on_select_path(move |path, _, _| events.borrow_mut().push(path))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let events = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Menu(events.clone()));
    cx.simulate_keystrokes("down right enter");
    assert_eq!(*events.borrow(), vec![vec![1, 1]]);
}

#[test]
fn repeat_timer_stops_after_focus_loss_disable_release_and_removal() {
    use gpui::{MouseButton, div};
    use std::time::Duration;
    struct Root(Rc<Cell<u32>>, Rc<Cell<bool>>, Rc<Cell<bool>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if !self.2.get() {
                return div().into_any_element();
            }
            let calls = self.0.clone();
            repeat_button("repeat", "Repeat")
                .delay_ms(25)
                .interval_ms(15)
                .enabled(self.1.get())
                .on_click(move |_, _| calls.set(calls.get() + 1))
                .into_any_element()
        }
    }
    for stop in ["blur", "disable", "release", "remove"] {
        let mut app = TestAppContext::single();
        app.update(init);
        let calls = Rc::new(Cell::new(0));
        let active = Rc::new(Cell::new(true));
        let mounted = Rc::new(Cell::new(true));
        let (_, cx) =
            app.add_window_view(|_, _| Root(calls.clone(), active.clone(), mounted.clone()));
        let pt = point(px(15.), px(14.));
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.simulate_mouse_move(pt, None, Modifiers::default());
        cx.simulate_mouse_down(pt, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(calls.get(), 1);
        cx.update(|w, cx| {
            assert!(w.is_window_active(), "window inactive");
            assert!(w.focused(cx).is_some(), "focus lost before tick");
            assert!(
                ControlState::pointer_state("repeat", cx).1,
                "pointer press lost before tick"
            );
        });
        cx.executor().advance_clock(Duration::from_millis(30));
        cx.run_until_parked();
        let count = calls.get();
        assert!(count > 1, "positive repeat control");
        match stop {
            "blur" => cx.update(|w, cx| w.blur(cx)),
            "disable" => active.set(false),
            "release" => cx.simulate_mouse_up(pt, MouseButton::Left, Modifiers::default()),
            _ => mounted.set(false),
        }
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(calls.get(), count, "{stop}");
    }
}

#[test]
fn dropdown_keyboard_escape_and_selection_return_focus_to_trigger() {
    struct Root(Rc<Cell<u32>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.0.clone();
            dropdown_button("target", "Open").menu_items(vec![MenuFlyoutEntry::command(
                FluentCommand::new("Save", move |_, _| log.set(log.get() + 1)),
            )])
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let log = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| Root(log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    let target = cx.update(|w, cx| w.focused(cx).unwrap());
    cx.simulate_keystrokes("f4");
    cx.update(|w, _| assert!(!target.is_focused(w)));
    cx.simulate_keystrokes("escape");
    cx.update(|w, _| assert!(target.is_focused(w)));
    cx.simulate_keystrokes("down down enter");
    assert_eq!(log.get(), 1);
    cx.update(|w, _| assert!(target.is_focused(w)));
}

#[test]
fn named_radio_group_tracks_controlled_changes_and_releases_removed_members() {
    use gpui::{ElementId, ParentElement, div};
    struct Root(Rc<Cell<Option<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.get();
            div().children(value.map(|selected| {
                div()
                    .child(
                        radio_button("a", "A")
                            .group_name("g")
                            .checked(selected == 0),
                    )
                    .child(
                        radio_button("b", "B")
                            .group_name("g")
                            .checked(selected == 1),
                    )
            }))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let value = Rc::new(Cell::new(Some(0)));
    let (_, cx) = app.add_window_view(|_, _| Root(value.clone()));
    for (selected, id) in [(Some(0), Some("a")), (Some(1), Some("b")), (None, None)] {
        value.set(selected);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.update(|w, cx| {
            assert_eq!(
                RadioButton::group_selection("g", w, cx),
                id.map(ElementId::from)
            )
        });
    }
}

#[test]
fn repeat_button_key_up_cancels_keyboard_repeat() {
    use gpui::{InputEvent, KeyUpEvent, Keystroke};
    use std::time::Duration;
    struct View(Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let ticks = self.0.clone();
            repeat_button("tick", "Tick")
                .delay_ms(30)
                .interval_ms(10)
                .on_click(move |_, _| ticks.set(ticks.get() + 1))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let count = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(count.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        w.focus_next(cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("space");
    cx.executor().advance_clock(Duration::from_millis(45));
    cx.run_until_parked();
    let repeated = count.get();
    assert!(repeated > 1);
    cx.update(|w, cx| {
        w.dispatch_event(
            KeyUpEvent {
                keystroke: Keystroke::parse("space").unwrap(),
            }
            .to_platform_input(),
            cx,
        );
    });
    cx.executor().advance_clock(Duration::from_millis(75));
    cx.run_until_parked();
    assert_eq!(count.get(), repeated);
}

#[test]
fn radio_container_reports_state_and_only_focuses_available_items() {
    struct View(RadioButtonsHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let source =
                ItemsSourceView::new([("a", "First"), ("b", "Second"), ("c", "Third")], |r| r.0)
                    .unwrap();
            RadioButtons::from_source("list", &source, |r| r.1.into())
                .handle(self.0.clone())
                .item_enabled(|i| i != 1)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = RadioButtonsHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone()));
    assert!(handle.selected_item().is_none());
    assert!(handle.container_from_index(3).is_none());
    cx.update(|w, cx| {
        assert!(!handle.container_from_index(1).unwrap().focus(w, cx));
        assert!(handle.container_from_index(0).unwrap().focus(w, cx));
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    let selected = handle.selected_item().unwrap();
    assert_eq!(selected.index, 2);
    assert_eq!(selected.label.as_ref(), "Third");
    assert!(selected.enabled && selected.selected);
}

#[test]
fn replacing_a_radio_label_selects_the_matching_item_and_publishes_a_delta() {
    use std::cell::RefCell;
    struct WindowView(
        Rc<Cell<bool>>,
        Rc<RefCell<Vec<SelectionChanged>>>,
        RadioButtonsHandle,
    );
    impl Render for WindowView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            radio_buttons("choice", ["One", "Two", "Three"])
                .header_element(fluent_text("Choice"))
                .item_template(|i, s| fluent_text(format!("{i} {s}")))
                .selected_item(if self.0.get() { "Three" } else { "One" })
                .handle(self.2.clone())
                .on_selection_changed(move |d, _, _| log.borrow_mut().push(d))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let changed = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    let h = RadioButtonsHandle::default();
    let (_, cx) = app.add_window_view(|_, _| WindowView(changed.clone(), log.clone(), h.clone()));
    assert_eq!(h.selected_item().unwrap().index, 0);
    // The controlled owner ignores this request. No effective selection changed.
    cx.update(|w, cx| {
        assert!(h.container_from_index(0).unwrap().focus(w, cx));
    });
    cx.simulate_keystrokes("down");
    assert!(log.borrow().is_empty());
    changed.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(h.selected_item().unwrap().index, 2);
    assert_eq!(*log.borrow(), [SelectionChanged::between([0], [2])]);
}
