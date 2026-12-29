//! Native text services use UTF-16, while GPUI shaping and our buffer use bytes.
//! The adapter lives for a single frame. Only the reversible composition belongs
//! to the editor, so preedit survives a redraw without retaining view callbacks.
type TextFilter = Rc<dyn Fn(&str) -> bool>;
use super::{PendingEdit, TextInputState, pb_build_mask, pb_original_offset_to_mask};
use crate::controls::text_box::{TB_FONT_SIZE, TB_LINE_HEIGHT, hit_test_input_x, shape_input_line};
use gpui::{
    App, Bounds, ClipboardItem, Entity, Focusable, InputHandler, KeyDownEvent, Pixels, Point,
    TextInputConfiguration, UTF16Selection, Window, point, px, size,
};
use std::{ops::Range, rc::Rc};

pub(super) fn byte_index(s: &str, units: usize) -> usize {
    let mut left = units;
    for (i, ch) in s.char_indices() {
        if left < ch.len_utf16() {
            return i;
        }
        left -= ch.len_utf16();
    }
    s.len()
}

fn bytes(s: &str, r: Range<usize>) -> Range<usize> {
    byte_index(s, r.start)..byte_index(s, r.end.max(r.start))
}
pub(super) fn units(s: &str, r: Range<usize>) -> Range<usize> {
    let start = s[..r.start].encode_utf16().count();
    start..start + s[r].encode_utf16().count()
}

pub(super) struct Composition {
    original: PendingEdit,
    marked: Range<usize>,
    replaced: Range<usize>,
}

impl TextInputState {
    fn restore_preedit(&mut self) -> Option<Range<usize>> {
        let edit = self.composition.take()?;
        self.text = edit.original.text;
        self.formats = edit.original.formats;
        self.selection_start = edit.original.sel_start;
        self.selection_end = edit.original.sel_end;
        self.cursor = self.selection_end;
        Some(edit.replaced)
    }

    pub(crate) fn cancel_composition(&mut self) {
        self.restore_preedit();
    }
    /// The last committed string. Unlike text(), this never includes a
    /// preedit in progress or removes the selection it temporarily replaces.
    pub fn committed_text(&self) -> &str {
        self.composition
            .as_ref()
            .map_or(&self.text, |edit| &edit.original.text)
    }
    pub fn composition_range(&self) -> Option<Range<usize>> {
        self.composition.as_ref().map(|edit| edit.marked.clone())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CandidateWindowAlignment {
    #[default]
    Default,
    BottomEdge,
}

/// Results from a host-supplied spelling or input-method provider. Check the
/// revision and selection after awaiting, before displaying or applying them.
#[derive(Clone, Debug)]
pub struct LinguisticAlternatives {
    pub values: Vec<gpui::SharedString>,
    revision: u64,
    range: (usize, usize),
    source: String,
}
impl LinguisticAlternatives {
    pub fn check_current(&self, input: &TextInputState) -> bool {
        !input.secure_input.get()
            && !input.scope.borrow().is_sensitive()
            && !input.is_composing()
            && input.revision() == self.revision
            && input.selection() == self.range
            && input.selected_text() == self.source
    }
}
impl TextInputState {
    pub fn get_linguistic_alternatives_async<P, F>(
        &self,
        provider: P,
    ) -> impl std::future::Future<Output = Option<LinguisticAlternatives>> + use<P, F>
    where
        P: FnOnce(String) -> F,
        F: std::future::Future<Output = Vec<gpui::SharedString>>,
    {
        let source = (!self.secure_input.get()
            && !self.scope.borrow().is_sensitive()
            && !self.is_composing()
            && self.has_selection())
        .then(|| self.selected_text().to_owned());
        let revision = self.revision();
        let range = self.selection();
        let work = source.clone().map(provider);
        async move {
            let values = work?.await;
            Some(LinguisticAlternatives {
                values,
                revision,
                range,
                source: source?,
            })
        }
    }
    pub fn candidate_window_bounds(&self) -> Option<Bounds<Pixels>> {
        self.local_candidates.bounds.get().or(self.candidate_bounds)
    }
    /// Report the actual native candidate window bounds from a platform
    /// integration, in logical window coordinates. None denotes dismissal.
    pub fn report_candidate_window_bounds(
        &mut self,
        bounds: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.candidate_bounds != bounds {
            self.candidate_bounds = bounds;
            cx.notify();
            window.refresh();
        }
    }
    /// Whether this editor asked the platform for its software keyboard.
    /// The platform can still decline a request.
    pub fn virtual_keyboard_requested(&self) -> bool {
        self.keyboard_requested.get()
    }
    pub(crate) fn pointer_activate(&self, w: &Window) {
        if self.focus_handle.is_focused(w) {
            self.keyboard_requested.set(true);
            w.request_virtual_keyboard();
        } else {
            self.pointer_focus.set(true);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharacterCasing {
    #[default]
    Normal,
    Lower,
    Upper,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextComposition {
    Started,
    Changed(String),
    Ended,
}

type Changed = Rc<dyn Fn(String, &mut Window, &mut App)>;
type CompositionCallback = Rc<dyn Fn(TextComposition, &mut Window, &mut App)>;
type SelectionCallback = Rc<dyn Fn(Range<usize>, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub(crate) struct EditOptions {
    pub dictionary: Option<super::TextDictionary>,
    pub spell_check: Option<bool>,
    pub prediction: Option<bool>,
    pub prevent_keyboard: bool,
    pub candidate_alignment: CandidateWindowAlignment,
    pub max_length: Option<usize>,
    pub password: bool,
    pub readonly: bool,
    pub accepts_return: bool,
    pub casing: CharacterCasing,
    pub scope: super::InputScope,
    pub action: Option<gpui::TextInputAction>,
    pub changed: Option<Changed>,
    pub before: Option<TextFilter>,
    pub selection_changed: Option<SelectionCallback>,
    pub composing: Option<CompositionCallback>,
    pub paste: Option<TextFilter>,
    pub copying: Option<TextFilter>,
    pub cutting: Option<TextFilter>,
    pub selecting: Option<Rc<dyn Fn(Range<usize>) -> bool>>,
    pub wrap: bool,
    pub rich: bool,
}

/// Native input adapter for custom controls built on TextInputState.
#[derive(Clone)]
pub struct TextInputHandler {
    pub(super) state: Entity<TextInputState>,
    bounds: Bounds<Pixels>,
    pub(crate) options: EditOptions,
    pub(crate) layout: Rc<std::cell::RefCell<Option<super::layout::InputLayout>>>,
}

impl TextInputHandler {
    pub fn new(state: Entity<TextInputState>, bounds: Bounds<Pixels>) -> Self {
        Self {
            state,
            bounds,
            options: EditOptions::default(),
            layout: Default::default(),
        }
    }
    pub fn input_scope(mut self, scope: impl Into<super::InputScope>) -> Self {
        self.options.scope = scope.into();
        self
    }
    pub fn spell_check_enabled(mut self, enabled: bool) -> Self {
        self.options.spell_check = Some(enabled);
        self
    }
    pub fn text_prediction_enabled(mut self, enabled: bool) -> Self {
        self.options.prediction = Some(enabled);
        self
    }
    pub fn desired_candidate_window_alignment(mut self, value: CandidateWindowAlignment) -> Self {
        self.options.candidate_alignment = value;
        self
    }
    pub fn max_length(mut self, limit: usize) -> Self {
        self.options.max_length = Some(limit);
        self
    }
    pub fn password(mut self, secure: bool) -> Self {
        self.options.password = secure;
        self
    }
    pub fn readonly(mut self, readonly: bool) -> Self {
        self.options.readonly = readonly;
        self
    }
    pub fn accepts_return(mut self, allow: bool) -> Self {
        self.options.accepts_return = allow;
        self
    }
    pub fn on_change(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.options.changed = Some(Rc::new(f));
        self
    }
    pub fn before_text_changing(mut self, f: impl Fn(&str) -> bool + 'static) -> Self {
        self.options.before = Some(Rc::new(f));
        self
    }
    pub(crate) fn register(mut self, bounds: Bounds<Pixels>, w: &mut Window, cx: &mut App) {
        self.bounds = bounds;
        self.state
            .read(cx)
            .layout
            .replace(Rc::downgrade(&self.layout));
        let input = self.state.read(cx);
        input.secure_input.set(self.options.password);
        let focus = input.focus_handle(cx);
        let active = focus.is_focused(w) && !self.options.readonly;
        let scope = self.options.scope.effective(self.options.password);
        let changed = input.scope.replace(scope.clone()) != scope;
        let focus_changed = input.input_focus.replace(active) != active;
        if focus_changed {
            let pointer = input.pointer_focus.replace(false);
            let show = active && (pointer || !self.options.prevent_keyboard);
            input.keyboard_requested.set(show);
            if show {
                w.request_virtual_keyboard();
            } else if active {
                w.dismiss_virtual_keyboard();
            }
        }
        if active && (changed || focus_changed) {
            super::InputScopeHandler::notify(scope, w, cx);
        }
        w.handle_input(&focus, self, cx);
    }
    fn compose(&self, event: TextComposition, w: &mut Window, cx: &mut App) {
        if let Some(cb) = &self.options.composing {
            cb(event, w, cx)
        }
    }
    pub(crate) fn select_with(
        &self,
        w: &mut Window,
        cx: &mut App,
        change: impl FnOnce(&mut TextInputState, &mut gpui::Context<TextInputState>),
    ) {
        if self.state.read(cx).is_composing() {
            self.commit(None, "", false, w, cx);
        }
        let s = self.state.read(cx);
        let before = s.selection_raw();
        let old = s.text.clone();
        self.state.update(cx, |s, cx| {
            change(s, cx);
            self.check_selection(s, before);
        });
        self.notify(old, before, w, cx);
    }
    fn check_selection(&self, s: &mut TextInputState, before: (usize, usize)) {
        if self.options.rich && !s.suggest_tokens().is_empty() {
            s.select_whole_tokens(before);
        }
        if let Some(guard) = &self.options.selecting
            && s.selection_raw() != before
        {
            let (a, b) = s.selection();
            if !guard(units(&s.text, a..b)) {
                s.selection_start = s.snap_boundary(before.0);
                s.selection_end = s.snap_boundary(before.1);
                s.cursor = s.selection_end;
            }
        }
    }
    fn notify(&self, old: String, old_selection: (usize, usize), w: &mut Window, cx: &mut App) {
        let s = self.state.read(cx);
        let fh = s.focus_handle(cx);
        let changed = old != s.text;
        let selection = s.selection_raw();
        let (i, j) = s.selection();
        let range = units(&s.text, i..j);
        if changed {
            w.notify_text_input_changed(&fh);
            if let Some(cb) = &self.options.changed {
                cb(s.text.clone(), w, cx);
            }
        }
        if old_selection != selection {
            w.notify_text_selection_changed(&fh);
            if let Some(cb) = &self.options.selection_changed {
                cb(range, w, cx);
            }
        }
        w.refresh();
    }

    pub(crate) fn accept_prediction(&self, suffix: &str, w: &mut Window, cx: &mut App) {
        let input = self.state.read(cx);
        if !self.options.password
            && !self.options.scope.is_sensitive()
            && !self.options.readonly
            && !input.is_composing()
            && input.cursor() == input.text().len()
            && !input.has_selection()
            && self
                .options
                .dictionary
                .as_ref()
                .and_then(|d| d.predict(input.text()))
                .as_deref()
                == Some(suffix)
        {
            self.commit(None, suffix, true, w, cx);
        }
    }

    pub(super) fn commit(
        &self,
        range: Option<Range<usize>>,
        text: &str,
        pasting: bool,
        w: &mut Window,
        cx: &mut App,
    ) {
        if self.options.readonly {
            return;
        }
        let was_marked = self.state.read(cx).is_composing();
        // Windows can send a second empty result after Escape has already
        // restored the original selection. Only an explicit range is a delete.
        if text.is_empty() && range.is_none() && !was_marked {
            return;
        }
        let mut clean = if self.options.accepts_return && !self.options.password {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.replace(['\r', '\n'], "")
        };
        clean.retain(|ch| ch == '\n' || !ch.is_control());
        clean = match self.options.casing {
            CharacterCasing::Normal => clean,
            CharacterCasing::Upper => clean.to_uppercase(),
            CharacterCasing::Lower => clean.to_lowercase(),
        };
        let (old, selection) = self.state.update(cx, |s, cx| {
            let original = s.restore_preedit();
            let old = s.text.clone();
            let selection = s.selection_raw();
            let (i, j) = s.selection();
            let target = original
                .or_else(|| range.map(|r| bytes(&old, r)))
                .unwrap_or(i..j);
            let target = if self.options.rich {
                s.whole_tokens(target)
            } else {
                target
            };
            // Empty composition results cancel preedit on Windows. Deleting an
            // explicit range is a different command and is handled below.
            if clean.is_empty() && (was_marked || !text.is_empty() || pasting) {
                cx.notify();
                return (old, selection);
            }
            s.selection_start = target.start;
            s.selection_end = target.end;
            let inserted = s.clamp_insert_for_max_len(&clean, self.options.max_length);
            let mut proposed = old.clone();
            proposed.replace_range(target.clone(), inserted);
            if (!clean.is_empty() && inserted.is_empty())
                || self.options.before.as_ref().is_some_and(|f| !f(&proposed))
            {
                (s.selection_start, s.selection_end) = selection;
                cx.notify();
                return (old, selection);
            }
            if pasting || was_marked || !target.is_empty() {
                s.push_undo_snapshot();
                s.last_op_was_typing = false;
            } else {
                s.prepare_typing_undo(inserted == " ");
            }
            s.formats
                .replace(target.clone(), inserted.len(), s.insertion_format.clone());
            s.peek_allowed |= old.is_empty() && !inserted.is_empty();
            s.text = proposed;
            s.set_cursor(target.start + inserted.len(), false);
            if !s.last_op_was_typing {
                s.commit_pending_undo();
            }
            if s.text != old {
                s.changed(cx);
            }
            cx.notify();
            (old, selection)
        });
        if was_marked {
            self.compose(TextComposition::Ended, w, cx);
        }
        self.notify(old, selection, w, cx);
    }

    /// Printable characters arrive through the platform input handler. Only
    /// process navigation, control keys and explicit editing commands here.
    pub fn key_down(&mut self, ev: &KeyDownEvent, w: &mut Window, cx: &mut App) {
        let ks = &ev.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let s = self.state.read(cx);
        if s.is_composing() {
            if ks.key == "escape" {
                self.commit(None, "", false, w, cx);
            }
            return;
        }
        if self.options.rich
            && !self.options.readonly
            && ctrl
            && matches!(ks.key.as_str(), "b" | "i" | "u")
        {
            self.state.update(cx, |s, cx| {
                let mut format = s
                    .insertion_format
                    .clone()
                    .unwrap_or_else(|| s.format_at(s.selection_start()));
                match ks.key.as_str() {
                    "b" => {
                        format.weight = if format.weight == Some(gpui::FontWeight::BOLD) {
                            None
                        } else {
                            Some(gpui::FontWeight::BOLD)
                        }
                    }
                    "i" => format.italic = !format.italic,
                    _ => format.underline = !format.underline,
                }
                s.format_selection(format, cx);
            });
            cx.stop_propagation();
            w.refresh();
            return;
        }
        if ctrl && matches!(ks.key.as_str(), "c" | "x") {
            if self.options.password {
                return;
            }
            let guard = if ks.key == "x" {
                &self.options.cutting
            } else {
                &self.options.copying
            };
            if guard.as_ref().is_some_and(|f| !f(s.selected_text())) {
                return;
            }
        }
        if !ctrl
            && (self.options.accepts_return
                || self.options.wrap
                || matches!(ks.key.as_str(), "left" | "right"))
            && let Some(pos) = self
                .layout
                .borrow()
                .as_ref()
                .and_then(|l| l.move_cursor(s.cursor(), &ks.key))
        {
            self.select_with(w, cx, |s, cx| {
                s.commit_pending_undo();
                s.last_op_was_typing = false;
                s.set_cursor(pos, ks.modifiers.shift);
                cx.notify();
            });
            cx.stop_propagation();
            return;
        }
        if ctrl && ks.key == "v" {
            if let Some(item) = cx.read_from_clipboard() {
                self.paste(item, w, cx);
            }
            return;
        }
        if ks.key == "enter" && self.options.accepts_return && !self.options.password {
            self.commit(None, "\n", false, w, cx);
            cx.stop_propagation();
            return;
        }
        if !ctrl
            && ks.key_char.is_some()
            && !matches!(
                ks.key.as_str(),
                "backspace"
                    | "delete"
                    | "enter"
                    | "home"
                    | "end"
                    | "left"
                    | "right"
                    | "up"
                    | "down"
            )
        {
            return;
        }
        let old = s.text.clone();
        let selection = s.selection_raw();
        if let Some(before) = &self.options.before {
            let (mut a, mut b) = s.selection();
            let next = match ks.key.as_str() {
                "backspace" | "delete" | "x" if ks.key != "x" || ctrl => {
                    if a == b && ks.key == "backspace" {
                        a = if ctrl {
                            super::word_start(&old, a)
                        } else {
                            super::utf8_prev(&old, a)
                        }
                    }
                    if a == b && ks.key == "delete" {
                        b = if ctrl {
                            super::word_end(&old, b)
                        } else {
                            super::utf8_next(&old, b)
                        }
                    }
                    let cut = s.whole_tokens(a..b);
                    Some(format!("{}{}", &old[..cut.start], &old[cut.end..]))
                }
                "z" if ctrl && !ks.modifiers.shift => s
                    .pending_edit
                    .as_ref()
                    .map(|e| e.text.clone())
                    .or_else(|| s.undo_stack.back().map(|e| e.before_text.clone())),
                "y" | "z" if ctrl => s.redo_stack.back().map(|e| e.after_text.clone()),
                _ => None,
            };
            if next.as_ref().is_some_and(|new| !before(new)) {
                return;
            }
        }
        self.state.update(cx, |s, cx| {
            s.handle_key_down_ex(
                ev,
                self.options.readonly,
                self.options.password,
                self.options.max_length,
                w,
                cx,
            );
            if old == s.text {
                self.check_selection(s, selection);
            }
        });
        self.notify(old, selection, w, cx);
    }
}

impl InputHandler for TextInputHandler {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<UTF16Selection> {
        let s = self.state.read(cx);
        let (i, j) = s.selection();
        Some(UTF16Selection {
            range: units(&s.text, i..j),
            reversed: s.selection_start > s.selection_end,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut App) {
        let state = self.state.read(cx);
        let old = state.text.clone();
        let sel = state.selection_raw();
        self.state.update(cx, |s, cx| {
            let range = bytes(&s.text, r);
            s.selection_start = range.start;
            s.selection_end = range.end;
            s.cursor = range.end;
            cx.notify()
        });
        self.notify(old, sel, w, cx);
    }
    fn text_length_utf16(&mut self, _: &mut Window, cx: &mut App) -> Option<usize> {
        Some(self.state.read(cx).text.encode_utf16().count())
    }
    fn marked_text_range(&mut self, _: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        let s = self.state.read(cx);
        Some(units(&s.text, s.composition_range()?))
    }
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        if self.options.password {
            return None;
        }
        let s = &self.state.read(cx).text;
        let range = bytes(s, r);
        *adjusted = Some(units(s, range.clone()));
        Some(s[range].to_owned())
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.commit(r, text, false, w, cx);
    }
    fn paste(&mut self, item: ClipboardItem, w: &mut Window, cx: &mut App) {
        if let Some(text) = item.text()
            && self.options.paste.as_ref().is_none_or(|f| f(&text))
        {
            self.commit(None, &text, true, w, cx);
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut App,
    ) {
        if self.options.readonly {
            return;
        }
        if text.is_empty() {
            if self.state.read(cx).is_composing() {
                self.commit(None, "", false, w, cx);
            }
            return;
        }
        let started = self.state.update(cx, |s, cx| {
            s.dragging = false;
            let prev = s.restore_preedit();
            let started = prev.is_none();
            if started {
                s.commit_pending_undo();
                s.last_op_was_typing = false;
            }
            let (i, j) = s.selection();
            let replaced = prev
                .or_else(|| r.map(|v| bytes(&s.text, v)))
                .unwrap_or(i..j);
            let marked = replaced.start..replaced.start + text.len();
            let original = PendingEdit {
                peek_allowed: s.peek_allowed,
                formats: s.formats.clone(),
                text: s.text.clone(),
                sel_start: s.selection_start,
                sel_end: s.selection_end,
            };
            s.formats
                .replace(replaced.clone(), text.len(), s.insertion_format.clone());
            s.text.replace_range(replaced.clone(), text);
            let sel = selected
                .map(|v| bytes(text, v))
                .unwrap_or(text.len()..text.len());
            s.selection_start = marked.start + sel.start;
            s.selection_end = marked.start + sel.end;
            s.cursor = s.selection_end;
            s.local_candidates.selected.set(0);
            s.composition = Some(Composition {
                original,
                marked,
                replaced,
            });
            cx.notify();
            started
        });
        if started {
            self.compose(TextComposition::Started, w, cx);
        }
        if !self.options.password {
            self.compose(TextComposition::Changed(text.into()), w, cx);
        }
        w.refresh();
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut App) {
        let s = self.state.read(cx);
        if let Some(mark) = s.composition_range() {
            let text = s.text[mark].to_string();
            self.commit(None, &text, false, w, cx);
        }
    }
    fn element_bounds(&mut self, _: &mut Window, _: &mut App) -> Option<Bounds<Pixels>> {
        Some(self.bounds)
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        w: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let s = self.state.read(cx);
        let r = bytes(&s.text, r);
        if let Some(layout) = self.layout.borrow().as_ref() {
            let mut bounds = layout.bounds(r.clone());
            if r.is_empty()
                && self.options.candidate_alignment == CandidateWindowAlignment::BottomEdge
            {
                bounds.origin.y = self.bounds.bottom() - bounds.size.height;
            }
            return Some(bounds);
        }
        let display = if self.options.password {
            pb_build_mask(&s.text)
        } else {
            s.text.clone()
        };
        let index = |i| {
            if self.options.password {
                pb_original_offset_to_mask(&s.text, i)
            } else {
                i
            }
        };
        let line = shape_input_line(w, &display, TB_FONT_SIZE, gpui::black());
        let start = line.x_for_index(index(r.start));
        let end = line.x_for_index(index(r.end));
        let x = self.bounds.left() + start - px(s.scroll_offset_x());
        Some(Bounds::new(
            point(
                x,
                if r.is_empty()
                    && self.options.candidate_alignment == CandidateWindowAlignment::BottomEdge
                {
                    self.bounds.bottom() - px(TB_LINE_HEIGHT)
                } else {
                    self.bounds.center().y - px(TB_LINE_HEIGHT / 2.)
                },
            ),
            size((end - start).max(px(1.)), px(TB_LINE_HEIGHT)),
        ))
    }
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        w: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        let s = self.state.read(cx);
        if let Some(layout) = self.layout.borrow().as_ref() {
            return Some(
                s.text[..s.snap_boundary(layout.hit(point))]
                    .encode_utf16()
                    .count(),
            );
        }
        let i = hit_test_input_x(
            w,
            self.bounds.left().into(),
            s.scroll_offset_x(),
            point.x.into(),
            &s.text,
            self.options.password,
        );
        Some(s.text[..i].encode_utf16().count())
    }
    fn accepts_text_input(&mut self, _: &mut Window, _: &mut App) -> bool {
        !self.options.readonly
    }
    fn text_input_configuration(&mut self, _: &mut Window, _: &mut App) -> TextInputConfiguration {
        let scope = self.options.scope.effective(self.options.password);
        let mut config = scope.configuration();
        // GPUI has one flag for the two suggestion sources. Explicit
        // preferences override scope defaults. Secure scopes never opt in.
        if !scope.is_sensitive() {
            match (self.options.spell_check, self.options.prediction) {
                (None, None) => {}
                (a, b) => config.suggestions = a.unwrap_or(false) || b.unwrap_or(false),
            }
            if self.options.spell_check == Some(false) {
                config.autocorrect = false;
            }
        }
        if let Some(action) = self.options.action {
            config.input_action = action;
        }
        config
    }
}
