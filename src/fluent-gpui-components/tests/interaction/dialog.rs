use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Render, TestAppContext, Window};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
struct State {
    enabled: Cell<bool>,
    open: Cell<bool>,
    pending: RefCell<Option<CloseDeferral>>,
    events: RefCell<Vec<&'static str>>,
}

struct Modal(Rc<State>);
impl Render for Modal {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let opening = self.0.clone();
        let closing = self.0.clone();
        let complete = self.0.clone();
        let closed = self.0.clone();
        content_dialog("confirm", "Confirm")
            .open(self.0.open.get())
            .primary_text("save")
            .primary_button_enabled(self.0.enabled.get())
            .default_button(DialogButton::Primary)
            .on_opened(move |_, _| opening.events.borrow_mut().push("opened"))
            .on_closing(move |request, _, _| {
                closing.events.borrow_mut().push("closing");
                *closing.pending.borrow_mut() = Some(request.get_deferral());
            })
            .on_result(move |result, w, _| {
                assert_eq!(result, DialogResult::Primary);
                complete.open.set(false);
                complete.events.borrow_mut().push("result");
                w.refresh();
            })
            .on_closed(move |result, _, _| {
                assert_eq!(result, DialogResult::Primary);
                closed.events.borrow_mut().push("closed")
            })
    }
}
#[test]
fn disabled_submit_cancel_retry_and_finish_exactly_once() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let state = Rc::new(State::default());
    state.open.set(true);
    let (_, cx) = app.add_window_view(|_, _| Modal(state.clone()));
    cx.simulate_keystrokes("enter");
    assert_eq!(*state.events.borrow(), ["opened"]);
    state.enabled.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("enter enter escape");
    assert_eq!(*state.events.borrow(), ["opened", "closing"]);
    let d = state.pending.borrow_mut().take().unwrap();
    cx.update(|w, cx| d.complete(false, w, cx));
    cx.run_until_parked();
    assert!(state.open.get());
    cx.simulate_keystrokes("enter");
    let d = state.pending.borrow_mut().take().unwrap();
    cx.update(|w, cx| d.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(
        *state.events.borrow(),
        ["opened", "closing", "closing", "result", "closed"]
    );
}

#[test]
fn show_async_resolves_after_exit_and_can_be_reused() {
    use std::future::Future;
    use std::task::{Poll, Waker};
    struct Dialog(ContentDialogHandle);
    impl Render for Dialog {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            content_dialog("async", "Async")
                .handle(self.0.clone())
                .primary_text("OK")
                .default_button(DialogButton::Primary)
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let handle = ContentDialogHandle::default();
    let (_, cx) = app.add_window_view(|_, _| Dialog(handle.clone()));
    let mut task = Box::pin(cx.update(|w, _| handle.show_async(w)));
    let mut context = std::task::Context::from_waker(Waker::noop());
    cx.run_until_parked();
    assert!(task.as_mut().poll(&mut context).is_pending());
    cx.simulate_keystrokes("enter");
    assert_eq!(
        task.as_mut().poll(&mut context),
        Poll::Ready(DialogResult::Primary)
    );
    let mut task = Box::pin(cx.update(|w, _| handle.show_async(w)));
    cx.run_until_parked();
    cx.update(|w, _| handle.hide(w));
    cx.run_until_parked();
    assert_eq!(
        task.as_mut().poll(&mut context),
        Poll::Ready(DialogResult::None)
    );
}

#[derive(Default)]
struct SessionProbe {
    handle: ContentDialogHandle,
    mounted: Cell<bool>,
    allowed: Cell<bool>,
    pending: RefCell<Option<CloseDeferral>>,
    saves: Cell<u32>,
}
struct SessionView(Rc<SessionProbe>);
impl Render for SessionView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if !self.0.mounted.get() {
            return gpui::div().into_any_element();
        }
        let p = self.0.clone();
        let condition = p.clone();
        let pending = p.clone();
        let cmd = FluentCommand::new("Save", move |_, _| p.saves.set(p.saves.get() + 1))
            .can_execute_when(move |_| condition.allowed.get());
        content_dialog("session", "Save")
            .handle(self.0.handle.clone())
            .primary_text("Save")
            .primary_command(cmd)
            .default_button(DialogButton::Primary)
            .on_closing(move |req, _, _| *pending.pending.borrow_mut() = Some(req.get_deferral()))
            .into_any_element()
    }
}
#[test]
fn unmount_resolves_waiters_and_delayed_result_cannot_affect_next_session() {
    use std::{
        future::Future,
        task::{Poll, Waker},
    };
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let p = Rc::new(SessionProbe::default());
    p.mounted.set(true);
    p.allowed.set(true);
    let (_, cx) = app.add_window_view(|_, _| SessionView(p.clone()));
    let mut ctx = std::task::Context::from_waker(Waker::noop());
    let mut first = Box::pin(cx.update(|w, _| p.handle.show_async(w)));
    let mut second = Box::pin(cx.update(|w, _| p.handle.show_async(w)));
    cx.run_until_parked();
    assert!(first.as_mut().poll(&mut ctx).is_pending());
    cx.simulate_keystrokes("enter");
    let stale = p.pending.take().unwrap();
    p.mounted.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(
        first.as_mut().poll(&mut ctx),
        Poll::Ready(DialogResult::None)
    );
    assert_eq!(
        second.as_mut().poll(&mut ctx),
        Poll::Ready(DialogResult::None)
    );
    assert!(!p.handle.is_open());
    p.mounted.set(true);
    let mut third = Box::pin(cx.update(|w, _| p.handle.show_async(w)));
    cx.run_until_parked();
    cx.update(|w, cx| stale.complete(true, w, cx));
    cx.run_until_parked();
    assert!(third.as_mut().poll(&mut ctx).is_pending());
    assert_eq!(p.saves.get(), 0);
    cx.simulate_keystrokes("enter");
    let d = p.pending.take().unwrap();
    cx.update(|w, cx| d.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(
        third.as_mut().poll(&mut ctx),
        Poll::Ready(DialogResult::Primary)
    );
    assert_eq!(p.saves.get(), 1);
}

#[test]
fn command_losing_can_execute_during_deferral_keeps_dialog_open_for_retry() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let p = Rc::new(SessionProbe::default());
    p.mounted.set(true);
    p.allowed.set(true);
    let (_, cx) = app.add_window_view(|_, _| SessionView(p.clone()));
    let _task = cx.update(|w, _| p.handle.show_async(w));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    p.allowed.set(false);
    let d = p.pending.take().unwrap();
    cx.update(|w, cx| d.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(p.saves.get(), 0);
    assert!(p.handle.is_open());
    p.allowed.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    let d = p.pending.take().unwrap();
    cx.update(|w, cx| d.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(p.saves.get(), 1);
    assert!(!p.handle.is_open());
}

#[test]
fn modal_tab_cycles_and_enter_activates_the_focused_action_once() {
    use gpui::{InputEvent, KeyUpEvent, Keystroke, ParentElement, div};
    struct View(Rc<RefCell<Vec<DialogResult>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let calls = self.0.clone();
            div()
                .child(button("background", "outside").on_click(|_, _| panic!("escaped modal")))
                .child(
                    content_dialog("actions", "Save it?")
                        .open(true)
                        .primary_text("Save")
                        .close_text("Cancel")
                        .default_button(DialogButton::Primary)
                        .on_closing(move |req, _, _| {
                            calls.borrow_mut().push(req.result);
                            req.cancel()
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let calls = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(calls.clone()));
    let initial = cx.update(|w, cx| w.focused(cx).unwrap());
    cx.simulate_keystrokes("tab");
    let first = cx.update(|w, cx| w.focused(cx).unwrap());
    assert_ne!(initial, first);
    cx.simulate_keystrokes("tab");
    let second = cx.update(|w, cx| w.focused(cx).unwrap());
    assert_ne!(first, second);
    cx.simulate_keystrokes("tab");
    cx.update(|w, _| assert!(first.is_focused(w)));
    cx.simulate_keystrokes("shift-tab enter");
    cx.update(|w, cx| {
        assert!(second.is_focused(w));
        w.dispatch_event(
            KeyUpEvent {
                keystroke: Keystroke::parse("enter").unwrap(),
            }
            .to_platform_input(),
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(*calls.borrow(), [DialogResult::None]);
}

#[test]
fn primary_secondary_and_close_actions_match_their_commands_and_finish_once() {
    use gpui::{ParentElement, div};
    type Log = Rc<RefCell<Vec<&'static str>>>;
    struct View(DialogButton, Log, Rc<Cell<bool>>, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let record = |name| {
                let log = self.1.clone();
                move |_: &mut Window, _: &mut gpui::App| log.borrow_mut().push(name)
            };
            let log = self.1.clone();
            let open = self.2.clone();
            content_dialog("choices", "Decide")
                .title_element(div().child("Choose action"))
                .body("Save this draft?")
                .full_size_desired(true)
                .open(open.get())
                .primary("Primary", record("primary"))
                .secondary("More", record("secondary"))
                .secondary_text("Later")
                .close("Cancel", record("close"))
                .secondary_button_enabled(self.3.get())
                .primary_button_style(ButtonStyle::Accent)
                .secondary_button_style(ButtonStyle::Default)
                .close_button_style(ButtonStyle::Subtle)
                .secondary_command(FluentCommand::new("Later", record("later")))
                .close_command(FluentCommand::new("Cancel", record("cancel")))
                .default_button(self.0)
                .on_result(move |_, w, _| {
                    open.set(false);
                    w.refresh()
                })
                .on_closed(move |r, _, _| {
                    log.borrow_mut().push(match r {
                        DialogResult::None => "none",
                        DialogResult::Primary => "saved",
                        DialogResult::Secondary => "deferred",
                    })
                })
        }
    }
    for (which, expected) in [
        (DialogButton::Primary, vec!["primary", "saved"]),
        (
            DialogButton::Secondary,
            vec!["later", "secondary", "deferred"],
        ),
        (DialogButton::Close, vec!["cancel", "close", "none"]),
    ] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
        });
        let log = Log::default();
        let open = Rc::new(Cell::new(true));
        let allow = Rc::new(Cell::new(false));
        let (_, cx) =
            app.add_window_view(|_, _| View(which, log.clone(), open.clone(), allow.clone()));
        if which == DialogButton::Secondary {
            super::press(cx, "enter");
            assert!(log.borrow().is_empty());
            assert!(open.get());
            allow.set(true);
            cx.update(|w, _| w.refresh());
            cx.run_until_parked();
        }
        super::press(cx, "enter");
        assert_eq!(*log.borrow(), expected);
        assert!(!open.get());
    }
}
