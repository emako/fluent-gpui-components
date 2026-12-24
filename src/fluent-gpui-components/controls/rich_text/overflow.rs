//! Overflow frames share one immutable rich-text document. Each column
//! measures the remaining text using that column's width and actual font runs.
use super::*;
use std::{ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextFlowError {
    InvalidColumn,
    Layout(String),
}
impl std::fmt::Display for TextFlowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidColumn => {
                f.write_str("A column requires a finite positive width and at least one line.")
            }
            Self::Layout(s) => write!(f, "Text layout failed ({s})"),
        }
    }
}
impl std::error::Error for TextFlowError {}

/// A view of a continuous byte range. The range includes an explicit newline
/// at a column break so concatenating all columns reproduces the document.
#[derive(Clone, IntoElement)]
pub struct RichTextBlockOverflow {
    document: Rc<RichTextBlock>,
    range: Range<usize>,
    width: f32,
    lines: usize,
    selection: Option<(ElementId, crate::TextSelectionHandle)>,
}
impl RichTextBlock {
    pub fn flow(
        self,
        width: f32,
        lines: usize,
        window: &Window,
    ) -> Result<RichTextBlockOverflow, TextFlowError> {
        RichTextBlockOverflow::layout(Rc::new(self), 0, width, lines, window)
    }
    fn styles(&self, range: Range<usize>) -> impl Iterator<Item = (Range<usize>, &TextFormat)> {
        let mut offset = 0;
        self.spans.iter().filter_map(move |(len, style)| {
            let start = offset;
            offset += *len;
            let lo = range.start.max(start);
            let hi = range.end.min(offset);
            (hi > lo).then(|| ((lo - range.start)..(hi - range.start), style))
        })
    }
    pub(super) fn display(&self, range: Range<usize>) -> crate::FluentText {
        let mut block = crate::fluent_text(self.text[range.clone()].to_owned())
            .size(self.size)
            .text_alignment(self.alignment)
            .font_family(crate::UI_FONT_FAMILY)
            .text_reading_order(self.order)
            .text_wrapping(true)
            .line_height(self.line_height.unwrap_or(self.size * 1.43));
        for (span, style) in self.styles(range) {
            block = block.inline(span, style.clone());
        }
        block
    }
}
impl RichTextBlockOverflow {
    fn layout(
        document: Rc<RichTextBlock>,
        start: usize,
        width: f32,
        limit: usize,
        w: &Window,
    ) -> Result<Self, TextFlowError> {
        if !width.is_finite() || width <= 0. || limit == 0 {
            return Err(TextFlowError::InvalidColumn);
        }
        let mut lines = 0;
        let mut end = start;
        'paragraphs: for line in document.text[start..].split_inclusive('\n') {
            let text = line.strip_suffix('\n').unwrap_or(line);
            let styles: Vec<_> = document
                .styles(end..end + text.len())
                .map(|(span, style)| style.run(span.len(), gpui::black()))
                .collect();
            let layout = w
                .text_system()
                .shape_text(
                    text.to_owned().into(),
                    px(document.size),
                    &styles,
                    Some(px(width)),
                    None,
                )
                .map_err(|err| TextFlowError::Layout(err.to_string()))?;
            for paragraph in layout {
                for boundary in paragraph.wrap_boundaries() {
                    let byte = paragraph.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index;
                    if byte == 0 || byte >= text.len() {
                        continue;
                    }
                    lines += 1;
                    if lines == limit {
                        // Keep an entire extended grapheme, even if it is wider
                        // than a column by itself. Always make forward progress.
                        let split = text
                            .grapheme_indices(true)
                            .map(|(i, _)| i)
                            .take_while(|i| *i <= byte)
                            .last()
                            .filter(|i| *i > 0)
                            .or_else(|| text.grapheme_indices(true).nth(1).map(|(i, _)| i))
                            .unwrap_or(line.len());
                        end += split;
                        break 'paragraphs;
                    }
                }
            }
            end += line.len();
            lines += 1;
            if lines >= limit {
                break;
            }
        }
        Ok(Self {
            document,
            range: start..end,
            width,
            lines: limit,
            selection: None,
        })
    }
    pub fn content_start(&self) -> usize {
        self.range.start
    }
    pub fn content_end(&self) -> usize {
        self.range.end
    }
    pub fn has_overflow_content(&self) -> bool {
        self.range.end < self.document.text.len()
    }
    pub fn plain_text(&self) -> &str {
        &self.document.text[self.range.clone()]
    }
    /// A UTF-8 byte index relative to the current column.
    pub fn format_at(&self, byte: usize) -> Option<&TextFormat> {
        self.document
            .styles(self.range.clone())
            .find_map(|(r, f)| r.contains(&byte).then_some(f))
    }
    pub fn next_column(
        &self,
        width: f32,
        lines: usize,
        w: &Window,
    ) -> Result<Option<Self>, TextFlowError> {
        if self.has_overflow_content() {
            Self::layout(self.document.clone(), self.range.end, width, lines, w).map(Some)
        } else {
            Ok(None)
        }
    }
    /// Selection positions are relative to this column. Add content_start()
    /// to obtain the corresponding document offset.
    pub fn selectable(
        mut self,
        id: impl Into<ElementId>,
        handle: crate::TextSelectionHandle,
    ) -> Self {
        self.selection = Some((id.into(), handle));
        self
    }
}
impl RenderOnce for RichTextBlockOverflow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut content = self.document.display(self.range).max_lines(self.lines);
        if let Some((id, handle)) = self.selection {
            content = content.selectable(id).selection_handle(handle);
        }
        div().w(px(self.width)).flex_shrink_0().child(content)
    }
}
