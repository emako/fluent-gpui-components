//! Stretch a logical design into a measured GPUI container. Build pixel
//! geometry at the destination size so painting and hit testing agree.
use crate::{ImageStretch, compute_image_dest};
use gpui::{
    AnyElement, App, Bounds, Div, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled,
    Window, container_query, div, point, px, size,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewboxLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale_x: f32,
    pub scale_y: f32,
}
impl ViewboxLayout {
    pub fn fit(natural: (f32, f32), available: (f32, f32), stretch: ImageStretch) -> Self {
        let (width, height) = natural;
        let (w, h) = available;
        if [width, height, w, h]
            .iter()
            .any(|x| !x.is_finite() || *x <= 0.)
        {
            return Self::default();
        }
        let target = compute_image_dest(
            Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
            width,
            height,
            stretch,
        );
        Self {
            x: target.left().into(),
            y: target.top().into(),
            width: target.size.width.into(),
            height: target.size.height.into(),
            scale_x: f32::from(target.size.width) / width,
            scale_y: f32::from(target.size.height) / height,
        }
    }
    /// Convert a local pointer position to the original design coordinates.
    pub fn source_point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        (x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height)
            .then(|| ((x - self.x) / self.scale_x, (y - self.y) / self.scale_y))
    }
}

#[derive(IntoElement)]
pub struct Viewbox {
    panel: Div,
    natural: (f32, f32),
    stretch: ImageStretch,
    content: Box<dyn FnOnce(ViewboxLayout) -> AnyElement>,
}
/// Use the supplied dimensions for absolute-pixel controls. For proportional
/// elements simply use size_full() inside the child factory.
pub fn viewbox<E: IntoElement>(
    width: f32,
    height: f32,
    content: impl FnOnce(ViewboxLayout) -> E + 'static,
) -> Viewbox {
    Viewbox {
        panel: div().size_full().overflow_hidden(),
        natural: (width, height),
        stretch: ImageStretch::Uniform,
        content: Box::new(move |bounds| content(bounds).into_any_element()),
    }
}
impl Viewbox {
    pub fn stretch(mut self, stretch: ImageStretch) -> Self {
        self.stretch = stretch;
        self
    }
}
impl Styled for Viewbox {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl RenderOnce for Viewbox {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.panel.child(container_query(move |size, _, _| {
            let fit = ViewboxLayout::fit(
                self.natural,
                (size.width.into(), size.height.into()),
                self.stretch,
            );
            let mut host = div().relative().size_full().overflow_hidden();
            if fit.width > 0. && fit.height > 0. {
                host = host.child(
                    div()
                        .absolute()
                        .left(px(fit.x))
                        .top(px(fit.y))
                        .w(px(fit.width))
                        .h(px(fit.height))
                        .child((self.content)(fit)),
                )
            }
            host
        }))
    }
}
