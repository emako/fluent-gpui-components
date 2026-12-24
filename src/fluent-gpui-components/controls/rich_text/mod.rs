//! Styled runs for display and editing. Both use the same TextFormat. Rich
//! editing is opt-in so ordinary inputs do not claim Ctrl+B / Ctrl+I / Ctrl+U.
mod overflow;
use crate::{TextBox, TextFormat, TextInputState};
use gpui::{
    App, ElementId, Entity, IntoElement, ParentElement, RenderOnce, Styled, TextAlign, Window, div,
    px,
};
pub use overflow::{RichTextBlockOverflow, TextFlowError};

#[derive(IntoElement)]
pub struct RichEditBox {
    editor: TextBox,
}
impl RichEditBox {
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            editor: TextBox::new(id, state)
                .accepts_return(true)
                .text_wrapping(true)
                .rich_edit(true),
        }
    }
    /// Apply any TextBox option, including validation, clipboard policy and IME callbacks.
    pub fn configure(mut self, configure: impl FnOnce(TextBox) -> TextBox) -> Self {
        self.editor = configure(self.editor);
        self
    }
    pub fn readonly(self, readonly: bool) -> Self {
        self.configure(|editor| editor.readonly(readonly))
    }
    pub fn width(self, width: f32) -> Self {
        self.configure(|editor| editor.width(width))
    }
    pub fn height(self, height: f32) -> Self {
        self.configure(|editor| editor.height(height))
    }
}
impl RenderOnce for RichEditBox {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.editor
    }
}
pub fn rich_edit_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> RichEditBox {
    RichEditBox::new(id, state)
}

#[derive(Clone, IntoElement)]
pub struct RichTextBlock {
    order: crate::TextReadingOrder,
    text: String,
    spans: Vec<(usize, TextFormat)>,
    size: f32,
    line_height: Option<f32>,
    alignment: TextAlign,
    lines: Option<usize>,
}
impl RichTextBlock {
    pub fn new() -> Self {
        Self {
            order: Default::default(),
            text: String::new(),
            spans: vec![],
            size: 14.,
            line_height: None,
            alignment: TextAlign::Left,
            lines: None,
        }
    }
    pub fn run(mut self, text: impl AsRef<str>, style: TextFormat) -> Self {
        let text = text.as_ref();
        if !text.is_empty() {
            self.spans.push((text.len(), style));
            self.text.push_str(text);
        }
        self
    }
    pub fn text(self, text: impl AsRef<str>) -> Self {
        self.run(text, TextFormat::default())
    }
    pub fn line_break(self) -> Self {
        self.text("\n")
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(1.);
        self
    }
    pub fn line_height(mut self, height: f32) -> Self {
        self.line_height = Some(height.max(1.));
        self
    }
    pub fn text_reading_order(mut self, order: crate::TextReadingOrder) -> Self {
        self.order = order;
        self
    }
    pub fn text_alignment(mut self, align: TextAlign) -> Self {
        self.alignment = align;
        self
    }
    pub fn max_lines(mut self, n: usize) -> Self {
        self.lines = (n > 0).then_some(n);
        self
    }
    pub fn plain_text(&self) -> &str {
        &self.text
    }
}
impl Default for RichTextBlock {
    fn default() -> Self {
        Self::new()
    }
}
pub fn rich_text_block() -> RichTextBlock {
    RichTextBlock::new()
}
impl RenderOnce for RichTextBlock {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let text = self.display(0..self.text.len());
        if let Some(n) = self.lines {
            text.max_lines(n)
        } else {
            text
        }
    }
}
