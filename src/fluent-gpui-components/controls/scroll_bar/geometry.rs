use super::{BAR_SIZE, ScrollEventKind};
use gpui::{Bounds, Pixels, Point, point, px};

const MARGIN: f32 = 1.;
const MIN_THUMB: f32 = 30.;
const TOUCH_MIN: f32 = 32.;
const THUMB_STROKE: f32 = 6.;
const THUMB_SLIM: f32 = 8.;
const THUMB_OFFSET: f32 = 2.;

#[derive(Clone, Copy, Debug)]
pub(super) struct Range {
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub viewport: f64,
}

impl Range {
    pub fn span(self) -> f64 {
        self.max - self.min
    }
}

/// Lay out in along/across coordinates so painting, dragging and repeat
/// buttons all use the same endpoints, including at fractional display scales.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rail {
    pub bounds: Bounds<Pixels>,
    pub horizontal: bool,
}

impl Rail {
    pub fn new(bounds: Bounds<Pixels>, horizontal: bool, overlay: bool, corner: bool) -> Self {
        if !overlay {
            return Self { bounds, horizontal };
        }
        // ScrollViewerScrollBarMargin and the other axis' Auto grid cell.
        let end = MARGIN + if corner { BAR_SIZE + 2. * MARGIN } else { 0. };
        let (left, top, right, bottom) = if horizontal {
            (
                bounds.left() + px(MARGIN),
                bounds.bottom() - px(BAR_SIZE + MARGIN),
                bounds.right() - px(end),
                bounds.bottom() - px(MARGIN),
            )
        } else {
            (
                bounds.right() - px(BAR_SIZE + MARGIN),
                bounds.top() + px(MARGIN),
                bounds.right() - px(MARGIN),
                bounds.bottom() - px(end),
            )
        };
        Self {
            bounds: Bounds::from_corners(point(left, top), point(right.max(left), bottom.max(top))),
            horizontal,
        }
    }

    pub fn length(self) -> f32 {
        if self.horizontal {
            self.bounds.size.width
        } else {
            self.bounds.size.height
        }
        .into()
    }

    /// XAML rounds the origin and the arranged size separately, before
    /// applying the thumb's fractional translation. At 150% the 1 DIP
    /// starting margin is 2 physical pixels and the final margin is 1.
    pub fn layout_round(mut self, scale: f32) -> Self {
        self.bounds = self
            .bounds
            .map(|v| px((f32::from(v) * scale).round() / scale));
        self
    }

    pub fn local(self, position: Point<Pixels>) -> f32 {
        let delta = position - self.bounds.origin;
        if self.horizontal { delta.x } else { delta.y }.into()
    }

    pub fn at(self, along: f32, across: f32) -> Point<Pixels> {
        self.bounds.origin
            + if self.horizontal {
                point(px(along), px(across))
            } else {
                point(px(across), px(along))
            }
    }

    pub fn parts(self, range: Range, touch: bool, scale: f32) -> Parts {
        let snap = |v: f32| (v * scale).round() / scale;
        let length = self.length();
        let button = if touch { 0. } else { BAR_SIZE };
        let track = (length - 2. * button).max(0.);
        let min = snap(if touch { TOUCH_MIN } else { MIN_THUMB });
        let span = range.span();
        let size =
            snap((track as f64 * range.viewport / (range.viewport + span).max(1.)) as f32).max(min);
        let travel = (track - size).max(0.);
        let progress = if span > 0. {
            ((range.value - range.min) / span).clamp(0., 1.)
        } else {
            0.
        };
        Parts {
            button,
            length,
            scale,
            thumb_start: button + snap((travel as f64 * progress) as f32),
            thumb_len: size,
            travel,
            visible: span > 0. && track > min && size <= track,
        }
    }

    pub fn thumb(self, parts: Parts, touch: bool, expansion: f32) -> Bounds<Pixels> {
        // WinUI uses a transparent 6 DIP stroke. Its centerline encloses
        // the fill. The outer edge stays put as the thumb grows inward.
        let (offset, width, inset) = if touch {
            (BAR_SIZE - 4., 2., 0.)
        } else {
            // XAML layout rounds the animated Width/Height and centers
            // the box before applying the fractional TranslateTransform.
            let scale = parts.scale;
            let box_px = ((THUMB_SLIM + (BAR_SIZE - THUMB_SLIM) * expansion) * scale).round();
            let box_size = box_px / scale;
            let center = ((BAR_SIZE * scale - box_px) * 0.5).round() / scale;
            let offset = center + THUMB_OFFSET * (1. - expansion);
            (
                offset + THUMB_STROKE * 0.5,
                box_size - THUMB_STROKE,
                THUMB_STROKE * 0.5,
            )
        };
        Bounds::from_corners(
            self.at(parts.thumb_start + inset, offset),
            self.at(parts.thumb_start + parts.thumb_len - inset, offset + width),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Parts {
    pub thumb_start: f32,
    pub thumb_len: f32,
    pub travel: f32,
    pub visible: bool,
    button: f32,
    length: f32,
    scale: f32,
}

impl Parts {
    pub fn hit(self, along: f32) -> ScrollEventKind {
        if along < self.button {
            ScrollEventKind::SmallDecrement
        } else if along >= self.length - self.button {
            ScrollEventKind::SmallIncrement
        } else if along < self.thumb_start {
            ScrollEventKind::LargeDecrement
        } else if self.visible && along < self.thumb_start + self.thumb_len {
            ScrollEventKind::ThumbTrack
        } else {
            ScrollEventKind::LargeIncrement
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn bounds(w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(w), px(h)))
    }
    #[test]
    fn scroll_bar_parts_follow_spec() {
        let vertical = Rail::new(bounds(12., 200.), false, false, false);
        let r = Range {
            min: 0.,
            max: 1000.,
            value: 200.,
            viewport: 200.,
        };
        let parts = vertical.parts(r, false, 1.);
        assert!(parts.visible);
        assert_eq!(parts.button, 12.);
        assert_eq!(parts.travel, 146.);
        assert_eq!(parts.thumb_len, 30.);
        // 12 + 146 * 0.2, rounded to the nearest device pixel.
        assert_eq!(parts.thumb_start, 41.);
        assert_eq!(parts.hit(4.), ScrollEventKind::SmallDecrement);
        assert_eq!(parts.hit(30.), ScrollEventKind::LargeDecrement);
        assert_eq!(parts.hit(41.), ScrollEventKind::ThumbTrack);
        assert_eq!(parts.hit(71.), ScrollEventKind::LargeIncrement);
        assert_eq!(parts.hit(188.), ScrollEventKind::SmallIncrement);
        let horizontal = Rail::new(bounds(300., 12.), true, false, false);
        let r = Range {
            min: 0.,
            max: 500.,
            value: 0.,
            viewport: 100.,
        };
        let parts = horizontal.parts(r, false, 1.);
        assert_eq!(parts.thumb_len, 46.);
        assert_eq!(parts.thumb_start, 12.);
    }

    #[test]
    fn both_axes_clear_the_corner_and_grow_only_towards_content() {
        let area = bounds(288., 240.);
        let vertical = Rail::new(area, false, true, true);
        let horizontal = Rail::new(area, true, true, true);
        assert_eq!(vertical.length(), 224.);
        assert_eq!(horizontal.length(), 272.);
        assert_eq!(vertical.bounds.left() - horizontal.bounds.right(), px(2.));
        assert_eq!(horizontal.bounds.top() - vertical.bounds.bottom(), px(2.));
        for rail in [vertical, horizontal] {
            for scale in [1., 1.25, 1.5, 2.] {
                for value in [-5., 18., 95.] {
                    let parts = rail.parts(
                        Range {
                            min: -5.,
                            max: 95.,
                            value,
                            viewport: 50.,
                        },
                        false,
                        scale,
                    );
                    let slim = rail.thumb(parts, false, 0.);
                    let wide = rail.thumb(parts, false, 1.);
                    // Odd device-pixel space around the centered box
                    // can move the translated edge by half a physical pixel.
                    let shift = slim.bottom_right() - wide.bottom_right();
                    assert!(f32::from(shift.x).abs() * scale <= 0.501);
                    assert!(f32::from(shift.y).abs() * scale <= 0.501);
                    assert_eq!(rail.local(slim.origin), rail.local(wide.origin));
                    assert_eq!(
                        parts.hit(rail.local(slim.center())),
                        ScrollEventKind::ThumbTrack
                    );
                }
            }
        }
    }

    #[test]
    fn fractional_dpi_rounds_the_rail_before_translating_the_thumb() {
        let rail = Rail::new(bounds(288., 240.), false, true, false).layout_round(1.5);
        let physical = |value: Pixels| f32::from(value) * 1.5;
        assert_eq!(physical(rail.bounds.top()), 2.);
        assert_eq!(physical(rail.bounds.left()), 413.);
        assert_eq!(physical(rail.bounds.size.height), 357.);
        let parts = rail.parts(
            Range {
                min: 0.,
                max: 480.,
                value: 0.,
                viewport: 240.,
            },
            false,
            1.5,
        );
        let slim = rail.thumb(parts, false, 0.);
        let wide = rail.thumb(parts, false, 1.);
        assert_eq!(physical(slim.left()), 423.5);
        assert_eq!(physical(wide.left()), 417.5);
        assert_eq!(physical(wide.right()), 426.5);
        assert_eq!(slim.bottom_right(), wide.bottom_right());
    }

    #[test]
    fn panning_thumb_reaches_both_ends_without_overshooting_its_minimum() {
        let rail = Rail::new(bounds(12., 200.), false, false, false);
        let mut r = Range {
            min: 0.,
            max: 10000.,
            value: 0.,
            viewport: 1.,
        };
        let touch = rail.parts(r, true, 1.);
        assert_eq!(touch.thumb_start, 0.);
        assert_eq!(touch.thumb_len, 32.);
        r.value = r.max;
        let end = rail.thumb(rail.parts(r, true, 1.), true, 0.);
        assert_eq!(end.bottom(), rail.bounds.bottom());
        assert_eq!(end.size.width, px(2.));
        assert_eq!(end.right(), rail.bounds.right() - px(2.));
        assert!(
            !Rail::new(bounds(12., 54.), false, false, false)
                .parts(r, false, 1.)
                .visible
        );
        assert!(!rail.parts(Range { max: 0., ..r }, false, 1.).visible);
    }
}
