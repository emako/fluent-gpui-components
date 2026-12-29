use fluent_gpui_components::*;
use gpui::{
    Bounds, Context, IntoElement, Modifiers, ParentElement, Pixels, Render, Styled, TestAppContext,
    Window, div, point, px,
};
use std::{cell::Cell, rc::Rc};

fn mark(name: &'static str) -> impl IntoElement {
    div()
        .relative()
        .size_full()
        .child(anchor_bounds_tracker(anim_key(&name.into())))
}
fn rect(name: &'static str, cx: &gpui::App) -> Bounds<Pixels> {
    FluentAnimator::anchor_bounds(anim_key(&name.into()), cx)
        .unwrap_or_else(|| panic!("missing {name}"))
}
fn close(actual: Pixels, expected: f32) {
    assert!(
        (f32::from(actual) - expected).abs() < 1.1,
        "{actual:?} vs {expected}"
    );
}

#[test]
fn toolkit_panels_measure_edges_and_fill_uniform_slots() {
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            dock_panel()
                .w(px(320.))
                .h(px(180.))
                .spacing(4.)
                .dock(Dock::Top, div().h(px(32.)).w_full())
                .dock_sized(Dock::Left, 72., mark("left"))
                .child(
                    uniform_grid()
                        .columns(2)
                        .spacing(4.)
                        .child(mark("first"))
                        .child(mark("second"))
                        .span(1, 2, mark("last")),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
    cx.update(|_, cx| {
        close(rect("left", cx).top(), 36.);
        close(rect("first", cx).left(), 76.);
        close(rect("first", cx).size.width, 120.);
        close(rect("second", cx).left(), 200.);
        close(rect("last", cx).top(), 110.);
        close(rect("last", cx).size.width, 244.);
    });
}

#[test]
fn toolkit_splitter_drag_leaves_grip_then_keyboard_resizes() {
    use gpui::MouseButton;
    struct View(Rc<Cell<f32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.clone();
            let first = value.get();
            grid()
                .w(px(312.))
                .h(px(100.))
                .columns([first, 12., 300. - first])
                .cell(
                    0,
                    1,
                    grid_splitter("resize", first, 300. - first)
                        .keyboard_increment(1.)
                        .after_limits(80., 260.)
                        .on_resize(move |a, b, w, _| {
                            assert_eq!(a + b, 300.);
                            value.set(a);
                            w.refresh();
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let value = Rc::new(Cell::new(100.));
    let (_, cx) = app.add_window_view(|_, _| View(value.clone()));
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    let p = |x| point(px(x), px(40.));
    let mods = Modifiers::default();
    cx.simulate_mouse_down(p(106.), MouseButton::Left, mods);
    cx.simulate_mouse_move(p(271.), MouseButton::Left, mods);
    assert_eq!(value.get(), 220.);
    cx.simulate_mouse_move(p(181.), MouseButton::Left, mods);
    cx.simulate_mouse_up(p(181.), MouseButton::Left, mods);
    assert_eq!(value.get(), 175.);
    cx.simulate_keystrokes("left shift-right");
    assert_eq!(value.get(), 184.);
}

#[test]
fn toolkit_token_editor_commits_suggestions_paste_and_removal() {
    use gpui::{AppContext, ClipboardItem, Entity, Focusable, SharedString};
    use std::cell::RefCell;
    struct View(Entity<TextInputState>, Rc<RefCell<Vec<SharedString>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let values = self.1.clone();
            div().w(px(410.)).child(
                tokenizing_text_box("tags", self.0.clone())
                    .delimiters(",;")
                    .tokens(self.1.borrow().clone())
                    .suggestions(["Rust", "GPUI"])
                    .on_change(move |items, w, _| {
                        *values.borrow_mut() = items;
                        w.refresh()
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let values = Rc::new(RefCell::new(vec![]));
    let input = app.new(|cx| TextInputState::new("", cx));
    let (_, cx) = app.add_window_view(|_, _| View(input.clone(), values.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        w.focus(&input.read(cx).focus_handle(cx), cx);
        cx.write_to_clipboard(ClipboardItem::new_string("GPUI,设计;draft".into()));
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("r down enter");
    assert_eq!(*values.borrow(), ["Rust"].map(SharedString::from));
    cx.simulate_keystrokes("ctrl-v");
    assert_eq!(
        *values.borrow(),
        ["Rust", "GPUI", "设计"].map(SharedString::from)
    );
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "draft"));
    cx.simulate_keystrokes("enter backspace");
    assert_eq!(values.borrow().len(), 3);
    cx.simulate_click(point(px(57.), px(18.)), Modifiers::default());
    assert_eq!(*values.borrow(), ["GPUI", "设计"].map(SharedString::from));
    cx.update(|w, cx| assert!(input.read(cx).focus_handle(cx).is_focused(w)));
}

#[test]
fn toolkit_content_sizer_changes_height_only_and_stops_on_release() {
    use gpui::MouseButton;
    struct View(Rc<Cell<f32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.clone();
            div()
                .flex()
                .flex_col()
                .w(px(200.))
                .child(div().h(px(value.get())))
                .child(
                    content_sizer("height", value.get())
                        .axis(ResizeAxis::Height)
                        .limits(60., 180.)
                        .increment(5.)
                        .on_resize(move |v, w, _| {
                            value.set(v);
                            w.refresh()
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let value = Rc::new(Cell::new(80.));
    let (_, cx) = app.add_window_view(|_, _| View(value.clone()));
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    let mods = Modifiers::default();
    let end = point(px(290.), px(134.));
    cx.simulate_mouse_down(point(px(130.), px(86.)), MouseButton::Left, mods);
    cx.simulate_mouse_move(end, MouseButton::Left, mods);
    cx.simulate_mouse_up(end, MouseButton::Left, mods);
    cx.simulate_mouse_move(point(px(20.), px(40.)), None, mods);
    // 48 DIP cumulative displacement truncates to nine 5-DIP increments.
    assert_eq!(value.get(), 125.);
    cx.simulate_keystrokes("left up");
    assert_eq!(value.get(), 120.);
}

#[test]
fn grid_allocates_auto_pixel_and_capped_stars_with_spans_and_real_pointer_bounds() {
    struct View(Rc<Cell<usize>>, Rc<Cell<f32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hit = self.0.clone();
            grid()
                .w(px(self.1.get()))
                .h(px(180.))
                .column_spacing(10.)
                .row_spacing(8.)
                .columns([
                    GridTrack::pixels(40.),
                    GridTrack::auto(),
                    GridTrack::star(1.).min(45.),
                    GridTrack::star(2.).max(100.),
                ])
                .rows([GridLength::Pixel(42.), GridLength::Star(1.)])
                .cell(0, 0, mark("px"))
                .cell(0, 1, div().w(px(72.)).h(px(30.)))
                .cell(0, 2, mark("grow"))
                .cell(0, 3, mark("capped"))
                .cell_span(
                    1,
                    1,
                    1,
                    3,
                    div()
                        .size_full()
                        .relative()
                        .child(
                            button("action", "Select")
                                .full_width(true)
                                .height(130.)
                                .on_click(move |_, _| hit.set(hit.get() + 1)),
                        )
                        .child(anchor_bounds_tracker(anim_key(&"span".into()))),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let hit = Rc::new(Cell::new(0));
    let width = Rc::new(Cell::new(360.));
    let (_, cx) = app.add_window_view(|_, _| View(hit.clone(), width.clone()));
    cx.run_until_parked();
    cx.update(|_, cx| {
        close(rect("px", cx).size.width, 40.);
        close(rect("grow", cx).left(), 132.);
        close(rect("grow", cx).size.width, 118.);
        close(rect("capped", cx).size.width, 100.);
        close(rect("span", cx).left(), 50.);
        close(rect("span", cx).top(), 50.);
        close(rect("span", cx).size.width, 310.);
        close(rect("span", cx).size.height, 130.);
    });
    cx.simulate_click(point(px(337.), px(120.)), Modifiers::default());
    assert_eq!(hit.get(), 1);
    width.set(250.);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        close(rect("grow", cx).size.width, 45.);
        close(rect("capped", cx).size.width, 63.);
        close(rect("span", cx).size.width, 200.);
    });
    cx.simulate_click(point(px(337.), px(120.)), Modifiers::default());
    assert_eq!(hit.get(), 1);
}

#[test]
fn relative_panel_orders_dependencies_per_axis_and_reports_missing_keys_and_cycles() {
    let cycle = relative_panel()
        .item(RelativeItem::new("a", div()).right_of("b"))
        .item(RelativeItem::new("b", div()).right_of("a"));
    assert!(matches!(
        cycle.validate(),
        Err(RelativeLayoutError::Cycle(_))
    ));
    let missing = relative_panel().item(RelativeItem::new("a", div()).below("other"));
    assert_eq!(
        missing.validate(),
        Err(RelativeLayoutError::Unknown("other".into()))
    );
    let duplicate = relative_panel()
        .item(RelativeItem::new("a", div()))
        .item(RelativeItem::new("a", div()));
    assert_eq!(
        duplicate.validate(),
        Err(RelativeLayoutError::Duplicate("a".into()))
    );
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let panel = relative_panel()
                .w(px(360.))
                .h(px(200.))
                .spacing(10.)
                .item(
                    RelativeItem::new("caption", mark("cap"))
                        .size(80., 32.)
                        .align_left_with("field")
                        .below("field"),
                )
                .item(
                    RelativeItem::new("field", mark("field"))
                        .size(50., 32.)
                        .right_of("label")
                        .align_right_with_panel(),
                )
                .item(
                    RelativeItem::new("label", mark("label"))
                        .size(100., 32.)
                        .align_top_with("field"),
                );
            assert!(panel.validate().is_ok());
            panel
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
    cx.update(|_, cx| {
        close(rect("field", cx).left(), 110.);
        close(rect("field", cx).size.width, 250.);
        close(rect("cap", cx).left(), 110.);
        close(rect("cap", cx).top(), 42.);
        close(rect("label", cx).left(), 0.);
    });
}

#[test]
fn viewbox_alignment_and_stretch_affect_layout_and_hit_testing_locally() {
    let fit = ViewboxLayout::fit((120., 40.), (300., 160.), ImageStretch::Uniform);
    assert_eq!((fit.width, fit.height, fit.x, fit.y), (300., 100., 0., 30.));
    let crop = ViewboxLayout::fit((120., 40.), (300., 160.), ImageStretch::UniformToFill);
    assert_eq!(
        (crop.width, crop.height, crop.x, crop.y),
        (480., 160., -90., 0.)
    );
    assert_eq!(
        ViewboxLayout::fit((0., 40.), (300., 160.), ImageStretch::Fill).width,
        0.
    );
    struct View(Rc<Cell<u32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hit = self.0.clone();
            viewbox(120., 40., move |bounds| {
                button("fit", "Save")
                    .width(bounds.width)
                    .height(bounds.height)
                    .on_click(move |_, _| hit.set(hit.get() + 1))
            })
            .w(px(300.))
            .h(px(160.))
            .stretch(ImageStretch::Uniform)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let count = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(count.clone()));
    for y in [10., 75., 148.] {
        cx.simulate_click(point(px(245.), px(y)), Modifiers::default())
    }
    assert_eq!(count.get(), 1);
}

#[test]
fn stack_wrap_border_and_absolute_canvas_use_real_item_sizes_and_z_order() {
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            stack_panel()
                .spacing(12.)
                .w(px(240.))
                .child(
                    wrap_panel()
                        .item_width(82.)
                        .item_height(40.)
                        .spacing(8.)
                        .w(px(190.))
                        .child(mark("a"))
                        .child(mark("b"))
                        .child(mark("c")),
                )
                .child(
                    canvas_panel().w(px(200.)).h(px(90.)).at(
                        42.,
                        10.,
                        border(mark("d"))
                            .w(px(60.))
                            .h(px(32.))
                            .padding(4.)
                            .border_thickness(1.)
                            .corner_radius(6.),
                    ),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
    cx.update(|_, cx| {
        close(rect("a", cx).size.width, 82.);
        close(rect("b", cx).left(), 90.);
        close(rect("c", cx).top(), 48.);
        close(rect("d", cx).left(), 47.);
        close(rect("d", cx).top(), 115.);
        close(rect("d", cx).size.width, 50.);
    });
}

#[test]
fn overlapping_canvas_buttons_only_activate_the_top_layer_even_when_it_is_added_first() {
    struct View(Rc<Cell<u32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let top = self.0.clone();
            let bottom = self.0.clone();
            canvas_panel()
                .w(px(280.))
                .h(px(110.))
                .at_z(
                    40.,
                    16.,
                    3,
                    button("above", "Above")
                        .width(120.)
                        .height(42.)
                        .on_click(move |_, _| top.set(top.get() + 1)),
                )
                .at_z(
                    0.,
                    0.,
                    1,
                    button("below", "Below")
                        .width(120.)
                        .height(42.)
                        .on_click(move |_, _| bottom.set(bottom.get() + 10)),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let hit = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(hit.clone()));
    cx.simulate_click(point(px(64.), px(32.)), Modifiers::default());
    assert_eq!(hit.get(), 1);
    cx.simulate_click(point(px(15.), px(15.)), Modifiers::default());
    assert_eq!(hit.get(), 11);
}
