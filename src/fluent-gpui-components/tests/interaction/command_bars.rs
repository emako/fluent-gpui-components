use super::press;
use fluent_gpui_components::*;
use gpui::{
    Context, IntoElement, ParentElement, Render, StyleRefinement, Styled, TestAppContext, Window,
    div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[derive(Default, Clone)]
struct Bar {
    events: Rc<RefCell<Vec<String>>>,
    handle: CommandBarHandle,
    width: Rc<Cell<f32>>,
    changes: Rc<RefCell<Vec<SelectionChanged>>>,
}
impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let record = |name: &'static str| {
            let log = self.events.clone();
            move |_: &mut Window, _: &mut gpui::App| log.borrow_mut().push(name.to_owned())
        };
        let items = (0..25)
            .map(|i| {
                let item = if i == 2 {
                    CommandBarItem::toggle("Pinned", "Pin", true)
                } else {
                    CommandBarItem::button(format!("Action {i}"), "Add")
                };
                item.label_position(AppBarButtonLabelPosition::Collapsed)
                    .secondary(self.width.get() == 0.)
                    .enabled(i != 1)
            })
            .collect();
        let invoked = self.events.clone();
        let changed = self.changes.clone();
        let mut style = StyleRefinement::default();
        style.size.width = Some(px(250.).into());
        style.max_size.height = Some(px(125.).into());
        div()
            .w(px(if self.width.get() == 0. {
                440.
            } else {
                self.width.get()
            }))
            .child(
                command_bar("command", items)
                    .handle(self.handle.clone())
                    .dynamic_overflow(true)
                    .sticky(false)
                    .overflow_button_visibility(CommandBarOverflowVisibility::Visible)
                    .light_dismiss_overlay(true)
                    .overflow_presenter_style(style)
                    .command(2, FluentCommand::new("Pin", record("pin")))
                    .on_dynamic_overflow_items_changing(move |change, _, _| {
                        changed.borrow_mut().push(change)
                    })
                    .on_opening(record("opening"))
                    .on_opened(record("opened"))
                    .on_closing(record("closing"))
                    .on_closed(record("closed"))
                    .on_invoke(move |i, _, _| invoked.borrow_mut().push(format!("command {i}"))),
            )
    }
}
#[test]
fn keyboard_overflow_skips_disabled_commands_scrolls_to_the_last_item_and_restores_focus() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let bar = Bar::default();
    let (_, cx) = app.add_window_view(|_, _| bar.clone());
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    let more = cx.update(|w, cx| w.focused(cx).unwrap());
    press(cx, "enter");
    assert!(bar.handle.is_open());
    assert_eq!(*bar.events.borrow(), ["opening", "opened"]);
    let rect = bar.handle.overflow_bounds().unwrap();
    let settings = bar.handle.template_settings().unwrap();
    assert_eq!(settings.overflow_content_clip_rect, Some(rect));
    assert!(settings.effective_overflow_button_visible);
    assert!(settings.overflow_content_height > f32::from(rect.size.height));
    let appbar = bar.handle.app_bar_template_settings().unwrap();
    assert_eq!(appbar.hidden_vertical_delta, settings.content_height);
    assert_eq!(rect.size, gpui::size(px(250.), px(125.)));
    assert_eq!(bar.handle.overflow_indices(), (0..25).collect::<Vec<_>>());
    cx.simulate_keystrokes("home down");
    press(cx, "enter");
    assert_eq!(
        *bar.events.borrow(),
        ["opening", "opened", "pin", "command 2", "closing", "closed"]
    );
    assert!(!bar.handle.is_open());
    assert!(bar.handle.overflow_bounds().is_none());
    cx.update(|w, _| assert!(more.is_focused(w)));
    bar.events.borrow_mut().clear();
    press(cx, "space");
    cx.simulate_keystrokes("end");
    assert!(bar.handle.overflow_scroll_offset() > px(300.));
    press(cx, "enter");
    assert_eq!(
        *bar.events.borrow(),
        ["opening", "opened", "command 24", "closing", "closed"]
    );
    bar.events.borrow_mut().clear();
    press(cx, "enter");
    cx.simulate_keystrokes("escape");
    assert_eq!(
        *bar.events.borrow(),
        ["opening", "opened", "closing", "closed"]
    );
}
#[test]
fn dynamic_overflow_publishes_original_indices_for_width_changes_once() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let bar = Bar::default();
    bar.width.set(200.);
    let (_, cx) = app.add_window_view(|_, _| bar.clone());
    for _ in 0..3 {
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(bar.changes.borrow().len(), 1);
    let before = bar.changes.borrow()[0].added.clone();
    assert_eq!(before, bar.handle.overflow_indices());
    assert!(before.len() > 10);
    bar.width.set(600.);
    for _ in 0..3 {
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    let log = bar.changes.borrow();
    assert_eq!(log.len(), 2);
    assert!(!log[1].removed.is_empty());
    assert_eq!(log[1].selected, bar.handle.overflow_indices());
    assert!(log[1].removed.iter().all(|idx| before.contains(idx)));
}

#[test]
fn command_flyout_navigates_primary_and_secondary_actions_and_returns_focus() {
    struct Menu(FlyoutHandle, Rc<RefCell<Vec<String>>>, bool);
    impl Render for Menu {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let command = |name: &'static str| {
                let log = self.1.clone();
                FluentCommand::new(name, move |_, _| log.borrow_mut().push(name.to_owned()))
            };
            div().child(
                command_bar_flyout("edit")
                    .handle(self.0.clone())
                    .trigger(button("edit-button", "Edit"))
                    .primary_commands([
                        command("Copy"),
                        command("Paste").can_execute_when(|_| false),
                        command("Cut"),
                    ])
                    .secondary_commands([command("Rename"), command("Delete")])
                    .always_expanded(self.2),
            )
        }
    }
    for expanded in [false, true] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
        });
        let h = FlyoutHandle::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = app.add_window_view(|_, _| Menu(h.clone(), log.clone(), expanded));
        cx.update(|w, cx| w.focus_next(cx));
        cx.run_until_parked();
        let focus = cx.update(|w, cx| w.focused(cx).unwrap());
        press(cx, "enter");
        assert!(h.is_open());
        cx.simulate_keystrokes("right");
        press(cx, "enter");
        assert_eq!(*log.borrow(), ["Cut"]);
        assert!(!h.is_open());
        cx.update(|w, _| assert!(focus.is_focused(w)));
        press(cx, "space");
        cx.simulate_keystrokes("down end");
        press(cx, "enter");
        assert_eq!(*log.borrow(), ["Cut", "Delete"]);
        assert!(!h.is_open());
        press(cx, "enter");
        cx.simulate_keystrokes("escape");
        assert!(!h.is_open());
        assert_eq!(log.borrow().len(), 2);
    }
}
