mod cache;
mod mask;
pub(crate) use cache::DisplayRequest;
pub use mask::{AlphaMask, ImageCastingSource};
pub mod store;

pub use store::{DecodedPayload, FluentImageSource, FluentImageStore, ImageLoadState};

type FailureEvent = Rc<dyn Fn(&FluentImageSource, &mut Window, &mut App)>;
use crate::controls::callbacks::UiAction;
use std::rc::Rc;

use gpui::{
    App, Bounds, Corners, ElementId, IntoElement, ParentElement, Pixels, Point, RenderOnce, Size,
    Styled, Window, canvas, div, point, px, size,
};

use store::rasterize_svg_at;

/// Image stretch mode matching `FluxImageStretch` / `oxent::ImageStretch`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageStretch {
    None,
    Fill,
    #[default]
    Uniform,
    UniformToFill,
}

impl ImageStretch {
    pub fn label(self) -> &'static str {
        match self {
            ImageStretch::None => "None",
            ImageStretch::Fill => "Fill",
            ImageStretch::Uniform => "Uniform",
            ImageStretch::UniformToFill => "UniformToFill",
        }
    }
}

/// Nine-grid slice insets (in source pixels) matching `XentInsets` in `flux_image.c::image_draw_nine`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NineGrid {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl NineGrid {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn uniform(v: f32) -> Self {
        Self {
            left: v,
            top: v,
            right: v,
            bottom: v,
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.left > 0.0 || self.top > 0.0 || self.right > 0.0 || self.bottom > 0.0
    }
}

/// Exact port of `flux_image.c::image_dest`.
pub fn compute_image_dest(
    bounds: Bounds<Pixels>,
    nat_w: f32,
    nat_h: f32,
    stretch: ImageStretch,
) -> Bounds<Pixels> {
    if nat_w <= 0.0 || nat_h <= 0.0 || stretch == ImageStretch::Fill {
        return bounds;
    }
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    let sx = bw / nat_w;
    let sy = bh / nat_h;
    let s = match stretch {
        ImageStretch::None => 1.0,
        ImageStretch::Fill => 1.0,
        ImageStretch::Uniform => sx.min(sy),
        ImageStretch::UniformToFill => sx.max(sy),
    };
    let dw = nat_w * s;
    let dh = nat_h * s;
    Bounds {
        origin: point(
            bounds.origin.x + px((bw - dw) * 0.5),
            bounds.origin.y + px((bh - dh) * 0.5),
        ),
        size: size(px(dw), px(dh)),
    }
}

/// Exact port of `flux_image_view.c::image_measure` for optional explicit width/height.
pub fn measure_image_size(
    explicit_w: Option<f32>,
    explicit_h: Option<f32>,
    natural: Option<(f32, f32)>,
    stretch: ImageStretch,
) -> (f32, f32) {
    match (explicit_w, explicit_h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => match natural {
            Some((nw, nh)) if nw > 0.0 && nh > 0.0 => {
                if stretch == ImageStretch::None {
                    (w, nh)
                } else {
                    let s = w / nw;
                    (nw * s, nh * s)
                }
            }
            _ => (w, 0.0),
        },
        (None, Some(h)) => match natural {
            Some((nw, nh)) if nw > 0.0 && nh > 0.0 => {
                if stretch == ImageStretch::None {
                    (nw, h)
                } else {
                    let s = h / nh;
                    (nw * s, nh * s)
                }
            }
            _ => (0.0, h),
        },
        (None, None) => natural.unwrap_or((0.0, 0.0)),
    }
}

/// Paint a decoded image payload into `bounds` with stretch, optional NineGrid, and corner radii.
pub(crate) fn paint_decoded_image(
    payload: &DecodedPayload,
    nat_w: f32,
    nat_h: f32,
    bounds: Bounds<Pixels>,
    stretch: ImageStretch,
    nine_grid: NineGrid,
    corner_radii: Corners<Pixels>,
    frame_index: usize,
    mask: Option<gpui::Hsla>,
    window: &mut Window,
    cx: &mut App,
) {
    let dest = compute_image_dest(bounds, nat_w, nat_h, stretch);
    let dw = f32::from(dest.size.width);
    let dh = f32::from(dest.size.height);
    if dw <= 0.0 || dh <= 0.0 {
        return;
    }

    match payload {
        DecodedPayload::Svg {
            parsed,
            raster_cache,
        } => {
            let scale = window.scale_factor();
            let pw = (dw * scale).round().max(1.0) as u32;
            let ph = (dh * scale).round().max(1.0) as u32;
            let svg_renderer = cx.svg_renderer();
            if let Some(render_img) = rasterize_svg_at(parsed, raster_cache, pw, ph, &svg_renderer)
            {
                FluentImageStore::pin(&render_img, window, cx);
                if let Some((pixels, frame)) = mask::painted_image(&render_img, 0, mask, window, cx)
                {
                    let _ = window.paint_image(bounds, dest, corner_radii, pixels, frame, false);
                }
            }
        }
        DecodedPayload::Raster { image, .. } => {
            FluentImageStore::pin(image, window, cx);
            let idx = frame_index.min(image.frame_count().saturating_sub(1));
            let Some((image, idx)) = mask::painted_image(image, idx, mask, window, cx) else {
                return;
            };
            if nine_grid.is_active() {
                paint_nine_grid(image, idx, nat_w, nat_h, dest, nine_grid, window);
            } else {
                let _ = window.paint_image(bounds, dest, corner_radii, image, idx, false);
            }
        }
    }
}

/// Exact port of `flux_image.c::image_draw_nine` + `image_snap`.
fn paint_nine_grid(
    image: std::sync::Arc<gpui::RenderImage>,
    frame_index: usize,
    nat_w: f32,
    nat_h: f32,
    d: Bounds<Pixels>,
    n: NineGrid,
    window: &mut Window,
) {
    let dw = f32::from(d.size.width);
    let dh = f32::from(d.size.height);
    let x0 = f32::from(d.origin.x);
    let y0 = f32::from(d.origin.y);
    if dw <= 0.0 || dh <= 0.0 || nat_w <= 0.0 || nat_h <= 0.0 {
        return;
    }

    let k = 1.0f32
        .min(dw / (n.left + n.right).max(1e-3))
        .min(dh / (n.top + n.bottom).max(1e-3));

    let sx = [0.0, n.left, nat_w - n.right, nat_w];
    let sy = [0.0, n.top, nat_h - n.bottom, nat_h];
    let mut dx = [x0, x0 + n.left * k, x0 + dw - n.right * k, x0 + dw];
    let mut dy = [y0, y0 + n.top * k, y0 + dh - n.bottom * k, y0 + dh];

    // Snap slice boundaries to device pixels (matching `flux_image.c::image_snap`).
    let sf = window.scale_factor();
    if sf > 0.0 {
        for v in &mut dx {
            *v = (*v * sf).round() / sf;
        }
        for v in &mut dy {
            *v = (*v * sf).round() / sf;
        }
    }

    for cell in 0..9 {
        let i = cell % 3;
        let j = cell / 3;
        let sw = sx[i + 1] - sx[i];
        let sh = sy[j + 1] - sy[j];
        let cw = dx[i + 1] - dx[i];
        let ch = dy[j + 1] - dy[j];
        if sw <= 0.0 || sh <= 0.0 || cw <= 0.0 || ch <= 0.0 {
            continue;
        }
        let scale_x = cw / sw;
        let scale_y = ch / sh;
        let cell_bounds = Bounds {
            origin: Point::new(px(dx[i]), px(dy[j])),
            size: Size::new(px(cw), px(ch)),
        };
        let image_bounds = Bounds {
            origin: Point::new(px(dx[i] - sx[i] * scale_x), px(dy[j] - sy[j] * scale_y)),
            size: Size::new(px(nat_w * scale_x), px(nat_h * scale_y)),
        };
        let _ = window.paint_image(
            cell_bounds,
            image_bounds,
            Corners::default(),
            image.clone(),
            frame_index,
            false,
        );
    }
}

/// WinUI 3 `Image` control refactored 1:1 from `vendor/fluxent/src/render/flux_image.c`,
/// `flux_image_decode.c`, and `flux_image_view.c`.
///
/// Supports off-UI-thread decoding, natural-size measurement, `Uniform` / `Fill` / `None` /
/// `UniformToFill` stretch modes, animated GIF, APNG, crisp vector SVG rasterization, and NineGrid.
#[derive(IntoElement, Clone)]
pub struct FluentImage {
    mask: Option<gpui::Hsla>,
    id: Option<ElementId>,
    source: Option<FluentImageSource>,
    width: Option<f32>,
    height: Option<f32>,
    stretch: ImageStretch,
    nine_grid: NineGrid,
    corner_radius: f32,
    failure: Option<FailureEvent>,
    on_opened: Option<UiAction>,
    on_failed: Option<UiAction>,
}

impl FluentImage {
    pub fn new(source: impl Into<FluentImageSource>) -> Self {
        Self {
            id: None,
            mask: None,
            source: Some(source.into()),
            width: None,
            height: None,
            stretch: ImageStretch::Uniform,
            nine_grid: NineGrid::default(),
            corner_radius: 0.0,
            failure: None,
            on_opened: None,
            on_failed: None,
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.width = Some(w);
        self.height = Some(h);
        self
    }

    pub fn stretch(mut self, stretch: ImageStretch) -> Self {
        self.stretch = stretch;
        self
    }

    pub fn nine_grid(mut self, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        self.nine_grid = NineGrid::new(left, top, right, bottom);
        self
    }

    pub fn nine_grid_uniform(mut self, inset: f32) -> Self {
        self.nine_grid = NineGrid::uniform(inset);
        self
    }

    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius;
        self
    }

    pub fn on_opened(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_opened = Some(Rc::new(handler));
        self
    }

    pub fn on_image_failed(
        mut self,
        f: impl Fn(&FluentImageSource, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.failure = Some(Rc::new(f));
        self
    }
    pub fn on_failed(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_failed = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FluentImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(source) = self.source else {
            return div()
                .w(px(self.width.unwrap_or(0.0)))
                .h(px(self.height.unwrap_or(0.0)))
                .into_any_element();
        };

        let source_key = source.cache_key();
        let instance = match self.id {
            Some(id) => ElementId::from((id, source_key)),
            None => ElementId::Name(format!("fluent-img-{source_key}").into()),
        };
        let instance_key = FluentImageStore::track_instance(instance, window, cx);

        let request = DisplayRequest {
            width: self.width,
            height: self.height,
            stretch: if self.nine_grid.is_active() {
                ImageStretch::None
            } else {
                self.stretch
            },
            scale: window.scale_factor(),
        };
        let state = FluentImageStore::request_for_display(&source, request, window, cx);
        let (natural, payload, failed) = state.unwrap_or((None, None, false));

        if let Some(opened) =
            FluentImageStore::take_report_event(instance_key, payload.is_some(), failed, cx)
        {
            if opened {
                if let Some(ref cb) = self.on_opened {
                    cb(window, cx);
                }
            } else {
                if let Some(cb) = &self.failure {
                    cb(&source, window, cx);
                }
                if let Some(cb) = &self.on_failed {
                    cb(window, cx);
                }
            }
        }

        let (w, h) = measure_image_size(self.width, self.height, natural, self.stretch);
        let frame_index = payload
            .as_ref()
            .map(|p| FluentImageStore::step_playback(instance_key, p, window, cx))
            .unwrap_or(0);

        let stretch = self.stretch;
        let nine = self.nine_grid;
        let radii = Corners::all(px(self.corner_radius));
        let (nat_w, nat_h) = natural.unwrap_or((0.0, 0.0));

        div()
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        if let Some(ref payload) = payload {
                            paint_decoded_image(
                                payload,
                                nat_w,
                                nat_h,
                                bounds,
                                stretch,
                                nine,
                                radii,
                                frame_index,
                                self.mask,
                                window,
                                cx,
                            );
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}

/// Construct a [`FluentImage`] from any [`FluentImageSource`] (file path or memory bytes).
pub fn fluent_image(source: impl Into<FluentImageSource>) -> FluentImage {
    FluentImage::new(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_dest_matches_winui_stretch_modes() {
        let bounds = Bounds {
            origin: point(px(10.0), px(20.0)),
            size: size(px(180.0), px(110.0)),
        };

        let fill = compute_image_dest(bounds, 1920.0, 1080.0, ImageStretch::Fill);
        assert_eq!(fill, bounds);

        let uni = compute_image_dest(bounds, 1920.0, 1080.0, ImageStretch::Uniform);
        assert!((f32::from(uni.size.width) - 180.0).abs() < 0.01);
        assert!((f32::from(uni.size.height) - 101.25).abs() < 0.01);

        let utf = compute_image_dest(bounds, 1920.0, 1080.0, ImageStretch::UniformToFill);
        assert!((f32::from(utf.size.height) - 110.0).abs() < 0.01);
        assert!(f32::from(utf.size.width) > 195.0);

        let none = compute_image_dest(bounds, 48.0, 48.0, ImageStretch::None);
        assert_eq!(f32::from(none.size.width), 48.0);
        assert_eq!(f32::from(none.size.height), 48.0);
    }

    #[test]
    fn image_measure_uses_natural_size_when_unspecified() {
        assert_eq!(
            measure_image_size(None, None, Some((96.0, 96.0)), ImageStretch::Uniform),
            (96.0, 96.0)
        );
        assert_eq!(
            measure_image_size(Some(192.0), None, Some((96.0, 48.0)), ImageStretch::Uniform),
            (192.0, 96.0)
        );
        assert_eq!(
            measure_image_size(
                Some(240.0),
                Some(80.0),
                Some((48.0, 48.0)),
                ImageStretch::Fill
            ),
            (240.0, 80.0)
        );
    }
}
