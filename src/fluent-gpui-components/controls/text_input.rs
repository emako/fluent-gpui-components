use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    point, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_popup_position,
    eval_popup_menu_frame_directed, step_popup_open_progress, textbox_chrome_layer,
};
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

/// Events emitted by `TextInputState`.
#[derive(Clone, Debug)]
pub enum TextInputEvent {
    Changed(String),
    Submit(String),
}

/// Pure-Rust GPUI `Entity` backing `TextBox`, `PasswordBox`, `NumberBox`, and `AutoSuggestBox`.
pub struct TextInputState {
    text: String,
    cursor: usize,
    focus_handle: FocusHandle,
    password_revealed: bool,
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
        let cursor = text.len();
        Self {
            text,
            cursor,
            focus_handle: cx.focus_handle(),
            password_revealed: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.text = text.into();
        self.cursor = self.text.len();
        cx.emit(TextInputEvent::Changed(self.text.clone()));
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.text.is_empty() {
            self.text.clear();
            self.cursor = 0;
            cx.emit(TextInputEvent::Changed(String::new()));
            cx.notify();
        }
    }

    pub fn is_password_revealed(&self) -> bool {
        self.password_revealed
    }

    pub fn toggle_password_reveal(&mut self, cx: &mut Context<Self>) {
        self.password_revealed = !self.password_revealed;
        cx.notify();
    }

    fn clamp_cursor(&mut self) {
        self.cursor = self.cursor.min(self.text.len());
        while self.cursor > 0 && !self.text.is_char_boundary(self.cursor) {
            self.cursor -= 1;
        }
    }

    fn prev_char_boundary(&self, idx: usize) -> usize {
        if idx == 0 {
            return 0;
        }
        let mut i = idx - 1;
        while i > 0 && !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn next_char_boundary(&self, idx: usize) -> usize {
        if idx >= self.text.len() {
            return self.text.len();
        }
        let mut i = idx + 1;
        while i < self.text.len() && !self.text.is_char_boundary(i) {
            i += 1;
        }
        i
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clamp_cursor();
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;

        if ctrl {
            match ks.key.as_str() {
                "v" => {
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(pasted) = item.text() {
                            let clean = pasted.replace(['\r', '\n'], "");
                            self.text.insert_str(self.cursor, &clean);
                            self.cursor += clean.len();
                            cx.emit(TextInputEvent::Changed(self.text.clone()));
                            cx.notify();
                        }
                    }
                    return;
                }
                "c" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text.clone()));
                    return;
                }
                "x" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text.clone()));
                    self.clear(cx);
                    return;
                }
                "a" => {
                    self.cursor = self.text.len();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        match ks.key.as_str() {
            "backspace" => {
                if self.cursor > 0 {
                    let prev = self.prev_char_boundary(self.cursor);
                    self.text.drain(prev..self.cursor);
                    self.cursor = prev;
                    cx.emit(TextInputEvent::Changed(self.text.clone()));
                    cx.notify();
                }
            }
            "delete" => {
                if self.cursor < self.text.len() {
                    let next = self.next_char_boundary(self.cursor);
                    self.text.drain(self.cursor..next);
                    cx.emit(TextInputEvent::Changed(self.text.clone()));
                    cx.notify();
                }
            }
            "left" => {
                self.cursor = self.prev_char_boundary(self.cursor);
                cx.notify();
            }
            "right" => {
                self.cursor = self.next_char_boundary(self.cursor);
                cx.notify();
            }
            "home" => {
                self.cursor = 0;
                cx.notify();
            }
            "end" => {
                self.cursor = self.text.len();
                cx.notify();
            }
            "enter" => {
                cx.emit(TextInputEvent::Submit(self.text.clone()));
                cx.notify();
            }
            _ => {
                if let Some(ref ch) = ks.key_char {
                    if !ctrl && !ks.modifiers.alt && !ch.chars().all(|c| c.is_control()) {
                        self.text.insert_str(self.cursor, ch);
                        self.cursor += ch.len();
                        cx.emit(TextInputEvent::Changed(self.text.clone()));
                        cx.notify();
                    }
                }
            }
        }
    }
}

/// WinUI 3 `TextBox` control with bottom focus accent bar, clear button, header, and placeholder.
#[derive(IntoElement)]
pub struct TextBox {
    id: ElementId,
    state: Entity<TextInputState>,
    header: Option<SharedString>,
    placeholder: SharedString,
    leading_icon: Option<SharedString>,
    trailing_icon: Option<SharedString>,
    password: bool,
    enabled: bool,
    width: Option<f32>,
}

impl TextBox {
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            state,
            header: None,
            placeholder: SharedString::default(),
            leading_icon: None,
            trailing_icon: None,
            password: false,
            enabled: true,
            width: Some(280.0),
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn leading_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.leading_icon = Some(icon.into());
        self
    }

    pub fn trailing_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.trailing_icon = Some(icon.into());
        self
    }

    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn full_width(mut self) -> Self {
        self.width = None;
        self
    }
}

impl RenderOnce for TextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let state_read = self.state.read(cx);
        let focus_handle = state_read.focus_handle(cx);
        let is_focused = focus_handle.is_focused(window) && window.is_window_active();
        let raw_text = state_read.text().to_string();
        let cursor = state_read.cursor.min(raw_text.len());
        let revealed = state_read.is_password_revealed();
        let is_empty = raw_text.is_empty();
        let hovered = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .is_some_and(|c| c.hovered);

        let target_bg = if !self.enabled {
            colors.ctrl_fill_disabled
        } else if is_focused {
            colors.ctrl_fill_input_active
        } else if hovered {
            colors.ctrl_fill_secondary
        } else {
            colors.ctrl_fill_default
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);
        let text_primary = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let text_secondary = colors.text_secondary;
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;

        let display_text = if self.password && !revealed {
            "•".repeat(raw_text.chars().count())
        } else {
            raw_text.clone()
        };

        let caret_visible =
            FluentAnimator::step_caret_blink(key, is_focused && self.enabled, cursor, window, cx);
        let caret = || {
            div()
                .relative()
                .w(px(0.0))
                .h(px(16.0))
                .flex_shrink_0()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .w(px(1.5))
                        .h(px(16.0))
                        .bg(accent),
                )
        };

        let content_el = if is_empty {
            div()
                .relative()
                .flex_1()
                .flex()
                .items_center()
                .overflow_hidden()
                .children(caret_visible.then(caret))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_secondary)
                        .whitespace_nowrap()
                        .child(self.placeholder),
                )
        } else if self.password && !revealed {
            div()
                .flex_1()
                .flex()
                .items_center()
                .overflow_hidden()
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_primary)
                        .whitespace_nowrap()
                        .child(display_text),
                )
                .children(caret_visible.then(caret))
        } else {
            let safe_cursor = if raw_text.is_char_boundary(cursor) {
                cursor
            } else {
                raw_text.len()
            };
            let before = raw_text[..safe_cursor].to_string();
            let after = raw_text[safe_cursor..].to_string();
            div()
                .flex_1()
                .flex()
                .items_center()
                .overflow_hidden()
                .text_size(px(14.0))
                .text_color(text_primary)
                .whitespace_nowrap()
                .child(before)
                .children(caret_visible.then(caret))
                .child(after)
        };

        let state_for_key = self.state.clone();
        let state_for_focus = self.state.clone();
        let state_for_blur = self.state.clone();
        let state_for_clear = self.state.clone();
        let state_for_reveal = self.state.clone();

        let pad_r = if self.trailing_icon.is_some() {
            4.0
        } else {
            metrics::TEXTBOX_PAD_R
        };

        let mut field = div()
            .id(self.id)
            .relative()
            .h(px(32.0))
            .pl(px(metrics::TEXTBOX_PAD_L))
            .pr(px(pad_r))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                is_focused,
                colors,
            ));

        field = if let Some(w) = self.width {
            field.w(px(w))
        } else {
            field.w_full()
        };

        if self.enabled {
            field = field
                .track_focus(&focus_handle)
                .cursor_text()
                .on_hover(move |h, window, cx| FluentAnimator::set_hovered(key, *h, window, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                    let fh = state_for_focus.read(cx).focus_handle(cx);
                    window.focus(&fh, cx);
                })
                .on_mouse_down_out(move |_: &MouseDownEvent, window, cx| {
                    let fh = state_for_blur.read(cx).focus_handle(cx);
                    if fh.is_focused(window) {
                        window.blur(cx);
                    }
                })
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    state_for_key.update(cx, |s, cx| s.handle_key_down(ev, window, cx));
                });
        }

        if let Some(icon) = self.leading_icon {
            field = field.child(font_icon(icon).size(13.0).color(text_secondary));
        }

        field = field.child(content_el);

        if self.enabled && self.password && !is_empty {
            field = field.child(
                div()
                    .id(ElementId::Name(format!("{id_str}-reveal").into()))
                    .size(px(22.0))
                    .rounded(px(3.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, _, cx| {
                        state_for_reveal.update(cx, |s, cx| s.toggle_password_reveal(cx));
                    })
                    .child(
                        font_icon(if revealed { "Hide" } else { "RedEye" })
                            .size(12.0)
                            .color(text_secondary),
                    ),
            );
        } else if self.enabled && !is_empty && is_focused {
            field = field.child(
                div()
                    .id(ElementId::Name(format!("{id_str}-clear").into()))
                    .size(px(22.0))
                    .rounded(px(3.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, _, cx| {
                        state_for_clear.update(cx, |s, cx| s.clear(cx));
                    })
                    .child(font_icon("Close").size(10.0).color(text_secondary)),
            );
        }

        if let Some(icon) = self.trailing_icon {
            let mut trailing = div()
                .id(ElementId::Name(format!("{id_str}-trailing").into()))
                .w(px(30.0))
                .h(px(24.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(font_icon(icon).size(12.0).color(text_secondary));
            if self.enabled {
                trailing = trailing.cursor_pointer().hover(move |s| s.bg(hover_bg));
            }
            field = field.child(trailing);
        }

        if let Some(header) = self.header {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(text_primary)
                        .child(header),
                )
                .child(field)
                .into_any_element()
        } else {
            field.into_any_element()
        }
    }
}

pub fn text_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> TextBox {
    TextBox::new(id, state)
}

pub fn password_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> TextBox {
    TextBox::new(id, state).password(true)
}

/// WinUI 3 `NumberBox` with inline decrement/increment spin buttons and min/max clamping.
#[derive(IntoElement)]
pub struct NumberBox {
    id: ElementId,
    header: Option<SharedString>,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    precision: usize,
    enabled: bool,
    width: f32,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl NumberBox {
    pub fn new(id: impl Into<ElementId>, value: f64) -> Self {
        Self {
            id: id.into(),
            header: None,
            value,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: 1.0,
            precision: 0,
            enabled: true,
            width: 200.0,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub fn precision(mut self, precision: usize) -> Self {
        self.precision = precision;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for NumberBox {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let bg = if self.enabled {
            colors.ctrl_fill_default
        } else {
            colors.ctrl_fill_disabled
        };
        let fg = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let hover_bg = colors.subtle_fill_secondary;
        let active_bg = colors.subtle_fill_tertiary;
        let formatted = format!("{:.*}", self.precision, self.value);

        let dec_val = (self.value - self.step).clamp(self.min, self.max);
        let inc_val = (self.value + self.step).clamp(self.min, self.max);
        let dec_cb = self.on_change.clone();
        let inc_cb = self.on_change;

        let mut dec_btn = div()
            .id(ElementId::Name(format!("{id_str}-dec").into()))
            .size(px(28.0))
            .rounded(px(3.0))
            .flex()
            .items_center()
            .justify_center()
            .child(font_icon("ChevronDown").size(10.0).color(fg));

        let mut inc_btn = div()
            .id(ElementId::Name(format!("{id_str}-inc").into()))
            .size(px(28.0))
            .rounded(px(3.0))
            .flex()
            .items_center()
            .justify_center()
            .child(font_icon("ChevronUp").size(10.0).color(fg));

        if self.enabled {
            dec_btn = dec_btn
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg));
            inc_btn = inc_btn
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg));
            if let Some(cb) = dec_cb {
                dec_btn = dec_btn.on_click(move |_, w, cx| cb(dec_val, w, cx));
            }
            if let Some(cb) = inc_cb {
                inc_btn = inc_btn.on_click(move |_, w, cx| cb(inc_val, w, cx));
            }
        }

        let box_el = div()
            .id(self.id)
            .relative()
            .w(px(self.width))
            .h(px(32.0))
            .pl(px(10.0))
            .pr(px(2.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_between()
            .child(textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                false,
                colors.clone(),
            ))
            .child(div().text_size(px(14.0)).text_color(fg).child(formatted))
            .child(div().flex().items_center().child(dec_btn).child(inc_btn));

        if let Some(header) = self.header {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_size(px(13.0)).text_color(fg).child(header))
                .child(box_el)
                .into_any_element()
        } else {
            box_el.into_any_element()
        }
    }
}

pub fn number_box(id: impl Into<ElementId>, value: f64) -> NumberBox {
    NumberBox::new(id, value)
}

/// WinUI 3 `AutoSuggestBox` combining `TextBox` with live suggestion list dropdown.
#[derive(IntoElement)]
pub struct AutoSuggestBox {
    id: ElementId,
    state: Entity<TextInputState>,
    placeholder: SharedString,
    suggestions: Vec<SharedString>,
    width: Option<f32>,
    on_pick: Option<Rc<dyn Fn(SharedString, &mut Window, &mut App)>>,
}

impl AutoSuggestBox {
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            state,
            placeholder: SharedString::from("Search"),
            suggestions: Vec::new(),
            width: None,
            on_pick: None,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn suggestions(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.suggestions = items.into_iter().map(Into::into).collect();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn on_pick(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for AutoSuggestBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let popup_key = anim_key(&ElementId::Name(format!("{id_str}-sug-popup").into()));
        let has_query = !self.state.read(cx).text().trim().is_empty();
        let show_popup = has_query && !self.suggestions.is_empty();
        let popup_anim =
            step_popup_open_progress(popup_key, show_popup, PopupAnimStyle::Menu, window, cx);
        let hover_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;

        let mut tb = TextBox::new(
            ElementId::Name(format!("{id_str}-tb").into()),
            self.state.clone(),
        )
        .placeholder(self.placeholder)
        .trailing_icon("Search");
        tb = if let Some(w) = self.width {
            tb.width(w)
        } else {
            tb.full_width()
        };

        let key = anim_key(&self.id);
        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(w) = self.width {
            root = root.w(px(w));
        } else {
            root = root.w_full();
        }
        root = root.child(
            div()
                .relative()
                .w_full()
                .child(tb)
                .child(anchor_bounds_tracker(key)),
        );

        if let Some((eased, _)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let full_h = (10.0 + self.suggestions.len() as f32 * 32.0)
                    .min(260.0)
                    .max(36.0);
                let popup_w = f32::from(anchor.size.width).max(self.width.unwrap_or(240.0));
                let pos = compute_popup_position(
                    anchor,
                    popup_w,
                    full_h,
                    PopupPlacement::BottomEdgeLeft,
                    viewport,
                );
                let upward = pos.final_placement.is_top();
                let reveal = eval_popup_menu_frame_directed(full_h, eased, upward);
                let on_pick = self.on_pick;
                let state = self.state;
                let mut list_content = div()
                    .relative()
                    .top(px(reveal.content_offset_y))
                    .p(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0));

                for (i, item) in self.suggestions.into_iter().enumerate() {
                    let cb = on_pick.clone();
                    let st = state.clone();
                    let picked = item.clone();
                    let mut row = div()
                        .id(ElementId::Name(format!("{id_str}-sug-{i}").into()))
                        .h(px(30.0))
                        .px(px(10.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .text_size(px(13.0))
                        .text_color(text_primary)
                        .child(item);
                    row = row.on_click(move |_, w, cx| {
                        st.update(cx, |s, cx| s.set_text(picked.to_string(), cx));
                        if let Some(ref cb) = cb {
                            cb(picked.clone(), w, cx);
                        }
                    });
                    list_content = list_content.child(row);
                }

                let mut list_shell = div()
                    .w(px(popup_w))
                    .opacity(reveal.opacity)
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .bg(colors.flyout_background)
                    .border_1()
                    .border_color(colors.flyout_border)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(list_content);
                if eased < 0.999 {
                    list_shell = list_shell.h(px(reveal.visible_h.max(1.0)));
                }
                let draw_y = if upward && eased < 0.999 {
                    pos.y + (full_h - reveal.visible_h)
                } else {
                    pos.y
                };

                root = root.child(
                    deferred(
                        anchored()
                            .position(point(px(pos.x), px(draw_y)))
                            .snap_to_window()
                            .child(list_shell),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }

        root
    }
}

pub fn auto_suggest_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> AutoSuggestBox {
    AutoSuggestBox::new(id, state)
}
