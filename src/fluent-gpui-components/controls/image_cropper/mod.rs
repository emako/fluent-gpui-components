//! Interactive crop selection in source pixels. Decoding and exporting are
//! explicit operations so rendering never performs synchronous image I/O.
mod selection;
mod surface;
mod thumb;
use crate::{FluentImageSource, controls::callbacks::UiEvent};
use ::image::{ImageResult, RgbaImage};
use gpui::{App, ElementId, Hsla, IntoElement, Window};
pub use selection::{CropConstraints, CropError, CropThumb, ThumbPlacement};
use std::{rc::Rc, sync::Arc};
pub use thumb::*;

#[derive(Clone)]
pub struct CropSource {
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
            pixels: Arc::new(pixels.into_rgba8()),
        })
    }
    pub fn dimensions(&self) -> (u32, u32) {
        self.pixels.dimensions()
    }
    pub fn initial_region(&self, shape: CropShape) -> CropRegion {
        CropConstraints {
            shape,
            ..Default::default()
        }
        .initial(self.dimensions())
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
    /// Encode the original pixels, not the scaled preview. Use keep_rectangular
    /// for file formats that do not support alpha or to preserve circle corners.
    pub fn encode(
        &self,
        region: CropRegion,
        shape: CropShape,
        format: CropFileFormat,
        keep_rectangular: bool,
    ) -> ImageResult<Vec<u8>> {
        let pixels = self.crop(
            region,
            if keep_rectangular {
                CropShape::Rectangle
            } else {
                shape
            },
        );
        let mut bytes = std::io::Cursor::new(Vec::new());
        let fmt = match format {
            CropFileFormat::Png => image::ImageFormat::Png,
            CropFileFormat::Jpeg => image::ImageFormat::Jpeg,
            CropFileFormat::Bmp => image::ImageFormat::Bmp,
            CropFileFormat::Tiff => image::ImageFormat::Tiff,
            CropFileFormat::Gif => image::ImageFormat::Gif,
        };
        if format == CropFileFormat::Jpeg {
            let rgb = image::RgbImage::from_fn(pixels.width(), pixels.height(), |x, y| {
                let [r, g, b, a] = pixels[(x, y)].0;
                image::Rgb([r, g, b].map(|c| ((u16::from(c) * u16::from(a) + 127) / 255) as u8))
            });
            rgb.write_to(&mut bytes, fmt)?;
        } else {
            pixels.write_to(&mut bytes, fmt)?;
        }
        Ok(bytes.into_inner())
    }
    /// Encode the current selection without modifying the source file.
    pub fn crop_png(&self, region: CropRegion, shape: CropShape) -> ImageResult<Vec<u8>> {
        self.encode(region, shape, CropFileFormat::Png, false)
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropFileFormat {
    Png,
    Jpeg,
    Bmp,
    Tiff,
    Gif,
}

/// Long-lived crop model. All regions are in source pixels, independent of DPI.
/// Clones share the decoded source and have independent selections.
#[derive(Clone)]
pub struct CropState {
    source: CropSource,
    constraints: CropConstraints,
    region: CropRegion,
}
impl CropState {
    /// Create a model with the Toolkit's 40-pixel minimum selection.
    pub fn new(source: CropSource) -> Result<Self, CropError> {
        Self::with_constraints(source, CropConstraints::default())
    }
    /// Set a smaller minimum here when editing icons or other small sources.
    pub fn with_constraints(
        source: CropSource,
        constraints: CropConstraints,
    ) -> Result<Self, CropError> {
        constraints.validate_source(source.dimensions())?;
        let region = constraints.initial(source.dimensions());
        Ok(Self {
            source,
            constraints,
            region,
        })
    }
    pub fn source(&self) -> &CropSource {
        &self.source
    }
    /// An incompatible source leaves the existing image and selection intact.
    pub fn replace_source(&mut self, source: CropSource) -> Result<(), CropError> {
        *self = Self::with_constraints(source, self.constraints)?;
        Ok(())
    }
    pub fn cropped_region(&self) -> CropRegion {
        self.region
    }
    pub fn constraints(&self) -> CropConstraints {
        self.constraints
    }
    pub fn set_constraints(&mut self, constraints: CropConstraints) -> Result<(), CropError> {
        constraints.validate_source(self.source.dimensions())?;
        let mut r = self.region;
        if constraints.shape == CropShape::Circle || constraints.aspect_ratio.is_some() {
            // Changing aspect starts with the longest side and keeps the
            // previous focal point. Reset alone selects the whole image.
            let side = r.width.max(r.height);
            r.x += (r.width - side) * 0.5;
            r.y += (r.height - side) * 0.5;
            r.width = side;
            r.height = side;
        }
        let region = constraints.fit(self.source.dimensions(), r);
        constraints.validate(self.source.dimensions(), region)?;
        self.constraints = constraints;
        self.region = region;
        Ok(())
    }
    pub fn reset(&mut self) {
        self.region = self.constraints.initial(self.source.dimensions());
    }
    pub fn try_set_cropped_region(&mut self, region: CropRegion) -> Result<(), CropError> {
        self.constraints
            .validate(self.source.dimensions(), region)?;
        self.region = region;
        Ok(())
    }
    pub fn encode(&self, format: CropFileFormat, keep_rectangular: bool) -> ImageResult<Vec<u8>> {
        self.source.encode(
            self.region,
            self.constraints.shape,
            format,
            keep_rectangular,
        )
    }
    pub fn view(&self, id: impl Into<ElementId>) -> ImageCropper {
        image_cropper(id, self.source.clone(), self.region).constraints(self.constraints)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct CropThumbStyle {
    pub size: f32,
    pub background: Option<Hsla>,
    pub border: Option<Hsla>,
}
impl Default for CropThumbStyle {
    fn default() -> Self {
        Self {
            size: 24.,
            background: None,
            border: None,
        }
    }
}
#[derive(IntoElement)]
pub struct ImageCropper {
    id: ElementId,
    source: CropSource,
    region: CropRegion,
    rules: CropConstraints,
    size: (f32, f32),
    padding: f32,
    placement: ThumbPlacement,
    primary: CropThumbStyle,
    secondary: CropThumbStyle,
    mask: Option<Hsla>,
    overlay: Option<Hsla>,
    enabled: bool,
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
        rules: Default::default(),
        size: (420., 360.),
        padding: 80.,
        placement: ThumbPlacement::All,
        primary: Default::default(),
        secondary: Default::default(),
        mask: None,
        overlay: None,
        enabled: true,
        changed: None,
    }
}
impl ImageCropper {
    pub fn constraints(mut self, rules: CropConstraints) -> Self {
        self.rules = rules;
        self
    }
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.rules.aspect_ratio = (ratio.is_finite() && ratio > 0.).then_some(ratio);
        self
    }
    pub fn shape(mut self, shape: CropShape) -> Self {
        self.rules.shape = shape;
        self
    }
    pub fn thumb_placement(mut self, placement: ThumbPlacement) -> Self {
        self.placement = placement;
        self
    }
    pub fn primary_thumb_style(mut self, style: CropThumbStyle) -> Self {
        self.primary = style;
        self
    }
    pub fn secondary_thumb_style(mut self, style: CropThumbStyle) -> Self {
        self.secondary = style;
        self
    }
    pub fn mask(mut self, brush: Hsla) -> Self {
        self.mask = Some(brush);
        self
    }
    pub fn overlay(mut self, brush: Hsla) -> Self {
        self.overlay = Some(brush);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn padding(mut self, p: f32) -> Self {
        self.padding = p.max(0.);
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
    fn minimum_includes_ratio_and_failed_replacement_is_atomic() {
        let source = |w, h| CropSource {
            pixels: Arc::new(RgbaImage::new(w, h)),
        };
        let mut state = CropState::new(source(120, 80)).unwrap();
        let wide = CropConstraints {
            aspect_ratio: Some(2.),
            ..Default::default()
        };
        state.set_constraints(wide).unwrap();
        let old = state.cropped_region();
        assert_eq!(
            state.replace_source(source(79, 64)),
            Err(CropError::TooSmall)
        );
        assert_eq!(state.source().dimensions(), (120, 80));
        assert_eq!(state.cropped_region(), old);
        assert_eq!(
            state.set_constraints(CropConstraints {
                aspect_ratio: Some(4.),
                ..wide
            }),
            Err(CropError::TooSmall)
        );
        assert_eq!(state.constraints(), wide);
        assert_eq!(state.cropped_region(), old);
        state.replace_source(source(80, 40)).unwrap();
        assert!(matches!(
            CropState::new(source(16, 16)),
            Err(CropError::TooSmall)
        ));
        let small = CropConstraints {
            min_cropped_pixel_length: 8.,
            ..Default::default()
        };
        assert!(CropState::with_constraints(source(16, 16), small).is_ok());
    }
    #[test]
    fn crop_uses_original_pixels_and_circular_alpha() {
        let src = CropSource {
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
