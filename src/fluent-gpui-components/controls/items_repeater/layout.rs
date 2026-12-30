use crate::{StaggeredLayout, WrapLayout, controls::staggered_panel::Columns};
use gpui::{Bounds, Pixels, point, px, size};
use std::rc::Rc;

#[derive(Clone)]
pub enum RepeaterLayout {
    Staggered(StaggeredLayout),
    Wrap(WrapLayout),
}
impl From<StaggeredLayout> for RepeaterLayout {
    fn from(s: StaggeredLayout) -> Self {
        Self::Staggered(s)
    }
}
impl From<WrapLayout> for RepeaterLayout {
    fn from(s: WrapLayout) -> Self {
        Self::Wrap(s)
    }
}

pub(in crate::controls) struct Index {
    layout: RepeaterLayout,
    cross: f32,
    pub columns: usize,
    pub rects: Vec<Bounds<Pixels>>,
    // Starts and prefix maxima are monotonic, even for very tall tiles.
    ends: Vec<f32>,
}
impl RepeaterLayout {
    pub(in crate::controls) fn sideways(&self) -> bool {
        matches!(self,Self::Wrap(layout) if layout.vertical)
    }
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Staggered(a), Self::Staggered(b)) => {
                a.stretch == b.stretch
                    && a.width == b.width
                    && a.gap == b.gap
                    && Rc::ptr_eq(&a.height, &b.height)
            }
            (Self::Wrap(a), Self::Wrap(b)) => {
                a.vertical == b.vertical && a.gap == b.gap && Rc::ptr_eq(&a.measure, &b.measure)
            }
            _ => false,
        }
    }
    pub(in crate::controls) fn measure(&self, cross: f32, count: usize) -> Index {
        let mut rects = Vec::with_capacity(count);
        let mut columns = 1;
        match self {
            Self::Staggered(s) => {
                let mut cols = match s.stretch {
                    crate::StaggeredLayoutItemsStretch::Fill => {
                        Columns::virtual_fill(cross, s.width, s.gap[0], s.gap[1])
                    }
                    crate::StaggeredLayoutItemsStretch::None => {
                        Columns::fixed(cross, s.width, s.gap[0], s.gap[1])
                    }
                };
                columns = cols.ends.len();
                for i in 0..count {
                    rects.push(cols.push((s.height)(i, cols.width).max(1.)));
                }
            }
            Self::Wrap(s) => {
                let (mut x, mut y, mut line) = (0., 0., 0f32);
                let mut n = 0;
                let swap = |a, b| if s.vertical { (b, a) } else { (a, b) };
                let (gx, gy) = swap(s.gap[0], s.gap[1]);
                for i in 0..count {
                    let (w, h) = (s.measure)(i);
                    let (w, h) = swap(w.max(1.), h.max(1.));
                    let w = w.min(cross);
                    if n > 0 && x + w > cross {
                        x = 0.;
                        y += line + gy;
                        line = 0.;
                        n = 0;
                    }
                    let (left, top) = swap(x, y);
                    let (width, height) = swap(w, h);
                    rects.push(Bounds::new(
                        point(px(left), px(top)),
                        size(px(width), px(height)),
                    ));
                    x += w + gx;
                    line = line.max(h);
                    n += 1;
                    columns = columns.max(n);
                }
            }
        }
        let mut extent = 0f32;
        let ends = rects
            .iter()
            .map(|b| {
                extent = extent.max(
                    if self.sideways() {
                        b.right()
                    } else {
                        b.bottom()
                    }
                    .into(),
                );
                extent
            })
            .collect();
        Index {
            layout: self.clone(),
            cross,
            columns,
            rects,
            ends,
        }
    }
}
impl Index {
    pub fn matches(&self, layout: &RepeaterLayout, cross: f32, count: usize) -> bool {
        self.cross == cross && self.rects.len() == count && self.layout.same(layout)
    }
    pub fn extent(&self) -> f32 {
        self.ends.last().copied().unwrap_or_default()
    }
    pub fn span(&self, b: Bounds<Pixels>) -> (f32, f32) {
        if self.layout.sideways() {
            (b.left().into(), b.right().into())
        } else {
            (b.top().into(), b.bottom().into())
        }
    }
    pub fn visible(
        &self,
        start: f32,
        end: f32,
    ) -> impl Iterator<Item = (usize, Bounds<Pixels>)> + '_ {
        let first = self.ends.partition_point(|&v| v <= start);
        self.rects
            .iter()
            .copied()
            .enumerate()
            .skip(first)
            .take_while(move |(_, b)| self.span(*b).0 < end)
            .filter(move |(_, b)| self.span(*b).1 > start)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masonry_retains_tall_tiles_and_fills_shortest_column() {
        let s = RepeaterLayout::from(
            StaggeredLayout::new(|i, _| if i == 0 { 500. } else { 50. }).desired_column_width(100.),
        );
        let index = s.measure(200., 100);
        assert_eq!(index.rects[2].origin, point(px(100.), px(50.)));
        assert_eq!(
            index.visible(200., 250.).map(|v| v.0).collect::<Vec<_>>(),
            [0, 5]
        );
    }
    #[test]
    fn wrap_uses_largest_cross_size_in_each_line() {
        let layout = WrapLayout::new(|i| if i == 1 { (42., 30.) } else { (50., 12.) }).spacing(6.);
        let idx = RepeaterLayout::from(layout.clone()).measure(100., 3);
        assert_eq!(idx.rects[2].top(), px(36.));
        let idx = RepeaterLayout::from(layout.orientation(crate::PanelOrientation::Vertical))
            .measure(48., 3);
        assert_eq!(idx.rects[2].left(), px(56.));
        assert_eq!(idx.extent(), 106.);
    }
}
