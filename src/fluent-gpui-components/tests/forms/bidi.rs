use fluent_gpui_components::*;
use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, Window, div, point, px,
};

struct View(Entity<TextInputState>, TextSelectionHandle, bool);
impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(360.))
            .flex()
            .flex_col()
            .child(
                text_box("input", self.0.clone())
                    .password(self.2)
                    .text_reading_order(TextReadingOrder::RightToLeft)
                    .width(320.),
            )
            .child(
                fluent_text("אבגד")
                    .selectable("display")
                    .text_reading_order(TextReadingOrder::DetectFromContent)
                    .selection_handle(self.1.clone()),
            )
    }
}
#[test]
fn hebrew_positions_and_arrows_follow_the_visual_order_without_reversing_stored_text() {
    for password in [false, true] {
        let mut app = TestAppContext::single();
        app.update(init);
        let input = app.new(|cx| TextInputState::new("אבגד", cx));
        let display = TextSelectionHandle::default();
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&input.read(cx).focus_handle(cx), cx);
            View(input.clone(), display.clone(), password)
        });
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        let pos = cx.update(|_, cx| {
            let s = input.read(cx);
            let at = |i| s.get_rect_from_character_index(i, false).unwrap().origin;
            assert!(
                at(0).x > at(1).x && at(1).x > at(4).x,
                "password={password}"
            );
            assert_eq!(s.character_index_from_point(at(1)), Some(1));
            at(2)
        });
        assert!(
            display.position_for_index(0).unwrap().x > display.position_for_index(8).unwrap().x
        );
        cx.simulate_click(pos + point(px(0.), px(8.)), Modifiers::default());
        cx.update(|_, cx| assert_eq!(input.read(cx).selection_start(), 2));
        cx.simulate_keystrokes("left");
        cx.update(|_, cx| assert_eq!(input.read(cx).selection_start(), 3));
        cx.simulate_keystrokes("shift-right");
        cx.update(|_, cx| {
            assert_eq!(input.read(cx).selected_text(), "ג");
            assert_eq!(input.read(cx).text(), "אבגד");
        });
    }
}

#[test]
fn embedded_numbers_keep_their_own_direction_and_full_unicode_selection() {
    let mut app = TestAppContext::single();
    app.update(init);
    let input = app.new(|cx| TextInputState::new("אבג 123 דהו", cx));
    let (_, cx) =
        app.add_window_view(|_, _| View(input.clone(), TextSelectionHandle::default(), false));
    cx.update(|_, cx| {
        let s = input.read(cx);
        let x = |i| s.get_rect_from_character_index(i, false).unwrap().left();
        assert!(x(1) > x(2));
        assert!(x(4) < x(5) && x(5) < x(6));
        assert!(x(1) > x(5) && x(5) > x(9));
        input.update(cx, |s, cx| {
            s.select(1, 8, cx);
            assert_eq!(s.selected_text(), "בג 123 ד");
        });
    });
}
