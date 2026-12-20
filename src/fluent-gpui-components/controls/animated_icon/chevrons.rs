use crate::motion::{Easing, FluentAnimator, MotionTween, anim_key, chevron, cubic_bezier};
use gpui::{
    AnyElement, App, ElementId, Hsla, IntoElement, PathBuilder, Styled, Window, canvas, point, px,
};

// FlipView, PipsPager and CalendarView discrete key at 0:00:00.016.
// Resize only the arrow, never the button or its hitbox.
pub(crate) fn navigation_scale(
    key: u64,
    next: bool,
    pressed: bool,
    window: &Window,
    cx: &mut App,
) -> f32 {
    let channel = anim_key(&ElementId::Name(format!("nav-scale-{key}-{next}").into()));
    let (_, age) = FluentAnimator::step_visual_state(channel, pressed as u32, cx);
    if !pressed {
        return 1.0;
    }
    if age < 0.016 && FluentAnimator::global(cx).animations_enabled() {
        FluentAnimator::schedule_frame(window, cx);
        1.0
    } else {
        0.875
    }
}

#[derive(Default)]
pub(super) struct Disclosure {
    angle: MotionTween,
    last: Option<(bool, bool)>,
    bounce: Option<f64>,
}

impl Disclosure {
    // AnimatedChevronRightDownSmallVisualSource, 220 frames at 60 Hz.
    // The press leads the toggle. TreeView commits on down while a Button
    // commits on release, so remember the destination during a held press.
    pub(super) fn sample(
        &mut self,
        on: bool,
        pressed: bool,
        now: f64,
        animate: bool,
    ) -> (f32, f32, bool) {
        let (old, held) = self.last.unwrap_or((on, false));
        let first = self.last.is_none();
        let target = if pressed && !held && old == on && !first {
            !on
        } else if held && pressed && old == on {
            self.angle.target > 0.5
        } else {
            on
        };
        let frames = if target && !pressed && !held {
            10.0
        } else {
            9.0
        };
        let (value, active) = self.angle.update(
            target as u8 as f32,
            frames / 60.0,
            now,
            Easing::Bezier(0.167, 0.167, 0.0, 1.0),
            animate,
        );
        if !animate || !on || pressed {
            self.bounce = None;
        } else if !first && (!old || held) {
            self.bounce = Some(if active {
                self.angle.start_time + self.angle.duration
            } else {
                now
            });
        }
        self.last = Some((on, pressed));
        let f = self
            .bounce
            .map_or(19.0, |start| ((now - start) * 60.0) as f32);
        let dy = if f < 0.0 {
            0.0
        } else if f < 5.0 {
            1.5 * cubic_bezier(f / 5.0, 0.85, 0.0, 0.75, 1.0)
        } else {
            1.5 * (1.0 - cubic_bezier((f - 5.0) / 14.0, 0.35, 0.0, 0.0, 1.0))
        };
        (90.0 * (value - 1.0), dy, active || f < 19.0)
    }
}

pub(crate) fn down_icon(offset: f32, color: Hsla, size: f32) -> AnyElement {
    arrow(0.0, offset, color, size)
}

// The small Down and RightDown visuals share a rounded 8 x 4.5 DIP outline.
pub(super) fn arrow(angle: f32, offset: f32, color: Hsla, size: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let (s, c) = angle.to_radians().sin_cos();
            let scale = size / 12.0;
            let map = |x: f32, y: f32| {
                point(
                    center.x + px((x * c - y * s) * scale),
                    center.y + px((x * s + y * c + offset) * scale),
                )
            };
            let mut p = PathBuilder::fill();
            p.move_to(map(-3.854, -2.104));
            p.cubic_bezier_to(
                map(-3.146, -2.104),
                map(-3.659, -2.299),
                map(-3.341, -2.299),
            );
            p.line_to(map(0.0, 1.043));
            p.line_to(map(3.146, -2.104));
            p.cubic_bezier_to(map(3.854, -2.104), map(3.341, -2.299), map(3.659, -2.299));
            p.cubic_bezier_to(map(3.854, -1.396), map(4.049, -1.909), map(4.049, -1.591));
            p.line_to(map(0.354, 2.104));
            p.cubic_bezier_to(map(-0.354, 2.104), map(0.159, 2.299), map(-0.159, 2.299));
            p.line_to(map(-3.854, -1.396));
            p.cubic_bezier_to(
                map(-3.854, -2.104),
                map(-4.049, -1.591),
                map(-4.049, -1.909),
            );
            p.close();
            if let Ok(path) = p.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(size))
    .flex_shrink_0()
    .into_any_element()
}

pub(crate) fn up_down_icon(frame: f32, color: Hsla, size: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let scale = size / 12.0;
            let pts = chevron::up_down_points(frame, center.x.into(), center.y.into(), scale);
            let mut p = PathBuilder::stroke(px(1.15 * scale));
            p.move_to(point(px(pts[0].0), px(pts[0].1)));
            p.line_to(point(px(pts[1].0), px(pts[1].1)));
            p.line_to(point(px(pts[2].0), px(pts[2].1)));
            if let Ok(path) = p.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(size))
    .flex_shrink_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disclosure_tracks_the_expanded_path_and_release() {
        let mut d = Disclosure::default();
        assert_eq!(d.sample(false, false, 0.0, true), (-90.0, 0.0, false));
        d.sample(true, true, 0.1, true);
        assert_eq!(d.sample(true, true, 0.3, true), (0.0, 0.0, false));
        d.sample(true, false, 0.4, true);
        assert!((d.sample(true, false, 0.4 + 5.0 / 60.0, true).1 - 1.5).abs() < 0.001);
        assert_eq!(d.sample(true, false, 0.8, true), (0.0, 0.0, false));
        assert_eq!(d.sample(false, false, 1.0, false), (-90.0, 0.0, false));
    }
    #[test]
    fn programmatic_expand_uses_ten_then_nineteen_frames() {
        let mut d = Disclosure::default();
        d.sample(false, false, 0.0, true);
        d.sample(true, false, 0.1, true);
        let (angle, dy, active) = d.sample(true, false, 0.15, true);
        assert!(active && angle > -90.0 && angle < 0.0 && dy == 0.0);
        assert_eq!(d.sample(true, false, 0.6, true), (0.0, 0.0, false));
    }
}
