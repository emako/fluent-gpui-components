//! WinUI-style fixed, content-sized and proportional grid tracks. Row and
//! column indices are zero-based. Children are measured at their assigned
//! column width before row heights are resolved.
use super::grid_splitter::{GridResizeBehavior, GridSplitter, MeasuredPair, PairSlot};
use super::panel_layout::{Arrange, PanelBody};
use crate::ResizeAxis;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderOnce, Size, StyleRefinement, Styled, Window, div, point, px, size,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridLength {
    Pixel(f32),
    Auto,
    Star(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridTrack {
    length: GridLength,
    min: f32,
    max: f32,
}
impl GridTrack {
    pub fn pixels(width: f32) -> Self {
        GridLength::Pixel(width).into()
    }
    pub fn auto() -> Self {
        GridLength::Auto.into()
    }
    pub fn star(weight: f32) -> Self {
        GridLength::Star(weight).into()
    }
    pub fn min(mut self, min: f32) -> Self {
        self.min = min.max(0.);
        self.max = self.max.max(self.min);
        self
    }
    pub fn max(mut self, max: f32) -> Self {
        self.max = max.max(self.min);
        self
    }
    fn star_weight(self) -> f32 {
        if let GridLength::Star(w) = self.length
            && w.is_finite()
        {
            w.max(0.)
        } else {
            0.
        }
    }
}
impl From<GridLength> for GridTrack {
    fn from(length: GridLength) -> Self {
        Self {
            length,
            min: 0.,
            max: f32::INFINITY,
        }
    }
}
impl From<f32> for GridTrack {
    fn from(width: f32) -> Self {
        Self::pixels(width)
    }
}

#[derive(Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
}
impl Span {
    fn bounded(start: usize, amount: usize, tracks: usize) -> Self {
        let start = start.min(tracks - 1);
        Self {
            start,
            end: start.saturating_add(amount.max(1)).min(tracks),
        }
    }
    fn gaps(self, gap: f32) -> f32 {
        (self.end - self.start - 1) as f32 * gap
    }
    fn extent(self, widths: &[f32], gap: f32) -> f32 {
        widths[self.start..self.end].iter().sum::<f32>() + self.gaps(gap)
    }
    fn origin(self, widths: &[f32], gap: f32) -> f32 {
        widths[..self.start].iter().sum::<f32>() + self.start as f32 * gap
    }
}

fn resolve(
    tracks: &[GridTrack],
    available: f32,
    gap: f32,
    mut measured: Vec<(Span, f32)>,
) -> Vec<f32> {
    let mut widths = tracks
        .iter()
        .map(|t| match t.length {
            GridLength::Pixel(n) if n.is_finite() => n.clamp(t.min, t.max),
            _ => t.min,
        })
        .collect::<Vec<_>>();
    // Single-track measurements constrain auto tracks first. A spanning
    // element can then grow the auto tracks not already at their maximum.
    measured.sort_by_key(|(span, _)| span.end - span.start);
    for (span, need) in measured {
        if tracks[span.start..span.end]
            .iter()
            .any(|t| t.star_weight() > 0.)
        {
            continue;
        }
        let mut remaining = need - span.extent(&widths, gap);
        while remaining > 0.001 {
            let grow = (span.start..span.end)
                .filter(|&i| tracks[i].length == GridLength::Auto && widths[i] < tracks[i].max)
                .count();
            if grow == 0 {
                break;
            }
            let share = remaining / grow as f32;
            let mut added = 0.;
            for i in span.start..span.end {
                if tracks[i].length == GridLength::Auto {
                    let old = widths[i];
                    widths[i] = (old + share).min(tracks[i].max);
                    added += widths[i] - old;
                }
            }
            if added <= 0.001 {
                break;
            }
            remaining -= added;
        }
    }
    let fixed = tracks
        .iter()
        .zip(&widths)
        .filter(|(t, _)| t.star_weight() == 0.)
        .map(|(_, w)| *w)
        .sum::<f32>();
    let room = (available - gap * tracks.len().saturating_sub(1) as f32 - fixed).max(0.);
    let smallest = tracks
        .iter()
        .map(|t| t.star_weight())
        .filter(|&w| w > 0.)
        .fold(f32::INFINITY, f32::min);
    if smallest.is_finite() {
        // Find the shared star unit after applying every minimum and maximum.
        // f64 keeps fractional weights stable when column ratios vary widely.
        let (mut lo, mut hi) = (0., room as f64 / smallest as f64);
        for _ in 0..48 {
            let unit = (lo + hi) * 0.5;
            let used = tracks
                .iter()
                .filter(|t| t.star_weight() > 0.)
                .map(|t| (unit * t.star_weight() as f64).clamp(t.min as f64, t.max as f64))
                .sum::<f64>();
            if used >= room as f64 {
                hi = unit
            } else {
                lo = unit
            }
        }
        for (t, w) in tracks.iter().zip(&mut widths) {
            if t.star_weight() > 0. {
                *w = ((hi * t.star_weight() as f64) as f32).clamp(t.min, t.max)
            }
        }
    }
    widths
}

struct Cell {
    row: usize,
    column: usize,
    rows: usize,
    columns: usize,
}
struct Geometry {
    splitters: Vec<SplitterPlacement>,
    columns: Vec<GridTrack>,
    rows: Vec<GridTrack>,
    gap_x: f32,
    gap_y: f32,
    cells: Vec<Cell>,
}
struct SplitterPlacement {
    at: usize,
    axis: ResizeAxis,
    extent: f32,
    behavior: GridResizeBehavior,
    slot: PairSlot,
}
impl SplitterPlacement {
    fn arrange(
        &self,
        tracks: &[GridTrack],
        lengths: &[f32],
        gap: f32,
        space: Size<Pixels>,
    ) -> Bounds<Pixels> {
        let Some((a, b)) = self.behavior.pair(self.at, tracks.len()) else {
            return Bounds::default();
        };
        self.slot.set(Some(MeasuredPair {
            lengths: [lengths[a], lengths[b]],
            limits: [a, b].map(|j| (tracks[j].min, tracks[j].max)),
        }));
        let start = Span::bounded(self.at, 1, tracks.len()).origin(lengths, gap);
        let remaining = (lengths[self.at] - self.extent).max(0.);
        let origin = px(start
            + match self.behavior {
                GridResizeBehavior::PreviousAndNext => remaining * 0.5,
                GridResizeBehavior::PreviousAndCurrent => 0.,
                GridResizeBehavior::CurrentAndNext => remaining,
            });
        match self.axis {
            ResizeAxis::Width => {
                Bounds::new(point(origin, px(0.)), size(px(self.extent), space.height))
            }
            ResizeAxis::Height => {
                Bounds::new(point(px(0.), origin), size(space.width, px(self.extent)))
            }
        }
    }
}
impl Arrange for Geometry {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let columns = |c: &Cell| Span::bounded(c.column, c.columns, self.columns.len());
        let rows = |c: &Cell| Span::bounded(c.row, c.rows, self.rows.len());
        let measure = |tracks: &[GridTrack], span: Span| {
            tracks[span.start..span.end]
                .iter()
                .any(|t| t.length == GridLength::Auto)
        };
        let grips = |axis, len| {
            self.splitters
                .iter()
                .filter(move |g| {
                    g.axis == axis
                        && g.behavior == GridResizeBehavior::PreviousAndNext
                        && g.at < len
                })
                .map(move |g| (Span::bounded(g.at, 1, len), g.extent))
        };
        let auto = children
            .iter_mut()
            .zip(&self.cells)
            .filter_map(|(element, c)| {
                let span = columns(c);
                measure(&self.columns, span).then(|| {
                    (
                        span,
                        element
                            .layout_as_root(
                                size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                                w,
                                cx,
                            )
                            .width
                            .into(),
                    )
                })
            })
            .chain(grips(ResizeAxis::Width, self.columns.len()))
            .collect();
        let x = resolve(&self.columns, space.width.into(), self.gap_x, auto);
        let auto = children
            .iter_mut()
            .zip(&self.cells)
            .filter_map(|(element, c)| {
                let span = rows(c);
                measure(&self.rows, span).then(|| {
                    let width = px(columns(c).extent(&x, self.gap_x));
                    (
                        span,
                        element
                            .layout_as_root(
                                size(AvailableSpace::Definite(width), AvailableSpace::MaxContent),
                                w,
                                cx,
                            )
                            .height
                            .into(),
                    )
                })
            })
            .chain(grips(ResizeAxis::Height, self.rows.len()))
            .collect();
        let y = resolve(&self.rows, space.height.into(), self.gap_y, auto);
        self.cells
            .iter()
            .map(|c| {
                let (col, row) = (columns(c), rows(c));
                Bounds::new(
                    point(
                        px(col.origin(&x, self.gap_x)),
                        px(row.origin(&y, self.gap_y)),
                    ),
                    size(
                        px(col.extent(&x, self.gap_x)),
                        px(row.extent(&y, self.gap_y)),
                    ),
                )
            })
            .chain(self.splitters.iter().map(|s| match s.axis {
                ResizeAxis::Width => s.arrange(&self.columns, &x, self.gap_x, space),
                ResizeAxis::Height => s.arrange(&self.rows, &y, self.gap_y, space),
            }))
            .collect()
    }
}

/// A grid fills its assigned bounds. Give it a height in an unbounded stack.
#[derive(IntoElement)]
pub struct Grid {
    grips: Vec<GridSplitter>,
    panel: Div,
    geometry: Geometry,
    children: Vec<AnyElement>,
}
pub fn grid() -> Grid {
    Grid {
        grips: Vec::new(),
        panel: div().size_full(),
        geometry: Geometry {
            splitters: Vec::new(),
            columns: vec![],
            rows: vec![],
            gap_x: 0.,
            gap_y: 0.,
            cells: vec![],
        },
        children: vec![],
    }
}
impl Grid {
    pub fn column_splitter(self, index: usize, grip: GridSplitter) -> Self {
        self.splitter(index, ResizeAxis::Width, grip)
    }
    pub fn row_splitter(self, index: usize, grip: GridSplitter) -> Self {
        self.splitter(index, ResizeAxis::Height, grip)
    }
    fn splitter(mut self, at: usize, axis: ResizeAxis, mut grip: GridSplitter) -> Self {
        let slot = PairSlot::default();
        grip.measured = Some(slot.clone());
        self.geometry.splitters.push(SplitterPlacement {
            at,
            axis,
            extent: grip.extent(),
            behavior: grip.behavior,
            slot,
        });
        self.grips.push(grip.axis(axis));
        self
    }
    pub fn columns(mut self, tracks: impl IntoIterator<Item = impl Into<GridTrack>>) -> Self {
        self.geometry.columns = tracks.into_iter().map(Into::into).collect();
        self
    }
    pub fn rows(mut self, tracks: impl IntoIterator<Item = impl Into<GridTrack>>) -> Self {
        self.geometry.rows = tracks.into_iter().map(Into::into).collect();
        self
    }
    pub fn column_spacing(mut self, gap: f32) -> Self {
        self.geometry.gap_x = gap.max(0.);
        self
    }
    pub fn row_spacing(mut self, gap: f32) -> Self {
        self.geometry.gap_y = gap.max(0.);
        self
    }
    pub fn cell(self, row: usize, column: usize, child: impl IntoElement) -> Self {
        self.cell_span(row, column, 1, 1, child)
    }
    pub fn cell_span(
        mut self,
        row: usize,
        column: usize,
        rows: usize,
        columns: usize,
        child: impl IntoElement,
    ) -> Self {
        self.geometry.cells.push(Cell {
            row,
            column,
            rows,
            columns,
        });
        self.children
            .push(div().size_full().child(child).into_any_element());
        self
    }
}
impl Styled for Grid {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl RenderOnce for Grid {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if self.geometry.columns.is_empty() {
            self.geometry.columns.push(GridTrack::star(1.))
        }
        if self.geometry.rows.is_empty() {
            self.geometry.rows.push(GridTrack::star(1.))
        }
        // A grip is measured after both sets of tracks and painted above
        // the cells. Only its actual strip blocks underlying hit targets.
        self.children.extend(
            self.grips
                .into_iter()
                .map(|grip| div().size_full().occlude().child(grip).into_any_element()),
        );
        self.panel.child(PanelBody {
            algorithm: self.geometry,
            children: self.children,
        })
    }
}

pub(super) fn track_widths(tracks: &[GridTrack], available: f32) -> Vec<f32> {
    resolve(tracks, available, 0., Vec::new())
}
