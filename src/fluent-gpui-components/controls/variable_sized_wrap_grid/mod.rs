//! WinUI VariableSizedWrapGrid. The placement cursor only moves forward.
//! A span that wraps to a new line leaves earlier gaps empty.
use super::panel_layout::{Arrange, PanelBody};
use crate::{ContentAlignment, PanelOrientation};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, IntoElement, ParentElement, Pixels, RenderOnce,
    Size, StyleRefinement, Styled, Window, div, point, px, size,
};

#[derive(Default)]
struct Slots {
    alignment: [ContentAlignment; 2],
    vertical: bool,
    width: Option<f32>,
    height: Option<f32>,
    limit: usize,
    spans: Vec<(usize, usize)>,
}
impl Slots {
    fn place(&self, space: [f32; 2], cell: [f32; 2]) -> Vec<Bounds<Pixels>> {
        let axis = usize::from(self.vertical);
        let mut line = (space[axis] / cell[axis]).floor().max(1.) as usize;
        if self.limit > 0 {
            line = line.min(self.limit)
        }
        // Only remember the first unoccupied line for each lane. This avoids
        // allocating a rectangular occupancy matrix for tall spans.
        let mut ends = Vec::<usize>::new();
        let (mut u, mut v) = (0, 0usize);
        let mut slots: Vec<_> = self
            .spans
            .iter()
            .map(|&(rows, cols)| {
                let (du, dv) = if self.vertical {
                    (rows, cols)
                } else {
                    (cols, rows)
                };
                let du = du.clamp(1, line);
                loop {
                    if u > line - du {
                        u = 0;
                        v += 1;
                    }
                    if ends.len() < u + du {
                        ends.resize(u + du, 0)
                    }
                    if let Some(last) = ends[u..u + du].iter().rposition(|&end| end > v) {
                        u += last + 1;
                    } else {
                        break;
                    }
                }
                ends[u..u + du].fill(v + dv);
                let (x, y, w, h) = if self.vertical {
                    (v, u, dv, du)
                } else {
                    (u, v, du, dv)
                };
                u += du;
                Bounds::new(
                    point(px(x as f32 * cell[0]), px(y as f32 * cell[1])),
                    size(px(w as f32 * cell[0]), px(h as f32 * cell[1])),
                )
            })
            .collect();
        for (i, align) in self.alignment.iter().enumerate() {
            if *align == ContentAlignment::Start {
                continue;
            }
            let max = slots
                .iter()
                .map(|b| f32::from(if i == 0 { b.right() } else { b.bottom() }))
                .fold(0., f32::max);
            let extra = (space[i] - max).max(0.);
            for slot in &mut slots {
                let (origin, width) = if i == 0 {
                    (&mut slot.origin.x, &mut slot.size.width)
                } else {
                    (&mut slot.origin.y, &mut slot.size.height)
                };
                match align {
                    ContentAlignment::Start => {}
                    ContentAlignment::Center => *origin += px(extra / 2.),
                    ContentAlignment::End => *origin += px(extra),
                    ContentAlignment::Stretch => {
                        let spacing = extra / (max / cell[i]).max(1.);
                        *origin += px((f32::from(*origin) / cell[i] + 0.5) * spacing);
                        *width += px((f32::from(*width) / cell[i] - 1.) * spacing)
                    }
                }
            }
        }
        slots
    }
}
impl Arrange for Slots {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let Some(first) = children.first_mut() else {
            return vec![];
        };
        let measured = if self.width.is_none() || self.height.is_none() {
            first.layout_as_root(
                size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                w,
                cx,
            )
        } else {
            Size::default()
        };
        self.place(
            [space.width.into(), space.height.into()],
            [
                self.width.unwrap_or(measured.width.into()).max(1.),
                self.height.unwrap_or(measured.height.into()).max(1.),
            ],
        )
    }
}
#[derive(IntoElement)]
pub struct VariableSizedWrapGrid {
    root: Div,
    slots: Slots,
    children: Vec<AnyElement>,
}
pub fn variable_sized_wrap_grid() -> VariableSizedWrapGrid {
    VariableSizedWrapGrid {
        root: div(),
        slots: Slots {
            vertical: true,
            ..Default::default()
        },
        children: vec![],
    }
}
impl VariableSizedWrapGrid {
    pub fn horizontal_children_alignment(mut self, v: ContentAlignment) -> Self {
        self.slots.alignment[0] = v;
        self
    }
    pub fn vertical_children_alignment(mut self, v: ContentAlignment) -> Self {
        self.slots.alignment[1] = v;
        self
    }
    pub fn item_width(mut self, width: f32) -> Self {
        self.slots.width = width.is_finite().then_some(width.max(1.));
        self
    }
    pub fn item_height(mut self, height: f32) -> Self {
        self.slots.height = height.is_finite().then_some(height.max(1.));
        self
    }
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.slots.vertical = axis == PanelOrientation::Vertical;
        self
    }
    pub fn maximum_rows_or_columns(mut self, n: usize) -> Self {
        self.slots.limit = n;
        self
    }
    pub fn cell_span(mut self, rows: usize, cols: usize, child: impl IntoElement) -> Self {
        self.slots
            .spans
            .push((rows.clamp(1, 65535), cols.clamp(1, 65535)));
        self.children.push(child.into_any_element());
        self
    }
}
impl ParentElement for VariableSizedWrapGrid {
    fn extend(&mut self, items: impl IntoIterator<Item = AnyElement>) {
        self.children
            .extend(items.into_iter().inspect(|_| self.slots.spans.push((1, 1))));
    }
}
impl Styled for VariableSizedWrapGrid {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for VariableSizedWrapGrid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.root.child(PanelBody {
            algorithm: self.slots,
            children: self.children,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spans_do_not_backfill_earlier_gaps() {
        let mut s = Slots {
            limit: 6,
            spans: vec![
                (1, 1),
                (2, 1),
                (1, 1),
                (1, 1),
                (1, 1),
                (1, 3),
                (1, 1),
                (1, 1),
            ],
            ..Default::default()
        };
        let p = s.place([480., 288.], [60., 48.]);
        assert_eq!(p[5].origin, point(px(120.), px(48.)));
        assert_eq!(p[7].origin, point(px(0.), px(96.)));
        s.vertical = true;
        let p = s.place([480., 288.], [60., 48.]);
        assert_eq!(p[5].origin, point(px(60.), px(0.)));
        assert_eq!(p[5].size, size(px(180.), px(48.)));
    }
}
