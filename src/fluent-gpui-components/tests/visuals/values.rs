use fluent_gpui_components::*;
use gpui::hsla;
#[test]
fn alpha_first_hex_and_constrained_hsv_round_trip() {
    let red = hsla(0., 1., 0.5, 128. / 255.);
    assert_eq!(format_color_hex(red, true), "#80FF0000");
    assert_eq!(format_color_hex(red, false), "#FF0000");
    let parsed = parse_color_hex("#80ff0000", true).unwrap();
    assert_eq!(format_color_hex(parsed, true), "#80FF0000");
    for invalid in ["#FF00", "#GG0000", "🚀FF", "#11223344"] {
        assert!(parse_color_hex(invalid, false).is_none(), "{invalid}");
    }
    for hex in [
        "#FF0000", "#00FF00", "#0000FF", "#808080", "#A020F0", "#FA0123", "#010101",
    ] {
        let color = parse_color_hex(hex, false).unwrap();
        assert_eq!(format_color_hex(HsvColor::from(color).into(), false), hex);
    }
    let green = ColorPicker::new("cp", red)
        .min_hue(120)
        .max_hue(120)
        .constrained_color(red);
    assert_eq!(format_color_hex(green, true), "#8000FF00");
    assert_eq!(
        format_color_hex(
            ColorPicker::new("p", red)
                .max_value(50)
                .constrained_color(red),
            false
        ),
        "#800000"
    );
}

#[test]
fn badge_precedence_ring_defaults_and_tristate() {
    assert_eq!(info_badge().value(0).display_mode(), BadgeMode::Number);
    assert_eq!(
        info_badge().value(2).icon("Mail").display_mode(),
        BadgeMode::Number
    );
    assert_eq!(
        info_badge().icon("Mail").value(-1).display_mode(),
        BadgeMode::Icon
    );
    assert_eq!(info_badge().value(-1).display_mode(), BadgeMode::Dot);
    assert!(info_badge().try_value(-2).is_err());
    assert_eq!(progress_ring().percentage(50.).fraction(), 0.5);
    assert_eq!(progress_ring().min(2.).max(6.).value(5.).fraction(), 0.75);
    assert_eq!(progress_ring().value(0.5).fraction(), 0.5);
    assert_eq!(progress_ring().range(0., 1.).value(0.5).fraction(), 0.5);
    assert_eq!(CheckState::Checked.next(true), CheckState::Indeterminate);
    assert_eq!(CheckState::Indeterminate.next(true), CheckState::Unchecked);
}

#[test]
fn reversed_slider_maps_both_keyboard_and_pointer_direction() {
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
    use std::{cell::Cell, rc::Rc};
    struct Root(Rc<Cell<f32>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let v = self.0.clone();
            slider("slide")
                .value(v.get())
                .width(200.)
                .show_value(false)
                .direction_reversed(true)
                .thumb_tool_tip_enabled(true)
                .thumb_tool_tip_value_converter(|v| format!("Level {v:.1}"))
                .on_change(move |n, w, _| {
                    v.set(n);
                    w.refresh();
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let state = Rc::new(Cell::new(50.));
    let (_, cx) = app.add_window_view(|_, _| Root(state.clone()));
    cx.simulate_click(point(px(20.), px(14.)), Modifiers::default());
    let after = state.get();
    assert!(after > 85., "{after}");
    cx.simulate_keystrokes("right");
    assert_eq!(state.get(), after - 1.);
    cx.simulate_keystrokes("home");
    assert_eq!(state.get(), 0.);
}

#[test]
fn progress_error_takes_precedence_without_forgetting_pause() {
    let bar = progress_bar(0.5).show_error(true).show_paused(true);
    assert_eq!(bar.status(), ProgressState::Error);
    assert_eq!(bar.show_error(false).status(), ProgressState::Paused);
}

#[test]
fn color_picker_hex_edit_preserves_fractional_hue_and_alpha_exactly_once() {
    use gpui::{
        ClipboardItem, Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px,
    };
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    struct Root(bool, Rc<Cell<gpui::Hsla>>, Rc<RefCell<Vec<String>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let color = self.1.clone();
            let log = self.2.clone();
            color_picker("picker", color.get())
                .alpha_enabled(self.0)
                .more_button_visible(false)
                .color_spectrum_visible(false)
                .color_preview_visible(false)
                .color_slider_visible(false)
                .alpha_slider_visible(false)
                .color_channel_text_input_visible(false)
                .alpha_text_input_visible(false)
                .hex_input_visible(true)
                .on_color_changed(move |_, next, w, _| {
                    log.borrow_mut().push(format_color_hex(next, true));
                    color.set(next);
                    w.refresh()
                })
        }
    }
    for (alpha, text, expected) in [
        (true, "#81FF0001", "#81FF0001"),
        (false, "#FF0001", "#80FF0001"),
    ] {
        let mut app = TestAppContext::single();
        app.update(init);
        let color = Rc::new(Cell::new(parse_color_hex("#80223344", true).unwrap()));
        let log = Rc::new(RefCell::new(vec![]));
        let (_, cx) = app.add_window_view(|_, _| Root(alpha, color.clone(), log.clone()));
        cx.update(|w, cx| {
            w.activate_window();
            cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
        });
        cx.simulate_click(point(px(30.), px(54.)), Modifiers::default());
        cx.simulate_keystrokes("ctrl-a ctrl-v enter");
        assert_eq!(*log.borrow(), [expected]);
        assert_eq!(format_color_hex(color.get(), true), expected);
    }
}

#[test]
fn range_slider_coerces_both_thumbs_before_keyboard_clamping() {
    use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext, Window, div};
    struct View(f32, f32);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(
                slider("bounds")
                    .range(self.0, self.1)
                    .range_values(-30., -20.)
                    .on_range(|a, b, _, _| assert!(a.is_finite() && b.is_finite() && a <= b)),
            )
        }
    }
    for (a, b) in [(10., 0.), (0., 10.), (f32::NAN, 10.)] {
        let mut app = TestAppContext::single();
        app.update(init);
        let (_, cx) = app.add_window_view(|_, _| View(a, b));
        cx.update(|w, cx| w.focus_next(cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("right end left home");
    }
}

#[test]
fn accepted_slider_values_include_old_new_and_coercion_but_no_duplicate_at_bounds() {
    use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext, Window, div};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    type Changes = Rc<RefCell<Vec<(f32, f32)>>>;
    struct View(Rc<Cell<f32>>, Changes);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.clone();
            let log = self.1.clone();
            div().child(
                slider("level")
                    .min(10.)
                    .max(30.)
                    .value(value.get())
                    .small_change(2.)
                    .large_change(10.)
                    .on_change(move |v, w, _| {
                        value.set(v);
                        w.refresh()
                    })
                    .on_value_changed(move |old, new, _, _| log.borrow_mut().push((old, new))),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let values = Rc::new(Cell::new(12.));
    let log = Changes::default();
    let (_, cx) = app.add_window_view(|_, _| View(values.clone(), log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("right end right");
    values.set(-2.);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(*log.borrow(), [(12., 14.), (14., 30.), (30., 10.)]);
}

#[test]
fn picker_clamps_both_hsv_edges_and_retains_alpha_across_spectrum_modes() {
    use gpui::{Context, IntoElement, Render, TestAppContext, Window};
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let picker = color_picker("spectrum", gpui::blue())
                .previous_color(gpui::red())
                .min_saturation(35)
                .max_saturation(70)
                .min_value(45)
                .color_spectrum_shape(ColorSpectrumShape::Ring)
                .color_spectrum_components(ColorSpectrumComponents::SaturationValue);
            for (s, v, expected_s, expected_v) in [(0., 10., 35., 45.), (100., 85., 70., 85.)] {
                let result = HsvColor::from(
                    picker.constrained_color(
                        HsvColor {
                            h: 62.,
                            s,
                            v,
                            a: 0.35,
                        }
                        .into(),
                    ),
                );
                assert!(
                    (result.s - expected_s).abs() < 0.01 && (result.v - expected_v).abs() < 0.01
                );
                assert_eq!(result.a, 0.35);
            }
            picker
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
}

#[test]
fn standalone_color_spectrum_rejects_outside_samples_and_sanitizes_invalid_channel_limits() {
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
    use std::{cell::RefCell, rc::Rc};
    struct View(Rc<RefCell<Vec<gpui::Hsla>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hits = self.0.clone();
            let wheel = color_spectrum("color-wheel", hsla(0., 1., 0.5, 0.4))
                .shape(ColorSpectrumShape::Ring)
                .components(ColorSpectrumComponents::HueSaturation)
                .hsv_range([f32::NAN, 0., 0.], [359., 100., f32::NAN])
                .on_change(move |value, _, _| hits.borrow_mut().push(value));
            assert!(wheel.color_at(0., 0.).is_none());
            assert!(wheel.color_at(f32::NAN, 0.4).is_none());
            let center = wheel.color_at(0.5, 0.5).unwrap();
            assert_eq!(center.a, 0.4);
            wheel
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let hits = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| View(hits.clone()));
    cx.simulate_click(point(px(2.), px(2.)), Modifiers::default());
    assert!(hits.borrow().is_empty());
    cx.simulate_click(point(px(132.), px(132.)), Modifiers::default());
    assert_eq!(hits.borrow().len(), 1);
    assert_eq!(hits.borrow()[0].a, 0.4);
}
