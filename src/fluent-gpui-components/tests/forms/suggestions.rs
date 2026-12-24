use fluent_gpui_components::*;
use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, Modifiers, Render, TestAppContext, Window,
    point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct ComboRoot {
    selection: Rc<Cell<usize>>,
    open: Rc<Cell<bool>>,
    trigger: ComboBoxSelectionChangedTrigger,
}
impl Render for ComboRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let value = self.selection.clone();
        let open = self.open.clone();
        combo_box("combo", ["One", "Two", "Three", "Four"])
            .width(240.)
            .selected(Some(value.get()))
            .open(open.get())
            .selection_changed_trigger(self.trigger)
            .item_enabled(|idx| idx != 1)
            .max_drop_down_height(100.)
            .on_toggle(move |is_open, w, _| {
                open.set(is_open);
                w.refresh()
            })
            .on_select(move |i, w, _| {
                value.set(i);
                w.refresh()
            })
    }
}

#[test]
fn combo_preview_skips_disabled_and_escape_does_not_commit() {
    use ComboBoxSelectionChangedTrigger::*;
    for trigger in [Committed, Always] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
        });
        let value = Rc::new(Cell::new(0));
        let open = Rc::new(Cell::new(false));
        let (_, cx) = app.add_window_view(|_, _| ComboRoot {
            selection: value.clone(),
            open: open.clone(),
            trigger,
        });
        cx.simulate_click(point(px(32.), px(16.)), Modifiers::default());
        assert!(open.get());
        cx.simulate_keystrokes("down");
        assert_eq!(value.get(), if trigger == Committed { 0 } else { 2 });
        cx.simulate_keystrokes("escape");
        assert!(!open.get());
        if trigger == Committed {
            cx.simulate_keystrokes("f4 down enter");
            assert_eq!(value.get(), 2);
            assert!(!open.get());
        }
    }
}

type QueryLog = Rc<RefCell<Vec<(String, Option<usize>)>>>;
struct SuggestRoot(Entity<TextInputState>, bool, QueryLog);
impl Render for SuggestRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let queries = self.2.clone();
        auto_suggest_box("s", self.0.clone())
            .suggestions(["Shanghai", "Shenzhen"])
            .update_text_on_select(self.1)
            .on_query(move |text, chosen, _, _| {
                queries.borrow_mut().push((text.to_string(), chosen))
            })
    }
}
#[test]
fn suggestions_honor_writeback_and_report_chosen_item() {
    for update in [false, true] {
        let mut app = TestAppContext::single();
        app.update(init);
        let state = app.new(|cx| TextInputState::new("Sh", cx));
        let events = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&state.read(cx).focus_handle(cx), cx);
            SuggestRoot(state.clone(), update, events.clone())
        });
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.update(|w, _| assert!(w.is_window_active()));
        cx.simulate_keystrokes("down");
        let expected = if update { "Shanghai" } else { "Sh" };
        cx.update(|_, cx| assert_eq!(state.read(cx).text(), expected));
        cx.simulate_keystrokes("enter");
        assert_eq!(
            events.borrow().as_slice(),
            &[(expected.to_string(), Some(0))]
        );
    }
}

#[test]
fn programmatic_suggestion_change_is_single_and_old_results_expire() {
    use AutoSuggestionBoxTextChangeReason::*;
    struct Root(
        Entity<TextInputState>,
        Rc<RefCell<Vec<SuggestionTextChanged>>>,
    );
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            auto_suggest_box("asb", self.0.clone())
                .on_text_changed(move |event, _, _| log.borrow_mut().push(event))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let log = Rc::new(RefCell::new(vec![]));
    let state = app.new(|cx| TextInputState::new("", cx));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        Root(state.clone(), log.clone())
    });
    cx.update(|w, cx| {
        w.activate_window();
        state.update(cx, |s, cx| s.set_text("AB", cx));
        w.refresh()
    });
    cx.run_until_parked();
    assert_eq!(
        log.borrow().iter().map(|e| e.reason).collect::<Vec<_>>(),
        [ProgrammaticChange]
    );
    assert!(log.borrow()[0].check_current());
    cx.simulate_keystrokes("c");
    let log = log.borrow();
    assert_eq!(
        log.iter().map(|e| e.reason).collect::<Vec<_>>(),
        [ProgrammaticChange, UserInput]
    );
    assert!(!log[0].check_current() && log[1].check_current());
    assert_eq!(log[1].text, "ABc");
}
#[test]
fn suggestion_click_commits_preview_and_forgets_the_previous_draft() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let queries = Rc::new(RefCell::new(vec![]));
    let state = app.new(|cx| TextInputState::new("Sh", cx));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        SuggestRoot(state.clone(), true, queries.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    cx.simulate_click(point(px(50.), px(55.)), Modifiers::default());
    assert_eq!(queries.borrow().as_slice(), &[("Shanghai".into(), Some(0))]);
    cx.update(|w, cx| w.blur(cx));
    cx.run_until_parked();
    cx.update(|w, cx| w.focus(&state.read(cx).focus_handle(cx), cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| assert_eq!(state.read(cx).text(), "Shanghai"));
}

#[test]
fn combo_cancels_ime_on_blur_without_submitting_preedit() {
    use gpui::{Bounds, InputHandler};
    struct Root(Entity<TextInputState>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            combo_box("edit", ["Shanghai"])
                .editable(self.0.clone())
                .on_submit(|_, _, _| panic!("unconfirmed input was submitted"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("City", cx));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        Root(state.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    cx.update(|w, cx| {
        let mut h = TextInputHandler::new(state.clone(), Bounds::default());
        h.replace_and_mark_text_in_range(None, "sh", None, w, cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.blur(cx));
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(!state.read(cx).is_composing());
        assert_eq!(state.read(cx).text(), "City");
    });
}

#[test]
fn filtering_a_dynamic_source_uses_the_draft_until_commit() {
    struct Root(Entity<TextInputState>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let search = auto_suggest_box("cities", self.0.clone()).update_text_on_select(true);
            let q = search.query_text(cx).to_lowercase();
            search.suggestions(
                ["Seattle", "Seoul", "Tokyo"]
                    .into_iter()
                    .filter(|s| s.to_lowercase().starts_with(&q)),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("s", cx));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        Root(state.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    for (key, expected) in [("down", "Seattle"), ("down", "Seoul"), ("escape", "s")] {
        cx.simulate_keystrokes(key);
        cx.update(|_, cx| assert_eq!(state.read(cx).text(), expected));
    }
}

#[test]
fn choosing_a_combo_item_does_not_submit_the_unmatched_draft_first() {
    struct Root(Entity<TextInputState>, Rc<Cell<Option<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            combo_box("draft", ["Seattle", "Seoul"])
                .width(220.)
                .editable(self.0.clone())
                .on_text_submitted(|_, _, _| panic!("unmatched draft was submitted on popup click"))
                .on_select(move |i, _, _| log.set(Some(i)))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let editor = app.new(|cx| TextInputState::new("Se", cx));
    let picked = Rc::new(Cell::new(None));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&editor.read(cx).focus_handle(cx), cx);
        Root(editor.clone(), picked.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    cx.simulate_click(point(px(65.), px(57.)), Modifiers::default());
    assert_eq!(picked.get(), Some(0));
    cx.update(|_, cx| assert_eq!(editor.read(cx).text(), "Seattle"));
}

#[test]
fn combo_commit_is_not_replayed_as_a_new_click_on_key_up() {
    use gpui::{InputEvent, KeyUpEvent, Keystroke};
    for k in ["space", "enter"] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
        });
        let value = Rc::new(Cell::new(0));
        let open = Rc::new(Cell::new(false));
        let (_, cx) = app.add_window_view(|_, _| ComboRoot {
            selection: value.clone(),
            open: open.clone(),
            trigger: ComboBoxSelectionChangedTrigger::Committed,
        });
        cx.update(|w, cx| w.focus_next(cx));
        cx.run_until_parked();
        for step in [k, "down", k] {
            cx.simulate_keystrokes(step);
            cx.update(|w, cx| {
                w.dispatch_event(
                    KeyUpEvent {
                        keystroke: Keystroke::parse(step).unwrap(),
                    }
                    .to_platform_input(),
                    cx,
                );
            });
            cx.run_until_parked();
        }
        assert_eq!(value.get(), 2);
        assert!(!open.get());
    }
}

#[test]
fn combo_handle_distinguishes_focused_open_preview_and_committed_values() {
    struct View(ComboBoxHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            combo_box("states", ["One", "Two"])
                .selected(Some(0))
                .handle(self.0.clone())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ComboBoxHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone()));
    cx.update(|w, cx| {
        assert!(!h.is_selection_box_highlighted(cx));
        w.focus_next(cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("f4 down");
    cx.update(|_, cx| {
        assert!(h.is_selection_box_highlighted(cx));
        assert_eq!(h.selection_box_item(cx).as_deref(), Some("One"));
        assert_eq!(h.preview_index(cx), Some(1));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        assert!(!h.is_selection_box_highlighted(cx));
        assert!(h.preview_index(cx).is_none());
    });
}

#[test]
fn suggestion_mapping_preserves_disabled_rows_without_allowing_invocation() {
    struct View(Entity<TextInputState>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let cities = ItemsSourceView::new([("a", "Seattle"), ("b", "Seoul")], |v| v.0).unwrap();
            auto_suggest_box("source", self.0.clone())
                .items_source(&cities, |v| v.1.into())
                .item_enabled(|i| i != 0)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let state = app.new(|cx| TextInputState::new("se", cx));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        View(state.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    cx.update(|_, cx| assert_eq!(state.read(cx).text(), "Seoul"));
}

#[test]
fn explicitly_open_suggestions_report_each_keyboard_preview_and_apply_the_editor_style() {
    struct View(Entity<TextInputState>, Rc<RefCell<Vec<usize>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            auto_suggest_box("city", self.0.clone())
                .suggestions(["Oslo", "Odense"])
                .suggestion_list_open(true)
                .max_suggestion_list_height(90.)
                .auto_maximize_suggestion_area(false)
                .light_dismiss_overlay(true)
                .text_box_style(|b| b.input_scope(InputScope::Search))
                .description("Cities")
                .update_text_on_select(true)
                .on_chosen(move |i, _, _| log.borrow_mut().push(i))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let s = app.new(|cx| TextInputState::new("O", cx));
    let log = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&s.read(cx).focus_handle(cx), cx);
        View(s.clone(), log.clone())
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    // WinUI AutoSuggestBoxCoverageIntegrationTests calls DownAndWaitForChosen
    // twice and expects one event per highlighted item, before submission.
    cx.simulate_keystrokes("down");
    assert_eq!(*log.borrow(), [0]);
    cx.simulate_keystrokes("down");
    assert_eq!(*log.borrow(), [0, 1]);
    cx.simulate_keystrokes("enter");
    assert_eq!(*log.borrow(), [0, 1]);
    cx.update(|_, cx| {
        assert_eq!(s.read(cx).text(), "Odense");
        assert_eq!(s.read(cx).input_scope(), InputScope::Search);
    });
}

#[test]
fn combo_lifecycle_and_display_template_use_only_the_committed_selection() {
    struct View(Rc<RefCell<Vec<String>>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let open = self.0.clone();
            let closed = open.clone();
            let selected = self.1.clone();
            combo_box("caption", ["A", "B"])
                .header("Name")
                .description("Choose an item")
                .width(270.)
                .selected(Some(1))
                .selection_box_item_template(move |i, s| {
                    selected.set(i);
                    s.clone()
                })
                .placeholder_foreground(gpui::red())
                .text_search_enabled(false)
                .text_box_style(|b| b.color_font_enabled(false))
                .light_dismiss_overlay(true)
                .on_drop_down_opened(move |_, _| open.borrow_mut().push("open".to_string()))
                .on_drop_down_closed(move |_, _| closed.borrow_mut().push("close".to_string()))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let log = Rc::new(RefCell::new(vec![]));
    let selection = Rc::new(Cell::new(99));
    let (_, cx) = app.add_window_view(|_, _| View(log.clone(), selection.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("f4 up escape");
    assert_eq!(*log.borrow(), ["open", "close"]);
    assert_eq!(selection.get(), 1);
}
