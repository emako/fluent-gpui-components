//! Scroll-linked displacement using the WinUI ParallaxView source expressions.
use super::panel_layout::{Arrange, PanelBody};
use crate::{ScrollViewState, ScrollViewerHandle};
use gpui::{
    AnyElement, App, Bounds, Div, IntoElement, ParentElement, Pixels, RenderOnce, Size,
    StyleRefinement, Styled, Window, div, point, px, size,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ParallaxSourceOffsetKind {
    Absolute,
    #[default]
    Relative,
}

#[derive(Debug, Clone, Copy)]
pub struct ParallaxAxis {
    pub shift: f32,
    pub source_start_offset: f32,
    pub source_end_offset: f32,
    pub source_offset_kind: ParallaxSourceOffsetKind,
    pub max_shift_ratio: f32,
    pub is_shift_clamped: bool,
}
impl Default for ParallaxAxis {
    fn default() -> Self {
        Self {
            shift: 0.,
            source_start_offset: 0.,
            source_end_offset: 0.,
            source_offset_kind: ParallaxSourceOffsetKind::Relative,
            max_shift_ratio: 1.,
            is_shift_clamped: true,
        }
    }
}
impl ParallaxAxis {
    /// Extent and viewport are in displayed DIP. An embedded view's origin
    /// and length are in the unzoomed coordinate system of the source content.
    pub fn translation(
        &self,
        offset: f32,
        extent: f32,
        viewport: f32,
        zoom: f32,
        embedded: Option<(f32, f32)>,
        pan: f32,
    ) -> f32 {
        if self.shift == 0. || viewport <= 0. {
            return 0.;
        }
        let (a, b) = (self.source_start_offset, self.source_end_offset);
        let z = if zoom > 0. { zoom } else { 1. };
        let content = extent / z;
        let (start, end) = match self.source_offset_kind {
            ParallaxSourceOffsetKind::Relative => match embedded {
                Some((origin, length)) => (
                    (origin + a) * z - viewport - pan,
                    (origin + length + b) * z + pan,
                ),
                None => (a * z - pan, (extent + b * z - viewport).max(0.) + pan),
            },
            ParallaxSourceOffsetKind::Absolute => {
                let end = if content > viewport {
                    let natural = content - viewport;
                    b.clamp(0., natural) * z + (b - natural).max(0.)
                } else {
                    (extent + b.min(0.) * z - viewport).max(0.) + b.max(0.)
                };
                (if a > 0. { a * z } else { a }, end)
            }
        };
        let span = end - start;
        if !span.is_finite() || span <= 0. || !offset.is_finite() {
            return 0.;
        }
        let delta = if self.is_shift_clamped {
            offset.clamp(start, end)
        } else {
            offset
        };
        let travel = self.shift.abs().min(span * self.max_shift_ratio.max(0.));
        if self.shift > 0. {
            -((delta - start) / span) * travel
        } else {
            ((delta - end) / span) * travel
        }
    }
}

#[derive(Default)]
struct Motion {
    source: Option<ScrollViewerHandle>,
    snapshot: ScrollViewState,
    axes: [ParallaxAxis; 2],
    origin: Option<[f32; 2]>,
    pan: Option<f32>,
}
impl Arrange for Motion {
    fn arrange(
        &self,
        space: Size<Pixels>,
        _: &mut [AnyElement],
        _: &mut Window,
        _: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let s = self
            .source
            .as_ref()
            .map(ScrollViewerHandle::view)
            .unwrap_or(self.snapshot);
        let axis = |i: usize, offset, extent, viewport: f32, length: Pixels| {
            let spec = self.axes[i];
            let pan = self.pan.unwrap_or(0.1) * viewport;
            let shift = spec.translation(
                offset,
                extent,
                viewport,
                s.zoom_factor,
                self.origin.map(|p| (p[i], length.into())),
                pan,
            );
            (px(shift), length + px(spec.shift.abs()))
        };
        let (x, width) = axis(
            0,
            s.horizontal_offset,
            s.extent_width,
            s.viewport_width,
            space.width,
        );
        let (y, height) = axis(
            1,
            s.vertical_offset,
            s.extent_height,
            s.viewport_height,
            space.height,
        );
        vec![Bounds::new(point(x, y), size(width, height))]
    }
}
#[derive(IntoElement)]
pub struct ParallaxView {
    root: Div,
    motion: Motion,
    child: Option<AnyElement>,
}
pub fn parallax_view() -> ParallaxView {
    ParallaxView {
        root: div().overflow_hidden(),
        motion: Motion::default(),
        child: None,
    }
}
impl ParallaxView {
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.child = Some(child.into_any_element());
        self
    }
    pub fn source(mut self, source: ScrollViewerHandle) -> Self {
        self.motion.source = Some(source);
        self
    }
    pub fn source_view(mut self, view: ScrollViewState) -> Self {
        self.motion.snapshot = view;
        self.motion.source = None;
        self
    }
    pub fn source_content_origin(mut self, x: f32, y: f32) -> Self {
        self.motion.origin = Some([x, y]);
        self
    }
    /// ScrollViewer allows 10% overpan without zoom. Use 1 for ScrollPresenter.
    pub fn source_pan_ratio(mut self, ratio: f32) -> Self {
        self.motion.pan = Some(ratio.max(0.));
        self
    }
    // Both axes are recomputed from the current source on every layout pass.
    pub fn refresh_automatic_horizontal_offsets(&self, w: &mut Window) {
        w.refresh()
    }
    pub fn refresh_automatic_vertical_offsets(&self, w: &mut Window) {
        w.refresh()
    }
    pub fn horizontal_shift(mut self, v: f32) -> Self {
        self.motion.axes[0].shift = v;
        self
    }
    pub fn horizontal_source_start_offset(mut self, v: f32) -> Self {
        self.motion.axes[0].source_start_offset = v;
        self
    }
    pub fn horizontal_source_end_offset(mut self, v: f32) -> Self {
        self.motion.axes[0].source_end_offset = v;
        self
    }
    pub fn horizontal_source_offset_kind(mut self, v: ParallaxSourceOffsetKind) -> Self {
        self.motion.axes[0].source_offset_kind = v;
        self
    }
    pub fn max_horizontal_shift_ratio(mut self, v: f32) -> Self {
        self.motion.axes[0].max_shift_ratio = v;
        self
    }
    pub fn is_horizontal_shift_clamped(mut self, v: bool) -> Self {
        self.motion.axes[0].is_shift_clamped = v;
        self
    }
    pub fn vertical_shift(mut self, v: f32) -> Self {
        self.motion.axes[1].shift = v;
        self
    }
    pub fn vertical_source_start_offset(mut self, v: f32) -> Self {
        self.motion.axes[1].source_start_offset = v;
        self
    }
    pub fn vertical_source_end_offset(mut self, v: f32) -> Self {
        self.motion.axes[1].source_end_offset = v;
        self
    }
    pub fn vertical_source_offset_kind(mut self, v: ParallaxSourceOffsetKind) -> Self {
        self.motion.axes[1].source_offset_kind = v;
        self
    }
    pub fn max_vertical_shift_ratio(mut self, v: f32) -> Self {
        self.motion.axes[1].max_shift_ratio = v;
        self
    }
    pub fn is_vertical_shift_clamped(mut self, v: bool) -> Self {
        self.motion.axes[1].is_shift_clamped = v;
        self
    }
}
impl Styled for ParallaxView {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for ParallaxView {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        match self.child {
            Some(child) => self.root.child(PanelBody {
                algorithm: self.motion,
                children: vec![child],
            }),
            None => self.root,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clamping_reversal_rate_limit_and_extrapolation() {
        let mut a = ParallaxAxis {
            shift: 160.,
            source_offset_kind: ParallaxSourceOffsetKind::Absolute,
            source_end_offset: 800.,
            ..Default::default()
        };
        let at = |a: ParallaxAxis, x| a.translation(x, 1000., 200., 1., None, 20.);
        assert_eq!([at(a, -50.), at(a, 200.), at(a, 1000.)], [0., -40., -160.]);
        a.shift = -160.;
        assert_eq!([at(a, 0.), at(a, 200.), at(a, 900.)], [-160., -120., 0.]);
        a.is_shift_clamped = false;
        a.max_shift_ratio = 0.125;
        assert_eq!(at(a, 1000.), 25.);
        a.source_end_offset = 0.;
        assert_eq!(at(a, 225.), 0.);
    }
    #[test]
    fn relative_offsets_allow_for_overscroll_zoom_and_nested_content() {
        let a = ParallaxAxis {
            shift: 100.,
            ..Default::default()
        };
        assert_eq!(a.translation(200., 600., 200., 2., None, 20.), -50.);
        assert_eq!(
            a.translation(150., 600., 200., 2., Some((100., 50.)), 20.),
            -50.
        );
    }
}
