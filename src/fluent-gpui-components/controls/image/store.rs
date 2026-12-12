use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui::{
    App, DevicePixels, Global, ParsedSvg, RenderImage, SharedString, SvgRenderer, SvgSize, Window,
    size,
};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::{AnimationDecoder, Frame, ImageFormat, ImageReader, RgbaImage};
use smallvec::SmallVec;

use crate::motion::FluentAnimator;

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

    fn is_svg_hint(&self) -> bool {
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

struct ImageEntry {
    state: ImageLoadState,
}

/// Global off-UI-thread image decoder & animation frame store ported from
/// `vendor/fluxent/src/render/flux_image.c` and `flux_image_decode.c`.
pub struct FluentImageStore {
    entries: HashMap<String, ImageEntry>,
    /// Playback start timestamps keyed by `(instance_key)` matching `FluxImageData::start`.
    playback_starts: HashMap<u64, f64>,
    /// Reported open/fail callback flags keyed by `instance_key`.
    reported: HashMap<u64, u8>,
}

impl Global for FluentImageStore {}

impl Default for FluentImageStore {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            playback_starts: HashMap::new(),
            reported: HashMap::new(),
        }
    }
}

impl FluentImageStore {
    pub fn init(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn global_mut(cx: &mut App) -> &mut Self {
        cx.global_mut::<Self>()
    }

    /// Ensure an image source has started background decoding and return its current state.
    pub fn ensure_and_get(
        source: &FluentImageSource,
        window: &Window,
        cx: &mut App,
    ) -> Option<(Option<(f32, f32)>, Option<Arc<DecodedPayload>>, bool)> {
        Self::init(cx);
        let key = source.cache_key();
        let needs_spawn = !Self::global(cx).entries.contains_key(&key);
        if needs_spawn {
            Self::global_mut(cx).entries.insert(
                key.clone(),
                ImageEntry {
                    state: ImageLoadState::Pending,
                },
            );
            let src = source.clone();
            let svg_renderer = cx.svg_renderer();
            let bg = cx.background_executor().clone();
            let key_for_bg = key.clone();

            // Off-UI-thread two-phase load: probe header size -> wake UI -> full decode -> wake UI.
            window
                .spawn(cx, async move |cx| {
                    let probe_src = src.clone();
                    let probed = bg
                        .spawn(async move {
                            let bytes = read_source_bytes(&probe_src)?;
                            let dims = probe_dimensions(&probe_src, &bytes);
                            Some((bytes, dims))
                        })
                        .await;

                    let Some((bytes, dims)) = probed else {
                        let _ = cx.update(|window, cx| {
                            if let Some(entry) = Self::global_mut(cx).entries.get_mut(&key_for_bg) {
                                entry.state = ImageLoadState::Failed;
                            }
                            window.refresh();
                        });
                        return;
                    };

                    if let Some((w, h)) = dims {
                        let _ = cx.update(|window, cx| {
                            if let Some(entry) = Self::global_mut(cx).entries.get_mut(&key_for_bg) {
                                if matches!(entry.state, ImageLoadState::Pending) {
                                    entry.state = ImageLoadState::Sized {
                                        natural_w: w,
                                        natural_h: h,
                                    };
                                }
                            }
                            window.refresh();
                        });
                    }

                    let decode_src = src.clone();
                    let decoded = bg
                        .spawn(async move { decode_bytes(&decode_src, &bytes, &svg_renderer) })
                        .await;

                    let _ = cx.update(|window, cx| {
                        if let Some(entry) = Self::global_mut(cx).entries.get_mut(&key_for_bg) {
                            match decoded {
                                Some((nw, nh, payload)) => {
                                    entry.state = ImageLoadState::Ready {
                                        natural_w: nw,
                                        natural_h: nh,
                                        payload: Arc::new(payload),
                                    };
                                }
                                None => {
                                    entry.state = ImageLoadState::Failed;
                                }
                            }
                        }
                        window.refresh();
                    });
                })
                .detach();
        }

        let entry = Self::global(cx).entries.get(&key)?;
        let nat = entry.state.natural_size();
        let payload = match &entry.state {
            ImageLoadState::Ready { payload, .. } => Some(payload.clone()),
            _ => None,
        };
        let failed = entry.state.is_failed();
        Some((nat, payload, failed))
    }

    /// Resolve current frame index and playing status for an animated image instance,
    /// matching `flux_image_frame` & `flux_image_playing` in `vendor/fluxent/src/render/flux_image.c`.
    pub fn step_playback(
        instance_key: u64,
        payload: &DecodedPayload,
        window: &Window,
        cx: &mut App,
    ) -> usize {
        let DecodedPayload::Raster {
            image,
            delays,
            total_duration,
            plays,
        } = payload
        else {
            return 0;
        };
        let nframe = image.frame_count();
        if nframe <= 1 || *total_duration <= 0.0 {
            return 0;
        }
        let now = FluentAnimator::global(cx).now();
        let start = *Self::global_mut(cx)
            .playback_starts
            .entry(instance_key)
            .or_insert(now);
        let elapsed = (now - start).max(0.0);
        let playing = *plays == 0 || elapsed < *total_duration * (*plays as f64);
        if !playing {
            return nframe - 1;
        }
        let frame_idx = frame_index_at(elapsed, delays, *total_duration);
        FluentAnimator::schedule_frame(window, cx);
        frame_idx
    }

    /// Track one-shot `on_opened` / `on_failed` reporting per element instance.
    pub fn take_report_event(
        instance_key: u64,
        ready: bool,
        failed: bool,
        cx: &mut App,
    ) -> Option<bool> {
        if !ready && !failed {
            return None;
        }
        let store = Self::global_mut(cx);
        if store.reported.contains_key(&instance_key) {
            return None;
        }
        store
            .reported
            .insert(instance_key, if failed { 2 } else { 1 });
        Some(!failed)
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
        // Keep cache bounded per SVG.
        if guard.len() > 16 {
            guard.clear();
        }
        guard.insert(key, rendered.clone());
    }
    Some(rendered)
}

fn read_source_bytes(source: &FluentImageSource) -> Option<Arc<[u8]>> {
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

fn probe_dimensions(source: &FluentImageSource, bytes: &[u8]) -> Option<(f32, f32)> {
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

/// Decode any raster image (static PNG/JPG/WEBP/BMP/ICO/TIFF, animated GIF, or animated APNG)
/// into `(natural_w, natural_h, DecodedPayload)`.
pub fn decode_raster_bytes(bytes: &[u8]) -> Option<(f32, f32, DecodedPayload)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format();

    if format == Some(ImageFormat::Gif) {
        let decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
        let raw_frames = decoder.into_frames().collect_frames().ok()?;
        if raw_frames.is_empty() {
            return None;
        }
        let (w, h) = raw_frames[0].buffer().dimensions();
        let mut delays = Vec::with_capacity(raw_frames.len());
        let mut gpui_frames: SmallVec<[Frame; 1]> = SmallVec::with_capacity(raw_frames.len());
        let mut total = 0.0;
        for f in raw_frames {
            let d = frame_delay_secs(&f);
            total += d;
            delays.push(d);
            gpui_frames.push(rgba_to_bgra_frame(f.into_buffer()));
        }
        let plays = parse_gif_plays(bytes);
        return Some((
            w as f32,
            h as f32,
            DecodedPayload::Raster {
                image: Arc::new(RenderImage::new(gpui_frames)),
                delays,
                total_duration: total,
                plays,
            },
        ));
    }

    if format == Some(ImageFormat::Png) {
        let decoder = PngDecoder::new(Cursor::new(bytes)).ok()?;
        if decoder.is_apng().unwrap_or(false) {
            let apng = decoder.apng().ok()?;
            let raw_frames = apng.into_frames().collect_frames().ok()?;
            if !raw_frames.is_empty() {
                let (w, h) = raw_frames[0].buffer().dimensions();
                let mut delays = Vec::with_capacity(raw_frames.len());
                let mut gpui_frames: SmallVec<[Frame; 1]> =
                    SmallVec::with_capacity(raw_frames.len());
                let mut total = 0.0;
                for f in raw_frames {
                    let d = frame_delay_secs(&f);
                    total += d;
                    delays.push(d);
                    gpui_frames.push(rgba_to_bgra_frame(f.into_buffer()));
                }
                let plays = parse_apng_plays(bytes);
                return Some((
                    w as f32,
                    h as f32,
                    DecodedPayload::Raster {
                        image: Arc::new(RenderImage::new(gpui_frames)),
                        delays,
                        total_duration: total,
                        plays,
                    },
                ));
            }
        }
    }

    let dyn_img = reader.decode().ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let frame = rgba_to_bgra_frame(rgba);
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

fn decode_bytes(
    source: &FluentImageSource,
    bytes: &[u8],
    svg_renderer: &SvgRenderer,
) -> Option<(f32, f32, DecodedPayload)> {
    if source.is_svg_hint() {
        let (nw, nh) = probe_svg_size(bytes)?;
        let parsed = svg_renderer.parse_svg(bytes).ok()?;
        return Some((
            nw,
            nh,
            DecodedPayload::Svg {
                parsed: Arc::new(parsed),
                raster_cache: Mutex::new(HashMap::new()),
            },
        ));
    }

    decode_raster_bytes(bytes)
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
}
