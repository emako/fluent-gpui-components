use super::home_settings::page_header;
use crate::{
    gallery_assets::{BOUNCE_APNG, SPINNER_GIF},
    state::GalleryApp,
};
use fluent_gpui_components::{
    MediaPlaybackSource, MediaPlayerHandle, MediaTransportButton, TypeStyle, anchor_bounds_tracker,
    anim_key, fluent_text, media_player_element, media_transport_controls,
};
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px, rgb};

fn track(
    name: &'static str,
    format: &'static str,
    raw: &[u8],
    frames: usize,
) -> MediaPlaybackSource {
    let clip = MediaPlaybackSource::from_animated_image(name, raw).expect("bundled animated image");
    // Slow the bundled animation down to one frame per second so a seek
    // lands on an individually inspectable frame.
    MediaPlaybackSource::new(name, frames as f64, move |s| {
        let number = ((s.progress() * frames as f64) as usize + 1).min(frames);
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x12233c))
            .gap(px(32.))
            .child(
                div()
                    .size(px(136.))
                    .flex_shrink_0()
                    .rounded(px(18.))
                    .bg(rgb(0xe8f0f8))
                    .p(px(16.))
                    .child(
                        div()
                            .size_full()
                            .relative()
                            .child(clip.frame(s))
                            .child(anchor_bounds_tracker(anim_key(&"media-raster".into()))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        fluent_text(format)
                            .color(rgb(0x8ed9fc).into())
                            .style(TypeStyle::BodyStrong),
                    )
                    .child(
                        fluent_text(name)
                            .color(rgb(0xffffff).into())
                            .style(TypeStyle::Title),
                    )
                    .child(
                        fluent_text(format!("Frame {number} of {frames}"))
                            .color(rgb(0xc1d6eb).into()),
                    ),
            )
    })
}
pub fn sample() -> MediaPlayerHandle {
    let player = MediaPlayerHandle::default();
    player
        .set_playlist([
            track("Bounce", "APNG", BOUNCE_APNG, 16),
            track("Spinner", "GIF", SPINNER_GIF, 12),
        ])
        .expect("two distinct media tracks");
    player
}
pub fn render(app: &GalleryApp) -> AnyElement {
    use MediaTransportButton::*;
    let session = app.media.clone();
    let controls = media_transport_controls("playback", session.clone())
        .buttons([
            PlayPause,
            Stop,
            PreviousTrack,
            NextTrack,
            SkipBackward,
            SkipForward,
            PlaybackRate,
            Repeat,
            Zoom,
            FullWindow,
        ])
        .show_and_hide_automatically(false);
    let player = media_player_element("clip")
        .set_media_player(session)
        .natural_size(650., 284.)
        .height(382.)
        .transport_controls(controls);
    div().w_full().flex().flex_col().gap(px(16.))
        .child(page_header("MediaPlayerElement","Inspect two bundled animations at one frame per second. Seek, change speed, or switch tracks."))
        .child(div().w_full().relative().h(px(382.)).child(player)
            .child(anchor_bounds_tracker(anim_key(&"media-display".into()))))
        .child(fluent_text("MediaTransportControls   ·   Space to play or pause with the player focused. Esc exits full window.").secondary())
        .into_any_element()
}
