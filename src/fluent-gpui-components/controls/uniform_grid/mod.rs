//! Equal star tracks with automatic placement in row or column order.
use crate::{Grid, GridTrack, PanelOrientation, grid};
use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
};

#[derive(Clone, Copy, Default)]
struct Slot {
    fixed: Option<(usize, usize)>,
    rows: usize,
    columns: usize,
}

#[derive(Default)]
struct Layout {
    rows: usize,
    columns: usize,
    first: usize,
    vertical: bool,
}

impl Layout {
    fn dimensions(&self, count: usize) -> (usize, usize) {
        let count = count.max(1);
        let square = |n: usize| (n as f64).sqrt().ceil() as usize;
        let offset = |cols| if self.first < cols { self.first } else { 0 };
        match (self.rows, self.columns) {
            (0, 0) => {
                let side = square(count + offset(square(count)));
                (side, side)
            }
            (0, c) => ((count + offset(c)).div_ceil(c), c),
            (r, 0) => (r, (count + offset(count.div_ceil(r))).div_ceil(r)),
            dims => dims,
        }
    }

    fn place(&self, slots: &[Slot]) -> (usize, usize, Vec<Option<(usize, usize)>>) {
        let count = slots.iter().map(|s| s.rows * s.columns).sum();
        let (rows, cols) = if self.vertical {
            let transposed = Layout {
                rows: self.columns,
                columns: self.rows,
                ..*self
            };
            let (cols, rows) = transposed.dimensions(count);
            (rows, cols)
        } else {
            self.dimensions(count)
        };
        let mut used = vec![false; rows * cols];
        let mut positions = vec![None; slots.len()];
        // Reserve explicit positions before flowing the remaining children.
        let line = if self.vertical { rows } else { cols };
        let mut cursor = if self.first < line { self.first } else { 0 };
        for fixed in [true, false] {
            for (i, s) in slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.fixed.is_some() == fixed)
            {
                let (r, c) = if let Some((r, c)) = s.fixed {
                    if r >= rows || c >= cols {
                        continue;
                    }
                    (r, c)
                } else {
                    let mut next = None;
                    while cursor < used.len() {
                        let (r, c) = if self.vertical {
                            (cursor % rows, cursor / rows)
                        } else {
                            (cursor / cols, cursor % cols)
                        };
                        cursor += 1;
                        let end = c.saturating_add(s.columns).min(cols);
                        if (r..r.saturating_add(s.rows).min(rows))
                            .all(|row| !used[row * cols + c..row * cols + end].contains(&true))
                        {
                            next = Some((r, c));
                            break;
                        }
                    }
                    let Some(pos) = next else { continue };
                    pos
                };
                positions[i] = Some((r, c));
                for row in r..r.saturating_add(s.rows).min(rows) {
                    used[row * cols + c..row * cols + c.saturating_add(s.columns).min(cols)]
                        .fill(true);
                }
            }
        }
        (rows, cols, positions)
    }
}

/// Fills its assigned bounds. Zero rows or columns select automatic sizing.
/// When both dimensions are fixed, excess children are skipped.
#[derive(IntoElement)]
pub struct UniformGrid {
    grid: Grid,
    layout: Layout,
    slots: Vec<Slot>,
    children: Vec<AnyElement>,
}
pub fn uniform_grid() -> UniformGrid {
    UniformGrid {
        grid: grid(),
        layout: Layout::default(),
        slots: vec![],
        children: vec![],
    }
}
impl UniformGrid {
    pub fn rows(mut self, rows: usize) -> Self {
        self.layout.rows = rows;
        self
    }
    pub fn columns(mut self, columns: usize) -> Self {
        self.layout.columns = columns;
        self
    }
    pub fn first_column(mut self, offset: usize) -> Self {
        self.layout.first = offset;
        self
    }
    pub fn orientation(mut self, direction: PanelOrientation) -> Self {
        self.layout.vertical = matches!(direction, PanelOrientation::Vertical);
        self
    }
    pub fn row_spacing(mut self, gap: f32) -> Self {
        self.grid = self.grid.row_spacing(gap);
        self
    }
    pub fn column_spacing(mut self, gap: f32) -> Self {
        self.grid = self.grid.column_spacing(gap);
        self
    }
    pub fn spacing(self, gap: f32) -> Self {
        self.row_spacing(gap).column_spacing(gap)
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
        self.push(Some((row, column)), rows, columns, child.into_any_element());
        self
    }
    pub fn span(mut self, rows: usize, columns: usize, child: impl IntoElement) -> Self {
        self.push(None, rows, columns, child.into_any_element());
        self
    }
    fn push(
        &mut self,
        fixed: Option<(usize, usize)>,
        rows: usize,
        columns: usize,
        child: AnyElement,
    ) {
        self.slots.push(Slot {
            fixed,
            rows: rows.max(1),
            columns: columns.max(1),
        });
        self.children.push(child);
    }
}
impl Styled for UniformGrid {
    fn style(&mut self) -> &mut StyleRefinement {
        self.grid.style()
    }
}
impl ParentElement for UniformGrid {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        for child in elements {
            self.push(None, 1, 1, child)
        }
    }
}
impl RenderOnce for UniformGrid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (rows, cols, positions) = self.layout.place(&self.slots);
        let tracks = |n| std::iter::repeat_n(GridTrack::star(1.), n);
        let mut panel = self.grid.rows(tracks(rows)).columns(tracks(cols));
        for ((s, child), pos) in self.slots.into_iter().zip(self.children).zip(positions) {
            if let Some((row, col)) = pos {
                panel = panel.cell_span(row, col, s.rows, s.columns, child);
            }
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ONE: Slot = Slot {
        fixed: None,
        rows: 1,
        columns: 1,
    };
    #[test]
    fn automatic_dimensions_and_offset() {
        let mut layout = Layout::default();
        assert_eq!(layout.dimensions(5), (3, 3));
        layout.columns = 3;
        layout.first = 1;
        assert_eq!(layout.dimensions(6), (3, 3));
        layout.first = 3;
        assert_eq!(layout.dimensions(6), (2, 3));
    }
    #[test]
    fn vertical_offset_and_fixed_cells_are_respected() {
        let layout = Layout {
            rows: 3,
            columns: 0,
            first: 2,
            vertical: true,
        };
        assert_eq!(layout.place(&[ONE, ONE]).2, [Some((2, 0)), Some((0, 1))]);
        let layout = Layout {
            rows: 2,
            columns: 3,
            ..Default::default()
        };
        let fixed = Slot {
            fixed: Some((0, 1)),
            ..ONE
        };
        let tall = Slot { rows: 2, ..ONE };
        assert_eq!(
            layout.place(&[tall, fixed, tall]).2,
            [Some((0, 0)), Some((0, 1)), Some((0, 2))]
        );
    }
    #[test]
    fn reserves_spans_and_omits_overflow() {
        let layout = Layout {
            rows: 2,
            columns: 2,
            vertical: true,
            first: 0,
        };
        let fixed = Slot {
            fixed: Some((0, 0)),
            columns: 2,
            ..ONE
        };
        assert_eq!(
            layout.place(&[ONE, fixed, ONE, ONE]).2,
            [Some((1, 0)), Some((0, 0)), Some((1, 1)), None]
        );
    }
}
