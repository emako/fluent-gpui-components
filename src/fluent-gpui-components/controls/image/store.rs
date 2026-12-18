use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui::{DevicePixels, ParsedSvg, RenderImage, SharedString, SvgRenderer, SvgSize, size};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::{AnimationDecoder, Frame, ImageFormat, ImageReader, RgbaImage};
use smallvec::SmallVec;

use super::cache::Dimensions;
pub use super::cache::{FluentImageStore, ImageCacheStats};

/// Source of image data for [`super::FluentImage`] and [`crate::controls::person_picture::PersonPicture`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FluentImageSource {
    /// File on disk (JPEG, PNG, APNG, GIF, WEBP, BMP, ICO, TIFF, SVG).
    Path(Arc<Path>),
    /// In-memory encoded bytes keyed by a unique cache identifier.
    Bytes { key: SharedString, data: Arc<[u8]> },
}

impl FluentImageSource {
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self::Path(Arc::from(path.into().into_boxed_path()))
    }

    pub fn from_bytes(key: impl Into<SharedString>, data: impl Into<Arc<[u8]>>) -> Self {
        Self::Bytes {
            key: key.into(),
            data: data.into(),
        }
    }

    pub fn cache_key(&self) -> String {
        match self {
            Self::Path(p) => format!("path:{}", p.to_string_lossy()),
            Self::Bytes { key, .. } => format!("bytes:{key}"),
        }
    }

    pub(super) fn is_svg_hint(&self) -> bool {
        match self {
            Self::Path(p) => p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("svg")),
            Self::Bytes { key, data } => {
                key.to_ascii_lowercase().ends_with(".svg") || looks_like_svg(data)
            }
        }
    }
}

impl From<&Path> for FluentImageSource {
    fn from(value: &Path) -> Self {
        Self::Path(Arc::from(value))
    }
}

impl From<PathBuf> for FluentImageSource {
    fn from(value: PathBuf) -> Self {
        Self::from_path(value)
    }
}

impl From<&str> for FluentImageSource {
    fn from(value: &str) -> Self {
        Self::from_path(PathBuf::from(value))
    }
}

impl From<String> for FluentImageSource {
    fn from(value: String) -> Self {
        Self::from_path(PathBuf::from(value))
    }
}

/// Decoded image payload matching `FluxImagePixels` in `vendor/fluxent/src/render/flux_image_decode.h`.
pub enum DecodedPayload {
    Raster {
        image: Arc<RenderImage>,
        /// Per-frame delay in seconds (length == `image.frame_count()`).
        delays: Vec<f64>,
        total_duration: f64,
        /// `0` means loop forever, matching `FluxImagePixels::plays`.
        plays: u32,
    },
    Svg {
        parsed: Arc<ParsedSvg>,
        /// Cached vector rasterizations keyed by `(device_w, device_h)`.
        raster_cache: Mutex<HashMap<(u32, u32), Arc<RenderImage>>>,
    },
}

/// Lifecycle state matching `IMAGE_PENDING / IMAGE_SIZED / IMAGE_READY / IMAGE_FAILED`
/// in `vendor/fluxent/src/render/flux_image.c`.
pub enum ImageLoadState {
    Pending,
    Sized {
        natural_w: f32,
        natural_h: f32,
    },
    Ready {
        natural_w: f32,
        natural_h: f32,
        payload: Arc<DecodedPayload>,
    },
    Failed,
}

impl ImageLoadState {
    pub fn natural_size(&self) -> Option<(f32, f32)> {
        match self {
            Self::Sized {
                natural_w,
                natural_h,
            }
            | Self::Ready {
                natural_w,
                natural_h,
                ..
            } if *natural_w > 0.0 && *natural_h > 0.0 => Some((*natural_w, *natural_h)),
            _ => None,
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }
}

/// Exact port of `flux_image_frame` (`vendor/fluxent/src/render/flux_image.c:163-172`).
pub fn frame_index_at(seconds: f64, delays: &[f64], total_duration: f64) -> usize {
    if delays.len() <= 1 || total_duration <= 0.0 {
        return 0;
    }
    let mut at = seconds % total_duration;
    for (i, &d) in delays.iter().enumerate() {
        at -= d;
        if at < 0.0 {
            return i;
        }
    }
    delays.len() - 1
}

/// Rasterize or retrieve a cached vector frame for a parsed SVG at exact device pixels.
pub fn rasterize_svg_at(
    parsed: &ParsedSvg,
    cache: &Mutex<HashMap<(u32, u32), Arc<RenderImage>>>,
    device_w: u32,
    device_h: u32,
    svg_renderer: &SvgRenderer,
) -> Option<Arc<RenderImage>> {
    let key = (device_w.max(1), device_h.max(1));
    if let Ok(guard) = cache.lock() {
        if let Some(img) = guard.get(&key) {
            return Some(img.clone());
        }
    }
    let rendered = svg_renderer
        .render_parsed(
            parsed,
            SvgSize::ExactSize(size(DevicePixels(key.0 as i32), DevicePixels(key.1 as i32))),
        )
        .ok()?;
    if let Ok(mut guard) = cache.lock() {
        // The store retires individual sizes together with their atlas tiles.
        guard.insert(key, rendered.clone());
    }
    Some(rendered)
}

pub(super) fn read_source_bytes(source: &FluentImageSource) -> Option<Arc<[u8]>> {
    match source {
        FluentImageSource::Path(p) => std::fs::read(p).ok().map(Arc::from),
        FluentImageSource::Bytes { data, .. } => Some(data.clone()),
    }
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = std::str::from_utf8(&bytes[..bytes.len().min(512)]).unwrap_or("");
    head.contains("<svg")
}

/// Exact port of `svg_size` (`vendor/fluxent/src/render/flux_image_decode.c:71-89`).
fn probe_svg_size(bytes: &[u8]) -> Option<(f32, f32)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.find("<svg")?;
    let rest = &text[start..];
    let end = rest.find('>').unwrap_or(rest.len());
    let tag = &rest[..end.min(1024)];

    let mut w = svg_attr_number(tag, " width").unwrap_or(0.0);
    let mut h = svg_attr_number(tag, " height").unwrap_or(0.0);
    if w <= 0.0 || h <= 0.0 {
        if let Some((vb_w, vb_h)) = svg_viewbox_size(tag) {
            if w <= 0.0 && vb_w > 0.0 {
                w = vb_w;
            }
            if h <= 0.0 && vb_h > 0.0 {
                h = vb_h;
            }
        }
    }
    if w <= 0.0 {
        w = 300.0;
    }
    if h <= 0.0 {
        h = 150.0;
    }
    Some((w, h))
}

fn svg_attr_number(tag: &str, attr: &str) -> Option<f32> {
    let idx = tag.find(attr)?;
    let rest = tag[idx + attr.len()..]
        .trim_start_matches(|c: char| c == ' ' || c == '=' || c == '"' || c == '\'');
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(rest.len());
    if rest[end..].starts_with('%') || end == 0 {
        return None;
    }
    rest[..end].parse::<f32>().ok()
}

fn svg_viewbox_size(tag: &str) -> Option<(f32, f32)> {
    let idx = tag.find("viewBox")?;
    let rest =
        tag[idx + 7..].trim_start_matches(|c: char| c == ' ' || c == '=' || c == '"' || c == '\'');
    let end = rest.find(['"', '\'']).unwrap_or(rest.len());
    let nums: Vec<f32> = rest[..end]
        .split(|c: char| c == ' ' || c == ',' || c == '\t')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    if nums.len() >= 4 {
        Some((nums[2], nums[3]))
    } else {
        None
    }
}

pub(super) fn probe_dimensions(source: &FluentImageSource, bytes: &[u8]) -> Option<(f32, f32)> {
    if source.is_svg_hint() {
        return probe_svg_size(bytes);
    }
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w > 0 && h > 0 {
        Some((w as f32, h as f32))
    } else {
        None
    }
}

/// Parse NETSCAPE2.0 loop count from GIF bytes matching `gif_plays` (`flux_image_decode.c:268-285`).
fn parse_gif_plays(bytes: &[u8]) -> u32 {
    const SIG: &[u8] = b"\x21\xff\x0bNETSCAPE2.0\x03\x01";
    if let Some(pos) = bytes.windows(SIG.len()).position(|w| w == SIG) {
        let lo = bytes.get(pos + SIG.len()).copied();
        let hi = bytes.get(pos + SIG.len() + 1).copied();
        if let (Some(lo), Some(hi)) = (lo, hi) {
            let loops = u32::from(lo) | (u32::from(hi) << 8);
            return if loops == 0 { 0 } else { loops + 1 };
        }
    }
    1
}

/// Parse PNG `acTL` `num_plays` matching `flux_image_decode.c:444`.
fn parse_apng_plays(bytes: &[u8]) -> u32 {
    if bytes.len() < 8 {
        return 0;
    }
    let mut at = 8usize;
    while at + 12 <= bytes.len() {
        let len =
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        let kind = &bytes[at + 4..at + 8];
        if kind == b"acTL" && len >= 8 && at + 16 <= bytes.len() {
            return u32::from_be_bytes([
                bytes[at + 12],
                bytes[at + 13],
                bytes[at + 14],
                bytes[at + 15],
            ]);
        }
        if kind == b"IDAT" {
            break;
        }
        at = at.saturating_add(12 + len);
    }
    0
}

fn frame_delay_secs(frame: &Frame) -> f64 {
    let (num, den) = frame.delay().numer_denom_ms();
    let secs = if den == 0 {
        0.0
    } else {
        (num as f64) / (den as f64) / 1000.0
    };
    // Exact `flux_image_decode.c:218`: `p->delay > 0.011f ? p->delay : 0.1f`.
    if secs > 0.011 { secs } else { 0.1 }
}

fn rgba_to_bgra_frame(mut rgba: RgbaImage) -> Frame {
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Frame::new(rgba)
}

/// Decode without a display constraint for callers that need source pixels.
pub fn decode_raster_bytes(bytes: &[u8]) -> Option<(f32, f32, DecodedPayload)> {
    decode_raster_at(bytes, None)
}

fn display_frame(mut rgba: RgbaImage, target: Option<Dimensions>) -> Frame {
    if let Some((w, h)) = target {
        if w < rgba.width() || h < rgba.height() {
            // Resample premultiplied channels so transparent pixels cannot bleed
            // their hidden RGB into the visible edge.
            for pixel in rgba.pixels_mut() {
                let a = u16::from(pixel[3]);
                if a != 255 {
                    for c in &mut pixel.0[..3] {
                        *c = ((u16::from(*c) * a + 127) / 255) as u8;
                    }
                }
            }
            rgba = image::imageops::resize(&rgba, w, h, image::imageops::FilterType::Triangle);
            for pixel in rgba.pixels_mut() {
                let a = u16::from(pixel[3]);
                if a != 0 && a != 255 {
                    for c in &mut pixel.0[..3] {
                        *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
    }
    rgba_to_bgra_frame(rgba)
}

fn decode_animation(
    frames: image::Frames<'_>,
    target: Option<Dimensions>,
    plays: u32,
) -> Option<(f32, f32, DecodedPayload)> {
    let mut natural = None;
    let mut delays = Vec::new();
    let mut output = SmallVec::<[Frame; 1]>::new();
    // The decoder composites disposal/blend operations on its source canvas.
    // Release each full-size frame before requesting the next one.
    for frame in frames {
        let frame = frame.ok()?;
        natural.get_or_insert(frame.buffer().dimensions());
        delays.push(frame_delay_secs(&frame));
        output.push(display_frame(frame.into_buffer(), target));
    }
    let (w, h) = natural?;
    Some((
        w as f32,
        h as f32,
        DecodedPayload::Raster {
            image: Arc::new(RenderImage::new(output)),
            total_duration: delays.iter().sum(),
            delays,
            plays,
        },
    ))
}

pub(super) fn decode_raster_at(
    bytes: &[u8],
    target: Option<Dimensions>,
) -> Option<(f32, f32, DecodedPayload)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    match reader.format() {
        Some(ImageFormat::Gif) => {
            let decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
            return decode_animation(decoder.into_frames(), target, parse_gif_plays(bytes));
        }
        Some(ImageFormat::Png) => {
            let decoder = PngDecoder::new(Cursor::new(bytes)).ok()?;
            if decoder.is_apng().ok()? {
                return decode_animation(
                    decoder.apng().ok()?.into_frames(),
                    target,
                    parse_apng_plays(bytes),
                );
            }
        }
        _ => {}
    }
    let rgba = reader.decode().ok()?.into_rgba8();
    let (w, h) = rgba.dimensions();
    let frame = display_frame(rgba, target);
    Some((
        w as f32,
        h as f32,
        DecodedPayload::Raster {
            image: Arc::new(RenderImage::new(SmallVec::from_elem(frame, 1))),
            delays: vec![0.0],
            total_duration: 0.0,
            plays: 0,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_probe_extracts_dimensions() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96"></svg>"#;
        assert_eq!(probe_svg_size(svg), Some((96.0, 96.0)));

        let vb_only = br#"<svg viewBox="0 0 120 60"></svg>"#;
        assert_eq!(probe_svg_size(vb_only), Some((120.0, 60.0)));
    }

    #[test]
    fn frame_index_cycles_by_delay() {
        let delays = [0.05, 0.05, 0.10];
        let total = 0.20;
        assert_eq!(frame_index_at(0.0, &delays, total), 0);
        assert_eq!(frame_index_at(0.04, &delays, total), 0);
        assert_eq!(frame_index_at(0.06, &delays, total), 1);
        assert_eq!(frame_index_at(0.11, &delays, total), 2);
        assert_eq!(frame_index_at(0.21, &delays, total), 0);
    }

    #[test]
    fn resized_frames_preserve_color_at_transparent_edges() {
        let mut rgba = RgbaImage::new(2, 1);
        rgba.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        rgba.put_pixel(1, 0, image::Rgba([0, 0, 255, 0]));
        let frame = display_frame(rgba, Some((1, 1)));
        let pixel = frame.buffer().get_pixel(0, 0);
        assert_eq!(&pixel.0[..3], &[0, 0, 255]);
        assert!(pixel[3].abs_diff(128) <= 1);
    }

    #[test]
    fn downsampling_keeps_natural_size_and_animation_timing() {
        use image::codecs::gif::{GifEncoder, Repeat};

        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut bytes);
            encoder.set_repeat(Repeat::Infinite).unwrap();
            for ms in [50, 100] {
                let data = RgbaImage::from_pixel(64, 32, image::Rgba([32, 64, 128, 255]));
                encoder
                    .encode_frame(Frame::from_parts(
                        data,
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(ms, 1),
                    ))
                    .unwrap();
            }
        }
        let (w, h, payload) = decode_raster_at(&bytes, Some((16, 8))).unwrap();
        assert_eq!((w, h), (64., 32.));
        let DecodedPayload::Raster {
            image,
            delays,
            plays,
            ..
        } = payload
        else {
            panic!()
        };
        assert_eq!(delays, [0.05, 0.10]);
        assert_eq!(plays, 0);
        assert_eq!(image.frame_count(), 2);
        for i in 0..2 {
            assert_eq!(image.as_bytes(i).unwrap().len(), 16 * 8 * 4);
        }
    }
}
