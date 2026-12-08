//! Pure-Rust Fluent Design (WinUI 3) component library for GPUI.
//!
//! Refactored from `vendor/fluxent` and `vendor/oxent` into idiomatic, zero-FFI GPUI components
//! with full per-frame WinUI 3 animations and motion system.

pub mod controls;
pub mod icon;
pub mod motion;
pub mod theme;
pub mod typography;

pub use controls::*;
pub use icon::{
    FLUENT_FILLED_ICONS, FLUENT_ICONS, FontIcon, ICON_FILLED_FONT_FAMILY, ICON_FONT_FAMILY,
    ICON_OPTICAL_SCALE, font_icon, icon_optical_size, resolve_icon, resolve_icon_glyph,
};
pub use motion::{
    ANIM_EPS, ANIM_FAST_SECS, ANIM_NORMAL_SECS, ANIM_PRESS_SECS, ANIM_SLOW_SECS, ColorTween,
    ConnectedCoordPose, ConnectedFlightSample, ConnectedKind, ConnectedRect, Easing,
    FluentAnimator, FramePose, FrameTransitionSample, ImplicitTarget, ImplicitValues, MotionTween,
    NavIndicatorVisual, NavTransitionKind, ReducedMotionOverride, SCROLL_ACTIVITY_FADE_SECS,
    SCROLL_ACTIVITY_HOLD_SECS, SCROLL_EDGE_HOVER_PX, SCROLL_EXPANSION_RATE,
    SCROLL_WHEEL_DURATION_SECS, SCROLLBAR_SMALL_CHANGE, SmoothScrollState, StateAnimValues,
    ThemeItemLayout, ThemeItemVisual, ThemeTransitionKind, anim_key, chevron, cubic_bezier, curves,
    ease_out_cubic, ease_out_quad, eval_frame_pose, exp_in, exp_out, frame_duration_for,
    lerp_color, lerpf, motion_seg, nav_transition, prop_mask, query_system_animations_enabled,
};
pub use theme::{
    ActiveFluentTheme, BACKDROP_SWITCH_DELAY_MS, Backdrop, FlowDirection, FluentTheme,
    FluentThemeColors, SeverityPalette, ThemeMode, metrics, rgb_bytes, rgba_bytes, rgba_u32,
};
pub use typography::{FluentText, TypeStyle, UI_FONT_FAMILY, fluent_text};

/// Initialize the global Fluent Design theme, icon font, and animation engine inside a GPUI `App`.
pub fn init(cx: &mut gpui::App) {
    let _ = cx.text_system().add_fonts(vec![
        std::borrow::Cow::Borrowed(include_bytes!("fonts/FluentSystemIcons-Regular.ttf")),
        std::borrow::Cow::Borrowed(include_bytes!("fonts/FluentSystemIcons-Filled.ttf")),
    ]);
    FluentTheme::init(cx);
    FluentAnimator::init(cx);
    FluentImageStore::init(cx);
}
