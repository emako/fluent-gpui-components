use fluent_gpui_components::*;
use gpui::{
    Context, IntoElement, Modifiers, ParentElement, Render, StyleRefinement, TestAppContext,
    Window, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[test]
fn empty_finite_and_unbounded_pagers_expose_the_rendered_cells_and_keep_selection_in_range() {
    use PagerCell::{Ellipsis, Page};
    let p = pager_control("p", 0, 2).template_settings();
    assert_eq!(p.selected_page_index, None);
    assert!(p.pages.is_empty());
    let p = pager_control("p", 20, 24)
        .display_mode(PagerDisplayMode::ButtonPanel)
        .template_settings();
    assert_eq!(p.selected_page_index, Some(19));
    assert_eq!(
        &p.number_panel_items,
        [
            Page(1),
            Ellipsis,
            Page(16),
            Page(17),
            Page(18),
            Page(19),
            Page(20)
        ]
        .as_slice()
    );
    let p = pager_control("p", 0, 0)
        .number_of_pages(-1)
        .selected_page_index(105)
        .display_mode(PagerDisplayMode::ButtonPanel)
        .template_settings();
    assert!(p.unbounded);
    let clipped = pager_control("p", 20, 9)
        .display_mode(PagerDisplayMode::ButtonPanel)
        .button_panel_always_show_first_last_page_index(false)
        .template_settings();
    assert_eq!(clipped.number_panel_items, [Page(9), Page(10), Page(11)]);
    assert_eq!(p.selected_page_index, Some(105));
    assert_eq!(
        &p.number_panel_items,
        [Page(1), Ellipsis, Page(105), Page(106), Page(107)].as_slice()
    );
    let p = pager_control("p", 16, 2)
        .selected_page_index(9)
        .number_of_pages(3)
        .template_settings();
    assert_eq!(p.selected_page_index, Some(2));
    assert_eq!(p.pages, 1..=3);
    assert_eq!(p.display_mode, PagerDisplayMode::ComboBox);
}

#[derive(Clone, Default)]
struct Shared {
    log: Rc<RefCell<Vec<String>>>,
    enabled: Rc<Cell<bool>>,
    page: Rc<Cell<usize>>,
}
struct View(Shared, PagerDisplayMode);
impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let action = |name: &'static str| {
            let log = self.0.log.clone();
            let enabled = self.0.enabled.clone();
            FluentCommand::new(name, move |_, _| log.borrow_mut().push(name.to_owned()))
                .can_execute_when(move |_| enabled.get())
        };
        let p = self.0.page.clone();
        let log = self.0.log.clone();
        let event = log.clone();
        let mut style = StyleRefinement::default();
        style.size.width = Some(px(60.).into());
        gpui::div().child(
            pager_control("test", 3, self.0.page.get())
                .display_mode(self.1)
                .first_button_command(action("first"))
                .previous_button_command(action("prev"))
                .next_button_command(action("next"))
                .last_button_command(action("last"))
                .pager_input_command(action("input"))
                .previous_button_visibility(PagerButtonVisibility::Visible)
                .next_button_visibility(PagerButtonVisibility::Visible)
                .button_panel_always_show_first_last_page_index(true)
                .prefix("Sheet")
                .suffix("of")
                .previous_button_style(StyleRefinement::default())
                .next_button_style(StyleRefinement::default())
                .last_button_style(StyleRefinement::default())
                .first_button_style(style)
                .on_select(move |i, w, _| {
                    log.borrow_mut().push(format!("pick {i}"));
                    p.set(i);
                    w.refresh();
                })
                .on_selected_index_changed(move |e, _, _| {
                    event
                        .borrow_mut()
                        .push(format!("{} -> {}", e.previous_page_index, e.new_page_index))
                }),
        )
    }
}
#[test]
fn pointer_and_keyboard_invoke_the_correct_command_and_changed_event_only_once() {
    let mut app = TestAppContext::single();
    app.update(init);
    let shared = Shared::default();
    shared.enabled.set(true);
    shared.page.set(1);
    let (_, cx) = app.add_window_view(|_, _| View(shared.clone(), PagerDisplayMode::ButtonPanel));
    // First is 60 px wide. Without the style x=50 would be on Previous.
    cx.simulate_click(point(px(50.), px(18.)), Modifiers::default());
    assert_eq!(*shared.log.borrow(), ["first", "pick 0", "1 -> 0"]);
    shared.log.borrow_mut().clear();
    cx.simulate_keystrokes("end enter");
    assert_eq!(*shared.log.borrow(), ["last", "pick 2", "0 -> 2"]);
    shared.log.borrow_mut().clear();
    shared.enabled.set(false);
    cx.simulate_click(point(px(50.), px(18.)), Modifiers::default());
    assert!(shared.log.borrow().is_empty());
    shared.page.set(1);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(*shared.log.borrow(), ["2 -> 1"]);
    shared.log.borrow_mut().clear();
    shared.enabled.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_click(point(px(114.), px(18.)), Modifiers::default());
    assert_eq!(*shared.log.borrow(), ["input", "pick 0", "1 -> 0"]);
}
#[test]
fn numeric_pager_keeps_the_page_visible_and_editable_after_pointer_focus() {
    struct Pages(Rc<Cell<usize>>);
    impl Render for Pages {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let page = self.0.clone();
            gpui::div().child(
                pager_control("pages", 32, page.get())
                    .display_mode(PagerDisplayMode::NumberBox)
                    .on_select(move |i, w, _| {
                        page.set(i);
                        w.refresh();
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let page = Rc::new(Cell::new(29));
    let (_, cx) = app.add_window_view(|_, _| Pages(page.clone()));
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    let (input, bounds) = cx.update(|w, cx| {
        assert!(w.is_window_active());
        (
            NumberBox::input_state("pages-numbox", cx).unwrap(),
            FluentAnimator::anchor_bounds(anim_key(&"pages-numbox".into()), cx).unwrap(),
        )
    });
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.simulate_keystrokes("backspace 2 3");
    cx.run_until_parked();
    assert_eq!(page.get(), 29);
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "23"));
    // The right side of this compact field must still place the caret, not clear the draft.
    cx.simulate_click(
        point(bounds.right() - px(12.), bounds.center().y),
        Modifiers::default(),
    );
    cx.update(|_, cx| {
        assert_eq!(input.read(cx).text(), "23");
        assert_eq!(input.read(cx).scroll_offset_x(), 0.);
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(page.get(), 22);
}

#[test]
fn numeric_pager_reuses_number_box_and_stops_keys_at_the_editor() {
    use gpui::Focusable;
    let mut app = TestAppContext::single();
    app.update(init);
    let shared = Shared::default();
    shared.enabled.set(true);
    let (_, cx) = app.add_window_view(|_, _| View(shared.clone(), PagerDisplayMode::NumberBox));
    cx.update(|w, cx| {
        let input = NumberBox::input_state("test-numbox", cx).unwrap();
        w.focus(&input.read(cx).focus_handle(cx), cx);
        w.activate_window();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a 2 enter");
    assert_eq!(*shared.log.borrow(), ["input", "pick 1", "0 -> 1"]);
    shared.log.borrow_mut().clear();
    cx.simulate_keystrokes("up");
    assert_eq!(*shared.log.borrow(), ["input", "pick 2", "1 -> 2"]);
}

#[test]
fn vertical_pips_wrap_both_ways_and_each_template_knows_its_original_index() {
    use gpui::{ParentElement, Styled, div};
    type Items = Rc<RefCell<Vec<(usize, bool)>>>;
    struct View(Rc<Cell<usize>>, Items, Rc<RefCell<Vec<PagerIndexChanged>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let page = self.0.clone();
            let rendered = self.1.clone();
            let changes = self.2.clone();
            rendered.borrow_mut().clear();
            div().child(
                pips_pager("pips", 6, page.get())
                    .max_visible(3)
                    .previous_button_style(StyleRefinement::default())
                    .next_button_style(StyleRefinement::default())
                    .normal_pip_style(StyleRefinement::default())
                    .selected_pip_style(StyleRefinement::default())
                    .on_selected_index_changed(move |e, _, _| changes.borrow_mut().push(e))
                    .vertical(true)
                    .wrap_mode(PipsPagerWrapMode::Wrap)
                    .next_button_visibility(PipsNavVisibility::Visible)
                    .previous_button_visibility(PipsNavVisibility::Visible)
                    .pip_template(move |i, selected| {
                        rendered.borrow_mut().push((i, selected));
                        div().size(px(6.))
                    })
                    .on_select(move |v, w, _| {
                        page.set(v);
                        w.refresh()
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let log = Items::default();
    let page = Rc::new(Cell::new(0));
    let changes = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(page.clone(), log.clone(), changes.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("up");
    assert_eq!(page.get(), 5);
    assert_eq!(*log.borrow(), [(3, false), (4, false), (5, true)]);
    cx.simulate_keystrokes("down");
    assert_eq!(page.get(), 0);
    assert_eq!(*log.borrow(), [(0, true), (1, false), (2, false)]);
    assert_eq!(
        changes
            .borrow()
            .iter()
            .map(|e| (e.previous_page_index, e.new_page_index))
            .collect::<Vec<_>>(),
        [(0, 5), (5, 0)]
    );
}
