use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::time::Instant;

use gpui::{
    App, Bounds, ElementId, Global, Hsla, Pixels, Rgba, ScrollHandle, Window, WindowId, point, px,
};

/// Exact WinUI 3 animation durations (seconds) ported from `vendor/fluxent/src/render/flux_anim.h`.
pub const ANIM_FAST_SECS: f64 = 0.083;
pub const ANIM_PRESS_SECS: f64 = 0.110;
pub const ANIM_NORMAL_SECS: f64 = 0.167;
pub const ANIM_SLOW_SECS: f64 = 0.250;
pub const ANIM_EPS: f32 = 0.001;

/// Exact WinUI 3 smooth scroll & overlay scrollbar constants ported from
/// `vendor/fluxent/src/controls/behavior/flux_scroll_viewer.c`,
/// `vendor/fluxent/src/controls/draw/flux_scroll.c`, and
/// `vendor/fluxent/src/render/flux_scroll_geom.h`.
pub const SCROLL_WHEEL_DURATION_SECS: f64 = 0.160;
pub const SCROLL_ACTIVITY_HOLD_SECS: f64 = 0.6;
pub const SCROLL_ACTIVITY_FADE_SECS: f64 = 0.4;
pub const SCROLL_EXPANSION_RATE: f32 = 16.0;
pub const SCROLL_EDGE_HOVER_PX: f32 = 24.0;
pub const SCROLLBAR_SMALL_CHANGE: f32 = 48.0;

/// WinUI 3 standard cubic-bezier control points matching `vendor/fluxent`.
pub mod curves {
    /// Fluent Decelerate / ControlFastOutSlowIn: `(0.1, 0.9, 0.2, 1.0)`.
    pub const DECELERATE: (f32, f32, f32, f32) = (0.1, 0.9, 0.2, 1.0);
    /// Fluent Accelerate: `(0.7, 0.0, 1.0, 0.5)`.
    pub const ACCELERATE: (f32, f32, f32, f32) = (0.7, 0.0, 1.0, 0.5);
    /// Fluent Implicit / Standard: `(0.8, 0.0, 0.2, 1.0)`.
    pub const STANDARD: (f32, f32, f32, f32) = (0.8, 0.0, 0.2, 1.0);
    /// Linear: `(0.0, 0.0, 1.0, 1.0)`.
    pub const LINEAR: (f32, f32, f32, f32) = (0.0, 0.0, 1.0, 1.0);
    /// Sharp decelerate (SelectorBar pill): `(0.0, 0.0, 0.0, 1.0)`.
    pub const FAST_OUT: (f32, f32, f32, f32) = (0.0, 0.0, 0.0, 1.0);
    /// CheckBox accept on: `(0.55, 0.0, 0.0, 1.0)`.
    pub const CHECK_ON: (f32, f32, f32, f32) = (0.55, 0.0, 0.0, 1.0);
    /// CheckBox accept off / Ring ease: `(0.167, 0.167, 0.833, 0.833)`.
    pub const RING_EASE: (f32, f32, f32, f32) = (0.167, 0.167, 0.833, 0.833);
}

/// Bitmask for implicit property transitions, matching `FluxMotionPropMask`.
pub mod prop_mask {
    pub const OPACITY: u32 = 1 << 0;
    pub const TRANSLATE_X: u32 = 1 << 1;
    pub const TRANSLATE_Y: u32 = 1 << 2;
    pub const SCALE_X: u32 = 1 << 3;
    pub const SCALE_Y: u32 = 1 << 4;
    pub const ROTATION: u32 = 1 << 5;
    pub const BACKGROUND: u32 = 1 << 6;
    pub const BORDER_COLOR: u32 = 1 << 7;
    pub const CORNER_RADIUS: u32 = 1 << 8;
    pub const TRANSLATE: u32 = TRANSLATE_X | TRANSLATE_Y;
    pub const SCALE: u32 = SCALE_X | SCALE_Y;
    pub const ALL: u32 = 0x1FF;
}

/// Ported from `FluxThemeTransitionKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeTransitionKind {
    #[default]
    None,
    Entrance,
    AddDelete,
    Content,
    Reorder,
    Popup,
}

/// Ported from `FluxNavTransitionKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavTransitionKind {
    #[default]
    Entrance,
    SlideRight,
    SlideLeft,
    SlideBottom,
    DrillIn,
    Suppress,
}

/// Ported from `FluxConnectedKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectedKind {
    #[default]
    Gravity,
    Direct,
    Basic,
}

/// Query OS reduced-motion setting (`SPI_GETCLIENTAREAANIMATION` on Windows),
/// matching `vendor/fluxent/src/theme/flux_theme_manager.c::theme_query_system_animations`.
pub fn query_system_animations_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(
                ui_action: u32,
                ui_param: u32,
                pv_param: *mut std::ffi::c_void,
                f_win_ini: u32,
            ) -> i32;
        }
        let mut enabled: i32 = 1;
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut enabled as *mut i32 as *mut std::ffi::c_void,
                0,
            );
        }
        enabled != 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Reduced-motion override matching `flux_set_animations_override`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReducedMotionOverride {
    #[default]
    System,
    ForceOff,
    ForceOn,
}

#[inline]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
pub fn lerpf(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Overlay scrollbar width target in `[0, 1]`.
///
/// `0` is the slim indicator (thin thumb, no arrows, no track). `1` is the
/// standard bar. Scroll activity is intentionally not an input: it only changes
/// indicator opacity, so the bar's first appearance stays slim.
#[inline]
pub(crate) fn overlay_expansion_target(pointer_active: bool, hover: f32) -> f32 {
    if pointer_active {
        1.0
    } else {
        hover.clamp(0.0, 1.0)
    }
}

#[inline]
pub fn ease_out_quad(t: f32) -> f32 {
    let t = clamp01(t);
    t * (2.0 - t)
}

#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - clamp01(t);
    1.0 - u * u * u
}

/// Exact sRGB <-> linear-space premultiplied color interpolation from `flux_anim.h`.
#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Premultiplied linear-space sRGB interpolation matching `flux_anim_lerp_color`.
pub fn lerp_color(a: Hsla, b: Hsla, t: f32) -> Hsla {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let c0: Rgba = a.into();
    let c1: Rgba = b.into();
    let la = lerpf(c0.a, c1.a, t);
    let pr = lerpf(srgb_to_linear(c0.r) * c0.a, srgb_to_linear(c1.r) * c1.a, t);
    let pg = lerpf(srgb_to_linear(c0.g) * c0.a, srgb_to_linear(c1.g) * c1.a, t);
    let pb = lerpf(srgb_to_linear(c0.b) * c0.a, srgb_to_linear(c1.b) * c1.a, t);
    let inv = if la > 0.0001 { 1.0 / la } else { 0.0 };
    Hsla::from(Rgba {
        r: linear_to_srgb((pr * inv).clamp(0.0, 1.0)).clamp(0.0, 1.0),
        g: linear_to_srgb((pg * inv).clamp(0.0, 1.0)).clamp(0.0, 1.0),
        b: linear_to_srgb((pb * inv).clamp(0.0, 1.0)).clamp(0.0, 1.0),
        a: la.clamp(0.0, 1.0),
    })
}

/// Evaluate cubic Bezier curve at `x in [0, 1]`, matching `flux_cubic_bezier`.
pub fn cubic_bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let mut t = x;
    for _ in 0..8 {
        let u = 1.0 - t;
        let fx = 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t;
        let err = fx - x;
        if err.abs() < 1e-5 {
            break;
        }
        let dx = 3.0 * u * u * x1 + 6.0 * u * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2);
        if dx.abs() < 1e-5 {
            break;
        }
        t = (t - err / dx).clamp(0.0, 1.0);
    }
    let u = 1.0 - t;
    3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t
}

/// Ported from `flux_motion_exp_in`.
pub fn exp_in(t: f32, exponent: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    if exponent.abs() < 1e-4 {
        return t;
    }
    ((exponent * t).exp() - 1.0) / (exponent.exp() - 1.0)
}

/// Ported from `flux_motion_exp_out`.
pub fn exp_out(t: f32, exponent: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    1.0 - exp_in(1.0 - t, exponent)
}

/// Ported from `flux_motion_seg`.
pub fn motion_seg(elapsed: f64, begin: f64, dur: f64, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if elapsed <= begin {
        return 0.0;
    }
    if dur <= 0.0 || elapsed >= begin + dur {
        return 1.0;
    }
    cubic_bezier(((elapsed - begin) / dur) as f32, x1, y1, x2, y2)
}

/// Easing specification for scalar tweens.
#[derive(Clone, Copy, Debug)]
pub enum Easing {
    OutQuad,
    OutCubic,
    Linear,
    Bezier(f32, f32, f32, f32),
}

impl Easing {
    #[inline]
    pub fn eval(self, t: f32) -> f32 {
        match self {
            Easing::OutQuad => ease_out_quad(t),
            Easing::OutCubic => ease_out_cubic(t),
            Easing::Linear => clamp01(t),
            Easing::Bezier(x1, y1, x2, y2) => cubic_bezier(t, x1, y1, x2, y2),
        }
    }
}

/// Scalar tween ported from `FluxTween` / `FluxMotionTween`.
#[derive(Clone, Debug)]
pub struct MotionTween {
    pub initialized: bool,
    pub active: bool,
    pub start: f32,
    pub current: f32,
    pub target: f32,
    pub start_time: f64,
    pub duration: f64,
    pub easing: Easing,
}

impl Default for MotionTween {
    fn default() -> Self {
        Self {
            initialized: false,
            active: false,
            start: 0.0,
            current: 0.0,
            target: 0.0,
            start_time: 0.0,
            duration: ANIM_NORMAL_SECS,
            easing: Easing::OutQuad,
        }
    }
}

impl MotionTween {
    pub fn set(
        &mut self,
        target: f32,
        now: f64,
        duration: f64,
        curve: (f32, f32, f32, f32),
        animate: bool,
    ) {
        let (x1, y1, x2, y2) = curve;
        self.update(
            target,
            duration,
            now,
            Easing::Bezier(x1, y1, x2, y2),
            animate,
        );
    }

    pub fn step(&mut self, now: f64) -> bool {
        if !self.active {
            return false;
        }
        let elapsed = now - self.start_time;
        if elapsed <= 0.0 {
            self.current = self.start;
            return true;
        }
        if self.duration <= 0.0 || elapsed >= self.duration {
            self.current = self.target;
            self.active = false;
            return false;
        }
        let p = self.easing.eval((elapsed / self.duration) as f32);
        self.current = lerpf(self.start, self.target, p);
        true
    }

    /// Exact port of `flux_tween_update`: updates target on change, advances to `now`, returns `(value, active)`.
    pub fn update(
        &mut self,
        new_target: f32,
        duration: f64,
        now: f64,
        easing: Easing,
        animate: bool,
    ) -> (f32, bool) {
        if !self.initialized || !animate || duration <= 0.0 {
            self.current = new_target;
            self.target = new_target;
            self.start = new_target;
            self.active = false;
            self.initialized = true;
            return (self.current, false);
        }
        if (new_target - self.target).abs() > ANIM_EPS {
            self.start = self.current;
            self.target = new_target;
            self.start_time = now;
            self.duration = duration;
            self.easing = easing;
            self.active = (self.start - self.target).abs() > ANIM_EPS;
            if !self.active {
                self.current = new_target;
            }
        }
        let active = self.step(now);
        (self.current, active)
    }
}

/// Linear-sRGB color tween ported from `FluxColorTween`.
#[derive(Clone, Debug)]
pub struct ColorTween {
    pub initialized: bool,
    pub active: bool,
    pub start: Hsla,
    pub current: Hsla,
    pub target: Hsla,
    pub start_time: f64,
    pub duration: f64,
    pub easing: Easing,
}

impl Default for ColorTween {
    fn default() -> Self {
        Self::new(gpui::transparent_black())
    }
}

impl ColorTween {
    pub fn new(initial: Hsla) -> Self {
        Self {
            initialized: false,
            active: false,
            start: initial,
            current: initial,
            target: initial,
            start_time: 0.0,
            duration: ANIM_FAST_SECS,
            easing: Easing::OutQuad,
        }
    }

    pub fn update(
        &mut self,
        new_target: Hsla,
        duration: f64,
        now: f64,
        easing: Easing,
        animate: bool,
    ) -> (Hsla, bool) {
        if !self.initialized || !animate || duration <= 0.0 {
            self.start = new_target;
            self.current = new_target;
            self.target = new_target;
            self.active = false;
            self.initialized = true;
            return (self.current, false);
        }
        if self.target != new_target {
            self.start = self.current;
            self.target = new_target;
            self.start_time = now;
            self.duration = duration;
            self.easing = easing;
            self.active = self.start != self.target;
            if !self.active {
                self.current = new_target;
            }
        }
        if self.active {
            let elapsed = now - self.start_time;
            if elapsed <= 0.0 {
                self.current = self.start;
            } else if elapsed >= self.duration {
                self.current = self.target;
                self.active = false;
            } else {
                let p = self.easing.eval((elapsed / self.duration) as f32);
                self.current = lerp_color(self.start, self.target, p);
            }
        }
        (self.current, self.active)
    }
}

/// 4-channel state animation matching `FluxRecStateAnim` (`hover`, `press`, `focus`, `check`).
#[derive(Clone, Copy, Debug, Default)]
pub struct StateAnimValues {
    pub hover: f32,
    pub press: f32,
    pub focus: f32,
    pub check: f32,
    pub active: bool,
}

/// Exact port of `vendor/fluxent/src/controls/draw/flux_animated_chevron.c`!
pub mod chevron {
    use super::{cubic_bezier, lerpf};

    pub const NORMAL_OFF: u8 = 0;
    pub const NORMAL_ON: u8 = 1;
    pub const POINTER_OVER_OFF: u8 = 2;
    pub const POINTER_OVER_ON: u8 = 3;
    pub const PRESSED_OFF: u8 = 4;
    pub const PRESSED_ON: u8 = 5;

    pub const DOWN_NORMAL: u8 = 0;
    pub const DOWN_POINTER_OVER: u8 = 1;
    pub const DOWN_PRESSED: u8 = 2;

    #[derive(Clone, Copy)]
    struct Segment {
        from: u8,
        to: u8,
        start: f32,
        end: f32,
    }

    const UP_DOWN_SEGMENTS: &[Segment] = &[
        Segment {
            from: NORMAL_ON,
            to: NORMAL_OFF,
            start: 0.0,
            end: 29.05,
        },
        Segment {
            from: NORMAL_ON,
            to: POINTER_OVER_ON,
            start: 30.05,
            end: 39.05,
        },
        Segment {
            from: NORMAL_ON,
            to: PRESSED_ON,
            start: 40.05,
            end: 49.05,
        },
        Segment {
            from: NORMAL_OFF,
            to: NORMAL_ON,
            start: 50.05,
            end: 79.05,
        },
        Segment {
            from: NORMAL_OFF,
            to: POINTER_OVER_OFF,
            start: 80.05,
            end: 89.05,
        },
        Segment {
            from: NORMAL_OFF,
            to: PRESSED_OFF,
            start: 90.05,
            end: 99.05,
        },
        Segment {
            from: POINTER_OVER_ON,
            to: POINTER_OVER_OFF,
            start: 100.05,
            end: 109.05,
        },
        Segment {
            from: POINTER_OVER_ON,
            to: NORMAL_ON,
            start: 110.05,
            end: 119.05,
        },
        Segment {
            from: POINTER_OVER_ON,
            to: PRESSED_ON,
            start: 120.05,
            end: 129.05,
        },
        Segment {
            from: POINTER_OVER_OFF,
            to: POINTER_OVER_ON,
            start: 130.05,
            end: 139.05,
        },
        Segment {
            from: POINTER_OVER_OFF,
            to: NORMAL_OFF,
            start: 140.05,
            end: 149.05,
        },
        Segment {
            from: POINTER_OVER_OFF,
            to: PRESSED_OFF,
            start: 150.05,
            end: 159.05,
        },
        Segment {
            from: PRESSED_ON,
            to: PRESSED_OFF,
            start: 160.05,
            end: 169.05,
        },
        Segment {
            from: PRESSED_ON,
            to: POINTER_OVER_OFF,
            start: 170.05,
            end: 189.05,
        },
        Segment {
            from: PRESSED_ON,
            to: NORMAL_OFF,
            start: 190.05,
            end: 209.05,
        },
        Segment {
            from: PRESSED_OFF,
            to: PRESSED_ON,
            start: 210.05,
            end: 219.05,
        },
        Segment {
            from: PRESSED_OFF,
            to: POINTER_OVER_ON,
            start: 220.05,
            end: 239.05,
        },
        Segment {
            from: PRESSED_OFF,
            to: NORMAL_ON,
            start: 240.05,
            end: 259.05,
        },
    ];

    const DOWN_SEGMENTS: &[Segment] = &[
        Segment {
            from: DOWN_NORMAL,
            to: DOWN_POINTER_OVER,
            start: 0.0,
            end: 0.0,
        },
        Segment {
            from: DOWN_NORMAL,
            to: DOWN_PRESSED,
            start: 0.0,
            end: 9.05,
        },
        Segment {
            from: DOWN_POINTER_OVER,
            to: DOWN_NORMAL,
            start: 0.0,
            end: 0.0,
        },
        Segment {
            from: DOWN_POINTER_OVER,
            to: DOWN_PRESSED,
            start: 0.0,
            end: 9.05,
        },
        Segment {
            from: DOWN_PRESSED,
            to: DOWN_NORMAL,
            start: 10.05,
            end: 28.05,
        },
        Segment {
            from: DOWN_PRESSED,
            to: DOWN_POINTER_OVER,
            start: 10.05,
            end: 28.05,
        },
    ];

    #[derive(Clone, Copy)]
    enum Ease {
        Hold,
        Arrive,
        AnticipateUp,
        Settle,
        AnticipateDown,
    }

    #[derive(Clone, Copy)]
    struct Key {
        frame: f32,
        x: f32,
        y: f32,
        ease: Ease,
    }

    const ROTATION: &[Key] = &[
        Key {
            frame: 0.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 15.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 25.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 30.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 40.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 50.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 65.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 75.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 80.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 90.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 100.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 109.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 110.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 120.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 130.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 139.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 140.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 150.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 160.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 169.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 170.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 175.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 185.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 190.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 195.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 205.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 210.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 219.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 220.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 225.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 235.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 240.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 245.0,
            x: 0.0,
            y: 0.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 255.0,
            x: 180.0,
            y: 0.0,
            ease: Ease::Arrive,
        },
    ];

    const OFFSET: &[Key] = &[
        Key {
            frame: 0.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 10.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 15.0,
            x: 24.0,
            y: 18.0,
            ease: Ease::AnticipateUp,
        },
        Key {
            frame: 29.0,
            x: 24.171,
            y: 23.923,
            ease: Ease::Settle,
        },
        Key {
            frame: 30.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 40.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 49.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 50.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 60.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 65.0,
            x: 24.0,
            y: 30.0,
            ease: Ease::AnticipateDown,
        },
        Key {
            frame: 79.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Settle,
        },
        Key {
            frame: 90.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 99.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 100.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 120.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 129.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 130.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 150.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 159.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 160.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 169.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 170.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 175.0,
            x: 24.0,
            y: 18.0,
            ease: Ease::AnticipateUp,
        },
        Key {
            frame: 189.0,
            x: 24.171,
            y: 23.923,
            ease: Ease::Settle,
        },
        Key {
            frame: 190.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 195.0,
            x: 24.0,
            y: 18.0,
            ease: Ease::AnticipateUp,
        },
        Key {
            frame: 209.0,
            x: 24.171,
            y: 23.923,
            ease: Ease::Settle,
        },
        Key {
            frame: 210.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 219.0,
            x: 24.0,
            y: 26.0,
            ease: Ease::Arrive,
        },
        Key {
            frame: 220.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 225.0,
            x: 24.0,
            y: 30.0,
            ease: Ease::AnticipateDown,
        },
        Key {
            frame: 239.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Settle,
        },
        Key {
            frame: 240.0,
            x: 24.0,
            y: 22.0,
            ease: Ease::Hold,
        },
        Key {
            frame: 245.0,
            x: 24.0,
            y: 30.0,
            ease: Ease::AnticipateDown,
        },
        Key {
            frame: 259.0,
            x: 24.0,
            y: 24.0,
            ease: Ease::Settle,
        },
    ];

    fn eval_ease(ease: Ease, t: f32) -> f32 {
        match ease {
            Ease::Arrive => cubic_bezier(t, 0.167, 0.167, 0.0, 1.0),
            Ease::AnticipateUp => cubic_bezier(t, 0.85, 0.0, 0.75, 1.0),
            Ease::Settle => cubic_bezier(t, 0.35, 0.0, 0.0, 1.0),
            Ease::AnticipateDown => cubic_bezier(t, 0.85, 0.0, 0.45, 1.0),
            Ease::Hold => 0.0,
        }
    }

    fn sample(keys: &[Key], frame: f32) -> (f32, f32) {
        let mut i = 1;
        while i < keys.len() && frame >= keys[i].frame {
            i += 1;
        }
        let a = keys[i - 1];
        if i == keys.len() {
            return (a.x, a.y);
        }
        let b = keys[i];
        let denom = (b.frame - a.frame).max(1e-4);
        let t = eval_ease(b.ease, ((frame - a.frame) / denom).clamp(0.0, 1.0));
        (lerpf(a.x, b.x, t), lerpf(a.y, b.y, t))
    }

    #[derive(Clone, Debug, Default)]
    pub struct IconPlayback {
        initialized: bool,
        state: u8,
        start_frame: f32,
        end_frame: f32,
        start_time: f64,
        playing: bool,
    }

    impl IconPlayback {
        fn advance(
            &mut self,
            segments: &[Segment],
            state: u8,
            now: f64,
            animate: bool,
        ) -> (f32, bool) {
            if !self.initialized {
                self.initialized = true;
                self.state = state;
                let rest = segments
                    .iter()
                    .find(|s| s.to == state)
                    .map(|s| s.end)
                    .unwrap_or(0.0);
                self.start_frame = rest;
                self.end_frame = rest;
                self.playing = false;
                return (rest, false);
            }
            if state != self.state {
                let seg = segments
                    .iter()
                    .find(|s| s.from == self.state && s.to == state)
                    .or_else(|| segments.iter().find(|s| s.to == state));
                self.state = state;
                if let Some(s) = seg {
                    self.start_frame = s.start;
                    self.end_frame = s.end;
                    self.start_time = now;
                    self.playing = animate && (s.end - s.start).abs() > 0.01;
                } else {
                    self.playing = false;
                }
            }
            if !animate || !self.playing {
                self.playing = false;
                return (self.end_frame, false);
            }
            let elapsed_frames = ((now - self.start_time) * 60.0) as f32;
            let span = (self.end_frame - self.start_frame).abs();
            if elapsed_frames >= span {
                self.playing = false;
                return (self.end_frame, false);
            }
            let dir = if self.end_frame >= self.start_frame {
                1.0
            } else {
                -1.0
            };
            (self.start_frame + dir * elapsed_frames, true)
        }

        pub fn up_down_frame(&mut self, state: u8, now: f64, animate: bool) -> (f32, bool) {
            self.advance(UP_DOWN_SEGMENTS, state, now, animate)
        }

        pub fn down_frame(&mut self, state: u8, now: f64, animate: bool) -> (f32, bool) {
            self.advance(DOWN_SEGMENTS, state, now, animate)
        }
    }

    /// Compute the 3 rotated/offset vertices of the WinUI 3 animated chevron at `frame`.
    pub fn up_down_points(frame: f32, cx: f32, cy: f32, scale: f32) -> [(f32, f32); 3] {
        const BASE: [(f32, f32); 3] = [(-3.543, -1.793), (0.02, 1.707), (3.489, -1.715)];
        let (px, py) = sample(OFFSET, frame);
        let angle = sample(ROTATION, frame).0 * (std::f32::consts::PI / 180.0);
        let (sn, cs) = angle.sin_cos();
        let ox = (px - 24.0) * 0.25 * scale;
        let oy = (py - 24.0) * 0.25 * scale;
        [
            (
                cx + (BASE[0].0 * cs - BASE[0].1 * sn) * scale + ox,
                cy + (BASE[0].0 * sn + BASE[0].1 * cs) * scale + oy,
            ),
            (
                cx + (BASE[1].0 * cs - BASE[1].1 * sn) * scale + ox,
                cy + (BASE[1].0 * sn + BASE[1].1 * cs) * scale + oy,
            ),
            (
                cx + (BASE[2].0 * cs - BASE[2].1 * sn) * scale + ox,
                cy + (BASE[2].0 * sn + BASE[2].1 * cs) * scale + oy,
            ),
        ]
    }

    /// Exact ComboBox chevron vertical bounce offset from `flux_animated_chevron.c`.
    pub fn down_bounce_offset(frame: f32) -> f32 {
        let raw = if frame < 10.0 {
            let t = (frame / 9.0).min(1.0);
            7.5 * cubic_bezier(t, 0.167, 0.167, 0.65, 1.0)
        } else if frame < 15.0 {
            let t = (frame - 10.0) / 5.0;
            7.5 - 10.5 * cubic_bezier(t, 0.55, 0.0, 0.75, 1.0)
        } else {
            -3.0 + 3.0 * cubic_bezier(((frame - 15.0) / 14.0).clamp(0.0, 1.0), 0.35, 0.0, 0.0, 1.0)
        };
        raw * 0.25
    }
}

/// Per-control cached animation state matching `FluxCacheEntry`.
#[derive(Clone, Debug, Default)]
pub struct ControlAnimCache {
    pub hovered: bool,
    pub pressed: bool,
    pub hover: MotionTween,
    pub press: MotionTween,
    pub focus: MotionTween,
    pub check: MotionTween,
    pub color: ColorTween,
    pub check_trim: MotionTween,
    pub slider_scale: MotionTween,
    pub progress: MotionTween,
    pub scalar: MotionTween,
    pub visual_state: u32,
    pub prev_visual_state: u32,
    pub visual_state_since: f64,
    pub visual_state_init: bool,
    pub chevron: chevron::IconPlayback,
    pub exp_expansion: f32,
    pub exp_expansion_init: bool,
    pub exp_expansion_last_time: f64,
    pub drag_origin: f32,
    pub drag_start_value: f32,
    pub caret_blink_initialized: bool,
    pub caret_blink_epoch: f64,
    pub caret_blink_index: usize,
    pub caret_blink_timer_scheduled: bool,
}

/// Exact port of `flux_nav_view.c` elastic stretch-and-snap indicator pill (`NAV_IND_MS = 600ms`).
/// Tracks exact pixel `y` coordinates + `selected_id` so separators, headers, and group expand/collapse
/// never drift the pill away from the selected row.
#[derive(Clone, Debug, Default)]
pub struct NavIndicatorAnim {
    pub initialized: bool,
    pub current_id: usize,
    pub current_y: f32,
    pub prev_y: f32,
    pub start_time: f64,
    pub active: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct NavIndicatorVisual {
    /// Exact top offset in pixels inside the nav items container.
    pub top_px: f32,
    /// Stretched length of the 3px accent pill in pixels.
    pub length_px: f32,
    pub active: bool,
}

impl NavIndicatorAnim {
    pub const DURATION: f64 = 0.600;

    pub fn reset(&mut self) {
        self.initialized = false;
        self.active = false;
    }

    pub fn update(
        &mut self,
        selected_id: usize,
        target_pill_top: f32,
        pill_len: f32,
        now: f64,
        animate: bool,
    ) -> NavIndicatorVisual {
        if !self.initialized || !animate {
            self.initialized = true;
            self.current_id = selected_id;
            self.current_y = target_pill_top;
            self.prev_y = target_pill_top;
            self.active = false;
            return NavIndicatorVisual {
                top_px: target_pill_top,
                length_px: pill_len,
                active: false,
            };
        }

        if selected_id != self.current_id {
            // Capture current visual top if interrupted mid-flight
            let start_y = if self.active {
                self.sample_bounds(pill_len, now).0
            } else {
                self.current_y
            };
            self.prev_y = start_y;
            self.current_id = selected_id;
            self.current_y = target_pill_top;
            self.start_time = now;
            self.active = (self.current_y - self.prev_y).abs() > 0.5;
        } else if (target_pill_top - self.current_y).abs() > 0.5 {
            // Same item shifted because an ancestor group expanded/collapsed: snap cleanly without bogus stretch.
            self.current_y = target_pill_top;
            self.prev_y = target_pill_top;
            self.active = false;
        }

        if !self.active {
            return NavIndicatorVisual {
                top_px: self.current_y,
                length_px: pill_len,
                active: false,
            };
        }

        let elapsed = now - self.start_time;
        if elapsed >= Self::DURATION {
            self.active = false;
            return NavIndicatorVisual {
                top_px: self.current_y,
                length_px: pill_len,
                active: false,
            };
        }

        let (top_px, bottom_px) = self.sample_bounds(pill_len, now);
        NavIndicatorVisual {
            top_px,
            length_px: (bottom_px - top_px).max(pill_len),
            active: true,
        }
    }

    fn sample_bounds(&self, pill_len: f32, now: f64) -> (f32, f32) {
        // Exact WinUI 3 elastic stretch-and-snap formula from `flux_nav_view.c::nav_same_level_frame`:
        let t = ((now - self.start_time) / Self::DURATION).clamp(0.0, 1.0) as f32;
        let stretch = 1.0 / 3.0;
        let forward = self.current_y >= self.prev_y;

        let first = cubic_bezier((t / stretch).min(1.0), 0.9, 0.1, 1.0, 0.2);
        let second = cubic_bezier(
            ((t - stretch) / (1.0 - stretch)).max(0.0),
            0.1,
            0.9,
            0.2,
            1.0,
        );

        if forward {
            let lead = lerpf(self.prev_y + pill_len, self.current_y + pill_len, first);
            let trail = lerpf(self.prev_y, self.current_y, second);
            (trail, lead)
        } else {
            let lead = lerpf(self.prev_y, self.current_y, first);
            let trail = lerpf(self.prev_y + pill_len, self.current_y + pill_len, second);
            (lead, trail)
        }
    }
}

/// Indicator placement matching `FluxNavItemPlace` (`flux_nav_view_data.h:62-67`) plus
/// separate tracking for Left main list vs Footer so cross-container stretches work cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavIndicatorPlace {
    Left,
    Footer,
    Top,
}

/// Real laid-out pill anchor collected during GPUI prepaint, matching `FluxNavIndicator`
/// (`flux_nav_view.c::nav_indicator_at`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavIndicatorAnchor {
    pub item_id: usize,
    pub place: NavIndicatorPlace,
    /// Exact window-space logical pixel top-left of the pill (from GPUI `prepaint` bounds).
    pub x: f32,
    pub y: f32,
    /// Pill extent along the primary axis (`16.0` vertical for Left/Footer, `16.0` horizontal for Top).
    pub extent: f32,
}

/// Per-item indicator transform matching `FluxNavIndicatorFrame`
/// (`flux_nav_view_data.h:103-109` & `flux_nav_view.c::flux_nav_indicator_frame`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NavIndicatorFrame {
    pub scale: f32,
    pub offset: f32,
    pub opacity: f32,
    pub horizontal: bool,
    pub visible: bool,
}

/// Adapted from `vendor/fluxent/src/controls/behavior/flux_nav_view.c` layout-driven
/// indicator tracker (`nav_indicator_tick`, `nav_indicator_transition`,
/// `nav_same_level_frame`, `nav_cross_level_frame`).
///
/// Instead of estimating row `y` positions by summing hardcoded heights (which drifts on
/// fractional DPI scales like 125%/150% due to Taffy pixel snapping), each item records its
/// actual laid-out `Bounds` during `prepaint` and paints its own pill in `paint`.
#[derive(Clone, Debug, Default)]
pub struct NavIndicatorTracker {
    pub indicator: Option<NavIndicatorAnchor>,
    pub outgoing: Option<NavIndicatorAnchor>,
    pub active: bool,
    pub start_time: f64,
    pub same_level: bool,
    pub travel: f32,
    pub down: bool,
    pub mode_tag: Option<u8>,

    pub frame_seq: u64,
    pub resolved_seq: u64,
    /// Both row canvases must sample the same instant, especially at peak stretch.
    pub frame_time: f64,
    pub frame_selected: Option<usize>,
    pub frame_horizontal: bool,
    pub frame_anchors: Vec<NavIndicatorAnchor>,
}

impl NavIndicatorTracker {
    pub const DURATION: f64 = 0.600;

    pub fn reset(&mut self) {
        self.indicator = None;
        self.outgoing = None;
        self.active = false;
        self.same_level = false;
        self.travel = 0.0;
        self.down = false;
    }

    pub fn begin_frame(&mut self, mode_tag: u8, selected: Option<usize>, horizontal: bool) {
        if self.mode_tag != Some(mode_tag) {
            self.mode_tag = Some(mode_tag);
            self.reset();
        }
        self.frame_seq = self.frame_seq.wrapping_add(1);
        self.frame_selected = selected;
        self.frame_horizontal = horizontal;
        self.frame_anchors.clear();
    }

    pub fn record_anchor(&mut self, anchor: NavIndicatorAnchor) {
        self.frame_anchors.push(anchor);
    }

    fn current_anchor(&self, old: NavIndicatorAnchor) -> NavIndicatorAnchor {
        self.frame_anchors
            .iter()
            .copied()
            .find(|a| a.item_id == old.item_id && a.place == old.place)
            .unwrap_or(old)
    }

    /// Resolve the transition state once per frame after all items have prepainted.
    /// Mirrors `flux_nav_view.c::nav_indicator_tick` & `nav_indicator_transition`.
    pub fn resolve_frame(&mut self, now: f64, animate: bool) {
        if self.resolved_seq == self.frame_seq {
            return;
        }
        self.resolved_seq = self.frame_seq;
        self.frame_time = now;

        if self.active && (now - self.start_time) >= Self::DURATION {
            self.active = false;
            self.outgoing = None;
        }

        let next = self.frame_selected.and_then(|sel| {
            self.frame_anchors
                .iter()
                .copied()
                .find(|a| a.item_id == sel)
        });

        let prev = self.indicator.map(|old| self.current_anchor(old));

        let same = match (prev, next) {
            (Some(a), Some(b)) => a.item_id == b.item_id && a.place == b.place,
            (None, None) => true,
            _ => false,
        };

        if !same {
            self.active = false;
            self.outgoing = None;
            if animate {
                if let (Some(p), Some(n)) = (prev, next) {
                    let dx = n.x - p.x;
                    let dy = n.y - p.y;
                    let top = self.frame_horizontal;
                    let same_level = if top { dy.abs() < 0.5 } else { dx.abs() < 0.5 };
                    let travel = if top { dx } else { dy };
                    if travel.abs() > 0.5 || !same_level {
                        self.outgoing = Some(p);
                        self.same_level = same_level;
                        self.travel = travel;
                        self.down = dy > 0.0;
                        self.start_time = now;
                        self.active = true;
                    }
                }
            }
        }

        self.indicator = next;
    }

    /// Sample the indicator transform for a single item (`flux_nav_view.c::flux_nav_indicator_frame`).
    pub fn sample_item(
        &self,
        item_id: usize,
        place: NavIndicatorPlace,
        now: f64,
    ) -> NavIndicatorFrame {
        let incoming = self
            .indicator
            .is_some_and(|a| a.item_id == item_id && a.place == place);
        let horizontal = place == NavIndicatorPlace::Top;

        if !self.active {
            if !incoming {
                return NavIndicatorFrame::default();
            }
            return NavIndicatorFrame {
                scale: 1.0,
                offset: 0.0,
                opacity: 1.0,
                horizontal,
                visible: true,
            };
        }

        let outgoing = self
            .outgoing
            .is_some_and(|a| a.item_id == item_id && a.place == place);
        if !incoming && !outgoing {
            return NavIndicatorFrame::default();
        }

        let t = ((now - self.start_time) / Self::DURATION).clamp(0.0, 1.0) as f32;
        if self.same_level {
            self.same_level_frame(outgoing, t)
        } else {
            self.cross_level_frame(outgoing, t)
        }
    }

    fn same_level_frame(&self, outgoing: bool, t: f32) -> NavIndicatorFrame {
        // Keep the original stretch distance, but express the shared trajectory relative
        // to each canvas's live origin. Collapsing a group can move the outgoing row
        // hundreds of pixels before the stretch finishes.
        let horizontal = self.frame_horizontal;
        let begin = self.outgoing.map_or(16.0, |a| a.extent).max(1.0);
        let end = self.indicator.map_or(16.0, |a| a.extent).max(1.0);
        let dimension = if outgoing { begin } else { end };
        let begin_scale = begin / dimension;
        let end_scale = end / dimension;
        let travel = self.travel;
        let to = match (outgoing, self.outgoing, self.indicator) {
            (true, Some(old), Some(target)) => {
                let row = self.current_anchor(old);
                if horizontal {
                    target.x - row.x
                } else {
                    target.y - row.y
                }
            }
            _ => 0.0,
        };
        let from = to - travel;
        let forward = travel > 0.0;

        let stretch = 1.0_f32 / 3.0;
        let peak = travel.abs() / dimension + if forward { end_scale } else { begin_scale };
        let fade = cubic_bezier(
            ((t - stretch) / (1.0 - stretch)).max(0.0),
            0.1,
            0.9,
            0.2,
            1.0,
        );
        let first = cubic_bezier((t / stretch).min(1.0), 0.9, 0.1, 1.0, 0.2);
        let scale = begin_scale + (peak - begin_scale) * first + (end_scale - peak) * fade;

        let start = if forward {
            from
        } else {
            from + dimension * (begin_scale - 1.0)
        };
        let finish = if forward {
            to + dimension * (end_scale - 1.0)
        } else {
            to
        };
        let in_first_phase = t < stretch;
        let position = if in_first_phase { start } else { finish };
        let pivot = if in_first_phase != forward {
            dimension
        } else {
            0.0
        };
        let opacity = if outgoing { 1.0 - fade } else { 1.0 };

        NavIndicatorFrame {
            scale,
            offset: position + pivot * (1.0 - scale),
            opacity,
            horizontal,
            visible: scale > 0.0 && opacity > 0.0,
        }
    }

    fn cross_level_frame(&self, outgoing: bool, t: f32) -> NavIndicatorFrame {
        // Exact port of `flux_nav_view.c::nav_cross_level_frame`
        let anchor = if outgoing {
            self.outgoing
        } else {
            self.indicator
        };
        let horizontal = anchor.is_some_and(|a| a.place == NavIndicatorPlace::Top);
        let progress = cubic_bezier(t, 0.41, 0.52, 0.0, 0.94);
        let scale = if outgoing { 1.0 - progress } else { progress };
        let end_pivot = !horizontal && (outgoing == self.down);
        let pivot = anchor.map_or(16.0, |a| a.extent);

        NavIndicatorFrame {
            scale,
            offset: if end_pivot {
                pivot * (1.0 - scale)
            } else {
                0.0
            },
            opacity: 1.0,
            horizontal,
            visible: scale > 0.001,
        }
    }
}

/// Exact port of `flux_motion_implicit.c` (mid-flight retargetable implicit property transitions).
#[derive(Clone, Debug)]
pub struct ImplicitTarget {
    pub opacity: f32,
    pub tx: f32,
    pub ty: f32,
    pub sx: f32,
    pub sy: f32,
    pub rotation: f32,
    pub background: Hsla,
    pub border_color: Hsla,
    pub corner_radius: f32,
}

#[derive(Clone, Debug)]
pub struct ImplicitValues {
    pub opacity: f32,
    pub tx: f32,
    pub ty: f32,
    pub sx: f32,
    pub sy: f32,
    pub rotation: f32,
    pub background: Hsla,
    pub border_color: Hsla,
    pub corner_radius: f32,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ImplicitMotionState {
    pub opacity: MotionTween,
    pub tx: MotionTween,
    pub ty: MotionTween,
    pub sx: MotionTween,
    pub sy: MotionTween,
    pub rotation: MotionTween,
    pub corner_radius: MotionTween,
    pub background: ColorTween,
    pub border_color: ColorTween,
}

impl ImplicitMotionState {
    pub const SCALAR_DUR: f64 = 0.30;
    pub const TRANSFORM_DUR: f64 = 0.30;
    pub const BRUSH_DUR: f64 = 0.15;

    pub fn update(
        &mut self,
        target: &ImplicitTarget,
        mask: u32,
        now: f64,
        animate: bool,
    ) -> ImplicitValues {
        let ease = Easing::Bezier(0.8, 0.0, 0.2, 1.0);
        let (op, a0) = self.opacity.update(
            target.opacity,
            Self::SCALAR_DUR,
            now,
            ease,
            animate && (mask & prop_mask::OPACITY) != 0,
        );
        let (tx, a1) = self.tx.update(
            target.tx,
            Self::TRANSFORM_DUR,
            now,
            ease,
            animate && (mask & prop_mask::TRANSLATE_X) != 0,
        );
        let (ty, a2) = self.ty.update(
            target.ty,
            Self::TRANSFORM_DUR,
            now,
            ease,
            animate && (mask & prop_mask::TRANSLATE_Y) != 0,
        );
        let (sx, a3) = self.sx.update(
            target.sx,
            Self::TRANSFORM_DUR,
            now,
            ease,
            animate && (mask & prop_mask::SCALE_X) != 0,
        );
        let (sy, a4) = self.sy.update(
            target.sy,
            Self::TRANSFORM_DUR,
            now,
            ease,
            animate && (mask & prop_mask::SCALE_Y) != 0,
        );
        let (rot, a5) = self.rotation.update(
            target.rotation,
            Self::SCALAR_DUR,
            now,
            ease,
            animate && (mask & prop_mask::ROTATION) != 0,
        );
        let (rad, a6) = self.corner_radius.update(
            target.corner_radius,
            Self::BRUSH_DUR,
            now,
            ease,
            animate && (mask & prop_mask::CORNER_RADIUS) != 0,
        );
        let (bg, a7) = self.background.update(
            target.background,
            Self::BRUSH_DUR,
            now,
            Easing::Linear,
            animate && (mask & prop_mask::BACKGROUND) != 0,
        );
        let (bc, a8) = self.border_color.update(
            target.border_color,
            Self::BRUSH_DUR,
            now,
            Easing::Linear,
            animate && (mask & prop_mask::BORDER_COLOR) != 0,
        );
        ImplicitValues {
            opacity: op,
            tx,
            ty,
            sx,
            sy,
            rotation: rot,
            background: bg,
            border_color: bc,
            corner_radius: rad,
            active: a0 || a1 || a2 || a3 || a4 || a5 || a6 || a7 || a8,
        }
    }
}

/// Exact port of `flux_motion_frame.c` (all 6 WinUI 3 Frame NavigationTransitionInfo kinds & Back direction).
#[derive(Clone, Copy, Debug)]
pub struct FramePose {
    pub opacity: f32,
    pub tx: f32,
    pub ty: f32,
    pub scale: f32,
}

impl Default for FramePose {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            tx: 0.0,
            ty: 0.0,
            scale: 1.0,
        }
    }
}

pub fn frame_duration_for(kind: NavTransitionKind, outgoing: bool, is_back: bool) -> f64 {
    match kind {
        NavTransitionKind::Suppress => 0.0,
        NavTransitionKind::DrillIn => {
            if outgoing {
                0.10
            } else if is_back {
                0.333
            } else {
                0.783
            }
        }
        NavTransitionKind::SlideBottom => {
            if outgoing || is_back {
                0.25
            } else {
                0.60
            }
        }
        NavTransitionKind::Entrance
        | NavTransitionKind::SlideRight
        | NavTransitionKind::SlideLeft => {
            if outgoing {
                0.15
            } else {
                0.45
            }
        }
    }
}

pub fn eval_frame_pose(
    kind: NavTransitionKind,
    outgoing: bool,
    is_back: bool,
    el: f64,
) -> FramePose {
    let mut pose = FramePose::default();
    match kind {
        NavTransitionKind::Suppress => {}
        NavTransitionKind::Entrance => {
            if outgoing && !is_back {
                pose.opacity = 1.0 - motion_seg(el, 0.0, 0.15, 0.7, 0.0, 1.0, 0.5);
            } else if !outgoing && !is_back {
                pose.opacity = if el >= 0.15 { 1.0 } else { 0.0 };
                pose.ty = 140.0 * (1.0 - motion_seg(el, 0.15, 0.30, 0.1, 0.9, 0.2, 1.0));
            } else if outgoing && is_back {
                pose.opacity = if el >= 0.15 { 0.0 } else { 1.0 };
                pose.ty = 140.0 * motion_seg(el, 0.0, 0.15, 0.7, 0.0, 1.0, 0.5);
            } else {
                pose.opacity = if el < 0.15 {
                    0.0
                } else {
                    motion_seg(el, 0.15, 0.30, 0.1, 0.9, 0.2, 1.0)
                };
            }
        }
        NavTransitionKind::SlideRight | NavTransitionKind::SlideLeft => {
            let dir = if kind == NavTransitionKind::SlideLeft {
                -1.0
            } else {
                1.0
            };
            pose.opacity = if outgoing {
                if el < 0.15 { 1.0 } else { 0.0 }
            } else if el >= 0.15 {
                1.0
            } else {
                0.0
            };
            if outgoing && !is_back {
                pose.tx = -dir * 150.0 * motion_seg(el, 0.0, 0.15, 0.7, 0.0, 1.0, 0.5);
            } else if !outgoing && !is_back {
                pose.tx = dir * 200.0 * (1.0 - motion_seg(el, 0.15, 0.30, 0.1, 0.9, 0.2, 1.0));
            } else if outgoing && is_back {
                pose.tx = dir * 200.0 * motion_seg(el, 0.0, 0.15, 0.7, 0.0, 1.0, 0.5);
            } else {
                pose.tx = -dir * 150.0 * (1.0 - motion_seg(el, 0.15, 0.30, 0.1, 0.9, 0.2, 1.0));
            }
        }
        NavTransitionKind::SlideBottom => {
            pose.opacity = if outgoing {
                if el < 0.25 { 1.0 } else { 0.0 }
            } else if el >= 0.25 {
                1.0
            } else {
                0.0
            };
            if !outgoing && !is_back {
                let t = clamp01(((el - 0.25) / 0.35) as f32);
                pose.ty = 200.0 * (1.0 - exp_out(t, 6.0));
            } else if outgoing && is_back {
                let t = clamp01((el / 0.60) as f32);
                pose.ty = 200.0 * exp_in(t, 6.0);
            }
        }
        NavTransitionKind::DrillIn => {
            if outgoing && !is_back {
                pose.opacity = 1.0 - motion_seg(el, 0.0, 0.10, 0.17, 0.17, 0.0, 1.0);
                pose.scale = lerpf(1.0, 1.04, motion_seg(el, 0.0, 0.10, 0.1, 0.9, 0.2, 1.0));
            } else if !outgoing && !is_back {
                pose.opacity = motion_seg(el, 0.0, 0.333, 0.17, 0.17, 0.0, 1.0);
                pose.scale = lerpf(0.94, 1.0, motion_seg(el, 0.0, 0.783, 0.1, 0.9, 0.2, 1.0));
            } else if outgoing && is_back {
                pose.opacity = 1.0 - motion_seg(el, 0.0, 0.10, 0.17, 0.17, 0.0, 1.0);
                pose.scale = lerpf(1.0, 0.96, motion_seg(el, 0.0, 0.10, 0.1, 0.9, 0.2, 1.0));
            } else {
                pose.opacity = motion_seg(el, 0.0, 0.333, 0.17, 0.17, 0.0, 1.0);
                pose.scale = lerpf(1.06, 1.0, motion_seg(el, 0.0, 0.333, 0.12, 0.0, 0.0, 1.0));
            }
        }
    }
    pose
}

#[derive(Clone, Debug, Default)]
pub struct FrameTransitionState {
    pub initialized: bool,
    pub current_key: u64,
    pub current_back: bool,
    pub outgoing_key: Option<u64>,
    pub outgoing_back: bool,
    pub kind: NavTransitionKind,
    pub is_back: bool,
    pub start_time: f64,
    pub in_dur: f64,
    pub out_dur: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct FrameTransitionSample {
    pub incoming: FramePose,
    pub outgoing: Option<(u64, FramePose)>,
    pub outgoing_back: bool,
    pub active: bool,
}

impl FrameTransitionState {
    pub fn update(
        &mut self,
        page_key: u64,
        kind: NavTransitionKind,
        is_back: bool,
        now: f64,
        animate: bool,
    ) -> FrameTransitionSample {
        if !self.initialized {
            self.initialized = true;
            self.current_key = page_key;
            self.current_back = is_back;
            self.outgoing_key = None;
            self.outgoing_back = is_back;
            return FrameTransitionSample {
                incoming: FramePose::default(),
                outgoing: None,
                outgoing_back: is_back,
                active: false,
            };
        }

        if page_key != self.current_key {
            let prev = self.current_key;
            let prev_back = self.current_back;
            self.current_key = page_key;
            self.current_back = is_back;
            if animate && kind != NavTransitionKind::Suppress {
                self.outgoing_key = Some(prev);
                self.outgoing_back = prev_back;
                self.kind = kind;
                self.is_back = is_back;
                self.start_time = now;
                self.in_dur = frame_duration_for(kind, false, is_back);
                self.out_dur = frame_duration_for(kind, true, is_back);
            } else {
                self.outgoing_key = None;
                self.in_dur = 0.0;
                self.out_dur = 0.0;
            }
        }

        if !animate {
            self.outgoing_key = None;
            self.in_dur = 0.0;
            self.out_dur = 0.0;
            return FrameTransitionSample {
                incoming: FramePose::default(),
                outgoing: None,
                outgoing_back: self.outgoing_back,
                active: false,
            };
        }

        let el = (now - self.start_time).max(0.0);
        let in_active = self.in_dur > 0.0 && el < self.in_dur;
        let out_active = self.outgoing_key.is_some() && self.out_dur > 0.0 && el < self.out_dur;

        let incoming = if in_active {
            eval_frame_pose(self.kind, false, self.is_back, el)
        } else {
            self.in_dur = 0.0;
            FramePose::default()
        };

        let outgoing = if out_active {
            self.outgoing_key
                .map(|k| (k, eval_frame_pose(self.kind, true, self.is_back, el)))
        } else {
            self.outgoing_key = None;
            self.out_dur = 0.0;
            None
        };

        FrameTransitionSample {
            incoming,
            outgoing,
            outgoing_back: self.outgoing_back,
            active: in_active || out_active,
        }
    }
}

/// Exact port of `flux_motion_connected.c` (Gravity parabolic dip + dynamic elevation shadow, Direct, Basic).
#[derive(Clone, Copy, Debug)]
pub struct ConnectedRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Interpolated pose for a coordinated element flying alongside a connected hero,
/// matching `flux_motion_connected.c::resolve_flight_coords` + `collect_coords_for_flight`.
#[derive(Clone, Copy, Debug)]
pub struct ConnectedCoordPose {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ConnectedFlightSample {
    pub rect: ConnectedRect,
    pub shadow_rect: ConnectedRect,
    pub shadow_z: f32,
    pub progress: f32,
    pub linear_progress: f32,
    pub src: ConnectedRect,
    pub dst: ConnectedRect,
    pub active: bool,
}

impl ConnectedFlightSample {
    /// Compute the exact coordinated-element pose for a target rect `coord_dst`,
    /// ported 1:1 from `flux_motion_connected.c::resolve_flight_coords` & `collect_coords_for_flight`.
    pub fn coord_pose(&self, coord_dst: ConnectedRect) -> ConnectedCoordPose {
        if !self.active
            || self.dst.w <= 0.0
            || self.dst.h <= 0.0
            || coord_dst.w <= 0.0
            || coord_dst.h <= 0.0
        {
            return ConnectedCoordPose {
                x: coord_dst.x,
                y: coord_dst.y,
                scale_x: 1.0,
                scale_y: 1.0,
                opacity: 1.0,
            };
        }
        let sx = self.src.w / self.dst.w;
        let sy = self.src.h / self.dst.h;
        let start_x = self.src.x + (coord_dst.x - self.dst.x) * sx;
        let start_y = self.src.y + (coord_dst.y - self.dst.y) * sy;
        let start_w = coord_dst.w * sx;
        let start_h = coord_dst.h * sy;
        let p = self.progress;
        ConnectedCoordPose {
            x: lerpf(start_x, coord_dst.x, p),
            y: lerpf(start_y, coord_dst.y, p),
            scale_x: lerpf(start_w / coord_dst.w, 1.0, p),
            scale_y: lerpf(start_h / coord_dst.h, 1.0, p),
            opacity: p,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ConnectedFlightState {
    pub initialized: bool,
    pub expanded: bool,
    pub kind: ConnectedKind,
    pub src: Option<ConnectedRect>,
    pub dst: Option<ConnectedRect>,
    pub start_time: f64,
    pub duration: f64,
    pub active: bool,
}

impl ConnectedFlightState {
    pub fn update(
        &mut self,
        expanded: bool,
        kind: ConnectedKind,
        thumb_rect: ConnectedRect,
        detail_rect: ConnectedRect,
        now: f64,
        animate: bool,
    ) -> ConnectedFlightSample {
        let target = if expanded { detail_rect } else { thumb_rect };
        if !self.initialized || !animate {
            self.initialized = true;
            self.expanded = expanded;
            self.active = false;
            return ConnectedFlightSample {
                rect: target,
                shadow_rect: target,
                shadow_z: 0.0,
                progress: 1.0,
                linear_progress: 1.0,
                src: target,
                dst: target,
                active: false,
            };
        }

        if expanded != self.expanded {
            let cur_rect = if self.active {
                self.sample_rect(now).rect
            } else if self.expanded {
                detail_rect
            } else {
                thumb_rect
            };
            self.expanded = expanded;
            self.kind = kind;
            self.src = Some(cur_rect);
            self.dst = Some(target);
            self.start_time = now;
            self.duration = if kind == ConnectedKind::Direct {
                0.20
            } else {
                0.30
            };
            self.active = true;
        }

        if !self.active {
            return ConnectedFlightSample {
                rect: target,
                shadow_rect: target,
                shadow_z: 0.0,
                progress: 1.0,
                linear_progress: 1.0,
                src: target,
                dst: target,
                active: false,
            };
        }

        self.sample_rect(now)
    }

    fn sample_rect(&mut self, now: f64) -> ConnectedFlightSample {
        let src = self.src.unwrap_or(ConnectedRect {
            x: 0.0,
            y: 0.0,
            w: 96.0,
            h: 64.0,
        });
        let dst = self.dst.unwrap_or(src);
        let el = now - self.start_time;
        if el >= self.duration || self.duration <= 0.0 {
            self.active = false;
            return ConnectedFlightSample {
                rect: dst,
                shadow_rect: dst,
                shadow_z: 0.0,
                progress: 1.0,
                linear_progress: 1.0,
                src,
                dst,
                active: false,
            };
        }
        let lin = clamp01((el / self.duration) as f32);
        let p = if self.kind == ConnectedKind::Direct {
            cubic_bezier(lin, 0.1, 0.9, 0.2, 1.0)
        } else {
            cubic_bezier(lin, 0.8, 0.0, 0.2, 1.0)
        };

        // Exact `eval_gravity_dip` + `uniform_scale` check from `flux_motion_connected.c:50-69, 331`.
        let uniform_scale = (src.w - dst.w).abs() < 1.0 && (src.h - dst.h).abs() < 1.0;
        let (dip_y, dip_z, dip_s) = if self.kind == ConnectedKind::Gravity {
            let t_peak = 0.66;
            let arc = if lin <= t_peak {
                cubic_bezier(lin / t_peak, 0.35, 0.0, 0.55, 1.0)
            } else {
                1.0 - cubic_bezier((lin - t_peak) / (1.0 - t_peak), 0.45, 0.0, 0.55, 1.0)
            };
            let s = if uniform_scale { 1.0 + 0.1 * arc } else { 1.0 };
            (80.0 * arc, 32.0 * arc, s)
        } else {
            (0.0, 0.0, 1.0)
        };

        let base_w = lerpf(src.w, dst.w, p);
        let base_h = lerpf(src.h, dst.h, p);
        let cur_w = base_w * dip_s;
        let cur_h = base_h * dip_s;
        let cur_x = lerpf(src.x, dst.x, p);
        let cur_y = lerpf(src.y, dst.y, p) + dip_y;
        let sh_x = cur_x - (cur_w - base_w) * 0.5;
        let sh_y = cur_y - (cur_h - base_h) * 0.5;

        ConnectedFlightSample {
            rect: ConnectedRect {
                x: cur_x,
                y: cur_y,
                w: cur_w,
                h: cur_h,
            },
            shadow_rect: ConnectedRect {
                x: sh_x,
                y: sh_y,
                w: cur_w,
                h: cur_h,
            },
            shadow_z: dip_z,
            progress: p,
            linear_progress: lin,
            src,
            dst,
            active: true,
        }
    }
}

/// Measured item box relative to the list container, used for 2D reorder delta & ghost placement.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThemeItemLayout {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Exact port of `flux_motion_lifecycle.c` (Enter/Exit PVL stagger, Retiring ghosts, Reorder delta glide).
#[derive(Clone, Debug)]
pub struct ThemeItemVisual {
    pub id: i32,
    pub opacity: f32,
    pub tx: f32,
    pub ty: f32,
    pub retiring: bool,
    pub ghost_rect: Option<ThemeItemLayout>,
}

#[derive(Clone, Debug)]
struct ThemeItemAnim {
    start_time: f64,
    delay: f64,
    duration: f64,
    from_x: f32,
    from_y: f32,
    reorder: bool,
}

#[derive(Clone, Debug)]
struct ThemeRetiringGhost {
    id: i32,
    anim: ThemeItemAnim,
    rect: Option<ThemeItemLayout>,
}

#[derive(Clone, Debug, Default)]
pub struct ThemeTransitionListState {
    known_slots: HashMap<i32, usize>,
    item_layouts: HashMap<i32, ThemeItemLayout>,
    container_origin: (f32, f32),
    container_width: f32,
    anims: HashMap<i32, ThemeItemAnim>,
    retiring: Vec<ThemeRetiringGhost>,
}

impl ThemeTransitionListState {
    fn stagger_delay(idx: usize) -> f64 {
        // PVL stagger matching `flux_theme_anim.c::flux_themeanim_stagger_delay`:
        // 40ms base, 0.85 reduction factor, 240ms cap.
        let mut step = 40.0_f64;
        let mut total = step;
        for _ in 0..idx {
            step *= 0.85;
            total += step;
        }
        total.min(240.0) / 1000.0
    }

    /// Exact port of `flux_motion_lifecycle.c::reorder_remaining_offset`.
    fn reorder_remaining_offset(a: &ThemeItemAnim, now: f64) -> (f32, f32) {
        if !a.reorder {
            return (0.0, 0.0);
        }
        let el = now - a.start_time - a.delay;
        if el >= a.duration {
            return (0.0, 0.0);
        }
        let p = if el <= 0.0 {
            0.0
        } else {
            cubic_bezier((el / a.duration) as f32, 0.1, 0.9, 0.2, 1.0)
        };
        let scale = 1.0 - p;
        (a.from_x * scale, a.from_y * scale)
    }

    pub fn record_container(&mut self, origin_x: f32, origin_y: f32, width: f32) {
        self.container_origin = (origin_x, origin_y);
        self.container_width = width;
    }

    pub fn record_item(&mut self, id: i32, abs_x: f32, abs_y: f32, w: f32, h: f32) {
        self.item_layouts.insert(
            id,
            ThemeItemLayout {
                x: abs_x - self.container_origin.0,
                y: abs_y - self.container_origin.1,
                w,
                h,
            },
        );
    }

    /// Predict the wrapped flex-row position of each id using previously measured sizes
    /// so Reorder deltas start immediately on the exact frame the order mutates (zero 1-frame flash).
    fn predict_positions(
        &self,
        ids: &[i32],
        gap: f32,
        fallback_pitch: f32,
    ) -> HashMap<i32, (f32, f32)> {
        let mut out = HashMap::with_capacity(ids.len());
        let max_w = if self.container_width > 1.0 {
            self.container_width
        } else {
            f32::INFINITY
        };
        let mut cx = 0.0f32;
        let mut cy = 0.0f32;
        let mut row_h = 0.0f32;
        for &id in ids {
            let (w, h) = self
                .item_layouts
                .get(&id)
                .map(|r| (r.w, r.h))
                .unwrap_or((fallback_pitch - gap, 36.0));
            if cx > 0.0 && cx + w > max_w {
                cx = 0.0;
                cy += row_h + gap;
                row_h = 0.0;
            }
            out.insert(id, (cx, cy));
            cx += w + gap;
            row_h = row_h.max(h);
        }
        out
    }

    pub fn update(
        &mut self,
        ids: &[i32],
        kind: ThemeTransitionKind,
        slot_pitch_x: f32,
        now: f64,
        animate: bool,
    ) -> (Vec<ThemeItemVisual>, bool) {
        let mut new_enter_idx = 0usize;
        let gap = 8.0f32;
        let predicted = self.predict_positions(ids, gap, slot_pitch_x);

        // Detect newly added or reordered live items
        for (slot, &id) in ids.iter().enumerate() {
            match self.known_slots.get(&id).copied() {
                None => {
                    if animate
                        && !matches!(
                            kind,
                            ThemeTransitionKind::None | ThemeTransitionKind::Reorder
                        )
                    {
                        let from_y = match kind {
                            ThemeTransitionKind::Popup => 40.0,
                            _ => 28.0,
                        };
                        self.anims.insert(
                            id,
                            ThemeItemAnim {
                                start_time: now,
                                delay: Self::stagger_delay(new_enter_idx),
                                duration: 0.30,
                                from_x: 0.0,
                                from_y,
                                reorder: false,
                            },
                        );
                        new_enter_idx += 1;
                    }
                }
                Some(prev_slot) if prev_slot != slot => {
                    if animate && kind == ThemeTransitionKind::Reorder {
                        let (mut dx, mut dy) =
                            match (self.item_layouts.get(&id), predicted.get(&id)) {
                                (Some(prev), Some(&(nx, ny))) => (prev.x - nx, prev.y - ny),
                                _ => ((prev_slot as f32 - slot as f32) * slot_pitch_x, 0.0),
                            };
                        if let Some(prev_anim) = self.anims.get(&id) {
                            let (rx, ry) = Self::reorder_remaining_offset(prev_anim, now);
                            dx += rx;
                            dy += ry;
                        }
                        if dx.abs() >= 0.5 || dy.abs() >= 0.5 {
                            self.anims.insert(
                                id,
                                ThemeItemAnim {
                                    start_time: now,
                                    delay: 0.0,
                                    duration: 0.25,
                                    from_x: dx,
                                    from_y: dy,
                                    reorder: true,
                                },
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        // Detect removed items -> move to unloading ghost storage (`retiring`), fading in-place
        // (`from_y = 0`, 167ms, exact `flux_motion_lifecycle.c::flux_motion_try_retire`).
        let old_ids: Vec<i32> = self.known_slots.keys().copied().collect();
        for old_id in old_ids {
            if !ids.contains(&old_id) {
                self.known_slots.remove(&old_id);
                self.anims.remove(&old_id);
                let last_rect = self.item_layouts.remove(&old_id);
                if animate
                    && !matches!(
                        kind,
                        ThemeTransitionKind::None | ThemeTransitionKind::Reorder
                    )
                {
                    self.retiring.push(ThemeRetiringGhost {
                        id: old_id,
                        anim: ThemeItemAnim {
                            start_time: now,
                            delay: 0.0,
                            duration: 0.167,
                            from_x: 0.0,
                            from_y: 0.0,
                            reorder: false,
                        },
                        rect: last_rect,
                    });
                }
            }
        }

        for (slot, &id) in ids.iter().enumerate() {
            self.known_slots.insert(id, slot);
        }

        let mut visuals = Vec::with_capacity(ids.len() + self.retiring.len());
        let mut any_active = false;

        for &id in ids {
            let mut op = 1.0f32;
            let mut tx = 0.0f32;
            let mut ty = 0.0f32;
            if let Some(a) = self.anims.get(&id).cloned() {
                let el = now - a.start_time - a.delay;
                if !animate || el >= a.duration {
                    self.anims.remove(&id);
                } else if el <= 0.0 {
                    if !a.reorder {
                        op = 0.0;
                    }
                    tx = a.from_x;
                    ty = a.from_y;
                    any_active = true;
                } else {
                    let p = cubic_bezier((el / a.duration) as f32, 0.1, 0.9, 0.2, 1.0);
                    if !a.reorder {
                        op = p;
                    }
                    tx = a.from_x * (1.0 - p);
                    ty = a.from_y * (1.0 - p);
                    any_active = true;
                }
            }
            visuals.push(ThemeItemVisual {
                id,
                opacity: op,
                tx,
                ty,
                retiring: false,
                ghost_rect: None,
            });
        }

        self.retiring.retain(|g| {
            let el = now - g.anim.start_time - g.anim.delay;
            if !animate || el >= g.anim.duration {
                false
            } else {
                let p = cubic_bezier((el / g.anim.duration).max(0.0) as f32, 0.1, 0.9, 0.2, 1.0);
                visuals.push(ThemeItemVisual {
                    id: g.id,
                    opacity: (1.0 - p).max(0.0),
                    tx: 0.0,
                    ty: 0.0,
                    retiring: true,
                    ghost_rect: g.rect,
                });
                any_active = true;
                true
            }
        });

        (visuals, any_active)
    }
}

/// Exact port of `FluxScrollData` wheel animation (`flux_scroll_viewer.c:35-58`),
/// retargeting (`flux_input_scroll.c:615-652`), and overlay scrollbar motion
/// (`flux_scroll.c:18-62`: 0.6s hold + 0.4s fade + `1 - exp(-dt * 16.0)` damping).
///
/// Activity only fades the slim indicator. Width expansion to the standard bar is
/// pointer proximity, thumb drag, or a pressed arrow — the first time the bar
/// appears it is slim.
#[derive(Clone, Debug)]
pub struct SmoothScrollState {
    pub handle: ScrollHandle,
    pub wheel_active: bool,
    pub wheel_from_x: f32,
    pub wheel_from_y: f32,
    pub wheel_target_x: f32,
    pub wheel_target_y: f32,
    pub wheel_start: f64,
    pub last_activity_time: f64,
    pub expansion: f32,
    pub expansion_init: bool,
    pub expansion_last_time: f64,
    pub bar_hovered: bool,
    pub edge_hover: f32,
    pub dragging: bool,
    pub drag_origin: f32,
    pub drag_start_scroll: f32,
    pub dec_pressed: bool,
    pub inc_pressed: bool,
}

impl Default for SmoothScrollState {
    fn default() -> Self {
        Self {
            handle: ScrollHandle::new(),
            wheel_active: false,
            wheel_from_x: 0.0,
            wheel_from_y: 0.0,
            wheel_target_x: 0.0,
            wheel_target_y: 0.0,
            wheel_start: 0.0,
            last_activity_time: 0.0,
            expansion: 0.0,
            expansion_init: false,
            expansion_last_time: 0.0,
            bar_hovered: false,
            edge_hover: 0.0,
            dragging: false,
            drag_origin: 0.0,
            drag_start_scroll: 0.0,
            dec_pressed: false,
            inc_pressed: false,
        }
    }
}

impl SmoothScrollState {
    /// Sample current interpolated `(x, y)` at `now` matching `scroll_wheel_step`
    /// (`160ms` cubic ease-out: `1 - (1 - t)^3`).
    #[inline]
    pub fn sample_wheel(&self, now: f64) -> (f32, f32, bool) {
        if !self.wheel_active {
            let off = self.handle.offset();
            return (-f32::from(off.x), -f32::from(off.y), false);
        }
        let t = (((now - self.wheel_start) / SCROLL_WHEEL_DURATION_SECS) as f32).clamp(0.0, 1.0);
        let u = 1.0 - t;
        let eased = 1.0 - u * u * u;
        let x = self.wheel_from_x + (self.wheel_target_x - self.wheel_from_x) * eased;
        let y = self.wheel_from_y + (self.wheel_target_y - self.wheel_from_y) * eased;
        (x, y, t < 1.0)
    }

    /// Exact port of `flux_scroll.c::scroll_activity_expansion` (0.6s hold + 0.4s fade).
    #[inline]
    pub fn activity_expansion(&self, now: f64) -> f32 {
        if self.last_activity_time <= 0.0 {
            return 0.0;
        }
        let dt = now - self.last_activity_time;
        if dt < SCROLL_ACTIVITY_HOLD_SECS {
            1.0
        } else if dt < SCROLL_ACTIVITY_HOLD_SECS + SCROLL_ACTIVITY_FADE_SECS {
            (1.0 - ((dt - SCROLL_ACTIVITY_HOLD_SECS) / SCROLL_ACTIVITY_FADE_SECS) as f32)
                .clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Start or mid-flight retarget a smooth wheel animation (`flux_scroll_wheel_animate`).
    pub fn start_wheel_anim(&mut self, from_x: f32, from_y: f32, to_x: f32, to_y: f32, now: f64) {
        self.wheel_from_x = from_x;
        self.wheel_from_y = from_y;
        self.wheel_target_x = to_x;
        self.wheel_target_y = to_y;
        self.wheel_start = now;
        self.wheel_active = true;
        self.last_activity_time = now;
    }
}

/// Hash an `ElementId` into a stable `u64` key for the global animation cache.
pub fn anim_key(id: &ElementId) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}

/// Global pure-Rust Fluent animation engine stored in GPUI `App`.
pub struct FluentAnimator {
    epoch: Instant,
    #[cfg(any(test, feature = "test-support"))]
    reference_time: Option<Instant>,
    scheduled_windows: HashSet<WindowId>,
    pub override_mode: ReducedMotionOverride,
    pub system_animations_enabled: bool,
    pub controls: HashMap<u64, ControlAnimCache>,
    pub nav_indicators: HashMap<u64, NavIndicatorAnim>,
    pub nav_indicator_trackers: HashMap<u64, NavIndicatorTracker>,
    pub implicits: HashMap<u64, ImplicitMotionState>,
    pub frames: HashMap<u64, FrameTransitionState>,
    pub connected: HashMap<u64, ConnectedFlightState>,
    pub theme_lists: HashMap<u64, ThemeTransitionListState>,
    pub anchor_bounds: HashMap<u64, Bounds<Pixels>>,
    pub popup_scrolls: HashMap<u64, ScrollHandle>,
    pub scrolls: HashMap<u64, SmoothScrollState>,
}

impl Global for FluentAnimator {}

impl Default for FluentAnimator {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            #[cfg(any(test, feature = "test-support"))]
            reference_time: None,
            scheduled_windows: HashSet::new(),
            override_mode: ReducedMotionOverride::System,
            system_animations_enabled: query_system_animations_enabled(),
            controls: HashMap::new(),
            nav_indicators: HashMap::new(),
            nav_indicator_trackers: HashMap::new(),
            implicits: HashMap::new(),
            frames: HashMap::new(),
            connected: HashMap::new(),
            theme_lists: HashMap::new(),
            anchor_bounds: HashMap::new(),
            popup_scrolls: HashMap::new(),
            scrolls: HashMap::new(),
        }
    }
}

impl FluentAnimator {
    pub fn init(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn global_mut(cx: &mut App) -> &mut Self {
        cx.global_mut::<Self>()
    }

    pub fn now(&self) -> f64 {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(frame) = self.reference_time {
            return frame.duration_since(self.epoch).as_secs_f64();
        }
        self.epoch.elapsed().as_secs_f64()
    }
    /// Hold a consistent timestamp for animations and decoded frame selection
    /// while rendering static reference pages. Does not affect OS input timers.
    #[cfg(feature = "test-support")]
    pub fn hold_reference_frame(hold: bool, cx: &mut App) {
        let animator = Self::global_mut(cx);
        if hold {
            animator.reference_time.get_or_insert_with(Instant::now);
        } else if let Some(frame) = animator.reference_time.take() {
            animator.epoch += frame.elapsed();
        }
        cx.refresh_windows()
    }

    /// Advance a held clock for deterministic render tests without depending
    /// on the time it takes a GPU to read back the previous frame.
    #[cfg(feature = "test-support")]
    pub fn advance_reference_frame(delta: std::time::Duration, cx: &mut App) {
        let clock = Self::global_mut(cx);
        assert!(
            clock.reference_time.is_some(),
            "first hold the reference frame"
        );
        clock.epoch -= delta;
        cx.refresh_windows();
    }

    pub fn animations_enabled(&self) -> bool {
        match self.override_mode {
            ReducedMotionOverride::ForceOff => false,
            ReducedMotionOverride::ForceOn => true,
            ReducedMotionOverride::System => self.system_animations_enabled,
        }
    }

    pub fn set_override(mode: ReducedMotionOverride, cx: &mut App) {
        Self::global_mut(cx).override_mode = mode;
    }

    /// Schedule a single vsync-aligned redraw on the next frame for `window`.
    /// Safe to call from ANY GPUI phase (event handlers, render, prepaint, or paint).
    pub fn schedule_frame(window: &Window, cx: &mut App) {
        let win_id = window.window_handle().window_id();
        let anim = Self::global_mut(cx);
        if !anim.scheduled_windows.insert(win_id) {
            return;
        }
        window.on_next_frame(move |window, cx| {
            if cx.has_global::<Self>() {
                Self::global_mut(cx).scheduled_windows.remove(&win_id);
            }
            window.refresh();
        });
    }

    /// Step the 500ms WinUI 3 caret blink cycle matching `tb_caret_visible`
    /// (`vendor/fluxent/src/controls/draw/flux_textbox_record.c`).
    pub fn step_caret_blink(
        key: u64,
        focused: bool,
        caret_index: usize,
        window: &Window,
        cx: &mut App,
    ) -> bool {
        const BLINK_HALF_PERIOD: f64 = 0.5;
        let now = Self::global(cx).now();
        let (visible, delay_to_schedule) = {
            let anim = Self::global_mut(cx);
            let entry = anim.controls.entry(key).or_default();
            if !focused {
                entry.caret_blink_initialized = false;
                entry.caret_blink_timer_scheduled = false;
                return false;
            }
            if !entry.caret_blink_initialized || entry.caret_blink_index != caret_index {
                entry.caret_blink_epoch = now;
                entry.caret_blink_index = caret_index;
                entry.caret_blink_initialized = true;
            }
            let elapsed = (now - entry.caret_blink_epoch).max(0.0);
            let phase = (elapsed / BLINK_HALF_PERIOD).floor() as u64;
            let visible = (phase % 2) == 0;
            let delay = ((phase + 1) as f64 * BLINK_HALF_PERIOD - elapsed).max(0.01);
            let schedule = if !entry.caret_blink_timer_scheduled {
                entry.caret_blink_timer_scheduled = true;
                Some(delay)
            } else {
                None
            };
            (visible, schedule)
        };

        if let Some(delay) = delay_to_schedule {
            let timer = cx
                .background_executor()
                .timer(std::time::Duration::from_secs_f64(delay));
            window
                .spawn(cx, async move |cx| {
                    timer.await;
                    let _ = cx.update(|window, cx| {
                        if cx.has_global::<Self>() {
                            if let Some(entry) = Self::global_mut(cx).controls.get_mut(&key) {
                                entry.caret_blink_timer_scheduled = false;
                            }
                        }
                        window.refresh();
                    });
                })
                .detach();
        }

        visible
    }

    pub fn set_hovered(key: u64, hovered: bool, window: &mut Window, cx: &mut App) {
        let anim = Self::global_mut(cx);
        let entry = anim.controls.entry(key).or_default();
        if entry.hovered != hovered {
            entry.hovered = hovered;
            window.refresh();
        }
    }

    pub fn set_pressed(key: u64, pressed: bool, window: &mut Window, cx: &mut App) {
        let anim = Self::global_mut(cx);
        let entry = anim.controls.entry(key).or_default();
        if entry.pressed != pressed {
            entry.pressed = pressed;
            window.refresh();
        }
    }

    pub fn set_anchor_bounds(key: u64, bounds: Bounds<Pixels>, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        Self::global_mut(cx).anchor_bounds.insert(key, bounds);
    }

    pub fn anchor_bounds(key: u64, cx: &App) -> Option<Bounds<Pixels>> {
        if !cx.has_global::<Self>() {
            return None;
        }
        Self::global(cx).anchor_bounds.get(&key).copied()
    }

    pub fn popup_scroll_handle(key: u64, cx: &mut App) -> ScrollHandle {
        Self::scroll_handle(key, cx)
    }

    /// Return (or lazily create) the persistent `ScrollHandle` tracked by `SmoothScrollState`.
    pub fn scroll_handle(key: u64, cx: &mut App) -> ScrollHandle {
        Self::global_mut(cx)
            .scrolls
            .entry(key)
            .or_default()
            .handle
            .clone()
    }

    /// Bind an externally owned `ScrollHandle` into `SmoothScrollState` so smooth wheel &
    /// overlay expansion operate on it directly.
    pub fn bind_scroll_handle(key: u64, handle: ScrollHandle, cx: &mut App) {
        let entry = Self::global_mut(cx).scrolls.entry(key).or_default();
        entry.handle = handle;
    }

    /// Route a wheel or step scroll delta through `SmoothScrollState`, matching
    /// `flux_input_scroll.c::input_route_scroll_node` + `input_scroll_apply` +
    /// `flux_scroll_viewer.c::flux_scroll_wheel_animate` (`160ms` cubic ease-out + retargeting).
    ///
    /// Returns `true` if any scroll delta was consumed (caller should `cx.stop_propagation()`).
    pub fn scroll_wheel(
        key: u64,
        delta_x: f32,
        delta_y: f32,
        smooth: bool,
        allow_x: bool,
        allow_y: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.scrolls.entry(key).or_default();

        let max_off = entry.handle.max_offset();
        let max_x = if allow_x {
            f32::from(max_off.x).max(0.0)
        } else {
            0.0
        };
        let max_y = if allow_y {
            f32::from(max_off.y).max(0.0)
        } else {
            0.0
        };

        let (cur_x, cur_y, _) = entry.sample_wheel(now);
        let cur_x = cur_x.clamp(0.0, max_x);
        let cur_y = cur_y.clamp(0.0, max_y);

        let retarget = smooth && entry.wheel_active;
        let base_x = if retarget {
            entry.wheel_target_x.clamp(0.0, max_x)
        } else {
            cur_x
        };
        let base_y = if retarget {
            entry.wheel_target_y.clamp(0.0, max_y)
        } else {
            cur_y
        };

        let next_x = if allow_x && max_x > 0.0 && delta_x != 0.0 {
            (base_x + delta_x).clamp(0.0, max_x)
        } else {
            base_x
        };
        let next_y = if allow_y && max_y > 0.0 && delta_y != 0.0 {
            (base_y + delta_y).clamp(0.0, max_y)
        } else {
            base_y
        };

        let moved = (next_x - base_x).abs() > 0.01 || (next_y - base_y).abs() > 0.01;
        if !moved {
            return false;
        }

        if smooth && animate {
            entry.start_wheel_anim(cur_x, cur_y, next_x, next_y, now);
            Self::schedule_frame(window, cx);
            window.refresh();
        } else {
            entry.wheel_active = false;
            entry.last_activity_time = now;
            entry.handle.set_offset(point(px(-next_x), px(-next_y)));
            Self::schedule_frame(window, cx);
            window.refresh();
        }
        true
    }

    /// Immediately jump scroll offset (used during thumb dragging, matching `flux_input_scroll.c:209`).
    pub fn scroll_set_immediate(
        key: u64,
        x: Option<f32>,
        y: Option<f32>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let entry = anim.scrolls.entry(key).or_default();
        let max_off = entry.handle.max_offset();
        let max_x = f32::from(max_off.x).max(0.0);
        let max_y = f32::from(max_off.y).max(0.0);
        let cur = entry.handle.offset();
        let nx = x.map(|v| v.clamp(0.0, max_x)).unwrap_or(-f32::from(cur.x));
        let ny = y.map(|v| v.clamp(0.0, max_y)).unwrap_or(-f32::from(cur.y));
        entry.wheel_active = false;
        entry.last_activity_time = now;
        entry.handle.set_offset(point(px(-nx), px(-ny)));
        window.refresh();
    }

    pub fn scroll_set_bar_hovered(key: u64, hovered: bool, window: &mut Window, cx: &mut App) {
        let anim = Self::global_mut(cx);
        let entry = anim.scrolls.entry(key).or_default();
        if entry.bar_hovered != hovered {
            entry.bar_hovered = hovered;
            Self::schedule_frame(window, cx);
            window.refresh();
        }
    }

    pub fn scroll_set_edge_hover(key: u64, edge_hover: f32, window: &mut Window, cx: &mut App) {
        let clamped = edge_hover.clamp(0.0, 1.0);
        let anim = Self::global_mut(cx);
        let entry = anim.scrolls.entry(key).or_default();
        if (entry.edge_hover - clamped).abs() > 0.01 {
            entry.edge_hover = clamped;
            Self::schedule_frame(window, cx);
            window.refresh();
        }
    }

    pub fn scroll_set_dragging(
        key: u64,
        dragging: bool,
        drag_origin: f32,
        drag_start_scroll: f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let entry = anim.scrolls.entry(key).or_default();
        entry.dragging = dragging;
        if dragging {
            entry.drag_origin = drag_origin;
            entry.drag_start_scroll = drag_start_scroll;
            entry.wheel_active = false;
        }
        entry.last_activity_time = now;
        Self::schedule_frame(window, cx);
        window.refresh();
    }

    pub fn scroll_drag_state(key: u64, cx: &App) -> Option<(bool, f32, f32)> {
        Self::global(cx)
            .scrolls
            .get(&key)
            .map(|e| (e.dragging, e.drag_origin, e.drag_start_scroll))
    }

    pub fn scroll_set_button_pressed(
        key: u64,
        dec_pressed: bool,
        inc_pressed: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let entry = anim.scrolls.entry(key).or_default();
        if entry.dec_pressed != dec_pressed || entry.inc_pressed != inc_pressed {
            entry.dec_pressed = dec_pressed;
            entry.inc_pressed = inc_pressed;
            entry.last_activity_time = now;
            Self::schedule_frame(window, cx);
            window.refresh();
        }
    }

    /// Current scroll-activity fade (`0.6s` hold + `0.4s` fade) for the slim indicator.
    pub fn scroll_activity(key: u64, cx: &App) -> f32 {
        let anim = Self::global(cx);
        anim.scrolls
            .get(&key)
            .map(|s| s.activity_expansion(anim.now()))
            .unwrap_or(0.0)
    }

    /// Advance both smooth wheel interpolation (`flux_scroll_viewer.c:35-47`) and
    /// overlay scrollbar expansion, returning `expanded in [0.0, 1.0]`.
    ///
    /// The value starts at `0` (slim). It eases toward the standard bar only while
    /// the pointer is on the bar, within the edge band, or while dragging / holding
    /// an arrow. Wheel activity does not widen it.
    pub fn step_scroll(key: u64, window: &Window, cx: &mut App) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.scrolls.entry(key).or_default();
        let mut any_anim = false;

        if entry.wheel_active {
            let (x, y, still_active) = entry.sample_wheel(now);
            let max_off = entry.handle.max_offset();
            let clamped_x = x.clamp(0.0, f32::from(max_off.x).max(0.0));
            let clamped_y = y.clamp(0.0, f32::from(max_off.y).max(0.0));
            entry
                .handle
                .set_offset(point(px(-clamped_x), px(-clamped_y)));
            entry.wheel_active = still_active;
            if still_active {
                any_anim = true;
            }
        }

        let active = entry.dragging || entry.dec_pressed || entry.inc_pressed;
        let act_exp = entry.activity_expansion(now);
        let hover_exp = if entry.bar_hovered {
            1.0
        } else {
            entry.edge_hover
        };
        let target = overlay_expansion_target(active, hover_exp);

        let dt = if entry.expansion_init {
            (now - entry.expansion_last_time).clamp(0.0, 0.05) as f32
        } else {
            0.0
        };
        entry.expansion_last_time = now;

        if !entry.expansion_init {
            entry.expansion = 0.0;
            entry.expansion_init = true;
        } else if !animate {
            entry.expansion = target;
        } else {
            let k = (1.0 - (-dt * SCROLL_EXPANSION_RATE).exp()).min(1.0);
            entry.expansion += (target - entry.expansion) * k;
            if (target - entry.expansion).abs() <= ANIM_EPS {
                entry.expansion = target;
            }
        }

        let fading = act_exp > 0.0;
        if (target - entry.expansion).abs() > ANIM_EPS || fading {
            any_anim = true;
        }

        let expanded = entry.expansion;
        if any_anim {
            Self::schedule_frame(window, cx);
        }
        expanded
    }

    /// Exact port of `flux_scroll.c::scroll_bar_expansion` (`1 - exp(-dt * 16.0)` damping)
    /// for standalone `ScrollBar` controls.
    pub fn step_exp_expansion(key: u64, target: f32, window: &Window, cx: &mut App) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();

        let dt = if ce.exp_expansion_init {
            (now - ce.exp_expansion_last_time).clamp(0.0, 0.05) as f32
        } else {
            0.0
        };
        ce.exp_expansion_last_time = now;

        if !ce.exp_expansion_init {
            // First paint is the slim thumb; hover eases into the standard bar.
            ce.exp_expansion = 0.0;
            ce.exp_expansion_init = true;
        } else if !animate {
            ce.exp_expansion = target;
        } else {
            let k = (1.0 - (-dt * SCROLL_EXPANSION_RATE).exp()).min(1.0);
            ce.exp_expansion += (target - ce.exp_expansion) * k;
            if (target - ce.exp_expansion).abs() <= ANIM_EPS {
                ce.exp_expansion = target;
            }
        }

        let val = ce.exp_expansion;
        if (target - val).abs() > ANIM_EPS {
            Self::schedule_frame(window, cx);
        }
        val
    }

    pub fn set_control_drag(key: u64, origin: f32, start_value: f32, cx: &mut App) {
        let ce = Self::global_mut(cx).controls.entry(key).or_default();
        ce.drag_origin = origin;
        ce.drag_start_value = start_value;
    }

    pub fn control_drag(key: u64, cx: &App) -> (f32, f32) {
        Self::global(cx)
            .controls
            .get(&key)
            .map(|c| (c.drag_origin, c.drag_start_value))
            .unwrap_or((0.0, 0.0))
    }

    /// Update 4-channel state animation (`flux_rec_animstate`) and schedule next frame if animating.
    pub fn step_control_states(
        key: u64,
        enabled: bool,
        focused: bool,
        checked: bool,
        window: &Window,
        cx: &mut App,
    ) -> StateAnimValues {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let hov_t = if enabled && ce.hovered { 1.0 } else { 0.0 };
        let prs_t = if enabled && ce.pressed { 1.0 } else { 0.0 };
        let foc_t = if enabled && focused { 1.0 } else { 0.0 };
        let chk_t = if checked { 1.0 } else { 0.0 };

        let (hover, a0) = ce
            .hover
            .update(hov_t, ANIM_NORMAL_SECS, now, Easing::OutQuad, animate);
        let (press, a1) = ce
            .press
            .update(prs_t, ANIM_PRESS_SECS, now, Easing::OutQuad, animate);
        let (focus, a2) = ce
            .focus
            .update(foc_t, ANIM_NORMAL_SECS, now, Easing::OutQuad, animate);
        let (check, a3) = ce
            .check
            .update(chk_t, ANIM_FAST_SECS, now, Easing::OutQuad, animate);
        let active = a0 || a1 || a2 || a3;
        if active {
            Self::schedule_frame(window, cx);
        }
        StateAnimValues {
            hover,
            press,
            focus,
            check,
            active,
        }
    }

    /// Smooth fill color tween (`flux_rec_tweenfill`, 83ms linear sRGB).
    pub fn step_color(
        key: u64,
        target: Hsla,
        duration: f64,
        easing: Easing,
        window: &Window,
        cx: &mut App,
    ) -> Hsla {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let (color, active) = ce.color.update(target, duration, now, easing, animate);
        if active {
            Self::schedule_frame(window, cx);
        }
        color
    }

    /// Smooth scalar tween on a control's `scalar` channel (Expander, SplitView, SelectorBar, Popup).
    pub fn step_scalar(
        key: u64,
        target: f32,
        duration: f64,
        easing: Easing,
        window: &Window,
        cx: &mut App,
    ) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let (val, active) = ce.scalar.update(target, duration, now, easing, animate);
        if active {
            Self::schedule_frame(window, cx);
        }
        val
    }

    /// Exact CheckBox checkmark trim animation from `flux_toggle_record.c::check_trim`.
    pub fn step_check_trim(key: u64, checked: bool, window: &Window, cx: &mut App) -> (f32, f32) {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let (dur, ease) = if checked {
            (19.0 / 60.0, Easing::Bezier(0.55, 0.0, 0.0, 1.0))
        } else {
            (4.0 / 60.0, Easing::Bezier(0.167, 0.167, 0.833, 0.833))
        };
        let (v, active) =
            ce.check_trim
                .update(if checked { 1.0 } else { 0.0 }, dur, now, ease, animate);
        if active {
            Self::schedule_frame(window, cx);
        }
        if checked { (0.0, v) } else { (1.0 - v, 1.0) }
    }

    /// Exact Slider inner thumb scale animation from `flux_value_record.c::slider_thumb_scale`.
    pub fn step_slider_scale(key: u64, enabled: bool, window: &Window, cx: &mut App) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let (target, dur) = if !enabled {
            (1.167, ANIM_NORMAL_SECS)
        } else if ce.pressed {
            (0.71, ANIM_PRESS_SECS)
        } else if ce.hovered {
            (1.167, ANIM_NORMAL_SECS)
        } else {
            (0.86, ANIM_NORMAL_SECS)
        };
        let (scale, active) = ce
            .slider_scale
            .update(target, dur, now, Easing::OutQuad, animate);
        if active {
            Self::schedule_frame(window, cx);
        }
        scale
    }

    /// Exact 260-frame Up/Down Chevron playback from `flux_animated_chevron.c`.
    pub fn step_up_down_chevron(
        key: u64,
        enabled: bool,
        expanded: bool,
        window: &Window,
        cx: &mut App,
    ) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let state = if enabled && ce.pressed {
            if expanded {
                chevron::PRESSED_ON
            } else {
                chevron::PRESSED_OFF
            }
        } else if enabled && ce.hovered {
            if expanded {
                chevron::POINTER_OVER_ON
            } else {
                chevron::POINTER_OVER_OFF
            }
        } else if expanded {
            chevron::NORMAL_ON
        } else {
            chevron::NORMAL_OFF
        };
        let (frame, playing) = ce.chevron.up_down_frame(state, now, animate);
        if playing {
            Self::schedule_frame(window, cx);
        }
        frame
    }

    /// Exact ComboBox 28-frame Down-Chevron bounce from `flux_animated_chevron.c`.
    pub fn step_down_chevron(key: u64, enabled: bool, window: &Window, cx: &mut App) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let state = if !enabled {
            chevron::DOWN_NORMAL
        } else if ce.pressed {
            chevron::DOWN_PRESSED
        } else if ce.hovered {
            chevron::DOWN_POINTER_OVER
        } else {
            chevron::DOWN_NORMAL
        };
        let (frame, playing) = ce.chevron.down_frame(state, now, animate);
        if playing {
            Self::schedule_frame(window, cx);
        }
        chevron::down_bounce_offset(frame)
    }

    /// Track discrete visual state transitions (`flux_rec_vstate`) and return `(prev_state, age_secs)`.
    pub fn step_visual_state(key: u64, state: u32, cx: &mut App) -> (u32, f64) {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let ce = anim.controls.entry(key).or_default();
        if !ce.visual_state_init {
            ce.visual_state_init = true;
            ce.visual_state = state;
            ce.prev_visual_state = state;
            ce.visual_state_since = now;
        } else if ce.visual_state != state {
            ce.prev_visual_state = ce.visual_state;
            ce.visual_state = state;
            ce.visual_state_since = now;
        }
        (ce.prev_visual_state, (now - ce.visual_state_since).max(0.0))
    }

    /// Step WinUI 3 ProgressBar determinate reposition / ProgressRing determinate trim.
    pub fn step_progress_value(
        key: u64,
        target: f32,
        duration: f64,
        easing: Easing,
        window: &Window,
        cx: &mut App,
    ) -> f32 {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let ce = anim.controls.entry(key).or_default();
        let (v, active) = ce.progress.update(target, duration, now, easing, animate);
        if active {
            Self::schedule_frame(window, cx);
        }
        v
    }

    pub fn step_nav_indicator(
        key: u64,
        selected_id: usize,
        target_pill_top: f32,
        pill_len: f32,
        window: &Window,
        cx: &mut App,
    ) -> NavIndicatorVisual {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.nav_indicators.entry(key).or_default();
        let vis = entry.update(selected_id, target_pill_top, pill_len, now, animate);
        if vis.active {
            Self::schedule_frame(window, cx);
        }
        vis
    }

    pub fn reset_nav_indicator(key: u64, cx: &mut App) {
        if let Some(entry) = Self::global_mut(cx).nav_indicators.get_mut(&key) {
            entry.reset();
        }
        if let Some(tracker) = Self::global_mut(cx).nav_indicator_trackers.get_mut(&key) {
            tracker.reset();
        }
    }

    /// Begin a new render frame for a layout-driven `NavigationView` indicator tracker.
    pub fn begin_nav_indicator_frame(
        key: u64,
        mode_tag: u8,
        selected: Option<usize>,
        horizontal: bool,
        cx: &mut App,
    ) {
        let tracker = Self::global_mut(cx)
            .nav_indicator_trackers
            .entry(key)
            .or_default();
        tracker.begin_frame(mode_tag, selected, horizontal);
    }

    /// Record a row's actual prepainted pill anchor (window-space logical pixels).
    pub fn record_nav_indicator_anchor(key: u64, anchor: NavIndicatorAnchor, cx: &mut App) {
        let tracker = Self::global_mut(cx)
            .nav_indicator_trackers
            .entry(key)
            .or_default();
        tracker.record_anchor(anchor);
    }

    /// Resolve the current frame once all prepaints have finished, then sample the
    /// indicator transform for `(item_id, place)`. Schedules the next frame while active.
    pub fn sample_nav_indicator_frame(
        key: u64,
        item_id: usize,
        place: NavIndicatorPlace,
        window: &Window,
        cx: &mut App,
    ) -> NavIndicatorFrame {
        let (frame, active) = {
            let anim = Self::global_mut(cx);
            let now = anim.now();
            let animate = anim.animations_enabled();
            let tracker = anim.nav_indicator_trackers.entry(key).or_default();
            tracker.resolve_frame(now, animate);
            let frame = tracker.sample_item(item_id, place, tracker.frame_time);
            (frame, tracker.active)
        };
        if active {
            Self::schedule_frame(window, cx);
        }
        frame
    }

    pub fn step_implicit(
        key: u64,
        target: &ImplicitTarget,
        mask: u32,
        window: &Window,
        cx: &mut App,
    ) -> ImplicitValues {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.implicits.entry(key).or_default();
        let val = entry.update(target, mask, now, animate);
        if val.active {
            Self::schedule_frame(window, cx);
        }
        val
    }

    pub fn step_frame(
        key: u64,
        page_key: u64,
        kind: NavTransitionKind,
        is_back: bool,
        window: &Window,
        cx: &mut App,
    ) -> FrameTransitionSample {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.frames.entry(key).or_default();
        let sample = entry.update(page_key, kind, is_back, now, animate);
        if sample.active {
            Self::schedule_frame(window, cx);
        }
        sample
    }

    pub fn step_connected(
        key: u64,
        expanded: bool,
        kind: ConnectedKind,
        thumb_rect: ConnectedRect,
        detail_rect: ConnectedRect,
        window: &Window,
        cx: &mut App,
    ) -> ConnectedFlightSample {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.connected.entry(key).or_default();
        let sample = entry.update(expanded, kind, thumb_rect, detail_rect, now, animate);
        if sample.active {
            Self::schedule_frame(window, cx);
        }
        sample
    }

    pub fn step_theme_list(
        key: u64,
        ids: &[i32],
        kind: ThemeTransitionKind,
        slot_pitch_x: f32,
        window: &Window,
        cx: &mut App,
    ) -> Vec<ThemeItemVisual> {
        let anim = Self::global_mut(cx);
        let now = anim.now();
        let animate = anim.animations_enabled();
        let entry = anim.theme_lists.entry(key).or_default();
        let (visuals, active) = entry.update(ids, kind, slot_pitch_x, now, animate);
        if active {
            Self::schedule_frame(window, cx);
        }
        visuals
    }

    pub fn record_theme_list_container(
        key: u64,
        origin_x: f32,
        origin_y: f32,
        width: f32,
        cx: &mut App,
    ) {
        if !cx.has_global::<Self>() {
            return;
        }
        Self::global_mut(cx)
            .theme_lists
            .entry(key)
            .or_default()
            .record_container(origin_x, origin_y, width);
    }

    pub fn record_theme_list_item(
        key: u64,
        id: i32,
        abs_x: f32,
        abs_y: f32,
        w: f32,
        h: f32,
        cx: &mut App,
    ) {
        if !cx.has_global::<Self>() {
            return;
        }
        Self::global_mut(cx)
            .theme_lists
            .entry(key)
            .or_default()
            .record_item(id, abs_x, abs_y, w, h);
    }
}

/// Compute navigation transition direction between page indices, matching `oxent::nav_transition`.
pub fn nav_transition(prev_idx: i32, next_idx: i32, is_top_nav: bool) -> NavTransitionKind {
    if prev_idx == next_idx {
        return NavTransitionKind::Suppress;
    }
    if is_top_nav {
        if next_idx > prev_idx {
            NavTransitionKind::SlideRight
        } else {
            NavTransitionKind::SlideLeft
        }
    } else {
        NavTransitionKind::Entrance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_selection_fades() {
        use crate::{TreeNode, tree_view};
        use gpui::IntoElement;
        check_selection_fade(32., |index| {
            tree_view("tree", vec![TreeNode::new("A"), TreeNode::new("B")])
                .selected_flat(Some(index))
                .into_any_element()
        });
    }

    #[test]
    fn navigation_child_selection_fades() {
        use crate::{NavItem, NavPaneMode, navigation_view};
        use gpui::IntoElement;
        check_selection_fade(36., |index| {
            let mut group = NavItem::item(0, None, "Group");
            group.expanded = true;
            group.has_children = true;
            navigation_view(
                "nav",
                vec![group, NavItem::child(1, "A"), NavItem::child(2, "B")],
                index + 1,
            )
            .mode(NavPaneMode::Left)
            .window_title_bar(true)
            .into_any_element()
        });
    }

    fn check_selection_fade(height: f32, render: fn(usize) -> gpui::AnyElement) {
        use gpui::{Context, IntoElement, Render, TestAppContext, point, px};
        use std::{cell::Cell, rc::Rc, time::Duration};

        struct Rows {
            selected: Rc<Cell<usize>>,
            render: fn(usize) -> gpui::AnyElement,
        }
        impl Render for Rows {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                (self.render)(self.selected.get())
            }
        }

        let mut app = TestAppContext::single();
        app.update(|cx| {
            crate::init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOn, cx);
        });
        let selected = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| Rows {
            selected: selected.clone(),
            render,
        });
        // Sample the painted backgrounds at fixed times, independent of the machine's frame rate.
        let frame = |cx: &mut gpui::VisualTestContext, ms| {
            cx.update(|w, cx| {
                let anim = FluentAnimator::global_mut(cx);
                anim.reference_time = Some(anim.epoch + Duration::from_millis(ms));
                w.refresh();
                w.draw(cx).clear(cx);
                let scale = w.scale_factor();
                let mut rows = w
                    .painted_quads()
                    .into_iter()
                    .filter(|q| {
                        q.bounds.size.width.0 > height * scale
                            && q.bounds.size.height.0 == height * scale
                    })
                    .filter_map(|q| Some((q.bounds.origin.y.0 / scale, q.background.as_solid()?.a)))
                    .filter(|(_, alpha)| *alpha > 0.)
                    .collect::<Vec<_>>();
                rows.sort_by(|a, b| a.0.total_cmp(&b.0));
                rows
            })
        };

        let before = frame(cx, 1000);
        selected.set(1);
        frame(cx, 1100);
        let during = frame(cx, 1140);
        let after = frame(cx, 1200);
        assert_eq!(before.len(), 1, "{before:?}");
        assert_eq!(after.len(), 1, "{after:?}");
        assert!(before[0].0 < after[0].0);
        assert_eq!(during.len(), 2, "{before:?} -> {during:?} -> {after:?}");
        assert!(during[0].1 < before[0].1 && during[1].1 < after[0].1);

        // Hovering the first row should still allow its selection fill to fade.
        cx.simulate_mouse_move(
            point(px(90.), px(before[0].0 + height / 2.)),
            None,
            Default::default(),
        );
        frame(cx, 1300);
        let hovered = frame(cx, 1400);
        selected.set(0);
        frame(cx, 1500);
        let mid = frame(cx, 1540);
        let settled = frame(cx, 1600);
        assert_eq!(hovered.len(), 2);
        assert_eq!(settled.len(), 1);
        assert!(settled[0].1 < mid[0].1 && mid[0].1 < hovered[0].1);
    }

    #[test]
    fn bezier_endpoints_and_monotonicity() {
        let (x1, y1, x2, y2) = curves::DECELERATE;
        assert_eq!(cubic_bezier(0.0, x1, y1, x2, y2), 0.0);
        assert_eq!(cubic_bezier(1.0, x1, y1, x2, y2), 1.0);
        let mid = cubic_bezier(0.5, x1, y1, x2, y2);
        assert!(mid > 0.5 && mid < 1.0);
    }

    #[test]
    fn tween_interpolates_smoothly() {
        let mut tw = MotionTween::default();
        tw.set(0.0, 0.0, ANIM_NORMAL_SECS, curves::DECELERATE, true);
        tw.set(100.0, 0.0, 1.0, curves::LINEAR, true);
        assert!(tw.step(0.5));
        assert!((tw.current - 50.0).abs() < 1.0);
        assert!(!tw.step(1.0));
        assert_eq!(tw.current, 100.0);
    }

    #[test]
    fn frame_transitions_match_c_timelines() {
        let p_in = eval_frame_pose(NavTransitionKind::Entrance, false, false, 0.15);
        assert_eq!(p_in.opacity, 1.0);
        assert!((p_in.ty - 140.0).abs() < 0.5);

        let p_done = eval_frame_pose(NavTransitionKind::Entrance, false, false, 0.45);
        assert_eq!(p_done.ty, 0.0);

        let drill = eval_frame_pose(NavTransitionKind::DrillIn, false, false, 0.0);
        assert!((drill.scale - 0.94).abs() < 1e-3);
    }

    #[test]
    fn nav_indicator_stretches_mid_flight() {
        let mut ind = NavIndicatorAnim::default();
        let _ = ind.update(0, 14.0, 16.0, 0.0, true);
        let start = ind.update(3, 128.0, 16.0, 0.0, true);
        assert!(start.active);
        let mid = ind.update(3, 128.0, 16.0, 0.20, true);
        assert!(mid.active);
        assert!(
            mid.length_px > 40.0,
            "expected elastic stretch > 40px, got {}",
            mid.length_px
        );
        let done = ind.update(3, 128.0, 16.0, 0.70, true);
        assert!(!done.active);
        assert!((done.top_px - 128.0).abs() < 0.1);
        assert!((done.length_px - 16.0).abs() < 0.1);
    }

    #[test]
    fn nav_indicator_tracker_matches_flux_nav_view_c() {
        let mut tracker = NavIndicatorTracker::default();

        // Frame 1: resting on item 0 at y = 100.4 (fractional DPI snapped coord)
        tracker.begin_frame(0, Some(0), false);
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 0,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 100.4,
            extent: 16.0,
        });
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 10,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 480.4,
            extent: 16.0,
        });
        tracker.resolve_frame(1.0, true);
        assert!(!tracker.active);
        let rest = tracker.sample_item(0, NavIndicatorPlace::Left, 1.0);
        assert!(rest.visible);
        assert!((rest.scale - 1.0).abs() < 1e-5);
        assert!(rest.offset.abs() < 1e-5);

        // Frame 2: select same-level item 10 -> starts 600ms stretch transition
        tracker.begin_frame(0, Some(10), false);
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 0,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 100.4,
            extent: 16.0,
        });
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 10,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 480.4,
            extent: 16.0,
        });
        tracker.resolve_frame(1.0, true);
        assert!(tracker.active);
        assert!(tracker.same_level);
        assert!((tracker.travel - 380.0).abs() < 1e-3);

        // At t = 0: incoming pill starts exactly at prev.y (480.4 + (-380.0) = 100.4)
        let f0 = tracker.sample_item(10, NavIndicatorPlace::Left, 1.0);
        assert!(f0.visible);
        assert!((f0.scale - 1.0).abs() < 1e-3);
        assert!((f0.offset + 380.0).abs() < 1e-2);

        // At t = 1/3 (0.2s): reaches peak stretch spanning prev.y..next.y+16
        let f_peak = tracker.sample_item(10, NavIndicatorPlace::Left, 1.2);
        assert!(f_peak.visible);
        assert!((f_peak.offset + 380.0).abs() < 0.5);
        assert!((f_peak.scale * 16.0 - 396.0).abs() < 0.5);

        // After 600ms: settles cleanly on item 10 with zero offset
        tracker.begin_frame(0, Some(10), false);
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 10,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 480.4,
            extent: 16.0,
        });
        tracker.resolve_frame(1.65, true);
        assert!(!tracker.active);
        let done = tracker.sample_item(10, NavIndicatorPlace::Left, 1.65);
        assert!(done.visible);
        assert!((done.scale - 1.0).abs() < 1e-5);
        assert!(done.offset.abs() < 1e-5);

        // Cross-level transition (parent x=4 -> child x=35)
        tracker.begin_frame(0, Some(11), false);
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 10,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 480.4,
            extent: 16.0,
        });
        tracker.record_anchor(NavIndicatorAnchor {
            item_id: 11,
            place: NavIndicatorPlace::Left,
            x: 35.0,
            y: 520.4,
            extent: 16.0,
        });
        tracker.resolve_frame(2.0, true);
        assert!(tracker.active);
        assert!(!tracker.same_level);
        assert!(tracker.down);
        let mid_out = tracker.sample_item(10, NavIndicatorPlace::Left, 2.3);
        let mid_in = tracker.sample_item(11, NavIndicatorPlace::Left, 2.3);
        assert!(mid_out.visible && mid_out.scale > 0.0 && mid_out.scale < 1.0);
        assert!(mid_in.visible && mid_in.scale > 0.0 && mid_in.scale < 1.0);
        assert!(mid_out.offset > 0.0); // moving down: outgoing collapses toward bottom
        assert!(mid_in.offset.abs() < 1e-5); // moving down: incoming grows from top
    }

    #[test]
    fn nav_indicator_stays_connected_when_a_group_collapses_above_the_old_selection() {
        let mut tracker = NavIndicatorTracker::default();
        let group = NavIndicatorAnchor {
            item_id: 1,
            place: NavIndicatorPlace::Left,
            x: 4.0,
            y: 154.5,
            extent: 16.0,
        };
        // Eleven children separate Basic input from Collections before collapse.
        let old = NavIndicatorAnchor {
            item_id: 2,
            y: group.y + 480.0,
            ..group
        };
        tracker.begin_frame(0, Some(old.item_id), false);
        tracker.record_anchor(old);
        tracker.resolve_frame(0.0, true);

        for (elapsed, shift) in [
            (0.0, 0.0),
            (0.04, 64.0),
            (0.1, 440.0),
            (0.2, 440.0),
            (0.3, 440.0),
        ] {
            let row = NavIndicatorAnchor {
                y: old.y - shift,
                ..old
            };
            tracker.begin_frame(0, Some(group.item_id), false);
            tracker.record_anchor(group);
            tracker.record_anchor(row);
            tracker.resolve_frame(elapsed, true);

            let incoming = tracker.sample_item(group.item_id, group.place, elapsed);
            let outgoing = tracker.sample_item(row.item_id, row.place, elapsed);
            let top = group.y + incoming.offset;
            let bottom = top + group.extent * incoming.scale;
            assert!(
                (row.y + outgoing.offset - top).abs() < 0.001,
                "at {elapsed}s"
            );
            assert!((row.extent * outgoing.scale - group.extent * incoming.scale).abs() < 0.001);
            if elapsed <= 0.2 {
                assert!((bottom - (old.y + old.extent)).abs() < 0.001);
            }
            if elapsed >= 0.2 {
                assert!((top - group.y).abs() < 0.001);
            }
        }
    }

    #[test]
    fn smooth_scroll_matches_c_160ms_cubic_and_retarget() {
        let mut s = SmoothScrollState::default();
        s.start_wheel_anim(0.0, 0.0, 0.0, 48.0, 1.0);
        // Halfway through 160ms: t = 0.5 -> eased = 1 - 0.5^3 = 0.875 -> 42.0
        let (_, y_mid, active_mid) = s.sample_wheel(1.080);
        assert!(active_mid);
        assert!((y_mid - 42.0).abs() < 0.05, "expected 42.0, got {y_mid}");

        // Mid-flight retarget at t = 0.5 to 96.0
        s.start_wheel_anim(0.0, y_mid, 0.0, 96.0, 1.080);
        let (_, y_end, active_end) = s.sample_wheel(1.240);
        assert!(!active_end);
        assert!((y_end - 96.0).abs() < 0.01);

        // Activity expansion: 0.6s hold + 0.4s fade (opacity of the slim indicator only)
        assert_eq!(s.activity_expansion(1.50), 1.0);
        let fade_mid = s.activity_expansion(1.080 + 0.8);
        assert!((fade_mid - 0.5).abs() < 0.01);
        assert_eq!(s.activity_expansion(1.080 + 1.1), 0.0);
    }

    #[test]
    fn overlay_scrollbar_stays_slim_until_pointer_expands_it() {
        assert_eq!(overlay_expansion_target(false, 0.0), 0.0);
        assert_eq!(overlay_expansion_target(false, 0.4), 0.4);
        assert_eq!(overlay_expansion_target(true, 0.0), 1.0);
        assert_eq!(overlay_expansion_target(false, 2.0), 1.0);
    }

    #[test]
    fn connected_gravity_matches_c_dip_and_coord_pose() {
        let mut st = ConnectedFlightState::default();
        let thumb = ConnectedRect {
            x: 0.0,
            y: 18.0,
            w: 96.0,
            h: 64.0,
        };
        let detail = ConnectedRect {
            x: 244.0,
            y: 18.0,
            w: 200.0,
            h: 100.0,
        };
        let _ = st.update(false, ConnectedKind::Gravity, thumb, detail, 0.0, true);
        let start = st.update(true, ConnectedKind::Gravity, thumb, detail, 0.0, true);
        assert!(start.active);
        // At peak (~0.66 * 0.30 = 0.198s): dip_y ~ 80px, shadow_z ~ 32px, dip_s == 1.0 because sizes differ
        let peak = st.update(true, ConnectedKind::Gravity, thumb, detail, 0.198, true);
        assert!(peak.active);
        assert!((peak.rect.y - 18.0 - 80.0).abs() < 1.5);
        assert!((peak.shadow_z - 32.0).abs() < 1.0);
        let expected_w = lerpf(thumb.w, detail.w, peak.progress);
        assert!((peak.rect.w - expected_w).abs() < 0.05);

        let coord_dst = ConnectedRect {
            x: 0.0,
            y: 28.0,
            w: 220.0,
            h: 44.0,
        };
        let coord = peak.coord_pose(coord_dst);
        assert!(coord.x < 0.0 && coord.opacity > 0.0 && coord.opacity < 1.0);
    }

    #[test]
    fn theme_list_retires_in_place_and_retargets_reorder() {
        let mut st = ThemeTransitionListState::default();
        st.record_container(0.0, 0.0, 600.0);
        st.record_item(1, 0.0, 0.0, 80.0, 36.0);
        st.record_item(2, 88.0, 0.0, 80.0, 36.0);
        st.record_item(3, 176.0, 0.0, 80.0, 36.0);
        let _ = st.update(&[1, 2, 3], ThemeTransitionKind::AddDelete, 88.0, 0.0, true);
        let (vis, active) = st.update(&[1, 2], ThemeTransitionKind::AddDelete, 88.0, 0.05, true);
        assert!(active);
        let ghost = vis.iter().find(|v| v.retiring).expect("retiring ghost");
        assert_eq!(ghost.id, 3);
        assert_eq!(ghost.ty, 0.0);
        assert!((ghost.ghost_rect.unwrap().x - 176.0).abs() < 0.1);
    }
}
