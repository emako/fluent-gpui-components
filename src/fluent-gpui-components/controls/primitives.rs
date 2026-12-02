use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Corners, Div, Edges, Hsla, IntoElement,
    ParentElement, Pixels, Refineable, RenderOnce, StyleRefinement, Styled, Window, canvas, div,
    point, px, quad,
};
use smallvec::SmallVec;

use crate::motion::lerp_color;
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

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
    let right_px = round_to_device_px(f32::from(bounds.origin.x + bounds.size.width), scale).max(left_px);
    let bottom_px = round_to_device_px(f32::from(bounds.origin.y + bounds.size.height), scale).max(top_px);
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
            paint_band(top_px + p, top_px + p + 1.0, lerp_color(secondary, primary, t));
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
            let right_px = round_to_device_px(f32::from(bounds.origin.x + bounds.size.width), scale) - stroke_px;
            let bottom_px = round_to_device_px(f32::from(bounds.origin.y + bounds.size.height), scale) - stroke_px;
            (
                Bounds::from_corners(
                    point(px(left_px / scale), px(top_px / scale)),
                    point(px(right_px.max(left_px) / scale), px(bottom_px.max(top_px) / scale)),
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
        let mut el: Div = div()
            .flex()
            .flex_col()
            .gap(px(self.gap))
            .p(px(self.padding))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .bg(colors.card_bg_default)
            .border_1()
            .border_color(colors.card_stroke_default);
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
            let band_px = (ELEVATION_HEIGHT * scale).round().clamp(1.0, bottom_px - top_px);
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
    fn fill_inset_snaps_exactly_inside_stroke_across_dpis() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let stroke_px = snap_stroke_px(metrics::STROKE_WIDTH, scale);
            let outer_top = round_to_device_px(245.3333, scale);
            let outer_bottom = round_to_device_px(277.3333, scale);
            let fill_top_logical = (outer_top + stroke_px) / scale;
            let fill_bottom_logical = (outer_bottom - stroke_px) / scale;
            assert_eq!(round_to_device_px(fill_top_logical, scale), outer_top + stroke_px);
            assert_eq!(
                round_to_device_px(fill_bottom_logical, scale),
                outer_bottom - stroke_px
            );
        }
    }
}
