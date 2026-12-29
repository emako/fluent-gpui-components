use super::*;
use gpui::{ClipboardItem, KeyDownEvent};
use std::{cell::RefCell, ops::Range};

/// One change to the committed collection. The index is the insertion
/// boundary or the original position of a removed item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenItemEvent {
    pub index: usize,
    pub text: SharedString,
}

#[derive(Default)]
struct Buffer {
    items: Vec<SharedString>,
    // Selection boundaries, not byte offsets in the draft.
    anchor: usize,
    active: usize,
    keyboard: bool,
}
impl Buffer {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.active)..self.anchor.max(self.active)
    }
    fn move_to(&mut self, index: usize, extend: bool) {
        self.active = index.min(self.items.len());
        if !extend {
            self.anchor = self.active;
        }
    }
}
/// Persistent token state, independent from the native editor's text and IME.
/// Use this as the source of truth or bind a controlled list with tokens().
#[derive(Default, Clone)]
pub struct TokenizingTextBoxHandle(Rc<RefCell<Buffer>>);
impl TokenizingTextBoxHandle {
    pub fn new(tokens: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        let items: Vec<_> = tokens.into_iter().map(Into::into).collect();
        let end = items.len();
        Self(Rc::new(RefCell::new(Buffer {
            items,
            anchor: end,
            active: end,
            keyboard: false,
        })))
    }
    pub fn tokens(&self) -> Vec<SharedString> {
        self.0.borrow().items.clone()
    }
    pub fn selection(&self) -> Range<usize> {
        self.0.borrow().selection()
    }
    pub fn selected_token_text(&self, separator: &str) -> String {
        let b = self.0.borrow();
        b.items[b.selection()]
            .iter()
            .map(|s| s.as_ref())
            .collect::<Vec<_>>()
            .join(separator)
    }
    pub fn select(&self, range: Range<usize>, w: &mut Window) {
        let mut b = self.0.borrow_mut();
        b.anchor = range.start.min(b.items.len());
        b.move_to(range.end, true);
        b.keyboard = false;
        w.refresh();
    }
    pub fn clear(&self, w: &mut Window) {
        self.0.replace(Buffer::default());
        w.refresh();
    }
    /// Replace the backing data programmatically, without sending a user edit event.
    pub fn set_tokens(
        &self,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
        w: &mut Window,
    ) {
        self.bind(items.into_iter().map(Into::into).collect());
        w.refresh();
    }
    pub(super) fn bind(&self, items: Vec<SharedString>) {
        let mut b = self.0.borrow_mut();
        if b.items != items {
            let end = items.len();
            b.items = items;
            b.move_to(end, false);
            b.keyboard = false;
        }
    }
    pub(super) fn active(&self) -> usize {
        self.0.borrow().active
    }
    pub(super) fn keyboard(&self) -> bool {
        self.0.borrow().keyboard
    }
    pub(super) fn pointer(&self) {
        self.0.borrow_mut().keyboard = false;
    }
    pub(super) fn click(&self, i: usize, extend: bool, w: &mut Window) {
        let mut b = self.0.borrow_mut();
        if i >= b.items.len() {
            return;
        }
        if !extend {
            b.anchor = i;
        }
        b.active = if i < b.anchor { i } else { i + 1 };
        b.keyboard = false;
        w.refresh();
    }
}
#[derive(Default)]
pub(super) struct Events {
    pub changed: Option<UiEvent<Vec<SharedString>>>,
    pub adding: Option<RefGuard<TokenItemEvent>>,
    pub removing: Option<RefGuard<TokenItemEvent>>,
    pub added: Option<UiEvent<TokenItemEvent>>,
    pub removed: Option<UiEvent<TokenItemEvent>>,
    pub clicked: Option<UiEvent<TokenItemEvent>>,
    pub text: Option<UiEvent<String>>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Input {
    Edit,
    Submit,
    Chosen,
}

pub(super) struct Editor {
    pub handle: TokenizingTextBoxHandle,
    pub state: Entity<TextInputState>,
    pub events: Events,
    pub limit: usize,
    pub delimiter: SharedString,
    pub any_delimiter: bool,
    pub duplicates: bool,
    pub tab_back: bool,
}
impl Editor {
    fn split<'a>(&self, text: &'a str) -> Option<(&'a str, &'a str)> {
        if self.delimiter.is_empty() {
            None
        } else if self.any_delimiter {
            text.split_once(|c: char| self.delimiter.contains(c))
        } else {
            text.split_once(self.delimiter.as_ref())
        }
    }
    fn publish(
        &self,
        items: Vec<SharedString>,
        at: usize,
        removed: Vec<TokenItemEvent>,
        added: Vec<TokenItemEvent>,
        w: &mut Window,
        cx: &mut App,
    ) {
        {
            let mut b = self.handle.0.borrow_mut();
            b.items = items.clone();
            b.move_to(at, false);
            b.keyboard = false;
        }
        if let Some(f) = &self.events.removed {
            for item in removed {
                f(item, w, cx);
            }
        }
        if let Some(f) = &self.events.added {
            for item in added {
                f(item, w, cx);
            }
        }
        if let Some(f) = &self.events.changed {
            f(items, w, cx);
        }
        w.refresh();
    }
    fn removable(
        &self,
        range: Range<usize>,
        w: &mut Window,
        cx: &mut App,
    ) -> Option<Vec<TokenItemEvent>> {
        let removed = {
            let b = self.handle.0.borrow();
            if range.end > b.items.len() {
                return None;
            }
            range
                .map(|index| TokenItemEvent {
                    index,
                    text: b.items[index].clone(),
                })
                .collect::<Vec<_>>()
        };
        if self
            .events
            .removing
            .as_ref()
            .is_some_and(|f| removed.iter().any(|e| !f(e, w, cx)))
        {
            None
        } else {
            Some(removed)
        }
    }
    pub fn commit(&self, text: &str, kind: Input, w: &mut Window, cx: &mut App) {
        if self.state.read(cx).is_composing() {
            return;
        }
        let selection = self.handle.selection();
        let before = self.handle.tokens();
        let mut items = before.clone();
        let mut at = selection.start;
        let mut rest = text;
        let mut added = vec![];
        if !selection.is_empty() {
            items.drain(selection.clone());
        }
        while !rest.is_empty() {
            let (part, tail) = match kind {
                Input::Chosen => (rest, ""),
                _ => match self.split(rest) {
                    Some(parts) => parts,
                    None if kind == Input::Submit => (rest, ""),
                    None => break,
                },
            };
            let token = if kind == Input::Chosen {
                part
            } else {
                part.trim()
            };
            if !token.is_empty()
                && (self.duplicates || !items.iter().any(|v| v.eq_ignore_ascii_case(token)))
            {
                if items.len() >= self.limit {
                    break;
                }
                let event = TokenItemEvent {
                    index: at,
                    text: token.to_owned().into(),
                };
                if self
                    .events
                    .adding
                    .as_ref()
                    .is_some_and(|f| !f(&event, w, cx))
                {
                    break;
                }
                items.insert(at, event.text.clone());
                at += 1;
                added.push(event);
            }
            rest = tail;
        }
        // A vetoed addition must not delete the previous selection. Guards
        // are user code and may also have rebound the collection themselves.
        let removed = if !added.is_empty() && !selection.is_empty() {
            let Some(old) = self.removable(selection.clone(), w, cx) else {
                return;
            };
            old
        } else {
            vec![]
        };
        if self.handle.0.borrow().items != before || self.handle.selection() != selection {
            return;
        }
        if rest != text {
            self.state.update(cx, |s, cx| s.set_text_silent(rest, cx));
        }
        if !added.is_empty() {
            self.publish(items, at, removed, added, w, cx);
        }
        if let Some(f) = &self.events.text {
            f(rest.to_owned(), w, cx);
        }
        w.refresh();
    }
    pub fn remove(&self, range: Range<usize>, w: &mut Window, cx: &mut App) {
        if range.is_empty() {
            return;
        }
        let mut items = self.handle.tokens();
        let Some(old) = self.removable(range.clone(), w, cx) else {
            return;
        };
        if self.handle.0.borrow().items != items {
            return;
        }
        let at = range.start;
        items.drain(range);
        self.publish(items, at, old, vec![], w, cx);
    }
    pub fn key(&self, ev: &KeyDownEvent, w: &mut Window, cx: &mut App) {
        let input = self.state.read(cx);
        if !input.focus_handle(cx).is_focused(w) || input.is_composing() {
            return;
        }
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;
        let selection = self.handle.selection();
        let active = self.handle.active();
        let len = self.handle.0.borrow().items.len();
        let left = !input.has_selection() && input.cursor() == 0;
        let right = !input.has_selection() && input.cursor() == input.text().len();
        if mods.control || mods.platform {
            match key {
                "a" if len > 0 => {
                    self.handle.select(0..len, w);
                    self.state.update(cx, |s, cx| s.select_all(cx));
                }
                "c" | "x" if !selection.is_empty() => {
                    let separator = if self.any_delimiter {
                        self.delimiter.chars().next().unwrap_or(' ').to_string()
                    } else {
                        self.delimiter.to_string()
                    };
                    let mut copied = self.handle.selected_token_text(&separator);
                    if !input.selected_text().is_empty() {
                        copied.push_str(&separator);
                        copied.push_str(input.selected_text());
                    }
                    cx.write_to_clipboard(ClipboardItem::new_string(copied));
                    if key == "x" {
                        self.remove(selection, w, cx);
                        self.remove_selected_text(w, cx);
                    }
                }
                _ => return,
            }
        } else {
            match key {
                "backspace" | "delete" if !selection.is_empty() => {
                    self.remove(selection, w, cx);
                    self.remove_selected_text(w, cx);
                }
                "backspace" if left && active > 0 => self.remove(active - 1..active, w, cx),
                "delete" if right && active < len => self.remove(active..active + 1, w, cx),
                "left" | "right" | "home" | "end" | "escape" => {
                    let to = match key {
                        "left" if left && active > 0 => active - 1,
                        "right" if right && active < len => active + 1,
                        "home" if input.text().is_empty() => 0,
                        "end" if input.text().is_empty() => len,
                        "escape" if !selection.is_empty() => active,
                        "left" | "right" if self.tab_back && input.text().is_empty() => {
                            if key == "left" {
                                w.focus_prev(cx);
                            } else {
                                w.focus_next(cx);
                            }
                            cx.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    let mut b = self.handle.0.borrow_mut();
                    b.move_to(to, mods.shift && key != "escape");
                    b.keyboard = true;
                    w.refresh();
                }
                _ => return,
            }
        }
        cx.stop_propagation();
    }
    fn remove_selected_text(&self, w: &mut Window, cx: &mut App) {
        if self.handle.selection().is_empty() && self.state.read(cx).has_selection() {
            self.state.update(cx, |s, cx| s.set_selected_text("", cx));
            if let Some(f) = &self.events.text {
                f(self.state.read(cx).text().to_owned(), w, cx);
            }
        }
    }
}
