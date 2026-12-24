use std::path::PathBuf;

use fluent_gpui_components::FluentImageSource;

const LOGO_SVG: &[u8] = include_bytes!("assets/logo.svg");
pub(crate) const SPINNER_GIF: &[u8] = include_bytes!("assets/spinner.gif");
pub(crate) const BOUNCE_APNG: &[u8] = include_bytes!("assets/bounce.png");
const FRAME_PNG: &[u8] = include_bytes!("assets/frame.png");

pub fn logo_svg() -> FluentImageSource {
    FluentImageSource::from_bytes("gallery:logo.svg", LOGO_SVG)
}

pub fn spinner_gif() -> FluentImageSource {
    FluentImageSource::from_bytes("gallery:spinner.gif", SPINNER_GIF)
}

pub fn bounce_apng() -> FluentImageSource {
    FluentImageSource::from_bytes("gallery:bounce.png", BOUNCE_APNG)
}

pub fn frame_png() -> FluentImageSource {
    FluentImageSource::from_bytes("gallery:frame.png", FRAME_PNG)
}

/// Ported 1:1 from `vendor/fluxent/examples/gallery_shared/gallery_assets.c::gallery_wallpaper`.
pub fn wallpaper() -> FluentImageSource {
    let win_dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let path = win_dir
        .join("Web")
        .join("Wallpaper")
        .join("Windows")
        .join("img0.jpg");
    if path.exists() {
        FluentImageSource::from_path(path)
    } else {
        frame_png()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluent_gpui_components::controls::image::store::{DecodedPayload, decode_raster_bytes};

    #[test]
    fn bundled_gif_apng_and_png_decode_completely() {
        // Animated GIF: 48x48, 12 frames, infinite loop (plays == 0), 80ms/frame
        let (gw, gh, gpay) = decode_raster_bytes(SPINNER_GIF).expect("spinner.gif decode");
        assert_eq!((gw, gh), (48.0, 48.0));
        match gpay {
            DecodedPayload::Raster {
                image,
                delays,
                total_duration,
                plays,
            } => {
                assert_eq!(image.frame_count(), 12);
                assert_eq!(delays.len(), 12);
                assert_eq!(plays, 0);
                assert!((total_duration - 0.96).abs() < 0.05);
            }
            _ => panic!("expected raster"),
        }

        // Animated APNG: 64x64, 16 frames, infinite loop (plays == 0), 50ms/frame
        let (aw, ah, apay) = decode_raster_bytes(BOUNCE_APNG).expect("bounce.png APNG decode");
        assert_eq!((aw, ah), (64.0, 64.0));
        match apay {
            DecodedPayload::Raster {
                image,
                delays,
                total_duration,
                plays,
            } => {
                assert_eq!(image.frame_count(), 16);
                assert_eq!(delays.len(), 16);
                assert_eq!(plays, 0);
                assert!((total_duration - 0.80).abs() < 0.05);
            }
            _ => panic!("expected raster"),
        }

        // NineGrid frame PNG: 48x48, 1 frame
        let (fw, fh, fpay) = decode_raster_bytes(FRAME_PNG).expect("frame.png decode");
        assert_eq!((fw, fh), (48.0, 48.0));
        match fpay {
            DecodedPayload::Raster { image, .. } => assert_eq!(image.frame_count(), 1),
            _ => panic!("expected raster"),
        }
    }
}
