//! WinUI 3 `CalendarView` ported 1-to-1 from `vendor/fluxent`:
//! - `src/render/flux_calendar_geom.h`
//! - `src/controls/behavior/flux_calendar.h`
//! - `src/controls/behavior/flux_calendar.c`
//! - `src/controls/draw/flux_calendar_record.c`

mod appearance;
use crate::{SelectionChanged, controls::selection::SelectionHandler};
pub use appearance::*;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use gpui::{
    App, Bounds, ContentMask, ElementId, FocusHandle, FontWeight, Global, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, ScrollDelta, ScrollEvent, StatefulInteractiveElement,
    Styled, TextAlign, Window, canvas, div, px,
};

use crate::controls::datetime::{
    CalendarDate, CalendarIdentifier, FRect, WEEKDAY_SHORT, paint_fill_rounded, paint_focus_rect,
    paint_solid_caret, paint_stroke_rounded, paint_text_in_rect, scale_alpha,
};
use crate::motion::{
    FluentAnimator, SCROLLBAR_SMALL_CHANGE, anim_key, cubic_bezier, ease_out_cubic,
};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

const FLUX_CAL_BORDER: f32 = 1.0;
const FLUX_CAL_DAY_CELL: f32 = 42.0;
const FLUX_CAL_WEEKS: i32 = 6;
const FLUX_CAL_YD_DIM: i32 = 4;
const FLUX_CAL_DAY_MARGIN: f32 = 1.0;
const FLUX_CAL_YD_MARGIN: f32 = 9.0;
const FLUX_CAL_NAV_GLYPH: f32 = 8.0;

const CAL_SCROLL_S: f64 = 0.25;
const CAL_WHEEL_IDLE_S: f64 = 0.12;
const CAL_HEADER_FADE_S: f64 = 0.167;
const CAL_VIEW_OUT_S: f64 = 0.15;
const CAL_VIEW_END_S: f64 = 0.5;

const CAL_NONE: i32 = -1;
const CAL_HEADER: i32 = -2;
const CAL_PREV: i32 = -3;
const CAL_NEXT: i32 = -4;

type DateToggleCallback = Rc<dyn Fn(CalendarDate, bool, &mut Window, &mut App)>;
type DateSelectCallback = Rc<dyn Fn(CalendarDate, &mut Window, &mut App)>;

/// Selection mode matching WinUI 3 `CalendarViewSelectionMode` / `XtkCalendarMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarSelectionMode {
    None,
    #[default]
    Single,
    Multiple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum CalendarViewDisplayMode {
    Month = 0,
    Year = 1,
    Decade = 2,
}

type CalView = CalendarViewDisplayMode;
impl CalView {
    fn zoom_out(self) -> Option<Self> {
        match self {
            Self::Month => Some(Self::Year),
            Self::Year => Some(Self::Decade),
            Self::Decade => None,
        }
    }

    fn zoom_in(self) -> Option<Self> {
        match self {
            Self::Decade => Some(Self::Year),
            Self::Year => Some(Self::Month),
            Self::Month => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct CalendarGeom {
    header: FRect,
    prev: FRect,
    next: FRect,
    rule_y: f32,
    views: FRect,
    weekdays: FRect,
    viewport: FRect,
    cols: i32,
    rows: i32,
    col_w: f32,
    row_h: f32,
}

const HEADER_LINE: f32 = 19.0;
const CAPTION_LINE: f32 = 16.0;
const NAV_LINE: f32 = 11.0;

#[inline]
fn cal_row_h() -> f32 {
    let header = 6.0 + 7.0 + 7.0 + 8.0 + HEADER_LINE;
    let nav = 6.0 + 7.0 + 23.0 + NAV_LINE;
    header.max(nav)
}

#[inline]
fn cal_weekday_h() -> f32 {
    1.0 + 12.0 + CAPTION_LINE + 12.0 + 1.0
}

#[inline]
fn cal_desired_size(weeks: i32) -> (f32, f32) {
    let w = 2.0 * FLUX_CAL_BORDER + 4.0 + 7.0 * FLUX_CAL_DAY_CELL;
    let h = 2.0 * FLUX_CAL_BORDER
        + cal_row_h()
        + 1.0
        + 2.0
        + cal_weekday_h()
        + 2.0
        + (weeks as f32) * FLUX_CAL_DAY_CELL
        + 2.0;
    (w, h)
}

fn cal_layout(view: CalView, w: f32, h: f32, dimensions: (i32, i32)) -> CalendarGeom {
    let inner = FRect::new(
        FLUX_CAL_BORDER,
        FLUX_CAL_BORDER,
        (w - 2.0 * FLUX_CAL_BORDER).max(0.0),
        (h - 2.0 * FLUX_CAL_BORDER).max(0.0),
    );
    let row = cal_row_h();
    let nav_w = 12.0 + 12.0 + FLUX_CAL_NAV_GLYPH;
    let right = inner.x + inner.w;
    let next = FRect::new(right - 7.0 - nav_w, inner.y + 6.0, nav_w, row - 13.0);
    let prev = FRect::new(next.x - 6.0 - nav_w, inner.y + 6.0, nav_w, row - 13.0);
    let header = FRect::new(
        inner.x + 7.0,
        inner.y + 6.0,
        (prev.x - 6.0 - inner.x - 7.0).max(0.0),
        row - 13.0,
    );
    let rule_y = inner.y + row;
    let views = FRect::new(
        inner.x,
        rule_y + 1.0,
        inner.w,
        (inner.y + inner.h - rule_y - 1.0).max(0.0),
    );
    let mut top = views.y + 2.0;
    let weekdays = FRect::new(
        views.x + 2.0,
        top,
        (views.w - 4.0).max(0.0),
        cal_weekday_h(),
    );
    if view == CalView::Month {
        top = weekdays.y + weekdays.h + 2.0;
    }
    let viewport = FRect::new(
        views.x + 2.0,
        top,
        (views.w - 4.0).max(0.0),
        (views.y + views.h - 2.0 - top).max(0.0),
    );
    let (cols, rows) = dimensions;
    let col_w = viewport.w / cols as f32;
    let row_h = viewport.h / rows as f32;
    CalendarGeom {
        header,
        prev,
        next,
        rule_y,
        views,
        weekdays,
        viewport,
        cols,
        rows,
        col_w,
        row_h,
    }
}

#[inline]
fn cal_cell_rect(g: &CalendarGeom, slot: i32, rowpos: f32) -> FRect {
    let row = slot.div_euclid(g.cols);
    let col = slot.rem_euclid(g.cols);
    FRect::new(
        g.viewport.x + col as f32 * g.col_w,
        g.viewport.y + (row as f32 - rowpos) * g.row_h,
        g.col_w,
        g.row_h,
    )
}

#[inline]
fn cal_units(calendar: CalendarIdentifier, view: CalView, a: CalendarDate, b: CalendarDate) -> i32 {
    match view {
        CalView::Month => a.days_between(b),
        CalView::Year => calendar.months_between(a, b),
        CalView::Decade => calendar.fields(b).year - calendar.fields(a).year,
    }
}
fn cal_add_units(
    calendar: CalendarIdentifier,
    view: CalView,
    date: CalendarDate,
    n: i32,
) -> CalendarDate {
    match view {
        CalView::Month => date.shift_days(n),
        CalView::Year => calendar.shift_months(date, n),
        CalView::Decade => calendar.shift_years(date, n),
    }
}
fn cal_scope_first(
    calendar: CalendarIdentifier,
    view: CalView,
    date: CalendarDate,
) -> CalendarDate {
    let y = calendar.fields(date).year;
    match view {
        CalView::Month => calendar.first_month_day(date),
        CalView::Year => calendar.to_gregorian(y, 1, 1).unwrap_or(date),
        CalView::Decade => calendar
            .to_gregorian(y.div_euclid(10) * 10, 1, 1)
            .unwrap_or(date),
    }
}
fn cal_scope_last(calendar: CalendarIdentifier, view: CalView, date: CalendarDate) -> CalendarDate {
    let parts = calendar.fields(date);
    let year = if view == CalView::Decade {
        parts.year.div_euclid(10) * 10 + 9
    } else {
        parts.year
    };
    let month = if view == CalView::Month {
        parts.month
    } else {
        calendar.months_in_year(year)
    };
    calendar
        .to_gregorian(year, month, calendar.days_in_month(year, month))
        .unwrap_or(date)
}
fn cal_add_scopes(
    calendar: CalendarIdentifier,
    view: CalView,
    date: CalendarDate,
    n: i32,
) -> CalendarDate {
    match view {
        CalView::Month => calendar.shift_months(date, n),
        CalView::Year => calendar.shift_years(date, n),
        CalView::Decade => calendar.shift_years(date, n * 10),
    }
}

#[derive(Clone, Copy, Debug)]
struct ScrollAnim {
    from: f32,
    to: f32,
    start: f64, // < 0 means inactive
}

impl Default for ScrollAnim {
    fn default() -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            start: -1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct FrozenScope {
    scope_min: CalendarDate,
    scope_max: CalendarDate,
    first: i32,
    last: i32,
}

#[derive(Clone)]
struct CalendarState {
    calendar: CalendarIdentifier,
    weeks: i32,
    year_dims: (i32, i32),
    last_display: Option<CalendarDate>,
    last_view: Option<CalView>,
    style: Rc<CalendarViewStyle>,
    day_rules: std::rc::Weak<DayRules>,
    initialized: bool,
    min_date: CalendarDate,
    max_date: CalendarDate,
    mode: CalendarSelectionMode,
    view: CalView,
    first_day: u32,
    displayed: CalendarDate,
    out_of_scope_enabled: bool,
    today_highlighted: bool,
    today: CalendarDate,
    row: [f32; 3],
    scroll: ScrollAnim,
    frozen: FrozenScope,
    wheel_free: bool,
    wheel_last: f64,
    old_view: CalView,
    view_since: f64,
    header_since: f64,
    hover: i32,
    pressed: i32,
    focus_part: i32,
    keyboard_focus: bool,
    selected: Vec<CalendarDate>,
    last_prop_date: Option<Option<CalendarDate>>,
    last_bounds: Option<Bounds<Pixels>>,
    focus_handle: FocusHandle,
}

impl CalendarState {
    fn new(cx: &mut App) -> Self {
        let today = CalendarDate::today();
        let min_date = CalendarDate::new((today.year - 100).max(1), 1, 1);
        let max_date = CalendarDate::new(today.year + 100, 12, 31);
        Self {
            initialized: false,
            calendar: Default::default(),
            weeks: FLUX_CAL_WEEKS,
            year_dims: (FLUX_CAL_YD_DIM, FLUX_CAL_YD_DIM),
            last_display: None,
            last_view: None,
            style: Rc::new(CalendarViewStyle::default()),
            day_rules: Default::default(),
            min_date,
            max_date,
            mode: CalendarSelectionMode::Single,
            view: CalView::Month,
            first_day: 0,
            displayed: today,
            out_of_scope_enabled: true,
            today_highlighted: true,
            today,
            row: [0.0; 3],
            scroll: ScrollAnim::default(),
            frozen: FrozenScope::default(),
            wheel_free: false,
            wheel_last: 0.0,
            old_view: CalView::Month,
            view_since: -1.0,
            header_since: -1.0,
            hover: CAL_NONE,
            pressed: CAL_NONE,
            focus_part: CAL_HEADER,
            keyboard_focus: false,
            selected: Vec::new(),
            last_prop_date: None,
            last_bounds: None,
            focus_handle: cx.focus_handle(),
        }
    }

    #[inline]
    fn coerce(&self, date: CalendarDate) -> CalendarDate {
        if date < self.min_date {
            self.min_date
        } else if date > self.max_date {
            self.max_date
        } else {
            date
        }
    }

    #[inline]
    fn size(&self, view: CalView) -> i32 {
        (cal_units(self.calendar, view, self.min_date, self.max_date) + 1).max(1)
    }

    #[inline]
    fn start(&self, view: CalView) -> i32 {
        if view == CalView::Month {
            ((self.min_date.weekday() as i32 - self.first_day as i32).rem_euclid(7)) as i32
        } else {
            0
        }
    }

    #[inline]
    fn date_at(&self, view: CalView, index: i32) -> CalendarDate {
        cal_add_units(self.calendar, view, self.min_date, index)
    }

    #[inline]
    fn index_of(&self, view: CalView, date: CalendarDate) -> i32 {
        cal_units(self.calendar, view, self.min_date, date)
    }

    #[inline]
    fn dims(&self, view: CalView) -> (i32, i32) {
        if view == CalView::Month {
            (7, self.weeks)
        } else {
            self.year_dims
        }
    }

    #[inline]
    fn row_of(&self, view: CalView, index: i32) -> i32 {
        let (cols, _) = self.dims(view);
        (index + self.start(view)).div_euclid(cols)
    }

    #[inline]
    fn max_row(&self, view: CalView) -> f32 {
        let (cols, rows) = self.dims(view);
        let total = (self.size(view) + self.start(view) + cols - 1) / cols;
        if total > rows {
            (total - rows) as f32
        } else {
            0.0
        }
    }

    fn scroll_progress(&self, now: f64) -> f32 {
        if self.scroll.start < 0.0 {
            return 1.0;
        }
        let t = (now - self.scroll.start) / CAL_SCROLL_S;
        if t >= 1.0 {
            1.0
        } else {
            ease_out_cubic(t.max(0.0) as f32)
        }
    }

    fn rowpos(&self, view: CalView, now: f64) -> f32 {
        if view != self.view || self.scroll.start < 0.0 {
            return self.row[view as usize];
        }
        let e = self.scroll_progress(now);
        self.scroll.from + (self.scroll.to - self.scroll.from) * e
    }

    fn visible(&self, view: CalView, rowpos: f32) -> (i32, i32) {
        let (cols, rows) = self.dims(view);
        let start = self.start(view);
        let size = self.size(view);
        let r0 = (rowpos + 0.001).floor() as i32;
        let r1 = (rowpos + rows as f32 - 0.001).ceil() as i32 - 1;
        let first = (r0 * cols - start).clamp(0, (size - 1).max(0));
        let last = ((r1 + 1) * cols - 1 - start).clamp(0, (size - 1).max(0));
        (first, last)
    }

    fn scope_of(
        &self,
        view: CalView,
        first: CalendarDate,
        last: CalendarDate,
    ) -> (CalendarDate, CalendarDate) {
        let a0 = cal_scope_first(self.calendar, view, first);
        let a1 = cal_scope_last(self.calendar, view, first);
        let mut pick = first;
        if last > a1 {
            let b0 = cal_add_units(self.calendar, view, a1, 1);
            let b1 = cal_scope_last(self.calendar, view, b0);
            let seen2 = cal_units(self.calendar, view, b0, last.min(b1)) + 1;
            let share1 = (cal_units(self.calendar, view, first, a1) + 1) as f64
                / (cal_units(self.calendar, view, a0, a1) + 1).max(1) as f64;
            let share2 = seen2 as f64 / (cal_units(self.calendar, view, b0, b1) + 1).max(1) as f64;
            if share1 < share2 {
                pick = b1;
            }
        }
        (
            self.coerce(cal_scope_first(self.calendar, view, pick)),
            self.coerce(cal_scope_last(self.calendar, view, pick)),
        )
    }

    fn scope(&self, view: CalView, rowpos: f32) -> (CalendarDate, CalendarDate) {
        let (first, last) = self.visible(view, rowpos);
        self.scope_of(view, self.date_at(view, first), self.date_at(view, last))
    }

    fn scroll_settle(&mut self, now: f64) {
        if self.scroll.start < 0.0 || self.scroll_progress(now) < 1.0 {
            return;
        }
        self.row[self.view as usize] = self.scroll.to;
        self.scroll.start = -1.0;
    }

    fn scroll_to(&mut self, row: f32, animate: bool, now: f64) {
        self.wheel_free = false;
        self.scroll_settle(now);
        let max = self.max_row(self.view);
        let at = self.rowpos(self.view, now);
        let target = row.clamp(0.0, max);
        if !animate || (target - at).abs() < 0.0001 {
            self.row[self.view as usize] = target;
            self.scroll.start = -1.0;
            return;
        }
        if self.scroll.start < 0.0 {
            let (smin, smax) = self.scope(self.view, at);
            let (first, last) = self.visible(self.view, at);
            self.frozen = FrozenScope {
                scope_min: smin,
                scope_max: smax,
                first,
                last,
            };
        }
        self.scroll = ScrollAnim {
            from: at,
            to: target,
            start: now,
        };
    }

    fn bring_into_view(&mut self, now: f64) {
        let first = self.coerce(cal_scope_first(self.calendar, self.view, self.displayed));
        let row = self.row_of(self.view, self.index_of(self.view, first)) as f32;
        self.scroll_to(row, false, now);
    }

    fn is_selected(&self, date: CalendarDate) -> bool {
        self.selected.contains(&date)
    }

    fn is_today(&self, view: CalView, date: CalendarDate) -> bool {
        match view {
            CalView::Month => date == self.today,
            CalView::Year | CalView::Decade => {
                cal_units(self.calendar, view, date, self.today) == 0
            }
        }
    }

    fn out_of_scope(&self, view: CalView, index: i32, now: f64) -> bool {
        if !self.out_of_scope_enabled {
            return false;
        }
        let date = self.date_at(view, index);
        let moving =
            self.wheel_free || (self.scroll.start >= 0.0 && self.scroll_progress(now) < 1.0);
        if view == self.view && moving {
            if index < self.frozen.first || index > self.frozen.last {
                return false;
            }
            return date < self.frozen.scope_min || date > self.frozen.scope_max;
        }
        let (s0, s1) = self.scope(view, self.rowpos(view, now));
        date < s0 || date > s1
    }

    fn weekday_label(&self, offset: usize) -> &str {
        let day = (self.first_day as usize + offset) % 7;
        self.style
            .weekdays
            .as_ref()
            .map_or(WEEKDAY_SHORT[day], |days| days[day].as_str())
    }
    fn header_text(&self, now: f64) -> String {
        let (s0, s1) = self.scope(self.view, self.rowpos(self.view, now));
        match self.view {
            CalView::Month => {
                let fields = self.calendar.fields(s0);
                format!(
                    "{} {}",
                    self.calendar.month_label(fields.year, fields.month, false),
                    self.calendar.year_label(s0)
                )
            }
            CalView::Year => self.calendar.year_label(s1),
            CalView::Decade => format!(
                "{} - {}",
                self.calendar.year_label(s0),
                self.calendar.year_label(s1)
            ),
        }
    }

    fn nav_enabled(&self, now: f64) -> (bool, bool) {
        let (first, last) = self.visible(self.view, self.rowpos(self.view, now));
        (first > 0, last + 1 < self.size(self.view))
    }

    fn copy_date(&self, view: CalView, source: CalendarDate, target: CalendarDate) -> CalendarDate {
        if view == CalView::Month {
            return self.coerce(source);
        }
        let src = self.calendar.fields(source);
        let dst = self.calendar.fields(target);
        let m = if view == CalView::Year {
            src.month
        } else {
            dst.month.min(self.calendar.months_in_year(src.year))
        };
        let day = dst.day.min(self.calendar.days_in_month(src.year, m));
        self.coerce(
            self.calendar
                .to_gregorian(src.year, m, day)
                .unwrap_or(source),
        )
    }

    fn update_displayed(&mut self, view: CalView, now: f64) {
        let rowpos = self.rowpos(view, now);
        let (first, last) = self.visible(view, rowpos);
        let first_date = self.date_at(view, first);
        let last_date = self.date_at(view, last);
        if cal_units(self.calendar, view, first_date, self.displayed) >= 0
            && cal_units(self.calendar, view, self.displayed, last_date) >= 0
        {
            return;
        }
        let (s0, _) = self.scope(view, rowpos);
        let pick = if s0 < first_date { first_date } else { s0 };
        self.displayed = self.copy_date(view, pick, self.displayed);
    }

    fn set_view(&mut self, view: CalView, keyboard: bool, now: f64) {
        if view == self.view {
            return;
        }
        self.scroll_settle(now);
        self.update_displayed(self.view, now);
        self.scroll.start = -1.0;
        self.old_view = self.view;
        self.view = view;
        self.view_since = now;
        self.header_since = now;
        self.bring_into_view(now);
        if self.focus_part >= 0 || keyboard {
            self.focus_part = self.index_of(view, self.displayed);
        }
        self.keyboard_focus = keyboard;
    }

    fn full_scope(&self, view: CalView) -> bool {
        let longest = match view {
            CalView::Month => 31,
            CalView::Year => self
                .calendar
                .months_in_year(self.calendar.fields(self.displayed).year)
                as i32,
            CalView::Decade => 10,
        };
        let (cols, rows) = self.dims(view);
        (rows - 1) * cols + 1 >= longest
    }

    fn next_scope(&self, rowpos: f32, first_date: CalendarDate, forward: bool) -> CalendarDate {
        let (s0, _) = self.scope(self.view, rowpos);
        let adjust = if forward {
            1
        } else if s0 >= first_date {
            -1
        } else {
            0
        };
        if adjust == 0 {
            return s0;
        }
        self.coerce(cal_scope_first(
            self.calendar,
            self.view,
            cal_add_scopes(self.calendar, self.view, s0, adjust),
        ))
    }

    fn navigate(&mut self, forward: bool, animate: bool, now: f64) {
        let rowpos = if self.scroll.start >= 0.0 {
            self.scroll.to
        } else {
            self.rowpos(self.view, now)
        };
        let (first, _) = self.visible(self.view, rowpos);
        let target = if self.full_scope(self.view) {
            self.next_scope(rowpos, self.date_at(self.view, first), forward)
        } else {
            let (cols, rows) = self.dims(self.view);
            let idx = first + if forward { cols * rows } else { -cols * rows };
            let clamped = idx.clamp(0, self.size(self.view) - 1);
            self.date_at(self.view, clamped)
        };
        let row = self.row_of(self.view, self.index_of(self.view, target)) as f32;
        self.scroll_to(row, animate, now);
    }

    fn day(&self, date: CalendarDate) -> CalendarViewDayItem {
        self.day_rules
            .upgrade()
            .map_or_else(|| CalendarViewDayItem::new(date), |rules| rules.item(date))
    }
    fn part_enabled(&self, part: i32, now: f64) -> bool {
        let (before, after) = self.nav_enabled(now);
        match part {
            CAL_HEADER => self.view != CalView::Decade,
            CAL_PREV => before,
            CAL_NEXT => after,
            _ => {
                part >= 0
                    && part < self.size(self.view)
                    && (self.view != CalView::Month
                        || !self.day(self.date_at(self.view, part)).is_blackout)
            }
        }
    }

    fn hit(&self, x: f32, y: f32, w: f32, h: f32, now: f64) -> i32 {
        let g = cal_layout(self.view, w, h, self.dims(self.view));
        let mut part = if g.viewport.contains(x, y) {
            let rowpos = self.rowpos(self.view, now);
            let row = ((y - g.viewport.y) / g.row_h + rowpos).floor() as i32;
            let col = ((x - g.viewport.x) / g.col_w).floor() as i32;
            if col >= 0 && col < g.cols {
                let index = row * g.cols + col - self.start(self.view);
                if index >= 0 && index < self.size(self.view) {
                    index
                } else {
                    CAL_NONE
                }
            } else {
                CAL_NONE
            }
        } else {
            CAL_NONE
        };
        if g.header.contains(x, y) {
            part = CAL_HEADER;
        }
        if g.prev.contains(x, y) {
            part = CAL_PREV;
        }
        if g.next.contains(x, y) {
            part = CAL_NEXT;
        }
        if part != CAL_NONE && self.part_enabled(part, now) {
            part
        } else {
            CAL_NONE
        }
    }

    /// Select or toggle a date in month view; returns `(events)` to emit.
    fn select_date(&mut self, date: CalendarDate) -> Vec<(CalendarDate, bool)> {
        if self.mode == CalendarSelectionMode::None
            || self.day(date).is_blackout
            || date < self.min_date
            || date > self.max_date
        {
            return Vec::new();
        }
        if let Some(pos) = self.selected.iter().position(|&d| d == date) {
            self.selected.remove(pos);
            return vec![(date, false)];
        }
        let mut events = Vec::new();
        if self.mode == CalendarSelectionMode::Single && !self.selected.is_empty() {
            for old in self.selected.drain(..) {
                events.push((old, false));
            }
        }
        self.selected.push(date);
        events.push((date, true));
        events
    }

    fn activate(&mut self, index: i32, keyboard: bool, now: f64) -> Vec<(CalendarDate, bool)> {
        let date = self.date_at(self.view, index);
        if self.view == CalView::Month {
            return self.select_date(date);
        }
        self.displayed = self.copy_date(self.view, date, self.displayed);
        self.focus_part = 0;
        if let Some(lower) = self.view.zoom_in() {
            self.set_view(lower, keyboard, now);
        }
        Vec::new()
    }

    fn invoke(
        &mut self,
        part: i32,
        keyboard: bool,
        animate: bool,
        now: f64,
    ) -> Vec<(CalendarDate, bool)> {
        if part >= 0 {
            return self.activate(part, keyboard, now);
        }
        if part == CAL_HEADER {
            if let Some(higher) = self.view.zoom_out() {
                self.set_view(higher, keyboard, now);
            }
        } else if part == CAL_PREV || part == CAL_NEXT {
            self.navigate(part == CAL_NEXT, animate, now);
        }
        Vec::new()
    }

    fn focus_index(&mut self, index: i32, now: f64) {
        let size = self.size(self.view);
        let idx = index.clamp(0, size - 1);
        self.scroll_settle(now);
        self.displayed = self.date_at(self.view, idx);
        self.focus_part = idx;
        self.keyboard_focus = true;
        self.bring_into_view(now);
    }

    fn step_animations(&mut self, now: f64, animate: bool) -> bool {
        let mut active = false;
        if self.wheel_free {
            if now - self.wheel_last >= CAL_WHEEL_IDLE_S {
                let (s0, _) = self.scope(self.view, self.row[self.view as usize]);
                self.wheel_free = false;
                let row = self.row_of(self.view, self.index_of(self.view, s0)) as f32;
                self.scroll_to(row, animate, now);
                active = true;
            } else {
                active = true;
            }
        }
        if self.scroll.start >= 0.0 {
            if now - self.scroll.start >= CAL_SCROLL_S || !animate {
                self.row[self.view as usize] = self.scroll.to;
                self.scroll.start = -1.0;
            } else {
                active = true;
            }
        }
        if self.view_since >= 0.0 {
            if !animate || now - self.view_since >= CAL_VIEW_END_S {
                self.view_since = -1.0;
            } else {
                active = true;
            }
        }
        if self.header_since >= 0.0 {
            if !animate || now - self.header_since >= CAL_HEADER_FADE_S {
                self.header_since = -1.0;
            } else {
                active = true;
            }
        }
        active
    }
}

#[derive(Default)]
struct CalendarStore {
    states: HashMap<u64, CalendarState>,
}

impl Global for CalendarStore {}

impl CalendarStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut CalendarState) -> R) -> R {
        Self::ensure(cx);
        let needs_insert = !cx.global::<Self>().states.contains_key(&key);
        if needs_insert {
            let st = CalendarState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

type DayCallback = Rc<dyn Fn(CalendarDate, &mut CalendarViewDayItem)>;
#[derive(Default)]
struct DayRules {
    blackout: BTreeSet<CalendarDate>,
    customize: Option<DayCallback>,
}
impl DayRules {
    fn item(&self, date: CalendarDate) -> CalendarViewDayItem {
        let mut item = CalendarViewDayItem::new(date);
        if let Some(customize) = &self.customize {
            customize(date, &mut item);
        }
        item.is_blackout |= self.blackout.contains(&date);
        item
    }
}
#[derive(IntoElement)]
pub struct CalendarView {
    settings: Option<crate::TemplateSettingsHandle<CalendarViewTemplateSettings>>,
    calendar: CalendarIdentifier,
    rules: DayRules,
    config: CalendarViewStyle,
    weeks: i32,
    year_dims: (i32, i32),
    dates: Option<Vec<CalendarDate>>,
    display: Option<CalendarDate>,
    view: Option<CalView>,
    changed: Option<SelectionHandler<CalendarDate>>,
    id: ElementId,
    date: Option<Option<CalendarDate>>,
    min_date: Option<CalendarDate>,
    max_date: Option<CalendarDate>,
    first_day: u32,
    today: CalendarDate,
    selection_mode: CalendarSelectionMode,
    today_highlighted: bool,
    out_of_scope_enabled: bool,
    enabled: bool,
    on_date: Option<DateToggleCallback>,
    on_select: Option<DateSelectCallback>,
}

impl CalendarView {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<CalendarViewTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            settings: None,
            id: id.into(),
            date: None,
            rules: Default::default(),
            config: Default::default(),
            calendar: Default::default(),
            weeks: FLUX_CAL_WEEKS,
            year_dims: (FLUX_CAL_YD_DIM, FLUX_CAL_YD_DIM),
            dates: None,
            display: None,
            view: None,
            changed: None,
            min_date: None,
            max_date: None,
            first_day: 0,
            today: CalendarDate::today(),
            selection_mode: CalendarSelectionMode::Single,
            today_highlighted: true,
            out_of_scope_enabled: true,
            enabled: true,
            on_date: None,
            on_select: None,
        }
    }

    pub fn calendar_identifier(mut self, calendar: CalendarIdentifier) -> Self {
        self.calendar = calendar;
        self
    }
    pub fn desired_size(&self) -> (f32, f32) {
        cal_desired_size(self.weeks)
    }
    pub fn style(mut self, style: CalendarViewStyle) -> Self {
        self.config = style;
        self
    }
    pub fn number_of_weeks_in_view(mut self, weeks: usize) -> Self {
        self.weeks = weeks.clamp(2, 8) as i32;
        self
    }
    pub fn year_decade_display_dimensions(mut self, columns: usize, rows: usize) -> Self {
        self.year_dims = (columns.clamp(1, 12) as i32, rows.clamp(1, 12) as i32);
        self
    }
    pub fn display_date(mut self, date: CalendarDate) -> Self {
        self.display = Some(date);
        self
    }
    pub fn display_mode(mut self, mode: CalendarViewDisplayMode) -> Self {
        self.view = Some(mode);
        self
    }
    pub fn group_label_visible(mut self, visible: bool) -> Self {
        self.config.group_label_visible = visible;
        self
    }
    /// Weekday names start with Sunday. first_day_of_week rotates the labels.
    pub fn day_of_week_format(mut self, labels: [impl Into<String>; 7]) -> Self {
        self.config.weekdays = Some(labels.map(Into::into));
        self
    }
    pub fn selected_dates(mut self, dates: impl IntoIterator<Item = CalendarDate>) -> Self {
        self.dates = Some(dates.into_iter().collect());
        self
    }
    pub fn blackout_dates(mut self, dates: impl IntoIterator<Item = CalendarDate>) -> Self {
        self.rules.blackout = dates.into_iter().collect();
        self
    }
    /// Called for painting and hit testing. Keep this function deterministic.
    pub fn on_day_item_changing(
        mut self,
        f: impl Fn(CalendarDate, &mut CalendarViewDayItem) + 'static,
    ) -> Self {
        self.rules.customize = Some(Rc::new(f));
        self
    }
    pub fn on_selected_dates_changed(
        mut self,
        f: impl Fn(SelectionChanged<CalendarDate>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn day_item(&self, date: CalendarDate) -> CalendarViewDayItem {
        self.rules.item(date)
    }
    pub fn is_date_enabled(&self, date: CalendarDate) -> bool {
        let min = self
            .min_date
            .unwrap_or_else(|| CalendarDate::new(self.today.year - 100, 1, 1));
        let max = self
            .max_date
            .unwrap_or_else(|| CalendarDate::new(self.today.year + 100, 12, 31))
            .max(min);
        self.enabled && date >= min && date <= max && !self.day_item(date).is_blackout
    }
    pub fn effective_selected_dates(&self) -> Vec<CalendarDate> {
        let mut dates = self
            .dates
            .clone()
            .unwrap_or_else(|| self.date.flatten().into_iter().collect());
        dates.retain(|d| self.is_date_enabled(*d));
        dates.sort_unstable();
        dates.dedup();
        match self.selection_mode {
            CalendarSelectionMode::Single => dates.truncate(1),
            CalendarSelectionMode::None => dates.clear(),
            _ => {}
        }
        dates
    }

    /// Set the initial or controlled selected date (`None` = no selection).
    pub fn date(mut self, date: Option<CalendarDate>) -> Self {
        self.date = Some(date);
        self
    }

    /// Convenience alias for `.date(Some(date))`.
    pub fn selected(mut self, date: CalendarDate) -> Self {
        self.date = Some(Some(date));
        self
    }

    pub fn selection_mode(mut self, mode: CalendarSelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    pub fn min_date(mut self, min_date: CalendarDate) -> Self {
        self.min_date = Some(min_date);
        self
    }

    pub fn max_date(mut self, max_date: CalendarDate) -> Self {
        self.max_date = Some(max_date);
        self
    }

    /// `0 = Sunday .. 6 = Saturday`.
    pub fn first_day_of_week(mut self, day: u32) -> Self {
        self.first_day = day % 7;
        self
    }

    pub fn today(mut self, today: CalendarDate) -> Self {
        self.today = today;
        self
    }

    pub fn today_highlighted(mut self, highlighted: bool) -> Self {
        self.today_highlighted = highlighted;
        self
    }

    pub fn out_of_scope_enabled(mut self, enabled: bool) -> Self {
        self.out_of_scope_enabled = enabled;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Callback receiving `(date, is_selected)` on every selection change,
    /// matching `XTK_EVENT_DATE_SELECT`.
    pub fn on_date(
        mut self,
        f: impl Fn(CalendarDate, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_date = Some(Rc::new(f));
        self
    }

    /// Convenience callback receiving the newly selected date when selected.
    pub fn on_select(mut self, f: impl Fn(CalendarDate, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalendarViewTemplateSettings {
    pub min_view_width: f32,
    pub header_text: String,
    pub week_days: [String; 7],
    pub has_more_content_before: bool,
    pub has_more_content_after: bool,
    pub has_more_views: bool,
    pub clip_rect: gpui::Bounds<gpui::Pixels>,
    pub center_x: f32,
    pub center_y: f32,
}
pub fn calendar_view(id: impl Into<ElementId>) -> CalendarView {
    CalendarView::new(id)
}

fn cal_spline(t: f32) -> f32 {
    cubic_bezier(t.clamp(0.0, 1.0), 0.0, 0.0, 0.0, 1.0)
}

#[derive(Clone, Copy)]
struct ItemVisualState {
    today: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    out_of_scope: bool,
    enabled: bool,
}

fn cal_item_colors(t: &FluentThemeColors, s: &ItemVisualState) -> (Hsla, Hsla, Hsla) {
    let clear = gpui::transparent_black();
    let fill = if !s.enabled {
        if s.today { t.accent_disabled } else { clear }
    } else if s.today {
        if s.pressed {
            t.accent_tertiary
        } else if s.hovered {
            t.accent_secondary
        } else {
            t.accent_default
        }
    } else if s.pressed {
        t.subtle_fill_tertiary
    } else if s.hovered {
        t.subtle_fill_secondary
    } else {
        clear
    };

    let border = if s.today {
        if s.enabled { clear } else { t.accent_disabled }
    } else if s.selected && !s.enabled {
        t.accent_disabled
    } else if s.selected {
        if s.pressed {
            t.subtle_fill_tertiary
        } else if s.hovered {
            t.accent_secondary
        } else {
            t.accent_default
        }
    } else if s.pressed {
        t.subtle_fill_tertiary
    } else if s.hovered {
        t.subtle_fill_secondary
    } else {
        clear
    };

    let text = if s.enabled {
        if s.today {
            t.text_on_accent_primary
        } else if s.selected {
            if s.pressed {
                t.accent_text_tertiary
            } else {
                t.accent_text_primary
            }
        } else if s.pressed {
            if s.out_of_scope {
                t.text_tertiary
            } else {
                t.text_secondary
            }
        } else if s.out_of_scope {
            if s.hovered {
                t.text_primary
            } else {
                t.text_secondary
            }
        } else {
            t.text_primary
        }
    } else if s.today {
        t.text_on_accent_primary
    } else if s.selected {
        t.accent_text_disabled
    } else {
        t.text_disabled
    };

    (fill, border, text)
}

#[inline]
fn scale_rect_around(r: FRect, cx: f32, cy: f32, scale: f32) -> FRect {
    FRect::new(
        cx + (r.x - cx) * scale,
        cy + (r.y - cy) * scale,
        r.w * scale,
        r.h * scale,
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_cal_view(
    st: &CalendarState,
    view: CalView,
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
    scale: f32,
    alpha: f32,
    enabled: bool,
    focused: bool,
    now: f64,
    colors: &FluentThemeColors,
    window: &mut Window,
    cx: &mut App,
) {
    if alpha <= 0.001 {
        return;
    }
    let g = cal_layout(view, w, h, st.dims(view));
    let pivot_x = g.views.x + g.views.w * 0.5;
    let pivot_y = g.views.y + g.views.h * 0.5;

    // Weekday row in Month view
    if view == CalView::Month {
        let wd_color = scale_alpha(
            if enabled {
                colors.text_primary
            } else {
                colors.text_disabled
            },
            alpha,
        );
        let col_w = g.weekdays.w / 7.0;
        for i in 0..7 {
            let r = scale_rect_around(
                FRect::new(
                    g.weekdays.x + i as f32 * col_w,
                    g.weekdays.y,
                    col_w,
                    g.weekdays.h,
                ),
                pivot_x,
                pivot_y,
                scale,
            );
            let label = st.weekday_label(i);
            paint_text_in_rect(
                r,
                ox,
                oy,
                label,
                12.0 * scale,
                FontWeight::SEMIBOLD,
                TextAlign::Center,
                wd_color,
                false,
                window,
                cx,
            );
        }
    }

    // Clipped item grid
    let vp_scaled = scale_rect_around(g.viewport, pivot_x, pivot_y, scale);
    let vp_mask = ContentMask {
        bounds: vp_scaled.to_bounds(ox, oy),
    };

    let rowpos = st.rowpos(view, now);
    let start = st.start(view);
    let size = st.size(view);
    let first_row = rowpos.floor() as i32;

    window.with_content_mask(Some(vp_mask), |window| {
        for slot in (first_row * g.cols)..((first_row + g.rows + 1) * g.cols) {
            let index = slot - start;
            if index < 0 || index >= size {
                continue;
            }
            let cell = cal_cell_rect(&g, slot, rowpos);
            let style = &st.style;
            let margin = if view == CalView::Month {
                style.day_item.margin.unwrap_or(FLUX_CAL_DAY_MARGIN)
            } else {
                style.month_year_item.margin.unwrap_or(FLUX_CAL_YD_MARGIN)
            };
            let margin = margin.max(0.).min((cell.w.min(cell.h) * 0.5 - 1.).max(0.));
            let item = scale_rect_around(cell.deflate(margin, margin), pivot_x, pivot_y, scale);
            let radius = style
                .calendar_item_corner_radius
                .map_or(item.w.min(item.h) * 0.5, |r| r.max(0.) * scale);
            let date = st.date_at(view, index);
            let day = if view == CalView::Month {
                st.day(date)
            } else {
                CalendarViewDayItem::new(date)
            };
            let live = view == st.view;
            let s = ItemVisualState {
                today: st.today_highlighted && st.is_today(view, date),
                selected: view == CalView::Month && st.is_selected(date),
                hovered: live && st.hover == index,
                pressed: live && st.pressed == index && st.hover == index,
                out_of_scope: st.out_of_scope(view, index, now),
                enabled: enabled && !day.is_blackout,
            };
            let (fill, border, text_col) = style.colors(colors, &s, &day);
            let fill = scale_alpha(fill, alpha);
            let border = scale_alpha(border, alpha);
            let text_col = scale_alpha(text_col, alpha);

            paint_fill_rounded(item.to_bounds(ox, oy), radius, fill, window);
            paint_stroke_rounded(
                item.to_bounds(ox, oy),
                (radius - 0.5).max(0.0),
                border,
                style.calendar_item_border_thickness.unwrap_or(1.).max(0.) * scale,
                window,
            );
            if s.today && s.selected {
                let inner = item.deflate(1.0, 1.0);
                let ink = scale_alpha(
                    style
                        .today_selected_inner_border_brush
                        .unwrap_or(colors.text_on_accent_primary),
                    alpha,
                );
                paint_stroke_rounded(
                    inner.to_bounds(ox, oy),
                    (radius - 1.5).max(0.0),
                    ink,
                    1.0,
                    window,
                );
            }

            let fields = st.calendar.fields(date);
            let label = match view {
                CalView::Month => fields.day.to_string(),
                CalView::Year => st.calendar.month_label(fields.year, fields.month, true),
                CalView::Decade => st.calendar.year_label(date),
            };
            style.paint_label(
                view,
                st.calendar,
                &s,
                &day,
                item,
                ox,
                oy,
                &label,
                scale,
                text_col,
                alpha,
                window,
                cx,
            );
            if live
                && enabled
                && focused
                && st.keyboard_focus
                && st.focus_part == index
                && (scale - 1.0).abs() < 0.01
            {
                if let Some(ink) = style.focus_border_brush {
                    let mut palette = colors.clone();
                    palette.focus_stroke_outer = ink;
                    paint_focus_rect(item, ox, oy, radius, &palette, window);
                } else {
                    paint_focus_rect(item, ox, oy, radius, colors, window);
                }
            }
        }
    });
}

fn dispatch_calendar_events(
    key: u64,
    changed: &Option<SelectionHandler<CalendarDate>>,
    events: Vec<(CalendarDate, bool)>,
    on_date: &Option<DateToggleCallback>,
    on_select: &Option<DateSelectCallback>,
    window: &mut Window,
    cx: &mut App,
) {
    if !events.is_empty()
        && let Some(cb) = changed
    {
        let mut dates = CalendarStore::with_state(key, cx, |st| st.selected.clone());
        dates.sort_unstable();
        cb(
            SelectionChanged {
                selected: dates,
                added: events
                    .iter()
                    .filter_map(|(d, set)| set.then_some(*d))
                    .collect(),
                removed: events
                    .iter()
                    .filter_map(|(d, set)| (!set).then_some(*d))
                    .collect(),
            },
            window,
            cx,
        );
    }
    for (date, selected) in events {
        if let Some(cb) = on_date {
            cb(date, selected, window, cx);
        }
        if selected {
            if let Some(cb) = on_select {
                cb(date, window, cx);
            }
        }
    }
}

impl RenderOnce for CalendarView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let enabled = self.enabled;
        let (desired_w, desired_h) = cal_desired_size(self.weeks);
        let rules = Rc::new(self.rules);
        // Keep callbacks bounded by the mounted element's lifetime, even though
        // the animation store holds long-lived geometry snapshots.
        let owner = window.use_keyed_state(("calendar-days", key), cx, |_, _| {
            std::cell::RefCell::new(rules.clone())
        });
        owner.read(cx).replace(rules.clone());

        let (focus_handle, needs_frame, snapshot) = CalendarStore::with_state(key, cx, |st| {
            let today = self.today;
            let default_min = CalendarDate::new((today.year - 100).max(1), 1, 1);
            let default_max = CalendarDate::new(today.year + 100, 12, 31);
            let min_date = self.min_date.unwrap_or(default_min);
            let max_date = self.max_date.unwrap_or(default_max).max(min_date);

            let layout_changed = st.calendar != self.calendar
                || st.weeks != self.weeks
                || st.year_dims != self.year_dims;
            st.calendar = self.calendar;
            st.weeks = self.weeks;
            st.year_dims = self.year_dims;
            st.style = Rc::new(self.config);
            st.day_rules = Rc::downgrade(&rules);
            let range_changed = layout_changed
                || !st.initialized
                || st.min_date != min_date
                || st.max_date != max_date
                || st.first_day != self.first_day;

            st.min_date = min_date;
            st.max_date = max_date;
            st.first_day = self.first_day;
            st.today = today;
            st.today_highlighted = self.today_highlighted;
            st.out_of_scope_enabled = self.out_of_scope_enabled;

            if st.mode != self.selection_mode {
                st.mode = self.selection_mode;
                match st.mode {
                    CalendarSelectionMode::None => st.selected.clear(),
                    CalendarSelectionMode::Single if st.selected.len() > 1 => {
                        st.selected.truncate(1);
                    }
                    _ => {}
                }
            }

            if !st.initialized {
                st.initialized = true;
                st.displayed = st.coerce(today);
                if let Some(Some(d)) = self.date {
                    let coerced = st.coerce(d);
                    if st.mode != CalendarSelectionMode::None {
                        st.selected.clear();
                        st.selected.push(coerced);
                    }
                    st.displayed = coerced;
                }
                st.last_prop_date = self.date;
                st.bring_into_view(now);
            } else {
                if range_changed {
                    st.selected
                        .retain(|&d| d >= st.min_date && d <= st.max_date);
                    st.displayed = st.coerce(st.displayed);
                    st.bring_into_view(now);
                }
                if self.date.is_some() && self.date != st.last_prop_date {
                    st.last_prop_date = self.date;
                    let already_matches = match self.date.flatten() {
                        Some(d) => st.selected.len() == 1 && st.selected[0] == d,
                        None => st.selected.is_empty(),
                    };
                    if !already_matches {
                        st.selected.clear();
                        if let Some(Some(d)) = self.date {
                            if d >= st.min_date
                                && d <= st.max_date
                                && st.mode != CalendarSelectionMode::None
                            {
                                st.selected.push(d);
                                st.displayed = d;
                                st.bring_into_view(now);
                            }
                        }
                    }
                }
            }

            if let Some(mut dates) = self.dates {
                dates.sort_unstable();
                dates.dedup();
                st.selected = dates;
            }
            st.selected
                .retain(|d| *d >= min_date && *d <= max_date && !rules.item(*d).is_blackout);
            match st.mode {
                CalendarSelectionMode::Single => st.selected.truncate(1),
                CalendarSelectionMode::None => st.selected.clear(),
                _ => {}
            }
            if st.last_display != self.display || st.last_view != self.view {
                if let Some(mode) = self.view {
                    st.view = mode;
                    st.view_since = -1.;
                }
                if let Some(date) = self.display {
                    st.displayed = st.coerce(date);
                }
                st.last_display = self.display;
                st.last_view = self.view;
                st.bring_into_view(now);
            }
            if !enabled {
                st.hover = CAL_NONE;
                st.pressed = CAL_NONE;
            }

            let animating = st.step_animations(now, animate);
            (st.focus_handle.clone(), animating, st.clone())
        });

        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        let focused = focus_handle.is_focused(window);
        let changed_click = self.changed.clone();
        let changed_key = self.changed;
        let on_date_click = self.on_date.clone();
        let on_select_click = self.on_select.clone();
        let on_date_key = self.on_date;
        let on_select_key = self.on_select;
        let fh_down = focus_handle.clone();

        let paint_colors = colors.clone();
        let settings = self.settings.map(|h| h.bind(key, window));
        let paint_st = snapshot;
        let nav_scales = [CAL_PREV, CAL_NEXT].map(|part| {
            crate::controls::animated_icon::navigation_scale(
                key,
                part == CAL_NEXT,
                enabled && paint_st.pressed == part && paint_st.hover == part,
                window,
                cx,
            )
        });

        div()
            .id(self.id)
            .track_focus(&focus_handle.clone().tab_stop(enabled))
            .w(px(desired_w))
            .h(px(desired_h))
            .flex_shrink_0()
            .cursor_default()
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                if !enabled {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let changed = CalendarStore::with_state(key, cx, |st| {
                    let Some(b) = st.last_bounds else {
                        return false;
                    };
                    let lx = f32::from(ev.position.x - b.origin.x);
                    let ly = f32::from(ev.position.y - b.origin.y);
                    let w = f32::from(b.size.width);
                    let h = f32::from(b.size.height);
                    let hit = st.hit(lx, ly, w, h, now);
                    let old_hover = st.hover;
                    let old_pressed = st.pressed;
                    if st.pressed != CAL_NONE && st.pressed != hit {
                        st.pressed = CAL_NONE;
                    }
                    st.hover = hit;
                    st.hover != old_hover || st.pressed != old_pressed
                });
                if changed {
                    window.refresh();
                }
            })
            .on_hover(move |hovered, window, cx| {
                if !*hovered {
                    let changed = CalendarStore::with_state(key, cx, |st| {
                        let c = st.hover != CAL_NONE || st.pressed != CAL_NONE;
                        st.hover = CAL_NONE;
                        st.pressed = CAL_NONE;
                        c
                    });
                    if changed {
                        window.refresh();
                    }
                }
            })
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                window.focus(&fh_down, cx);
                let now = FluentAnimator::global(cx).now();
                CalendarStore::with_state(key, cx, |st| {
                    st.keyboard_focus = false;
                    if let Some(b) = st.last_bounds {
                        let lx = f32::from(ev.position.x - b.origin.x);
                        let ly = f32::from(ev.position.y - b.origin.y);
                        let w = f32::from(b.size.width);
                        let h = f32::from(b.size.height);
                        let hit = st.hit(lx, ly, w, h, now);
                        st.pressed = hit;
                        st.hover = hit;
                    }
                });
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                if !enabled {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                let events = CalendarStore::with_state(key, cx, |st| {
                    let part = st.pressed;
                    st.pressed = CAL_NONE;
                    st.keyboard_focus = false;
                    let Some(b) = st.last_bounds else {
                        return Vec::new();
                    };
                    let lx = f32::from(ev.position.x - b.origin.x);
                    let ly = f32::from(ev.position.y - b.origin.y);
                    let w = f32::from(b.size.width);
                    let h = f32::from(b.size.height);
                    let hit = st.hit(lx, ly, w, h, now);
                    if part == CAL_NONE || part != hit {
                        return Vec::new();
                    }
                    if part >= 0 {
                        st.displayed = st.date_at(st.view, part);
                        st.focus_part = part;
                    }
                    st.invoke(part, false, animate, now)
                });
                dispatch_calendar_events(
                    key,
                    &changed_click,
                    events,
                    &on_date_click,
                    &on_select_click,
                    window,
                    cx,
                );
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
            .on_scroll(move |ev: &ScrollEvent, window, cx| {
                if !enabled {
                    return;
                }
                let (wheel_y, smooth_pan) = match ev.delta {
                    ScrollDelta::Lines(pt) => {
                        let wy = pt.y / 3.0;
                        let is_frac = (wy - wy.round()).abs() > 0.001;
                        (wy, is_frac)
                    }
                    ScrollDelta::Pixels(pt) => (f32::from(pt.y) / SCROLLBAR_SMALL_CHANGE, true),
                };
                if wheel_y.abs() < 0.0001 {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                let consumed = CalendarStore::with_state(key, cx, |st| {
                    if st.wheel_free || smooth_pan {
                        st.scroll_settle(now);
                        let at = st.rowpos(st.view, now);
                        if !st.wheel_free {
                            let (s0, s1) = st.scope(st.view, at);
                            let (first, last) = st.visible(st.view, at);
                            st.frozen = FrozenScope {
                                scope_min: s0,
                                scope_max: s1,
                                first,
                                last,
                            };
                        }
                        let (w, h) = st
                            .last_bounds
                            .map(|b| (f32::from(b.size.width), f32::from(b.size.height)))
                            .unwrap_or((desired_w, desired_h));
                        let g = cal_layout(st.view, w, h, st.dims(st.view));
                        let max = st.max_row(st.view);
                        let row_h = if g.row_h > 0.0 {
                            g.row_h
                        } else {
                            FLUX_CAL_DAY_CELL
                        };
                        let row = (at - wheel_y * SCROLLBAR_SMALL_CHANGE / row_h).clamp(0.0, max);
                        st.row[st.view as usize] = row;
                        st.scroll.start = -1.0;
                        st.wheel_free = true;
                        st.wheel_last = now;
                        return true;
                    }
                    let (before, after) = st.nav_enabled(now);
                    if (wheel_y > 0.0 && before) || (wheel_y < 0.0 && after) {
                        st.navigate(wheel_y < 0.0, animate, now);
                    }
                    true
                });
                if consumed {
                    cx.stop_propagation();
                    FluentAnimator::schedule_frame(window, cx);
                    window.refresh();
                }
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                let key_str = ev.keystroke.key.as_str();
                let mods = ev.keystroke.modifiers;

                let (handled, events) = CalendarStore::with_state(key, cx, |st| {
                    // Tab cycles Header -> Prev -> Next -> Grid (matching calendar_on_tab)
                    if key_str == "tab" && !mods.control && !mods.alt {
                        let slot = if st.focus_part >= 0 {
                            3
                        } else if st.focus_part == CAL_HEADER {
                            0
                        } else if st.focus_part == CAL_PREV {
                            1
                        } else {
                            2
                        };
                        let step: i32 = if mods.shift { -1 } else { 1 };
                        let mut next_slot = slot + step;
                        while (0..=3).contains(&next_slot) {
                            let part = match next_slot {
                                0 => CAL_HEADER,
                                1 => CAL_PREV,
                                2 => CAL_NEXT,
                                _ => st.index_of(st.view, st.displayed),
                            };
                            if st.part_enabled(part, now) {
                                st.focus_part = part;
                                st.keyboard_focus = true;
                                return (true, Vec::new());
                            }
                            next_slot += step;
                        }
                        return (false, Vec::new());
                    }

                    // Ctrl+Up / Ctrl+Down switch Month <-> Year <-> Decade views
                    if mods.control && (key_str == "up" || key_str == "down") {
                        let next_view = if key_str == "up" {
                            st.view.zoom_out()
                        } else {
                            st.view.zoom_in()
                        };
                        if let Some(v) = next_view {
                            st.set_view(v, true, now);
                            return (true, Vec::new());
                        }
                        return (false, Vec::new());
                    }

                    if st.focus_part < 0 {
                        if key_str == "space" || key_str == "enter" {
                            st.keyboard_focus = true;
                            let evs = st.invoke(st.focus_part, true, animate, now);
                            return (true, evs);
                        }
                        return (false, Vec::new());
                    }

                    // Grid focused
                    if key_str == "space" || key_str == "enter" {
                        st.keyboard_focus = true;
                        let idx = st.index_of(st.view, st.displayed);
                        let evs = st.activate(idx, true, now);
                        return (true, evs);
                    }

                    if mods.shift || mods.alt {
                        return (false, Vec::new());
                    }

                    let idx = st.index_of(st.view, st.displayed);
                    let (cols, _) = st.dims(st.view);
                    let size = st.size(st.view);
                    let to = match key_str {
                        "left" => Some((idx - 1).clamp(0, size - 1)),
                        "right" => Some((idx + 1).clamp(0, size - 1)),
                        "up" => Some((idx - cols).clamp(0, size - 1)),
                        "down" => Some((idx + cols).clamp(0, size - 1)),
                        "home" => {
                            let (s0, _) = st.scope(st.view, st.rowpos(st.view, now));
                            Some(st.index_of(st.view, s0))
                        }
                        "end" => {
                            let (_, s1) = st.scope(st.view, st.rowpos(st.view, now));
                            Some(st.index_of(st.view, s1))
                        }
                        "pageup" => {
                            let d =
                                st.coerce(cal_add_scopes(st.calendar, st.view, st.displayed, -1));
                            Some(st.index_of(st.view, d))
                        }
                        "pagedown" => {
                            let d =
                                st.coerce(cal_add_scopes(st.calendar, st.view, st.displayed, 1));
                            Some(st.index_of(st.view, d))
                        }
                        _ => None,
                    };
                    if let Some(target) = to {
                        if target != idx {
                            st.focus_index(target, now);
                        } else {
                            st.keyboard_focus = true;
                        }
                        return (true, Vec::new());
                    }
                    (false, Vec::new())
                });

                if handled {
                    cx.stop_propagation();
                    dispatch_calendar_events(
                        key,
                        &changed_key,
                        events,
                        &on_date_key,
                        &on_select_key,
                        window,
                        cx,
                    );
                    FluentAnimator::schedule_frame(window, cx);
                    window.refresh();
                }
            })
            .child(
                canvas(
                    move |bounds, _, cx| {
                        CalendarStore::with_state(key, cx, |st| {
                            st.last_bounds = Some(bounds);
                        });
                    },
                    move |bounds, _, window, cx| {
                        let ox = f32::from(bounds.origin.x);
                        let oy = f32::from(bounds.origin.y);
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        if w <= 0.0 || h <= 0.0 {
                            return;
                        }
                        let g = cal_layout(paint_st.view, w, h, paint_st.dims(paint_st.view));

                        // 1. Frame + top divider rule (`cal_record_frame`)
                        paint_fill_rounded(
                            bounds,
                            metrics::CORNER_RADIUS,
                            paint_colors.ctrl_fill_input_active,
                            window,
                        );
                        paint_stroke_rounded(
                            bounds,
                            metrics::CORNER_RADIUS,
                            paint_colors.ctrl_stroke_default,
                            FLUX_CAL_BORDER,
                            window,
                        );
                        paint_fill_rounded(
                            FRect::new(1.0, g.rule_y, (w - 2.0).max(0.0), 1.0).to_bounds(ox, oy),
                            0.0,
                            paint_colors.ctrl_stroke_default,
                            window,
                        );

                        // 2. Header + Prev/Next navigation buttons (`cal_record_buttons`)
                        let header_text = paint_st.header_text(now);
                        let (before, after) = paint_st.nav_enabled(now);
                        if let Some(writer) = &settings {
                            writer.set(CalendarViewTemplateSettings {
                                min_view_width: desired_w,
                                header_text: header_text.clone(),
                                week_days: std::array::from_fn(|i| {
                                    paint_st.weekday_label(i).to_owned()
                                }),
                                has_more_content_after: after,
                                has_more_content_before: before,
                                has_more_views: paint_st.view != CalView::Decade,
                                clip_rect: g.views.to_bounds(ox, oy),
                                center_x: w * 0.5,
                                center_y: h * 0.5,
                            });
                        }
                        let header_alpha = if paint_st.header_since < 0.0 {
                            1.0
                        } else {
                            ((now - paint_st.header_since) / CAL_HEADER_FADE_S).clamp(0.0, 1.0)
                                as f32
                        };

                        let buttons = [
                            (
                                CAL_HEADER,
                                g.header,
                                enabled && paint_st.view != CalView::Decade,
                                Some(header_text.as_str()),
                            ),
                            (CAL_PREV, g.prev, enabled && before, None),
                            (CAL_NEXT, g.next, enabled && after, None),
                        ];

                        for (part, rect, btn_enabled, text) in buttons {
                            let hovered = btn_enabled && paint_st.hover == part;
                            let pressed = hovered && paint_st.pressed == part;
                            let fill = if !hovered {
                                gpui::transparent_black()
                            } else if pressed {
                                paint_colors.subtle_fill_tertiary
                            } else {
                                paint_colors.subtle_fill_secondary
                            };
                            paint_fill_rounded(
                                rect.to_bounds(ox, oy),
                                metrics::CORNER_RADIUS,
                                fill,
                                window,
                            );

                            let fg = if !btn_enabled {
                                if part == CAL_HEADER {
                                    paint_colors.text_disabled
                                } else {
                                    paint_colors.ctrl_strong_fill_disabled
                                }
                            } else if part != CAL_HEADER {
                                paint_colors.ctrl_strong_fill_default
                            } else if pressed {
                                paint_colors.text_secondary
                            } else {
                                paint_colors.text_primary
                            };

                            if let Some(lbl) = text {
                                let text_rect = FRect::new(
                                    rect.x + 8.0,
                                    rect.y,
                                    (rect.w - 16.0).max(0.0),
                                    rect.h,
                                );
                                paint_text_in_rect(
                                    text_rect,
                                    ox,
                                    oy,
                                    lbl,
                                    14.0,
                                    FontWeight::SEMIBOLD,
                                    TextAlign::Left,
                                    scale_alpha(fg, header_alpha),
                                    true,
                                    window,
                                    cx,
                                );
                            } else {
                                paint_solid_caret(
                                    rect,
                                    ox,
                                    oy,
                                    FLUX_CAL_NAV_GLYPH * nav_scales[(part == CAL_NEXT) as usize],
                                    part == CAL_NEXT,
                                    fg,
                                    window,
                                );
                            }

                            if btn_enabled
                                && focused
                                && paint_st.keyboard_focus
                                && paint_st.focus_part == part
                            {
                                let ring = rect.deflate(2.0, 2.0);
                                paint_focus_rect(
                                    ring,
                                    ox,
                                    oy,
                                    metrics::CORNER_RADIUS - 1.0,
                                    &paint_colors,
                                    window,
                                );
                            }
                        }

                        // 3. Views with zoom transition (`cal_record_views`)
                        let views_mask = ContentMask {
                            bounds: g.views.to_bounds(ox, oy),
                        };
                        window.with_content_mask(Some(views_mask), |window| {
                            let t = if paint_st.view_since < 0.0 {
                                CAL_VIEW_END_S
                            } else {
                                (now - paint_st.view_since).max(0.0)
                            };
                            if t >= CAL_VIEW_END_S {
                                paint_cal_view(
                                    &paint_st,
                                    paint_st.view,
                                    w,
                                    h,
                                    ox,
                                    oy,
                                    1.0,
                                    1.0,
                                    enabled,
                                    focused,
                                    now,
                                    &paint_colors,
                                    window,
                                    cx,
                                );
                            } else {
                                let up = (paint_st.view as usize) > (paint_st.old_view as usize);
                                let s_old = if up { 0.84 } else { 1.29 };
                                let s_new = if up { 1.29 } else { 0.84 };
                                if t < CAL_VIEW_OUT_S {
                                    let leave = cal_spline((t / CAL_VIEW_OUT_S) as f32);
                                    let sc = 1.0 + (s_old - 1.0) * leave;
                                    paint_cal_view(
                                        &paint_st,
                                        paint_st.old_view,
                                        w,
                                        h,
                                        ox,
                                        oy,
                                        sc,
                                        1.0 - leave,
                                        enabled,
                                        false,
                                        now,
                                        &paint_colors,
                                        window,
                                        cx,
                                    );
                                } else {
                                    let come = cal_spline(
                                        ((t - CAL_VIEW_OUT_S) / (CAL_VIEW_END_S - CAL_VIEW_OUT_S))
                                            as f32,
                                    );
                                    let sc = s_new + (1.0 - s_new) * come;
                                    paint_cal_view(
                                        &paint_st,
                                        paint_st.view,
                                        w,
                                        h,
                                        ox,
                                        oy,
                                        sc,
                                        come,
                                        enabled,
                                        focused,
                                        now,
                                        &paint_colors,
                                        window,
                                        cx,
                                    );
                                }
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod calendar_system_tests {
    use super::*;
    #[test]
    fn year_view_indices_include_intercalary_months_and_follow_civil_days() {
        let app = gpui::TestAppContext::single();
        app.update(|cx| {
            let mut st = CalendarState::new(cx);
            st.calendar = CalendarIdentifier::Hebrew;
            let date = |y, m| CalendarIdentifier::Hebrew.to_gregorian(y, m, 1).unwrap();
            st.min_date = date(5784, 1);
            st.max_date = date(5786, 1);
            assert_eq!(st.size(CalView::Year), 26);
            assert_eq!(st.date_at(CalView::Year, 12), date(5784, 13));
            assert_eq!(st.index_of(CalView::Year, date(5785, 1)), 13);
            assert_eq!(st.index_of(CalView::Year, date(5786, 1)), 25);
            assert_eq!(
                cal_scope_last(st.calendar, CalView::Year, date(5784, 3)).shift_days(1),
                date(5785, 1)
            );
            assert_eq!(
                cal_add_scopes(st.calendar, CalView::Month, date(5784, 13), 1),
                date(5785, 1)
            );
        });
    }
}
