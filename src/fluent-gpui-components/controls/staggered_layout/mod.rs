//! Virtualizing shortest-column layout for ItemsRepeater.
use std::rc::Rc;
#[derive(Clone)]
pub struct StaggeredLayout {
    pub(crate) width: f32,
    pub(crate) gap: [f32; 2],
    pub(crate) height: Rc<dyn Fn(usize, f32) -> f32>,
}
impl StaggeredLayout {
    /// The measuring function receives the item index and available column width.
    pub fn new(height: impl Fn(usize, f32) -> f32 + 'static) -> Self {
        Self {
            width: 250.,
            gap: [0., 0.],
            height: Rc::new(height),
        }
    }
    pub fn desired_column_width(mut self, width: f32) -> Self {
        self.width = width.max(1.);
        self
    }
    pub fn column_spacing(mut self, gap: f32) -> Self {
        self.gap[0] = gap.max(0.);
        self
    }
    pub fn row_spacing(mut self, gap: f32) -> Self {
        self.gap[1] = gap.max(0.);
        self
    }
    pub fn spacing(self, gap: f32) -> Self {
        self.column_spacing(gap).row_spacing(gap)
    }
}
