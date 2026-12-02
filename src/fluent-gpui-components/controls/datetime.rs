use std::rc::Rc;

use gpui::{
    App, Corners, Edges, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    point, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, anchor_bounds_tracker, control_chrome_layer, eval_popup_split_frame,
    inner_border_surface_layer, step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type DateCallback = Rc<dyn Fn(CalendarDate, &mut Window, &mut App)>;
type TimeCallback = Rc<dyn Fn(ClockTime, &mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Pure-Rust Gregorian calendar date (zero external date crates required).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,   // 1..=31
}

impl Default for CalendarDate {
    fn default() -> Self {
        Self {
            year: 2026,
            month: 12,
            day: 1,
        }
    }
}

impl CalendarDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        let m = month.clamp(1, 12);
        let d = day.clamp(1, days_in_month(year, m));
        Self {
            year,
            month: m,
            day: d,
        }
    }

    pub fn month_name(self) -> &'static str {
        MONTH_NAMES[(self.month.clamp(1, 12) - 1) as usize]
    }

    pub fn format_long(self) -> String {
        format!("{} {}, {}", self.month_name(), self.day, self.year)
    }

    pub fn prev_month(self) -> Self {
        let (y, m) = if self.month <= 1 {
            (self.year - 1, 12)
        } else {
            (self.year, self.month - 1)
        };
        Self::new(y, m, self.day)
    }

    pub fn next_month(self) -> Self {
        let (y, m) = if self.month >= 12 {
            (self.year + 1, 1)
        } else {
            (self.year, self.month + 1)
        };
        Self::new(y, m, self.day)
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

/// Sakamoto's algorithm: returns `0 = Sunday .. 6 = Saturday`.
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    if month < 3 {
        y -= 1;
    }
    ((y + y / 4 - y / 100 + y / 400 + T[(month.clamp(1, 12) - 1) as usize] + day as i32)
        .rem_euclid(7)) as u32
}

/// Pure-Rust clock time value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// WinUI 3 `CalendarView` interactive month grid.
#[derive(IntoElement)]
pub struct CalendarView {
    id: ElementId,
    selected: CalendarDate,
    today: CalendarDate,
    on_select: Option<DateCallback>,
}

impl CalendarView {
    pub fn new(id: impl Into<ElementId>, selected: CalendarDate) -> Self {
        Self {
            id: id.into(),
            selected,
            today: CalendarDate::default(),
            on_select: None,
        }
    }

    pub fn today(mut self, today: CalendarDate) -> Self {
        self.today = today;
        self
    }

    pub fn on_select(mut self, f: impl Fn(CalendarDate, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CalendarView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let sel = self.selected;
        let today = self.today;
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let on_accent = colors.text_on_accent_primary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let on_select = self.on_select;

        let first_dow = weekday(sel.year, sel.month, 1) as usize;
        let total_days = days_in_month(sel.year, sel.month);

        let mut prev_m = div()
            .id(ElementId::Name(format!("{id_str}-pm").into()))
            .size(px(28.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .child(font_icon("ChevronUp").size(10.0).color(text_primary));
        if let Some(ref cb) = on_select {
            let cb = cb.clone();
            let target = sel.prev_month();
            prev_m = prev_m.on_click(move |_, w, cx| cb(target, w, cx));
        }

        let mut next_m = div()
            .id(ElementId::Name(format!("{id_str}-nm").into()))
            .size(px(28.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .child(font_icon("ChevronDown").size(10.0).color(text_primary));
        if let Some(ref cb) = on_select {
            let cb = cb.clone();
            let target = sel.next_month();
            next_m = next_m.on_click(move |_, w, cx| cb(target, w, cx));
        }

        let header = div()
            .w_full()
            .h(px(36.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text_primary)
                    .child(format!("{} {}", sel.month_name(), sel.year)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(prev_m)
                    .child(next_m),
            );

        let mut dow_row = div().w_full().flex();
        for wd in WEEKDAY_SHORT {
            dow_row = dow_row.child(
                div()
                    .w(px(38.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text_secondary)
                    .child(wd),
            );
        }

        let mut weeks = div().flex().flex_col().gap(px(2.0));
        let mut day_cursor: i32 = 1 - first_dow as i32;
        for row_idx in 0..6 {
            let mut row = div().flex();
            for col_idx in 0..7 {
                let cell_idx = row_idx * 7 + col_idx;
                if day_cursor >= 1 && day_cursor <= total_days as i32 {
                    let d = day_cursor as u32;
                    let date = CalendarDate::new(sel.year, sel.month, d);
                    let is_sel = date == sel;
                    let is_today = date == today;
                    let cb = on_select.clone();
                    let mut cell = div()
                        .id(ElementId::Name(format!("{id_str}-d-{cell_idx}").into()))
                        .size(px(36.0))
                        .m(px(1.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .bg(if is_sel {
                            accent
                        } else {
                            gpui::transparent_black()
                        })
                        .border_1()
                        .border_color(if is_today && !is_sel {
                            accent
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if is_sel { on_accent } else { text_primary })
                        .child(d.to_string());
                    if !is_sel {
                        cell = cell.hover(move |s| s.bg(hover_bg));
                    }
                    if let Some(cb) = cb {
                        cell = cell.on_click(move |_, w, cx| cb(date, w, cx));
                    }
                    row = row.child(cell);
                } else {
                    row = row.child(div().size(px(38.0)));
                }
                day_cursor += 1;
            }
            weeks = weeks.child(row);
        }

        div()
            .id(self.id)
            .relative()
            .w(px(292.0))
            .p(px(12.0))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.flyout_border,
                Corners::all(px(metrics::CARD_CORNER_RADIUS)),
                Edges::all(true),
            ))
            .child(header)
            .child(dow_row)
            .child(weeks)
    }
}

pub fn calendar_view(id: impl Into<ElementId>, selected: CalendarDate) -> CalendarView {
    CalendarView::new(id, selected)
}

/// WinUI 3 `LoopingSelector` vertical drum wheel beneath DatePicker/TimePicker.
#[derive(IntoElement)]
pub struct LoopingSelector {
    id: ElementId,
    items: Vec<SharedString>,
    selected: usize,
    width: f32,
    on_select: Option<IndexCallback>,
}

impl LoopingSelector {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: usize,
    ) -> Self {
        let list: Vec<SharedString> = items.into_iter().map(Into::into).collect();
        let sel = if list.is_empty() {
            0
        } else {
            selected % list.len()
        };
        Self {
            id: id.into(),
            items: list,
            selected: sel,
            width: 110.0,
            on_select: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for LoopingSelector {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let n = self.items.len();
        if n == 0 {
            return div().id(self.id);
        }
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let on_accent = colors.text_on_accent_primary;
        let text_secondary = colors.text_secondary;
        let on_select = self.on_select;
        let cur = self.selected;

        let mut col = div()
            .id(self.id)
            .relative()
            .w(px(self.width))
            .p(px(4.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.flyout_border,
                Corners::all(px(metrics::CORNER_RADIUS)),
                Edges::all(true),
            ));

        for delta in [-2isize, -1, 0, 1, 2] {
            let idx = ((cur as isize + delta).rem_euclid(n as isize)) as usize;
            let is_center = delta == 0;
            let cb = on_select.clone();
            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-lp-{}", delta + 2).into()))
                .h(px(32.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(13.0))
                .bg(if is_center {
                    accent
                } else {
                    gpui::transparent_black()
                })
                .font_weight(if is_center {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_center { on_accent } else { text_secondary })
                .child(self.items[idx].clone());
            if !is_center {
                row = row.hover(move |s| s.bg(hover_bg));
            }
            if let Some(cb) = cb {
                row = row.on_click(move |_, w, cx| cb(idx, w, cx));
            }
            col = col.child(row);
        }
        col
    }
}

pub fn looping_selector(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
    selected: usize,
) -> LoopingSelector {
    LoopingSelector::new(id, items, selected)
}

/// WinUI 3 `DatePicker` segmented trigger + interactive LoopingSelector flyout.
#[derive(IntoElement)]
pub struct DatePicker {
    id: ElementId,
    header: Option<SharedString>,
    date: CalendarDate,
    open: bool,
    on_toggle: Option<BoolCallback>,
    on_change: Option<DateCallback>,
}

impl DatePicker {
    pub fn new(id: impl Into<ElementId>, date: CalendarDate) -> Self {
        Self {
            id: id.into(),
            header: None,
            date,
            open: false,
            on_toggle: None,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(CalendarDate, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for DatePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let popup_key = anim_key(&ElementId::Name(format!("{id_str}-dp-popup").into()));
        let popup_anim =
            step_popup_open_progress(popup_key, self.open, PopupAnimStyle::Picker, window, cx);
        let d = self.date;
        let next_open = !self.open;
        let sep = colors.ctrl_stroke_default;
        let text_primary = colors.text_primary;
        let on_toggle = self.on_toggle;

        let mut trigger = div()
            .id(ElementId::Name(format!("{id_str}-trg").into()))
            .relative()
            .w(px(296.0))
            .h(px(32.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(control_chrome_layer(
                colors.ctrl_fill_default,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                true,
                false,
                is_dark,
                colors.clone(),
            ))
            .child(anchor_bounds_tracker(key))
            .child(
                div()
                    .flex_1()
                    .px(px(10.0))
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(d.month_name()),
            )
            .child(div().w(px(1.0)).h_full().bg(sep))
            .child(
                div()
                    .w(px(56.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(d.day.to_string()),
            )
            .child(div().w(px(1.0)).h_full().bg(sep))
            .child(
                div()
                    .w(px(74.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(d.year.to_string()),
            );

        if let Some(ref cb) = on_toggle {
            let cb = cb.clone();
            trigger = trigger.on_click(move |_, w, cx| cb(next_open, w, cx));
        }

        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(13.0))
                    .text_color(text_primary)
                    .child(header),
            );
        }

        let mut anchor_wrap = div().relative().child(trigger);

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let full_w = 296.0;
                let full_h = 180.0;
                let win_w = f32::from(viewport.width).max(full_w + 16.0);
                let win_h = f32::from(viewport.height).max(full_h + 16.0);
                let ax = f32::from(anchor.origin.x);
                let ay = f32::from(anchor.origin.y);
                let ah = f32::from(anchor.size.height).max(32.0);
                let popup_x = ax.clamp(8.0, (win_w - 8.0 - full_w).max(8.0)).round();
                let popup_y = (ay + ah * 0.5 - full_h * 0.5)
                    .clamp(8.0, (win_h - 8.0 - full_h).max(8.0))
                    .round();
                let offset_from_center = (ay + ah * 0.5) - (popup_y + full_h * 0.5);
                let split =
                    eval_popup_split_frame(full_h, ah, offset_from_center, eased, true, closing);
                let days_list: Vec<String> = (1..=days_in_month(d.year, d.month))
                    .map(|v| v.to_string())
                    .collect();
                let years_list: Vec<String> = (2020..=2035).map(|v| v.to_string()).collect();
                let year_idx = (d.year - 2020).clamp(0, 15) as usize;
                let on_m = self.on_change.clone();
                let on_d = self.on_change.clone();
                let on_y = self.on_change;

                let mut m_sel = LoopingSelector::new(
                    ElementId::Name(format!("{id_str}-m").into()),
                    MONTH_NAMES,
                    (d.month - 1) as usize,
                )
                .width(120.0);
                if let Some(cb) = on_m {
                    m_sel = m_sel.on_select(move |idx, w, cx| {
                        cb(CalendarDate::new(d.year, idx as u32 + 1, d.day), w, cx);
                    });
                }

                let mut d_sel = LoopingSelector::new(
                    ElementId::Name(format!("{id_str}-d").into()),
                    days_list,
                    (d.day - 1) as usize,
                )
                .width(72.0);
                if let Some(cb) = on_d {
                    d_sel = d_sel.on_select(move |idx, w, cx| {
                        cb(CalendarDate::new(d.year, d.month, idx as u32 + 1), w, cx);
                    });
                }

                let mut y_sel = LoopingSelector::new(
                    ElementId::Name(format!("{id_str}-y").into()),
                    years_list,
                    year_idx,
                )
                .width(88.0);
                if let Some(cb) = on_y {
                    y_sel = y_sel.on_select(move |idx, w, cx| {
                        cb(CalendarDate::new(2020 + idx as i32, d.month, d.day), w, cx);
                    });
                }

                let mut popup_shell = div()
                    .relative()
                    .w(px(full_w))
                    .h(px(split.visible_h.max(1.0)))
                    .opacity(split.opacity)
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .shadow_lg()
                    .overflow_hidden()
                    .child(inner_border_surface_layer(
                        colors.flyout_background,
                        colors.flyout_border,
                        Corners::all(px(metrics::OVERLAY_CORNER_RADIUS)),
                        Edges::all(true),
                    ))
                    .child(
                        div()
                            .relative()
                            .top(px(-split.visible_top))
                            .p(px(4.0))
                            .flex()
                            .gap(px(4.0))
                            .child(m_sel)
                            .child(d_sel)
                            .child(y_sel),
                    );
                if let Some(dismiss_cb) = on_toggle {
                    popup_shell = popup_shell.on_mouse_down_out(move |_, w, cx| {
                        dismiss_cb(false, w, cx);
                    });
                }

                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(popup_shell),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }
        root.child(anchor_wrap)
    }
}

pub fn date_picker(id: impl Into<ElementId>, date: CalendarDate) -> DatePicker {
    DatePicker::new(id, date)
}

/// WinUI 3 `TimePicker` segmented trigger + interactive LoopingSelector flyout.
#[derive(IntoElement)]
pub struct TimePicker {
    id: ElementId,
    header: Option<SharedString>,
    time: ClockTime,
    use_24h: bool,
    open: bool,
    on_toggle: Option<BoolCallback>,
    on_change: Option<TimeCallback>,
}

impl TimePicker {
    pub fn new(id: impl Into<ElementId>, time: ClockTime) -> Self {
        Self {
            id: id.into(),
            header: None,
            time,
            use_24h: false,
            open: false,
            on_toggle: None,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn use_24h(mut self, use_24h: bool) -> Self {
        self.use_24h = use_24h;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(ClockTime, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TimePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let popup_key = anim_key(&ElementId::Name(format!("{id_str}-tp-popup").into()));
        let popup_anim =
            step_popup_open_progress(popup_key, self.open, PopupAnimStyle::Picker, window, cx);
        let t = self.time;
        let next_open = !self.open;
        let sep = colors.ctrl_stroke_default;
        let text_primary = colors.text_primary;
        let on_toggle = self.on_toggle;

        let hour_text = if self.use_24h {
            format!("{:02}", t.hour)
        } else {
            let h = match t.hour % 12 {
                0 => 12,
                v => v,
            };
            format!("{h}")
        };
        let min_text = format!("{:02}", t.minute);
        let ampm = if t.hour >= 12 { "PM" } else { "AM" };

        let mut trigger = div()
            .id(ElementId::Name(format!("{id_str}-trg").into()))
            .relative()
            .w(px(240.0))
            .h(px(32.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(control_chrome_layer(
                colors.ctrl_fill_default,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                true,
                false,
                is_dark,
                colors.clone(),
            ))
            .child(anchor_bounds_tracker(key))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(hour_text),
            )
            .child(div().w(px(1.0)).h_full().bg(sep))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(min_text),
            );

        if !self.use_24h {
            trigger = trigger.child(div().w(px(1.0)).h_full().bg(sep)).child(
                div()
                    .w(px(64.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(ampm),
            );
        }

        if let Some(ref cb) = on_toggle {
            let cb = cb.clone();
            trigger = trigger.on_click(move |_, w, cx| cb(next_open, w, cx));
        }

        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(13.0))
                    .text_color(text_primary)
                    .child(header),
            );
        }

        let mut anchor_wrap = div().relative().child(trigger);

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let full_w = 196.0;
                let full_h = 180.0;
                let win_w = f32::from(viewport.width).max(full_w + 16.0);
                let win_h = f32::from(viewport.height).max(full_h + 16.0);
                let ax = f32::from(anchor.origin.x);
                let ay = f32::from(anchor.origin.y);
                let ah = f32::from(anchor.size.height).max(32.0);
                let popup_x = ax.clamp(8.0, (win_w - 8.0 - full_w).max(8.0)).round();
                let popup_y = (ay + ah * 0.5 - full_h * 0.5)
                    .clamp(8.0, (win_h - 8.0 - full_h).max(8.0))
                    .round();
                let offset_from_center = (ay + ah * 0.5) - (popup_y + full_h * 0.5);
                let split =
                    eval_popup_split_frame(full_h, ah, offset_from_center, eased, true, closing);
                let hours: Vec<String> = (0..24).map(|h| format!("{h:02}")).collect();
                let mins: Vec<String> = (0..12).map(|m| format!("{:02}", m * 5)).collect();
                let on_h = self.on_change.clone();
                let on_m = self.on_change;

                let mut h_sel = LoopingSelector::new(
                    ElementId::Name(format!("{id_str}-h").into()),
                    hours,
                    t.hour as usize,
                )
                .width(90.0);
                if let Some(cb) = on_h {
                    h_sel = h_sel.on_select(move |idx, w, cx| {
                        cb(ClockTime::new(idx as u32, t.minute), w, cx);
                    });
                }

                let mut m_sel = LoopingSelector::new(
                    ElementId::Name(format!("{id_str}-m").into()),
                    mins,
                    (t.minute / 5) as usize,
                )
                .width(90.0);
                if let Some(cb) = on_m {
                    m_sel = m_sel.on_select(move |idx, w, cx| {
                        cb(ClockTime::new(t.hour, (idx as u32) * 5), w, cx);
                    });
                }

                let mut popup_shell = div()
                    .relative()
                    .w(px(full_w))
                    .h(px(split.visible_h.max(1.0)))
                    .opacity(split.opacity)
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .shadow_lg()
                    .overflow_hidden()
                    .child(inner_border_surface_layer(
                        colors.flyout_background,
                        colors.flyout_border,
                        Corners::all(px(metrics::OVERLAY_CORNER_RADIUS)),
                        Edges::all(true),
                    ))
                    .child(
                        div()
                            .relative()
                            .top(px(-split.visible_top))
                            .p(px(4.0))
                            .flex()
                            .gap(px(4.0))
                            .child(h_sel)
                            .child(m_sel),
                    );
                if let Some(dismiss_cb) = on_toggle {
                    popup_shell = popup_shell.on_mouse_down_out(move |_, w, cx| {
                        dismiss_cb(false, w, cx);
                    });
                }

                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(popup_shell),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }
        root.child(anchor_wrap)
    }
}

pub fn time_picker(id: impl Into<ElementId>, time: ClockTime) -> TimePicker {
    TimePicker::new(id, time)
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
    }
}
