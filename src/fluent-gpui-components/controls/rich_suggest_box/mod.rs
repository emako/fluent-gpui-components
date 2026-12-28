//! Prefix suggestions inside a rich editor. Accepted mentions retain their
//! identity through edits and undo via TextInputState::suggest_tokens.
use crate::{TextInputState, auto_suggest_box, controls::callbacks::UiEvent};
use gpui::{App, ElementId, Entity, IntoElement, RenderOnce, SharedString, Window};
use std::{ops::Range, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichSuggestion {
    pub prefix: char,
    pub id: SharedString,
    pub label: SharedString,
}
impl RichSuggestion {
    pub fn new(prefix: char, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            prefix,
            id: id.into(),
            label: label.into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichSuggestToken {
    /// Unique per insertion, even when two mentions have the same business ID.
    pub token_id: u64,
    pub range: Range<usize>,
    pub item: RichSuggestion,
}

fn query(text: &str, caret: usize) -> Option<(Range<usize>, char, &str)> {
    let left = text.get(..caret)?;
    let start = left
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let mut chars = left[start..].chars();
    Some((start..caret, chars.next()?, chars.as_str()))
}

#[derive(IntoElement)]
pub struct RichSuggestBox {
    id: ElementId,
    state: Entity<TextInputState>,
    items: Vec<RichSuggestion>,
    placeholder: SharedString,
    enabled: bool,
    chosen: Option<UiEvent<RichSuggestion>>,
}
pub fn rich_suggest_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> RichSuggestBox {
    RichSuggestBox {
        id: id.into(),
        state,
        items: vec![],
        placeholder: "Mention someone".into(),
        enabled: true,
        chosen: None,
    }
}
impl RichSuggestBox {
    pub fn suggestions(mut self, items: impl IntoIterator<Item = RichSuggestion>) -> Self {
        self.items = items.into_iter().collect();
        self
    }
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn on_chosen(
        mut self,
        f: impl Fn(RichSuggestion, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.chosen = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for RichSuggestBox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let input = self.state.read(cx);
        let active = query(input.text(), input.cursor()).filter(|(r, _, _)| {
            !input.is_composing()
                && !input.has_selection()
                && !input
                    .suggest_tokens()
                    .iter()
                    .any(|t| t.range.contains(&r.start))
        });
        let mut matches = vec![];
        if let Some((_, prefix, q)) = active {
            let q = q.to_lowercase();
            matches = self
                .items
                .into_iter()
                .filter(|v| v.prefix == prefix && v.label.to_lowercase().starts_with(&q))
                .collect();
        }
        auto_suggest_box(self.id, self.state.clone())
            .enabled(self.enabled)
            .placeholder(self.placeholder)
            .query_icon("")
            .update_text_on_select(false)
            .text_box_style(|tb| {
                tb.rich_edit(true)
                    .accepts_return(true)
                    .text_wrapping(true)
                    .height(96.)
            })
            .suggestions(matches.iter().map(|v| format!("{}{}", v.prefix, v.label)))
            .on_query(move |_, idx, w, cx| {
                let Some(item) = idx.and_then(|i| matches.get(i)) else {
                    return;
                };
                let input = self.state.read(cx);
                let Some((range, prefix, q)) = query(input.text(), input.cursor()) else {
                    return;
                };
                if input.is_composing()
                    || input.has_selection()
                    || item.prefix != prefix
                    || !item.label.to_lowercase().starts_with(&q.to_lowercase())
                {
                    return;
                }
                self.state
                    .update(cx, |s, cx| s.insert_suggestion(range, item.clone(), cx));
                if let Some(f) = &self.chosen {
                    f(item.clone(), w, cx);
                }
                w.refresh();
            })
            .on_text(|_, w, _| w.refresh())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_uses_the_current_word_and_utf8_cursor() {
        assert_eq!(query("设计 @al here", 10), Some((7..10, '@', "al")));
        assert_eq!(query("name@email", 10).unwrap().1, 'n');
    }
}
