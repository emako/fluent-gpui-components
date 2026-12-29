//! Variable-size virtualized flow for ItemsRepeater.
use crate::PanelOrientation;
use std::rc::Rc;
#[derive(Clone)]
pub struct WrapLayout {
    pub(crate) vertical: bool,
    pub(crate) gap: [f32; 2],
    pub(crate) measure: Rc<dyn Fn(usize) -> (f32, f32)>,
}
impl WrapLayout {
    pub fn fixed(width: f32, height: f32) -> Self {
        Self::new(move |_| (width, height))
    }
    /// Return each item's desired (width, height) without creating its view.
    pub fn new(measure: impl Fn(usize) -> (f32, f32) + 'static) -> Self {
        Self {
            vertical: false,
            gap: [0., 0.],
            measure: Rc::new(measure),
        }
    }
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.vertical = matches!(axis, PanelOrientation::Vertical);
        self
    }
    pub fn horizontal_spacing(mut self, gap: f32) -> Self {
        self.gap[0] = gap.max(0.);
        self
    }
    pub fn vertical_spacing(mut self, gap: f32) -> Self {
        self.gap[1] = gap.max(0.);
        self
    }
    pub fn spacing(self, gap: f32) -> Self {
        self.horizontal_spacing(gap).vertical_spacing(gap)
    }
}
