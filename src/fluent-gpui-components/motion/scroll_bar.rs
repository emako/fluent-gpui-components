//! ScrollBar_themeresources.xaml, ConsciousStates. The thumb and the track
//! have the same start time but different durations and timing functions.
use super::{ANIM_FAST_SECS, ANIM_NORMAL_SECS, lerpf};

const EXPAND_DELAY: f64 = 0.400;
const CONTRACT_DELAY: f64 = 0.500;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BarVisual {
    pub width: f32,
    pub track: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BarTransition {
    from: BarVisual,
    target: bool,
    start: f64,
}

impl BarTransition {
    pub fn sample(&self, now: f64, animate: bool) -> BarVisual {
        let t = now - self.start;
        if t < 0. {
            return self.from;
        }
        let to = self.target as u8 as f32;
        if !animate || t >= ANIM_NORMAL_SECS {
            return BarVisual {
                width: to,
                track: to,
            };
        }
        // KeySpline="0,0,0,1" has x(u) = u³. Inverting it directly is
        // stable even for samples extremely close to the start.
        let u = (t / ANIM_NORMAL_SECS).cbrt() as f32;
        BarVisual {
            width: lerpf(self.from.width, to, u * u * (3. - 2. * u)),
            track: lerpf(self.from.track, to, (t / ANIM_FAST_SECS).min(1.) as f32),
        }
    }

    /// Reversals start at the presented values. Crossing the strip briefly
    /// cancels the pending expansion without showing a flash of the track.
    pub fn set_target(&mut self, expanded: bool, now: f64, animate: bool) {
        if self.target != expanded {
            self.from = self.sample(now, animate);
            self.target = expanded;
            self.start = now
                + if expanded {
                    EXPAND_DELAY
                } else {
                    CONTRACT_DELAY
                };
        }
    }

    /// A future instant wakes a sleeping window. A timestamp of `now` asks
    /// the caller for another animation frame.
    pub fn next_frame(&self, now: f64, animate: bool) -> Option<f64> {
        let to = self.target as u8 as f32;
        if self.from
            == (BarVisual {
                width: to,
                track: to,
            })
        {
            None
        } else if now < self.start {
            Some(self.start)
        } else if animate && now < self.start + ANIM_NORMAL_SECS {
            Some(now)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_storyboard_samples() {
        let mut animation = BarTransition::default();
        animation.set_target(true, 0., true);
        assert_eq!(animation.next_frame(0., true), Some(0.4));
        assert_eq!(animation.sample(0.399, true), BarVisual::default());
        // WinUI 3 VerticalThumb.Width and VerticalTrackRect.Opacity,
        // sampled by seeking the actual Expanded storyboard.
        for (time, width, opacity) in [
            (0.420, 9.9585, 0.2410),
            (0.440, 10.7120, 0.4819),
            (0.480, 11.5147, 0.9639),
            (0.500, 11.7348, 1.),
            (0.568, 12., 1.),
        ] {
            let v = animation.sample(time, true);
            assert!((8. + 4. * v.width - width).abs() < 0.002, "{time}: {v:?}");
            assert!((v.track - opacity).abs() < 0.001);
        }
        assert_eq!(animation.next_frame(0.568, true), None);
        animation.set_target(false, 1., true);
        assert_eq!(animation.sample(1.499, true).width, 1.);
        let v = animation.sample(1.54, true);
        assert!((8. + 4. * v.width - 9.288).abs() < 0.002);
        assert!((v.track - 0.5181).abs() < 0.001);
        assert_eq!(animation.sample(1.668, true), BarVisual::default());
        assert_eq!(animation.next_frame(1.668, true), None);
    }

    #[test]
    fn short_hover_reversal_and_reduced_motion_respect_the_delays() {
        let mut animation = BarTransition::default();
        animation.set_target(true, 0., true);
        animation.set_target(false, 0.350, true);
        assert_eq!(animation.next_frame(0.350, true), None);
        assert_eq!(animation.sample(0.600, true), BarVisual::default());
        animation.set_target(true, 1., true);
        let midway = animation.sample(1.44, true);
        animation.set_target(false, 1.44, true);
        assert_eq!(animation.sample(1.8, true), midway);
        assert!(animation.sample(2., true).width < midway.width);

        animation.set_target(true, 3., false);
        assert_eq!(animation.sample(3.399, false).width, 0.);
        assert_eq!(animation.sample(3.4, false).width, 1.);
        assert_eq!(animation.next_frame(3.4, false), None);
        animation.set_target(false, 4., false);
        assert_eq!(animation.sample(4.499, false).track, 1.);
        assert_eq!(animation.sample(4.5, false).track, 0.);
    }
}
