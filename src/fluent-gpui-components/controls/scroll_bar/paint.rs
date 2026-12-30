use super::{
    BAR_SIZE, ScrollBarIndicatorMode, ScrollEventKind, State,
    geometry::{Parts, Rail},
};
use crate::{motion::scroll_bar::BarVisual, theme::FluentThemeColors};
use gpui::{Bounds, Hsla, PathBuilder, Pixels, Window, fill, point, px};

pub(super) const PRESS_DELAY: f64 = 0.016;
const PRESSED_SCALE: f32 = 0.875;
const CORNER: f32 = 3.;

pub(super) struct Chrome<'a> {
    pub colors: &'a FluentThemeColors,
    pub mode: ScrollBarIndicatorMode,
    pub enabled: bool,
    pub opacity: f32,
    pub visual: BarVisual,
}

impl Chrome<'_> {
    pub fn paint(&self, rail: Rail, parts: Parts, state: &State, now: f64, window: &mut Window) {
        if self.opacity <= 0. {
            return;
        }
        let touch = self.mode == ScrollBarIndicatorMode::Touch;
        let ink = if self.enabled {
            self.colors.ctrl_strong_fill_default
        } else {
            self.colors.ctrl_strong_fill_disabled
        };
        let alpha = self.opacity * if self.enabled { 1. } else { 0.5 };
        let track_alpha = self.visual.track * alpha;
        if !touch && track_alpha > 0. {
            // GPUI has no in-app backdrop sampler. Use the native
            // AcrylicInAppFillColorDefaultBrush fallback (#2C2C2C/#F9F9F9).
            let background = self.colors.flyout_background.opacity(track_alpha);
            window.paint_quad(fill(rail.bounds, background).corner_radii(px(CORNER * 2.)));
            for kind in [
                ScrollEventKind::SmallDecrement,
                ScrollEventKind::SmallIncrement,
            ] {
                let hovered = self.enabled && state.hover == Some(kind);
                let pressed = hovered
                    && state.press.is_some_and(|press| {
                        press.kind == kind && now - press.started >= PRESS_DELAY
                    });
                let color = if hovered {
                    self.colors.text_secondary
                } else {
                    ink
                };
                arrow(
                    rail,
                    kind == ScrollEventKind::SmallIncrement,
                    pressed,
                    color.opacity(track_alpha),
                    window,
                );
            }
        }
        if parts.visible {
            let bounds = rail.thumb(parts, touch, self.visual.width);
            let foreground = ink.opacity(alpha);
            if touch {
                window.paint_quad(fill(bounds, foreground));
            } else {
                thumb(bounds, rail.horizontal, foreground, window);
            }
        }
    }
}

// A narrow WinUI Rectangle clips its two corner radii independently.
// Keep the full 3 DIP radius along the rail even at 2 DIP thickness.
fn thumb(bounds: Bounds<Pixels>, horizontal: bool, color: Hsla, window: &mut Window) {
    let scale = window.scale_factor();
    let (mut left, mut top) = (f32::from(bounds.left()), f32::from(bounds.top()));
    let (mut right, mut bottom) = (f32::from(bounds.right()), f32::from(bounds.bottom()));
    if horizontal {
        std::mem::swap(&mut left, &mut top);
        std::mem::swap(&mut right, &mut bottom);
    }
    let pt = |x, y| {
        if horizontal {
            point(px(y), px(x))
        } else {
            point(px(x), px(y))
        }
    };
    let start = ((top + CORNER) * scale).round() / scale;
    let end = ((bottom - CORNER) * scale).round() / scale;
    // Quads snap to device pixels. Preserve the coverage of the two
    // fractional edge pixels while the thumb translates.
    let strip = |a: f32, b: f32, coverage: f32, window: &mut Window| {
        if a < b && coverage > 0. {
            let rect = Bounds::from_corners(pt(a / scale, start), pt(b / scale, end));
            window.paint_quad(fill(rect, color.opacity(coverage)));
        }
    };
    let (lo, hi) = (left * scale, right * scale);
    strip(lo.floor(), lo.ceil(), lo.ceil() - lo, window);
    strip(lo.ceil(), hi.floor(), 1., window);
    strip(hi.floor(), hi.ceil(), hi - hi.floor(), window);

    const K: f32 = 0.552_284_8;
    let mid = (left + right) * 0.5;
    let dx = (right - left) * 0.5 * K;
    let mut path = PathBuilder::fill();
    for (base, tip) in [(start, top), (end, bottom)] {
        let dy = (tip - base) * K;
        path.move_to(pt(left, base));
        path.cubic_bezier_to(pt(mid, tip), pt(left, base + dy), pt(mid - dx, tip));
        path.cubic_bezier_to(pt(right, base), pt(mid + dx, tip), pt(right, base + dy));
        path.close();
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

// The 8 DIP solid caret sits in the remaining 8 DIP after the button's
// 4 DIP outer padding. Rotate one rounded outline for all directions.
fn arrow(rail: Rail, increment: bool, pressed: bool, color: Hsla, window: &mut Window) {
    let size = if pressed { PRESSED_SCALE } else { 1. };
    let along = if increment { rail.length() - 8. } else { 8. };
    let dir = if increment { -size } else { size };
    let pt = |x, y| rail.at(along + y * dir, BAR_SIZE * 0.5 + x * size);
    let mut path = PathBuilder::fill();
    path.move_to(pt(-3.38, 3.));
    path.line_to(pt(3.38, 3.));
    path.cubic_bezier_to(pt(3.85, 1.65), pt(4.03, 3.), pt(4.24, 2.26));
    path.line_to(pt(1.35, -2.4));
    path.cubic_bezier_to(pt(-1.35, -2.4), pt(0.72, -3.25), pt(-0.72, -3.25));
    path.line_to(pt(-3.85, 1.65));
    path.cubic_bezier_to(pt(-3.38, 3.), pt(-4.24, 2.26), pt(-4.03, 3.));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
