use fluent_gpui_components::*;
use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, Modifiers, MouseButton, ParentElement,
    Render, Styled, TestAppContext, Window, div, point, px,
};
use std::{cell::Cell, rc::Rc};

#[test]
fn variable_layouts_realize_only_visible_views_and_follow_scroll_requests() {
    struct View(ItemsRepeaterHandle, RepeaterLayout, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let built = self.2.clone();
            div().w(px(320.)).child(
                items_repeater("flow", 10_000, move |_| {
                    built.set(built.get() + 1);
                    div().size_full()
                })
                .layout(self.1.clone())
                .height(140.)
                .cache_rows(1)
                .handle(self.0.clone()),
            )
        }
    }
    for layout in [
        RepeaterLayout::from(
            StaggeredLayout::new(|i, _| 40. + (i % 4) as f32 * 10.).desired_column_width(100.),
        ),
        WrapLayout::new(|i| (72. + (i % 3) as f32 * 8., 40.)).into(),
        WrapLayout::new(|_| (80., 40.))
            .orientation(PanelOrientation::Vertical)
            .into(),
    ] {
        let mut app = TestAppContext::single();
        app.update(init);
        let h = ItemsRepeaterHandle::default();
        let built = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| View(h.clone(), layout, built.clone()));
        cx.run_until_parked();
        assert!(h.try_get_element(0).is_some());
        assert!(h.try_get_element(9000).is_none());
        cx.update(|w, _| h.bring_into_view(9000, w));
        cx.run_until_parked();
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert!(
            h.try_get_element(9000).is_some(),
            "{:?}",
            h.realized_items()
        );
        assert!(h.try_get_element(0).is_none());
        assert!(built.get() < 300);
    }
}

#[test]
fn mention_replaces_only_query_and_tracks_utf8_edits_undo_and_redo() {
    struct View(Entity<TextInputState>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(420.))
                .child(rich_suggest_box("text", self.0.clone()).suggestions([
                    RichSuggestion::new('@', "42", "Alex Chen"),
                    RichSuggestion::new('#', "7", "Art"),
                ]))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let draft = app.new(|cx| TextInputState::new("你好 @al today", cx));
    let (_, cx) = app.add_window_view(|_, _| View(draft.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        w.focus(&draft.read(cx).focus_handle(cx), cx);
        draft.update(cx, |s, cx| s.select(6, 0, cx));
        w.refresh();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| {
        draft.update(cx, |s, cx| {
            assert_eq!(s.text(), "你好 @Alex Chen today");
            assert_eq!(s.suggest_tokens()[0].range, 7..17);
            s.select(0, 0, cx);
            s.set_selected_text("😀", cx);
            assert_eq!(s.suggest_tokens()[0].range, 11..21);
            s.select(7, 1, cx);
            s.set_selected_text("X", cx);
            assert!(s.suggest_tokens().is_empty());
            assert!(s.undo(cx));
            assert_eq!(s.suggest_tokens()[0].item.id.as_ref(), "42");
            assert!(s.redo(cx));
            assert!(s.suggest_tokens().is_empty());
            s.set_text("Next line", cx);
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| assert_eq!(draft.read(cx).text(), "Next line\n"));
    cx.update(|w, cx| {
        draft.update(cx, |s, cx| s.set_text("@al", cx));
        w.refresh();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| assert_eq!(draft.read(cx).text(), "@al\n"));
    cx.update(|w, cx| {
        draft.update(cx, |s, cx| s.set_text("@al", cx));
        w.refresh();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("down tab");
    cx.update(|_, cx| assert_eq!(draft.read(cx).text(), "@Alex Chen "));
    cx.update(|w, cx| {
        draft.update(cx, |s, cx| s.set_selected_text("@al", cx));
        w.refresh();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| {
        let tokens = draft.read(cx).suggest_tokens();
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].item.id, tokens[1].item.id);
        assert_ne!(tokens[0].token_id, tokens[1].token_id);
    });
}

#[test]
fn tabbed_commands_skip_disabled_tabs_and_replace_active_bar() {
    struct View(Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let selected = self.0.clone();
            let tabs = ["File", "Edit", "View"]
                .into_iter()
                .enumerate()
                .map(|(i, title)| {
                    TabbedCommandBarItem::new(
                        title,
                        command_bar(title, vec![CommandBarItem::button(title, "Copy")]).content(
                            div()
                                .size(px(24.))
                                .child(anchor_bounds_tracker(anim_key(&title.into()))),
                        ),
                    )
                    .enabled(i != 1)
                })
                .collect();
            div()
                .w(px(480.))
                .child(tabbed_command_bar("tabs", tabs, selected.get()).on_select(
                    move |i, w, _| {
                        selected.set(i);
                        w.refresh()
                    },
                ))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let selected = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(selected.clone()));
    cx.simulate_click(point(px(24.), px(20.)), Modifiers::default());
    cx.simulate_keystrokes("right enter");
    assert_eq!(selected.get(), 2);
    cx.update(|_, cx| {
        assert!(FluentAnimator::anchor_bounds(anim_key(&"View".into()), cx).is_some())
    });
}

#[test]
fn gauge_pointer_and_keyboard_respect_the_range() {
    struct View(Rc<Cell<f32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let level = self.0.clone();
            radial_gauge("level", level.get())
                .range(0., 80.)
                .step(2.)
                .size(180.)
                .on_change(move |v, w, _| {
                    level.set(v);
                    w.refresh()
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let level = Rc::new(Cell::new(0.));
    let (_, cx) = app.add_window_view(|_, _| View(level.clone()));
    cx.simulate_click(point(px(90.), px(20.)), Modifiers::default());
    assert_eq!(level.get(), 40.);
    cx.simulate_keystrokes("up");
    assert_eq!(level.get(), 42.);
    cx.simulate_keystrokes("end right");
    assert_eq!(level.get(), 80.);
}

#[test]
fn property_sizer_maps_drag_pixels_to_signed_units() {
    struct View(Rc<Cell<f64>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.clone();
            div().h(px(90.)).child(
                property_sizer("gain", value.get())
                    .keyboard_increment(1.)
                    .range(-10., 10.)
                    .units_per_pixel(0.25)
                    .on_change(move |v, w, _| {
                        value.set(v);
                        w.refresh()
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let value = Rc::new(Cell::new(-5.));
    let (_, cx) = app.add_window_view(|_, _| View(value.clone()));
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    let mods = Modifiers::default();
    let end = point(px(30.), px(25.));
    cx.simulate_mouse_down(point(px(6.), px(25.)), MouseButton::Left, mods);
    cx.simulate_mouse_move(end, MouseButton::Left, mods);
    cx.simulate_mouse_up(end, MouseButton::Left, mods);
    assert_eq!(value.get(), 1.);
    cx.simulate_keystrokes("left");
    assert_eq!(value.get(), 0.75);
}
