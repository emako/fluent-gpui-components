//! Pure-Rust Fluent Design (WinUI 3) component library for GPUI.
//!
//! Refactored from `vendor/fluxent` and `vendor/oxent` into idiomatic, zero-FFI GPUI components
//! with full per-frame WinUI 3 animations and motion system.

pub mod controls;
pub mod icon;
pub mod motion;
pub mod theme;
pub mod typography;

pub use controls::alignment_grid::*;
pub use controls::animated_icon::*;
pub use controls::animated_visual_player::*;
pub use controls::auto_suggest_box::*;
pub use controls::border::*;
pub use controls::breadcrumb_bar::*;
pub use controls::button::*;
pub use controls::calendar_date_picker::*;
pub use controls::calendar_view::*;
pub use controls::camera_preview::*;
pub use controls::canvas::*;
pub use controls::card::*;
pub use controls::checkbox::*;
pub use controls::closing::{CloseDeferral, CloseRequest};
pub use controls::color_picker::*;
pub use controls::combo_box::*;
pub use controls::command::*;
pub use controls::command_bar::*;
pub use controls::constrained_box::*;
pub use controls::content_dialog::*;
pub use controls::content_sizer::*;
pub use controls::control::*;
pub use controls::date_picker::*;
pub use controls::datetime::*;
pub use controls::details_header::*;
pub use controls::details_pane::*;
pub use controls::divider::*;
pub use controls::dock_panel::*;
pub use controls::drag_drop::*;
pub use controls::dropdown_button::*;
pub use controls::equal_panel::*;
pub use controls::expander::*;
pub use controls::flip_view::*;
pub use controls::flyout::*;
pub use controls::focus_tracker::*;
pub use controls::frame::*;
pub use controls::grid::*;
pub use controls::grid_splitter::*;
pub use controls::grid_view::*;
pub use controls::headered_content_control::*;
pub use controls::headered_items_control::*;
pub use controls::headered_tree_view::*;
pub use controls::hub::*;
pub use controls::hyperlink_button::*;
pub use controls::icon_source::*;
pub use controls::image::store::{
    DecodedPayload, FluentImageSource, FluentImageStore, ImageLoadState,
};
pub use controls::image::{
    AlphaMask, FluentImage, ImageCastingSource, ImageStretch, NineGrid, compute_image_dest,
    fluent_image, measure_image_size,
};
pub use controls::image_cropper::*;
pub use controls::info_badge::*;
pub use controls::info_bar::*;
pub use controls::info_bar_panel::*;
pub use controls::ink_canvas::*;
pub use controls::ink_toolbar::*;
pub use controls::item_drag::DragItemsCompleted;
pub use controls::items_repeater::*;
pub use controls::items_view::*;
pub use controls::layout_panel::*;
pub use controls::layout_transform_control::*;
pub use controls::list_box::*;
pub use controls::list_view::*;
pub use controls::looping_selector::*;
pub use controls::map_control::*;
pub use controls::media_player_element::*;
pub use controls::media_transport_controls::*;
pub use controls::menu_bar::*;
pub use controls::menu_flyout::*;
pub use controls::metadata_control::*;
pub use controls::monochromatic_overlay_presenter::*;
pub use controls::motion_surface::*;
pub use controls::navigation_view::*;
pub use controls::number_box::*;
pub use controls::pager::*;
pub use controls::parallax_view::*;
pub use controls::person_picture::*;
pub use controls::picker_flyout::ClockIdentifier;
pub use controls::pips_pager::*;
pub use controls::pivot::*;
pub use controls::presenters::*;
pub use controls::primitives::*;
pub use controls::progress_bar::*;
pub use controls::progress_ring::*;
pub use controls::property_sizer::*;
pub use controls::radial_gauge::*;
pub use controls::radio_button::*;
pub use controls::radio_buttons::*;
pub use controls::range_selector::*;
pub use controls::rating_control::*;
pub use controls::refresh_container::*;
pub use controls::relative_panel::*;
pub use controls::repeat_button::*;
pub use controls::rich_suggest_box::*;
pub use controls::rich_text::*;
pub use controls::scroll_bar::*;
pub use controls::scroll_viewer::*;
pub use controls::segmented::*;
pub use controls::selection::SelectionChanged;
pub use controls::selector_bar::*;
pub use controls::semantic_zoom::*;
pub use controls::settings_card::*;
pub use controls::settings_expander::*;
pub use controls::slider::*;
pub use controls::split_button::*;
pub use controls::split_view::*;
pub use controls::stack_panel::*;
pub use controls::staggered_layout::*;
pub use controls::staggered_panel::*;
pub use controls::swap_chain_panel::*;
pub use controls::swipe_control::*;
pub use controls::switch_presenter::*;
pub use controls::tab_view::*;
pub use controls::tabbed_command_bar::*;
pub use controls::table_view::*;
pub use controls::task_dialog::*;
pub use controls::teaching_tip::*;
pub use controls::template_settings::*;
pub use controls::text_box::*;
pub use controls::text_input::*;
pub use controls::theme_ripple::*;
pub use controls::thumb::*;
pub use controls::tick_bar::*;
pub use controls::time_picker::*;
pub use controls::title_bar::*;
pub use controls::toggle_button::*;
pub use controls::toggle_switch::*;
pub use controls::tokenizing_text_box::*;
pub use controls::tooltip::*;
pub use controls::tree_view::*;
pub use controls::two_pane_view::*;
pub use controls::uniform_grid::*;
pub use controls::variable_sized_wrap_grid::*;
pub use controls::viewbox::*;
pub use controls::web_view2::*;
pub use controls::wrap_layout::*;
pub use controls::wrap_panel::*;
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
pub use typography::{
    FluentText, FontStretch, LineStackingStrategy, OpticalMarginAlignment, TextLineBounds,
    TextReadingOrder, TextSelectionHandle, TextTrimming, TypeStyle, UI_FONT_FAMILY, fluent_text,
};

/// Initialize the global Fluent Design theme, icon font, and animation engine inside a GPUI `App`.
pub fn init(cx: &mut gpui::App) {
    let _ = cx.text_system().add_fonts(vec![
        std::borrow::Cow::Borrowed(include_bytes!("fonts/FluentSystemIcons-Regular.ttf")),
        std::borrow::Cow::Borrowed(include_bytes!("fonts/FluentSystemIcons-Filled.ttf")),
    ]);
    FontStretch::refresh(cx);
    FluentTheme::init(cx);
    FluentAnimator::init(cx);
    FluentImageStore::init(cx);
}
