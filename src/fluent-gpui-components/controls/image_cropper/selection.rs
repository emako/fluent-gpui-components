//! Source-space constraints shared by drag, keyboard, programmatic edits and export.
use super::{CropRegion, CropShape};
use gpui::{CursorStyle, Pixels, Point};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThumbPlacement {
    #[default]
    All,
    Corners,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropThumb {
    Top,
    Bottom,
    Left,
    Right,
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}
impl CropThumb {
    pub const EDGES: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];
    pub const CORNERS: [Self; 4] = [
        Self::UpperLeft,
        Self::UpperRight,
        Self::LowerLeft,
        Self::LowerRight,
    ];
    pub(super) fn all(shape: CropShape, placement: ThumbPlacement) -> impl Iterator<Item = Self> {
        Self::EDGES
            .into_iter()
            .filter(move |_| shape == CropShape::Circle || placement == ThumbPlacement::All)
            .chain(
                Self::CORNERS
                    .into_iter()
                    .filter(move |_| shape == CropShape::Rectangle),
            )
    }
    pub(super) fn direction(self) -> (f32, f32) {
        use CropThumb::*;
        match self {
            Top => (0., -1.),
            Bottom => (0., 1.),
            Left => (-1., 0.),
            Right => (1., 0.),
            UpperLeft => (-1., -1.),
            UpperRight => (1., -1.),
            LowerLeft => (-1., 1.),
            LowerRight => (1., 1.),
        }
    }
    pub(super) fn cursor(self) -> CursorStyle {
        use CropThumb::*;
        match self {
            Top | Bottom => CursorStyle::ResizeUpDown,
            Left | Right => CursorStyle::ResizeLeftRight,
            UpperLeft | LowerRight => CursorStyle::ResizeUpLeftDownRight,
            UpperRight | LowerLeft => CursorStyle::ResizeUpRightDownLeft,
        }
    }
    pub(super) fn label(self) -> &'static str {
        use CropThumb::*;
        match self {
            Top => "Crop top",
            Bottom => "Crop bottom",
            Left => "Crop left",
            Right => "Crop right",
            UpperLeft => "Crop top left",
            UpperRight => "Crop top right",
            LowerLeft => "Crop bottom left",
            LowerRight => "Crop bottom right",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropError {
    InvalidSize,
    OutsideSource,
    TooSmall,
    WrongAspectRatio,
}
impl std::fmt::Display for CropError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidSize => "Invalid crop size or constraints.",
            Self::OutsideSource => "The crop must fit inside the image.",
            Self::TooSmall => "The image or selection is too small for this crop.",
            Self::WrongAspectRatio => "The selection does not match the aspect ratio.",
        })
    }
}
impl std::error::Error for CropError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropConstraints {
    pub shape: CropShape,
    pub aspect_ratio: Option<f32>,
    /// Minimum selection edge in source pixels.
    pub min_cropped_pixel_length: f32,
    /// Minimum visible edge while manipulating a thumb, in DIPs.
    pub min_selected_length: f32,
}
impl Default for CropConstraints {
    fn default() -> Self {
        Self {
            shape: CropShape::Rectangle,
            aspect_ratio: None,
            min_cropped_pixel_length: 40.,
            min_selected_length: 40.,
        }
    }
}
impl CropConstraints {
    fn ratio(self) -> Option<f32> {
        if self.shape == CropShape::Circle {
            Some(1.)
        } else {
            self.aspect_ratio.filter(|k| k.is_finite() && *k > 0.)
        }
    }
    pub fn initial(self, (width, height): (u32, u32)) -> CropRegion {
        let full = CropRegion {
            x: 0.,
            y: 0.,
            width: width as f32,
            height: height as f32,
        };
        self.ratio().map_or(full, |k| full.aspect_ratio(k))
    }
    /// Check the minimum *source* size, including the requested aspect ratio.
    /// The visible minimum only constrains interactive resizing.
    pub fn validate_source(self, dims: (u32, u32)) -> Result<(), CropError> {
        if dims.0 == 0
            || dims.1 == 0
            || [self.min_cropped_pixel_length, self.min_selected_length]
                .iter()
                .any(|v| !v.is_finite() || *v < 0.)
            || self.aspect_ratio.is_some_and(|k| !k.is_finite() || k <= 0.)
        {
            return Err(CropError::InvalidSize);
        }
        let max = self.initial(dims);
        if max.width.min(max.height) + 0.001 < self.min_cropped_pixel_length.max(1.) {
            return Err(CropError::TooSmall);
        }
        Ok(())
    }
    pub fn validate(self, dims: (u32, u32), r: CropRegion) -> Result<(), CropError> {
        self.validate_source(dims)?;
        if ![r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())
            || r.width < 1.
            || r.height < 1.
        {
            return Err(CropError::InvalidSize);
        }
        if r.x < 0.
            || r.y < 0.
            || r.x + r.width > dims.0 as f32 + 0.001
            || r.y + r.height > dims.1 as f32 + 0.001
        {
            return Err(CropError::OutsideSource);
        }
        if r.width.min(r.height) + 0.001 < self.min_cropped_pixel_length {
            return Err(CropError::TooSmall);
        }
        if self
            .ratio()
            .is_some_and(|k| (r.width - k * r.height).abs() > 0.001 * r.width.max(1.))
        {
            return Err(CropError::WrongAspectRatio);
        }
        Ok(())
    }
    pub(super) fn fit(self, dims: (u32, u32), mut r: CropRegion) -> CropRegion {
        let full = self.initial(dims);
        if ![r.x, r.y, r.width, r.height].iter().all(|n| n.is_finite())
            || r.width <= 0.
            || r.height <= 0.
        {
            return full;
        }
        if let Some(k) = self.ratio() {
            r = r.aspect_ratio(k);
            let min = self.min_cropped_pixel_length.max(1.);
            let factor = (min / r.width.min(r.height))
                .max(1.)
                .min(full.width / r.width)
                .min(full.height / r.height);
            r = r.zoom(factor);
        } else {
            r.width = r.width.max(self.min_cropped_pixel_length);
            r.height = r.height.max(self.min_cropped_pixel_length);
        }
        r.fit(dims, self.shape)
    }
    /// Move one thumb by a source-space offset. An edge keeps the opposite
    /// edge and orthogonal center fixed. A corner anchors its opposite corner.
    pub fn resize(
        self,
        dims: (u32, u32),
        r: CropRegion,
        thumb: CropThumb,
        dx: f32,
        dy: f32,
        scale: f32,
    ) -> CropRegion {
        let (sx, sy) = thumb.direction();
        let (w, h) = (dims.0 as f32, dims.1 as f32);
        let (cx, cy) = (r.x + r.width * 0.5, r.y + r.height * 0.5);
        let max_len = |s: f32, center: f32, length: f32, total: f32| {
            if s > 0. {
                total - center + length * 0.5
            } else if s < 0. {
                center + length * 0.5
            } else {
                2. * center.min(total - center)
            }
        };
        let max_w = max_len(sx, cx, r.width, w).max(r.width);
        let max_h = max_len(sy, cy, r.height, h).max(r.height);
        let min = self
            .min_cropped_pixel_length
            .max(self.min_selected_length / scale.max(0.001))
            .max(1.);
        let (width, height) = if let Some(k) = self.ratio() {
            let delta = if sx == 0. {
                dy * sy
            } else if sy == 0. {
                dx * sx / k
            } else {
                (dx * sx * k + dy * sy) / (1. + k * k)
            };
            let max = max_h.min(max_w / k);
            let height = (r.height + delta).clamp(min.max(min / k).min(r.height).min(max), max);
            (height * k, height)
        } else {
            (
                (r.width + dx * sx).clamp(min.min(r.width), max_w),
                (r.height + dy * sy).clamp(min.min(r.height), max_h),
            )
        };
        self.fit(
            dims,
            CropRegion {
                x: r.x + (r.width - width) * (1. - sx) * 0.5,
                y: r.y + (r.height - height) * (1. - sy) * 0.5,
                width,
                height,
            },
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Viewport {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}
impl Viewport {
    pub fn new(area: (f32, f32), padding: f32, r: CropRegion) -> Self {
        let (w, h) = area;
        let scale =
            ((w - 2. * padding).max(1.) / r.width).min((h - 2. * padding).max(1.) / r.height);
        Self {
            scale,
            x: w * 0.5 - (r.x + r.width * 0.5) * scale,
            y: h * 0.5 - (r.y + r.height * 0.5) * scale,
        }
    }
    pub fn display(self, r: CropRegion) -> CropRegion {
        CropRegion {
            x: self.x + r.x * self.scale,
            y: self.y + r.y * self.scale,
            width: r.width * self.scale,
            height: r.height * self.scale,
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub origin: Point<Pixels>,
    pub region: CropRegion,
    pub thumb: Option<CropThumb>,
    pub view: Viewport,
}
impl Drag {
    pub fn update(self, p: Point<Pixels>, rules: CropConstraints, dims: (u32, u32)) -> CropRegion {
        let delta = p - self.origin;
        let (dx, dy) = (
            f32::from(delta.x) / self.view.scale,
            f32::from(delta.y) / self.view.scale,
        );
        if let Some(thumb) = self.thumb {
            rules.resize(dims, self.region, thumb, dx, dy, self.view.scale)
        } else {
            rules.fit(
                dims,
                CropRegion {
                    x: self.region.x - dx,
                    y: self.region.y - dy,
                    ..self.region
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eight_handles_stay_inside_and_preserve_opposite_anchor() {
        let rect = CropRegion {
            x: 100.,
            y: 100.,
            width: 400.,
            height: 300.,
        };
        for ratio in [None, Some(4. / 3.)] {
            let rules = CropConstraints {
                aspect_ratio: ratio,
                ..Default::default()
            };
            for thumb in CropThumb::all(CropShape::Rectangle, ThumbPlacement::All) {
                let (sx, sy) = thumb.direction();
                for d in [-500., -60., 20., 800.] {
                    let n = rules.resize((800, 640), rect, thumb, d * sx, d * sy, 1.);
                    assert_eq!(rules.validate((800, 640), n), Ok(()));
                    assert!(
                        (n.x + n.width * (1. - sx) * 0.5 - rect.x - rect.width * (1. - sx) * 0.5)
                            .abs()
                            < 0.01
                    );
                    assert!(
                        (n.y + n.height * (1. - sy) * 0.5 - rect.y - rect.height * (1. - sy) * 0.5)
                            .abs()
                            < 0.01
                    );
                }
            }
        }
        assert_eq!(
            CropThumb::all(CropShape::Circle, ThumbPlacement::Corners).collect::<Vec<_>>(),
            CropThumb::EDGES
        );
    }
}
