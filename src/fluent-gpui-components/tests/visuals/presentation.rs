use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Render, Styled, TestAppContext, Window, div, px};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn rtl_directional_icon_aliases_and_contact_preference() {
    assert_eq!(
        font_icon("Back")
            .mirror_rtl(true)
            .flow_direction(FlowDirection::Rtl)
            .resolved_glyph(),
        resolve_icon_glyph("Forward")
    );
    assert_eq!(
        font_icon("Back").mirror_rtl(true).resolved_glyph(),
        resolve_icon_glyph("Back")
    );
    let contact = PersonContact {
        display_name: "Rail Station".into(),
        large_image: Some("large.png".into()),
        small_image: Some("small.png".into()),
    };
    let person = person_picture("").contact(contact).prefer_small_image(true);
    assert_eq!(person.resolve_initials(), "RS");
    assert!(
        person
            .profile_image()
            .unwrap()
            .cache_key()
            .ends_with("small.png")
    );
}
#[test]
fn text_selection_is_safe_across_string_updates() {
    struct Root(Rc<Cell<bool>>, TextSelectionHandle);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            fluent_text(if self.0.get() { "中文" } else { "abcd" })
                .selectable("sample")
                .selection_handle(self.1.clone())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = TextSelectionHandle::default();
    let replace = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| Root(replace.clone(), h.clone()));
    cx.update(|w, _| h.select(1..3, w));
    cx.run_until_parked();
    assert_eq!(h.selected_text(), "bc");
    replace.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(h.selected_text(), "");
    cx.update(|w, _| h.select_all(w));
    cx.run_until_parked();
    assert_eq!(h.selected_text(), "中文");
}
#[test]
fn expander_event_order_is_stable_without_animation() {
    struct Root(Rc<Cell<bool>>, Rc<RefCell<Vec<bool>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let on = self.1.clone();
            let off = self.1.clone();
            expander("e", "Test")
                .header_element(fluent_text("Details"))
                .direction(ExpandDirection::Up)
                .expanded(self.0.get())
                .on_expanding(move |_, _| on.borrow_mut().push(true))
                .on_collapsed(move |_, _| off.borrow_mut().push(false))
                .child(div().h(px(30.)))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let open = Rc::new(Cell::new(false));
    let events = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(open.clone(), events.clone()));
    for value in [true, true, false, false] {
        open.set(value);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(*events.borrow(), [true, false]);
}

#[test]
fn text_trimming_changes_are_measured_only_after_layout() {
    use gpui::ParentElement;
    struct Root(TextSelectionHandle, Rc<Cell<f32>>, Rc<RefCell<Vec<bool>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.2.clone();
            div().w(px(self.1.get())).child(
                fluent_text("Long document title with an emoji 🚀")
                    .selection_handle(self.0.clone())
                    .text_trimming(TextTrimming::MiddleEllipsis)
                    .inline(0..4, TextFormat::default().bold())
                    .highlight(3..12, gpui::black())
                    .on_is_text_trimmed_changed("measured", move |v, _, _| {
                        log.borrow_mut().push(v)
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let width = Rc::new(Cell::new(80.));
    let handle = TextSelectionHandle::default();
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(handle.clone(), width.clone(), log.clone()));
    cx.run_until_parked();
    assert!(handle.is_text_trimmed());
    for new_width in [70., 800., 800.] {
        width.set(new_width);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert!(!handle.is_text_trimmed());
    assert_eq!(*log.borrow(), [true, false]);
    assert!(handle.baseline_offset().is_some());
}

#[test]
fn multiline_selection_drag_uses_the_painted_layout_and_preserves_unicode() {
    use gpui::{Modifiers, MouseButton, point};
    struct Root(TextSelectionHandle);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            fluent_text("AB\nCD🚀EF")
                .selectable("wrapped")
                .selection_handle(self.0.clone())
                .padding(4.)
                .line_height(24.)
                .inline(1..4, TextFormat::default().italic())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = TextSelectionHandle::default();
    let (_, cx) = app.add_window_view(|_, _| Root(handle.clone()));
    let start = handle.position_for_index(1).unwrap() + point(px(0.2), px(8.));
    let end = handle.position_for_index(9).unwrap() + point(px(0.2), px(8.));
    assert!(end.y > start.y);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(handle.selected_text(), "B\nCD🚀");
    assert_eq!((handle.selection_start(), handle.selection_end()), (1, 9));
    assert!(TextReadingOrder::DetectFromContent.is_rtl("123 שלום"));
    assert!(!TextReadingOrder::DetectFromContent.is_rtl("中文"));
}

#[test]
fn text_display_context_copy_uses_only_the_selection_and_returns_focus() {
    use gpui::Modifiers;
    struct View(TextSelectionHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            fluent_text("A中文B")
                .selectable("display")
                .selection_handle(self.0.clone())
                .selection_flyout(TextCommandBarFlyout::new([TextEditCommand::Copy]))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let handle = TextSelectionHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone()));
    cx.simulate_click(gpui::point(px(5.), px(10.)), Modifiers::default());
    let focus = cx.update(|w, cx| {
        handle.select(1..7, w);
        w.focused(cx).unwrap()
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("shift-f10 down enter");
    cx.update(|w, cx| {
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "中文");
        assert!(focus.is_focused(w));
    });
}

#[test]
fn character_spacing_reflows_only_the_adjusted_run_and_keeps_byte_positions() {
    use gpui::ParentElement;
    struct View([TextSelectionHandle; 3]);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(600.))
                .flex()
                .flex_col()
                .child(
                    fluent_text("ABCD")
                        .font_family("Test")
                        .size(20.)
                        .selection_handle(self.0[0].clone()),
                )
                .child(
                    fluent_text("ABCD")
                        .font_family("Test")
                        .size(20.)
                        .character_spacing(200)
                        .color_font_enabled(false)
                        .text_line_bounds(TextLineBounds::Tight)
                        .selection_handle(self.0[1].clone()),
                )
                .child(
                    fluent_text("ABCD")
                        .font_family("Test")
                        .size(20.)
                        .selection_handle(self.0[2].clone()),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FontStretch::Condensed.register("Example", "Example Narrow", cx);
        assert_eq!(
            FontStretch::Condensed
                .resolve("Example".into(), cx)
                .as_ref(),
            "Example Narrow"
        );
        assert_eq!(
            FontStretch::Expanded.resolve("Example".into(), cx).as_ref(),
            "Example"
        );
    });
    let h: [TextSelectionHandle; 3] = std::array::from_fn(|_| TextSelectionHandle::default());
    let (_, cx) = app.add_window_view(|_, _| View(h.clone()));
    let width = |i: usize| {
        f32::from(h[i].position_for_index(3).unwrap().x - h[i].position_for_index(0).unwrap().x)
    };
    assert_eq!(width(0), width(2));
    assert!(
        (width(1) - width(0) - 12.).abs() < 0.1,
        "shaped widths {} / {}",
        width(0),
        width(1)
    );
    cx.update(|w, _| h[1].select(1..3, w));
    cx.run_until_parked();
    assert_eq!(h[1].selected_text(), "BC");
    assert!(h[1].baseline_offset().unwrap() <= h[0].baseline_offset().unwrap());
}
#[test]
fn adjusted_multiline_geometry_preserves_unicode_and_clamps_visible_lines() {
    use gpui::ParentElement;
    struct View(TextSelectionHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(90.)).child(
                fluent_text("上海 上海 上海 上海 上海 上海 上海 🚀🚀")
                    .size(17.)
                    .max_lines(2)
                    .character_spacing(150)
                    .optical_margin_alignment(OpticalMarginAlignment::TrimSideBearings)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .selection_handle(self.0.clone()),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = TextSelectionHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone()));
    assert!(h.is_text_trimmed());
    cx.update(|w, _| h.select_all(w));
    cx.run_until_parked();
    assert_eq!(h.selected_text(), "上海 上海 上海 上海 上海 上海 上海 🚀🚀");
}

#[test]
fn font_stretch_finds_named_widths_on_same_side_and_respects_manual_overrides() {
    let app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        use FontStretch::*;
        Condensed.register("Example", "Example Narrow", cx);
        Expanded.register("Example", "Example Wide", cx);
        let resolve = |width: FontStretch, base: &str, cx: &gpui::App| {
            width.resolve(base.to_owned().into(), cx).to_string()
        };
        assert_eq!(resolve(SemiCondensed, "Example", cx), "Example Narrow");
        assert_eq!(resolve(UltraExpanded, "EXAMPLE", cx), "Example Wide");
        assert_eq!(resolve(UltraCondensed, "Example", cx), "Example Narrow");
        assert_eq!(resolve(Normal, "Example", cx), "Example");
        assert_eq!(resolve(Expanded, "Another", cx), "Another");
        SemiCondensed.register("Example", "Exact Face", cx);
        assert_eq!(resolve(SemiCondensed, "Example", cx), "Exact Face");
        assert_eq!(resolve(Condensed, "Example", cx), "Example Narrow");
    });
}

#[test]
fn styled_text_preserves_utf8_selection_geometry_and_opens_the_custom_menu() {
    use gpui::{FontStyle, FontWeight, Modifiers, MouseButton, ParentElement, TextAlign};
    type Ranges = Rc<RefCell<Vec<std::ops::Range<usize>>>>;
    struct View(TextSelectionHandle, Ranges, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let menu = self.2.clone();
            div()
                .w(px(150.))
                .flex()
                .flex_col()
                .child(
                    fluent_text("Hello 世界 and longer lines")
                        .size(16.)
                        .line_height(12.)
                        .font_style(FontStyle::Italic)
                        .font_stretch(FontStretch::Condensed)
                        .text_wrapping(true)
                        .text_alignment(TextAlign::Center)
                        .line_stacking_strategy(LineStackingStrategy::MaxHeight)
                        .text_scale_factor(1.5)
                        .underline(true)
                        .selectable("intro")
                        .selection_highlight_color(gpui::blue())
                        .selection_handle(self.0.clone())
                        .on_selection_changed(move |v, _, _| log.borrow_mut().push(v))
                        .on_context_menu_opening(move |_, _, _| menu.set(true)),
                )
                .child(
                    font_icon("A")
                        .font_family("Test")
                        .weight(FontWeight::BOLD)
                        .font_style(FontStyle::Italic)
                        .text_scale_factor(1.5),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = TextSelectionHandle::default();
    let log = Ranges::default();
    let menu = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), log.clone(), menu.clone()));
    assert_eq!(h.content_start(), 0);
    assert_eq!(h.content_end(), "Hello 世界 and longer lines".len());
    cx.update(|w, _| h.select(6..12, w));
    cx.run_until_parked();
    assert_eq!(h.selected_text(), "世界");
    assert_eq!(log.borrow().len(), 1);
    assert_eq!(log.borrow()[0], 6..12);
    let start = h.position_for_index(0).unwrap();
    let end = h.position_for_index(h.content_end()).unwrap();
    assert!(end.y - start.y >= px(24.));
    cx.simulate_mouse_down(
        start + gpui::point(px(1.), px(2.)),
        MouseButton::Right,
        Modifiers::default(),
    );
    assert!(menu.get());
}
#[test]
fn group_avatars_ignore_individual_profile_and_prefer_explicit_name_when_ungrouped() {
    let p = person_picture("User")
        .display_name("Ada Lovelace")
        .image("portrait.png");
    let individual = p.template_settings();
    assert_eq!(individual.actual_initials, "AL");
    assert!(
        individual
            .image_source
            .unwrap()
            .cache_key()
            .ends_with("portrait.png")
    );
    let group = p.is_group(true);
    assert!(group.template_settings().image_source.is_none());
    assert_eq!(group.accessible_name(), "Group");
}

#[test]
fn overflow_chains_keep_newlines_styles_and_absolute_document_positions() {
    let mut app = TestAppContext::single();
    app.update(init);
    let cx = app.add_empty_window();
    cx.update(|w, _| {
        let bold = TextFormat::default().bold();
        let block = rich_text_block()
            .run("第一行\n第二行", bold.clone())
            .line_break()
            .line_break()
            .run("Last", TextFormat::default().italic());
        let first = block.flow(300., 1, w).unwrap();
        assert!(first.has_overflow_content());
        assert_eq!(first.plain_text(), "第一行\n");
        assert_eq!(first.content_start(), 0);
        assert_eq!(first.content_end(), 10);
        let second = first.next_column(300., 1, w).unwrap().unwrap();
        assert_eq!(second.plain_text(), "第二行\n");
        assert_eq!(second.content_start(), first.content_end());
        assert_eq!(second.format_at(0), Some(&bold));
        let blank = second.next_column(300., 1, w).unwrap().unwrap();
        assert_eq!(blank.plain_text(), "\n");
        let last = blank.next_column(300., 1, w).unwrap().unwrap();
        assert_eq!(last.plain_text(), "Last");
        assert!(!last.has_overflow_content());
        assert!(last.format_at(0).unwrap().italic);
        assert!(last.next_column(300., 2, w).unwrap().is_none());
    })
}
#[test]
fn overflow_soft_wrap_never_splits_a_grapheme_and_narrow_columns_always_advance() {
    use unicode_segmentation::UnicodeSegmentation;
    let mut app = TestAppContext::single();
    app.update(init);
    let cx = app.add_empty_window();
    cx.update(|w, _| {
        let source = "Cafe\u{301} 中文 👩‍💻 123 שלום 🚀\nText";
        let block = rich_text_block().text(source).size(16.);
        assert!(block.clone().flow(f32::NAN, 1, w).is_err());
        assert!(block.clone().flow(30., 0, w).is_err());
        let mut column = Some(block.flow(18., 1, w).unwrap());
        let mut result = String::new();
        while let Some(current) = column {
            assert_eq!(current.content_start(), result.len());
            assert!(current.content_end() > result.len());
            result.push_str(current.plain_text());
            assert!(result.len() <= source.len());
            assert!(
                result.len() == source.len()
                    || source
                        .grapheme_indices(true)
                        .any(|(i, _)| i == result.len())
            );
            column = current.next_column(18., 1, w).unwrap();
        }
        assert_eq!(source, result);
    })
}
