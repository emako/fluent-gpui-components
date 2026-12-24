use fluent_gpui_components::*;
use gpui::{
    AppContext, Bounds, Context, Entity, Focusable, InputHandler, IntoElement, Render,
    TestAppContext, Window,
};
use std::{cell::RefCell, rc::Rc};

#[test]
fn local_dictionary_uses_unicode_boundaries_and_sorts_replacements() {
    let dict = TextDictionary::new([
        "One\nTwo", "Fluent", "fluid", "flower", "hello", "world", "café",
    ]);
    let errors = dict.misspelled_ranges("🚀 HELLO wrold 42 café");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0], 11..16);
    assert_eq!(dict.corrections("wrold").first().unwrap().as_ref(), "world");
    assert!(dict.corrections("WORLD").is_empty());
    assert_eq!(dict.completion("Flu").as_deref(), Some("ent"));
    assert!(dict.completion("hello").is_none());
    assert!(dict.completion("").is_none());
    assert!(dict.completion("One").is_none());
    assert!(dict.corrections(&"q".repeat(10000)).is_empty());
}

struct Editor {
    input: Entity<TextInputState>,
    changes: Rc<RefCell<Vec<String>>>,
    secure: bool,
    enabled: bool,
}
impl Render for Editor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = self.changes.clone();
        text_box("editor", self.input.clone())
            .password(self.secure)
            .spell_check_enabled(self.enabled)
            .text_prediction_enabled(self.enabled)
            .proofing_dictionary(TextDictionary::new(["hello", "world", "Fluent"]))
            .before_text_changing(|value| !value.contains("Fluent"))
            .on_change(move |v, _, _| log.borrow_mut().push(v))
    }
}

#[test]
fn inline_prediction_is_explicit_undoable_and_suppressed_during_composition() {
    for (secure, enabled) in [(false, true), (true, true), (false, false)] {
        let mut app = TestAppContext::single();
        app.update(init);
        let input = app.new(|cx| TextInputState::new("hel", cx));
        let changes = Rc::new(RefCell::new(vec![]));
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&input.read(cx).focus_handle(cx), cx);
            Editor {
                input: input.clone(),
                secure,
                enabled,
                changes: changes.clone(),
            }
        });
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.update(|w, cx| {
            let mut h = TextInputHandler::new(input.clone(), Bounds::default()).password(secure);
            h.replace_and_mark_text_in_range(None, "sh", None, w, cx);
        });
        cx.simulate_keystrokes("right");
        cx.update(|_, cx| assert!(input.read(cx).is_composing()));
        cx.simulate_keystrokes("escape");
        cx.update(|_, cx| assert_eq!(input.read(cx).text(), "hel"));
        assert!(changes.borrow().is_empty());
        cx.simulate_keystrokes("right");
        if secure || !enabled {
            cx.update(|_, cx| assert_eq!(input.read(cx).text(), "hel"));
            assert!(changes.borrow().is_empty());
        } else {
            assert_eq!(*changes.borrow(), ["hello"]);
            cx.simulate_keystrokes("ctrl-z");
            cx.update(|_, cx| assert_eq!(input.read(cx).text(), "hel"));
            cx.update(|w, cx| {
                input.update(cx, |s, cx| s.set_text("Flu", cx));
                w.refresh()
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("right");
            cx.update(|_, cx| assert_eq!(input.read(cx).text(), "Flu"));
        }
    }
}

#[test]
fn correction_uses_word_at_caret_after_emoji_and_one_undo_restores_the_typo() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let input = app.new(|cx| TextInputState::new("🚀 hello wrold", cx));
    let changes = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&input.read(cx).focus_handle(cx), cx);
        Editor {
            input: input.clone(),
            secure: false,
            enabled: true,
            changes: changes.clone(),
        }
    });
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("shift-f10 down enter");
    assert_eq!(*changes.borrow(), ["🚀 hello world"]);
    cx.simulate_keystrokes("ctrl-z");
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "🚀 hello wrold"));
}

#[test]
fn input_scopes_survive_focus_changes_without_forwarding_password_hints() {
    use gpui::{Autocapitalize, TextInputAction, TextInputConfiguration};
    struct View(Entity<TextInputState>, Rc<RefCell<InputScope>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            password_box("scope", self.0.clone())
                .input_scope(self.1.borrow().clone())
                .text_prediction_enabled(true)
                .spell_check_enabled(true)
        }
    }
    let mut app = TestAppContext::single();
    let received = Rc::new(RefCell::new(Vec::new()));
    let log = received.clone();
    app.update(|cx| {
        init(cx);
        InputScopeHandler::install(cx, move |scope, _, _| log.borrow_mut().push(scope));
    });
    let editor = app.new(|cx| TextInputState::new("123", cx));
    let scope = Rc::new(RefCell::new(InputScope::NumericPin));
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&editor.read(cx).focus_handle(cx), cx);
        View(editor.clone(), scope.clone())
    });
    cx.run_until_parked();
    assert_eq!(*received.borrow(), [InputScope::NumericPin]);
    cx.update(|w, cx| {
        assert_eq!(editor.read(cx).input_scope(), InputScope::NumericPin);
        let config = TextInputHandler::new(editor.clone(), Bounds::default())
            .input_scope(TextInputConfiguration {
                suggestions: true,
                autocorrect: true,
                autocapitalize: Autocapitalize::Words,
                input_action: TextInputAction::Send,
            })
            .password(true)
            .text_input_configuration(w, cx);
        assert!(!config.suggestions && !config.autocorrect);
        assert_eq!(config.autocapitalize, Autocapitalize::None);
        assert_eq!(config.input_action, TextInputAction::Done);
        assert_eq!(
            InputScope::Search.configuration().input_action,
            TextInputAction::Search
        );
        assert_eq!(
            InputScope::Chat.configuration().input_action,
            TextInputAction::Send
        );
        scope.replace(InputScope::Chat);
        w.refresh()
    });
    cx.run_until_parked();
    assert_eq!(
        *received.borrow(),
        [InputScope::NumericPin, InputScope::Password]
    );
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(received.borrow().len(), 2);
}

#[test]
fn explicit_preferences_override_input_scope_and_do_not_enable_sensitive_suggestions() {
    let mut app = TestAppContext::single();
    app.update(init);
    let input = app.new(|cx| TextInputState::new("", cx));
    let (_, cx) = app.add_window_view(|_, _| Editor {
        input: input.clone(),
        changes: Default::default(),
        secure: false,
        enabled: false,
    });
    cx.update(|w, cx| {
        let handler =
            TextInputHandler::new(input.clone(), Bounds::default()).input_scope(InputScope::Chat);
        assert!(handler.clone().text_input_configuration(w, cx).suggestions);
        let mut disabled = handler
            .spell_check_enabled(false)
            .text_prediction_enabled(false);
        assert!(!disabled.text_input_configuration(w, cx).suggestions);
        let mut local = disabled.text_prediction_enabled(true);
        assert!(local.text_input_configuration(w, cx).suggestions);
        let mut pin = local.input_scope(InputScope::NumericPin);
        assert!(!pin.text_input_configuration(w, cx).suggestions);
    });
}
