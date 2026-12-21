//! KeysFlyout e95e1c2, src/tip/{host,anim}.rs and ic_fluent_lock_closed_24_regular.svg.
use crate::motion::{Easing, MotionTween, ease_out_cubic};
use gpui::{AnyElement, Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};

pub(super) fn sample(tween: &mut MotionTween, locked: bool, now: f64, animate: bool) -> (f32, f32) {
    let target = if locked { 0.0 } else { 25.0 };
    // On reversal, start at the current angle even if the last frame was delayed.
    if tween.target != target {
        tween.step(now);
    }
    // KeysFlyout uses two thirds of the default 300 ms flyout duration.
    let (angle, active) = tween.update(target, 0.2, now, Easing::OutCubic, animate);
    if !active {
        return (angle, 0.0);
    }
    let t = ((now - tween.start_time) / tween.duration) as f32;
    // Move down one design unit in the first tenth, then ease in and out on return.
    let bounce = if t < 0.1 {
        ease_out_cubic(t / 0.1)
    } else {
        let u = (t - 0.1) / 0.9;
        if u < 0.5 {
            1.0 - 4.0 * u.powi(3)
        } else {
            4.0 * (1.0 - u).powi(3)
        }
    };
    (angle, bounce)
}

pub(super) fn draw(angle: f32, bounce: f32, color: Hsla, size: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let scale = size / 24.0;
            let at = |x: f32, y: f32| {
                point(
                    bounds.origin.x + px(x * scale),
                    bounds.origin.y + px(y * scale),
                )
            };
            // The body, cutout and keyhole alternate winding.
            let mut body = PathBuilder::fill();
            body.move_to(at(17.0, 8.00977));
            body.cubic_bezier_to(at(20.0, 11.25), at(18.6781, 8.13743), at(20.0, 9.5392));
            body.line_to(at(20.0, 18.75));
            body.cubic_bezier_to(at(16.75, 22.0), at(20.0, 20.5449), at(18.5449, 22.0));
            body.line_to(at(7.25, 22.0));
            body.cubic_bezier_to(at(4.0, 18.75), at(5.45507, 22.0), at(4.0, 20.5449));
            body.line_to(at(4.0, 11.25));
            body.cubic_bezier_to(at(7.0, 8.00977), at(4.0, 9.5392), at(5.3219, 8.13743));
            body.close();
            body.move_to(at(7.25, 9.5));
            body.cubic_bezier_to(at(5.5, 11.25), at(6.2835, 9.5), at(5.5, 10.2835));
            body.line_to(at(5.5, 18.75));
            body.cubic_bezier_to(at(7.25, 20.5), at(5.5, 19.7165), at(6.2835, 20.5));
            body.line_to(at(16.75, 20.5));
            body.cubic_bezier_to(at(18.5, 18.75), at(17.7165, 20.5), at(18.5, 19.7165));
            body.line_to(at(18.5, 11.25));
            body.cubic_bezier_to(at(16.75, 9.5), at(18.5, 10.2835), at(17.7165, 9.5));
            body.close();
            body.move_to(at(12.0, 13.75));
            body.cubic_bezier_to(at(13.25, 15.0), at(12.6904, 13.75), at(13.25, 14.3096));
            body.cubic_bezier_to(at(12.0, 16.25), at(13.25, 15.6904), at(12.6904, 16.25));
            body.cubic_bezier_to(at(10.75, 15.0), at(11.3096, 16.25), at(10.75, 15.6904));
            body.cubic_bezier_to(at(12.0, 13.75), at(10.75, 14.3096), at(11.3096, 13.75));
            body.close();
            if let Ok(path) = body.build() {
                window.paint_path(path, color);
            }

            // Rotate only the shackle around the right shoulder, then translate vertically.
            let (sin, cos) = angle.to_radians().sin_cos();
            let hinge = |x: f32, y: f32| {
                at(
                    16.0 + cos * (x - 16.0) - sin * (y - 7.0),
                    7.0 + sin * (x - 16.0) + cos * (y - 7.0) + bounce,
                )
            };
            let mut arch = PathBuilder::fill();
            arch.move_to(hinge(12.0, 1.0));
            arch.cubic_bezier_to(hinge(17.0, 6.0), hinge(14.7614, 1.0), hinge(17.0, 3.23858));
            arch.line_to(hinge(17.0, 8.00977));
            arch.line_to(hinge(15.5, 8.00977));
            arch.line_to(hinge(15.5, 6.0));
            arch.cubic_bezier_to(hinge(12.0, 2.5), hinge(15.5, 4.067), hinge(13.933, 2.5));
            arch.cubic_bezier_to(hinge(8.5, 6.0), hinge(10.067, 2.5), hinge(8.5, 4.067));
            arch.line_to(hinge(8.5, 8.00977));
            arch.line_to(hinge(7.0, 8.00977));
            arch.line_to(hinge(7.0, 6.0));
            arch.cubic_bezier_to(hinge(12.0, 1.0), hinge(7.0, 3.23858), hinge(9.23858, 1.0));
            arch.close();
            if let Ok(path) = arch.build() {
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
    fn shackle_matches_keys_flyout_timing() {
        let mut tween = MotionTween::default();
        assert_eq!(sample(&mut tween, true, 0.0, true), (0.0, 0.0));
        sample(&mut tween, false, 0.0, true);
        let (angle, bounce) = sample(&mut tween, false, 0.02, true);
        assert!((angle - 6.775).abs() < 0.001);
        assert_eq!(bounce, 1.0);
        assert!((sample(&mut tween, false, 0.11, true).1 - 0.5).abs() < 0.001);
        assert_eq!(sample(&mut tween, false, 0.2, true), (25.0, 0.0));
        assert!(!tween.active);
    }

    #[test]
    fn reversal_continues_from_current_angle_and_reduced_motion_snaps() {
        let mut tween = MotionTween::default();
        assert_eq!(sample(&mut tween, false, 0.0, true), (25.0, 0.0));
        sample(&mut tween, true, 0.0, true);
        assert_eq!(sample(&mut tween, false, 0.1, true).0, 3.125);
        assert_eq!(sample(&mut tween, true, 0.12, false), (0.0, 0.0));
        assert!(!tween.active);
    }
}
