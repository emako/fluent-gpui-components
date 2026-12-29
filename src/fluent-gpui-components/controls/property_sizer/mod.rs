//! A resize grip for arbitrary numeric properties, including signed ranges.
use crate::{ContentSizer, ResizeAxis, content_sizer};
use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window};

#[derive(IntoElement)]
pub struct PropertySizer {
    grip: ContentSizer,
    value: f64,
    bounds: std::ops::RangeInclusive<f64>,
}
/// Values are reported in property units. The drag origin is always the
/// current value, so fractional steps do not accumulate pointer drift.
pub fn property_sizer(id: impl Into<ElementId>, value: f64) -> PropertySizer {
    PropertySizer {
        grip: content_sizer(id, 0.),
        value,
        bounds: f64::MIN..=f64::MAX,
    }
}
impl PropertySizer {
    pub fn range(mut self, min: f64, max: f64) -> Self {
        if !min.is_finite() || !max.is_finite() {
            return self;
        }
        self.bounds = min..=max.max(min);
        self
    }
    pub fn units_per_pixel(mut self, units: f64) -> Self {
        if units.is_finite() && units > 0. {
            self.grip.property_step(units);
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
    pub fn thickness(mut self, width: f32) -> Self {
        self.grip = self.grip.thickness(width);
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.grip = self.grip.accessible_name(name);
        self
    }
    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.grip.on_property(std::rc::Rc::new(f));
        self
    }
}
impl RenderOnce for PropertySizer {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.grip.set_property(self.value, self.bounds);
        self.grip
    }
}
