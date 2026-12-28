//! Sparse byte-indexed formatting boundaries. Public selection indices are
//! UTF-16. Moving or deleting text moves the associated boundaries atomically.
use super::{TextInputState, native::byte_index};
use gpui::{Context, Font, FontStyle, FontWeight, Hsla, SharedString, TextRun, px};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    pub weight: Option<FontWeight>,
    pub family: Option<SharedString>,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub foreground: Option<Hsla>,
    pub background: Option<Hsla>,
}
impl TextFormat {
    pub fn bold(mut self) -> Self {
        self.weight = Some(FontWeight::BOLD);
        self
    }
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }
    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }
    pub fn font_family(mut self, name: impl Into<SharedString>) -> Self {
        self.family = Some(name.into());
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.foreground = Some(color);
        self
    }
    pub fn highlight(mut self, color: Hsla) -> Self {
        self.background = Some(color);
        self
    }
    pub(crate) fn run(&self, len: usize, color: Hsla) -> TextRun {
        let color = self.foreground.unwrap_or(color);
        TextRun {
            len,
            font: Font {
                family: self
                    .family
                    .clone()
                    .unwrap_or_else(|| crate::UI_FONT_FAMILY.into()),
                weight: self.weight.unwrap_or(FontWeight::NORMAL),
                style: if self.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
                ..Default::default()
            },
            color,
            background_color: self.background,
            underline: self.underline.then_some(gpui::UnderlineStyle {
                thickness: px(1.),
                color: Some(color),
                wavy: false,
            }),
            strikethrough: self.strikethrough.then_some(gpui::StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Formats {
    boundaries: BTreeMap<usize, TextFormat>,
    tokens: Vec<crate::RichSuggestToken>,
}
impl Formats {
    fn at(&self, byte: usize) -> TextFormat {
        self.boundaries
            .range(..=byte)
            .next_back()
            .map(|(_, f)| f.clone())
            .unwrap_or_default()
    }
    pub(crate) fn runs(&self, range: Range<usize>, color: Hsla) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut start = range.start;
        for (&end, _) in self.boundaries.range(range.clone()) {
            if end > start {
                runs.push(self.at(start).run(end - start, color));
            }
            start = end;
        }
        if start < range.end {
            runs.push(self.at(start).run(range.end - start, color));
        }
        runs
    }
    pub(super) fn replace(&mut self, r: Range<usize>, new_len: usize, format: Option<TextFormat>) {
        self.tokens.retain_mut(|t| {
            if t.range.end <= r.start {
                return true;
            }
            if t.range.start < r.end {
                return false;
            }
            t.range = t.range.start - r.len() + new_len..t.range.end - r.len() + new_len;
            true
        });
        self.replace_format(r, new_len, format);
    }
    fn replace_format(&mut self, r: Range<usize>, new_len: usize, format: Option<TextFormat>) {
        if self.boundaries.is_empty() && format.is_none() {
            return;
        }
        let next = self.at(r.end);
        let inserted = format.unwrap_or_else(|| {
            self.at(if r.is_empty() {
                r.start.saturating_sub(1)
            } else {
                r.start
            })
        });
        let tail = self.boundaries.split_off(&r.end);
        self.boundaries.split_off(&r.start);
        if new_len > 0 {
            self.boundaries.insert(r.start, inserted);
        }
        self.boundaries.insert(r.start + new_len, next);
        for (i, f) in tail {
            self.boundaries.insert(i - r.end + r.start + new_len, f);
        }
        let mut prev = TextFormat::default();
        self.boundaries.retain(|_, f| {
            if *f == prev {
                false
            } else {
                prev = f.clone();
                true
            }
        });
    }
}

impl TextInputState {
    /// Current embedded suggestions in document order, with UTF-8 byte ranges.
    pub fn suggest_tokens(&self) -> &[crate::RichSuggestToken] {
        &self.formats.tokens
    }

    pub(crate) fn insert_suggestion(
        &mut self,
        range: Range<usize>,
        item: crate::RichSuggestion,
        cx: &mut Context<Self>,
    ) {
        let label = format!("{}{}", item.prefix, item.label);
        let end = range.start + label.len();
        let suffix = if self.text[range.end..].starts_with(char::is_whitespace) {
            ""
        } else {
            " "
        };
        let text = format!("{label}{suffix}");
        self.push_undo_snapshot();
        self.last_op_was_typing = false;
        self.formats
            .replace(range.clone(), text.len(), self.insertion_format.clone());
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.formats.tokens.push(crate::RichSuggestToken {
            token_id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            range: range.start..end,
            item,
        });
        self.formats.tokens.sort_by_key(|t| t.range.start);
        let cursor = range.start + text.len();
        self.text.replace_range(range, &text);
        self.set_cursor(cursor, false);
        self.commit_pending_undo();
        self.changed(cx);
        cx.notify();
    }
    pub fn format_at(&self, index: usize) -> TextFormat {
        self.formats.at(byte_index(&self.text, index))
    }
    pub fn format_selection(&mut self, format: TextFormat, cx: &mut Context<Self>) {
        self.cancel_composition();
        let (start, end) = self.selection();
        if start == end {
            self.insertion_format = Some(format);
            return;
        }
        self.push_undo_snapshot();
        self.formats
            .replace_format(start..end, end - start, Some(format));
        self.last_op_was_typing = false;
        self.commit_pending_undo();
        cx.notify();
    }
    pub fn clear_formatting(&mut self, cx: &mut Context<Self>) {
        self.format_selection(TextFormat::default(), cx);
    }
    pub(crate) fn formats(&self) -> Formats {
        // Overlay token styling once per editor layout, before wrapping and shaping rows.
        let mut styled = Formats {
            boundaries: self.formats.boundaries.clone(),
            tokens: Vec::new(),
        };
        for token in &self.formats.tokens {
            let r = token.range.clone();
            let after = styled.at(r.end);
            let before = styled.at(r.start);
            styled.boundaries.insert(r.start, before);
            styled.boundaries.insert(r.end, after);
            for (_, style) in styled.boundaries.range_mut(r) {
                style.weight = Some(FontWeight::SEMIBOLD);
                style.underline = true;
            }
        }
        styled
    }
}
