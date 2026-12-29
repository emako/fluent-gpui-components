use fluent_gpui_components::*;
use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, Modifiers, MouseButton, ParentElement,
    Render, Styled, TestAppContext, Window, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn attached_splitter_resolves_star_tracks_and_has_independent_increments() {
    struct View(Rc<Cell<f32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.clone();
            grid()
                .w(px(312.))
                .h(px(100.))
                .columns([
                    GridTrack::pixels(value.get()).min(80.),
                    GridTrack::auto(),
                    GridTrack::star(1.).min(160.),
                ])
                .column_splitter(
                    1,
                    GridSplitter::new("between")
                        .drag_increment(5.)
                        .on_resize(move |a, b, w, _| {
                            assert!((a + b - 300.).abs() < 0.01);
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
    let m = Modifiers::default();
    let p = |x| point(px(x), px(30.));
    cx.simulate_mouse_down(p(106.), MouseButton::Left, m);
    cx.simulate_mouse_move(p(120.), MouseButton::Left, m);
    assert_eq!(value.get(), 110.);
    cx.simulate_mouse_move(p(240.), MouseButton::Left, m);
    cx.simulate_mouse_up(p(240.), MouseButton::Left, m);
    assert_eq!(value.get(), 140.);
    cx.simulate_keystrokes("left");
    assert_eq!(value.get(), 132.);
}

#[test]
fn token_editor_handles_atomic_choices_mid_list_editing_and_cancellation() {
    struct View(Entity<TextInputState>, TokenizingTextBoxHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(580.)).child(
                tokenizing_text_box("tokens", self.0.clone())
                    .handle(self.1.clone())
                    .token_delimiter(",")
                    .maximum_tokens(5)
                    .on_token_adding(|item, _, _| item.text.as_ref() != "stop")
                    .on_token_removing(|item, _, _| item.text.as_ref() != "pinned")
                    .suggestions(["Doe, Jane"]),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = TokenizingTextBoxHandle::new(["pinned", "last"]);
    let text = app.new(|cx| TextInputState::new("", cx));
    let (_, cx) = app.add_window_view(|_, _| View(text.clone(), h.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        w.focus(&text.read(cx).focus_handle(cx), cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("left d down enter");
    assert_eq!(
        h.tokens(),
        ["pinned", "Doe, Jane", "last"].map(gpui::SharedString::from)
    );
    cx.simulate_keystrokes("shift-left");
    assert_eq!(h.selected_token_text(","), "Doe, Jane");
    cx.simulate_keystrokes("delete home delete");
    assert_eq!(h.tokens(), ["pinned", "last"].map(gpui::SharedString::from));
    cx.simulate_keystrokes("end s t o p enter");
    assert_eq!(h.tokens().len(), 2);
    cx.update(|_, cx| assert_eq!(text.read(cx).text(), "stop"));
}

#[test]
fn document_round_trip_preserves_ids_and_rejects_overlapping_tokens() {
    let mut app = TestAppContext::single();
    app.update(init);
    let mut d = RichSuggestDocument::default();
    d.push_text("读者 😀 ");
    let id = d.push_token(RichSuggestion::new('@', "34", "Alex"));
    d.push_text(" ");
    d.push_token(RichSuggestion::new('#', "21", "Rust"));
    let input = app.new(|cx| TextInputState::new("before", cx));
    input.update(&mut app, |s, cx| {
        s.load_suggest_document(d.clone(), cx).unwrap();
        assert_eq!(
            s.suggest_token_from_range(d.tokens[0].range.clone())
                .unwrap()
                .token_id,
            id
        );
        let mut bad = d.clone();
        bad.tokens[1].range.start = bad.tokens[0].range.start;
        assert_eq!(
            s.load_suggest_document(bad, cx),
            Err(RichSuggestLoadError::InvalidRange(1))
        );
        assert_eq!(s.suggest_document(), d);
        assert!(!s.can_undo());
    });
}

fn source() -> CropSource {
    let img = image::RgbaImage::from_fn(240, 240, |x, y| image::Rgba([x as u8, y as u8, 255, 255]));
    let mut encoded = std::io::Cursor::new(Vec::new());
    img.write_to(&mut encoded, image::ImageFormat::Png).unwrap();
    CropSource::load(FluentImageSource::from_bytes(
        "test.png",
        encoded.into_inner(),
    ))
    .unwrap()
}
#[test]
fn cropper_hit_targets_resize_then_pan_and_export_original_pixels() {
    struct View(Rc<RefCell<CropState>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let state = self.0.clone();
            self.0
                .borrow()
                .view("crop")
                .size(300., 300.)
                .padding(40.)
                .on_change(move |r, w, _| {
                    state.borrow_mut().try_set_cropped_region(r).unwrap();
                    w.refresh()
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    app.update(|cx| FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx));
    let state = Rc::new(RefCell::new(CropState::new(source()).unwrap()));
    let (_, cx) = app.add_window_view(|_, _| View(state.clone()));
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    let m = Modifiers::default();
    for (from, to) in [((259., 259.), (205., 205.)), ((150., 150.), (128., 128.))] {
        let dest = point(px(to.0), px(to.1));
        cx.simulate_mouse_down(point(px(from.0), px(from.1)), MouseButton::Left, m);
        cx.simulate_mouse_move(dest, MouseButton::Left, m);
        cx.simulate_mouse_up(dest, MouseButton::Left, m);
        cx.run_until_parked();
    }
    let mut model = state.borrow_mut();
    let r = model.cropped_region();
    assert!(
        (r.width - 181.).abs() < 2. && r.x > 10. && r.y > 10.,
        "{r:?}"
    );
    assert_eq!(
        model.try_set_cropped_region(CropRegion { x: -1., ..r }),
        Err(CropError::OutsideSource)
    );
    assert_eq!(model.cropped_region(), r);
    let png = image::load_from_memory(&model.encode(CropFileFormat::Png, false).unwrap())
        .unwrap()
        .into_rgba8();
    assert_eq!(
        png[(0, 0)].0,
        [r.x.round() as u8, r.y.round() as u8, 255, 255]
    );
    model
        .set_constraints(CropConstraints {
            shape: CropShape::Circle,
            ..Default::default()
        })
        .unwrap();
    model.reset();
    for format in [
        CropFileFormat::Jpeg,
        CropFileFormat::Gif,
        CropFileFormat::Bmp,
        CropFileFormat::Tiff,
    ] {
        let pixels = image::load_from_memory(&model.encode(format, true).unwrap()).unwrap();
        assert_eq!(pixels.width(), 240);
    }
}

#[test]
fn captioned_tree_keeps_rows_and_clicks_in_the_same_viewport() {
    struct View(Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let selected = self.0.clone();
            let tree = tree_view(
                "files",
                (0..24).map(|n| TreeNode::new(n.to_string())).collect(),
            )
            .on_select(move |p, _, _| selected.set(p[0]));
            headered_tree_view("Files", tree)
                .header_height(42.)
                .footer("End")
                .viewport_height(180.)
                .w(px(300.))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let selected = Rc::new(Cell::new(99));
    let (_, cx) = app.add_window_view(|_, _| View(selected.clone()));
    cx.run_until_parked();
    cx.simulate_click(point(px(80.), px(30.)), Modifiers::default());
    assert_eq!(selected.get(), 99);
    cx.simulate_click(point(px(80.), px(54.)), Modifiers::default());
    assert_eq!(selected.get(), 0);
    cx.simulate_keystrokes("end");
    assert_eq!(selected.get(), 23);
}
#[test]
fn transformed_content_only_fires_inside_the_rotated_shape() {
    struct View(Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hit = self.0.clone();
            layout_transform_control(100., 100., |_| div())
                .rotate(45.)
                .on_pointer_down(move |p, _, _| {
                    assert!((p.x - px(50.)).abs() < px(2.) && (p.y - px(50.)).abs() < px(2.));
                    hit.set(true);
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let hit = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| View(hit.clone()));
    cx.run_until_parked();
    cx.simulate_click(point(px(5.), px(5.)), Modifiers::default());
    assert!(!hit.get());
    cx.simulate_click(point(px(71.), px(71.)), Modifiers::default());
    assert!(hit.get());
}
#[test]
fn metadata_accessible_separator_and_first_matching_case() {
    let meta = metadata_control(
        "m",
        [
            MetadataItem::new("A").accessible_label("Alpha"),
            MetadataItem::new("B"),
        ],
    )
    .separator(" | ")
    .accessible_separator(", then ");
    assert_eq!(meta.accessible_text(), "Alpha, then B");
    let cases = switch_presenter(42)
        .default_with(|_| div())
        .case(1, div)
        .case_when(|v| *v >= 40, |_| div())
        .case(42, div);
    assert_eq!(cases.current_case(), Some(SwitchCase::Match(1)));
}

#[test]
fn token_limit_notifies_once_even_when_owner_repeats_oversized_input() {
    struct View(
        Entity<TextInputState>,
        Rc<RefCell<Vec<usize>>>,
        Rc<Cell<usize>>,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let removals = self.1.clone();
            let changes = self.2.clone();
            tokenizing_text_box("maximum", self.0.clone())
                .tokens(["a", "b", "c", "d"])
                .maximum_tokens(2)
                .on_token_removed(move |event, _, _| removals.borrow_mut().push(event.index))
                .on_change(move |items, _, _| {
                    assert_eq!(items, ["a", "b"].map(gpui::SharedString::from));
                    changes.set(changes.get() + 1);
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let removals = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(Cell::new(0));
    let input = app.new(|cx| TextInputState::new("", cx));
    let (_, cx) = app.add_window_view(|_, _| View(input, removals.clone(), changes.clone()));
    for _ in 0..3 {
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(&*removals.borrow(), &[3, 2]);
    assert_eq!(changes.get(), 1);
}

#[test]
fn token_clipboard_includes_draft_and_reentrant_guards_cannot_erase_new_data() {
    struct View(Entity<TextInputState>, TokenizingTextBoxHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let handle = self.1.clone();
            tokenizing_text_box("guard", self.0.clone())
                .token_delimiter(",")
                .handle(self.1.clone())
                .on_token_adding(move |_, w, _| {
                    handle.set_tokens(["new"], w);
                    true
                })
                .on_token_removing(|item, _, _| item.index != 0)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let input = app.new(|cx| TextInputState::new("draft", cx));
    let handle = TokenizingTextBoxHandle::new(["a", "b"]);
    let (_, cx) = app.add_window_view(|_, _| View(input.clone(), handle.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        w.focus(&input.read(cx).focus_handle(cx), cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("a,b,draft")
        )
    });
    cx.simulate_keystrokes("ctrl-x");
    assert_eq!(handle.tokens().len(), 2);
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "draft"));
    cx.simulate_keystrokes("enter");
    assert_eq!(handle.tokens(), [gpui::SharedString::from("new")]);
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "draft"));
}

#[test]
fn mention_request_tracks_caret_and_imported_tokens_remain_atomic() {
    struct View(Entity<TextInputState>, Rc<RefCell<Vec<RichSuggestQuery>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let queries = self.1.clone();
            div().w(px(460.)).child(
                rich_suggest_box("mentions", self.0.clone())
                    .on_suggestion_requested(move |q, _, _| {
                        queries.borrow_mut().push(q);
                    })
                    .suggestions([RichSuggestion::new('@', "a", "Alex")]),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let input = app.new(|cx| TextInputState::new("", cx));
    let mut doc = RichSuggestDocument::default();
    doc.push_token(RichSuggestion::new('@', "b", "Bob"));
    doc.tokens[0].token_id = 99;
    doc.push_text(" @al");
    input.update(&mut app, |s, cx| {
        s.load_suggest_document(doc, cx).unwrap();
    });
    let queries = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| View(input.clone(), queries.clone()));
    cx.update(|w, cx| {
        w.activate_window();
        w.focus(&input.read(cx).focus_handle(cx), cx);
        w.refresh();
    });
    cx.run_until_parked();
    let q = queries.borrow().last().cloned().expect("active @al query");
    assert_eq!(q.text.as_ref(), "al");
    cx.update(|_, cx| assert!(q.is_current(input.read(cx))));
    cx.simulate_keystrokes("left");
    cx.update(|_, cx| assert!(!q.is_current(input.read(cx))));
    cx.simulate_keystrokes("end down enter");
    cx.run_until_parked();
    cx.update(|_, cx| {
        input.update(cx, |s, cx| {
            assert_eq!(s.suggest_tokens().len(), 2);
            assert_eq!(s.suggest_tokens()[0].token_id, 99);
            assert_ne!(s.suggest_tokens()[1].token_id, 99);
            assert!(s.suggest_token_rect(99).is_some());
            s.select(1, 1, cx);
            assert_eq!(s.selected_text(), "@Bob");
            s.clear_suggest_document(cx);
            assert!(s.suggest_tokens().is_empty() && s.text().is_empty());
            assert!(!s.can_undo());
            assert!(!s.can_redo());
            assert!(!q.is_current(s));
        })
    });
}

#[test]
fn changing_measurements_with_unchanged_item_count_reflows_wrap_layout() {
    struct View(ItemsRepeaterHandle, WrapLayout);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(256.)).child(
                items_repeater("flow", 10, |_| div().size_full())
                    .layout(self.1.clone())
                    .height(150.)
                    .handle(self.0.clone()),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ItemsRepeaterHandle::default();
    let width = Rc::new(Cell::new(100.));
    let read = width.clone();
    let layout = WrapLayout::new(move |_| (read.get(), 36.)).spacing(4.);
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), layout));
    cx.run_until_parked();
    // The viewport is published at the end of prepaint. Let the repeater
    // consume that width once before invalidating its cached measurements.
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(
        h.try_get_element(1).unwrap().bounds.origin,
        point(px(104.), px(0.))
    );
    width.set(150.);
    cx.update(|w, _| h.invalidate_layout(w));
    cx.run_until_parked();
    assert_eq!(
        h.try_get_element(1).unwrap().bounds.origin,
        point(px(0.), px(40.))
    );
}

#[test]
fn camera_switch_cycles_sources_and_snapshot_preserves_channels() {
    struct View(CameraPreviewHandle, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let switched = self.1.clone();
            div().w(px(240.)).child(
                camera_preview("switch", self.0.clone())
                    .height(140.)
                    .frame_sources(2, 1)
                    .on_switch_source(move |i, _, _| switched.set(i)),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = CameraPreviewHandle::default();
    let switched = Rc::new(Cell::new(1));
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), switched.clone()));
    let sink = cx.update(|w, _| {
        w.activate_window();
        handle.start(w)
    });
    assert!(sink.submit(1, 1, vec![3, 15, 64, 255]));
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    let png = handle.frame().unwrap().png().unwrap();
    assert_eq!(
        image::load_from_memory(&png).unwrap().into_rgba8().as_raw(),
        &[64, 15, 3, 255]
    );
    let center = point(px(212.), px(24.));
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(center, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(switched.get(), 0);
}

#[test]
fn explicit_uniform_grid_geometry_matches_auto_flow_with_overflow() {
    let layout = uniform_grid()
        .rows(2)
        .columns(3)
        .first_column(1)
        .cell_span(0, 1, 1, 2, div())
        .cell(4, 0, div())
        .children((0..4).map(|_| div()))
        .layout();
    assert_eq!((layout.rows, layout.columns), (2, 3));
    assert_eq!(
        layout.positions,
        [
            Some((0, 1)),
            None,
            Some((1, 0)),
            Some((1, 1)),
            Some((1, 2)),
            None
        ]
    );
}
