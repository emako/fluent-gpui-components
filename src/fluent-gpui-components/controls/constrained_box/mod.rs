//! Center a child after scaling, rounding down to multiples and fitting its aspect ratio.
use super::panel_layout::{Arrange, PanelBody};
use gpui::{
    AnyElement, App, Bounds, Div, IntoElement, ParentElement, Pixels, RenderOnce, Size,
    StyleRefinement, Styled, Window, div, point, px, size,
};

struct Constraints {
    scale: [f32; 2],
    multiple: [f32; 2],
    ratio: f32,
}
impl Constraints {
    fn fit(&self, width: f32, height: f32) -> (f32, f32) {
        let snap = |v: f32, i: usize| {
            let factor = self.scale[i];
            let v = if factor.is_finite() {
                v * factor.clamp(0., 1.)
            } else {
                v
            };
            let m = self.multiple[i];
            if m > 0. && m.is_finite() {
                v - v % m
            } else {
                v
            }
        };
        let (w, h) = (snap(width, 0), snap(height, 1));
        if self.ratio > 0. && self.ratio.is_finite() {
            (w.min(h * self.ratio), h.min(w / self.ratio))
        } else {
            (w, h)
        }
    }
}
impl Arrange for Constraints {
    fn arrange(
        &self,
        space: Size<Pixels>,
        _: &mut [AnyElement],
        _: &mut Window,
        _: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let (w, h) = self.fit(space.width.into(), space.height.into());
        vec![Bounds::new(
            point((space.width - px(w)) * 0.5, (space.height - px(h)) * 0.5),
            size(px(w), px(h)),
        )]
    }
}
/// In an auto-height stack, an aspect ratio derives the height from the width.
#[derive(IntoElement)]
pub struct ConstrainedBox {
    panel: Div,
    child: AnyElement,
    constraints: Constraints,
}
pub fn constrained_box(child: impl IntoElement) -> ConstrainedBox {
    ConstrainedBox {
        panel: div().w_full(),
        child: div().size_full().child(child).into_any_element(),
        constraints: Constraints {
            scale: [1., 1.],
            multiple: [0., 0.],
            ratio: 0.,
        },
    }
}
impl ConstrainedBox {
    /// Compute the final child dimensions without creating a render pass.
    pub fn fitted_size(&self, width: f32, height: f32) -> (f32, f32) {
        self.constraints.fit(width.max(0.), height.max(0.))
    }
    /// Ignore a zero numerator or denominator, like an invalid aspect ratio.
    pub fn ratio(self, width: u32, height: u32) -> Self {
        self.aspect_ratio(width as f32 / height as f32)
    }
    pub fn scale_x(mut self, x: f32) -> Self {
        self.constraints.scale[0] = x;
        self
    }
    pub fn scale_y(mut self, y: f32) -> Self {
        self.constraints.scale[1] = y;
        self
    }
    pub fn multiple_x(mut self, n: u32) -> Self {
        self.constraints.multiple[0] = n as f32;
        self
    }
    pub fn multiple_y(mut self, n: u32) -> Self {
        self.constraints.multiple[1] = n as f32;
        self
    }
    pub fn scale(mut self, x: f32, y: f32) -> Self {
        self.constraints.scale = [x, y];
        self
    }
    pub fn multiples(mut self, x: f32, y: f32) -> Self {
        self.constraints.multiple = [x, y];
        self
    }
    pub fn aspect_ratio(mut self, width_over_height: f32) -> Self {
        if !width_over_height.is_finite() || width_over_height <= 0. {
            return self;
        }
        self.panel = self.panel.aspect_ratio(width_over_height);
        self.constraints.ratio = width_over_height;
        self
    }
}
impl Styled for ConstrainedBox {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl RenderOnce for ConstrainedBox {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if self.constraints.ratio == 0. && self.panel.style().size.height.is_none() {
            self.panel = self.panel.h_full();
        }
        self.panel.child(PanelBody {
            algorithm: self.constraints,
            children: vec![self.child],
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_constraints_and_tiny_or_nonfinite_inputs() {
        let content = constrained_box(div())
            .scale_x(0.75)
            .scale_y(0.5)
            .multiple_x(8)
            .multiple_y(4)
            .ratio(16, 9);
        assert_eq!(content.fitted_size(200., 200.), (144., 81.));
        assert_eq!(content.fitted_size(6., 200.), (0., 0.));
        let other = constrained_box(div())
            .scale(f32::NAN, 2.)
            .multiples(f32::INFINITY, 4.)
            .ratio(1, 0);
        assert_eq!(other.fitted_size(80., 49.), (80., 48.));
        assert_eq!(other.fitted_size(-12., 0.), (0., 0.));
    }
    #[test]
    fn scales_before_rounding_then_fits_ratio() {
        let c = Constraints {
            scale: [0.7, 1.],
            multiple: [16., 8.],
            ratio: 2.,
        };
        assert_eq!(c.fit(100., 70.), (64., 32.));
        assert_eq!(c.fit(100., 27.), (48., 24.));
    }
}
