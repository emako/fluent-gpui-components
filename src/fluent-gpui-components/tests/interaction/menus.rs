use super::press;
use fluent_gpui_components::*;
use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext, Window, div};
use std::{cell::RefCell, rc::Rc};
#[derive(Clone, Default)]
struct Menu {
    checks: MenuCheckState,
    events: Rc<RefCell<Vec<MenuCheckChanged>>>,
    invoked: Rc<RefCell<Vec<(usize, usize)>>>,
}
impl Render for Menu {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let events = self.events.clone();
        let invoked = self.invoked.clone();
        div().child(
            menu_bar(
                "main",
                vec![
                    MenuBarGroup {
                        title: "Edit".into(),
                        items: vec![
                            MenuFlyoutEntry::item("Not available").disabled(true),
                            MenuFlyoutEntry::toggle("Show guides", false),
                        ],
                    },
                    MenuBarGroup {
                        title: "Mode".into(),
                        items: vec![
                            MenuFlyoutEntry::radio("First", true).group_name("sort"),
                            MenuFlyoutEntry::radio("Second", false).group_name("sort"),
                            MenuFlyoutEntry::radio("Third", true).group_name("view"),
                            MenuFlyoutEntry::submenu(
                                "Options",
                                vec![MenuFlyoutEntry::radio("Nested", false).group_name("sort")],
                            ),
                        ],
                    },
                ],
            )
            .check_state(self.checks.clone())
            .on_checked_changed(move |change, _, _| events.borrow_mut().push(change))
            .on_select(move |g, i, _, _| invoked.borrow_mut().push((g, i))),
        )
    }
}
#[test]
fn toggling_a_menu_item_by_keyboard_persists_after_closing_and_reopening() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let menu = Menu::default();
    let (_, cx) = app.add_window_view(|_, _| menu.clone());
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    let original = cx.update(|w, cx| w.focused(cx).unwrap());
    for checked in [true, false] {
        cx.simulate_keystrokes("down");
        press(cx, "enter");
        assert_eq!(menu.checks.checked(&[0, 1]), Some(checked));
        let log = menu.events.borrow();
        let e = log.last().unwrap();
        assert_eq!(e.path, [0, 1]);
        assert_eq!(e.checked, checked);
        assert!(e.group.is_none());
        assert!(e.unchecked.is_none());
        cx.update(|w, _| assert!(original.is_focused(w)));
    }
    assert_eq!(menu.events.borrow().len(), 2);
    assert_eq!(*menu.invoked.borrow(), [(0, 1), (0, 1)]);
}
#[test]
fn named_radio_group_unchecks_a_sibling_even_when_selection_is_in_a_submenu() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let m = Menu::default();
    let (_, cx) = app.add_window_view(|_, _| m.clone());
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("down right home down");
    press(cx, "enter");
    assert_eq!(m.checks.checked(&[1, 0]), Some(false));
    assert_eq!(m.checks.checked(&[1, 1]), Some(true));
    assert_eq!(m.checks.checked(&[1, 2]), Some(true));
    assert_eq!(m.events.borrow()[0].unchecked, Some(vec![1, 0]));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("down end right");
    press(cx, "enter");
    assert_eq!(m.checks.checked(&[1, 1]), Some(false));
    assert_eq!(m.checks.checked(&[1, 3, 0]), Some(true));
    assert_eq!(m.checks.checked(&[1, 2]), Some(true));
    let changes = m.events.borrow();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1].group.as_deref(), Some("sort"));
    assert_eq!(changes[1].unchecked, Some(vec![1, 1]));
}
