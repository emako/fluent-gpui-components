//! Interactive crop selection in source pixels. Decoding and exporting are
//! explicit operations so rendering never performs synchronous image I/O.
use crate::{
    FluentAnimator, FluentImageSource, ImageStretch, anchor_bounds_tracker, anim_key,
    controls::{callbacks::UiEvent, interaction::focus_target},
    fluent_image,
};
use ::image::{ImageResult, RgbaImage};
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, PathBuilder,
    Pixels, Point, RenderOnce, Styled, Window, canvas, div, point, px, rgba,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

#[derive(Clone)]
pub struct CropSource {
    source: FluentImageSource,
    pixels: Arc<RgbaImage>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRegion {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CropShape {
    #[default]
    Rectangle,
    Circle,
}
impl CropSource {
    pub fn load(source: impl Into<FluentImageSource>) -> ImageResult<Self> {
        let source = source.into();
        let pixels = match &source {
            FluentImageSource::Bytes { data, .. } => ::image::load_from_memory(data)?,
            FluentImageSource::Path(path) => ::image::open(path.as_ref())?,
        };
        Ok(Self {
            source,
            pixels: Arc::new(pixels.into_rgba8()),
        })
    }
    pub fn dimensions(&self) -> (u32, u32) {
        self.pixels.dimensions()
    }
    pub fn initial_region(&self, shape: CropShape) -> CropRegion {
        let (w, h) = self.dimensions();
        let (w, h) = (w as f32, h as f32);
        let (a, b) = if shape == CropShape::Circle {
            (w.min(h), w.min(h))
        } else {
            (w, h)
        };
        CropRegion {
            x: (w - 0.75 * a) / 2.,
            y: (h - 0.75 * b) / 2.,
            width: 0.75 * a,
            height: 0.75 * b,
        }
        .fit(self.dimensions(), shape)
    }
    /// Crops original RGBA pixels and clears alpha outside a circular selection.
    pub fn crop(&self, region: CropRegion, shape: CropShape) -> RgbaImage {
        let r = region.fit(self.dimensions(), shape);
        let (width, height) = (r.width.round() as u32, r.height.round() as u32);
        // Round the extents first. Two half-pixel ties at the far edge
        // must not make a circular selection one pixel narrower.
        let mut output = ::image::imageops::crop_imm(
            self.pixels.as_ref(),
            (r.x.round() as u32).min(self.pixels.width() - width),
            (r.y.round() as u32).min(self.pixels.height() - height),
            width,
            height,
        )
        .to_image();
        if shape == CropShape::Circle {
            let radius = output.width() as f32 * 0.5;
            for (x, y, pixel) in output.enumerate_pixels_mut() {
                let distance = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
                pixel[3] =
                    (pixel[3] as f32 * (radius + 0.5 - distance).clamp(0., 1.)).round() as u8;
            }
        }
        output
    }
    /// Encode the current selection without modifying the source file.
    pub fn crop_png(&self, region: CropRegion, shape: CropShape) -> ImageResult<Vec<u8>> {
        let mut encoded = std::io::Cursor::new(Vec::new());
        self.crop(region, shape)
            .write_to(&mut encoded, ::image::ImageFormat::Png)?;
        Ok(encoded.into_inner())
    }
}
impl CropRegion {
    fn fit(mut self, (w, h): (u32, u32), shape: CropShape) -> Self {
        let (w, h) = (w as f32, h as f32);
        self.width = self.width.max(1.).min(w);
        self.height = self.height.max(1.).min(h);
        if shape == CropShape::Circle {
            self.width = self.width.min(self.height);
            self.height = self.width;
        }
        self.x = self.x.max(0.).min(w - self.width);
        self.y = self.y.max(0.).min(h - self.height);
        self
    }
    /// Fit a fixed aspect ratio inside this region while keeping its center.
    pub fn aspect_ratio(self, ratio: f32) -> Self {
        if !ratio.is_finite() || ratio <= 0. {
            return self;
        }
        let width = self.width.min(self.height * ratio);
        let height = width / ratio;
        Self {
            x: self.x + (self.width - width) * 0.5,
            y: self.y + (self.height - height) * 0.5,
            width,
            height,
        }
    }
    fn zoom(self, factor: f32) -> Self {
        Self {
            x: self.x + self.width * (1. - factor) * 0.5,
            y: self.y + self.height * (1. - factor) * 0.5,
            width: self.width * factor,
            height: self.height * factor,
        }
    }
}
#[derive(IntoElement)]
pub struct ImageCropper {
    id: ElementId,
    source: CropSource,
    region: CropRegion,
    shape: CropShape,
    ratio: Option<f32>,
    size: (f32, f32),
    changed: Option<UiEvent<CropRegion>>,
}
pub fn image_cropper(
    id: impl Into<ElementId>,
    source: CropSource,
    region: CropRegion,
) -> ImageCropper {
    ImageCropper {
        id: id.into(),
        source,
        region,
        shape: CropShape::Rectangle,
        ratio: None,
        size: (420., 280.),
        changed: None,
    }
}
impl ImageCropper {
    /// Lock rectangular resize, wheel and keyboard zoom to width / height.
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.ratio = (ratio.is_finite() && ratio > 0.).then_some(ratio);
        self
    }
    pub fn shape(mut self, shape: CropShape) -> Self {
        self.shape = shape;
        self
    }
    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.size = (w.max(1.), h.max(1.));
        self
    }
    pub fn on_change(mut self, f: impl Fn(CropRegion, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
#[derive(Clone, Copy)]
struct Drag {
    origin: Point<Pixels>,
    region: CropRegion,
    resize: bool,
}
impl RenderOnce for ImageCropper {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let shape = self.shape;
        let dims = self.source.dimensions();
        let ratio = if shape == CropShape::Circle {
            Some(1.)
        } else {
            self.ratio
        };
        let fit = move |v: CropRegion| {
            let v = v.fit(dims, shape);
            if let Some(ratio) = ratio {
                v.aspect_ratio(ratio).fit(dims, shape)
            } else {
                v
            }
        };
        let r = fit(self.region);
        let scale = (self.size.0 / dims.0 as f32).min(self.size.1 / dims.1 as f32);
        let (width, height) = (scale * dims.0 as f32, scale * dims.1 as f32);
        let (x, y, a, b) = (r.x * scale, r.y * scale, r.width * scale, r.height * scale);
        let focus = w
            .use_keyed_state(("crop-focus", key), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let drag = w.use_keyed_state(("crop-drag", key), cx, |_, _| Cell::new(None::<Drag>));
        let mask = canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let p = |x, y| bounds.origin + point(px(x), px(y));
                let mut path = PathBuilder::fill();
                path.move_to(p(0., 0.));
                path.line_to(p(width, 0.));
                path.line_to(p(width, height));
                path.line_to(p(0., height));
                path.close();
                if shape == CropShape::Circle {
                    for i in 0..96 {
                        let t = -(i as f32) * std::f32::consts::TAU / 96.;
                        let v = p(x + a * (1. + t.cos()) * 0.5, y + b * (1. + t.sin()) * 0.5);
                        if i == 0 {
                            path.move_to(v)
                        } else {
                            path.line_to(v)
                        }
                    }
                } else {
                    path.move_to(p(x, y));
                    path.line_to(p(x, y + b));
                    path.line_to(p(x + a, y + b));
                    path.line_to(p(x + a, y));
                }
                path.close();
                if let Ok(path) = path.build() {
                    w.paint_path(path, rgba(0x00000088));
                }
            },
        )
        .absolute()
        .inset_0();
        let outline = div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(a))
            .h(px(b))
            .border_2()
            .border_color(gpui::white());
        let outline = if shape == CropShape::Circle {
            outline.rounded_full()
        } else {
            outline
        };
        let root = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .child(
                fluent_image(self.source.source)
                    .size(width, height)
                    .stretch(ImageStretch::Fill),
            )
            .child(mask)
            .child(outline)
            .child(
                div()
                    .absolute()
                    .left(px(x + a - 6.))
                    .top(px(y + b - 6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(gpui::white())
                    .border_1()
                    .border_color(gpui::black())
                    .cursor_nwse_resize(),
            )
            .child(anchor_bounds_tracker(key));
        let Some(change) = self.changed else {
            return root;
        };
        let emit = move |v: CropRegion, w: &mut Window, cx: &mut App| {
            let v = fit(v);
            if v != r {
                change(v, w, cx);
            }
        };
        let zoom = emit.clone();
        let keyboard = emit.clone();
        let down = drag.clone();
        let root = focus_target(root, key, Some(focus.clone()), w, cx)
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                let Some(bounds) = FluentAnimator::anchor_bounds(key, cx) else {
                    return;
                };
                let d = ev.position - bounds.origin;
                let resize =
                    (d.x - px(x + a)).abs() <= px(12.) && (d.y - px(y + b)).abs() <= px(12.);
                down.read(cx).set(Some(Drag {
                    origin: ev.position,
                    region: r,
                    resize,
                }));
                w.focus(&focus, cx);
                w.refresh();
                cx.stop_propagation();
            })
            .on_scroll(move |ev, w, cx| {
                let dy = f32::from(ev.delta.pixel_delta(px(16.)).y);
                if dy != 0. {
                    zoom(r.zoom((-dy / 480.).clamp(-0.5, 0.5).exp()), w, cx);
                    cx.stop_propagation();
                }
            })
            .on_key_down(move |ev, w, cx| {
                let mut next = r;
                let step = if ev.keystroke.modifiers.shift {
                    10.
                } else {
                    1.
                };
                match ev.keystroke.key.as_str() {
                    "left" => next.x -= step,
                    "right" => next.x += step,
                    "up" => next.y -= step,
                    "down" => next.y += step,
                    "+" | "=" => next = r.zoom(0.9),
                    "-" => next = r.zoom(1.1),
                    _ => return,
                }
                keyboard(next, w, cx);
                cx.stop_propagation();
            });
        let cursor = if drag.read(cx).get().is_some_and(|d| d.resize) {
            gpui::CursorStyle::ResizeUpRightDownLeft
        } else {
            gpui::CursorStyle::ClosedHand
        };
        super::interaction::capture_drag(root, drag, cursor, w, cx, move |start, p, w, cx| {
            let d = p - start.origin;
            let (dx, dy) = (f32::from(d.x) / scale, f32::from(d.y) / scale);
            let mut next = start.region;
            if start.resize {
                let max_w = dims.0 as f32 - next.x;
                let max_h = dims.1 as f32 - next.y;
                if let Some(k) = ratio {
                    let delta = (dx * k + dy) / (k * k + 1.);
                    next.height = (next.height + delta)
                        .max(1f32.max(1. / k))
                        .min(max_h)
                        .min(max_w / k);
                    next.width = next.height * k;
                } else {
                    next.width = (next.width + dx).min(max_w);
                    next.height = (next.height + dy).min(max_h);
                }
            } else {
                next.x += dx;
                next.y += dy;
            }
            emit(next, w, cx);
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_aspect_region_preserves_center_and_scales_from_the_original() {
        let region = CropRegion {
            x: 10.,
            y: 20.,
            width: 160.,
            height: 130.,
        }
        .aspect_ratio(16. / 9.);
        assert_eq!(
            (region.x, region.y, region.width, region.height),
            (10., 40., 160., 90.)
        );
        let half = region.zoom(0.5);
        assert_eq!(
            (half.x, half.y, half.width, half.height),
            (50., 62.5, 80., 45.)
        );
    }
    #[test]
    fn crop_uses_original_pixels_and_circular_alpha() {
        let src = CropSource {
            source: "test".into(),
            pixels: Arc::new(RgbaImage::from_fn(20, 10, |x, y| {
                ::image::Rgba([x as u8, y as u8, 0, 255])
            })),
        };
        let r = CropRegion {
            x: 19.,
            y: 0.,
            width: 14.,
            height: 10.,
        };
        let out = src.crop(r, CropShape::Circle);
        assert_eq!(out.dimensions(), (10, 10));
        assert_eq!(out[(0, 0)][3], 0);
        assert_eq!(out[(5, 5)].0, [15, 5, 0, 255]);
        let edge = CropRegion {
            x: 11.5,
            y: 1.5,
            width: 8.5,
            height: 8.5,
        };
        let bytes = src.crop_png(edge, CropShape::Circle).unwrap();
        let png = ::image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (9, 9));
        assert_eq!(png[(0, 0)][3], 0);
    }
}
