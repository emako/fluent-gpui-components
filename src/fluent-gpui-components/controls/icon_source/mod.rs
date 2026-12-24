//! Reusable, renderer-independent descriptions for Fluent symbols, glyphs,
//! images, alpha-masked bitmaps and vector paths.
use crate::{
    ActiveFluentTheme, FlowDirection, FluentImageSource, FontIcon, ImageStretch, fluent_image,
    font_icon,
};
use gpui::{
    AnyElement, App, Hsla, IntoElement, ParentElement, PathBuilder, RenderOnce, SharedString,
    Styled, Window, canvas, div, point, px,
};
use std::{fmt, rc::Rc};
use svgtypes::{SimplePathSegment as Segment, SimplifyingPathParser};

#[derive(Clone)]
enum Glyph {
    Font(FontIcon),
    Image(FluentImageSource),
    Mask(FluentImageSource),
    Path(Rc<[Segment]>, [f32; 4]),
}

/// A description, not a retained GPUI element. Create any number of
/// independently styled instances in the current frame.
#[derive(Clone)]
pub struct IconSource {
    glyph: Glyph,
    size: f32,
    color: Option<Hsla>,
}
impl IconSource {
    fn new(glyph: Glyph) -> Self {
        Self {
            glyph,
            size: 20.,
            color: None,
        }
    }
    pub fn create_icon_element(&self) -> IconSourceElement {
        IconSourceElement {
            source: self.clone(),
        }
    }
    pub fn symbol(name: impl Into<SharedString>) -> Self {
        symbol_icon(name).into()
    }
    pub fn image(src: impl Into<FluentImageSource>) -> Self {
        image_icon(src).into()
    }
    pub fn bitmap(src: impl Into<FluentImageSource>) -> Self {
        bitmap_icon(src).into()
    }
    pub fn path(data: &str) -> Result<Self, PathIconError> {
        path_icon(data).map(Into::into)
    }
}
impl From<FontIcon> for IconSource {
    fn from(glyph: FontIcon) -> Self {
        Self::new(Glyph::Font(glyph))
    }
}
#[derive(Clone, IntoElement)]
pub struct IconSourceElement {
    source: IconSource,
}
impl IconSourceElement {
    pub fn new(source: impl Into<IconSource>) -> Self {
        Self {
            source: source.into(),
        }
    }
    pub fn color(mut self, ink: Hsla) -> Self {
        self.source.color = Some(ink);
        self
    }
    pub fn size(mut self, value: f32) -> Self {
        if value.is_finite() && value >= 0. {
            self.source.size = value;
        }
        self
    }
    pub fn requested_size(&self) -> f32 {
        self.source.size
    }
}
pub fn icon_source_element(source: impl Into<IconSource>) -> IconSourceElement {
    IconSourceElement::new(source)
}
impl RenderOnce for IconSourceElement {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let side = self.source.size;
        let ink = self
            .source
            .color
            .unwrap_or(cx.fluent_theme().colors.text_primary);
        let child = match self.source.glyph {
            Glyph::Font(glyph) => {
                let glyph = glyph.size(side);
                if let Some(c) = self.source.color {
                    glyph.color(c)
                } else {
                    glyph
                }
                .into_any_element()
            }
            Glyph::Image(source) => fluent_image(source)
                .size(side, side)
                .stretch(ImageStretch::Uniform)
                .into_any_element(),
            Glyph::Mask(source) => fluent_image(source)
                .size(side, side)
                .stretch(ImageStretch::Uniform)
                .get_alpha_mask()
                .tint(ink),
            Glyph::Path(path, rect) => draw_path(path, rect, ink),
        };
        div()
            .flex_shrink_0()
            .overflow_hidden()
            .size(px(side))
            .flex()
            .items_center()
            .justify_center()
            .child(child)
    }
}

macro_rules! icon_element {
    ($kind:ident) => {
        #[derive(Clone, IntoElement)]
        pub struct $kind(IconSourceElement);
        impl $kind {
            pub fn color(mut self, ink: Hsla) -> Self {
                self.0 = self.0.color(ink);
                self
            }
            pub fn size(mut self, side: f32) -> Self {
                self.0 = self.0.size(side);
                self
            }
            pub fn source(&self) -> IconSource {
                self.0.source.clone()
            }
        }
        impl From<$kind> for IconSource {
            fn from(icon: $kind) -> Self {
                icon.0.source
            }
        }
        impl RenderOnce for $kind {
            fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
                self.0
            }
        }
    };
}
icon_element!(SymbolIcon);
icon_element!(BitmapIcon);
icon_element!(ImageIcon);
icon_element!(PathIcon);

pub fn symbol_icon(name: impl Into<SharedString>) -> SymbolIcon {
    SymbolIcon::new(name)
}
impl SymbolIcon {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self(icon_source_element(font_icon(name)))
    }
    pub fn mirror_rtl(mut self, value: bool) -> Self {
        if let Glyph::Font(f) = &mut self.0.source.glyph {
            *f = f.clone().mirror_rtl(value);
        }
        self
    }
    pub fn flow_direction(mut self, value: FlowDirection) -> Self {
        if let Glyph::Font(f) = &mut self.0.source.glyph {
            *f = f.clone().flow_direction(value);
        }
        self
    }
}
pub fn image_icon(source: impl Into<FluentImageSource>) -> ImageIcon {
    ImageIcon::new(source)
}
impl ImageIcon {
    pub fn new(source: impl Into<FluentImageSource>) -> Self {
        Self(IconSource::new(Glyph::Image(source.into())).create_icon_element())
    }
    pub fn image_source(&self) -> &FluentImageSource {
        let Glyph::Image(source) = &self.0.source.glyph else {
            unreachable!()
        };
        source
    }
}
pub fn bitmap_icon(source: impl Into<FluentImageSource>) -> BitmapIcon {
    BitmapIcon::new(source)
}
impl BitmapIcon {
    pub fn new(source: impl Into<FluentImageSource>) -> Self {
        Self(IconSource::new(Glyph::Mask(source.into())).create_icon_element())
    }
    pub fn is_monochrome(&self) -> bool {
        matches!(self.0.source.glyph, Glyph::Mask(_))
    }
    pub fn show_as_monochrome(mut self, enabled: bool) -> Self {
        if let Glyph::Image(source) | Glyph::Mask(source) = &self.0.source.glyph {
            self.0.source.glyph = if enabled {
                Glyph::Mask(source.clone())
            } else {
                Glyph::Image(source.clone())
            };
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathIconError {
    InvalidPath(String),
    InvalidBounds,
}
impl fmt::Display for PathIconError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath(err) => write!(f, "Invalid SVG path data ({err})"),
            Self::InvalidBounds => f.write_str("A path icon requires a finite, nonempty area."),
        }
    }
}
impl std::error::Error for PathIconError {}
pub fn path_icon(data: &str) -> Result<PathIcon, PathIconError> {
    PathIcon::new(data)
}
impl PathIcon {
    /// Parse SVG path data once. Relative coordinates, smooth curves and
    /// elliptical arcs are converted to absolute Bézier segments.
    pub fn new(data: &str) -> Result<Self, PathIconError> {
        let parts = SimplifyingPathParser::from(data)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| PathIconError::InvalidPath(e.to_string()))?;
        let (mut left, mut right, mut top, mut bottom) = (
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        );
        let mut include = |x: f64, y: f64| -> Result<(), PathIconError> {
            let (x, y) = (x as f32, y as f32);
            if !x.is_finite() || !y.is_finite() {
                return Err(PathIconError::InvalidBounds);
            }
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
            Ok(())
        };
        for part in &parts {
            match *part {
                Segment::MoveTo { x, y } | Segment::LineTo { x, y } => include(x, y)?,
                Segment::CurveTo {
                    x,
                    y,
                    x1,
                    y1,
                    x2,
                    y2,
                } => {
                    include(x1, y1)?;
                    include(x2, y2)?;
                    include(x, y)?;
                }
                Segment::Quadratic { x, y, x1, y1 } => {
                    include(x1, y1)?;
                    include(x, y)?;
                }
                Segment::ClosePath => {}
            }
        }
        let rect = [left, top, right - left, bottom - top];
        if !valid_viewbox(rect) {
            return Err(PathIconError::InvalidBounds);
        }
        Ok(Self(
            IconSource::new(Glyph::Path(parts.into(), rect)).create_icon_element(),
        ))
    }
    /// Override the automatic bounds of the path and its control points.
    pub fn with_view_box(mut self, rect: [f32; 4]) -> Result<Self, PathIconError> {
        if !valid_viewbox(rect) {
            return Err(PathIconError::InvalidBounds);
        }
        if let Glyph::Path(_, b) = &mut self.0.source.glyph {
            *b = rect;
        }
        Ok(self)
    }
    pub fn view_box(&self) -> [f32; 4] {
        let Glyph::Path(_, rect) = &self.0.source.glyph else {
            unreachable!()
        };
        *rect
    }
}
fn valid_viewbox(rect: [f32; 4]) -> bool {
    rect.iter().all(|v| v.is_finite()) && rect[2] > f32::EPSILON && rect[3] > f32::EPSILON
}
fn draw_path(path: Rc<[Segment]>, [left, top, width, height]: [f32; 4], ink: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let scale = (bw / width).min(bh / height);
            let origin = bounds.origin
                + point(
                    px((bw - scale * width) * 0.5),
                    px((bh - scale * height) * 0.5),
                );
            let at = |x: f64, y: f64| {
                origin + point(px((x as f32 - left) * scale), px((y as f32 - top) * scale))
            };
            let mut builder = PathBuilder::fill();
            for segment in path.iter() {
                match *segment {
                    Segment::MoveTo { x, y } => builder.move_to(at(x, y)),
                    Segment::LineTo { x, y } => builder.line_to(at(x, y)),
                    Segment::CurveTo {
                        x,
                        y,
                        x1,
                        y1,
                        x2,
                        y2,
                    } => builder.cubic_bezier_to(at(x, y), at(x1, y1), at(x2, y2)),
                    Segment::Quadratic { x, y, x1, y1 } => builder.curve_to(at(x, y), at(x1, y1)),
                    Segment::ClosePath => builder.close(),
                }
            }
            if let Ok(path) = builder.build() {
                w.paint_path(path, ink)
            }
        },
    )
    .size_full()
    .into_any_element()
}
