//! Community Toolkit RangeSelector. The regular Slider owns hit testing,
//! two tab stops, access keys, UIA and Fluent thumb motion for both controls.
use super::callbacks::{UiEvent, UiPair};
use crate::{PanelOrientation, Slider, anim_key};
use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window};
use std::{cell::Cell, rc::Rc};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalToolTipPlacement {
    #[default]
    Right,
    Left,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeSelectorProperty {
    MinimumValue,
    MaximumValue,
}
impl RangeSelectorProperty {
    pub(super) fn from_thumb(index: u8) -> Self {
        if index == 0 {
            Self::MinimumValue
        } else {
            Self::MaximumValue
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeChangedEventArgs {
    pub old_value: f32,
    pub new_value: f32,
    pub changed_range_property: RangeSelectorProperty,
}

#[derive(Default, Clone)]
pub(super) struct SelectorEvents {
    pub started: Option<UiEvent<RangeSelectorProperty>>,
    pub completed: Option<UiEvent<RangeChangedEventArgs>>,
    pub changed: Option<UiEvent<RangeChangedEventArgs>>,
    pub tip: VerticalToolTipPlacement,
}
impl SelectorEvents {
    pub fn finish(&self, index: u8, thumb: bool, old: f32, new: f32, w: &mut Window, cx: &mut App) {
        let event = RangeChangedEventArgs {
            old_value: old,
            new_value: new,
            changed_range_property: RangeSelectorProperty::from_thumb(index),
        };
        if thumb && let Some(f) = &self.completed {
            f(event, w, cx)
        }
        if let Some(f) = &self.changed {
            f(event, w, cx)
        }
    }
}

// Toolkit uses Math.Round (ties to even) and maps the final partial
// interval to Maximum so that both endpoints remain reachable.
pub(super) fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let snapped = min + ((value - min) / step).round_ties_even() * step;
    if snapped < min {
        min
    } else if max - snapped < step {
        max
    } else {
        snapped
    }
}

#[derive(IntoElement)]
pub struct RangeSelector {
    id: ElementId,
    min: f32,
    max: f32,
    start: Option<f32>,
    end: Option<f32>,
    step: f32,
    vertical: bool,
    rtl: bool,
    width: f32,
    height: f32,
    enabled: bool,
    events: SelectorEvents,
    input: Option<UiPair<f32, f32>>,
    name: SharedString,
}
pub fn range_selector(id: impl Into<ElementId>) -> RangeSelector {
    RangeSelector::new(id)
}
impl RangeSelector {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            min: 0.,
            max: 10.,
            start: None,
            end: None,
            step: 1.,
            vertical: false,
            rtl: false,
            width: 240.,
            height: 180.,
            enabled: true,
            events: SelectorEvents::default(),
            input: None,
            name: "Range".into(),
        }
    }
    pub fn minimum(mut self, v: f32) -> Self {
        if v.is_finite() {
            self.min = v
        }
        self
    }
    pub fn maximum(mut self, v: f32) -> Self {
        if v.is_finite() {
            self.max = v
        }
        self
    }
    pub fn range_start(mut self, v: f32) -> Self {
        self.start = v.is_finite().then_some(v);
        self
    }
    pub fn range_end(mut self, v: f32) -> Self {
        self.end = v.is_finite().then_some(v);
        self
    }
    pub fn step_frequency(mut self, v: f32) -> Self {
        if v.is_finite() && v > 0. {
            self.step = v
        }
        self
    }
    pub fn orientation(mut self, v: PanelOrientation) -> Self {
        self.vertical = v == PanelOrientation::Vertical;
        self
    }
    pub fn right_to_left(mut self, v: bool) -> Self {
        self.rtl = v;
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.width = v.max(18.);
        self
    }
    pub fn height(mut self, v: f32) -> Self {
        self.height = v.max(150.);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn accessible_name(mut self, v: impl Into<SharedString>) -> Self {
        self.name = v.into();
        self
    }
    pub fn vertical_tool_tip_placement(mut self, v: VerticalToolTipPlacement) -> Self {
        self.events.tip = v;
        self
    }
    /// Live, controlled range values. The two drag events surround these updates.
    pub fn on_range(mut self, f: impl Fn(f32, f32, &mut Window, &mut App) + 'static) -> Self {
        self.input = Some(Rc::new(f));
        self
    }
    pub fn on_thumb_drag_started(
        mut self,
        f: impl Fn(RangeSelectorProperty, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.started = Some(Rc::new(f));
        self
    }
    pub fn on_thumb_drag_completed(
        mut self,
        f: impl Fn(RangeChangedEventArgs, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.completed = Some(Rc::new(f));
        self
    }
    /// Committed pointer changes, after ThumbDragCompleted.
    pub fn on_value_changed(
        mut self,
        f: impl Fn(RangeChangedEventArgs, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.changed = Some(Rc::new(f));
        self
    }
    fn bounds(&self) -> (f32, f32) {
        let min = self.min.min(self.max);
        (min, self.max.max(min + 0.01))
    }
    pub fn values(&self) -> (f32, f32) {
        let (min, max) = self.bounds();
        let hi = self.end.unwrap_or(max).clamp(min, max);
        (self.start.unwrap_or(min).clamp(min, hi), hi)
    }
}
impl RenderOnce for RangeSelector {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let (min, max) = self.bounds();
        let initial = self.values();
        let local = w.use_keyed_state(("selector-local", anim_key(&self.id)), cx, |_, _| {
            Cell::new((initial, initial))
        });
        let (prev, current) = local.read(cx).get();
        let (lo, hi) = if self.input.is_some() || prev != initial {
            initial
        } else {
            current
        };
        local.read(cx).set((initial, (lo, hi)));
        let tip = !self.vertical || self.events.tip != VerticalToolTipPlacement::None;
        Slider::new(self.id)
            .range(min, max)
            .range_values(lo, hi)
            .step(self.step)
            .small_change(self.step)
            .accessible_name(self.name)
            .direction_reversed(!self.vertical && self.rtl)
            .vertical(self.vertical)
            .width(self.width)
            .height(self.height)
            .show_value(false)
            .enabled(self.enabled)
            .thumb_tool_tip_enabled(tip)
            .selector(self.events)
            .on_range(move |lo, hi, w, cx| {
                local.read(cx).set((initial, (lo, hi)));
                if let Some(f) = &self.input {
                    f(lo, hi, w, cx)
                }
                w.refresh()
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_initial_clamping() {
        assert_eq!(range_selector("a").values(), (0., 10.));
        assert_eq!(
            range_selector("a").maximum(24.).minimum(-5.).values(),
            (-5., 24.)
        );
        assert_eq!(
            range_selector("a").range_start(9.).range_end(3.).values(),
            (3., 3.)
        );
        assert_eq!(
            range_selector("a").minimum(50.).maximum(1.).values(),
            (1., 1.01)
        );
    }
    #[test]
    fn bank_rounding_and_short_final_interval() {
        assert_eq!(snap(3., 2., 12., 2.), 2.);
        assert_eq!(snap(5., 2., 12., 2.), 6.);
        assert_eq!(snap(9., 0., 10., 3.), 10.);
    }
}
