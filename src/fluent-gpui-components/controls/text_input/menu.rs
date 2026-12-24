//! Editing commands use the same input adapter as shortcuts. This preserves
//! clipboard guards, read-only state, UTF-16 limits and one undo transaction.
use super::{TextInputHandler, TextInputState};
use crate::{FluentCommand, MenuFlyoutEntry, anim_key, menu_flyout};
use gpui::{
    App, Div, ElementId, Entity, Focusable, InputHandler, InteractiveElement, KeyDownEvent,
    Keystroke, MouseButton, ParentElement, Pixels, Point, SharedString, Stateful, Window, anchored,
    deferred, div, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEditCommand {
    Cut,
    Copy,
    Paste,
    Undo,
    Redo,
    SelectAll,
    Bold,
    Italic,
    Underline,
}

impl TextEditCommand {
    fn label_and_key(self) -> (&'static str, &'static str) {
        match self {
            Self::Cut => ("Cut", "ctrl-x"),
            Self::Copy => ("Copy", "ctrl-c"),
            Self::Paste => ("Paste", "ctrl-v"),
            Self::Undo => ("Undo", "ctrl-z"),
            Self::Redo => ("Redo", "ctrl-y"),
            Self::SelectAll => ("Select all", "ctrl-a"),
            Self::Bold => ("Bold", "ctrl-b"),
            Self::Italic => ("Italic", "ctrl-i"),
            Self::Underline => ("Underline", "ctrl-u"),
        }
    }
    fn enabled(self, editor: &TextInputHandler, cx: &App) -> bool {
        let state = editor.state.read(cx);
        let editable = !editor.options.readonly;
        match self {
            Self::Copy => !editor.options.password && state.has_selection(),
            Self::Cut => editable && !editor.options.password && state.has_selection(),
            Self::Paste => editable && TextInputState::can_paste_clipboard_content(cx),
            Self::Undo => editable && state.can_undo(),
            Self::Redo => editable && state.can_redo(),
            Self::SelectAll => !state.text().is_empty(),
            _ => editable && editor.options.rich && !editor.options.password,
        }
    }
}
type Proofing = Rc<dyn Fn(&str) -> Vec<SharedString>>;
#[derive(Clone)]
pub struct TextCommandBarFlyout {
    commands: Vec<TextEditCommand>,
    extra: Vec<FluentCommand>,
    alternatives: Option<Proofing>,
}
impl Default for TextCommandBarFlyout {
    fn default() -> Self {
        use TextEditCommand::*;
        Self::new([Cut, Copy, Paste, Undo, Redo, SelectAll])
    }
}
impl TextCommandBarFlyout {
    pub(crate) fn for_display(self, handle: crate::TextSelectionHandle) -> Vec<MenuFlyoutEntry> {
        let mut entries = vec![];
        for cmd in self.commands {
            let selection = handle.clone();
            let enabled = handle.clone();
            match cmd {
                TextEditCommand::Copy => entries.push(MenuFlyoutEntry::command(
                    FluentCommand::new("Copy", move |_, cx| {
                        selection.copy_selection_to_clipboard(cx);
                    })
                    .can_execute_when(move |_| !enabled.selection().is_empty()),
                )),
                TextEditCommand::SelectAll => entries.push(MenuFlyoutEntry::command(
                    FluentCommand::new("Select all", move |w, _| selection.select_all(w))
                        .can_execute_when(move |_| enabled.content_end() > 0),
                )),
                _ => {}
            }
        }
        entries.extend(self.extra.into_iter().map(MenuFlyoutEntry::command));
        entries
    }
    pub fn new(commands: impl IntoIterator<Item = TextEditCommand>) -> Self {
        Self {
            commands: commands.into_iter().collect(),
            extra: vec![],
            alternatives: None,
        }
    }
    pub fn command(mut self, command: FluentCommand) -> Self {
        self.extra.push(command);
        self
    }
    /// Host-supplied spelling suggestions. Password buffers never reach this callback.
    pub fn proofing(mut self, alternatives: impl Fn(&str) -> Vec<SharedString> + 'static) -> Self {
        self.alternatives = Some(Rc::new(alternatives));
        self
    }
}

#[derive(Clone)]
pub(crate) struct EditMenu {
    origin: Rc<Cell<Option<Point<Pixels>>>>,
    key: u64,
}
impl EditMenu {
    pub fn new(key: u64, enabled: bool, w: &mut Window, cx: &mut App) -> Self {
        let origin = w
            .use_keyed_state(("edit-context", key), cx, |_, _| Rc::new(Cell::new(None)))
            .read(cx)
            .clone();
        if !enabled {
            origin.set(None);
        }
        Self { origin, key }
    }
    pub fn is_open(&self) -> bool {
        self.origin.get().is_some()
    }
    fn close(&self, state: &Entity<TextInputState>, w: &mut Window, cx: &mut App) {
        self.origin.set(None);
        w.focus(&state.read(cx).focus_handle(cx), cx);
        w.refresh();
    }
    fn show(
        &self,
        pos: Point<Pixels>,
        state: &Entity<TextInputState>,
        w: &mut Window,
        cx: &mut App,
    ) {
        w.focus(&state.read(cx).focus_handle(cx), cx);
        self.origin.set(Some(pos));
        w.refresh();
        cx.stop_propagation();
    }
    pub fn attach(
        &self,
        mut el: Stateful<Div>,
        editor: TextInputHandler,
        flyout: TextCommandBarFlyout,
        cx: &mut App,
    ) -> Stateful<Div> {
        let right = self.clone();
        let keyboard = self.clone();
        let pointer_editor = editor.clone();
        let click_state = editor.state.clone();
        let key_state = click_state.clone();
        el = el
            .on_mouse_down(MouseButton::Right, move |ev, w, cx| {
                let input = click_state.read(cx);
                if !input.has_selection()
                    && !input.is_composing()
                    && !pointer_editor.options.password
                    && !pointer_editor.options.scope.is_sensitive()
                    && pointer_editor.options.spell_check == Some(true)
                    && pointer_editor.options.dictionary.is_some()
                    && let Some(layout) = pointer_editor.layout.borrow().as_ref()
                {
                    let index = layout.hit(ev.position);
                    pointer_editor.select_with(w, cx, |s, cx| {
                        s.pointer_down(index, 1, false, cx);
                        s.pointer_finish(cx);
                    });
                }
                right.show(ev.position, &click_state, w, cx)
            })
            .on_key_down(move |ev, w, cx| {
                if ev.keystroke.key == "menu"
                    || (ev.keystroke.key == "f10" && ev.keystroke.modifiers.shift)
                {
                    let s = key_state.read(cx);
                    let pos = s
                        .get_rect_from_character_index(s.selection_start(), false)
                        .map_or_else(
                            || w.mouse_position(),
                            |b| b.origin + gpui::point(px(0.), b.size.height),
                        );
                    keyboard.show(pos, &key_state, w, cx);
                }
            });
        let Some(pos) = self.origin.get() else {
            return el;
        };
        let mut entries = Vec::new();
        let s = editor.state.read(cx);
        let revision = s.revision();
        let range = s.selection();
        let mut replacement = None;
        let mut alternatives = vec![];
        if !editor.options.password
            && !editor.options.scope.is_sensitive()
            && !editor.options.readonly
            && !s.is_composing()
        {
            if let Some(provider) = flyout.alternatives
                && s.has_selection()
            {
                alternatives = provider(s.selected_text());
            } else if editor.options.spell_check == Some(true)
                && let Some(dictionary) = &editor.options.dictionary
            {
                let word = if s.has_selection() {
                    Some(range.0..range.1)
                } else {
                    super::TextDictionary::word_at(s.text(), s.cursor())
                };
                if let Some(word) = word {
                    alternatives = dictionary.corrections(&s.text()[word.clone()]);
                    replacement = Some(super::native::units(s.text(), word));
                }
            }
        }
        for suggestion in &alternatives {
            entries.push(MenuFlyoutEntry::item(suggestion.clone()));
        }
        let commands = flyout
            .commands
            .into_iter()
            .filter(|command| {
                !editor.options.password
                    || !matches!(command, TextEditCommand::Cut | TextEditCommand::Copy)
            })
            .collect::<Vec<_>>();
        for command in &commands {
            entries.push(
                MenuFlyoutEntry::item(command.label_and_key().0)
                    .disabled(!command.enabled(&editor, cx)),
            );
        }
        entries.extend(flyout.extra.into_iter().map(MenuFlyoutEntry::command));
        if entries.is_empty() {
            self.origin.set(None);
            return el;
        }
        let menu_key = anim_key(&ElementId::from(("edit-menu", self.key)));
        let escape = self.clone();
        let outside = self.clone();
        let selected = self.clone();
        let focus = editor.state.clone();
        let menu = menu_flyout(menu_key, entries)
            .on_dismiss(move |w, cx| escape.close(&focus, w, cx))
            .on_select(move |index, w, cx| {
                selected.close(&editor.state, w, cx);
                let mut target = editor.clone();
                if let Some(alternative) = alternatives.get(index) {
                    let current = target.state.read(cx);
                    if current.revision() == revision && current.selection() == range {
                        target.replace_text_in_range(replacement.clone(), alternative, w, cx);
                    }
                } else if let Some(cmd) = commands.get(index - alternatives.len())
                    && cmd.enabled(&target, cx)
                {
                    let key = cmd.label_and_key().1;
                    target.key_down(
                        &KeyDownEvent {
                            keystroke: Keystroke::parse(key).expect("editing shortcut"),
                            is_held: false,
                            prefer_character_input: false,
                        },
                        w,
                        cx,
                    );
                }
            });
        let surface = div()
            .occlude()
            .on_mouse_down_out(move |_, w, _| {
                outside.origin.set(None);
                w.refresh();
            })
            .child(menu);
        el.child(
            deferred(anchored().position(pos).snap_to_window().child(surface)).with_priority(42),
        )
    }
}
