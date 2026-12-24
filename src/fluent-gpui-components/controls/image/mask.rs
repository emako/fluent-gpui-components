//! A reusable GPUI mask. The source provides coverage, while tint provides
//! the solid paint. Drawing the same mask twice does not transfer focus,
//! duplicate a control's event handlers, or alter its cached source image.
use super::{FluentImage, FluentImageSource};
use gpui::{AnyElement, App, Hsla, IntoElement, RenderImage, Window};
use std::{
    io::{self, Cursor, Read},
    rc::Rc,
    sync::Arc,
};

#[derive(Clone)]
pub struct AlphaMask(pub(crate) Rc<dyn Fn(Hsla) -> AnyElement>);
impl AlphaMask {
    pub fn tint(&self, ink: Hsla) -> AnyElement {
        (self.0)(ink)
    }
}

/// The original encoded image for an application-owned casting backend.
/// Decoded, stretched and tinted display buffers are never sent to the
/// receiver. Opening a path may block and belongs on the host's I/O task.
#[derive(Clone, Debug)]
pub struct ImageCastingSource(FluentImageSource);
impl ImageCastingSource {
    pub fn source(&self) -> &FluentImageSource {
        &self.0
    }
    pub fn open(&self) -> io::Result<Box<dyn Read + Send>> {
        match &self.0 {
            FluentImageSource::Bytes { data, .. } => Ok(Box::new(Cursor::new(data.clone()))),
            FluentImageSource::Path(p) => Ok(Box::new(std::fs::File::open(p)?)),
        }
    }
    pub fn mime_type(&self) -> Option<&'static str> {
        if self.0.is_svg_hint() {
            return Some("image/svg+xml");
        }
        let format = match &self.0 {
            FluentImageSource::Bytes { data, .. } => image::guess_format(data).ok()?,
            FluentImageSource::Path(p) => image::ImageFormat::from_path(p).ok()?,
        };
        Some(format.to_mime_type())
    }
}
impl FluentImage {
    pub fn get_as_casting_source(&self) -> Option<ImageCastingSource> {
        self.source.clone().map(ImageCastingSource)
    }
    pub fn get_alpha_mask(&self) -> AlphaMask {
        let mut source = self.clone();
        source.on_opened = None;
        source.on_failed = None;
        source.failure = None;
        AlphaMask(Rc::new(move |color| {
            let mut image = source.clone();
            image.mask = Some(color);
            image.into_any_element()
        }))
    }
}
fn tint(frame: &RenderImage, i: usize, ink: Hsla) -> Option<Arc<RenderImage>> {
    let size = frame.size(i);
    let src = frame.as_bytes(i)?;
    let color = ink.to_rgb();
    let quantize = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    // GPUI stores display frames as BGRA. The cache owns the original bytes.
    let bgr = [quantize(color.b), quantize(color.g), quantize(color.r)];
    let mut pixels = Vec::with_capacity(src.len());
    for px in src.chunks_exact(4) {
        pixels.extend_from_slice(&bgr);
        pixels.push((f32::from(px[3]) * color.a.clamp(0., 1.)).round() as u8);
    }
    let frame = image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels)?;
    Some(Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(
        image::Frame::new(frame),
        1,
    ))))
}
/// Cache only the active frame and release its GPUI atlas tile on removal
/// or a change of color, frame, source or decode size.
pub(super) fn painted_image(
    image: &Arc<RenderImage>,
    i: usize,
    mask: Option<Hsla>,
    w: &mut Window,
    cx: &mut App,
) -> Option<(Arc<RenderImage>, usize)> {
    let Some(ink) = mask else {
        return Some((image.clone(), i));
    };
    let key = gpui::ElementId::Name(
        format!("mask-{}-{i}-{}", image.id.0, u32::from(ink.to_rgb())).into(),
    );
    let cache = w.use_keyed_state(key, cx, |_, cx| {
        cx.on_release(|image: &mut Option<Arc<RenderImage>>, cx| {
            if let Some(image) = image.take() {
                cx.drop_image(image, None);
            }
        })
        .detach();
        tint(image, i, ink)
    });
    Some((cache.read(cx).as_ref()?.clone(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tint_preserves_source_coverage_and_never_mutates_input() {
        let bytes = vec![50, 60, 70, 0, 30, 40, 50, 128, 10, 20, 30, 255];
        let pixels = image::RgbaImage::from_raw(3, 1, bytes.clone()).unwrap();
        let source = RenderImage::new(smallvec::SmallVec::from_elem(image::Frame::new(pixels), 1));
        let out = tint(&source, 0, gpui::red().opacity(0.5)).unwrap();
        assert_eq!(source.as_bytes(0).unwrap(), &bytes);
        assert_eq!(
            out.as_bytes(0).unwrap(),
            &[0, 0, 255, 0, 0, 0, 255, 64, 0, 0, 255, 128]
        );
        assert!(tint(&source, 1, gpui::black()).is_none());
    }
}
