//! Shared date, clock, and canvas helpers for `calendar_view`, `date_picker`,
//! `time_picker`, and `looping_selector`. Ported from `vendor/fluxent`
//! (`flux_date.c`, `flux_calendar_record.c`, `flux_looping_record.c`).

mod calendar;
pub use calendar::{CalendarFields, CalendarIdentifier};

use std::f32::consts::PI;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, Font, FontWeight, Hsla, PathBuilder,
    Pixels, SharedString, TextAlign, TextRun, Window, point, px, quad,
};

use crate::theme::FluentThemeColors;
use crate::typography::UI_FONT_FAMILY;

/// Gregorian storage and event value, shared across all display calendars.
/// Algorithms match `vendor/fluxent/src/runtime/flux_date.c`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,   // 1..=31
}

impl Default for CalendarDate {
    fn default() -> Self {
        Self::today()
    }
}

impl CalendarDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        let y = year.max(1);
        let m = month.clamp(1, 12);
        let d = day.clamp(1, days_in_month(y, m));
        Self {
            year: y,
            month: m,
            day: d,
        }
    }

    pub fn is_valid(year: i32, month: u32, day: u32) -> bool {
        year >= 1 && (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
    }

    /// Pack into `YYYYMMDD` integer matching `flux_date_pack`.
    pub fn to_ymd(self) -> i32 {
        self.year * 10_000 + (self.month as i32) * 100 + self.day as i32
    }

    /// Unpack from `YYYYMMDD` integer matching `flux_date_valid`.
    pub fn from_ymd(ymd: i32) -> Option<Self> {
        if ymd <= 0 {
            return None;
        }
        let year = ymd / 10_000;
        let month = ((ymd / 100) % 100) as u32;
        let day = (ymd % 100) as u32;
        if Self::is_valid(year, month, day) {
            Some(Self { year, month, day })
        } else {
            None
        }
    }

    /// Current date derived from `SystemTime::now()` (UTC civil date).
    pub fn today() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs.div_euclid(86_400);
        Self::from_serial(days)
    }

    /// Serial day count since 1970-01-01 (`date_serial` in `flux_date.c`).
    pub fn serial(self) -> i64 {
        let y = self.year;
        let m = self.month as i32;
        let d = self.day as i32;
        let adj = y - if m <= 2 { 1 } else { 0 };
        let era = if adj >= 0 { adj } else { adj - 399 } / 400;
        let yoe = adj - era * 400;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        (era as i64) * 146_097 + (doe as i64) - 719_468
    }

    /// Inverse of `serial` (`date_from_serial` in `flux_date.c`).
    pub fn from_serial(serial: i64) -> Self {
        let z = serial + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as i32;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = mp + if mp < 10 { 3 } else { -9 };
        let y = yoe + (era as i32) * 400 + if m <= 2 { 1 } else { 0 };
        Self::new(y, m as u32, d as u32)
    }

    /// Weekday where `0 = Sunday .. 6 = Saturday` (`flux_date_weekday`).
    pub fn weekday(self) -> u32 {
        (self.serial() + 4).rem_euclid(7) as u32
    }

    /// Shift by signed day offset (`flux_date_shift`).
    pub fn shift_days(self, days: i32) -> Self {
        Self::from_serial(self.serial() + days as i64)
    }

    /// Signed number of days from `self` to `other` (`flux_date_between`).
    pub fn days_between(self, other: Self) -> i32 {
        (other.serial() - self.serial()) as i32
    }

    /// Shift by signed month offset, clamping day to last day of target month (`flux_date_shiftmonth`).
    pub fn shift_months(self, months: i32) -> Self {
        let index = self.year * 12 + (self.month as i32 - 1) + months;
        let year = index.div_euclid(12).max(1);
        let month = (index.rem_euclid(12) + 1) as u32;
        let last = days_in_month(year, month);
        Self::new(year, month, self.day.min(last))
    }

    pub fn month_name(self) -> &'static str {
        MONTH_NAMES[(self.month.clamp(1, 12) - 1) as usize]
    }

    pub fn month_short_name(self) -> &'static str {
        MONTH_SHORT_NAMES[(self.month.clamp(1, 12) - 1) as usize]
    }

    pub fn format_long(self) -> String {
        format!("{} {}, {}", self.month_name(), self.day, self.year)
    }

    pub fn format_iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn prev_month(self) -> Self {
        self.shift_months(-1)
    }

    pub fn next_month(self) -> Self {
        self.shift_months(1)
    }
}

pub const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub const MONTH_SHORT_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub const WEEKDAY_SHORT: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Returns `0 = Sunday .. 6 = Saturday`.
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    CalendarDate::new(year, month, day).weekday()
}

/// Pure-Rust clock time value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockTime {
    pub hour: u32,   // 0..24
    pub minute: u32, // 0..60
}

impl Default for ClockTime {
    fn default() -> Self {
        Self {
            hour: 10,
            minute: 30,
        }
    }
}

impl ClockTime {
    pub fn new(hour: u32, minute: u32) -> Self {
        Self {
            hour: hour % 24,
            minute: minute % 60,
        }
    }

    pub fn from_minutes(minutes: i32) -> Self {
        let m = minutes.rem_euclid(24 * 60) as u32;
        Self {
            hour: m / 60,
            minute: m % 60,
        }
    }

    pub fn to_minutes(self) -> i32 {
        (self.hour * 60 + self.minute) as i32
    }

    pub fn now() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mins = ((secs / 60) % (24 * 60)) as u32;
        Self {
            hour: mins / 60,
            minute: mins % 60,
        }
    }

    pub fn format_12h(self) -> String {
        let pm = self.hour >= 12;
        let h12 = match self.hour % 12 {
            0 => 12,
            h => h,
        };
        format!("{h12}:{:02} {}", self.minute, if pm { "PM" } else { "AM" })
    }

    pub fn format_24h(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
}

/// Simple float rect used by ported C geometry helpers.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl FRect {
    #[inline]
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn contains(self, px_x: f32, px_y: f32) -> bool {
        px_x >= self.x && px_x < self.x + self.w && px_y >= self.y && px_y < self.y + self.h
    }

    #[inline]
    pub fn deflate(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - 2.0 * dx).max(0.0),
            h: (self.h - 2.0 * dy).max(0.0),
        }
    }

    #[inline]
    pub fn to_bounds(self, ox: f32, oy: f32) -> Bounds<Pixels> {
        Bounds::from_corners(
            point(px(ox + self.x), px(oy + self.y)),
            point(px(ox + self.x + self.w), px(oy + self.y + self.h)),
        )
    }
}

#[inline]
pub(crate) fn scale_alpha(mut c: Hsla, alpha: f32) -> Hsla {
    c.a *= alpha.clamp(0.0, 1.0);
    c
}

#[inline]
pub(crate) fn paint_fill_rounded(
    bounds: Bounds<Pixels>,
    radius: f32,
    color: Hsla,
    window: &mut Window,
) {
    if color.a <= 0.0 || bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
        return;
    }
    let mut transparent = color;
    transparent.a = 0.0;
    window.paint_quad(quad(
        bounds,
        Corners::all(px(radius.max(0.0))),
        color,
        Edges::default(),
        transparent,
        BorderStyle::Solid,
    ));
}

#[inline]
pub(crate) fn paint_stroke_rounded(
    bounds: Bounds<Pixels>,
    radius: f32,
    color: Hsla,
    thick: f32,
    window: &mut Window,
) {
    if color.a <= 0.0
        || thick <= 0.0
        || bounds.size.width <= px(0.0)
        || bounds.size.height <= px(0.0)
    {
        return;
    }
    let mut transparent = color;
    transparent.a = 0.0;
    window.paint_quad(quad(
        bounds,
        Corners::all(px(radius.max(0.0))),
        transparent,
        Edges::all(px(thick)),
        color,
        BorderStyle::Solid,
    ));
}

/// Outset WinUI 3 keyboard focus visual matching `flux_rec_focus_rect`
/// (`FLUX_FOCUS_OUTER_PAD = 2px`, `thick = 2px` outer; `1px` inner) — never obscures inner chrome.
pub(crate) fn paint_focus_rect(
    rect: FRect,
    ox: f32,
    oy: f32,
    radius: f32,
    colors: &FluentThemeColors,
    window: &mut Window,
) {
    // GPUI borders stroke inward, so outset outer rect by 3px (2px outer + 1px inner)
    // to sit strictly outside `rect`, matching `flux_rec_focus_rect`.
    let outer = FRect::new(rect.x - 3.0, rect.y - 3.0, rect.w + 6.0, rect.h + 6.0);
    let inner = FRect::new(rect.x - 1.0, rect.y - 1.0, rect.w + 2.0, rect.h + 2.0);
    paint_stroke_rounded(
        outer.to_bounds(ox, oy),
        radius + 3.0,
        colors.focus_stroke_outer,
        2.0,
        window,
    );
    paint_stroke_rounded(
        inner.to_bounds(ox, oy),
        radius + 1.0,
        colors.focus_stroke_inner,
        1.0,
        window,
    );
}

/// Solid caret outline (`ic_fluent_caret_up_20_filled` U+E2BD at 8px, Y-up) matching `details_header`
/// and `L"\xEDDB"` (Up) / `L"\xEDDC"` (Down) in `flux_calendar_record.c` and `flux_looping_record.c`.
const CARET_INK_L: f32 = 1.916;
const CARET_INK_T: f32 = -5.200;
const CARET_INK_W: f32 = 4.168;
const CARET_INK_H: f32 = 2.768;

pub(crate) fn paint_solid_caret(
    rect: FRect,
    ox: f32,
    oy: f32,
    size: f32,
    down: bool,
    color: Hsla,
    window: &mut Window,
) {
    if color.a <= 0.0 || size <= 0.0 {
        return;
    }
    let cx = ox + rect.x + rect.w * 0.5;
    let cy = oy + rect.y + rect.h * 0.5;
    let rad = if down { PI } else { 0.0 };
    let (cs, sn) = (rad.cos(), rad.sin());
    let fit = (size * 0.875) / CARET_INK_W.max(CARET_INK_H);
    let map = |x: f32, y: f32| {
        let sx = (size - CARET_INK_W * fit) * 0.5 + (x - CARET_INK_L) * fit;
        let sy = (size - CARET_INK_H * fit) * 0.5 + (y - CARET_INK_T) * fit;
        let dx = sx - size * 0.5;
        let dy = sy - size * 0.5;
        point(px(cx + cs * dx - sn * dy), px(cy + sn * dx + cs * dy))
    };

    let mut path = PathBuilder::fill();
    path.move_to(map(2.320, -2.432));
    path.cubic_bezier_to(map(2.104, -2.496), map(2.245, -2.432), map(2.173, -2.453));
    path.cubic_bezier_to(map(1.952, -2.664), map(2.035, -2.539), map(1.984, -2.595));
    path.cubic_bezier_to(map(1.920, -2.880), map(1.920, -2.733), map(1.909, -2.805));
    path.cubic_bezier_to(map(2.0, -3.088), map(1.931, -2.955), map(1.957, -3.024));
    path.line_to(map(3.536, -4.976));
    path.cubic_bezier_to(map(4.0, -5.200), map(3.653, -5.125), map(3.808, -5.200));
    path.cubic_bezier_to(map(4.464, -4.976), map(4.192, -5.200), map(4.347, -5.125));
    path.line_to(map(6.0, -3.088));
    path.cubic_bezier_to(map(6.080, -2.880), map(6.043, -3.024), map(6.069, -2.955));
    path.cubic_bezier_to(map(6.048, -2.664), map(6.091, -2.805), map(6.080, -2.733));
    path.cubic_bezier_to(map(5.896, -2.496), map(6.016, -2.595), map(5.965, -2.539));
    path.cubic_bezier_to(map(5.680, -2.432), map(5.827, -2.453), map(5.755, -2.432));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Paint single-line text aligned inside `rect` (in canvas coordinates with origin `(ox, oy)`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_text_in_rect(
    rect: FRect,
    ox: f32,
    oy: f32,
    text: &str,
    font_size: f32,
    weight: FontWeight,
    align: TextAlign,
    color: Hsla,
    clip: bool,
    window: &mut Window,
    cx: &mut App,
) {
    paint_styled_text_in_rect(
        rect,
        ox,
        oy,
        text,
        font_size,
        Font {
            family: SharedString::from(UI_FONT_FAMILY),
            weight,
            ..Default::default()
        },
        align,
        color,
        clip,
        window,
        cx,
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_styled_text_in_rect(
    rect: FRect,
    ox: f32,
    oy: f32,
    text: &str,
    font_size: f32,
    font: Font,
    align: TextAlign,
    color: Hsla,
    clip: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() || color.a <= 0.0 || font_size <= 0.5 || rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let run = TextRun {
        len: text.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(font_size),
        &[run],
        None,
    );
    let origin = point(px(ox + rect.x), px(oy + rect.y));
    let mut paint_fn = |w: &mut Window| {
        let _ = shaped.paint(origin, px(rect.h), align, Some(px(rect.w)), w, cx);
    };
    if clip {
        let mask = ContentMask {
            bounds: rect.to_bounds(ox, oy),
        };
        window.with_content_mask(Some(mask), paint_fn);
    } else {
        paint_fn(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gregorian_calendar_math_matches() {
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(2026));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        // 2026-12-01 is Tuesday (2)
        assert_eq!(weekday(2026, 12, 1), 2);
        // Serial round-trip and shift math match flux_date.c
        let d = CalendarDate::new(2026, 10, 14);
        assert_eq!(CalendarDate::from_serial(d.serial()), d);
        assert_eq!(d.shift_days(18), CalendarDate::new(2026, 11, 1));
        assert_eq!(
            CalendarDate::new(2024, 1, 31).shift_months(1),
            CalendarDate::new(2024, 2, 29)
        );
        assert_eq!(
            CalendarDate::new(2026, 1, 31).shift_months(1),
            CalendarDate::new(2026, 2, 28)
        );
        assert_eq!(
            CalendarDate::from_ymd(20261014),
            Some(CalendarDate::new(2026, 10, 14))
        );
        assert_eq!(CalendarDate::new(2026, 10, 14).to_ymd(), 20261014);
        assert_eq!(CalendarDate::from_ymd(20260230), None);
    }

    #[test]
    fn clock_time_formatting_and_minutes_round_trip() {
        let t1 = ClockTime::from_minutes(14 * 60 + 30);
        assert_eq!(t1, ClockTime::new(14, 30));
        assert_eq!(t1.to_minutes(), 14 * 60 + 30);
        assert_eq!(t1.format_12h(), "2:30 PM");
        assert_eq!(t1.format_24h(), "14:30");

        let midnight = ClockTime::new(0, 5);
        assert_eq!(midnight.format_12h(), "12:05 AM");
        assert_eq!(midnight.format_24h(), "00:05");
    }
}
