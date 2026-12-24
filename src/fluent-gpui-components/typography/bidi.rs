//! A visual row with logical UTF-8 hit indices. Shape each directional run
//! in logical order so contextual glyphs and combining marks stay together.
//! Only the order of the resulting glyph clusters changes for painting.
use super::TextReadingOrder;
use gpui::{
    App, DecorationRun, LineLayout, Pixels, Point, ShapedGlyph, ShapedRun, TextAlign, TextRun,
    Window, px,
};
use std::{collections::BTreeMap, ops::Range};
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn slice_runs(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut offset = 0;
    let mut output = Vec::new();
    for style in runs {
        let end = offset + style.len;
        let start = range.start.max(offset);
        let stop = range.end.min(end);
        if start < stop {
            output.push(TextRun {
                len: stop - start,
                ..style.clone()
            });
        }
        offset = end;
        if offset >= range.end {
            break;
        }
    }
    output
}

#[derive(Clone)]
struct Cell {
    bytes: Range<usize>,
    left: Pixels,
    right: Pixels,
    rtl: bool,
}
impl Cell {
    fn leading(&self) -> Pixels {
        if self.rtl { self.right } else { self.left }
    }
    fn trailing(&self) -> Pixels {
        if self.rtl { self.left } else { self.right }
    }
}
struct Cluster {
    bytes: Range<usize>,
    origin: Pixels,
    width: Pixels,
    glyphs: Vec<(gpui::FontId, ShapedGlyph)>,
}
pub(crate) struct VisualLine {
    cells: Vec<Cell>,
    layout: LineLayout,
    decorations: Vec<DecorationRun>,
}
impl VisualLine {
    pub fn needed(text: &str, order: TextReadingOrder) -> bool {
        use unicode_bidi::BidiClass::{AL, R, RLE, RLI, RLO};
        order == TextReadingOrder::RightToLeft
            || (!text.is_ascii()
                && text
                    .chars()
                    .any(|ch| matches!(unicode_bidi::bidi_class(ch), AL | R | RLE | RLO | RLI)))
    }
    pub fn shape(
        text: &str,
        runs: &[TextRun],
        size: Pixels,
        order: TextReadingOrder,
        spacing: Pixels,
        w: &Window,
    ) -> Self {
        let base = match order {
            TextReadingOrder::LeftToRight => Some(Level::ltr()),
            TextReadingOrder::RightToLeft => Some(Level::rtl()),
            TextReadingOrder::DetectFromContent => None,
        };
        let info = BidiInfo::new(text, base);
        let mut result = Self {
            cells: vec![],
            layout: LineLayout {
                font_size: size,
                ..Default::default()
            },
            decorations: vec![],
        };
        for paragraph in &info.paragraphs {
            let (levels, visual) = info.visual_runs(paragraph, paragraph.range.clone());
            for range in visual {
                if range.is_empty() {
                    continue;
                }
                let rtl = levels[range.start].is_rtl();
                let part = &text[range.clone()];
                let styles = slice_runs(runs, range.clone());
                let line = w
                    .text_system()
                    .shape_line(part.to_owned().into(), size, &styles, None);
                result.layout.ascent = result.layout.ascent.max(line.ascent);
                result.layout.descent = result.layout.descent.max(line.descent);
                let graphemes = part
                    .grapheme_indices(true)
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>();
                let mut grouped = BTreeMap::<usize, Cluster>::new();
                for run in &line.runs {
                    for glyph in &run.glyphs {
                        let i = graphemes
                            .partition_point(|&at| at <= glyph.index)
                            .saturating_sub(1);
                        let start = graphemes[i];
                        let group = grouped.entry(start).or_insert_with(|| Cluster {
                            bytes: start..part.len(),
                            origin: glyph.position.x,
                            width: px(0.),
                            glyphs: vec![],
                        });
                        group.glyphs.push((run.font_id, glyph.clone()));
                    }
                }
                let mut groups = grouped.into_values().collect::<Vec<_>>();
                let mut end = part.len();
                for group in groups.iter_mut().rev() {
                    group.bytes.end = end;
                    end = group.bytes.start;
                }
                // Some shapers return RTL glyphs in visual order. Compute
                // advances in their physical order before normalizing it.
                groups.sort_by_key(|g| g.origin);
                let mut right = line.width;
                for g in groups.iter_mut().rev() {
                    g.width = (right - g.origin).max(px(0.));
                    right = g.origin;
                }
                groups.sort_by_key(|g| g.bytes.start);
                if rtl {
                    groups.reverse();
                }
                for group in groups {
                    let logical = range.start + group.bytes.start..range.start + group.bytes.end;
                    let left = result.layout.width;
                    let mut right = left + group.width;
                    if result.layout.len + logical.len() < text.len() {
                        right += spacing.max(-group.width * 0.9);
                    }
                    let visual_offset = result.layout.len;
                    for (font_id, mut glyph) in group.glyphs {
                        glyph.position.x = left + (glyph.position.x - group.origin);
                        glyph.index = visual_offset;
                        if let Some(last) = result.layout.runs.last_mut()
                            && last.font_id == font_id
                        {
                            last.glyphs.push(glyph);
                        } else {
                            result.layout.runs.push(ShapedRun {
                                font_id,
                                glyphs: vec![glyph],
                            })
                        }
                    }
                    for style in slice_runs(&styles, group.bytes) {
                        result.decorations.push(DecorationRun {
                            len: style.len as u32,
                            color: style.color,
                            background_color: style.background_color,
                            underline: style.underline,
                            strikethrough: style.strikethrough,
                        });
                    }
                    result.layout.len += logical.len();
                    result.layout.width = right;
                    result.cells.push(Cell {
                        bytes: logical,
                        left,
                        right,
                        rtl,
                    });
                }
            }
        }
        result
    }
    pub fn monochrome(&mut self) {
        for g in self
            .layout
            .runs
            .iter_mut()
            .flat_map(|r| r.glyphs.iter_mut())
        {
            g.is_emoji = false
        }
    }
    pub fn width(&self) -> Pixels {
        self.layout.width
    }
    pub fn x(&self, byte: usize) -> Pixels {
        if let Some(cell) = self.cells.iter().find(|cell| cell.bytes.contains(&byte)) {
            return cell.leading();
        }
        self.cells
            .iter()
            .max_by_key(|cell| cell.bytes.end)
            .map_or(px(0.), Cell::trailing)
    }
    pub fn hit(&self, x: Pixels) -> usize {
        let i = self.cells.partition_point(|cell| cell.right < x);
        let Some(cell) = self.cells.get(i).or_else(|| self.cells.last()) else {
            return 0;
        };
        if (x < (cell.left + cell.right) * 0.5) ^ cell.rtl {
            cell.bytes.start
        } else {
            cell.bytes.end
        }
    }
    pub fn adjacent(&self, byte: usize, right: bool) -> usize {
        let x = self.x(byte);
        let positions = self
            .cells
            .iter()
            .map(|c| (c.bytes.start, c.leading()))
            .chain(std::iter::once((self.layout.len, self.x(self.layout.len))));
        positions
            .filter(|(_, pos)| if right { *pos > x } else { *pos < x })
            .min_by_key(|(_, pos)| (*pos - x).abs())
            .map_or(byte, |(i, _)| i)
    }
    pub fn spans(&self, range: Range<usize>) -> Vec<Range<Pixels>> {
        let mut segments = Vec::<Range<Pixels>>::new();
        if range.is_empty() {
            return segments;
        }
        for cell in &self.cells {
            if cell.bytes.start >= range.end || cell.bytes.end <= range.start {
                continue;
            }
            if let Some(prev) = segments.last_mut()
                && prev.end == cell.left
            {
                prev.end = cell.right;
            } else {
                segments.push(cell.left..cell.right);
            }
        }
        segments
    }
    pub fn paint(
        &self,
        origin: Point<Pixels>,
        height: Pixels,
        background: bool,
        w: &mut Window,
        cx: &mut App,
    ) {
        if background {
            let _ = self.layout.paint_background(
                origin,
                height,
                TextAlign::Left,
                None,
                &self.decorations,
                w,
                cx,
            );
        } else {
            let _ = self.layout.paint(
                origin,
                height,
                TextAlign::Left,
                None,
                &self.decorations,
                w,
                cx,
            );
        }
    }
}
