use super::press;
use fluent_gpui_components::*;
use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div, px};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[test]
fn back_and_pane_requests_are_single_on_keyboard_activation_and_back_can_be_disabled() {
    struct View(Rc<RefCell<Vec<&'static str>>>, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let back = self.0.clone();
            let pane = self.0.clone();
            div().w(px(880.)).child(
                title_bar("document", "Plan")
                    .icon("Document")
                    .subtitle("Draft")
                    .integrate_window(false)
                    .show_window_controls(false)
                    .auto_refresh_drag_regions(false)
                    .back_disabled(self.1.get())
                    .on_back(move |_, _| back.borrow_mut().push("back"))
                    .on_pane_toggle(move |_, _| pane.borrow_mut().push("pane"))
                    .left_header("Left")
                    .right_header("Right")
                    .content("Editor"),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let log = Rc::new(RefCell::new(vec![]));
    let disabled = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| View(log.clone(), disabled.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        TitleBar::recompute_drag_regions("document", w, cx);
        w.focus_next(cx);
    });
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(*log.borrow(), ["back"]);
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "space");
    assert_eq!(*log.borrow(), ["back", "pane"]);
    disabled.set(true);
    cx.update(|w, cx| {
        w.blur(cx);
        w.refresh();
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(*log.borrow(), ["back", "pane", "pane"]);
}
