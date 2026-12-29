//! Use GridSplitter::new with Grid::column_splitter or Grid::row_splitter
//! to derive both extents and constraints from the actual layout. Standalone
//! grips can still use grid_splitter(id, before, after) with explicit extents.
use crate::{ContentSizer, ResizeAxis, content_sizer, controls::callbacks::UiPair};
use gpui::{App, ElementId, IntoElement, RenderOnce, Window};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridResizeBehavior {
    /// Centered in its own track.
    #[default]
    PreviousAndNext,
    /// Overlay the trailing edge of the current track.
    CurrentAndNext,
    /// Overlay the leading edge of the current track.
    PreviousAndCurrent,
}
impl GridResizeBehavior {
    pub(super) fn pair(self, index: usize, count: usize) -> Option<(usize, usize)> {
        let a = if self == Self::CurrentAndNext {
            index
        } else {
            index.checked_sub(1)?
        };
        let b = if self == Self::PreviousAndCurrent {
            index
        } else {
            index.checked_add(1)?
        };
        (b < count).then_some((a, b))
    }
}
#[derive(Clone, Copy)]
pub(super) struct MeasuredPair {
    pub lengths: [f32; 2],
    pub limits: [(f32, f32); 2],
}
pub(super) type PairSlot = Rc<std::cell::Cell<Option<MeasuredPair>>>;

#[derive(IntoElement)]
pub struct GridSplitter {
    pub(super) behavior: GridResizeBehavior,
    pub(super) measured: Option<PairSlot>,
    grip: ContentSizer,
    total: f32,
    before: (f32, f32),
    after: (f32, f32),
    changed: Option<UiPair<f32, f32>>,
}
pub fn grid_splitter(id: impl Into<ElementId>, before: f32, after: f32) -> GridSplitter {
    let total = before.max(0.) + after.max(0.);
    GridSplitter {
        behavior: Default::default(),
        measured: None,
        grip: content_sizer(id, before),
        total,
        before: (0., total),
        after: (0., total),
        changed: None,
    }
}
impl GridSplitter {
    pub fn new(id: impl Into<ElementId>) -> Self {
        grid_splitter(id, 0., 0.)
            .before_limits(0., f32::MAX)
            .after_limits(0., f32::MAX)
    }
    pub fn resize_behavior(mut self, behavior: GridResizeBehavior) -> Self {
        self.behavior = behavior;
        self
    }
    pub(super) fn extent(&self) -> f32 {
        self.grip.thickness
    }
    pub fn orientation(mut self, orientation: crate::PanelOrientation) -> Self {
        self.grip = self.grip.orientation(orientation);
        self
    }
    pub fn flow_direction(mut self, flow: crate::FlowDirection) -> Self {
        self.grip = self.grip.flow_direction(flow);
        self
    }
    pub fn style(mut self, style: crate::SizerStyle) -> Self {
        self.grip = self.grip.style(style);
        self
    }
    pub fn thumb_visible(mut self, visible: bool) -> Self {
        self.grip = self.grip.thumb_visible(visible);
        self
    }
    pub fn drag_increment(mut self, step: f32) -> Self {
        self.grip = self.grip.drag_increment(step);
        self
    }
    pub fn keyboard_increment(mut self, step: f32) -> Self {
        self.grip = self.grip.keyboard_increment(step);
        self
    }
    pub fn reversed(mut self, v: bool) -> Self {
        self.grip = self.grip.reversed(v);
        self
    }
    pub fn accessible_name(mut self, name: impl Into<gpui::SharedString>) -> Self {
        self.grip = self.grip.accessible_name(name);
        self
    }
    /// Width resizes columns (default), height resizes rows.
    pub fn axis(mut self, axis: ResizeAxis) -> Self {
        self.grip = self.grip.axis(axis);
        self
    }
    pub fn before_limits(mut self, min: f32, max: f32) -> Self {
        self.before = (min.max(0.), max.max(min).max(0.));
        self
    }
    pub fn after_limits(mut self, min: f32, max: f32) -> Self {
        self.after = (min.max(0.), max.max(min).max(0.));
        self
    }
    pub fn increment(mut self, step: f32) -> Self {
        self.grip = self.grip.increment(step);
        self
    }
    pub fn thickness(mut self, width: f32) -> Self {
        self.grip = self.grip.thickness(width);
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.grip = self.grip.enabled(value);
        self
    }
    pub fn on_resize(mut self, f: impl Fn(f32, f32, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    fn limits(&self) -> (f32, f32) {
        (
            self.before.0.max(self.total - self.after.1),
            self.before.1.min(self.total - self.after.0),
        )
    }
}
impl RenderOnce for GridSplitter {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if let Some(slot) = &self.measured {
            let Some(pair) = slot.get() else {
                return self.grip.enabled(false);
            };
            let [before, after] = pair.lengths;
            self.total = before + after;
            self.grip = self.grip.current(before);
            let intersect = |(a, b): (f32, f32), (c, d): (f32, f32)| (a.max(c), b.min(d));
            self.before = intersect(self.before, pair.limits[0]);
            self.after = intersect(self.after, pair.limits[1]);
        }
        let (min, max) = self.limits();
        if min >= max {
            return self.grip.enabled(false);
        }
        let total = self.total;
        let grip = self.grip.limits(min, max);
        match self.changed {
            Some(f) => grip.on_resize(move |first, w, cx| f(first, total - first, w, cx)),
            None => grip,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edge_grips_only_resolve_existing_track_pairs() {
        use GridResizeBehavior::*;
        assert_eq!(PreviousAndNext.pair(1, 3), Some((0, 2)));
        assert_eq!(PreviousAndCurrent.pair(2, 3), Some((1, 2)));
        assert_eq!(CurrentAndNext.pair(0, 3), Some((0, 1)));
        assert_eq!(PreviousAndNext.pair(0, 3), None);
        assert_eq!(PreviousAndNext.pair(2, 3), None);
        assert_eq!(PreviousAndCurrent.pair(0, 3), None);
        assert_eq!(CurrentAndNext.pair(usize::MAX, 3), None);
        assert_eq!(CurrentAndNext.pair(0, 1), None);
    }
    #[test]
    fn respects_both_track_constraints() {
        let splitter = grid_splitter("pair", 120., 180.)
            .before_limits(50., 220.)
            .after_limits(100., 210.);
        assert_eq!(splitter.limits(), (90., 200.));
        let (min, max) = splitter.after_limits(260., 300.).limits();
        assert!(min > max);
    }
}
