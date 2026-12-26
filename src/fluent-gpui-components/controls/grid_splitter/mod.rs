//! Controlled splitter between two Grid tracks. Pass their current pixel
//! extents (excluding the grip). Apply both reported sizes to the next grid.
use crate::{ContentSizer, ResizeAxis, content_sizer, controls::callbacks::UiPair};
use gpui::{App, ElementId, IntoElement, RenderOnce, Window};
use std::rc::Rc;

#[derive(IntoElement)]
pub struct GridSplitter {
    grip: ContentSizer,
    total: f32,
    before: (f32, f32),
    after: (f32, f32),
    changed: Option<UiPair<f32, f32>>,
}
pub fn grid_splitter(id: impl Into<ElementId>, before: f32, after: f32) -> GridSplitter {
    let total = before.max(0.) + after.max(0.);
    GridSplitter {
        grip: content_sizer(id, before),
        total,
        before: (0., total),
        after: (0., total),
        changed: None,
    }
}
impl GridSplitter {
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
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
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
    fn respects_both_track_constraints() {
        let splitter = grid_splitter("pair", 120., 180.)
            .before_limits(50., 220.)
            .after_limits(100., 210.);
        assert_eq!(splitter.limits(), (90., 200.));
        let (min, max) = splitter.after_limits(260., 300.).limits();
        assert!(min > max);
    }
}
