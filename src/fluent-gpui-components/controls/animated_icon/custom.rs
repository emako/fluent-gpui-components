//! Original vector animations for actions without a built-in WinUI visual source.
//! All geometry uses a 20 DIP box. Avoid scaling the enclosing button or label.
use super::AnimatedIconSource::{self, *};
use crate::motion::{Easing, MotionTween, cubic_bezier, lerpf};
use gpui::{AnyElement, Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};
use std::f32::consts::{PI, TAU};

pub(super) fn progress(
    source: AnimatedIconSource,
    tween: &mut MotionTween,
    checked: bool,
    elapsed: f32,
    now: f64,
    animate: bool,
) -> (f32, bool) {
    let duration = match source {
        Refresh => 560.0,
        Delete => 440.0,
        Download => 1400.0,
        _ => {
            return tween.update(
                checked as u8 as f32,
                if source == Password { 0.16 } else { 0.28 },
                now,
                Easing::Bezier(0.3, 0.0, 0.15, 1.0),
                animate,
            );
        }
    };
    if !animate || elapsed >= duration {
        return (0.0, false);
    }
    let t = elapsed / duration;
    let value = match source {
        Refresh => cubic_bezier(t, 0.3, 0.0, 0.1, 1.0),
        Delete => (PI * t).sin(),
        _ => cubic_bezier((t / 0.28).min((1.0 - t) / 0.16), 0.25, 0.0, 0.15, 1.0),
    };
    (value, true)
}

pub(super) fn draw(source: AnimatedIconSource, t: f32, color: Hsla, size: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, win, _| {
            let scale = size / 20.0;
            let at = |x: f32, y: f32| {
                point(
                    bounds.origin.x + px(x * scale),
                    bounds.origin.y + px(y * scale),
                )
            };
            let mut ink = |path: PathBuilder, alpha: f32| {
                if alpha > 0.0
                    && let Ok(path) = path.build()
                {
                    let mut fg = color;
                    fg.a *= alpha;
                    win.paint_path(path, fg);
                }
            };
            let stroke = || PathBuilder::stroke(px(1.35 * scale));
            let mut p = stroke();
            match source {
                Favorite => {
                    let k = 1.0 + 0.14 * (PI * t).sin();
                    let heart = |mut h: PathBuilder| {
                        let pt = |x: f32, y: f32| at(10.0 + (x - 10.0) * k, 10.0 + (y - 10.0) * k);
                        h.move_to(pt(10.0, 17.0));
                        h.cubic_bezier_to(pt(2.0, 7.4), pt(7.0, 14.5), pt(2.0, 11.0));
                        h.cubic_bezier_to(pt(10.0, 5.0), pt(2.0, 3.2), pt(6.7, 1.6));
                        h.cubic_bezier_to(pt(18.0, 7.4), pt(13.3, 1.6), pt(18.0, 3.2));
                        h.cubic_bezier_to(pt(10.0, 17.0), pt(18.0, 11.0), pt(13.0, 14.5));
                        h.close();
                        h
                    };
                    ink(heart(PathBuilder::fill()), t);
                    p = heart(p);
                }
                PlayPause => {
                    let left = lerpf(10.0, 8.0, t);
                    let right = lerpf(10.0, 12.0, t);
                    let top = lerpf(6.5, 3.0, t);
                    let tip = lerpf(10.0, 3.0, t);
                    p = PathBuilder::fill();
                    p.add_polygon(
                        &[
                            at(4.5, 3.0),
                            at(left, top),
                            at(left, 20.0 - top),
                            at(4.5, 17.0),
                        ],
                        true,
                    );
                    p.add_polygon(
                        &[
                            at(right, top),
                            at(lerpf(17.0, 15.5, t), tip),
                            at(lerpf(17.0, 15.5, t), 20.0 - tip),
                            at(right, 20.0 - top),
                        ],
                        true,
                    );
                }
                Refresh => {
                    let angle = TAU * t;
                    let polar = |a: f32| {
                        at(
                            10.0 + 7.0 * (angle + a).cos(),
                            10.0 + 7.0 * (angle + a).sin(),
                        )
                    };
                    p.move_to(polar(0.0));
                    for i in 1..=40 {
                        p.line_to(polar(5.7 * i as f32 / 40.0));
                    }
                    let (s, c) = angle.sin_cos();
                    let tip = |x: f32, y: f32| at(10.0 + x * c - y * s, 10.0 + x * s + y * c);
                    p.move_to(tip(2.0, -3.8));
                    p.line_to(tip(6.1, -3.8));
                    p.line_to(tip(6.1, -8.0));
                }
                Delete => {
                    p.move_to(at(4.2, 6.5));
                    p.line_to(at(5.4, 17.5));
                    p.line_to(at(14.6, 17.5));
                    p.line_to(at(15.8, 6.5));
                    for x in [8.3, 11.7] {
                        p.move_to(at(x, 8.0));
                        p.line_to(at(x, 15.1));
                    }
                    let (s, c) = (0.24 * t).sin_cos();
                    let lid = |x: f32, y: f32| at(16.0 + x * c - y * s, 5.3 + x * s + y * c);
                    p.move_to(lid(-13.5, 0.0));
                    p.line_to(lid(1.5, 0.0));
                    p.move_to(lid(-8.5, 0.0));
                    p.line_to(lid(-8.5, -1.9));
                    p.line_to(lid(-3.5, -1.9));
                    p.line_to(lid(-3.5, 0.0));
                }
                Mute => {
                    p.add_polygon(
                        &[
                            at(2.1, 7.4),
                            at(5.0, 7.4),
                            at(9.8, 3.5),
                            at(9.8, 16.5),
                            at(5.0, 12.6),
                            at(2.1, 12.6),
                        ],
                        true,
                    );
                    for (i, x) in [12.7, 15.0].into_iter().enumerate() {
                        let dy = 3.0 + 2.2 * i as f32;
                        let mut wave = stroke();
                        wave.move_to(at(x, 10.0 - dy));
                        wave.cubic_bezier_to(
                            at(x, 10.0 + dy),
                            at(x + 0.67 * dy, 10.0 - dy * 0.5),
                            at(x + 0.67 * dy, 10.0 + dy * 0.5),
                        );
                        ink(wave, (1.6 - 2.0 * t - i as f32 * 0.6).clamp(0.0, 1.0));
                    }
                    if t > 0.0 {
                        p.move_to(at(3.0, 2.5));
                        p.line_to(at(3.0 + 14.0 * t, 2.5 + 15.0 * t));
                    }
                }
                Password => {
                    let y = lerpf(7.0, 10.0, t);
                    let top = lerpf(14.0, 2.7, t);
                    let bottom = lerpf(14.0, 17.3, t);
                    if t > 0.0 {
                        p.move_to(at(1.5, y));
                        p.cubic_bezier_to(at(18.5, y), at(5.2, top), at(14.8, top));
                        let mut pupil = stroke();
                        let cy = y + 0.375 * (top + bottom - 2.0 * y);
                        pupil.move_to(at(10.0 + 2.9 * t, cy));
                        for i in 1..=32 {
                            let a = TAU * i as f32 / 32.0;
                            pupil.line_to(at(10.0 + 2.9 * a.cos() * t, cy + 2.9 * a.sin() * t));
                        }
                        pupil.close();
                        ink(pupil, t);
                    } else {
                        p.move_to(at(18.5, y));
                    }
                    p.cubic_bezier_to(at(1.5, y), at(14.8, bottom), at(5.2, bottom));
                    if t < 1.0 {
                        for (x, u) in [(4.0, 0.18), (10.0, 0.5), (16.0, 0.82)] {
                            let h = y + 3.0 * u * (1.0 - u) * (bottom - y);
                            p.move_to(at(x, h));
                            p.line_to(at(x + (x - 10.0) * 0.23 * (1.0 - t), h + 3.0 * (1.0 - t)));
                        }
                    }
                }
                Theme => {
                    let mut rays = stroke();
                    for i in 0..8 {
                        let a = TAU * (i as f32 + t) / 8.0;
                        let radial = |r: f32| at(10.0 + r * a.cos(), 10.0 + r * a.sin());
                        rays.move_to(radial(6.4));
                        rays.line_to(radial(9.0 - 2.5 * t));
                    }
                    ink(rays, 1.0 - t);
                    let r = 4.25 + 3.0 * t;
                    let k = 0.552285 * r;
                    let v = |x: f32, y: f32| at(10.0 + x, 10.0 + y);
                    p.move_to(v(0.0, -r));
                    p.cubic_bezier_to(v(-r, 0.0), v(-k, -r), v(-r, -k));
                    p.cubic_bezier_to(v(0.0, r), v(-r, k), v(-k, r));
                    p.cubic_bezier_to(v(r, 0.0), v(k, r), v(r, k));
                    p.cubic_bezier_to(
                        v(0.0, -r),
                        v(r - 1.15 * k * t, -k + 0.68 * r * t),
                        v(k - 0.68 * r * t, -r + 1.15 * k * t),
                    );
                    p.close();
                }
                Download => {
                    let shift = 1.6 * (PI * t).sin();
                    let mut base = stroke();
                    base.move_to(at(2.5, 13.0));
                    base.line_to(at(2.5, 17.0));
                    base.line_to(at(17.5, 17.0));
                    base.line_to(at(17.5, 13.0));
                    base.move_to(at(10.0, 2.0 + shift));
                    base.line_to(at(10.0, 13.2 + shift));
                    ink(base, 1.0 - t);
                    p.move_to(at(5.6 - 3.2 * t, 9.1 + shift + 0.6 * t));
                    p.line_to(at(10.0 - 2.5 * t, 13.5 + shift + 1.0 * t));
                    p.line_to(at(14.4 + 3.2 * t, 9.1 + shift - 4.2 * t));
                }
                _ => unreachable!("built-in icons have their own visual sources"),
            }
            ink(p, 1.0);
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
    fn action_icons_finish_at_rest_without_changing_toggle_state() {
        for (source, duration) in [(Refresh, 560.0), (Delete, 440.0), (Download, 1400.0)] {
            let mut tween = MotionTween::default();
            let mut sample =
                |elapsed, animate| progress(source, &mut tween, true, elapsed, 0.0, animate);
            let (value, running) = sample(duration * 0.5, true);
            assert!(running && value > 0.0 && value <= 1.0);
            assert_eq!(sample(duration, true), (0.0, false));
            assert_eq!(sample(0.0, false), (0.0, false));
        }
    }

    #[test]
    fn toggle_icons_follow_the_host_with_motion_disabled() {
        for source in [Favorite, PlayPause, Mute, Password, Theme] {
            let mut tween = MotionTween::default();
            for checked in [true, false] {
                assert_eq!(
                    progress(source, &mut tween, checked, f32::INFINITY, 0.0, false),
                    (checked as u8 as f32, false)
                );
            }
        }
    }
}
