use fluent_gpui_components::{NumberBox, NumberBoxValidation};

#[test]
fn empty_invalid_and_numeric_have_distinct_transitions() {
    let n = NumberBox::new("test", 12.).range(0., 100.);
    let empty = n.validate_text("");
    assert!(empty.value.is_nan() && empty.changed && empty.text.is_empty());
    let from_empty = NumberBox::new("empty", f64::NAN).validate_text("12");
    assert!(from_empty.changed);
    assert_eq!(from_empty.value, 12.);
    assert!(
        !NumberBox::new("empty", f64::NAN)
            .validate_text("  ")
            .changed
    );
    assert_eq!(n.validate_text("bad").text, "12");
    assert_eq!(n.validate_text("1,5").value, 12.);
    let raw = n
        .validation(NumberBoxValidation::Disabled)
        .validate_text("bad");
    assert_eq!(raw.text, "bad");
    assert_eq!(raw.value, 12.);
    assert!(!raw.changed);
}

#[test]
fn ranges_follow_the_last_bound_and_never_panic() {
    assert_eq!(
        NumberBox::new("n", 3.)
            .range(10., 0.)
            .validate_text("5")
            .value,
        0.
    );
    assert_eq!(
        NumberBox::new("n", 3.)
            .max(0.)
            .min(10.)
            .validate_text("5")
            .value,
        10.
    );
    assert_eq!(
        NumberBox::new("n", 31.).max(10.).validate_text("x").value,
        10.
    );
}

#[test]
fn expressions_obey_precedence_and_reject_invalid_results() {
    let n = NumberBox::new("n", 4.).accepts_expression(true);
    for (text, expected) in [
        ("2+3*4", 14.),
        ("(3+2)^2", 25.),
        ("2^3^2", 64.),
        ("2e-2 * 5", 0.1),
        ("20%3", 4.),
        ("2/0", 4.),
        ("3+", 4.),
        ("2 3", 4.),
    ] {
        assert_eq!(n.validate_text(text).value, expected, "{text}");
    }
    assert_eq!(NumberBox::new("n", 4.).validate_text("2+3").value, 4.);
    assert_eq!(n.validate_text(&"(".repeat(10000)).value, 4.);
}

#[test]
fn number_box_only_shows_clear_above_five_em() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, IntoElement, Modifiers, ParentElement, Render, TestAppContext, Window, div, point,
        px,
    };
    struct View(f32);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(number_box("n", 23.).precision(0).width(self.0))
        }
    }
    for (width, expected) in [(70., "23"), (71., "")] {
        let mut app = TestAppContext::single();
        app.update(init);
        let (_, cx) = app.add_window_view(|_, _| View(width));
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.simulate_click(point(px(12.), px(16.)), Modifiers::default());
        cx.run_until_parked();
        cx.simulate_click(point(px(width - 12.), px(16.)), Modifiers::default());
        cx.update(|_, cx| {
            let input = NumberBox::input_state("n", cx).unwrap();
            assert_eq!(input.read(cx).text(), expected, "width {width}");
        });
    }
}

#[test]
fn live_number_box_keeps_empty_and_external_values_in_sync() {
    use fluent_gpui_components::*;
    use gpui::{Context, Focusable, IntoElement, Render, TestAppContext, Window};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    type ValueLog = Rc<RefCell<Vec<(f64, f64)>>>;
    struct Root(Rc<Cell<f64>>, ValueLog, Rc<Cell<f64>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.clone();
            let events = self.1.clone();
            number_box("live", value.get())
                .range(0., self.2.get())
                .accepts_expression(true)
                .spin_placement(NumberBoxSpinPlacement::Compact)
                .on_value_changed(move |old, new, w, _| {
                    events.borrow_mut().push((old, new));
                    value.set(new);
                    w.refresh()
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let value = Rc::new(Cell::new(f64::NAN));
    let events = Rc::new(RefCell::new(vec![]));
    let max = Rc::new(Cell::new(100.));
    let (_, cx) = app.add_window_view(|_, _| Root(value.clone(), events.clone(), max.clone()));
    let input = cx.update(|w, cx| {
        let entity = NumberBox::input_state("live", cx).unwrap();
        w.activate_window();
        w.focus(&entity.read(cx).focus_handle(cx), cx);
        entity
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("1 2 enter");
    assert_eq!(value.get(), 12.);
    cx.simulate_keystrokes("ctrl-a backspace enter");
    assert!(value.get().is_nan());
    cx.update(|w, _| {
        value.set(42.);
        w.refresh()
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "42"));
    cx.simulate_keystrokes("pageup");
    assert_eq!(value.get(), 52.);
    cx.update(|w, _| {
        max.set(25.);
        w.refresh()
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "25"));
    let e = events.borrow();
    assert_eq!(e.len(), 5, "value transitions {e:?}");
    assert!(e[0].0.is_nan() && e[0].1 == 12.);
    assert!(e[1].0 == 12. && e[1].1.is_nan());
    assert!(e[2].0.is_nan() && e[2].1 == 42.);
    assert_eq!(&e[3..], &[(42., 52.), (52., 25.)]);
    assert_eq!(value.get(), 25.);
}

#[test]
fn changing_format_and_external_values_does_not_request_a_user_edit() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, Window};
    use std::{cell::Cell, rc::Rc};
    struct Root(Rc<Cell<(f64, usize)>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (v, p) = self.0.get();
            number_box("rgb", v)
                .precision(p)
                .on_change(|_, _, _| panic!("programmatic change echoed to host"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let prop = Rc::new(Cell::new((31., 0)));
    let (_, cx) = app.add_window_view(|_, _| Root(prop.clone()));
    for (v, p, expected) in [(65., 0, "65"), (65., 2, "65.00")] {
        cx.update(|w, _| {
            prop.set((v, p));
            w.refresh()
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(
                NumberBox::input_state("rgb", cx).unwrap().read(cx).text(),
                expected
            )
        });
    }
}

#[test]
fn custom_format_draft_commit_and_wrap_keep_value_and_text_in_sync() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, Focusable, IntoElement, ParentElement, Render, TestAppContext, TextAlign, Window,
        div,
    };
    use std::{cell::Cell, rc::Rc};
    struct Kilos;
    impl NumberFormatter for Kilos {
        fn format(&self, v: f64) -> String {
            format!("{v:.0}kg")
        }
        fn parse(&self, s: &str) -> Option<f64> {
            s.strip_suffix("kg").unwrap_or(s).parse().ok()
        }
    }
    struct View(Rc<Cell<f64>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let weight = self.0.clone();
            number_box("mass", weight.get())
                .range(1., 3.)
                .wrap_enabled(true)
                .number_formatter(Kilos)
                .text("3kg")
                .header_element(div().child("Mass"))
                .placeholder("kg")
                .input_scope(InputScope::Number)
                .selection_flyout(TextCommandBarFlyout::default())
                .selection_highlight_color(gpui::red())
                .text_alignment(TextAlign::Right)
                .text_reading_order(TextReadingOrder::DetectFromContent)
                .on_change(move |v, w, _| {
                    weight.set(v);
                    w.refresh()
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let weight = Rc::new(Cell::new(3.));
    let (_, cx) = app.add_window_view(|_, _| View(weight.clone()));
    let edit = cx.update(|w, cx| {
        let entity = NumberBox::input_state("mass", cx).unwrap();
        w.activate_window();
        w.focus(&entity.read(cx).focus_handle(cx), cx);
        entity
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(edit.read(cx).text(), "3kg");
        assert_eq!(edit.read(cx).input_scope(), InputScope::Number);
    });
    cx.simulate_keystrokes("up");
    assert_eq!(weight.get(), 1.);
    cx.update(|_, cx| assert_eq!(edit.read(cx).text(), "1kg"));
    cx.simulate_keystrokes("ctrl-a 2 enter");
    assert_eq!(weight.get(), 2.);
    cx.update(|_, cx| assert_eq!(edit.read(cx).text(), "2kg"));
}
