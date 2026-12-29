//! Layout-aware affine transformations for GPUI vector content. Like Viewbox,
//! the content factory receives its geometry. GPUI cannot rotate a Div subtree.
use gpui::{
    AnyElement, App, Bounds, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    RenderOnce, SharedString, Styled, TransformationMatrix, Window, canvas, div, point, px, size,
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
    /// Transform every corner of a child rectangle and return its axis-aligned extent.
    pub fn map_bounds(self, b: Bounds<Pixels>) -> Bounds<Pixels> {
        let corners = [
            b.origin,
            point(b.right(), b.top()),
            point(b.left(), b.bottom()),
            point(b.right(), b.bottom()),
        ]
        .map(|p| self.map(p));
        let mut min = corners[0];
        let mut max = min;
        for p in corners {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        Bounds::from_corners(min, max)
    }
    /// Start a stack of transformed text, SVG and rounded rectangles. The
    /// layers are painted on the same local coordinate system as hit_test.
    pub fn surface(self) -> TransformSurface {
        TransformSurface {
            layout: self,
            layers: Vec::new(),
        }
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

struct Layer {
    key: SharedString,
    data: Arc<[u8]>,
    color: Hsla,
}
#[derive(IntoElement)]
pub struct TransformSurface {
    layout: TransformedLayout,
    layers: Vec<Layer>,
}
impl TransformSurface {
    pub fn svg(mut self, bytes: impl Into<Arc<[u8]>>, color: Hsla) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let data = bytes.into();
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        let key = format!("transform-{:016x}.svg", hasher.finish()).into();
        self.layers.push(Layer { key, data, color });
        self
    }
    pub fn background(self, color: Hsla, radius: f32) -> Self {
        let w = f32::from(self.layout.natural.width);
        let h = f32::from(self.layout.natural.height);
        let r = radius.max(0.);
        let mask = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="{w}" height="{h}" rx="{r}"/></svg>"#
        );
        self.svg(mask.into_bytes(), color)
    }
    pub fn text(self, text: &str, size: f32, padding: f32, color: Hsla) -> Self {
        let natural = self.layout.natural;
        self.svg(
            super::motion_surface::build_single_line_svg(
                natural.width.into(),
                natural.height.into(),
                text,
                size,
                false,
                false,
                padding,
            ),
            color,
        )
    }
}
impl RenderOnce for TransformSurface {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let matrix = self.layout.paint_matrix(bounds.origin, w.scale_factor());
                let rect = Bounds::new(bounds.origin, self.layout.natural);
                for layer in self.layers {
                    let _ =
                        w.paint_svg(rect, layer.key, Some(&layer.data), matrix, layer.color, cx);
                }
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
    pointer: Option<super::callbacks::UiEvent<Point<Pixels>>>,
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
        pointer: None,
    }
}
impl LayoutTransformControl {
    /// Receives untransformed coordinates. Corners of the axis-aligned box
    /// outside the transformed surface do not trigger the callback.
    pub fn on_pointer_down(
        mut self,
        f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.pointer = Some(std::rc::Rc::new(f));
        self
    }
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
        let mut host = div()
            .relative()
            .flex_none()
            .w(layout.size.width)
            .h(layout.size.height)
            .child((self.content)(layout));
        if let Some(f) = self.pointer {
            let origin = std::rc::Rc::new(std::cell::Cell::new(Point::default()));
            let pos = origin.clone();
            host = host
                .child(
                    canvas(move |b, _, _| pos.set(b.origin), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .on_mouse_down(gpui::MouseButton::Left, move |e, w, cx| {
                    if let Some(point) = layout.hit_test(e.position - origin.get()) {
                        f(point, w, cx);
                        cx.stop_propagation();
                    }
                });
        }
        host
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
