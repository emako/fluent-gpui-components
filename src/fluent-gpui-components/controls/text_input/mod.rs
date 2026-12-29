pub(crate) mod candidates;
mod scope;
pub use scope::{InputScope, InputScopeHandler};
mod proofing;
pub use proofing::TextDictionary;
mod menu;
pub(crate) use menu::EditMenu;
pub use menu::{TextCommandBarFlyout, TextEditCommand};
mod format;
pub(crate) mod layout;
use format::Formats;
pub use format::TextFormat;
pub(crate) use format::next_token_id;
mod native;
pub use native::*;
use std::collections::VecDeque;

use std::time::{Duration, Instant};

use gpui::{
    App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Window,
};

// Exact WinUI 3 / `vendor/fluxent` TextBox constants
// (`tb_internal.h:14-15`, `pb_mask.c:3, 23-25`).
pub const TB_UNDO_MAX: usize = 50;
pub const TB_TYPING_MERGE_MS: u64 = 1000;
/// WinUI 3 password mask glyph (`U+25CF` Black Circle, `0xE2 0x97 0x8F` in `pb_mask.c:23-25`).
pub const PB_MASK_CHAR: char = '\u{25CF}';
pub const PB_MASK_UTF8_LEN: usize = 3;

/// Events emitted by `TextInputState`.
#[derive(Clone, Debug)]
pub enum TextInputEvent {
    Changed(String),
    Submit(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordClass {
    Word,
    Space,
    Punct,
}

#[inline]
fn word_class(b: u8) -> WordClass {
    match b {
        b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c => WordClass::Space,
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | 0x80..=0xff => WordClass::Word,
        _ => WordClass::Punct,
    }
}

/// Exact port of `tb_buffer_utf8_prev` (`tb_buffer.c:53-60`).
pub(crate) fn utf8_prev(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    if p == 0 {
        return 0;
    }
    p -= 1;
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

/// Exact port of `tb_buffer_utf8_next` (`tb_buffer.c:133-139`).
pub(crate) fn utf8_next(s: &str, pos: usize) -> usize {
    let len = s.len();
    if pos >= len {
        return len;
    }
    let mut p = pos + 1;
    while p < len && !s.is_char_boundary(p) {
        p += 1;
    }
    p
}

/// Exact port of `tb_buffer_word_start` (`tb_buffer.c:228-248`).
pub(crate) fn word_start(s: &str, pos: usize) -> usize {
    let bytes = s.as_bytes();
    let mut p = pos.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    if p == 0 {
        return 0;
    }
    while p > 0 {
        let pp = utf8_prev(s, p);
        if word_class(bytes[pp]) != WordClass::Space {
            break;
        }
        p = pp;
    }
    if p == 0 {
        return 0;
    }
    let first = utf8_prev(s, p);
    let target = word_class(bytes[first]);
    while p > 0 {
        let pp = utf8_prev(s, p);
        if word_class(bytes[pp]) != target {
            break;
        }
        p = pp;
    }
    p
}

/// Exact port of `tb_buffer_word_end` (`tb_buffer.c:250-259`).
pub(crate) fn word_end(s: &str, pos: usize) -> usize {
    let bytes = s.as_bytes();
    let len = s.len();
    let mut p = pos.min(len);
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    if p >= len {
        return len;
    }
    let target = word_class(bytes[p]);
    while p < len && word_class(bytes[p]) == target {
        p = utf8_next(s, p);
    }
    if target == WordClass::Space {
        return p;
    }
    while p < len && word_class(bytes[p]) == WordClass::Space {
        p = utf8_next(s, p);
    }
    p
}

/// Exact port of `pb_build_mask` (`pb_mask.c:29-36`).
pub(crate) fn pb_build_mask(src: &str) -> String {
    let count = src.chars().count();
    let mut out = String::with_capacity(count * PB_MASK_UTF8_LEN);
    for _ in 0..count {
        out.push(PB_MASK_CHAR);
    }
    out
}

/// Exact port of `pb_original_offset_to_mask` (`pb_mask.c:46-48`).
pub(crate) fn pb_original_offset_to_mask(original: &str, original_byte_offset: usize) -> usize {
    let mut limit = original_byte_offset.min(original.len());
    while limit > 0 && !original.is_char_boundary(limit) {
        limit -= 1;
    }
    original[..limit].chars().count() * PB_MASK_UTF8_LEN
}

/// Exact port of `pb_mask_offset_to_original` (`pb_mask.c:38-44`).
pub(crate) fn pb_mask_offset_to_original(original: &str, mask_byte_offset: usize) -> usize {
    let target_cp = mask_byte_offset / PB_MASK_UTF8_LEN;
    match original.char_indices().nth(target_cp) {
        Some((idx, _)) => idx,
        None => original.len(),
    }
}

/// Exact port of `tb_scroll_axis_into_view` + `tb_clamp_scroll` (`tb_scroll.c:284-334`).
pub(crate) fn scroll_x_into_view(
    caret_x: f32,
    text_width: f32,
    visible_w: f32,
    current_offset: f32,
) -> f32 {
    if visible_w <= 0.0 {
        return 0.0;
    }
    let mut off = current_offset;
    if caret_x - off < 0.0 {
        off = caret_x;
    } else if caret_x - off > visible_w {
        off = caret_x - visible_w;
    }
    let max_x = (text_width - visible_w).max(0.0);
    off.clamp(0.0, max_x)
}

#[derive(Clone, Debug)]
struct UndoEntry {
    before_peek: bool,
    after_peek: bool,
    before_text: String,
    before_formats: Formats,
    after_formats: Formats,
    before_sel_start: usize,
    before_sel_end: usize,
    after_text: String,
    after_sel_start: usize,
    after_sel_end: usize,
}

#[derive(Clone, Debug)]
struct PendingEdit {
    peek_allowed: bool,
    formats: Formats,
    text: String,
    sel_start: usize,
    sel_end: usize,
}

/// Pure-Rust GPUI `Entity` backing `TextBox`, `PasswordBox`, `NumberBox`, and `AutoSuggestBox`,
/// ported 1-to-1 from `vendor/fluxent/src/controls/textbox/{tb_buffer,tb_undo,tb_input,tb_clipboard,pb_mask}.c`.
pub struct TextInputState {
    input_focus: std::cell::Cell<bool>,
    scope: std::cell::RefCell<InputScope>,
    pointer_focus: std::cell::Cell<bool>,
    keyboard_requested: std::cell::Cell<bool>,
    secure_input: std::cell::Cell<bool>,
    local_candidates: candidates::LocalWindow,
    candidate_bounds: Option<gpui::Bounds<gpui::Pixels>>,
    layout: std::cell::RefCell<std::rc::Weak<std::cell::RefCell<Option<layout::InputLayout>>>>,
    formats: Formats,
    insertion_format: Option<TextFormat>,
    revision: u64,
    text: String,
    cursor: usize,
    selection_start: usize,
    selection_end: usize,
    scroll_offset_x: f32,
    dragging: bool,
    drag_anchor: usize,
    focus_handle: FocusHandle,
    password_revealed: bool,
    peek_allowed: bool,
    composition: Option<native::Composition>,
    undo_stack: VecDeque<UndoEntry>,
    redo_stack: VecDeque<UndoEntry>,
    pending_edit: Option<PendingEdit>,
    last_typing_time: Option<Instant>,
    last_op_was_typing: bool,
}

impl EventEmitter<TextInputEvent> for TextInputState {}

impl Focusable for TextInputState {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInputState {
    pub fn new(initial: impl Into<String>, cx: &mut Context<Self>) -> Self {
        let text = initial.into();
        let len = text.len();
        Self {
            layout: Default::default(),
            input_focus: Default::default(),
            scope: Default::default(),
            pointer_focus: Default::default(),
            keyboard_requested: Default::default(),
            secure_input: Default::default(),
            local_candidates: Default::default(),
            candidate_bounds: None,
            text,
            formats: Formats::default(),
            insertion_format: None,
            revision: 0,
            cursor: len,
            selection_start: len,
            selection_end: len,
            scroll_offset_x: 0.0,
            dragging: false,
            drag_anchor: len,
            focus_handle: cx.focus_handle(),
            password_revealed: false,
            peek_allowed: len == 0,
            composition: None,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            pending_edit: None,
            last_typing_time: None,
            last_op_was_typing: false,
        }
    }

    pub(crate) fn set_secure_input(&self, value: bool) {
        self.secure_input.set(value);
    }
    pub fn input_scope(&self) -> InputScope {
        self.scope.borrow().clone()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.dragging = false;
        self.revision = self.revision.wrapping_add(1);
        if self.text.is_empty() {
            self.password_revealed = false;
        }
        cx.emit(TextInputEvent::Changed(self.text.clone()));
    }
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor.min(self.text.len())
    }

    /// Returns ordered `(min, max)` UTF-8 byte offsets of the current selection.
    pub fn selection(&self) -> (usize, usize) {
        let s = self.selection_start.min(self.text.len());
        let e = self.selection_end.min(self.text.len());
        if s <= e { (s, e) } else { (e, s) }
    }

    pub fn selection_raw(&self) -> (usize, usize) {
        (
            self.selection_start.min(self.text.len()),
            self.selection_end.min(self.text.len()),
        )
    }

    pub fn has_selection(&self) -> bool {
        self.selection_start != self.selection_end
    }

    pub fn scroll_offset_x(&self) -> f32 {
        self.scroll_offset_x
    }

    pub fn set_scroll_offset_x(&mut self, offset: f32) {
        self.scroll_offset_x = offset.max(0.0);
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Select a range in UTF-16 units. An index inside a surrogate pair snaps
    /// to the beginning of that scalar. The existing selection() returns bytes.
    pub fn select(&mut self, start: usize, length: usize, cx: &mut Context<Self>) {
        let before = self.selection_raw();
        self.cancel_composition();
        self.commit_pending_undo();
        self.last_op_was_typing = false;
        self.insertion_format = None;
        self.selection_start = native::byte_index(&self.text, start);
        self.selection_end = native::byte_index(&self.text, start.saturating_add(length));
        self.cursor = self.selection_end;
        self.select_whole_tokens(before);
        self.dragging = false;
        cx.notify();
    }

    pub fn selected_text(&self) -> &str {
        let (s, e) = self.selection();
        &self.text[s..e]
    }
    /// Return a window-relative caret rectangle in the most recently painted
    /// TextBox. Indices use UTF-16. A trailing edge follows the entire scalar.
    pub fn get_rect_from_character_index(
        &self,
        index: usize,
        trailing: bool,
    ) -> Option<gpui::Bounds<gpui::Pixels>> {
        let layout = self.layout.borrow().upgrade()?;
        if index > self.text.encode_utf16().count() {
            return None;
        }
        let i = native::byte_index(&self.text, index);
        let i = if trailing {
            utf8_next(&self.text, i)
        } else {
            i
        };
        Some(layout.borrow().as_ref()?.bounds(i..i))
    }
    pub fn character_index_from_point(&self, point: gpui::Point<gpui::Pixels>) -> Option<usize> {
        let layout = self.layout.borrow().upgrade()?;
        let i = layout.borrow().as_ref()?.hit(point);
        Some(self.text[..self.snap_boundary(i)].encode_utf16().count())
    }

    pub fn selection_start(&self) -> usize {
        self.text[..self.selection().0].encode_utf16().count()
    }
    pub fn selection_length(&self) -> usize {
        self.selected_text().encode_utf16().count()
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
            || self
                .pending_edit
                .as_ref()
                .is_some_and(|e| e.text != self.text)
    }
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty() && self.pending_edit.is_none()
    }
    pub fn clear_undo_redo_history(&mut self) {
        self.pending_edit = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_op_was_typing = false;
    }
    pub fn set_selected_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.cancel_composition();
        self.push_undo_snapshot();
        self.last_op_was_typing = false;
        let (start, end) = self.selection();
        self.formats
            .replace(start..end, text.len(), self.insertion_format.clone());
        self.text.replace_range(start..end, text);
        self.set_cursor(start + text.len(), false);
        self.commit_pending_undo();
        self.changed(cx);
        cx.notify();
    }
    pub fn can_paste_clipboard_content(cx: &App) -> bool {
        cx.read_from_clipboard()
            .and_then(|c| c.text())
            .is_some_and(|s| !s.is_empty())
    }
    pub fn copy_selection_to_clipboard(&self, cx: &mut App) -> bool {
        if self.secure_input.get() || !self.has_selection() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.selected_text().to_string()));
        true
    }
    pub fn cut_selection_to_clipboard(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.copy_selection_to_clipboard(cx) {
            return false;
        }
        self.set_selected_text("", cx);
        true
    }
    pub fn paste_from_clipboard(
        &mut self,
        max_length: Option<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return false;
        };
        let clean = text.replace(['\r', '\n'], "");
        let insert = self.clamp_insert_for_max_len(&clean, max_length);
        if insert.is_empty() {
            return false;
        }
        self.peek_allowed |= self.text.is_empty();
        self.set_selected_text(insert, cx);
        true
    }
    pub fn can_peek_password(&self) -> bool {
        self.peek_allowed && !self.text.is_empty() && !self.is_composing()
    }
    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let text = text.into();
        self.cancel_composition();
        if self.text == text {
            return;
        }
        self.commit_pending_undo();
        self.composition = None;
        self.formats = Formats::default();
        self.insertion_format = None;
        self.text = text;
        self.peek_allowed = self.text.is_empty();
        self.password_revealed = false;
        let len = self.text.len();
        self.cursor = len;
        self.selection_start = len;
        self.selection_end = len;
        self.scroll_offset_x = 0.0;
        self.last_op_was_typing = false;
        self.changed(cx);
        cx.notify();
    }

    /// Replace text programmatically without emitting `TextInputEvent::Changed`
    /// (matches `tb_replace_text` / `asb_write_box` with `ignore_text = true`).
    pub fn set_text_silent(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.composition = None;
        self.formats = Formats::default();
        self.insertion_format = None;
        self.dragging = false;
        self.text = text.into();
        self.peek_allowed = self.text.is_empty();
        self.password_revealed = false;
        let len = self.text.len();
        self.cursor = len;
        self.selection_start = len;
        self.selection_end = len;
        self.scroll_offset_x = 0.0;
        self.last_op_was_typing = false;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.cancel_composition();
        self.password_revealed = false;
        if !self.text.is_empty() {
            self.push_undo_snapshot();
            self.last_op_was_typing = false;
            self.text.clear();
            self.formats = Formats::default();
            self.insertion_format = None;
            self.cursor = 0;
            self.selection_start = 0;
            self.selection_end = 0;
            self.scroll_offset_x = 0.0;
            self.commit_pending_undo();
            self.changed(cx);
            cx.notify();
        }
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection_start = 0;
        self.selection_end = self.text.len();
        self.cursor = self.text.len();
        self.dragging = false;
        cx.notify();
    }

    pub fn collapse_selection_to_cursor(&mut self, cx: &mut Context<Self>) {
        self.clamp_offsets();
        self.selection_start = self.cursor;
        self.selection_end = self.cursor;
        self.dragging = false;
        cx.notify();
    }

    pub fn is_password_revealed(&self) -> bool {
        self.password_revealed
    }

    pub fn set_password_revealed(&mut self, revealed: bool, cx: &mut Context<Self>) {
        if self.password_revealed != revealed {
            self.password_revealed = revealed;
            cx.notify();
        }
    }

    pub fn toggle_password_reveal(&mut self, cx: &mut Context<Self>) {
        self.password_revealed = !self.password_revealed;
        cx.notify();
    }

    /// Exact port of `tb_on_blur` (`tb_input.c:774-789`).
    pub fn on_blur(&mut self, cx: &mut Context<Self>) {
        self.cancel_composition();
        self.keyboard_requested.set(false);
        self.pointer_focus.set(false);
        self.input_focus.set(false);
        self.candidate_bounds = None;
        self.local_candidates.clear();
        self.commit_pending_undo();
        // A restored value is only eligible for peek within the same focus session.
        self.peek_allowed = false;
        for entry in self.undo_stack.iter_mut().chain(&mut self.redo_stack) {
            entry.before_peek = false;
            entry.after_peek = false;
        }
        self.clamp_offsets();
        self.selection_start = self.cursor;
        self.selection_end = self.cursor;
        self.dragging = false;
        self.insertion_format = None;
        self.password_revealed = false;
        cx.notify();
    }

    /// Exact port of `tb_apply_click_selection` (`tb_input.c:431-453`).
    pub fn pointer_down(
        &mut self,
        byte_pos: usize,
        click_count: usize,
        shift_held: bool,
        cx: &mut Context<Self>,
    ) {
        self.cancel_composition();
        self.commit_pending_undo();
        self.last_op_was_typing = false;
        self.insertion_format = None;
        let pos = self.snap_boundary(byte_pos);
        if click_count >= 3 {
            self.selection_start = 0;
            self.selection_end = self.text.len();
            self.cursor = self.text.len();
            self.dragging = false;
            cx.notify();
            return;
        }
        if click_count == 2 {
            let ws = word_start(&self.text, pos);
            let we = word_end(&self.text, pos);
            self.selection_start = ws;
            self.selection_end = we;
            self.cursor = we;
            self.dragging = false;
            cx.notify();
            return;
        }
        self.set_cursor(pos, shift_held);
        self.dragging = true;
        self.drag_anchor = self.selection_start;
        cx.notify();
    }

    /// Exact port of `tb_apply_pointer_position` during drag (`tb_input.c:318-326`).
    pub fn pointer_drag(&mut self, byte_pos: usize, cx: &mut Context<Self>) {
        if !self.dragging {
            return;
        }
        let pos = self.snap_boundary(byte_pos);
        if self.cursor != pos || self.selection_end != pos {
            self.selection_start = self.snap_boundary(self.drag_anchor);
            self.selection_end = pos;
            self.cursor = pos;
            cx.notify();
        }
    }

    pub fn pointer_finish(&mut self, cx: &mut Context<Self>) {
        if self.dragging {
            self.dragging = false;
            cx.notify();
        }
    }

    fn snap_boundary(&self, pos: usize) -> usize {
        let mut p = pos.min(self.text.len());
        while p > 0 && !self.text.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    pub(crate) fn restore_selection(&mut self, range: (usize, usize)) {
        self.selection_start = self.snap_boundary(range.0);
        self.selection_end = self.snap_boundary(range.1);
        self.cursor = self.selection_end;
    }
    fn clamp_offsets(&mut self) {
        self.cursor = self.snap_boundary(self.cursor);
        self.selection_start = self.snap_boundary(self.selection_start);
        self.selection_end = self.snap_boundary(self.selection_end);
    }

    fn set_cursor(&mut self, pos: usize, extend_selection: bool) {
        let pos = self.snap_boundary(pos);
        self.cursor = pos;
        if extend_selection {
            self.selection_end = pos;
        } else {
            self.selection_start = pos;
            self.selection_end = pos;
        }
    }

    fn delete_selection_internal(&mut self) -> bool {
        let (s, e) = self.selection();
        if s == e {
            return false;
        }
        self.formats.replace(s..e, 0, None);
        self.text.drain(s..e);
        self.cursor = s;
        self.selection_start = s;
        self.selection_end = s;
        true
    }

    fn push_undo_snapshot(&mut self) {
        self.commit_pending_undo();
        self.pending_edit = Some(PendingEdit {
            peek_allowed: self.peek_allowed,
            formats: self.formats.clone(),
            text: self.text.clone(),
            sel_start: self.selection_start,
            sel_end: self.selection_end,
        });
    }

    fn commit_pending_undo(&mut self) {
        let Some(pending) = self.pending_edit.take() else {
            return;
        };
        if pending.text == self.text && pending.formats == self.formats {
            return;
        }
        if self.undo_stack.len() >= TB_UNDO_MAX {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(UndoEntry {
            before_peek: pending.peek_allowed,
            after_peek: self.peek_allowed,
            before_formats: pending.formats,
            after_formats: self.formats.clone(),
            before_text: pending.text,
            before_sel_start: pending.sel_start,
            before_sel_end: pending.sel_end,
            after_text: self.text.clone(),
            after_sel_start: self.selection_start,
            after_sel_end: self.selection_end,
        });
        self.redo_stack.clear();
    }

    fn prepare_typing_undo(&mut self, is_space: bool) {
        let now = Instant::now();
        let can_merge = self.last_op_was_typing
            && self.pending_edit.is_some()
            && !self.has_selection()
            && !is_space
            && self.last_typing_time.is_some_and(|t| {
                now.saturating_duration_since(t) < Duration::from_millis(TB_TYPING_MERGE_MS)
            });
        if can_merge {
            self.last_typing_time = Some(now);
            return;
        }
        self.push_undo_snapshot();
        self.last_typing_time = Some(now);
        self.last_op_was_typing = true;
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        self.commit_pending_undo();
        let Some(entry) = self.undo_stack.pop_back() else {
            return false;
        };
        self.cancel_composition();
        self.formats = entry.before_formats.clone();
        self.insertion_format = None;
        self.text = entry.before_text.clone();
        self.peek_allowed = entry.before_peek;
        self.password_revealed = false;
        self.selection_start = entry.before_sel_start.min(self.text.len());
        self.selection_end = entry.before_sel_end.min(self.text.len());
        self.cursor = self.selection_end;
        self.last_op_was_typing = false;
        if self.redo_stack.len() >= TB_UNDO_MAX {
            self.redo_stack.pop_front();
        }
        self.redo_stack.push_back(entry);
        self.changed(cx);
        cx.notify();
        true
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        self.commit_pending_undo();
        let Some(entry) = self.redo_stack.pop_back() else {
            return false;
        };
        self.cancel_composition();
        self.formats = entry.after_formats.clone();
        self.insertion_format = None;
        self.text = entry.after_text.clone();
        self.peek_allowed = entry.after_peek;
        self.password_revealed = false;
        self.selection_start = entry.after_sel_start.min(self.text.len());
        self.selection_end = entry.after_sel_end.min(self.text.len());
        self.cursor = self.selection_end;
        self.last_op_was_typing = false;
        if self.undo_stack.len() >= TB_UNDO_MAX {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(entry);
        self.changed(cx);
        cx.notify();
        true
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_key_down_ex(event, false, false, None, window, cx);
    }

    /// Extended key handler supporting `readonly`, `masked_password` (blocks Copy/Cut),
    /// and `max_length` (UTF-16 units, zero is unlimited).
    pub fn handle_key_down_ex(
        &mut self,
        event: &KeyDownEvent,
        readonly: bool,
        masked_password: bool,
        max_length: Option<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clamp_offsets();
        if self.is_composing() {
            if event.keystroke.key == "escape" {
                self.cancel_composition();
                cx.notify();
            }
            return;
        }
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let shift = ks.modifiers.shift;
        if matches!(ks.key.as_str(), "left" | "right" | "home" | "end") {
            self.commit_pending_undo();
            self.last_op_was_typing = false;
        }

        if ctrl {
            match ks.key.as_str() {
                "z" => {
                    if !readonly {
                        if shift {
                            self.redo(cx);
                        } else {
                            self.undo(cx);
                        }
                    }
                    return;
                }
                "y" => {
                    if !readonly {
                        self.redo(cx);
                    }
                    return;
                }
                "a" => {
                    self.select_all(cx);
                    return;
                }
                "c" => {
                    if !masked_password {
                        self.copy_selection_to_clipboard(cx);
                    }
                    return;
                }
                "x" => {
                    if !readonly && !masked_password {
                        self.cut_selection_to_clipboard(cx);
                    }
                    return;
                }
                "v" => {
                    if !readonly {
                        self.paste_from_clipboard(max_length, cx);
                    }
                    return;
                }
                _ => {}
            }
        }

        match ks.key.as_str() {
            "backspace" => {
                if readonly {
                    return;
                }
                if self.has_selection() || self.cursor > 0 {
                    self.push_undo_snapshot();
                    self.last_op_was_typing = false;
                    if !self.delete_selection_internal() {
                        let prev = if ctrl {
                            word_start(&self.text, self.cursor)
                        } else {
                            utf8_prev(&self.text, self.cursor)
                        };
                        let cut = self.whole_tokens(prev..self.cursor);
                        self.formats.replace(cut.clone(), 0, None);
                        self.text.drain(cut.clone());
                        self.set_cursor(cut.start, false);
                    }
                    self.commit_pending_undo();
                    self.changed(cx);
                    cx.notify();
                }
            }
            "delete" => {
                if readonly {
                    return;
                }
                if self.has_selection() || self.cursor < self.text.len() {
                    self.push_undo_snapshot();
                    self.last_op_was_typing = false;
                    if !self.delete_selection_internal() {
                        let next = if ctrl {
                            word_end(&self.text, self.cursor)
                        } else {
                            utf8_next(&self.text, self.cursor)
                        };
                        let cut = self.whole_tokens(self.cursor..next);
                        self.formats.replace(cut.clone(), 0, None);
                        self.text.drain(cut.clone());
                        self.set_cursor(cut.start, false);
                    }
                    self.commit_pending_undo();
                    self.changed(cx);
                    cx.notify();
                }
            }
            "left" => {
                let next = if !shift && self.has_selection() && !ctrl {
                    self.selection().0
                } else if ctrl {
                    word_start(&self.text, self.cursor)
                } else {
                    utf8_prev(&self.text, self.cursor)
                };
                self.set_cursor(next, shift);
                cx.notify();
            }
            "right" => {
                let next = if !shift && self.has_selection() && !ctrl {
                    self.selection().1
                } else if ctrl {
                    word_end(&self.text, self.cursor)
                } else {
                    utf8_next(&self.text, self.cursor)
                };
                self.set_cursor(next, shift);
                cx.notify();
            }
            "home" => {
                self.set_cursor(0, shift);
                cx.notify();
            }
            "end" => {
                let len = self.text.len();
                self.set_cursor(len, shift);
                cx.notify();
            }
            "enter" => {
                self.commit_pending_undo();
                cx.emit(TextInputEvent::Submit(self.text.clone()));
                cx.notify();
            }
            _ => {
                if readonly {
                    return;
                }
                if let Some(ref ch) = ks.key_char {
                    if !ctrl
                        && !ks.modifiers.alt
                        && !ch.is_empty()
                        && !ch.chars().all(|c| c.is_control())
                    {
                        let clean = ch.replace(['\r', '\n', '\t'], "");
                        if clean.is_empty() {
                            return;
                        }
                        if self.clamp_insert_for_max_len(&clean, max_length) != clean {
                            return;
                        }
                        let is_space = clean == " ";
                        self.prepare_typing_undo(is_space);
                        self.peek_allowed |= self.text.is_empty();
                        self.delete_selection_internal();
                        self.formats.replace(
                            self.cursor..self.cursor,
                            clean.len(),
                            self.insertion_format.clone(),
                        );
                        self.text.insert_str(self.cursor, &clean);
                        let next = self.cursor + clean.len();
                        self.set_cursor(next, false);
                        self.changed(cx);
                        cx.notify();
                    }
                }
            }
        }
    }

    /// A zero limit means unlimited. Windows text services count UTF-16 units.
    fn clamp_insert_for_max_len<'a>(&self, s: &'a str, max_length: Option<usize>) -> &'a str {
        let Some(limit) = max_length.filter(|&v| v != 0) else {
            return s;
        };
        let (start, end) = self.selection();
        let outside =
            self.text[..start].encode_utf16().count() + self.text[end..].encode_utf16().count();
        let mut remaining = limit.saturating_sub(outside);
        for (i, ch) in s.char_indices() {
            if ch.len_utf16() > remaining {
                return &s[..i];
            }
            remaining -= ch.len_utf16();
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_boundaries_match_tb_buffer_c() {
        let s = "hello, world  foo_bar";
        assert_eq!(word_end(s, 0), 5); // "hello"
        assert_eq!(word_end(s, 5), 7); // ", "
        assert_eq!(word_end(s, 7), 14); // "world  "
        assert_eq!(word_end(s, 14), s.len()); // "foo_bar"

        assert_eq!(word_start(s, s.len()), 14);
        assert_eq!(word_start(s, 14), 7);
        assert_eq!(word_start(s, 7), 5);
        assert_eq!(word_start(s, 5), 0);
    }

    #[test]
    fn password_mask_offsets_round_trip_utf8() {
        let s = "a中🚀b";
        let masked = pb_build_mask(s);
        assert_eq!(masked, "●●●●");
        assert_eq!(masked.len(), 4 * PB_MASK_UTF8_LEN);

        for (orig_idx, _) in s.char_indices() {
            let m = pb_original_offset_to_mask(s, orig_idx);
            assert_eq!(pb_mask_offset_to_original(s, m), orig_idx);
        }
        let end_m = pb_original_offset_to_mask(s, s.len());
        assert_eq!(pb_mask_offset_to_original(s, end_m), s.len());
    }

    #[test]
    fn horizontal_scroll_keeps_caret_in_view_and_clamps() {
        assert_eq!(scroll_x_into_view(250.0, 400.0, 200.0, 0.0), 50.0);
        assert_eq!(scroll_x_into_view(30.0, 400.0, 200.0, 50.0), 30.0);
        assert_eq!(scroll_x_into_view(100.0, 180.0, 200.0, 80.0), 0.0);
    }
}
