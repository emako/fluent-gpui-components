//! A resize grip for arbitrary numeric properties, including signed ranges.
use crate::{ContentSizer, ResizeAxis, content_sizer};
use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window};

#[derive(IntoElement)]
pub struct PropertySizer {
    grip: ContentSizer,
    value: f64,
    min: f64,
    max: f64,
    units: f64,
    changed: Option<crate::controls::callbacks::UiEvent<f64>>,
}
/// Values are reported in property units. The drag origin is always the
/// current value, so fractional steps do not accumulate pointer drift.
pub fn property_sizer(id: impl Into<ElementId>, value: f64) -> PropertySizer {
    PropertySizer {
        grip: content_sizer(id, 0.),
        value,
        min: 0.,
        max: 100.,
        units: 1.,
        changed: None,
    }
}
impl PropertySizer {
    pub fn range(mut self, min: f64, max: f64) -> Self {
        if !min.is_finite() || !max.is_finite() {
            return self;
        }
        self.min = min;
        self.max = max.max(min);
        self
    }
    pub fn units_per_pixel(mut self, units: f64) -> Self {
        if units.is_finite() && units > 0. {
            self.units = units;
        }
        self
    }
    pub fn axis(mut self, axis: ResizeAxis) -> Self {
        self.grip = self.grip.axis(axis);
        self
    }
    pub fn reversed(mut self, value: bool) -> Self {
        self.grip = self.grip.reversed(value);
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.grip = self.grip.enabled(value);
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.grip = self.grip.accessible_name(name);
        self
    }
    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(std::rc::Rc::new(f));
        self
    }
}
impl RenderOnce for PropertySizer {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.grip
            .property(self.value, self.min, self.max, self.units, self.changed)
    }
}
