use super::press;
use fluent_gpui_components::*;
use gpui::{
    Bounds, Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div,
    point, px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
type Log = Rc<RefCell<Vec<&'static str>>>;
fn init_no_motion(cx: &mut gpui::App) {
    init(cx);
    FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
}
#[test]
fn tooltip_closes_on_disable_and_does_not_repeat_open_notifications() {
    struct View(Rc<Cell<bool>>, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let a = self.1.clone();
            let b = self.1.clone();
            with_tooltip("hover", div().size(px(60.)), "Hint")
                .enabled(self.0.get())
                .open(true)
                .placement(PopupPlacement::Bottom)
                .anchor_to_element(true)
                .placement_rect(Bounds::new(point(px(15.), px(44.)), size(px(60.), px(25.))))
                .horizontal_offset(12.)
                .vertical_offset(-1.)
                .on_opened(move |_, _| a.borrow_mut().push("open"))
                .on_closed(move |_, _| b.borrow_mut().push("closed"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init_no_motion);
    let enabled = Rc::new(Cell::new(true));
    let events = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View(enabled.clone(), events.clone()));
    for v in [true, false, false, true, true] {
        enabled.set(v);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(*events.borrow(), ["open", "closed", "open"]);
}
#[derive(Clone, Default)]
struct Bar {
    events: Log,
    open: Rc<Cell<bool>>,
    block: Rc<Cell<bool>>,
    allow_command: Rc<Cell<bool>>,
}
impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let opened = self.events.clone();
        let clicked = opened.clone();
        let accepted = opened.clone();
        let closed = opened.clone();
        let closing = opened.clone();
        let veto = self.block.clone();
        let can = self.allow_command.clone();
        let executed = self.events.clone();
        info_bar("notice", "Draft")
            .severity(InfoBarSeverity::Warning)
            .message("Still editing")
            .content(div().child("Detail"))
            .icon(font_icon("Info"))
            .icon_visible(true)
            .close_button_style(gpui::StyleRefinement::default())
            .action(fluent_text("Review"))
            .on_close_button_click(move |_, _| clicked.borrow_mut().push("click"))
            .open(self.open.get())
            .close_button_command(
                FluentCommand::new("Close", move |_, _| executed.borrow_mut().push("command"))
                    .can_execute_when(move |_| can.get()),
            )
            .on_opened(move |_, _| opened.borrow_mut().push("open"))
            .on_closing(move |r, _, _| {
                closing.borrow_mut().push(match r {
                    InfoBarCloseReason::Programmatic => "programmatic",
                    _ => "request",
                });
                !veto.get()
            })
            .on_close(move |_, _| accepted.borrow_mut().push("dismiss"))
            .on_closed(move |_, _, _| closed.borrow_mut().push("closed"))
    }
}
#[test]
fn info_bar_veto_is_evaluated_once_per_key_and_for_programmatic_close() {
    let mut app = TestAppContext::single();
    app.update(init_no_motion);
    let v = Bar::default();
    v.open.set(true);
    v.allow_command.set(true);
    v.block.set(true);
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(*v.events.borrow(), ["open", "click", "request"]);
    v.open.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(
        *v.events.borrow(),
        ["open", "click", "request", "programmatic"]
    );
    v.open.set(true);
    v.block.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    press(cx, "space");
    assert_eq!(
        *v.events.borrow(),
        [
            "open",
            "click",
            "request",
            "programmatic",
            "click",
            "request",
            "command",
            "dismiss",
            "closed"
        ]
    );
    v.events.borrow_mut().clear();
    for state in [false, true, false, false] {
        v.open.set(state);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(*v.events.borrow(), ["open", "programmatic", "closed"]);
}
#[test]
fn disabled_info_bar_action_is_not_a_close_request() {
    let mut app = TestAppContext::single();
    app.update(init_no_motion);
    let v = Bar::default();
    v.open.set(true);
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "space");
    assert_eq!(*v.events.borrow(), ["open"]);
}

#[derive(Clone, Default)]
struct Tip {
    open: Rc<Cell<bool>>,
    log: Log,
    pending: Rc<RefCell<Option<CloseDeferral>>>,
}
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let first = self.log.clone();
        let next = first.clone();
        let end = first.clone();
        let pending = self.pending.clone();
        div().child(button("back", "Back")).child(
            teaching_tip("tip", "Save", "You can return later.")
                .open(self.open.get())
                .light_dismiss(true)
                .hero_content(div(), 20.)
                .on_opened(move |_, _| first.borrow_mut().push("open"))
                .on_closing(move |req, _, _| {
                    next.borrow_mut().push(match req.result {
                        TeachingTipCloseReason::Programmatic => "programmatic",
                        TeachingTipCloseReason::LightDismiss => "escape",
                        _ => "click",
                    });
                    pending.replace(Some(req.get_deferral()));
                })
                .on_close_reason(move |_, _, _| end.borrow_mut().push("closed")),
        )
    }
}
#[test]
fn teaching_tip_external_close_is_deferred_and_a_stale_completion_cannot_dismiss_a_reopened_tip() {
    let mut app = TestAppContext::single();
    app.update(init_no_motion);
    let tip = Tip::default();
    let (_, cx) = app.add_window_view(|_, _| tip.clone());
    cx.update(|w, cx| w.focus_next(cx));
    let initial = cx.update(|w, cx| w.focused(cx).unwrap());
    for v in [true, false, true] {
        tip.open.set(v);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(*tip.log.borrow(), ["open", "programmatic"]);
    let old = tip.pending.take().unwrap();
    cx.update(|w, cx| old.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(*tip.log.borrow(), ["open", "programmatic"]);
    cx.simulate_keystrokes("escape escape");
    assert_eq!(*tip.log.borrow(), ["open", "programmatic", "escape"]);
    let cancel = tip.pending.take().unwrap();
    cx.update(|w, cx| cancel.complete(false, w, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    let close = tip.pending.take().unwrap();
    cx.update(|w, cx| close.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(
        *tip.log.borrow(),
        ["open", "programmatic", "escape", "escape", "closed"]
    );
    cx.update(|w, _| assert!(initial.is_focused(w)));
}

#[test]
fn teaching_tip_action_and_close_have_independent_commands_and_close_once() {
    struct View(Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let record = |name| {
                let log = self.0.clone();
                move |_: &mut Window, _: &mut gpui::App| log.borrow_mut().push(name)
            };
            let end = self.0.clone();
            div()
                .child(
                    div()
                        .relative()
                        .size(px(60.))
                        .child(anchor_bounds_tracker(anim_key(&"target".into()))),
                )
                .child(
                    teaching_tip("anchored", "Tip", "Review this item")
                        .open(true)
                        .target("target")
                        .preferred_placement(TeachingTipPlacement::Bottom)
                        .tail_visibility(TeachingTipTailVisibility::Visible)
                        .placement_margin(12.)
                        .constrain_to_root_bounds(true)
                        .hero_at_bottom(true)
                        .hero_content("Example", 26.)
                        .action_text("Review")
                        .action_command(FluentCommand::new("Inspect", record("run")))
                        .close_text("Dismiss")
                        .close_button_style(ButtonStyle::Subtle)
                        .close_command(FluentCommand::new("Dismiss", record("finish")))
                        .on_close_button_click(record("click"))
                        .on_close_reason(move |r, _, _| {
                            assert_eq!(r, TeachingTipCloseReason::CloseButton);
                            end.borrow_mut().push("closed");
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init_no_motion);
    let log = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View(log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(*log.borrow(), ["run"]);
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(*log.borrow(), ["run", "click", "finish", "closed"]);
}

#[test]
fn tooltip_from_an_unmounted_page_never_opens_on_the_next_mount() {
    use gpui::Modifiers;
    use std::time::Duration;
    struct View(Rc<Cell<bool>>, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let tip = with_tooltip("help", div().size(px(64.)), "Help")
                .delay_ms(300)
                .on_opened(move |_, _| log.borrow_mut().push("open"));
            div().pt(px(42.)).child(if self.0.get() {
                tip.into_any_element()
            } else {
                div().into_any_element()
            })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init_no_motion);
    let mounted = Rc::new(Cell::new(true));
    let events = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View(mounted.clone(), events.clone()));
    let target = point(px(24.), px(60.));
    cx.simulate_mouse_move(target, None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(150));
    mounted.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(260.), px(210.)), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(350));
    cx.run_until_parked();
    mounted.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(events.borrow().is_empty(), "stale hover timer");
    cx.simulate_mouse_move(target, None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(160));
    cx.run_until_parked();
    assert!(events.borrow().is_empty());
    cx.executor().advance_clock(Duration::from_millis(155));
    cx.run_until_parked();
    assert_eq!(*events.borrow(), ["open"]);
}
