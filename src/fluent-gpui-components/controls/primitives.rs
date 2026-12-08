use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Corners, Div, Edges, Hsla, IntoElement,
    ParentElement, Pixels, Refineable, RenderOnce, Size, StyleRefinement, Styled, Window, canvas,
    div, point, px, quad,
};
use smallvec::SmallVec;

use crate::motion::{FluentAnimator, cubic_bezier, lerp_color};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

pub const POPUP_MENU_DURATION_SECS: f64 = 0.250;
pub const POPUP_FLYOUT_DURATION_SECS: f64 = 0.167;
pub const POPUP_PICKER_CLOSE_SECS: f64 = 0.167;
pub const POPUP_MENU_CLOSED_SCALE: f32 = 0.5;
pub const POPUP_FLYOUT_OFFSET_DIP: f32 = 24.0;

/// WinUI 3 popup reveal animation style ported from `FluxPopupAnimStyle` (`flux_popup.c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupAnimStyle {
    /// Bidirectional split-open clip expansion around anchor (`ComboBox`, `250ms`).
    Split,
    /// Unfolding menu reveal from 50% height (`MenuFlyout`, `MenuBar`, `AutoSuggestBox`, `250ms`).
    Menu,
    /// Bidirectional picker expansion (`250ms` open, `167ms` close collapse) (`DatePicker`, `TimePicker`).
    Picker,
    /// Slide + fade flyout entrance (`TeachingTip`, `167ms`).
    Flyout,
    /// Soft fade-in (`ToolTip`, `167ms`).
    Tooltip,
}

/// Computed clip-band geometry for `PopupAnimStyle::Split` and `PopupAnimStyle::Picker`.
#[derive(Clone, Copy, Debug)]
pub struct PopupSplitFrame {
    pub visible_top: f32,
    pub visible_h: f32,
    pub opacity: f32,
}

/// Computed reveal geometry for `PopupAnimStyle::Menu`.
#[derive(Clone, Copy, Debug)]
pub struct PopupMenuFrame {
    pub visible_h: f32,
    pub content_offset_y: f32,
    pub opacity: f32,
}

/// Step a WinUI 3 popup open/close animation timeline (`flux_popup.c:732-840`).
/// Returns `None` when completely hidden, or `Some((eased_progress, is_closing))`.
pub fn step_popup_open_progress(
    key: u64,
    open: bool,
    style: PopupAnimStyle,
    window: &Window,
    cx: &mut App,
) -> Option<(f32, bool)> {
    let animate = FluentAnimator::global(cx).animations_enabled();
    let (prev, age) = FluentAnimator::step_visual_state(key, if open { 1 } else { 0 }, cx);

    if open {
        let dur = match style {
            PopupAnimStyle::Split | PopupAnimStyle::Menu | PopupAnimStyle::Picker => {
                POPUP_MENU_DURATION_SECS
            }
            PopupAnimStyle::Flyout | PopupAnimStyle::Tooltip => POPUP_FLYOUT_DURATION_SECS,
        };
        if !animate || dur <= 0.0 || age >= dur {
            return Some((1.0, false));
        }
        FluentAnimator::schedule_frame(window, cx);
        let raw = (age / dur).clamp(0.0, 1.0) as f32;
        let eased = match style {
            PopupAnimStyle::Tooltip => raw,
            _ => cubic_bezier(raw, 0.0, 0.0, 0.0, 1.0),
        };
        Some((eased, false))
    } else if style == PopupAnimStyle::Picker
        && prev == 1
        && animate
        && age < POPUP_PICKER_CLOSE_SECS
    {
        FluentAnimator::schedule_frame(window, cx);
        let raw = (age / POPUP_PICKER_CLOSE_SECS).clamp(0.0, 1.0) as f32;
        let eased = cubic_bezier(raw, 0.0, 0.0, 0.0, 1.0);
        Some((eased, true))
    } else {
        None
    }
}

/// Exact port of `popup_split_band` (`vendor/fluxent/src/popup/flux_popup.c:593-612`).
pub fn eval_popup_split_frame(
    full_h: f32,
    closed_h: f32,
    offset_from_center: f32,
    eased: f32,
    is_picker: bool,
    closing: bool,
) -> PopupSplitFrame {
    if full_h <= 0.0 {
        return PopupSplitFrame {
            visible_top: 0.0,
            visible_h: 0.0,
            opacity: 0.0,
        };
    }
    let off = offset_from_center.abs() / full_h;
    let mut from = if is_picker {
        0.5 + 2.0 * (off - 0.25).max(0.0)
    } else {
        (closed_h / full_h).clamp(0.0, 1.0)
    };
    let mut to = (0.5 + off) * 2.0;
    if closing {
        from = to;
        to = 0.15 + 2.0 * (off - 0.425).max(0.0);
    }
    let h = full_h * (from + (to - from) * eased.clamp(0.0, 1.0));
    let top = full_h * 0.5 + offset_from_center - h * 0.5;
    // Round to integer logical pixels so `anchored().position(popup_y + visible_top)` and
    // inner `.top(-visible_top)` always sum to exact `popup_y` with zero sub-pixel jitter.
    let y0 = top.clamp(0.0, full_h).round();
    let y1 = (top + h).clamp(0.0, full_h).round();
    let opacity = if closing {
        (1.0 - eased).clamp(0.0, 1.0)
    } else {
        (0.25 + 0.75 * (eased * 2.5).clamp(0.0, 1.0)).clamp(0.0, 1.0)
    };
    PopupSplitFrame {
        visible_top: y0,
        visible_h: (y1 - y0).max(0.0),
        opacity,
    }
}

/// Exact port of `flux_popup_menutransition` (`vendor/fluxent/src/popup/flux_popup.c:871-893`).
pub fn eval_popup_menu_frame(full_h: f32, eased: f32) -> PopupMenuFrame {
    eval_popup_menu_frame_directed(full_h, eased, false)
}

/// Directed menu reveal transition (`flux_popup_menutransition` + `flux_menu_flyout.c:560-567`):
/// - `upward = false` (placed below anchor): shell unfolds downward from 50% to 100% height,
///   content translates from `+remaining` to `0` with full opacity (matching C `fluxent`).
/// - `upward = true` (flipped above anchor): shell unfolds upward from bottom edge
///   (`draw_y = pos.y + remaining`), content translates from `-2 * remaining` to `0` relative
///   to the shell's top edge (which equals `-remaining` in final popup coordinates).
pub fn eval_popup_menu_frame_directed(full_h: f32, eased: f32, upward: bool) -> PopupMenuFrame {
    let e = eased.clamp(0.0, 1.0);
    let remaining = (full_h * POPUP_MENU_CLOSED_SCALE * (1.0 - e)).round();
    PopupMenuFrame {
        visible_h: (full_h - remaining).max(0.0),
        content_offset_y: if upward { -2.0 * remaining } else { remaining },
        opacity: 1.0,
    }
}

/// WinUI 3 popup placement modes ported 1-to-1 from `FluxPlacement` (`flux_popup.c:404-488`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupPlacement {
    Bottom,
    Top,
    Left,
    Right,
    BottomEdgeLeft,
    BottomEdgeRight,
    TopEdgeLeft,
    TopEdgeRight,
    RightEdgeTop,
    LeftEdgeTop,
}

impl PopupPlacement {
    /// Primary side used for viewport overflow flip checks (`popup_side`).
    pub fn side(self) -> PopupPlacement {
        match self {
            PopupPlacement::Bottom
            | PopupPlacement::BottomEdgeLeft
            | PopupPlacement::BottomEdgeRight => PopupPlacement::Bottom,
            PopupPlacement::Top | PopupPlacement::TopEdgeLeft | PopupPlacement::TopEdgeRight => {
                PopupPlacement::Top
            }
            PopupPlacement::Right | PopupPlacement::RightEdgeTop => PopupPlacement::Right,
            PopupPlacement::Left | PopupPlacement::LeftEdgeTop => PopupPlacement::Left,
        }
    }

    /// Flip placement to the opposite side when overflowing the viewport (`popup_flip_placement`).
    pub fn flip(self) -> PopupPlacement {
        match self {
            PopupPlacement::Bottom => PopupPlacement::Top,
            PopupPlacement::Top => PopupPlacement::Bottom,
            PopupPlacement::Right => PopupPlacement::Left,
            PopupPlacement::Left => PopupPlacement::Right,
            PopupPlacement::BottomEdgeLeft => PopupPlacement::TopEdgeLeft,
            PopupPlacement::TopEdgeLeft => PopupPlacement::BottomEdgeLeft,
            PopupPlacement::BottomEdgeRight => PopupPlacement::TopEdgeRight,
            PopupPlacement::TopEdgeRight => PopupPlacement::BottomEdgeRight,
            PopupPlacement::RightEdgeTop => PopupPlacement::LeftEdgeTop,
            PopupPlacement::LeftEdgeTop => PopupPlacement::RightEdgeTop,
        }
    }

    pub fn is_top(self) -> bool {
        self.side() == PopupPlacement::Top
    }
}

/// Resolved window-space popup position & final (possibly flipped) placement (`flux_popup.c:628-660`).
#[derive(Clone, Copy, Debug)]
pub struct PopupPositionResult {
    pub x: f32,
    pub y: f32,
    pub final_placement: PopupPlacement,
}

/// Exact port of `popup_compute_position` + `popup_needs_flip` + `popup_flip_placement` +
/// `popup_clamp_window_rect` (`vendor/fluxent/src/popup/flux_popup.c:404-488`).
pub fn compute_popup_position(
    anchor: Bounds<Pixels>,
    popup_w: f32,
    popup_h: f32,
    placement: PopupPlacement,
    viewport: Size<Pixels>,
) -> PopupPositionResult {
    const GAP: f32 = 4.0;
    const MARGIN: f32 = 8.0;

    let ax = f32::from(anchor.origin.x);
    let ay = f32::from(anchor.origin.y);
    let aw = f32::from(anchor.size.width);
    let ah = f32::from(anchor.size.height);
    let win_w = f32::from(viewport.width).max(popup_w + 2.0 * MARGIN);
    let win_h = f32::from(viewport.height).max(popup_h + 2.0 * MARGIN);
    let work_left = MARGIN;
    let work_top = MARGIN;
    let work_right = win_w - MARGIN;
    let work_bottom = win_h - MARGIN;

    let raw_pos = |pl: PopupPlacement| -> (f32, f32) {
        // Exact port of `popup_anchor_is_control` (`flux_popup.c:319`):
        // `anchor->w > 0.5f || anchor->h > 0.5f` so cursor-anchored tooltips (`w = 0, h = 20`)
        // center horizontally on the cursor and sit `4px` below `anchor.y + anchor.h`.
        let anchored = aw > 0.5 || ah > 0.5;
        let g = if anchored { GAP } else { 0.0 };
        match pl {
            PopupPlacement::Bottom => (
                if anchored {
                    ax + (aw - popup_w) * 0.5
                } else {
                    ax
                },
                ay + ah + g,
            ),
            PopupPlacement::Top => (
                if anchored {
                    ax + (aw - popup_w) * 0.5
                } else {
                    ax
                },
                ay - popup_h - g,
            ),
            PopupPlacement::Right => (ax + aw + g, ay + (ah - popup_h) * 0.5),
            PopupPlacement::Left => (ax - popup_w - g, ay + (ah - popup_h) * 0.5),
            PopupPlacement::BottomEdgeLeft => (ax, ay + ah + GAP),
            PopupPlacement::BottomEdgeRight => (ax + aw - popup_w, ay + ah + GAP),
            PopupPlacement::TopEdgeLeft => (ax, ay - popup_h - GAP),
            PopupPlacement::TopEdgeRight => (ax + aw - popup_w, ay - popup_h - GAP),
            PopupPlacement::RightEdgeTop => (ax + aw + GAP, ay),
            PopupPlacement::LeftEdgeTop => (ax - popup_w - GAP, ay),
        }
    };

    let needs_flip = |pl: PopupPlacement, x: f32, y: f32| -> bool {
        match pl.side() {
            PopupPlacement::Bottom => y + popup_h > work_bottom,
            PopupPlacement::Top => y < work_top,
            PopupPlacement::Right => x + popup_w > work_right,
            PopupPlacement::Left => x < work_left,
            _ => false,
        }
    };

    let mut final_pl = placement;
    let (mut x, mut y) = raw_pos(final_pl);
    if needs_flip(final_pl, x, y) {
        let flipped = final_pl.flip();
        let (fx, fy) = raw_pos(flipped);
        if !needs_flip(flipped, fx, fy) {
            final_pl = flipped;
            x = fx;
            y = fy;
        } else {
            // Pick whichever side has less overflow
            let overflow = |px_x: f32, px_y: f32| -> f32 {
                (work_left - px_x).max(0.0)
                    + (px_x + popup_w - work_right).max(0.0)
                    + (work_top - px_y).max(0.0)
                    + (px_y + popup_h - work_bottom).max(0.0)
            };
            if overflow(fx, fy) < overflow(x, y) {
                final_pl = flipped;
                x = fx;
                y = fy;
            }
        }
    }

    // Clamp to window work rect (`popup_clamp_window_rect`)
    if x + popup_w > work_right {
        x = work_right - popup_w;
    }
    if x < work_left {
        x = work_left;
    }
    if y + popup_h > work_bottom {
        y = work_bottom - popup_h;
    }
    if y < work_top {
        y = work_top;
    }

    PopupPositionResult {
        x: x.round(),
        y: y.round(),
        final_placement: final_pl,
    }
}

/// Resolved centered ComboBox popup geometry ported 1-to-1 from `combo_layout_centered`
/// and `combo_show_centered` (`vendor/fluxent/src/controls/behavior/flux_combo_box.c:320-401`).
#[derive(Clone, Copy, Debug)]
pub struct ComboCenteredLayout {
    pub x: f32,
    pub y: f32,
    pub height: f32,
    pub scroll_y: f32,
    pub offset_from_center: f32,
}

/// Exact port of `combo_layout_centered` + `combo_show_centered` (`flux_combo_box.c:320-401`).
pub fn compute_combo_centered_layout(
    selected: Option<usize>,
    item_count: usize,
    row_h: f32,
    anchor: Bounds<Pixels>,
    popup_w: f32,
    viewport: Size<Pixels>,
) -> ComboCenteredLayout {
    const MARGIN: f32 = 4.0;
    const BORDER: f32 = 1.0;
    const MAX_H: f32 = 504.0;
    const EDGE_PAD: f32 = 8.0;

    let n = item_count as i32;
    let win_w = f32::from(viewport.width).max(popup_w + 2.0 * EDGE_PAD);
    let win_h = f32::from(viewport.height).max(row_h + 2.0 * (MARGIN + BORDER + EDGE_PAD));
    let work_top = EDGE_PAD;
    let work_h = (win_h - 2.0 * EDGE_PAD).max(row_h + 2.0 * (MARGIN + BORDER));

    let ax = f32::from(anchor.origin.x);
    let cb_y_raw = f32::from(anchor.origin.y) - work_top;
    let cb_h = f32::from(anchor.size.height).max(32.0);
    let cb_y = cb_y_raw.clamp(0.0, (work_h - cb_h).max(0.0));

    let max_side = n.min(7);
    let max_all = n.min(15);
    let center = match selected {
        Some(i) if (i as i32) < n => i as i32,
        _ => n / 2,
    };

    let calc_above = cb_y + cb_h * 0.5 - row_h * 0.5 - MARGIN;
    let mut above = calc_above.max(0.0);
    let upper = (cb_y + cb_h * 0.5 - MAX_H * 0.5).max(0.0);
    let calc_below = above + row_h + 2.0 * MARGIN;
    let mut below = calc_below.min(work_h);
    let lower = (upper + MAX_H).min(work_h);
    if calc_below > work_h {
        above = (above - calc_below + work_h).max(0.0);
    }

    let mut ia = center - 1;
    let mut ib = center + 1;
    let mut laid = 1;

    // `combo_layout_fill_above`
    while ia >= 0 && above - row_h >= upper && laid < max_side {
        above -= row_h;
        laid += 1;
        ia -= 1;
    }
    // `combo_layout_fill_below`
    while ib < n && below + row_h < lower && below - above < MAX_H && laid < max_all {
        below += row_h;
        laid += 1;
        ib += 1;
    }
    // `combo_layout_fill_rest`
    while ia >= 0 || ib < n {
        let fits = below - above + row_h <= MAX_H;
        let has_room = fits && (below + row_h < work_h || above - row_h >= 0.0) && laid < max_all;
        if !has_room {
            break;
        }
        if ia >= 0 {
            ia -= 1;
        } else {
            ib += 1;
        }
        if above - row_h <= 0.0 {
            below += row_h;
        } else {
            above -= row_h;
        }
        laid += 1;
    }

    let h = (below - above + 2.0 * BORDER).min(work_h);
    let mut y_rel = above - BORDER;
    if y_rel + h > work_h {
        y_rel = (y_rel - (y_rel + h - work_h)).max(0.0);
    }
    if y_rel < 0.0 {
        y_rel = 0.0;
    }

    let y = work_top + y_rel;
    let box_mid = work_top + cb_y + cb_h * 0.5;
    let offset_from_center = box_mid - (y + h * 0.5);
    let scroll_y = ((ia + 1).max(0) as f32) * row_h;
    let x = ax.clamp(EDGE_PAD, (win_w - EDGE_PAD - popup_w).max(EDGE_PAD));

    ComboCenteredLayout {
        x: x.round(),
        y: y.round(),
        height: h.round(),
        scroll_y,
        offset_from_center,
    }
}

/// Zero-overhead invisible tracker that records an anchor element's exact window-space
/// `Bounds<Pixels>` into `FluentAnimator` during prepaint so popups position accurately.
pub fn anchor_bounds_tracker(key: u64) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |bounds, _, cx| {
                    FluentAnimator::set_anchor_bounds(key, bounds, cx);
                },
                |_, _, _, _| {},
            )
            .size_full(),
        )
        .into_any_element()
}

const ELEVATION_HEIGHT: f32 = 3.0;
const ELEVATION_STOP1: f32 = 0.33;

/// Match GPUI's `round_half_toward_zero(logical * scale_factor)` so fill insets and
/// elevation-border masks align to exact device-pixel edges with zero seams or overlap.
#[inline]
fn round_to_device_px(logical: f32, scale_factor: f32) -> f32 {
    let v = logical * scale_factor;
    (v.abs() - 0.5).ceil().copysign(v)
}

#[inline]
fn snap_stroke_px(logical: f32, scale_factor: f32) -> f32 {
    if logical <= 0.0 {
        0.0
    } else {
        round_to_device_px(logical, scale_factor).max(1.0)
    }
}

/// Paint a WinUI 3 elevation gradient border matching `flux_rec_elevation_border`
/// (`vendor/fluxent/src/controls/draw/flux_rec_chrome.c` and `flux_fluent.h`).
///
/// - Dark mode (non-accent): top 3dp highlight band (`ctrl_stroke_secondary` -> `ctrl_stroke_default`).
/// - Light mode or accent: bottom 3dp shadow band (`ctrl_stroke_secondary` -> `ctrl_stroke_default`
///   or `ctrl_stroke_on_accent_secondary` -> `ctrl_stroke_on_accent_default`).
pub fn paint_elevation_border(
    bounds: Bounds<Pixels>,
    radius: f32,
    is_accent: bool,
    is_dark: bool,
    colors: &FluentThemeColors,
    window: &mut Window,
) {
    if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
        return;
    }

    let primary = if is_accent {
        colors.ctrl_stroke_on_accent_default
    } else {
        colors.ctrl_stroke_default
    };
    let secondary = if is_accent {
        colors.ctrl_stroke_on_accent_secondary
    } else {
        colors.ctrl_stroke_secondary
    };
    let flip = !is_dark || is_accent;

    let scale = window.scale_factor();
    let left_px = round_to_device_px(f32::from(bounds.origin.x), scale);
    let top_px = round_to_device_px(f32::from(bounds.origin.y), scale);
    let right_px =
        round_to_device_px(f32::from(bounds.origin.x + bounds.size.width), scale).max(left_px);
    let bottom_px =
        round_to_device_px(f32::from(bounds.origin.y + bounds.size.height), scale).max(top_px);
    let height_px = bottom_px - top_px;
    if height_px <= 0.0 || right_px <= left_px {
        return;
    }

    let stroke_w = metrics::STROKE_WIDTH;
    let stroke_px = snap_stroke_px(stroke_w, scale);
    let band_px = (ELEVATION_HEIGHT * scale).round().clamp(1.0, height_px);
    let pure_px = (ELEVATION_HEIGHT * ELEVATION_STOP1 * scale)
        .round()
        .clamp(stroke_px.min(band_px), band_px);
    let radii = Corners::all(px(radius));
    let widths = Edges::all(px(stroke_w));
    let mask_left = px((left_px - 1.0) / scale);
    let mask_right = px((right_px + 1.0) / scale);

    let mut paint_band = |y0_px: f32, y1_px: f32, color: Hsla| {
        if y1_px <= y0_px || color.a <= 0.0 {
            return;
        }
        // Offset by ±0.25 device px so GPUI's `cover_bounds` (floor top, ceil bottom)
        // maps adjacent bands to the exact same integer device pixel without gaps or overlap.
        let mask = ContentMask {
            bounds: Bounds::from_corners(
                point(mask_left, px((y0_px + 0.25) / scale)),
                point(mask_right, px((y1_px - 0.25) / scale)),
            ),
        };
        let mut transparent_bg = color;
        transparent_bg.a = 0.0;
        window.with_content_mask(Some(mask), |window| {
            window.paint_quad(quad(
                bounds,
                radii,
                transparent_bg,
                widths,
                color,
                BorderStyle::Solid,
            ));
        });
    };

    let ramp_start = ELEVATION_HEIGHT * ELEVATION_STOP1;
    let ramp_span = (ELEVATION_HEIGHT - ramp_start).max(0.001);

    if !flip {
        // Dark mode, non-accent: bright highlight along the top 3dp.
        paint_band(top_px, top_px + pure_px, secondary);
        let mut p = pure_px;
        while p < band_px {
            let y_mid_dp = (p + 0.5) / scale;
            let t = ((y_mid_dp - ramp_start) / ramp_span).clamp(0.0, 1.0);
            paint_band(
                top_px + p,
                top_px + p + 1.0,
                lerp_color(secondary, primary, t),
            );
            p += 1.0;
        }
        paint_band(top_px + band_px, bottom_px, primary);
    } else {
        // Light mode or accent: darker rim along the bottom 3dp.
        paint_band(top_px, bottom_px - band_px, primary);
        let mut p = band_px;
        while p > pure_px {
            let dist_from_bottom_dp = (p - 0.5) / scale;
            let t = ((dist_from_bottom_dp - ramp_start) / ramp_span).clamp(0.0, 1.0);
            paint_band(
                bottom_px - p,
                bottom_px - p + 1.0,
                lerp_color(secondary, primary, t),
            );
            p -= 1.0;
        }
        paint_band(bottom_px - pure_px, bottom_px, secondary);
    }
}

/// Paint WinUI 3 control chrome matching `flux_rec_button_chrome` (`flux_button_record.c`):
/// - Non-accent fills are inset by the 1px stroke width so semi-transparent borders never
///   double-blend over the control background.
/// - Accent fills extend to the full outer bounds beneath the on-accent border.
/// - Normal / hover states use the WinUI 3 elevation gradient border; pressed / disabled
///   states use a uniform flat stroke.
pub fn paint_control_chrome(
    bounds: Bounds<Pixels>,
    fill: Hsla,
    flat_stroke: Hsla,
    radius: f32,
    use_elevation: bool,
    is_accent: bool,
    is_dark: bool,
    colors: &FluentThemeColors,
    window: &mut Window,
) {
    if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
        return;
    }

    let stroke_w = metrics::STROKE_WIDTH;
    let scale = window.scale_factor();
    let stroke_px = snap_stroke_px(stroke_w, scale);

    if fill.a > 0.0 {
        let (fill_bounds, fill_radius) = if is_accent {
            (bounds, radius)
        } else {
            let left_px = round_to_device_px(f32::from(bounds.origin.x), scale) + stroke_px;
            let top_px = round_to_device_px(f32::from(bounds.origin.y), scale) + stroke_px;
            let right_px =
                round_to_device_px(f32::from(bounds.origin.x + bounds.size.width), scale)
                    - stroke_px;
            let bottom_px =
                round_to_device_px(f32::from(bounds.origin.y + bounds.size.height), scale)
                    - stroke_px;
            (
                Bounds::from_corners(
                    point(px(left_px / scale), px(top_px / scale)),
                    point(
                        px(right_px.max(left_px) / scale),
                        px(bottom_px.max(top_px) / scale),
                    ),
                ),
                (radius - stroke_px / scale).max(0.0),
            )
        };

        if fill_bounds.size.width > px(0.0) && fill_bounds.size.height > px(0.0) {
            let mut transparent_border = fill;
            transparent_border.a = 0.0;
            window.paint_quad(quad(
                fill_bounds,
                Corners::all(px(fill_radius)),
                fill,
                Edges::default(),
                transparent_border,
                BorderStyle::Solid,
            ));
        }
    }

    if use_elevation {
        paint_elevation_border(bounds, radius, is_accent, is_dark, colors, window);
    } else if flat_stroke.a > 0.0 {
        let mut transparent_bg = flat_stroke;
        transparent_bg.a = 0.0;
        window.paint_quad(quad(
            bounds,
            Corners::all(px(radius)),
            transparent_bg,
            Edges::all(px(stroke_w)),
            flat_stroke,
            BorderStyle::Solid,
        ));
    }
}

/// Absolute background + elevation-border layer for WinUI 3 controls (`ComboBox`, `Button`, etc.).
pub fn control_chrome_layer(
    fill: Hsla,
    flat_stroke: Hsla,
    radius: f32,
    use_elevation: bool,
    is_accent: bool,
    is_dark: bool,
    colors: FluentThemeColors,
) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    paint_control_chrome(
                        bounds,
                        fill,
                        flat_stroke,
                        radius,
                        use_elevation,
                        is_accent,
                        is_dark,
                        &colors,
                        window,
                    );
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Paint WinUI 3 text-input chrome matching `flux_rec_textbox_frame`
/// (`vendor/fluxent/src/controls/draw/flux_textbox_record.c`):
/// - Background fill inset by the 1px stroke so semi-transparent borders never double-blend.
/// - Disabled: uniform 1px `ctrl_stroke_default` rounded stroke.
/// - Unfocused: 1px rounded stroke transitioning over the bottom 2dp from
///   `ctrl_stroke_default` to `ctrl_strong_stroke_default` (bottom 1dp solid strong stroke).
/// - Focused: 1px `ctrl_stroke_default` rounded stroke above the bottom 2dp, plus a 2dp
///   `accent_default` bottom accent pill clipped to the control's rounded rectangle (`radius`).
pub fn paint_textbox_chrome(
    bounds: Bounds<Pixels>,
    fill: Hsla,
    radius: f32,
    enabled: bool,
    focused: bool,
    colors: &FluentThemeColors,
    window: &mut Window,
) {
    if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
        return;
    }

    let stroke_w = metrics::STROKE_WIDTH;
    let scale = window.scale_factor();
    let stroke_px = snap_stroke_px(stroke_w, scale);
    let left_px = round_to_device_px(f32::from(bounds.origin.x), scale);
    let top_px = round_to_device_px(f32::from(bounds.origin.y), scale);
    let right_px =
        round_to_device_px(f32::from(bounds.origin.x + bounds.size.width), scale).max(left_px);
    let bottom_px =
        round_to_device_px(f32::from(bounds.origin.y + bounds.size.height), scale).max(top_px);
    let height_px = bottom_px - top_px;
    if height_px <= 0.0 || right_px <= left_px {
        return;
    }

    // Inset fill by 1px stroke so semi-transparent borders never double-blend over the fill.
    if fill.a > 0.0 {
        let fl = left_px + stroke_px;
        let ft = top_px + stroke_px;
        let fr = (right_px - stroke_px).max(fl);
        let fb = (bottom_px - stroke_px).max(ft);
        let fill_bounds = Bounds::from_corners(
            point(px(fl / scale), px(ft / scale)),
            point(px(fr / scale), px(fb / scale)),
        );
        if fill_bounds.size.width > px(0.0) && fill_bounds.size.height > px(0.0) {
            let mut transparent_border = fill;
            transparent_border.a = 0.0;
            window.paint_quad(quad(
                fill_bounds,
                Corners::all(px((radius - stroke_px / scale).max(0.0))),
                fill,
                Edges::default(),
                transparent_border,
                BorderStyle::Solid,
            ));
        }
    }

    let radii = Corners::all(px(radius));
    let widths = Edges::all(px(stroke_w));

    if !enabled {
        let mut transparent_bg = colors.ctrl_stroke_default;
        transparent_bg.a = 0.0;
        window.paint_quad(quad(
            bounds,
            radii,
            transparent_bg,
            widths,
            colors.ctrl_stroke_default,
            BorderStyle::Solid,
        ));
        return;
    }

    let mask_left = px((left_px - 1.0) / scale);
    let mask_right = px((right_px + 1.0) / scale);

    let mut paint_stroke_band = |y0_px: f32, y1_px: f32, color: Hsla| {
        if y1_px <= y0_px || color.a <= 0.0 {
            return;
        }
        let mask = ContentMask {
            bounds: Bounds::from_corners(
                point(mask_left, px((y0_px + 0.25) / scale)),
                point(mask_right, px((y1_px - 0.25) / scale)),
            ),
        };
        let mut transparent_bg = color;
        transparent_bg.a = 0.0;
        window.with_content_mask(Some(mask), |window| {
            window.paint_quad(quad(
                bounds,
                radii,
                transparent_bg,
                widths,
                color,
                BorderStyle::Solid,
            ));
        });
    };

    if focused {
        // Focused: 1px default stroke above the bottom 2dp + solid 2dp accent pill clipped to the
        // rounded rectangle bounds (mathematically equivalent to `tb_focus_accent`'s
        // `pushcliprrect(bounds, radius)` + 2px stroke along the bottom edge).
        let accent_px = round_to_device_px(2.0, scale).max(2.0).min(height_px);
        paint_stroke_band(top_px, bottom_px - accent_px, colors.ctrl_stroke_default);

        let accent = colors.accent_default;
        if accent.a > 0.0 {
            let mut transparent_border = accent;
            transparent_border.a = 0.0;
            let pill_mask = ContentMask {
                bounds: Bounds::from_corners(
                    point(mask_left, px((bottom_px - accent_px + 0.25) / scale)),
                    point(mask_right, px((bottom_px - 0.25) / scale)),
                ),
            };
            window.with_content_mask(Some(pill_mask), |window| {
                window.paint_quad(quad(
                    bounds,
                    radii,
                    accent,
                    Edges::default(),
                    transparent_border,
                    BorderStyle::Solid,
                ));
            });
        }
    } else {
        // Unfocused: matches `tb_elevation_border(..., focused = false)` with a 2dp bottom band
        // (bottom 1dp solid `ctrl_strong_stroke_default`, next 1dp ramping to `ctrl_stroke_default`).
        let band_px = (2.0 * scale).round().clamp(1.0, height_px);
        let pure_px = (1.0 * scale).round().clamp(stroke_px.min(band_px), band_px);
        paint_stroke_band(top_px, bottom_px - band_px, colors.ctrl_stroke_default);
        let mut p = band_px;
        while p > pure_px {
            let dist_from_bottom_dp = (p - 0.5) / scale;
            let t = ((dist_from_bottom_dp - 1.0) / 1.0).clamp(0.0, 1.0);
            paint_stroke_band(
                bottom_px - p,
                bottom_px - p + 1.0,
                lerp_color(
                    colors.ctrl_strong_stroke_default,
                    colors.ctrl_stroke_default,
                    t,
                ),
            );
            p -= 1.0;
        }
        paint_stroke_band(
            bottom_px - pure_px,
            bottom_px,
            colors.ctrl_strong_stroke_default,
        );
    }
}

/// Absolute background + border + bottom focus accent pill layer for WinUI 3 text inputs
/// (`TextBox`, `PasswordBox`, `NumberBox`, `AutoSuggestBox`, editable `ComboBox`).
pub fn textbox_chrome_layer(
    fill: Hsla,
    radius: f32,
    enabled: bool,
    focused: bool,
    colors: FluentThemeColors,
) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    paint_textbox_chrome(bounds, fill, radius, enabled, focused, &colors, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// 1 physical device pixel expressed in logical pixels (matching `flux_rec_hairline`
/// from `vendor/fluxent` PR #17 so 1px hairline borders stay crisp at 100%–250% DPI).
#[inline]
pub fn hairline_px(window: &Window) -> Pixels {
    px(1.0 / window.scale_factor().max(1.0))
}

/// Paint a WinUI 3 `InnerBorderEdge` surface (matching `flux_rec_inner_border_rounded`
/// from `vendor/fluxent` PR #17):
/// - Snaps outer bounds to whole device pixels matching GPUI's `snap_bounds`.
/// - Paints `fill` strictly inside the 1-device-pixel hairline stroke on enabled edges,
///   with concentric inner corner radii so translucent strokes (`card_stroke_default`,
///   `flyout_border`) composite directly over the backdrop instead of blending over the fill.
/// - Paints the 1-device-pixel hairline stroke along enabled outer edges.
pub fn paint_inner_border_surface(
    bounds: Bounds<Pixels>,
    corners: Corners<Pixels>,
    edges: Edges<bool>,
    fill: Hsla,
    stroke: Hsla,
    window: &mut Window,
) {
    if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
        return;
    }

    let scale = window.scale_factor().max(1.0);
    let stroke_px = 1.0_f32;
    let stroke_logical = px(stroke_px / scale);

    if fill.a > 0.0 {
        let left_px = round_to_device_px(f32::from(bounds.origin.x), scale);
        let top_px = round_to_device_px(f32::from(bounds.origin.y), scale);
        let right_px =
            round_to_device_px(f32::from(bounds.origin.x + bounds.size.width), scale).max(left_px);
        let bottom_px =
            round_to_device_px(f32::from(bounds.origin.y + bounds.size.height), scale).max(top_px);

        let fill_left = left_px + if edges.left { stroke_px } else { 0.0 };
        let fill_top = top_px + if edges.top { stroke_px } else { 0.0 };
        let fill_right = right_px - if edges.right { stroke_px } else { 0.0 };
        let fill_bottom = bottom_px - if edges.bottom { stroke_px } else { 0.0 };

        if fill_right > fill_left && fill_bottom > fill_top {
            let inset_logical = stroke_px / scale;
            let inner_r = |r: Pixels, e1: bool, e2: bool| -> Pixels {
                let rv = f32::from(r);
                if rv <= 0.0 {
                    px(0.0)
                } else if e1 || e2 {
                    px((rv - inset_logical).max(0.0))
                } else {
                    r
                }
            };
            let fill_corners = Corners {
                top_left: inner_r(corners.top_left, edges.top, edges.left),
                top_right: inner_r(corners.top_right, edges.top, edges.right),
                bottom_right: inner_r(corners.bottom_right, edges.bottom, edges.right),
                bottom_left: inner_r(corners.bottom_left, edges.bottom, edges.left),
            };
            let fill_bounds = Bounds::from_corners(
                point(px(fill_left / scale), px(fill_top / scale)),
                point(px(fill_right / scale), px(fill_bottom / scale)),
            );
            let mut transparent_border = fill;
            transparent_border.a = 0.0;
            window.paint_quad(quad(
                fill_bounds,
                fill_corners,
                fill,
                Edges::default(),
                transparent_border,
                BorderStyle::Solid,
            ));
        }
    }

    if stroke.a > 0.0 && (edges.top || edges.right || edges.bottom || edges.left) {
        let border_widths = Edges {
            top: if edges.top { stroke_logical } else { px(0.0) },
            right: if edges.right { stroke_logical } else { px(0.0) },
            bottom: if edges.bottom {
                stroke_logical
            } else {
                px(0.0)
            },
            left: if edges.left { stroke_logical } else { px(0.0) },
        };
        let mut transparent_bg = stroke;
        transparent_bg.a = 0.0;
        window.paint_quad(quad(
            bounds,
            corners,
            transparent_bg,
            border_widths,
            stroke,
            BorderStyle::Solid,
        ));
    }
}

/// Absolute background + 1px hairline `InnerBorderEdge` layer for cards, info bars,
/// navigation content surfaces, and flyout shells.
pub fn inner_border_surface_layer(
    fill: Hsla,
    stroke: Hsla,
    corners: Corners<Pixels>,
    edges: Edges<bool>,
) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    paint_inner_border_surface(bounds, corners, edges, fill, stroke, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Absolute 1px hairline stroke-only overlay for composite containers (such as `Expander`,
/// `SplitView`, and `TabView`) whose children are inset by `hairline_px(window)`.
pub fn inner_border_stroke_layer(
    stroke: Hsla,
    corners: Corners<Pixels>,
    edges: Edges<bool>,
) -> AnyElement {
    let mut transparent_fill = stroke;
    transparent_fill.a = 0.0;
    inner_border_surface_layer(transparent_fill, stroke, corners, edges)
}

/// WinUI 3 Fluent Card surface (`card_bg_default`, `card_stroke_default`, 8px radius).
#[derive(IntoElement)]
pub struct Card {
    style: StyleRefinement,
    children: SmallVec<[AnyElement; 4]>,
    padding: f32,
    gap: f32,
}

impl Card {
    pub fn new() -> Self {
        Self {
            style: StyleRefinement::default(),
            children: SmallVec::new(),
            padding: 16.0,
            gap: 12.0,
        }
    }

    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Card {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let radius = px(metrics::CARD_CORNER_RADIUS);
        let mut el: Div = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(self.gap))
            .p(px(self.padding))
            .rounded(radius)
            .child(inner_border_surface_layer(
                colors.card_bg_default,
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ));
        el.style().refine(&self.style);
        el.children(self.children)
    }
}

pub fn card() -> Card {
    Card::new()
}

/// Horizontal or vertical Fluent Design divider line (`divider_stroke_default`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DividerOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(IntoElement)]
pub struct Divider {
    orientation: DividerOrientation,
    length: Option<f32>,
}

impl Divider {
    pub fn horizontal() -> Self {
        Self {
            orientation: DividerOrientation::Horizontal,
            length: None,
        }
    }

    pub fn vertical() -> Self {
        Self {
            orientation: DividerOrientation::Vertical,
            length: None,
        }
    }

    pub fn length(mut self, len: f32) -> Self {
        self.length = Some(len);
        self
    }
}

impl RenderOnce for Divider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = cx.fluent_theme().colors.divider_stroke_default;
        match self.orientation {
            DividerOrientation::Horizontal => {
                let mut el = div().h(px(1.0)).bg(color).flex_shrink_0();
                if let Some(len) = self.length {
                    el = el.w(px(len));
                } else {
                    el = el.w_full();
                }
                el
            }
            DividerOrientation::Vertical => {
                let mut el = div().w(px(1.0)).bg(color).flex_shrink_0();
                if let Some(len) = self.length {
                    el = el.h(px(len));
                } else {
                    el = el.h_full();
                }
                el
            }
        }
    }
}

pub fn divider() -> Divider {
    Divider::horizontal()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_band_masks_tile_exact_device_pixels_across_dpis() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let top_px = round_to_device_px(204.5, scale);
            let bottom_px = round_to_device_px(236.5, scale);
            let stroke_px = snap_stroke_px(metrics::STROKE_WIDTH, scale);
            let band_px = (ELEVATION_HEIGHT * scale)
                .round()
                .clamp(1.0, bottom_px - top_px);
            let pure_px = (ELEVATION_HEIGHT * ELEVATION_STOP1 * scale)
                .round()
                .clamp(stroke_px.min(band_px), band_px);

            let mut ranges = Vec::new();
            ranges.push((top_px, top_px + pure_px));
            let mut p = pure_px;
            while p < band_px {
                ranges.push((top_px + p, top_px + p + 1.0));
                p += 1.0;
            }
            ranges.push((top_px + band_px, bottom_px));

            let mut prev_ceil = top_px;
            for (y0, y1) in ranges {
                let floored_top = (((y0 + 0.25) / scale) * scale).floor();
                let ceiled_bottom = (((y1 - 0.25) / scale) * scale).ceil();
                assert_eq!(floored_top, prev_ceil, "gap or overlap at scale={scale}");
                assert_eq!(ceiled_bottom, y1, "bottom mismatch at scale={scale}");
                prev_ceil = ceiled_bottom;
            }
            assert_eq!(prev_ceil, bottom_px);
        }
    }

    #[test]
    fn inner_border_hairline_snaps_to_one_device_pixel_across_dpis() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let stroke_logical = 1.0 / scale;
            assert_eq!(
                snap_stroke_px(stroke_logical, scale),
                1.0,
                "hairline must snap to 1 device px at scale={scale}"
            );
            let outer_left = round_to_device_px(276.3333, scale);
            let outer_right = round_to_device_px(512.6667, scale);
            let fill_left = (outer_left + 1.0) / scale;
            let fill_right = (outer_right - 1.0) / scale;
            assert_eq!(round_to_device_px(fill_left, scale), outer_left + 1.0);
            assert_eq!(round_to_device_px(fill_right, scale), outer_right - 1.0);
        }
    }

    #[test]
    fn fill_inset_snaps_exactly_inside_stroke_across_dpis() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let stroke_px = snap_stroke_px(metrics::STROKE_WIDTH, scale);
            let outer_top = round_to_device_px(245.3333, scale);
            let outer_bottom = round_to_device_px(277.3333, scale);
            let fill_top_logical = (outer_top + stroke_px) / scale;
            let fill_bottom_logical = (outer_bottom - stroke_px) / scale;
            assert_eq!(
                round_to_device_px(fill_top_logical, scale),
                outer_top + stroke_px
            );
            assert_eq!(
                round_to_device_px(fill_bottom_logical, scale),
                outer_bottom - stroke_px
            );
        }
    }

    #[test]
    fn popup_split_and_menu_frames_match_fluxent_endpoints() {
        // ComboBox split open: starts at 32px around center, expands to full height 200px
        let start = eval_popup_split_frame(200.0, 32.0, 0.0, 0.0, false, false);
        let mid = eval_popup_split_frame(200.0, 32.0, 0.0, 0.5, false, false);
        let end = eval_popup_split_frame(200.0, 32.0, 0.0, 1.0, false, false);
        assert!((start.visible_h - 32.0).abs() < 0.01);
        assert!(mid.visible_h > start.visible_h && mid.visible_h < end.visible_h);
        assert!((end.visible_h - 200.0).abs() < 0.01);
        assert!((end.visible_top - 0.0).abs() < 0.01);

        // Menu unfold (`flux_popup.c:871-893`): starts at 50% height with +50% content offset
        // when opening downward (and -100% relative to the shifted top when opening upward),
        // full opacity throughout, ending at 100% / 0 offset.
        let m0 = eval_popup_menu_frame(160.0, 0.0);
        let m1 = eval_popup_menu_frame(160.0, 1.0);
        assert!((m0.visible_h - 80.0).abs() < 0.01);
        assert!((m0.content_offset_y - 80.0).abs() < 0.01);
        assert!((m0.opacity - 1.0).abs() < 0.01);
        assert!((m1.visible_h - 160.0).abs() < 0.01);
        assert!(m1.content_offset_y.abs() < 0.01);
        assert!((m1.opacity - 1.0).abs() < 0.01);

        let u0 = eval_popup_menu_frame_directed(160.0, 0.0, true);
        let u1 = eval_popup_menu_frame_directed(160.0, 1.0, true);
        assert!((u0.visible_h - 80.0).abs() < 0.01);
        assert!((u0.content_offset_y + 160.0).abs() < 0.01);
        assert!((u0.opacity - 1.0).abs() < 0.01);
        assert!((u1.visible_h - 160.0).abs() < 0.01);
        assert!(u1.content_offset_y.abs() < 0.01);
    }

    #[test]
    fn popup_position_flips_when_near_bottom_edge() {
        let viewport = Size {
            width: px(1000.0),
            height: px(600.0),
        };
        let anchor_bottom =
            Bounds::from_corners(point(px(100.0), px(540.0)), point(px(260.0), px(572.0)));
        let pos = compute_popup_position(
            anchor_bottom,
            200.0,
            180.0,
            PopupPlacement::BottomEdgeLeft,
            viewport,
        );
        assert_eq!(pos.final_placement, PopupPlacement::TopEdgeLeft);
        assert_eq!(pos.x, 100.0);
        assert_eq!(pos.y, 540.0 - 180.0 - 4.0);
    }

    #[test]
    fn combo_centered_layout_stays_within_viewport_and_aligns_selected() {
        let viewport = Size {
            width: px(1000.0),
            height: px(700.0),
        };
        let anchor = Bounds::from_corners(point(px(120.0), px(300.0)), point(px(240.0), px(332.0)));
        let layout = compute_combo_centered_layout(Some(10), 28, 36.0, anchor, 180.0, viewport);
        assert!(layout.y >= 8.0);
        assert!(layout.y + layout.height <= 692.0);
        assert!(layout.scroll_y > 0.0);
        assert!(layout.offset_from_center.abs() < layout.height * 0.5);
    }
}
