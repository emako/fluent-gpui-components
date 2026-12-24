//! WinUI 60 Hz press and release markers. Normal and PointerOver share a pose.
use super::{AnimatedIconSource, paths};
use crate::motion::{cubic_bezier, lerpf};
use gpui::{AnyElement, Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pose {
    Rest,
    Press(f32),
    Release(f32),
}

#[derive(Default)]
pub(super) struct Playback {
    pressed: bool,
    started: Option<f64>,
    queued: VecDeque<bool>,
}

impl Playback {
    pub(super) fn running(&self) -> bool {
        self.started.is_some()
    }
    pub(super) fn target(&self) -> bool {
        self.queued.back().copied().unwrap_or(self.pressed)
    }

    // AnimatedIcon.QueueOne keeps up to four transitions. A short click still
    // finishes its press segment before playing the full release.
    pub(super) fn change(
        &mut self,
        pressed: bool,
        now: f64,
        glyph: AnimatedIconSource,
        animate: bool,
    ) {
        if self.target() == pressed {
            return;
        }
        use AnimatedIconSource::*;
        let animate = animate && matches!(glyph, Menu | Back | Settings | Find | ChevronDown);
        self.sample(now, glyph, animate);
        if !animate || self.started.is_none() {
            self.pressed = pressed;
            self.started = animate.then_some(now);
        } else {
            if self.queued.len() == 4 {
                self.pressed = self.queued.pop_front().unwrap();
                self.started = Some(now);
            }
            self.queued.push_back(pressed);
        }
    }

    pub(super) fn sample(&mut self, now: f64, glyph: AnimatedIconSource, animate: bool) -> Pose {
        if !animate {
            self.pressed = self.target();
            self.queued.clear();
            self.started = None;
        }
        while let Some(start) = self.started {
            let down = glyph == AnimatedIconSource::ChevronDown;
            let frames = if down {
                if self.pressed { 9.05 } else { 18.0 }
            } else if self.pressed {
                9.0
            } else if glyph == AnimatedIconSource::Settings {
                39.0
            } else {
                19.0
            };
            let elapsed = (now - start) * 60.0;
            if elapsed < frames {
                // LottieGen offsets each non-zero marker by 0.05 frame.
                let offset = if down && self.pressed { 0.0 } else { 0.05 };
                let frame = (elapsed as f32 + offset).min(frames as f32);
                return if self.pressed {
                    Pose::Press(frame)
                } else {
                    Pose::Release(frame)
                };
            }
            self.started = self.queued.pop_front().map(|next| {
                self.pressed = next;
                start + frames / 60.0
            });
        }
        if self.pressed {
            Pose::Press(9.0)
        } else {
            Pose::Rest
        }
    }
}

impl Pose {
    fn track(self, rest: f32, pressed: f32, peak: f32, split: f32, anticipate: f32) -> f32 {
        match self {
            Self::Rest => rest,
            Self::Press(f) => lerpf(rest, pressed, cubic_bezier(f / 9.0, 0.167, 0.167, 0.0, 1.0)),
            Self::Release(f) if f < split => lerpf(
                pressed,
                peak,
                cubic_bezier(f / split, anticipate, 0.0, 0.75, 1.0),
            ),
            Self::Release(f) => lerpf(peak, rest, settle(f, split)),
        }
    }

    fn angle(self) -> f32 {
        match self {
            Self::Rest => 0.0,
            Self::Press(f) => -20.0 * f / 9.0,
            Self::Release(f) => lerpf(-20.0, 360.0, cubic_bezier(f / 39.0, 0.0, 0.0, 0.0, 1.0)),
        }
    }
}

fn settle(f: f32, split: f32) -> f32 {
    cubic_bezier((f - split) / (19.0 - split), 0.35, 0.0, 0.0, 1.0)
}

fn spatial(t: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    let u = 1.0 - t;
    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
}

impl AnimatedIconSource {
    pub(super) fn draw(self, pose: Pose, color: Hsla, size: f32, mirrored: bool) -> AnyElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let center = bounds.center();
                // Composition uses a 48 by 48 viewport displayed at 16 DIP.
                let map = |x: f32, y: f32| {
                    point(
                        center.x + px((if mirrored { -x } else { x }) * size / 48.0),
                        center.y + px(y * size / 48.0),
                    )
                };
                let mut path = PathBuilder::fill();
                match self {
                    Self::Menu => {
                        let left = pose.track(-20.996, -10.992, -21.992, 8.0, 0.85);
                        let right = pose.track(21.008, 11.008, 22.004, 8.0, 0.85);
                        let spacing = 5.0 * pose.track(3.0, 3.0, 2.9814, 8.0, 0.85);
                        // The bar ends translate without scaling their round caps.
                        for y in [-spacing, 0.0, spacing] {
                            let y = y - 1.5;
                            path.move_to(map(left, y - 1.5));
                            path.line_to(map(right, y - 1.5));
                            path.cubic_bezier_to(
                                map(right, y + 1.5),
                                map(right + 2.0, y - 1.5),
                                map(right + 2.0, y + 1.5),
                            );
                            path.line_to(map(left, y + 1.5));
                            path.cubic_bezier_to(
                                map(left, y - 1.5),
                                map(left - 2.0, y + 1.5),
                                map(left - 2.0, y - 1.5),
                            );
                            path.close();
                        }
                    }
                    Self::Settings => {
                        let (sin, cos) = pose.angle().to_radians().sin_cos();
                        paths::settings(&mut path, |x, y| {
                            map(3.0 * (x * cos - y * sin), 3.0 * (x * sin + y * cos))
                        });
                    }
                    Self::Back => {
                        let head = pose.track(0.0, 9.0, -4.016, 10.0, 0.85);
                        let tail = match pose {
                            Pose::Release(f) if f >= 10.0 => {
                                spatial(settle(f, 10.0), -3.75, -3.906, -0.625, 0.0)
                            }
                            _ => pose.track(0.0, 0.938, -3.75, 10.0, 0.55),
                        };
                        let scale = pose.track(2.25, 1.62211, 2.26948, 10.0, 0.55);
                        paths::back_head(&mut path, |x, y| map(head + x * 2.25, y * 2.25));
                        paths::back_shaft(&mut path, |x, y| {
                            map(tail + 16.875 + (x - 7.5) * scale, y * 2.25)
                        });
                        paths::back_cap(&mut path, |x, y| map(tail + x * 2.25, y * 2.25));
                    }
                    Self::Find => {
                        let (scale, offset) = match pose {
                            Pose::Rest => (1.0, 0.0),
                            Pose::Press(f) => {
                                let t = cubic_bezier(f / 9.0, 0.167, 0.167, 0.45, 1.0);
                                (lerpf(1.0, 0.8, t), spatial(t, 0.0, 0.292, 1.458, 1.75))
                            }
                            Pose::Release(f) if f < 5.0 => {
                                let t = cubic_bezier(f / 5.0, 0.75, 0.0, 0.75, 1.0);
                                (
                                    lerpf(0.8, 1.2, cubic_bezier(f / 5.0, 0.45, 0.0, 0.75, 1.0)),
                                    spatial(t, 1.75, 1.12, -2.031, -2.031),
                                )
                            }
                            Pose::Release(f) => {
                                let t = settle(f, 5.0);
                                (lerpf(1.2, 1.0, t), spatial(t, -2.031, -2.031, -0.339, 0.0))
                            }
                        };
                        paths::find_handle(&mut path, |x, y| {
                            map(3.0 * x - 4.787 + offset, 3.0 * y + 4.787 - offset)
                        });
                        let thickness = pose.track(2.5, 3.0, 2.2, 5.0, 0.55);
                        let mut ring = PathBuilder::stroke(px(thickness * scale * size / 48.0));
                        let radius = 14.1875 * 0.92286 * scale;
                        let lens = |x: f32, y: f32| map(3.812 + x * radius, -3.938 + y * radius);
                        ring.move_to(lens(1.0, 0.0));
                        for (x, y) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
                            ring.cubic_bezier_to(
                                lens(-y, x),
                                lens(x - 0.552285 * y, y + 0.552285 * x),
                                lens(-y + 0.552285 * x, x + 0.552285 * y),
                            );
                        }
                        ring.close();
                        if let Ok(ring) = ring.build() {
                            window.paint_path(ring, color);
                        }
                    }
                    _ => unreachable!("only navigation symbols use the navigation timeline"),
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            },
        )
        .size(px(size))
        .flex_shrink_0()
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_click_completes_press_before_release() {
        for glyph in [
            AnimatedIconSource::Menu,
            AnimatedIconSource::Back,
            AnimatedIconSource::Find,
            AnimatedIconSource::ChevronDown,
            AnimatedIconSource::Settings,
        ] {
            let mut p = Playback::default();
            p.change(true, 0.0, glyph, true);
            p.change(false, 0.018, glyph, true);
            assert!(matches!(p.sample(0.1, glyph, true), Pose::Press(_)));
            assert!(matches!(p.sample(0.16, glyph, true), Pose::Release(_)));
            let end = if glyph == AnimatedIconSource::Settings {
                0.8
            } else if glyph == AnimatedIconSource::ChevronDown {
                27.05 / 60.0
            } else {
                28.0 / 60.0
            };
            assert!(matches!(
                p.sample(end - 0.001, glyph, true),
                Pose::Release(_)
            ));
            assert_eq!(p.sample(end + 0.001, glyph, true), Pose::Rest);
            assert!(p.started.is_none());
        }
    }

    #[test]
    fn gear_winds_back_then_spins_and_menu_overshoots() {
        assert_eq!(Pose::Press(9.0).angle(), -20.0);
        // For KeySpline (0,0,0,1), x = t^3, so 1/8 of the time gives 1/2 rotation.
        assert!((Pose::Release(39.0 / 8.0).angle() - 170.0).abs() < 0.01);
        assert_eq!(Pose::Release(39.0).angle(), 360.0);
        let edge = |pose: Pose| pose.track(21.008, 11.008, 22.004, 8.0, 0.85);
        assert!(edge(Pose::Press(9.0)) < edge(Pose::Rest));
        assert!(edge(Pose::Release(8.0)) > edge(Pose::Rest));
        assert_eq!(edge(Pose::Release(19.0)), edge(Pose::Rest));
    }

    #[test]
    fn held_press_and_reduced_motion_do_not_keep_scheduling_frames() {
        let mut p = Playback::default();
        let glyph = AnimatedIconSource::Settings;
        p.change(true, 0.0, glyph, true);
        assert_eq!(p.sample(2.0, glyph, true), Pose::Press(9.0));
        assert!(p.started.is_none());
        for i in 0..11 {
            p.change(i % 2 == 1, 2.1 + 0.01 * i as f64, glyph, true);
            assert!(p.queued.len() <= 4);
        }
        assert_eq!(p.sample(2.3, glyph, false), Pose::Rest);
        assert!(p.queued.is_empty() && p.started.is_none());
        assert_eq!(p.sample(2.4, glyph, true), Pose::Rest);
    }
}
