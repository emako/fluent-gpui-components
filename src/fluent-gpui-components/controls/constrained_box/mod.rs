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
            let v = v * self.scale[i].clamp(0., 1.);
            let m = self.multiple[i];
            if m > 0. { (v / m).floor() * m } else { v }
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
