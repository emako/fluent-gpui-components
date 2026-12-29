//! Rich text suggestions. A document keeps its business identities separately
//! from the UTF-8 byte ranges used by the editor and undo stack.
use crate::{
    ActiveFluentTheme, TextInputState, anim_key, auto_suggest_box,
    controls::{
        auto_suggest_box::SuggestionPopup,
        callbacks::{ItemTemplate, UiEvent},
        text_input::next_token_id,
    },
};
use gpui::{
    AnyElement, App, ElementId, Entity, Focusable, Hsla, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, div, px,
};
use std::{cell::RefCell, collections::HashSet, ops::Range, rc::Rc};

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
    pub fn display_text(&self) -> String {
        format!("{}{}", self.prefix, self.label)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichSuggestToken {
    /// Unique per insertion, even when two mentions have the same business ID.
    pub token_id: u64,
    pub range: Range<usize>,
    pub item: RichSuggestion,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichSuggestDocument {
    pub text: String,
    pub tokens: Vec<RichSuggestToken>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RichSuggestLoadError {
    InvalidRange(usize),
    DuplicateTokenId(usize),
    DisplayTextMismatch(usize),
}
impl RichSuggestDocument {
    pub fn push_text(&mut self, text: &str) {
        self.text.push_str(text);
    }
    pub fn push_token(&mut self, item: RichSuggestion) -> u64 {
        let start = self.text.len();
        self.text.push_str(&item.display_text());
        let token_id = next_token_id(&self.tokens);
        self.tokens.push(RichSuggestToken {
            token_id,
            range: start..self.text.len(),
            item,
        });
        token_id
    }
    pub fn validate(&self) -> Result<(), RichSuggestLoadError> {
        let mut end = 0;
        let mut ids = HashSet::new();
        for (i, token) in self.tokens.iter().enumerate() {
            let r = token.range.clone();
            if r.start < end || r.is_empty() || self.text.get(r.clone()).is_none() {
                return Err(RichSuggestLoadError::InvalidRange(i));
            }
            if !ids.insert(token.token_id) {
                return Err(RichSuggestLoadError::DuplicateTokenId(i));
            }
            end = r.end;
            if self.text[r] != token.item.display_text() {
                return Err(RichSuggestLoadError::DisplayTextMismatch(i));
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SuggestionPopupPlacement {
    /// Position near the text caret and size to the suggestion list.
    #[default]
    Floating,
    /// Use the editor's full width and attach at the nearest free edge.
    Attached,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichSuggestQuery {
    pub prefix: char,
    pub text: SharedString,
    pub range: Range<usize>,
    revision: u64,
}
impl RichSuggestQuery {
    /// Call after awaiting a suggestion provider. Results for a changed query
    /// or a moved insertion point must not replace current suggestions.
    pub fn is_current(&self, input: &TextInputState) -> bool {
        input.revision() == self.revision
            && !input.is_composing()
            && !input.has_selection()
            && input.cursor() == self.range.end
            && input
                .text()
                .get(self.range.clone())
                .is_some_and(|s| s.strip_prefix(self.prefix) == Some(self.text.as_ref()))
            && input.suggest_token_from_range(self.range.clone()).is_none()
    }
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
    prefixes: Option<SharedString>,
    placeholder: SharedString,
    header: Option<AnyElement>,
    description: Option<AnyElement>,
    popup: SuggestionPopup,
    max_height: f32,
    max_popup_height: f32,
    ink: Option<Hsla>,
    fill: Option<Hsla>,
    template: Option<ItemTemplate<RichSuggestion>>,
    enabled: bool,
    request: Option<UiEvent<RichSuggestQuery>>,
    chosen: Option<UiEvent<RichSuggestion>>,
    selected: Option<UiEvent<RichSuggestToken>>,
    changed: Option<UiEvent<String>>,
}
pub fn rich_suggest_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> RichSuggestBox {
    RichSuggestBox::new(id, state)
}
impl RichSuggestBox {
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            state,
            items: vec![],
            prefixes: None,
            placeholder: "".into(),
            header: None,
            description: None,
            popup: SuggestionPopup {
                floating: true,
                radius: 8.,
                header: None,
                footer: None,
            },
            max_height: 240.,
            max_popup_height: 320.,
            ink: None,
            fill: None,
            template: None,
            enabled: true,
            request: None,
            chosen: None,
            selected: None,
            changed: None,
        }
    }
    /// By default each supplied prefix is recognized. An explicit set restricts it.
    pub fn prefixes(mut self, prefixes: impl Into<SharedString>) -> Self {
        self.prefixes = Some(prefixes.into());
        self
    }
    pub fn suggestions(mut self, items: impl IntoIterator<Item = RichSuggestion>) -> Self {
        self.items = items.into_iter().collect();
        self
    }
    pub fn mentions<I: Into<SharedString>, L: Into<SharedString>>(
        mut self,
        prefix: char,
        items: impl IntoIterator<Item = (I, L)>,
    ) -> Self {
        self.items.extend(
            items
                .into_iter()
                .map(|(id, label)| RichSuggestion::new(prefix, id, label)),
        );
        self
    }
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }
    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self
    }
    pub fn popup_placement(mut self, placement: SuggestionPopupPlacement) -> Self {
        self.popup.floating = placement == SuggestionPopupPlacement::Floating;
        self
    }
    pub fn popup_corner_radius(mut self, r: f32) -> Self {
        self.popup.radius = r.max(0.);
        self
    }
    pub fn popup_header(mut self, height: f32, header: impl IntoElement) -> Self {
        self.popup.header = Some((height.max(0.), header.into_any_element()));
        self
    }
    pub fn popup_footer(mut self, height: f32, footer: impl IntoElement) -> Self {
        self.popup.footer = Some((height.max(0.), footer.into_any_element()));
        self
    }
    pub fn max_suggestion_list_height(mut self, h: f32) -> Self {
        self.max_popup_height = h.max(46.);
        self
    }
    pub fn max_height(mut self, h: f32) -> Self {
        self.max_height = h.max(32.);
        self
    }
    pub fn token_foreground(mut self, color: Hsla) -> Self {
        self.ink = Some(color);
        self
    }
    pub fn token_background(mut self, color: Hsla) -> Self {
        self.fill = Some(color);
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &RichSuggestion) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, t| f(i, t).into_any_element()));
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn on_suggestion_requested(
        mut self,
        f: impl Fn(RichSuggestQuery, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.request = Some(Rc::new(f));
        self
    }
    pub fn on_chosen(
        mut self,
        f: impl Fn(RichSuggestion, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.chosen = Some(Rc::new(f));
        self
    }
    pub fn on_token_selected(
        mut self,
        f: impl Fn(RichSuggestToken, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.selected = Some(Rc::new(f));
        self
    }
    pub fn on_text_changed(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn current_query(&self, cx: &App) -> Option<RichSuggestQuery> {
        let input = self.state.read(cx);
        if !self.enabled || input.is_composing() || input.has_selection() {
            return None;
        }
        let (range, prefix, q) = query(input.text(), input.cursor())?;
        let allowed = self.prefixes.as_ref().map_or_else(
            || prefix == '@' || self.items.iter().any(|s| s.prefix == prefix),
            |s| s.contains(prefix),
        );
        if !allowed
            || input
                .suggest_tokens()
                .iter()
                .any(|t| t.range.contains(&range.start))
        {
            return None;
        }
        Some(RichSuggestQuery {
            prefix,
            text: q.to_owned().into(),
            range,
            revision: input.revision(),
        })
    }
}
impl RenderOnce for RichSuggestBox {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let active = self.current_query(cx);
        if let Some(request) = self.request {
            let last = w.use_keyed_state(("mention-request", key), cx, |_, _| RefCell::new(None));
            let current = active
                .clone()
                .filter(|_| self.state.read(cx).focus_handle(cx).is_focused(w));
            if last.read(cx).replace(current.clone()) != current
                && let Some(q) = current
            {
                let state = self.state.clone();
                w.defer(cx, move |w, cx| {
                    if state.read(cx).focus_handle(cx).is_focused(w) && q.is_current(state.read(cx))
                    {
                        request(q, w, cx);
                    }
                });
            }
        }
        let mut matches = vec![];
        if let Some(q) = &active {
            let needle = q.text.to_lowercase();
            matches = self
                .items
                .into_iter()
                .filter(|item| {
                    item.prefix == q.prefix && item.label.to_lowercase().contains(&needle)
                })
                .collect();
        }
        let c = cx.fluent_theme().colors.clone();
        // The header and description use TextControlHeaderForeground and
        // SystemControlDescriptionTextForegroundBrush respectively.
        let mut header_ink = c.text_primary;
        header_ink.a = 1.;
        let description_ink = header_ink.opacity(0.6);
        let ink = self.ink.unwrap_or(c.accent_text_primary);
        let ink = if self.enabled { ink } else { ink.opacity(0.4) };
        let fill = self.fill.unwrap_or_else(gpui::transparent_black);
        let input = self.state.clone();
        let changed = self.changed.clone();
        let matches = Rc::new(matches);
        let mut editor = auto_suggest_box(self.id, self.state.clone())
            .enabled(self.enabled)
            .placeholder(self.placeholder)
            .query_icon("")
            .update_text_on_select(false)
            .popup(self.popup)
            .max_suggestion_list_height(self.max_popup_height)
            .text_box_style(move |tb| {
                let mut tb = tb
                    .rich_edit(true)
                    .text_wrapping(true)
                    .accepts_return(true)
                    .rich_suggestion(self.max_height, ink, fill);
                if let Some(f) = self.selected {
                    tb = tb.on_selection_changed(move |_, w, cx| {
                        let s = input.read(cx);
                        let (a, b) = s.selection();
                        if let Some(t) = s.suggest_token_from_range(a..b).cloned() {
                            f(t, w, cx);
                        }
                    });
                }
                tb
            })
            .suggestions(matches.iter().map(RichSuggestion::display_text))
            .on_text(move |text, w, cx| {
                if let Some(f) = &changed {
                    f(text, w, cx);
                }
                w.refresh();
            });
        if let Some(template) = self.template {
            let items = matches.clone();
            editor = editor.item_template(move |i, _| template(i, &items[i]));
        }
        let editor = editor.on_query(move |_, idx, w, cx| {
            let Some(item) = idx.and_then(|i| matches.get(i)) else {
                return;
            };
            let Some(q) = &active else { return };
            if !q.is_current(self.state.read(cx)) || item.label.is_empty() {
                return;
            }
            self.state.update(cx, |s, cx| {
                s.insert_suggestion(q.range.clone(), item.clone(), cx)
            });
            if let Some(f) = &self.chosen {
                f(item.clone(), w, cx);
            }
            if let Some(f) = &self.changed {
                f(self.state.read(cx).text().to_string(), w, cx);
            }
            w.refresh();
        });
        let line = (18.62 * w.scale_factor()).ceil() / w.scale_factor();
        div()
            .flex()
            .flex_col()
            .w_full()
            .text_size(px(14.))
            .font_features(crate::typography::winui_text_features())
            .line_height(px(line))
            .children(
                self.header
                    .map(|header| div().mb(px(8.)).text_color(header_ink).child(header)),
            )
            .child(editor)
            .children(
                self.description
                    .map(|d| div().text_color(description_ink).child(d)),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_uses_current_word_and_utf8_cursor() {
        assert_eq!(query("设计 @al here", 10), Some((7..10, '@', "al")));
        assert_eq!(query("name@email", 10).unwrap().1, 'n');
    }
    #[test]
    fn token_document_rejects_mixed_byte_and_utf16_indices() {
        let mut d = RichSuggestDocument::default();
        d.push_text("😀 ");
        d.push_token(RichSuggestion::new('@', "one", "名字"));
        assert!(d.validate().is_ok());
        d.tokens[0].range.start = 2;
        assert_eq!(d.validate(), Err(RichSuggestLoadError::InvalidRange(0)));
    }
}
