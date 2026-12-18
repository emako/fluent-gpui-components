//! WinUI Gallery CopyButton.xaml, CopyToClipboardSuccessAnimation (4b8855ba).
use std::cell::Cell;
use std::time::Duration;

use crate::icon::font_icon;
use crate::motion::{FluentAnimator, cubic_bezier, lerpf};
use gpui::{
    AnyElement, App, Div, Element, Hsla, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};

#[derive(Debug, PartialEq)]
struct Frame {
    glyph: &'static str,
    scale: f32,
    opacity: f32,
}

const HOLD_START: f32 = 333.0;
const HOLD_END: f32 = 1167.0;
const END: f32 = 1433.0;

fn sample(ms: f32, animate: bool) -> Frame {
    // The original tracks never show both glyphs at once. Keep the slot
    // fixed and switch at zero opacity, skipping the invisible scale reset.
    let (glyph, scale, opacity) = if ms >= END {
        ("Copy", 1.0, 1.0)
    } else if !animate {
        ("CheckMark", 1.0, 1.0)
    } else if ms < 133.0 {
        let t = ms / 133.0;
        (
            "Copy",
            lerpf(1.0, 0.273, cubic_bezier(t, 0.13, 0.0, 0.0, 1.0)),
            1.0 - cubic_bezier(t, 0.33, 0.0, 0.67, 1.0),
        )
    } else if ms < 267.0 {
        let t = (ms - 133.0) / 134.0;
        (
            "CheckMark",
            lerpf(0.385, 1.146, cubic_bezier(t, 0.39, 0.0, 0.63, 1.0)),
            cubic_bezier(t, 0.33, 0.0, 0.67, 1.0),
        )
    } else if ms < HOLD_START {
        (
            "CheckMark",
            lerpf(
                1.146,
                1.0,
                cubic_bezier((ms - 267.0) / 66.0, 0.55, 0.0, 0.02, 1.0),
            ),
            1.0,
        )
    } else if ms < HOLD_END {
        ("CheckMark", 1.0, 1.0)
    } else if ms < 1300.0 {
        (
            "CheckMark",
            1.0,
            1.0 - cubic_bezier((ms - HOLD_END) / 133.0, 1.0, 0.0, 0.98, 1.0),
        )
    } else {
        (
            "Copy",
            1.0,
            cubic_bezier((ms - 1300.0) / 133.0, 1.0, 0.0, 1.0, 1.0),
        )
    };
    Frame {
        glyph,
        scale,
        opacity,
    }
}

pub(in crate::controls) fn action_icon(
    button: Stateful<Div>,
    icon: SharedString,
    size: f32,
    color: Hsla,
    enabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, AnyElement) {
    if !enabled || !matches!(icon.as_ref(), "Copy" | "copy") {
        return (
            button,
            font_icon(icon).size(size).color(color).into_any_element(),
        );
    }
    let id = Element::id(&button).expect("stateful copy button");
    let start = window.use_keyed_state(id, cx, |_, _| Cell::new(None::<f64>));
    let anim = FluentAnimator::global(cx);
    let ms = start
        .read(cx)
        .get()
        .map_or(END, |time| ((anim.now() - time) * 1000.0) as f32);
    let animate = anim.animations_enabled();
    let frame = sample(ms, animate);
    if animate && (ms < HOLD_START || (HOLD_END..END).contains(&ms)) {
        FluentAnimator::schedule_frame(window, cx);
    }
    let button = button.on_click(move |_, w, cx| {
        start.read(cx).set(Some(FluentAnimator::global(cx).now()));
        w.refresh();
        // Sleep through the hold. Timers only wake the window, so a previous
        // click can never reset a newer storyboard.
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(HOLD_END as u64));
        w.spawn(cx, async move |cx| {
            timer.await;
            let _ = cx.update(|w, _| w.refresh());
            cx.background_executor()
                .timer(Duration::from_millis((END - HOLD_END) as u64))
                .await;
            let _ = cx.update(|w, _| w.refresh());
        })
        .detach();
    });
    let glyph = div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .opacity(frame.opacity)
        .child(font_icon(frame.glyph).size(size * frame.scale).color(color));
    (button, glyph.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storyboard_boundaries() {
        assert_eq!(sample(0.0, true), sample(END, true));
        assert_eq!(
            sample(133.0, true),
            Frame {
                glyph: "CheckMark",
                scale: 0.385,
                opacity: 0.0
            }
        );
        assert_eq!(
            sample(267.0, true),
            Frame {
                glyph: "CheckMark",
                scale: 1.146,
                opacity: 1.0
            }
        );
        assert_eq!(sample(333.0, true), sample(1167.0, true));
        assert_eq!(
            sample(1300.0, true),
            Frame {
                glyph: "Copy",
                scale: 1.0,
                opacity: 0.0
            }
        );
        for ms in 0..1433 {
            let frame = sample(ms as f32, true);
            assert!((0.0..=1.0).contains(&frame.opacity));
            assert!((0.2729..=1.1461).contains(&frame.scale));
            assert_eq!(sample(ms as f32, false), sample(500.0, true));
        }
        assert_eq!(sample(END, false), sample(0.0, true));
    }
}
