//! The normal path uses GPUI StyledText unchanged. Custom spacing and
//! monochrome glyphs need per-run changes. Copy the line layout first so
//! adjustments cannot affect other users of GPUI's shared shaping cache.
use super::*;
use gpui::{
    AvailableSpace, Bounds, Element, GlobalElementId, InspectorElementId, LayoutId, LineLayout,
    ShapedLine, TruncateFrom, WrapBoundary, WrappedLine, WrappedLineLayout, point, size,
};
use std::sync::Arc;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum TextLineBounds {
    #[default]
    Full,
    TrimToCapHeight,
    TrimToBaseline,
    Tight,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum OpticalMarginAlignment {
    #[default]
    None,
    TrimSideBearings,
}

fn copy_layout(layout: &LineLayout, letter_space: Pixels, color_font: bool) -> LineLayout {
    let mut runs = layout.runs.clone();
    let mut offset = px(0.);
    let mut prev = None;
    for glyph in runs.iter_mut().flat_map(|r| &mut r.glyphs) {
        if let Some((index, x)) = prev
            && index != glyph.index
        {
            let advance: Pixels = glyph.position.x - x;
            offset += letter_space.max(-advance.max(px(0.)) * 0.9);
        }
        prev = Some((glyph.index, glyph.position.x));
        glyph.position.x += offset;
        glyph.is_emoji &= color_font;
    }
    LineLayout {
        font_size: layout.font_size,
        width: (layout.width + offset).max(px(0.)),
        ascent: layout.ascent,
        descent: layout.descent,
        runs,
        len: layout.len,
    }
}

pub(crate) fn monochrome(line: &mut ShapedLine) {
    if line
        .runs
        .iter()
        .any(|run| run.glyphs.iter().any(|g| g.is_emoji))
    {
        **line = Arc::new(copy_layout(line, px(0.), false));
    }
}

#[derive(Clone, Default)]
pub(super) struct Measured(Rc<RefCell<Measurement>>);
struct VisualRow {
    start: usize,
    glyphs: VisualLine,
}
struct Paragraph {
    line: WrappedLine,
    // Empty on the ordinary GPUI path.
    visual: Vec<VisualRow>,
}
#[derive(Default)]
struct Measurement {
    lines: Vec<Paragraph>,
    height: Pixels,
    bounds: Bounds<Pixels>,
    trimmed: bool,
    baseline: Pixels,
    shift_y: Pixels,
    align: TextAlign,
}
impl Measurement {
    fn line_x(&self, width: Pixels) -> Pixels {
        let space = (self.bounds.size.width - width).max(px(0.));
        match self.align {
            TextAlign::Center => space * 0.5,
            TextAlign::Right => space,
            _ => px(0.),
        }
    }
    fn hit(&self, position: Point<Pixels>) -> usize {
        let mut at = 0;
        let mut pos = position - self.bounds.origin;
        pos.y -= self.shift_y;
        for Paragraph { line, visual } in &self.lines {
            let h = line.size(self.height).height;
            if pos.y < h {
                if !visual.is_empty() {
                    let i = (pos.y / self.height).max(0.) as usize;
                    let row = &visual[i.min(visual.len() - 1)];
                    return at
                        + row.start
                        + row.glyphs.hit(pos.x - self.line_x(row.glyphs.width()));
                }
                pos.x -= self.line_x(line.width());
                return at
                    + line
                        .closest_index_for_position(pos, self.height)
                        .unwrap_or_else(|i| i);
            }
            at += line.len() + 1;
            pos.y -= h;
        }
        at.saturating_sub(1)
    }
    fn position(&self, mut index: usize) -> Option<Point<Pixels>> {
        let mut pos = self.bounds.origin;
        pos.y += self.shift_y;
        for Paragraph { line, visual } in &self.lines {
            if index <= line.len() {
                if !visual.is_empty() {
                    let i = visual
                        .partition_point(|r| r.start <= index)
                        .saturating_sub(1);
                    let row = &visual[i];
                    pos.y += self.height * i;
                    pos.x += self.line_x(row.glyphs.width()) + row.glyphs.x(index - row.start);
                    return Some(pos);
                }
                pos.x += self.line_x(line.width());
                return Some(pos + line.position_for_index(index, self.height)?);
            }
            pos.y += line.size(self.height).height;
            index -= line.len() + 1;
        }
        None
    }
}

#[derive(Clone)]
pub(super) enum Geometry {
    Native(TextLayout),
    Custom(Measured),
}
impl Geometry {
    pub fn baseline_offset(&self) -> Option<Pixels> {
        match self {
            Self::Native(layout) => {
                let row = layout.line_layout_for_index(0)?;
                Some((layout.line_height() + row.ascent() - row.descent()) * 0.5)
            }
            Self::Custom(data) => Some(data.0.borrow().baseline),
        }
    }
    pub fn hit(&self, position: Point<Pixels>) -> usize {
        match self {
            Self::Native(layout) => layout.index_for_position(position).unwrap_or_else(|i| i),
            Self::Custom(data) => data.0.borrow().hit(position),
        }
    }
    pub fn position_for_index(&self, index: usize) -> Option<Point<Pixels>> {
        match self {
            Self::Native(layout) => layout.position_for_index(index),
            Self::Custom(data) => data.0.borrow().position(index),
        }
    }
    pub fn trimmed(&self, text: &str) -> bool {
        match self {
            Self::Native(layout) => layout.text() != text,
            Self::Custom(data) => data.0.borrow().trimmed,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LineOptions {
    pub spacing: i32,
    pub color_font: bool,
    pub optical: OpticalMarginAlignment,
    pub bounds: TextLineBounds,
}
impl Default for LineOptions {
    fn default() -> Self {
        Self {
            spacing: 0,
            color_font: true,
            optical: Default::default(),
            bounds: Default::default(),
        }
    }
}
impl LineOptions {
    pub fn custom(self) -> bool {
        self.spacing != 0
            || !self.color_font
            || self.optical != OpticalMarginAlignment::None
            || self.bounds != TextLineBounds::Full
    }
    fn apply(self, line: &mut WrappedLine, w: &Window, width: Option<Pixels>) {
        let mut layout = copy_layout(
            &line.unwrapped_layout,
            line.font_size() * (self.spacing as f32 / 1000.),
            self.color_font,
        );
        if self.optical == OpticalMarginAlignment::TrimSideBearings {
            let ts = w.text_system();
            let first = layout.runs.first().zip(line.text.chars().next());
            let last = layout.runs.last().zip(line.text.chars().last());
            let left = first
                .and_then(|(r, ch)| ts.typographic_bounds(r.font_id, layout.font_size, ch).ok())
                .map_or(px(0.), |b| b.left().max(px(0.)));
            let right = last
                .and_then(|(r, ch)| {
                    let b = ts
                        .typographic_bounds(r.font_id, layout.font_size, ch)
                        .ok()?;
                    let advance = ts.advance(r.font_id, layout.font_size, ch).ok()?;
                    Some((advance.width - b.right()).max(px(0.)))
                })
                .unwrap_or_default();
            for glyph in layout.runs.iter_mut().flat_map(|r| &mut r.glyphs) {
                glyph.position.x -= left;
            }
            layout.width = (layout.width - left - right).max(px(0.));
        }
        let mut boundaries = line.wrap_boundaries.clone();
        if let Some(limit) = width
            && self.spacing != 0
        {
            boundaries.clear();
            let mut left = px(0.);
            let mut prior = None;
            let mut break_at = None;
            let mut glyphs = layout
                .runs
                .iter()
                .enumerate()
                .flat_map(|(run_ix, r)| {
                    r.glyphs
                        .iter()
                        .enumerate()
                        .map(move |(glyph_ix, g)| (WrapBoundary { run_ix, glyph_ix }, g))
                })
                .peekable();
            while let Some((boundary, glyph)) = glyphs.next() {
                if prior == Some(glyph.index) {
                    continue;
                }
                let x = glyph.position.x;
                if glyph.index > 0
                    && line
                        .text
                        .get(..glyph.index)
                        .is_some_and(|s| s.ends_with(char::is_whitespace))
                {
                    break_at = Some((boundary, x));
                }
                let edge = glyphs.peek().map_or(layout.width, |(_, g)| g.position.x);
                if edge - left > limit && x > left {
                    let (at, new_left) = break_at
                        .take()
                        .filter(|(_, v)| *v > left)
                        .unwrap_or((boundary, x));
                    boundaries.push(at);
                    left = new_left;
                }
                prior = Some(glyph.index);
            }
        }
        **line = Arc::new(WrappedLineLayout {
            unwrapped_layout: Arc::new(layout),
            wrap_boundaries: boundaries,
            wrap_width: width,
        });
    }
}

pub(super) struct AdjustedText {
    pub text: SharedString,
    pub runs: Vec<TextRun>,
    pub options: LineOptions,
    pub order: TextReadingOrder,
    pub wrap: bool,
    pub lines: Option<usize>,
    pub trim: TextTrimming,
    pub measured: Measured,
}
impl IntoElement for AdjustedText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for AdjustedText {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let options = self.options;
        let order = self.order;
        let runs = std::mem::take(&mut self.runs);
        let text = self.text.clone();
        let state = self.measured.clone();
        let style = window.text_style();
        let font = style.font();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let ts = window.text_system();
        let id = ts.resolve_font(&font);
        let full = style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());
        let ascent = ts.ascent(id, font_size);
        let descent = ts.descent(id, font_size);
        let cap = ts.cap_height(id, font_size).max(px(1.));
        let baseline = (full + ascent - descent) * 0.5;
        let (top, bottom) = match options.bounds {
            TextLineBounds::Full => (px(0.), full),
            TextLineBounds::TrimToCapHeight => (baseline - cap, full),
            TextLineBounds::TrimToBaseline => (px(0.), baseline),
            TextLineBounds::Tight => (baseline - cap, baseline),
        };
        let height = (bottom - top).max(px(1.));
        let shift = (full - height) * 0.5 - top;
        let wrap = self.wrap;
        let max_lines = self.lines;
        let trim = self.trim;
        let request =
            window.request_measured_layout(Default::default(), move |known, available, w, cx| {
                let limit = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                let width = if wrap { limit } else { None };
                let (value, styles) = if let Some(width) = limit
                    && trim != TextTrimming::None
                {
                    let affix = if trim == TextTrimming::Clip {
                        ""
                    } else {
                        "…"
                    };
                    let from = match trim {
                        TextTrimming::StartEllipsis => TruncateFrom::Start,
                        TextTrimming::MiddleEllipsis => TruncateFrom::Middle,
                        _ => TruncateFrom::End,
                    };
                    let mut line_wrapper = cx.text_system().line_wrapper(font.clone(), font_size);
                    line_wrapper.truncate_wrapped_line(
                        text.clone(),
                        width,
                        max_lines.unwrap_or(1),
                        affix,
                        &runs,
                        from,
                    )
                } else {
                    (text.clone(), std::borrow::Cow::Borrowed(runs.as_slice()))
                };
                let shaped = w
                    .text_system()
                    .shape_text(value.clone(), font_size, &styles, width, max_lines)
                    .unwrap_or_default()
                    .into_vec();
                let mut measured = size(px(0.), px(0.));
                let mut lines = Vec::with_capacity(shaped.len());
                let mut offset = 0;
                for mut line in shaped {
                    if options.custom() {
                        options.apply(&mut line, w, width);
                    }
                    let mut visual = Vec::new();
                    if VisualLine::needed(&line.text, order) {
                        let direction = if order.is_rtl(&line.text) {
                            TextReadingOrder::RightToLeft
                        } else {
                            TextReadingOrder::LeftToRight
                        };
                        let mut start = 0;
                        let breaks = line
                            .wrap_boundaries()
                            .iter()
                            .map(|b| line.runs()[b.run_ix].glyphs[b.glyph_ix].index)
                            .chain([line.text.len()]);
                        for end in breaks {
                            let Some(part) = line.text.get(start..end) else {
                                continue;
                            };
                            if part.is_empty() {
                                continue;
                            }
                            let mut glyphs = VisualLine::shape(
                                part,
                                &bidi::slice_runs(&styles, offset + start..offset + end),
                                font_size,
                                direction,
                                font_size * (options.spacing as f32 / 1000.),
                                w,
                            );
                            if !options.color_font {
                                glyphs.monochrome();
                            }
                            measured.width = measured.width.max(glyphs.width().ceil());
                            visual.push(VisualRow { start, glyphs });
                            start = end;
                        }
                    } else {
                        measured.width = measured.width.max(line.width().ceil());
                    }
                    measured.height += line.size(height).height;
                    offset += line.len() + 1;
                    lines.push(Paragraph { line, visual });
                }
                let mut clipped = value != text || offset.saturating_sub(1) < value.len();
                if let Some(max) = max_lines {
                    let h = height * max;
                    clipped |= measured.height > h;
                    measured.height = measured.height.min(h);
                }
                state.0.replace(Measurement {
                    lines,
                    height,
                    bounds: Default::default(),
                    trimmed: clipped,
                    baseline: baseline - top,
                    shift_y: shift,
                    align: style.text_align,
                });
                measured
            });
        (request, ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
        self.measured.0.borrow_mut().bounds = bounds;
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        let m = self.measured.0.borrow();
        let mut pos = bounds.origin + point(px(0.), m.shift_y);
        for Paragraph { line, visual } in &m.lines {
            if visual.is_empty() {
                let _ = line.paint_background(pos, m.height, m.align, Some(bounds), w, cx);
                let _ = line.paint(pos, m.height, m.align, Some(bounds), w, cx);
            } else {
                for (i, row) in visual.iter().enumerate() {
                    let origin = pos + point(m.line_x(row.glyphs.width()), m.height * i);
                    row.glyphs.paint(origin, m.height, true, w, cx);
                    row.glyphs.paint(origin, m.height, false, w, cx);
                }
            }
            pos.y += line.size(m.height).height;
        }
    }
}
