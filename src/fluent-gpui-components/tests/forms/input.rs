use fluent_gpui_components::TextInputState;
use gpui::{AppContext, ClipboardItem, KeyDownEvent, Keystroke, TestAppContext};

#[test]
fn paste_uses_utf16_limits_and_preserves_rejected_selection() {
    let mut app = TestAppContext::single();
    let cx = app.add_empty_window();
    cx.update(|window, cx| {
        let input = cx.new(|cx| TextInputState::new("a", cx));
        let paste = KeyDownEvent {
            keystroke: Keystroke::parse("ctrl-v").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        for (text, limit, expected) in [("中", 1, "中"), ("🚀", 1, "中"), ("世界", 0, "世界")]
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
            input.update(cx, |state, cx| {
                state.select_all(cx);
                state.handle_key_down_ex(&paste, false, false, Some(limit), window, cx);
                assert_eq!(state.text(), expected);
            });
        }
    });
}

#[test]
fn composition_is_one_undoable_edit_and_cancel_restores_selection() {
    use fluent_gpui_components::TextInputHandler;
    use gpui::{Bounds, InputHandler};
    let mut app = TestAppContext::single();
    app.add_empty_window().update(|w, cx| {
        let input = cx.new(|cx| TextInputState::new("a🚀b", cx));
        let mut handler = TextInputHandler::new(input.clone(), Bounds::default());
        handler.set_selected_text_range(1..3, w, cx);
        assert_eq!(input.read(cx).selected_text(), "🚀");
        handler.replace_and_mark_text_in_range(None, "sh", Some(2..2), w, cx);
        assert_eq!(handler.marked_text_range(w, cx), Some(1..3));
        handler.replace_and_mark_text_in_range(None, "shang", Some(5..5), w, cx);
        assert_eq!(input.read(cx).text(), "ashangb");
        handler.replace_text_in_range(None, "", w, cx);
        assert_eq!(input.read(cx).text(), "a🚀b");
        assert_eq!(
            handler.selected_text_range(false, w, cx).unwrap().range,
            1..3
        );
        handler.replace_and_mark_text_in_range(None, "sh", None, w, cx);
        handler.replace_text_in_range(None, "上海", w, cx);
        assert_eq!(input.read(cx).text(), "a上海b");
        input.update(cx, |s, cx| {
            assert!(s.can_undo());
            assert!(s.undo(cx));
            assert_eq!(s.text(), "a🚀b");
            assert!(!s.can_undo());
            assert!(s.redo(cx));
            assert_eq!(s.text(), "a上海b");
            s.clear_undo_redo_history();
            assert!(!s.can_undo() && !s.can_redo());
        });
    });
}

#[test]
fn native_input_is_not_inserted_twice_and_rejected_text_never_notifies() {
    use fluent_gpui_components::{CharacterCasing, TextBox, init};
    use gpui::{Context, Entity, Focusable, IntoElement, Render, Window};
    use std::{cell::RefCell, rc::Rc};
    struct Root(Entity<TextInputState>, Rc<RefCell<Vec<String>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changes = self.1.clone();
            TextBox::new("test", self.0.clone())
                .character_casing(CharacterCasing::Upper)
                .before_text_changing(|s| !s.contains('B'))
                .on_change(move |value, _, _| changes.borrow_mut().push(value))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("", cx));
    let changes = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        Root(state.clone(), changes.clone())
    });
    cx.simulate_keystrokes("a b c");
    cx.update(|_, cx| assert_eq!(state.read(cx).text(), "AC"));
    assert_eq!(*changes.borrow(), ["A", "AC"]);
}

#[test]
fn multiline_enter_inserts_a_break_and_home_end_move_by_visible_row() {
    use fluent_gpui_components::{TextBox, init};
    use gpui::{Context, Entity, Focusable, IntoElement, Render, Window};
    struct Root(Entity<TextInputState>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            TextBox::new("notes", self.0.clone())
                .width(300.)
                .height(100.)
                .accepts_return(true)
                .text_wrapping(true)
                .on_submit(|_, _, _| panic!("multiline Enter must not submit"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("one", cx));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        Root(state.clone())
    });
    cx.simulate_keystrokes("enter t w o home");
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(s.text(), "one\ntwo");
        assert_eq!(s.cursor(), 4);
    });
    cx.simulate_keystrokes("up end");
    cx.update(|_, cx| assert_eq!(state.read(cx).cursor(), 3));
}
#[test]
fn password_prevents_copy_on_peek_and_old_content_is_not_revealable_after_blur() {
    use fluent_gpui_components::TextInputHandler;
    use gpui::{Bounds, InputHandler};
    let mut app = TestAppContext::single();
    app.add_empty_window().update(|w, cx| {
        let state = cx.new(|cx| TextInputState::new("", cx));
        let mut handler = TextInputHandler::new(state.clone(), Bounds::default()).password(true);
        handler.replace_text_in_range(None, "sample", w, cx);
        state.update(cx, |s, cx| {
            assert!(s.can_peek_password());
            s.select_all(cx);
            s.set_password_revealed(true, cx);
        });
        cx.write_to_clipboard(ClipboardItem::new_string("guard".into()));
        let key = KeyDownEvent {
            keystroke: Keystroke::parse("ctrl-c").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        handler.key_down(&key, w, cx);
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "guard");
        assert!(handler.text_for_range(0..6, &mut None, w, cx).is_none());
        state.update(cx, |s, cx| {
            s.on_blur(cx);
            assert!(!s.can_peek_password());
            assert!(!s.is_password_revealed());
        });
    });
}

#[test]
fn rich_formatting_survives_unicode_replace_and_undo_redo() {
    use fluent_gpui_components::TextFormat;
    use gpui::FontWeight;
    let mut app = TestAppContext::single();
    app.add_empty_window().update(|_, cx| {
        let state = cx.new(|cx| TextInputState::new("A🚀B", cx));
        state.update(cx, |s, cx| {
            s.select(1, 2, cx);
            s.format_selection(TextFormat::default().bold().underline(), cx);
            assert_eq!(s.format_at(1).weight, Some(FontWeight::BOLD));
            assert!(s.format_at(1).underline);
            assert!(!s.format_at(3).underline);
            s.set_selected_text("中文", cx);
            assert_eq!(s.text(), "A中文B");
            assert!(s.format_at(1).underline && s.format_at(2).underline);
            assert!(!s.format_at(3).underline);
            s.undo(cx);
            assert_eq!(s.text(), "A🚀B");
            assert!(s.format_at(1).underline);
            s.undo(cx);
            assert!(!s.format_at(1).underline);
            s.redo(cx);
            s.redo(cx);
            assert_eq!(s.text(), "A中文B");
            assert!(s.format_at(2).underline);
        });
    });
}
#[test]
fn set_text_notifies_once_and_silent_changes_are_not_replayed() {
    use fluent_gpui_components::{TextBox, init};
    use gpui::{Context, Entity, IntoElement, Render, Window};
    use std::{cell::RefCell, rc::Rc};
    struct Root(Entity<TextInputState>, Rc<RefCell<Vec<String>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            TextBox::new("tb", self.0.clone()).on_change(move |v, _, _| log.borrow_mut().push(v))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("", cx));
    let log = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(state.clone(), log.clone()));
    cx.update(|w, cx| {
        state.update(cx, |s, cx| s.set_text("one", cx));
        w.refresh()
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        state.update(cx, |s, cx| s.set_text_silent("two", cx));
        w.refresh()
    });
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["one"]);
}

#[test]
fn repeated_ime_cancellation_cannot_delete_the_restored_selection() {
    use fluent_gpui_components::TextInputHandler;
    use gpui::{Bounds, InputHandler};
    let mut app = TestAppContext::single();
    app.add_empty_window().update(|w, cx| {
        let state = cx.new(|cx| TextInputState::new("中🚀文", cx));
        let mut h = TextInputHandler::new(state.clone(), Bounds::default());
        h.set_selected_text_range(1..3, w, cx);
        for escape in [true, false] {
            h.replace_and_mark_text_in_range(None, "sh", None, w, cx);
            if escape {
                h.key_down(&key("escape"), w, cx);
            } else {
                h.replace_and_mark_text_in_range(None, "", None, w, cx);
            }
            h.replace_text_in_range(None, "", w, cx);
            let s = state.read(cx);
            assert_eq!(s.text(), "中🚀文");
            assert_eq!(s.selected_text(), "🚀");
            assert!(!s.is_composing() && !s.can_undo());
        }
        h.replace_text_in_range(Some(1..3), "", w, cx);
        assert_eq!(state.read(cx).text(), "中文");
    });
}

fn key(name: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke::parse(name).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

#[test]
fn password_undo_after_blur_never_makes_the_previous_secret_revealable() {
    use fluent_gpui_components::TextInputHandler;
    use gpui::{Bounds, InputHandler};
    let mut app = TestAppContext::single();
    app.add_empty_window().update(|w, cx| {
        let state = cx.new(|cx| TextInputState::new("", cx));
        let mut h = TextInputHandler::new(state.clone(), Bounds::default()).password(true);
        h.replace_text_in_range(None, "previous", w, cx);
        assert!(state.read(cx).can_peek_password());
        state.update(cx, |s, cx| s.on_blur(cx));
        for name in ["ctrl-a", "backspace", "ctrl-z"] {
            h.key_down(&key(name), w, cx);
        }
        assert_eq!(state.read(cx).text(), "previous");
        assert!(!state.read(cx).can_peek_password());
        h.key_down(&key("ctrl-y"), w, cx);
        assert_eq!(state.read(cx).text(), "");
        h.replace_text_in_range(None, "new", w, cx);
        assert!(state.read(cx).can_peek_password());
        for _ in 0..2 {
            h.key_down(&key("ctrl-z"), w, cx);
        }
        assert_eq!(state.read(cx).text(), "previous");
        assert!(!state.read(cx).can_peek_password());
    });
}

#[test]
fn replacing_text_during_a_drag_invalidates_the_byte_anchor() {
    let mut app = TestAppContext::single();
    app.add_empty_window().update(|_, cx| {
        let input = cx.new(|cx| TextInputState::new("ab", cx));
        input.update(cx, |s, cx| {
            s.pointer_down(1, 1, false, cx);
            s.set_text("中", cx);
            s.pointer_drag(0, cx);
            assert_eq!(s.selected_text(), "");
            assert!(!s.is_dragging());
            s.set_text("ab", cx);
            s.pointer_down(1, 1, false, cx);
            s.set_text_silent("🚀", cx);
            s.pointer_drag(0, cx);
            assert_eq!(s.selected_text(), "");
        })
    });
}

#[test]
fn selection_menu_honors_password_guards_and_applies_proofing_as_one_edit() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, Entity, Focusable, IntoElement, Modifiers, MouseButton, Render, Window, point, px,
    };
    use std::{cell::RefCell, rc::Rc};
    struct Root(Entity<TextInputState>, bool, Rc<RefCell<Vec<String>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let password = self.1;
            let log = self.2.clone();
            TextBox::new("sample", self.0.clone())
                .password(password)
                .selection_flyout(TextCommandBarFlyout::new([
                    TextEditCommand::Copy,
                    TextEditCommand::Paste,
                ]))
                .proofing_menu_flyout(move |selected| {
                    assert!(!password, "password escaped to proofing provider");
                    assert_eq!(selected, "old");
                    vec!["new".into()]
                })
                .on_change(move |v, _, _| log.borrow_mut().push(v))
        }
    }
    for password in [false, true] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
        });
        let state = app.new(|cx| TextInputState::new("old", cx));
        let log = Rc::new(RefCell::new(vec![]));
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&state.read(cx).focus_handle(cx), cx);
            Root(state.clone(), password, log.clone())
        });
        cx.update(|w, cx| {
            w.activate_window();
            cx.write_to_clipboard(ClipboardItem::new_string("paste".into()));
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-a");
        if password {
            let pos = point(px(40.), px(15.));
            cx.simulate_mouse_down(pos, MouseButton::Right, Modifiers::default());
            cx.simulate_mouse_up(pos, MouseButton::Right, Modifiers::default());
        } else {
            cx.simulate_keystrokes("shift-f10");
        }
        cx.simulate_keystrokes("down enter");
        let expected = if password { "paste" } else { "new" };
        assert_eq!(*log.borrow(), [expected], "password={password}");
        cx.update(|w, cx| {
            assert_eq!(state.read(cx).text(), expected);
            assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "paste");
            assert!(state.read(cx).focus_handle(cx).is_focused(w));
        });
        cx.simulate_keystrokes("ctrl-z");
        cx.update(|_, cx| assert_eq!(state.read(cx).text(), "old"));
    }
}

#[test]
fn mounted_utf16_character_geometry_tracks_rows_and_trailing_surrogate_edges() {
    use fluent_gpui_components::*;
    use gpui::{Context, Entity, IntoElement, Render, Window};
    struct View(Entity<TextInputState>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            text_box("layout", self.0.clone())
                .accepts_return(true)
                .width(300.)
                .height(120.)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("A🚀\n中", cx));
    let (_, cx) = app.add_window_view(|_, _| View(state.clone()));
    cx.update(|_, cx| {
        let state = state.read(cx);
        let before = state.get_rect_from_character_index(1, false).unwrap();
        let after = state.get_rect_from_character_index(1, true).unwrap();
        assert_eq!(
            before,
            state.get_rect_from_character_index(2, false).unwrap()
        );
        assert_eq!(
            after,
            state.get_rect_from_character_index(3, false).unwrap()
        );
        assert!(after.origin.x > before.origin.x);
        let chinese = state.get_rect_from_character_index(4, false).unwrap();
        assert!(chinese.origin.y > before.origin.y);
        assert_eq!(state.character_index_from_point(chinese.origin), Some(4));
        assert!(state.get_rect_from_character_index(6, false).is_none());
    });
}

#[test]
fn pointer_and_blur_cancel_pending_composition_without_text_change() {
    use fluent_gpui_components::*;
    use gpui::{
        Bounds, Context, Entity, Focusable, InputHandler, IntoElement, Modifiers, Render, Window,
        point, px,
    };
    use std::{cell::Cell, rc::Rc};
    struct View(Entity<TextInputState>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.1.clone();
            text_box("cancel", self.0.clone())
                .on_composition(move |event, _, _| {
                    if event == TextComposition::Ended {
                        count.set(count.get() + 1);
                    }
                })
                .on_change(|_, _, _| panic!("preedit cancellation reported as typing"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("ABC", cx));
    let count = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        View(state.clone(), count.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    for step in 1..=2 {
        cx.update(|w, cx| {
            TextInputHandler::new(state.clone(), Bounds::default())
                .replace_and_mark_text_in_range(None, "sh", None, w, cx);
        });
        cx.run_until_parked();
        if step == 1 {
            cx.simulate_click(point(px(25.), px(15.)), Modifiers::default());
        } else {
            cx.update(|w, cx| w.blur(cx));
        }
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(state.read(cx).text(), "ABC"));
        assert_eq!(count.get(), step);
    }
}

#[test]
fn candidate_alignment_and_host_bounds_are_distinct_and_changes_are_deduplicated() {
    use fluent_gpui_components::*;
    use gpui::{
        Bounds, Context, Entity, InputHandler, IntoElement, Pixels, Render, Window, point, px, size,
    };
    use std::{cell::RefCell, rc::Rc};
    type Changes = Rc<RefCell<Vec<Option<Bounds<Pixels>>>>>;
    struct View(Entity<TextInputState>, Changes);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            text_box("candidate", self.0.clone())
                .accepts_return(true)
                .height(100.)
                .desired_candidate_window_alignment(CandidateWindowAlignment::BottomEdge)
                .on_candidate_window_bounds_changed(move |rect, _, _| log.borrow_mut().push(rect))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("上海", cx));
    let seen = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(state.clone(), seen.clone()));
    let host = Bounds::new(point(px(30.), px(140.)), size(px(320.), px(60.)));
    cx.update(|w, cx| {
        let bounds = Bounds::new(point(px(20.), px(20.)), size(px(240.), px(90.)));
        let mut h = TextInputHandler::new(state.clone(), bounds)
            .desired_candidate_window_alignment(CandidateWindowAlignment::BottomEdge);
        assert_eq!(
            h.bounds_for_range(2..2, w, cx).unwrap().bottom(),
            bounds.bottom()
        );
        assert!(state.read(cx).candidate_window_bounds().is_none());
    });
    for bounds in [Some(host), Some(host), None] {
        cx.update(|w, cx| {
            state.update(cx, |s, cx| s.report_candidate_window_bounds(bounds, w, cx))
        });
        cx.run_until_parked();
    }
    assert_eq!(*seen.borrow(), [Some(host), None]);
}

#[test]
fn programmatic_focus_can_suppress_keyboard_without_disabling_typing_or_pointer() {
    use fluent_gpui_components::*;
    use gpui::{Context, Entity, Focusable, IntoElement, Modifiers, Render, Window, point, px};
    struct View(Entity<TextInputState>, usize);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if self.1 == 2 {
                number_box("input", 12.)
                    .prevent_keyboard_display_on_programmatic_focus(true)
                    .into_any_element()
            } else {
                text_box("input", self.0.clone())
                    .password(self.1 == 1)
                    .prevent_keyboard_display_on_programmatic_focus(true)
                    .into_any_element()
            }
        }
    }
    for kind in 0..3 {
        let mut app = TestAppContext::single();
        app.update(init);
        let state = app.new(|cx| TextInputState::new("", cx));
        let (_, cx) = app.add_window_view(|_, _| View(state.clone(), kind));
        let input = cx.update(|w, cx| {
            let input = if kind == 2 {
                NumberBox::input_state("input", cx).unwrap()
            } else {
                state.clone()
            };
            w.activate_window();
            w.focus(&input.read(cx).focus_handle(cx), cx);
            input
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-a 4");
        cx.update(|_, cx| {
            assert_eq!(input.read(cx).text(), "4");
            assert!(!input.read(cx).virtual_keyboard_requested());
        });
        cx.simulate_click(point(px(25.), px(15.)), Modifiers::default());
        cx.update(|_, cx| assert!(input.read(cx).virtual_keyboard_requested(), "kind={kind}"));
    }
}

#[test]
fn asynchronous_linguistic_results_expire_with_selection_and_never_query_passwords() {
    use fluent_gpui_components::*;
    use gpui::{Context, Entity, IntoElement, Render, Window};
    use std::task::{Poll, Waker};
    struct View(Entity<TextInputState>, bool);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            text_box("sample", self.0.clone()).password(self.1)
        }
    }
    for password in [false, true] {
        let mut app = TestAppContext::single();
        app.update(init);
        let input = app.new(|cx| TextInputState::new("helo", cx));
        let (_, cx) = app.add_window_view(|_, _| View(input.clone(), password));
        let mut result = Box::pin(cx.update(|_, cx| {
            input.update(cx, |s, cx| s.select_all(cx));
            input
                .read(cx)
                .get_linguistic_alternatives_async(move |text| {
                    assert!(!password);
                    assert_eq!(text, "helo");
                    async { vec!["hello".into()] }
                })
        }));
        let Poll::Ready(value) = std::future::Future::poll(
            result.as_mut(),
            &mut std::task::Context::from_waker(Waker::noop()),
        ) else {
            panic!("immediate provider")
        };
        if password {
            assert!(value.is_none());
            continue;
        }
        let value = value.unwrap();
        cx.update(|_, cx| {
            assert!(value.check_current(input.read(cx)));
            input.update(cx, |s, cx| s.select(1, 2, cx));
            assert!(!value.check_current(input.read(cx)));
        });
    }
}

#[test]
fn selection_filters_and_clipboard_guards_use_utf16_and_preserve_rejected_edits() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, Entity, Focusable, IntoElement, Modifiers, MouseButton, Render, TextAlign, Window,
        point, px,
    };
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    #[derive(Clone, Default)]
    struct Trace {
        allowed: Rc<Cell<bool>>,
        selection: Rc<RefCell<Vec<std::ops::Range<usize>>>>,
        log: Rc<RefCell<Vec<String>>>,
        context: Rc<Cell<usize>>,
    }
    struct View(Entity<TextInputState>, Trace);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let Trace {
                allowed,
                selection,
                log,
                context,
            } = self.1.clone();
            let note = |event: &'static str| {
                let log = log.clone();
                move |s: &str| {
                    log.borrow_mut().push(format!("{event} {s}"));
                    false
                }
            };
            let changes = log.clone();
            text_box("field", self.0.clone())
                .width(285.)
                .text_alignment(TextAlign::Center)
                .placeholder("Type")
                .placeholder_foreground(gpui::blue())
                .selection_highlight_color(gpui::red())
                .color_font_enabled(false)
                .on_selection_changing(move |_| allowed.get())
                .on_selection_changed(move |range, _, _| selection.borrow_mut().push(range))
                .on_copying_to_clipboard(note("copy"))
                .on_cutting_to_clipboard(note("cut"))
                .on_paste(note("paste"))
                .on_text_changing(move |v, _, _| changes.borrow_mut().push(format!("changing {v}")))
                .on_change(move |v, _, _| log.borrow_mut().push(format!("changed {v}")))
                .on_context_menu_opening(move |_, _, _| context.set(context.get() + 1))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let input = app.new(|cx| TextInputState::new("A🚀中", cx));
    let trace = Trace::default();
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&input.read(cx).focus_handle(cx), cx);
        View(input.clone(), trace.clone())
    });
    cx.update(|w, cx| {
        w.activate_window();
        cx.write_to_clipboard(ClipboardItem::new_string("blocked".into()));
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a");
    assert!(trace.selection.borrow().is_empty());
    trace.allowed.set(true);
    cx.simulate_keystrokes("ctrl-a ctrl-c ctrl-x ctrl-v");
    cx.update(|_, cx| {
        assert_eq!(input.read(cx).selection_length(), 4);
        assert_eq!(input.read(cx).text(), "A🚀中");
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "blocked");
    });
    assert_eq!(trace.selection.borrow().first().cloned(), Some(0..4));
    assert_eq!(
        *trace.log.borrow(),
        ["copy A🚀中", "cut A🚀中", "paste blocked"]
    );
    trace.log.borrow_mut().clear();
    cx.simulate_keystrokes("b");
    assert_eq!(*trace.log.borrow(), ["changing b", "changed b"]);
    cx.simulate_mouse_down(
        point(px(18.), px(16.)),
        MouseButton::Right,
        Modifiers::default(),
    );
    assert_eq!(trace.context.get(), 1);
    cx.simulate_keystrokes("shift-f10");
    assert_eq!(trace.context.get(), 2);
}
#[test]
fn password_clipboard_api_is_blocked_and_readonly_input_remains_selectable() {
    use fluent_gpui_components::*;
    use gpui::{Context, Entity, Focusable, IntoElement, Render, Window};
    struct View(Entity<TextInputState>, bool);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if self.1 {
                password_box("p", self.0.clone())
                    .password_char('●')
                    .password_reveal_mode(PasswordRevealMode::Peek)
                    .password_reveal_button_enabled(false)
            } else {
                text_box("t", self.0.clone()).readonly(true)
            }
        }
    }
    for secure in [true, false] {
        let mut app = TestAppContext::single();
        app.update(init);
        let s = app.new(|cx| TextInputState::new("A🚀中", cx));
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&s.read(cx).focus_handle(cx), cx);
            View(s.clone(), secure)
        });
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-a");
        if !secure {
            cx.simulate_keystrokes("a delete ctrl-x");
        }
        cx.update(|_, cx| {
            s.update(cx, |input, cx| {
                assert_eq!(input.text(), "A🚀中");
                input.select(1, 2, cx);
                assert_eq!(input.selected_text(), "🚀");
                assert_eq!(input.copy_selection_to_clipboard(cx), !secure);
                assert_eq!(input.cut_selection_to_clipboard(cx), !secure);
                assert_eq!(input.text(), if secure { "A🚀中" } else { "A中" });
            })
        });
    }
}

#[test]
fn mounted_rich_edit_box_routes_format_shortcuts_and_readonly_blocks_edits() {
    use fluent_gpui_components::*;
    use gpui::{Context, Entity, FontWeight, IntoElement, Render, Window};
    use std::{cell::Cell, rc::Rc};
    struct View(Entity<TextInputState>, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            rich_edit_box("document", self.0.clone())
                .width(270.)
                .height(100.)
                .readonly(self.1.get())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let readonly = Rc::new(Cell::new(false));
    let state = app.update(|cx| cx.new(|cx| TextInputState::new("A🚀B", cx)));
    let (_, cx) = app.add_window_view(|_, _| View(state.clone(), readonly.clone()));
    cx.update(|w, cx| {
        w.focus_next(cx);
        state.update(cx, |s, cx| s.select(1, 2, cx));
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-b ctrl-u");
    cx.update(|_, cx| {
        assert_eq!(state.read(cx).format_at(1).weight, Some(FontWeight::BOLD));
        assert!(state.read(cx).format_at(1).underline);
        assert!(!state.read(cx).format_at(3).underline);
    });
    readonly.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-u delete");
    cx.update(|_, cx| {
        assert!(state.read(cx).format_at(1).underline);
        assert_eq!(state.read(cx).text(), "A🚀B");
    });
}
