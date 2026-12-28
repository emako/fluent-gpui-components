//! A wrapping token editor backed by the same native text input and suggestion
//! popup as AutoSuggestBox. The caller owns the committed values.
use crate::{
    ActiveFluentTheme, TextInputState, auto_suggest_box, controls::callbacks::UiEvent, icon_button,
    metrics, textbox_chrome_layer,
};
use gpui::{
    App, ElementId, Entity, Focusable, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, Styled, Window, div, px,
};
use std::rc::Rc;

#[derive(Clone)]
struct Tokens {
    items: Vec<SharedString>,
    allow_duplicates: bool,
    limit: usize,
    delimiters: SharedString,
    changed: Option<UiEvent<Vec<SharedString>>>,
}
#[derive(Clone, Copy, PartialEq)]
enum Input {
    Edit,
    Submit,
    Chosen,
}
impl Tokens {
    fn contains(&self, text: &str) -> bool {
        self.items.iter().any(|v| v.eq_ignore_ascii_case(text))
    }
    // Keep the unfinished segment, including text beyond the limit, editable.
    fn parse(&self, text: &str, input: Input) -> (Vec<SharedString>, String) {
        let mut items = self.items.clone();
        if input == Input::Chosen {
            if items.len() >= self.limit {
                return (items, text.into());
            }
            if self.allow_duplicates || !self.contains(text) {
                items.push(text.to_owned().into());
            }
            return (items, String::new());
        }
        let mut rest = text;
        while !rest.is_empty() {
            let (part, tail) = match rest.split_once(|c: char| self.delimiters.contains(c)) {
                Some(parts) => parts,
                None if input == Input::Submit => (rest, ""),
                None => break,
            };
            let token = part.trim();
            if !token.is_empty()
                && (self.allow_duplicates || !items.iter().any(|v| v.eq_ignore_ascii_case(token)))
            {
                if items.len() >= self.limit {
                    break;
                }
                items.push(token.to_owned().into());
            }
            rest = tail;
        }
        (items, rest.to_owned())
    }
    fn commit(
        &self,
        state: &Entity<TextInputState>,
        text: &str,
        input: Input,
        w: &mut Window,
        cx: &mut App,
    ) {
        if state.read(cx).is_composing() || self.changed.is_none() {
            return;
        }
        let (items, rest) = self.parse(text, input);
        if rest != text {
            state.update(cx, |s, cx| s.set_text_silent(rest, cx));
        }
        if items != self.items
            && let Some(f) = &self.changed
        {
            f(items, w, cx);
        }
        w.refresh();
    }
    fn remove(&self, i: usize, w: &mut Window, cx: &mut App) {
        if let Some(f) = &self.changed {
            let mut items = self.items.clone();
            items.remove(i);
            f(items, w, cx);
        }
        w.refresh();
    }
}

#[derive(IntoElement)]
pub struct TokenizingTextBox {
    id: ElementId,
    input: Entity<TextInputState>,
    tokens: Tokens,
    suggestions: Vec<SharedString>,
    placeholder: SharedString,
    enabled: bool,
}
pub fn tokenizing_text_box(
    id: impl Into<ElementId>,
    input: Entity<TextInputState>,
) -> TokenizingTextBox {
    TokenizingTextBox {
        id: id.into(),
        input,
        tokens: Tokens {
            allow_duplicates: true,
            items: vec![],
            limit: usize::MAX,
            delimiters: ",;".into(),
            changed: None,
        },
        suggestions: vec![],
        placeholder: "Add a tag".into(),
        enabled: true,
    }
}
impl TokenizingTextBox {
    /// When false, hide previously chosen values and ignore ASCII case when checking duplicates.
    pub fn allow_duplicates(mut self, value: bool) -> Self {
        self.tokens.allow_duplicates = value;
        self
    }
    pub fn tokens(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.tokens.items = items.into_iter().map(Into::into).collect();
        self
    }
    pub fn suggestions(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.suggestions = items.into_iter().map(Into::into).collect();
        self
    }
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }
    /// Each character ends a token. An empty string commits only on submission.
    pub fn delimiters(mut self, chars: impl Into<SharedString>) -> Self {
        self.tokens.delimiters = chars.into();
        self
    }
    pub fn maximum_tokens(mut self, count: usize) -> Self {
        self.tokens.limit = count;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Store the new list and pass it to tokens() on the next render.
    pub fn on_change(
        mut self,
        f: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.tokens.changed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for TokenizingTextBox {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let focus = self.input.read(cx).focus_handle(cx);
        let enabled = self.enabled;
        let focused = enabled && focus.is_focused(w) && w.is_window_active();
        let fill = if !enabled {
            colors.ctrl_fill_disabled
        } else if focused {
            colors.ctrl_fill_input_active
        } else {
            colors.ctrl_fill_default
        };
        let tokens = Rc::new(self.tokens);
        let editor = auto_suggest_box(
            ElementId::Name(format!("{}-input", self.id).into()),
            self.input.clone(),
        );
        let query = editor.query_text(cx).trim().to_lowercase();
        let suggestions = self.suggestions.into_iter().filter(|v| {
            !query.is_empty()
                && tokens.items.len() < tokens.limit
                && (tokens.allow_duplicates || !tokens.contains(v))
                && v.to_lowercase().contains(&query)
        });
        let typed = tokens.clone();
        let submitted = tokens.clone();
        let edit = self.input.clone();
        let submit = self.input.clone();
        let editor = editor
            .query_icon("")
            .enabled(enabled)
            .placeholder(self.placeholder)
            .text_box_style(|tb| tb.embedded())
            .suggestions(suggestions)
            .on_text(move |text, w, cx| typed.commit(&edit, &text, Input::Edit, w, cx))
            .on_query(move |text, idx, w, cx| {
                submitted.commit(
                    &submit,
                    &text,
                    if idx.is_some() {
                        Input::Chosen
                    } else {
                        Input::Submit
                    },
                    w,
                    cx,
                )
            });
        let mut row = div()
            .relative()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .px(px(5.))
            .py(px(3.))
            .child(textbox_chrome_layer(
                fill,
                metrics::CORNER_RADIUS,
                enabled,
                focused,
                colors.clone(),
            ));
        for (i, text) in tokens.items.iter().enumerate() {
            let remove = tokens.clone();
            let restore = focus.clone();
            let button = icon_button(
                ElementId::Name(format!("{}-remove-{i}", self.id).into()),
                "Close",
            )
            .subtle()
            .width(26.)
            .height(26.)
            .enabled(enabled)
            .accessible_name(format!("Remove {text}"))
            .on_click(move |w, cx| {
                remove.remove(i, w, cx);
                w.focus(&restore, cx);
            });
            row = row.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .max_w_full()
                    .h(px(28.))
                    .pl(px(9.))
                    .gap(px(3.))
                    .rounded(px(4.))
                    .bg(colors.subtle_fill_secondary)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.))
                            .text_color(if enabled {
                                colors.text_primary
                            } else {
                                colors.text_disabled
                            })
                            .child(text.clone()),
                    )
                    .child(button),
            );
        }
        if enabled {
            let click = focus.clone();
            row = row
                .on_mouse_down(MouseButton::Left, move |_, w, cx| w.focus(&click, cx))
                .capture_key_down(move |ev, w, cx| {
                    let input = self.input.read(cx);
                    if ev.keystroke.key == "backspace"
                        && !ev.keystroke.modifiers.modified()
                        && focus.is_focused(w)
                        && !input.is_composing()
                        && input.text().is_empty()
                        && !tokens.items.is_empty()
                    {
                        tokens.remove(tokens.items.len() - 1, w, cx);
                        cx.stop_propagation();
                    }
                });
        }
        row.child(div().flex_1().flex_basis(px(148.)).min_w_0().child(editor))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pasted_delimiters_keep_draft_and_respect_capacity() {
        let tokens = Tokens {
            allow_duplicates: false,
            items: vec!["Rust".into()],
            limit: 3,
            delimiters: ",;，".into(),
            changed: None,
        };
        let (items, draft) = tokens.parse("rust, ;设计，GPUI;extra,tail", Input::Edit);
        assert_eq!(items, ["Rust", "设计", "GPUI"].map(SharedString::from));
        assert_eq!(draft, "extra,tail");
        assert_eq!(tokens.parse("one,two", Input::Edit).1, "two");
        assert_eq!(tokens.parse("one,two", Input::Submit).0.len(), 3);
        assert_eq!(
            tokens.parse("Doe, Jane", Input::Chosen).0[1].as_ref(),
            "Doe, Jane"
        );
        let repeated = Tokens {
            allow_duplicates: true,
            ..tokens
        };
        assert_eq!(repeated.parse("rust,Rust,", Input::Edit).0.len(), 3);
    }
}
