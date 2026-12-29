//! Shared geometry for painting, selection, pointer input, caret navigation,
//! accessibility and IME candidate window placement.
use crate::controls::text_box::{TB_FONT_SIZE, TB_LINE_HEIGHT, shape_input_line};
use crate::typography::VisualLine;
use gpui::{
    App, Bounds, ContentMask, Hsla, Pixels, Point, ShapedLine, TextAlign, Window, fill, point, px,
    size,
};
use std::{cell::Cell, ops::Range};

#[derive(Default)]
pub(crate) struct TextScroll {
    pub lines: Cell<usize>,
    pub offset: Cell<f32>,
    pub max: Cell<f32>,
    pub cursor: Cell<Option<(usize, usize)>>,
}
pub(crate) struct Row {
    range: Range<usize>,
    line: ShapedLine,
    visual: Option<VisualLine>,
    origin: Point<Pixels>,
}
pub(crate) struct InputLayout {
    rows: Vec<Row>,
    // Original byte offsets corresponding to each obscured glyph.
    mask: Option<(usize, Vec<usize>)>,
    pub scroll_x: f32,
}
fn wrap_ranges(
    formats: &super::Formats,
    text: &str,
    width: Pixels,
    wrap: bool,
    w: &Window,
) -> Vec<Range<usize>> {
    let mut offset = 0;
    let mut rows = vec![];
    for part in text.split('\n') {
        let mut start = 0;
        if wrap && !part.is_empty() {
            let runs = formats.runs(offset..offset + part.len(), gpui::black());
            if let Ok(lines) = w.text_system().shape_text(
                part.to_owned().into(),
                px(TB_FONT_SIZE),
                &runs,
                Some(width.max(px(1.))),
                None,
            ) {
                for line in lines {
                    for at in line.wrap_boundaries() {
                        let end = line.runs()[at.run_ix].glyphs[at.glyph_ix].index;
                        if end > start && end < part.len() && part.is_char_boundary(end) {
                            rows.push(offset + start..offset + end);
                            start = end;
                        }
                    }
                }
            }
        }
        rows.push(offset + start..offset + part.len());
        offset += part.len() + 1;
    }
    rows
}
impl InputLayout {
    pub fn line_count(&self) -> usize {
        self.rows.len()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        text: &str,
        formats: &super::Formats,
        mask: Option<char>,
        align: TextAlign,
        order: crate::TextReadingOrder,
        multiline: bool,
        wrap: bool,
        cursor: usize,
        scroll_x: f32,
        scroll: &TextScroll,
        bounds: Bounds<Pixels>,
        color: Hsla,
        w: &Window,
    ) -> Self {
        let ranges = if mask.is_some() {
            std::iter::once(0..text.len()).collect()
        } else {
            wrap_ranges(formats, text, bounds.size.width, wrap, w)
        };
        let index = ranges
            .partition_point(|r| r.start <= cursor)
            .saturating_sub(1);
        let height = f32::from(bounds.size.height);
        let width = f32::from(bounds.size.width);
        let top = if multiline {
            6.
        } else {
            (height - TB_LINE_HEIGHT) * 0.5
        };
        let available = (height - 2. * top).max(1.);
        let max = (ranges.len() as f32 * TB_LINE_HEIGHT - available).max(0.);
        let mut y = scroll.offset.get().clamp(0., max);
        if scroll.cursor.replace(Some((cursor, text.len()))) != Some((cursor, text.len())) {
            let line_top = index as f32 * TB_LINE_HEIGHT;
            y = y
                .min(line_top)
                .max(line_top + TB_LINE_HEIGHT - available)
                .clamp(0., max);
        }
        scroll.max.set(max);
        scroll.offset.set(y);
        let mut result = Self {
            rows: Vec::with_capacity(ranges.len()),
            mask: mask.map(|ch| {
                (
                    ch.len_utf8(),
                    text.char_indices()
                        .map(|(i, _)| i)
                        .chain([text.len()])
                        .collect(),
                )
            }),
            scroll_x: 0.,
        };
        for (i, range) in ranges.into_iter().enumerate() {
            let content = &text[range.clone()];
            let line = if let Some(ch) = mask {
                shape_input_line(
                    w,
                    &ch.to_string().repeat(content.chars().count()),
                    TB_FONT_SIZE,
                    color,
                )
            } else {
                if content.is_empty() {
                    shape_input_line(w, content, TB_FONT_SIZE, color)
                } else {
                    w.text_system().shape_line(
                        content.to_owned().into(),
                        px(TB_FONT_SIZE),
                        &formats.runs(range.clone(), color),
                        None,
                    )
                }
            };
            let direction = if order == crate::TextReadingOrder::DetectFromContent {
                let paragraph = &text[text[..range.start].rfind('\n').map_or(0, |i| i + 1)
                    ..range.end
                        + text[range.end..]
                            .find('\n')
                            .unwrap_or(text.len() - range.end)];
                if order.is_rtl(paragraph) {
                    crate::TextReadingOrder::RightToLeft
                } else {
                    crate::TextReadingOrder::LeftToRight
                }
            } else {
                order
            };
            let visual = VisualLine::needed(&line.text, direction).then(|| {
                let styles = if mask.is_some() {
                    super::Formats::default().runs(0..line.text.len(), color)
                } else {
                    formats.runs(range.clone(), color)
                };
                VisualLine::shape(&line.text, &styles, px(TB_FONT_SIZE), direction, px(0.), w)
            });
            let line_width = visual
                .as_ref()
                .map_or_else(|| line.width(), VisualLine::width);
            let rem = (width - f32::from(line_width)).max(0.);
            let left = match align {
                TextAlign::Right => rem,
                TextAlign::Center => rem * 0.5,
                _ => 0.,
            };
            if i == index && !wrap {
                let cursor = result.display_index(cursor.saturating_sub(range.start));
                let x = visual
                    .as_ref()
                    .map_or_else(|| line.x_for_index(cursor), |v| v.x(cursor));
                result.scroll_x =
                    super::scroll_x_into_view(x.into(), line_width.into(), width, scroll_x);
            }
            result.rows.push(Row {
                visual,
                range,
                line,
                origin: bounds.origin + point(px(left), px(top + i as f32 * TB_LINE_HEIGHT - y)),
            });
        }
        for row in &mut result.rows {
            row.origin.x -= px(result.scroll_x);
        }
        result
    }
    pub fn with_color_fonts(mut self, enabled: bool) -> Self {
        if !enabled {
            for row in &mut self.rows {
                if let Some(v) = &mut row.visual {
                    v.monochrome();
                } else {
                    crate::typography::monochrome(&mut row.line);
                }
            }
        }
        self
    }
    fn display_index(&self, byte: usize) -> usize {
        self.mask.as_ref().map_or(byte, |(len, offsets)| {
            offsets.partition_point(|&i| i < byte) * len
        })
    }
    fn row_at(&self, i: usize) -> usize {
        self.rows
            .partition_point(|r| r.range.start <= i)
            .saturating_sub(1)
    }
    pub fn hit(&self, pos: Point<Pixels>) -> usize {
        let index = ((pos.y - self.rows[0].origin.y) / px(TB_LINE_HEIGHT))
            .floor()
            .max(0.) as usize;
        let row = &self.rows[index.min(self.rows.len() - 1)];
        let x = (pos.x - row.origin.x).max(px(0.));
        let byte = if let Some(v) = &row.visual {
            v.hit(x)
        } else if x <= px(0.) {
            0
        } else {
            row.line.closest_index_for_x(x)
        };
        self.logical_index(row, byte)
    }
    fn logical_index(&self, row: &Row, byte: usize) -> usize {
        if let Some((len, offsets)) = &self.mask {
            return offsets[(byte / len).min(offsets.len() - 1)];
        }
        (row.range.start + byte).min(row.range.end)
    }
    fn x(&self, row: &Row, i: usize) -> Pixels {
        let byte = self.display_index(i.clamp(row.range.start, row.range.end) - row.range.start);
        row.origin.x
            + row
                .visual
                .as_ref()
                .map_or_else(|| row.line.x_for_index(byte), |v| v.x(byte))
    }
    // A logical selection can map to separated spans around embedded text.
    fn spans(&self, row: &Row, r: &Range<usize>) -> Vec<Range<Pixels>> {
        let a = r.start.max(row.range.start);
        let b = r.end.min(row.range.end);
        if a >= b {
            return Vec::new();
        }
        if let Some(v) = &row.visual {
            let display = |i| self.display_index(i - row.range.start);
            return v
                .spans(display(a)..display(b))
                .into_iter()
                .map(|s| row.origin.x + s.start..row.origin.x + s.end)
                .collect();
        }
        std::iter::once(self.x(row, a)..self.x(row, b)).collect()
    }
    pub fn bounds(&self, r: Range<usize>) -> Bounds<Pixels> {
        let row = &self.rows[self.row_at(r.start)];
        let segments = self.spans(row, &r);
        let x = segments
            .first()
            .map_or_else(|| self.x(row, r.start), |s| s.start);
        let width = segments.last().map_or(px(1.), |s| (s.end - x).max(px(1.)));
        Bounds::new(point(x, row.origin.y), size(width, px(TB_LINE_HEIGHT)))
    }
    pub fn paint_proofing(
        &self,
        bounds: Bounds<Pixels>,
        errors: &[Range<usize>],
        prediction: Option<&str>,
        prediction_color: Hsla,
        w: &mut Window,
        cx: &mut App,
    ) {
        if errors.is_empty() && prediction.is_none() {
            return;
        }
        use crate::ActiveFluentTheme;
        let underline = gpui::UnderlineStyle {
            thickness: px(1.),
            color: Some(cx.fluent_theme().colors.info_error.icon_bg),
            wavy: true,
        };
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            for row in &self.rows {
                if row.origin.y + px(TB_LINE_HEIGHT) < bounds.top()
                    || row.origin.y > bounds.bottom()
                {
                    continue;
                }
                let first = errors.partition_point(|e| e.end <= row.range.start);
                for range in errors[first..]
                    .iter()
                    .take_while(|e| e.start < row.range.end)
                {
                    for Range {
                        start: x,
                        end: right,
                    } in self.spans(row, range)
                    {
                        w.paint_underline(
                            point(x, row.origin.y + px(TB_LINE_HEIGHT - 2.)),
                            right - x,
                            &underline,
                        );
                    }
                }
            }
            if let Some(suffix) = prediction
                && let Some(last) = self.rows.last()
            {
                let origin = point(self.x(last, last.range.end) + px(1.), last.origin.y);
                let line = shape_input_line(w, suffix, TB_FONT_SIZE, prediction_color);
                let _ = line.paint(origin, px(TB_LINE_HEIGHT), TextAlign::Left, None, w, cx);
            }
        });
    }
    pub fn move_cursor(&self, byte: usize, key: &str) -> Option<usize> {
        let i = self.row_at(byte);
        let row = &self.rows[i];
        match key {
            "left" | "right" => {
                let v = row.visual.as_ref()?;
                let pos = v.adjacent(
                    self.display_index(byte.saturating_sub(row.range.start)),
                    key == "right",
                );
                Some(self.logical_index(row, pos))
            }
            "home" => Some(row.range.start),
            "end" => Some(row.range.end),
            "up" | "down" => {
                if key == "up" && i == 0 || key == "down" && i + 1 == self.rows.len() {
                    return Some(byte);
                }
                let mut pos = self.bounds(byte..byte).origin;
                pos.y += px(if key == "up" { -0.5 } else { 1.5 } * TB_LINE_HEIGHT);
                Some(self.hit(pos))
            }
            _ => None,
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        selected: Range<usize>,
        cursor: usize,
        mark: Option<Range<usize>>,
        highlight: Option<Hsla>,
        caret: Option<Hsla>,
        w: &mut Window,
        cx: &mut App,
    ) {
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            for row in &self.rows {
                if row.origin.y + px(TB_LINE_HEIGHT) < bounds.top()
                    || row.origin.y > bounds.bottom()
                {
                    continue;
                }
                if let Some(v) = &row.visual {
                    v.paint(row.origin, px(TB_LINE_HEIGHT), true, w, cx);
                } else {
                    let _ = row.line.paint_background(
                        row.origin,
                        px(TB_LINE_HEIGHT),
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
                if let Some(c) = highlight {
                    for Range { start: x, end } in self.spans(row, &selected) {
                        w.paint_quad(fill(
                            Bounds::new(
                                point(x, row.origin.y + px(1.)),
                                size(end - x, px(TB_LINE_HEIGHT - 2.)),
                            ),
                            c,
                        ));
                    }
                }
                if let Some(v) = &row.visual {
                    v.paint(row.origin, px(TB_LINE_HEIGHT), false, w, cx);
                } else {
                    let _ = row.line.paint(
                        row.origin,
                        px(TB_LINE_HEIGHT),
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
                if let Some(r) = &mark {
                    for Range { start: x, end } in self.spans(row, r) {
                        w.paint_quad(fill(
                            Bounds::new(
                                point(x, row.origin.y + px(TB_LINE_HEIGHT - 1.)),
                                size(end - x, px(1.)),
                            ),
                            caret.unwrap_or_else(gpui::black),
                        ));
                    }
                }
            }
            if let Some(color) = caret
                && selected.is_empty()
            {
                let mut b = self.bounds(cursor..cursor);
                b.origin.x = b.origin.x.min(bounds.right() - px(1.)).max(bounds.left());
                b.origin.y += px(1.5);
                b.size.height -= px(3.);
                w.paint_quad(fill(b, color));
            }
        });
    }
}
