//! Layout-aware affine transformations for GPUI vector content. Like Viewbox,
//! the content factory receives its geometry. GPUI cannot rotate a Div subtree.
use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement, Pixels, Point, RenderOnce,
    SharedString, Styled, TransformationMatrix, Window, canvas, div, point, px, size,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct TransformedLayout {
    pub natural: gpui::Size<Pixels>,
    pub size: gpui::Size<Pixels>,
    pub matrix: TransformationMatrix,
}
impl TransformedLayout {
    pub fn measure(width: f32, height: f32, mut matrix: TransformationMatrix) -> Self {
        let natural = size(px(width.max(0.)), px(height.max(0.)));
        let [[a, b], [c, d]] = matrix.rotation_scale;
        let (x, y) = (f32::from(natural.width), f32::from(natural.height));
        // Translate the transformed bounding box to the layout origin.
        matrix.translation = [
            -(a * x).min(0.) - (b * y).min(0.),
            -(c * x).min(0.) - (d * y).min(0.),
        ];
        let size = size(
            px((a * x).abs() + (b * y).abs()),
            px((c * x).abs() + (d * y).abs()),
        );
        Self {
            natural,
            size,
            matrix,
        }
    }
    pub fn map(self, p: Point<Pixels>) -> Point<Pixels> {
        self.matrix.apply(p)
    }
    /// Map a point relative to the arranged box back into the source rectangle.
    pub fn hit_test(self, p: Point<Pixels>) -> Option<Point<Pixels>> {
        let [[a, b], [c, d]] = self.matrix.rotation_scale;
        let det = a * d - b * c;
        if det.abs() < f32::EPSILON {
            return None;
        }
        let [tx, ty] = self.matrix.translation;
        let (x, y) = (p.x - px(tx), p.y - px(ty));
        let q = point((x * d - y * b) / det, (y * a - x * c) / det);
        (q.x >= px(0.) && q.y >= px(0.) && q.x <= self.natural.width && q.y <= self.natural.height)
            .then_some(q)
    }
    pub fn paint_matrix(self, origin: Point<Pixels>, scale: f32) -> TransformationMatrix {
        let mut m = self.matrix;
        m.translation = m.translation.map(|v| v * scale);
        TransformationMatrix::unit()
            .translate(origin.scale(scale))
            .compose(m)
            .translate(origin.scale(-scale))
    }
    /// Render a monochrome SVG mask. The key identifies its untransformed source.
    pub fn svg(
        self,
        key: impl Into<SharedString>,
        bytes: impl Into<Arc<[u8]>>,
        color: Hsla,
    ) -> impl IntoElement {
        let key = key.into();
        let bytes = bytes.into();
        canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let matrix = self.paint_matrix(bounds.origin, w.scale_factor());
                let _ = w.paint_svg(
                    Bounds::new(bounds.origin, self.natural),
                    key,
                    Some(&bytes),
                    matrix,
                    color,
                    cx,
                );
            },
        )
        .size_full()
    }
}
#[derive(IntoElement)]
pub struct LayoutTransformControl {
    width: f32,
    height: f32,
    matrix: TransformationMatrix,
    content: Box<dyn FnOnce(TransformedLayout) -> AnyElement>,
}
/// The factory supplies transform-aware content in the measured slot.
/// Apply operations in builder order. Pure translation cancels during layout.
pub fn layout_transform_control<E: IntoElement>(
    width: f32,
    height: f32,
    content: impl FnOnce(TransformedLayout) -> E + 'static,
) -> LayoutTransformControl {
    LayoutTransformControl {
        width,
        height,
        matrix: TransformationMatrix::unit(),
        content: Box::new(move |layout| content(layout).into_any_element()),
    }
}
impl LayoutTransformControl {
    pub fn transform(mut self, matrix: TransformationMatrix) -> Self {
        self.matrix = matrix.compose(self.matrix);
        self
    }
    pub fn rotate(self, degrees: f32) -> Self {
        self.transform(TransformationMatrix::unit().rotate(gpui::radians(degrees.to_radians())))
    }
    pub fn scale(self, x: f32, y: f32) -> Self {
        self.transform(TransformationMatrix::unit().scale(size(x, y)))
    }
    pub fn skew(self, x_degrees: f32, y_degrees: f32) -> Self {
        self.transform(TransformationMatrix {
            rotation_scale: [
                [1., x_degrees.to_radians().tan()],
                [y_degrees.to_radians().tan(), 1.],
            ],
            translation: [0., 0.],
        })
    }
    pub fn layout(&self) -> TransformedLayout {
        TransformedLayout::measure(self.width, self.height, self.matrix)
    }
}
impl RenderOnce for LayoutTransformControl {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let layout = self.layout();
        div()
            .flex_none()
            .w(layout.size.width)
            .h(layout.size.height)
            .child((self.content)(layout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotation_scales_layout_and_maps_hits_in_both_directions() {
        let l = layout_transform_control(80., 30., |_| div())
            .scale(-2., 1.)
            .rotate(90.)
            .layout();
        assert!((l.size.width - px(30.)).abs() < px(0.01));
        assert!((l.size.height - px(160.)).abs() < px(0.01));
        let p = point(px(11.), px(22.));
        let back = l.hit_test(l.map(p)).unwrap();
        assert!((p.x - back.x).abs() + (p.y - back.y).abs() < px(0.01));
        let skew = layout_transform_control(40., 40., |_| div())
            .skew(45., 0.)
            .layout();
        assert!(skew.hit_test(point(px(2.), px(35.))).is_none());
    }
}
