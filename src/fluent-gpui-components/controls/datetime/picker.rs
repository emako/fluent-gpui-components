//! WinUI 3 `DatePicker`, `TimePicker`, and `PickerFlyout` ported 1-to-1 from `vendor/fluxent`:
//! - `src/render/flux_picker_geom.h`
//! - `src/controls/data/flux_picker_data.h`
//! - `src/controls/behavior/flux_picker.c`
//! - `src/controls/behavior/flux_date_picker.c`
//! - `src/controls/behavior/flux_time_picker.c`
//! - `src/controls/behavior/flux_picker_flyout.c`
//! - `src/controls/draw/flux_picker_record.c`

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, TextAlign, Window, anchored, canvas, deferred, div, point,
    px,
};

use super::looping::{
    KeyInterceptCallback, LoopingSelector, looping_focus_handle, looping_reset_wheel,
    looping_set_keyboard_focus, looping_target_index,
};
use super::{
    CalendarDate, ClockTime, FRect, MONTH_NAMES, days_in_month, paint_fill_rounded,
    paint_focus_rect, paint_stroke_rounded, paint_text_in_rect,
};
use crate::controls::primitives::{
    PopupAnimStyle, anchor_bounds_tracker, eval_popup_split_frame, paint_control_chrome,
    step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

const FLUX_DATE_PICKER_W: f32 = 296.0;
const FLUX_TIME_PICKER_W: f32 = 242.0;
const FLUX_PICKER_BUTTON_H: f32 = 32.0;

const FLUX_PFLY_BORDER: f32 = 1.0;
const FLUX_PFLY_SPACER: f32 = 1.0;
const FLUX_PFLY_ROW_H: f32 = 41.0;
const FLUX_PFLY_BAND_H: f32 = 40.0;
const FLUX_PFLY_BAND_PAD: f32 = 4.0;
const FLUX_PFLY_OVERLAY_PAD: f32 = 3.0;
const FLUX_PFLY_MAX_H: f32 = 398.0;
const FLUX_PFLY_RADIUS: f32 = 4.0;

const PICKER_BORDER: f32 = 1.0;
const PICKER_MONTH_INSET: f32 = 10.0;
const PICKER_LEFT_INSET: f32 = 12.0;

const DATE_DAY_WEIGHT: f32 = 78.0;
const DATE_MONTH_WEIGHT: f32 = 132.0;
const DATE_MAX_YEARS: i32 = 1000;
const DATE_CENTURY: i32 = 100;

type DateCallback = Rc<dyn Fn(CalendarDate, &mut Window, &mut App)>;
type TimeCallback = Rc<dyn Fn(ClockTime, &mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Clock format selector matching WinUI 3 `ClockIdentifier` / `XtkClock`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClockIdentifier {
    #[default]
    System,
    Hour12,
    Hour24,
}

impl ClockIdentifier {
    #[inline]
    fn is_12h(self) -> bool {
        !matches!(self, Self::Hour24)
    }
}

#[derive(Clone, Debug)]
struct DatePickerState {
    initialized: bool,
    value: Option<CalendarDate>,
    last_prop_value: Option<Option<CalendarDate>>,
    open: bool,
    draft_year: i32,
    draft_month: u32,
    draft_day: u32,
    hovered: bool,
    pressed: bool,
    keyboard_focus: bool,
    focus_handle: FocusHandle,
}

impl DatePickerState {
    fn new(cx: &mut App) -> Self {
        let today = CalendarDate::today();
        Self {
            initialized: false,
            value: None,
            last_prop_value: None,
            open: false,
            draft_year: today.year,
            draft_month: today.month,
            draft_day: today.day,
            hovered: false,
            pressed: false,
            keyboard_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }
}

#[derive(Clone, Debug)]
struct TimePickerState {
    initialized: bool,
    value: Option<ClockTime>,
    last_prop_value: Option<Option<ClockTime>>,
    open: bool,
    draft_hour: u32,   // 0..24
    draft_minute: u32, // 0..60
    hovered: bool,
    pressed: bool,
    keyboard_focus: bool,
    focus_handle: FocusHandle,
}

impl TimePickerState {
    fn new(cx: &mut App) -> Self {
        let now = ClockTime::now();
        Self {
            initialized: false,
            value: None,
            last_prop_value: None,
            open: false,
            draft_hour: now.hour,
            draft_minute: now.minute,
            hovered: false,
            pressed: false,
            keyboard_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }
}

#[derive(Default)]
struct PickerStore {
    dates: HashMap<u64, DatePickerState>,
    times: HashMap<u64, TimePickerState>,
}

impl Global for PickerStore {}

impl PickerStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn with_date<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut DatePickerState) -> R) -> R {
        Self::ensure(cx);
        let missing = !cx.global::<Self>().dates.contains_key(&key);
        if missing {
            let st = DatePickerState::new(cx);
            cx.global_mut::<Self>().dates.insert(key, st);
        }
        let st = cx.global_mut::<Self>().dates.get_mut(&key).unwrap();
        f(st)
    }

    fn with_time<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut TimePickerState) -> R) -> R {
        Self::ensure(cx);
        let missing = !cx.global::<Self>().times.contains_key(&key);
        if missing {
            let st = TimePickerState::new(cx);
            cx.global_mut::<Self>().times.insert(key, st);
        }
        let st = cx.global_mut::<Self>().times.get_mut(&key).unwrap();
        f(st)
    }
}

/// Split `inner_w` into weighted columns separated by 1px spacers (`flux_pgeom_split`).
fn split_columns(weights: &[f32], inner_w: f32) -> Vec<(f32, f32)> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let total: f32 = weights.iter().sum();
    let room = (inner_w - (n - 1) as f32 * FLUX_PFLY_SPACER).max(0.0);
    let mut out = Vec::with_capacity(n);
    let mut x = FLUX_PFLY_BORDER;
    for &w in weights {
        let cw = if total > 0.0 { room * w / total } else { 0.0 };
        out.push((x, cw));
        x += cw + FLUX_PFLY_SPACER;
    }
    out
}

/// Paint the WinUI 3 segmented picker trigger button (`flux_picker_record`).
#[allow(clippy::too_many_arguments)]
fn paint_picker_trigger(
    bounds: Bounds<Pixels>,
    texts: &[String],
    weights: &[f32],
    left_flags: &[bool],
    has_value: bool,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    open: bool,
    focused: bool,
    keyboard_focus: bool,
    is_dark: bool,
    colors: &FluentThemeColors,
    window: &mut Window,
    cx: &mut App,
) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }

    let eff_hov = enabled && !open && hovered;
    let eff_prs = enabled && !open && pressed;

    let (fill, use_elevation) = if !enabled {
        (colors.ctrl_fill_disabled, false)
    } else if eff_prs {
        (colors.ctrl_fill_tertiary, false)
    } else if eff_hov {
        (colors.ctrl_fill_secondary, true)
    } else {
        (colors.ctrl_fill_default, true)
    };

    paint_control_chrome(
        bounds,
        fill,
        colors.ctrl_stroke_default,
        metrics::CORNER_RADIUS,
        use_elevation,
        false,
        is_dark,
        colors,
        window,
    );

    let text_color = if !enabled {
        colors.text_disabled
    } else if eff_prs {
        colors.text_secondary
    } else if has_value || eff_hov {
        colors.text_primary
    } else {
        colors.text_secondary
    };

    let n = texts.len();
    let total: f32 = weights.iter().sum();
    if n > 0 && total > 0.0 {
        let room = (bw - 2.0 * PICKER_BORDER - (n - 1) as f32 * FLUX_PFLY_SPACER).max(0.0);
        let mut x = PICKER_BORDER;
        for i in 0..n {
            let cw = room * weights[i] / total;
            let is_left = left_flags.get(i).copied().unwrap_or(false);
            let inset = if is_left {
                if n > 1 {
                    PICKER_MONTH_INSET
                } else {
                    PICKER_LEFT_INSET
                }
            } else {
                0.0
            };
            let col_rect = FRect::new(x + inset, 0.0, (cw - inset).max(0.0), bh);
            paint_text_in_rect(
                col_rect,
                ox,
                oy,
                &texts[i],
                metrics::FONT_SIZE_DEFAULT,
                FontWeight::NORMAL,
                if is_left {
                    TextAlign::Left
                } else {
                    TextAlign::Center
                },
                text_color,
                true,
                window,
                cx,
            );
            x += cw;
            if i + 1 < n {
                let spacer = FRect::new(
                    x,
                    PICKER_BORDER,
                    FLUX_PFLY_SPACER,
                    (bh - 2.0 * PICKER_BORDER).max(0.0),
                );
                paint_fill_rounded(
                    spacer.to_bounds(ox, oy),
                    0.0,
                    colors.ctrl_stroke_default,
                    window,
                );
                x += FLUX_PFLY_SPACER;
            }
        }
    }

    if enabled && focused && keyboard_focus {
        paint_focus_rect(
            FRect::new(0.0, 0.0, bw, bh),
            ox,
            oy,
            metrics::CORNER_RADIUS,
            colors,
            window,
        );
    }
}

/// Build the PickerFlyout chrome card (`flux_pickercard_record`) + wheel columns + Accept/Dismiss buttons.
#[allow(clippy::too_many_arguments)]
fn build_picker_flyout_shell(
    id_prefix: &str,
    full_w: f32,
    full_h: f32,
    is_time: bool,
    weights: &[f32],
    wheels: Vec<AnyElement>,
    split_visible_top: f32,
    split_visible_h: f32,
    split_opacity: f32,
    colors: &FluentThemeColors,
    on_accept: Rc<dyn Fn(&mut Window, &mut App)>,
    on_dismiss: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let inner_w = (full_w - 2.0 * FLUX_PFLY_BORDER).max(0.0);
    let body_h = (full_h - FLUX_PFLY_ROW_H - 2.0 * FLUX_PFLY_BORDER).max(40.0);
    let cols = split_columns(weights, inner_w);
    let weights_bg = weights.to_vec();
    let colors_bg = colors.clone();

    let bg_layer = div().absolute().inset_0().child(
        canvas(
            move |_, _, _| {},
            move |bounds, _, window, _| {
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let bw = f32::from(bounds.size.width);
                let bh = f32::from(bounds.size.height);
                if bw <= 0.0 || bh <= 0.0 {
                    return;
                }
                // Card fill & outer border
                paint_fill_rounded(
                    bounds,
                    FLUX_PFLY_RADIUS,
                    colors_bg.flyout_background,
                    window,
                );
                paint_stroke_rounded(
                    bounds,
                    FLUX_PFLY_RADIUS,
                    colors_bg.flyout_border,
                    FLUX_PFLY_BORDER,
                    window,
                );

                // Center accent selection band (`flux_pgeom_band`)
                let pad = if is_time {
                    FLUX_PFLY_OVERLAY_PAD
                } else {
                    FLUX_PFLY_BAND_PAD
                };
                let band = FRect::new(
                    FLUX_PFLY_BORDER + pad,
                    FLUX_PFLY_BORDER + (body_h - FLUX_PFLY_BAND_H) * 0.5,
                    (bw - 2.0 * (FLUX_PFLY_BORDER + pad)).max(0.0),
                    FLUX_PFLY_BAND_H,
                );
                paint_fill_rounded(
                    band.to_bounds(ox, oy),
                    FLUX_PFLY_RADIUS,
                    colors_bg.accent_default,
                    window,
                );

                // Column vertical dividers
                let split = split_columns(&weights_bg, (bw - 2.0 * FLUX_PFLY_BORDER).max(0.0));
                for col in split.iter().take(split.len().saturating_sub(1)) {
                    let sep = FRect::new(col.0 + col.1, FLUX_PFLY_BORDER, FLUX_PFLY_SPACER, body_h);
                    paint_fill_rounded(
                        sep.to_bounds(ox, oy),
                        0.0,
                        colors_bg.divider_stroke_default,
                        window,
                    );
                }

                // Bottom horizontal rule above Accept/Dismiss buttons
                let rule = FRect::new(
                    FLUX_PFLY_BORDER,
                    FLUX_PFLY_BORDER + body_h,
                    (bw - 2.0 * FLUX_PFLY_BORDER).max(0.0),
                    FLUX_PFLY_SPACER,
                );
                paint_fill_rounded(
                    rule.to_bounds(ox, oy),
                    0.0,
                    colors_bg.divider_stroke_default,
                    window,
                );
            },
        )
        .size_full(),
    );

    let row_y = FLUX_PFLY_BORDER + body_h;
    let half = inner_w * 0.5;
    let btn_h = FLUX_PFLY_ROW_H - 8.0;
    let accept_x = FLUX_PFLY_BORDER + if is_time { 2.0 } else { 4.0 };
    let dismiss_x = FLUX_PFLY_BORDER + half + 2.0;
    let btn_w = (half - 6.0).max(0.0);

    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;
    let icon_fg = colors.text_primary;

    let accept_cb = on_accept;
    let dismiss_btn_cb = on_dismiss.clone();
    let dismiss_out_cb = on_dismiss;

    let accept_btn = div()
        .id(ElementId::Name(format!("{id_prefix}-accept").into()))
        .absolute()
        .left(px(accept_x))
        .top(px(row_y + 4.0))
        .w(px(btn_w))
        .h(px(btn_h))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .on_click(move |_, w, cx| accept_cb(w, cx))
        .child(font_icon("Accept").size(14.0).color(icon_fg));

    let dismiss_btn = div()
        .id(ElementId::Name(format!("{id_prefix}-dismiss").into()))
        .absolute()
        .left(px(dismiss_x))
        .top(px(row_y + 4.0))
        .w(px(btn_w))
        .h(px(btn_h))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .on_click(move |_, w, cx| dismiss_btn_cb(w, cx))
        .child(font_icon("Cancel").size(14.0).color(icon_fg));

    let mut card = div()
        .relative()
        .top(px(-split_visible_top))
        .w(px(full_w))
        .h(px(full_h))
        .child(bg_layer);

    for (wheel, (cx_pos, cw)) in wheels.into_iter().zip(cols.into_iter()) {
        card = card.child(
            div()
                .absolute()
                .left(px(cx_pos))
                .top(px(FLUX_PFLY_BORDER))
                .w(px(cw))
                .h(px(body_h))
                .child(wheel),
        );
    }

    card = card.child(accept_btn).child(dismiss_btn);

    div()
        .relative()
        .w(px(full_w))
        .h(px(split_visible_h.max(1.0)))
        .opacity(split_opacity)
        .rounded(px(FLUX_PFLY_RADIUS))
        .shadow_lg()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_scroll(|_, _, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down_out(move |_, w, cx| {
            dismiss_out_cb(w, cx);
        })
        .child(card)
        .into_any_element()
}

/// Constrain popup position within `[lo, hi]` matching `pfly_constrain`.
#[inline]
fn pfly_constrain(mut at: f32, size: f32, lo: f32, hi: f32, vertical: bool) -> f32 {
    let below = at <= lo;
    if at + size > hi {
        at = if below && vertical {
            lo
        } else {
            at - size.min((at - lo).max(0.0))
        };
    }
    if size <= hi - lo {
        at = at.clamp(lo, hi - size);
    }
    at
}

// ============================================================================
// DatePicker
// ============================================================================

/// WinUI 3 `DatePicker` segmented button + 3-wheel `PickerFlyout`.
#[derive(IntoElement)]
pub struct DatePicker {
    id: ElementId,
    header: Option<SharedString>,
    date: Option<Option<CalendarDate>>,
    min_year: Option<i32>,
    max_year: Option<i32>,
    width: f32,
    enabled: bool,
    controlled_open: Option<bool>,
    on_toggle: Option<BoolCallback>,
    on_change: Option<DateCallback>,
}

impl DatePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            date: None,
            min_year: None,
            max_year: None,
            width: FLUX_DATE_PICKER_W,
            enabled: true,
            controlled_open: None,
            on_toggle: None,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// Set the selected date (`None` = placeholder column names `"month" | "day" | "year"`).
    pub fn date(mut self, date: Option<CalendarDate>) -> Self {
        self.date = Some(date);
        self
    }

    pub fn min_year(mut self, year: i32) -> Self {
        self.min_year = Some(year.max(1));
        self
    }

    pub fn max_year(mut self, year: i32) -> Self {
        self.max_year = Some(year.max(1));
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.clamp(FLUX_DATE_PICKER_W, 456.0);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Optional controlled open state (if omitted, `DatePicker` manages its own flyout state).
    pub fn open(mut self, open: bool) -> Self {
        self.controlled_open = Some(open);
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

pub fn date_picker(id: impl Into<ElementId>) -> DatePicker {
    DatePicker::new(id)
}

impl RenderOnce for DatePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let enabled = self.enabled;

        let today_year = CalendarDate::today().year;
        let min_year = self.min_year.unwrap_or((today_year - DATE_CENTURY).max(1));
        let mut max_year = self
            .max_year
            .unwrap_or(min_year + 2 * DATE_CENTURY)
            .max(min_year);
        if max_year - min_year >= DATE_MAX_YEARS {
            max_year = min_year + DATE_MAX_YEARS - 1;
        }

        let (focus_handle, is_open, value, hovered, pressed, keyboard_focus, draft) =
            PickerStore::with_date(key, cx, |st| {
                if !st.initialized {
                    st.initialized = true;
                    st.value = self.date.flatten().map(|d| {
                        let y = d.year.clamp(min_year, max_year);
                        CalendarDate::new(y, d.month, d.day)
                    });
                    st.last_prop_value = self.date;
                } else if self.date.is_some() && self.date != st.last_prop_value {
                    st.last_prop_value = self.date;
                    st.value = self.date.flatten().map(|d| {
                        let y = d.year.clamp(min_year, max_year);
                        CalendarDate::new(y, d.month, d.day)
                    });
                }
                if let Some(d) = st.value {
                    let y = d.year.clamp(min_year, max_year);
                    st.value = Some(CalendarDate::new(y, d.month, d.day));
                }
                if let Some(ctrl_open) = self.controlled_open {
                    st.open = ctrl_open;
                }
                if !enabled {
                    st.open = false;
                    st.hovered = false;
                    st.pressed = false;
                }
                (
                    st.focus_handle.clone(),
                    st.open,
                    st.value,
                    st.hovered,
                    st.pressed,
                    st.keyboard_focus,
                    (st.draft_year, st.draft_month, st.draft_day),
                )
            });

        let popup_key = anim_key(&ElementId::Name(format!("{id_str}-dp-popup").into()));
        let popup_anim =
            step_popup_open_progress(popup_key, is_open, PopupAnimStyle::Picker, window, cx);

        let wheel_ids = [
            ElementId::Name(format!("{id_str}-m").into()),
            ElementId::Name(format!("{id_str}-d").into()),
            ElementId::Name(format!("{id_str}-y").into()),
        ];
        let wheel_keys = [
            anim_key(&wheel_ids[0]),
            anim_key(&wheel_ids[1]),
            anim_key(&wheel_ids[2]),
        ];

        let on_toggle = self.on_toggle.clone();
        let on_change = self.on_change.clone();

        let open_flyout: Rc<dyn Fn(bool, &mut Window, &mut App)> = {
            let on_toggle = on_toggle.clone();
            Rc::new(move |via_keyboard, window, cx| {
                let (dy, dm, dd, year_count) = PickerStore::with_date(key, cx, |st| {
                    let base = st.value.unwrap_or_else(CalendarDate::today);
                    st.draft_year = base.year.clamp(min_year, max_year);
                    st.draft_month = base.month;
                    st.draft_day = base
                        .day
                        .clamp(1, days_in_month(st.draft_year, st.draft_month));
                    st.open = true;
                    st.pressed = false;
                    (
                        st.draft_year,
                        st.draft_month,
                        st.draft_day,
                        (max_year - min_year + 1) as usize,
                    )
                });
                looping_reset_wheel(wheel_keys[0], 12, (dm - 1) as usize, true, cx);
                looping_reset_wheel(
                    wheel_keys[1],
                    days_in_month(dy, dm) as usize,
                    (dd - 1) as usize,
                    true,
                    cx,
                );
                looping_reset_wheel(
                    wheel_keys[2],
                    year_count,
                    (dy - min_year) as usize,
                    false,
                    cx,
                );
                looping_set_keyboard_focus(wheel_keys[0], via_keyboard, cx);
                let first_fh = looping_focus_handle(wheel_keys[0], cx);
                window.focus(&first_fh, cx);
                if let Some(ref cb) = on_toggle {
                    cb(true, window, cx);
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
        };

        let accept_flyout: Rc<dyn Fn(&mut Window, &mut App)> = {
            let on_toggle = on_toggle.clone();
            let on_change = on_change.clone();
            let ret_fh = focus_handle.clone();
            Rc::new(move |window, cx| {
                let target_m =
                    looping_target_index(wheel_keys[0], cx).map(|i| (i as u32 + 1).clamp(1, 12));
                let target_d =
                    looping_target_index(wheel_keys[1], cx).map(|i| (i as u32 + 1).clamp(1, 31));
                let target_y = looping_target_index(wheel_keys[2], cx)
                    .map(|i| (min_year + i as i32).clamp(min_year, max_year));
                let changed = PickerStore::with_date(key, cx, |st| {
                    if !st.open {
                        return None;
                    }
                    st.open = false;
                    let y = target_y.unwrap_or(st.draft_year).clamp(min_year, max_year);
                    let m = target_m.unwrap_or(st.draft_month).clamp(1, 12);
                    let d = target_d
                        .unwrap_or(st.draft_day)
                        .clamp(1, days_in_month(y, m));
                    st.draft_year = y;
                    st.draft_month = m;
                    st.draft_day = d;
                    let picked = CalendarDate::new(y, m, d);
                    let prev = st.value;
                    st.value = Some(picked);
                    if prev != Some(picked) {
                        Some(picked)
                    } else {
                        None
                    }
                });
                window.focus(&ret_fh, cx);
                if let Some(ref cb) = on_toggle {
                    cb(false, window, cx);
                }
                if let Some(d) = changed {
                    if let Some(ref cb) = on_change {
                        cb(d, window, cx);
                    }
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
        };

        let dismiss_flyout: Rc<dyn Fn(&mut Window, &mut App)> = {
            let on_toggle = on_toggle;
            let ret_fh = focus_handle.clone();
            Rc::new(move |window, cx| {
                let was_open = PickerStore::with_date(key, cx, |st| {
                    let was = st.open;
                    st.open = false;
                    was
                });
                if !was_open {
                    return;
                }
                window.focus(&ret_fh, cx);
                if let Some(ref cb) = on_toggle {
                    cb(false, window, cx);
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
        };

        // Trigger button content: Month (left, 132) | Day (center, 78) | Year (center, 78)
        let texts = if let Some(d) = value {
            vec![
                d.month_name().to_string(),
                d.day.to_string(),
                d.year.to_string(),
            ]
        } else {
            vec!["month".to_string(), "day".to_string(), "year".to_string()]
        };
        let weights = [DATE_MONTH_WEIGHT, DATE_DAY_WEIGHT, DATE_DAY_WEIGHT];
        let left_flags = [true, false, false];
        let has_value = value.is_some();
        let focused = focus_handle.is_focused(window);

        let open_click = open_flyout.clone();
        let open_key = open_flyout;
        let fh_down = focus_handle.clone();
        let paint_colors = colors.clone();
        let paint_texts = texts;

        let trigger = div()
            .id(ElementId::Name(format!("{id_str}-trg").into()))
            .track_focus(&focus_handle)
            .relative()
            .w(px(self.width))
            .h(px(FLUX_PICKER_BUTTON_H))
            .cursor_default()
            .on_hover(move |hov, window, cx| {
                if !enabled {
                    return;
                }
                PickerStore::with_date(key, cx, |st| {
                    st.hovered = *hov;
                    if !*hov {
                        st.pressed = false;
                    }
                });
                window.refresh();
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !enabled {
                    return;
                }
                window.focus(&fh_down, cx);
                PickerStore::with_date(key, cx, |st| {
                    st.pressed = true;
                    st.keyboard_focus = false;
                });
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                if !enabled {
                    return;
                }
                let should_open = PickerStore::with_date(key, cx, |st| {
                    let was_pressed = st.pressed;
                    st.pressed = false;
                    st.keyboard_focus = false;
                    was_pressed && !st.open
                });
                if should_open {
                    open_click(false, window, cx);
                } else {
                    window.refresh();
                }
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                let k = ev.keystroke.key.as_str();
                if k == "enter" || k == "space" {
                    cx.stop_propagation();
                    PickerStore::with_date(key, cx, |st| {
                        st.keyboard_focus = true;
                    });
                    open_key(true, window, cx);
                }
            })
            .child(anchor_bounds_tracker(key))
            .child(
                canvas(
                    move |_, _, _| {},
                    move |bounds, _, window, cx| {
                        paint_picker_trigger(
                            bounds,
                            &paint_texts,
                            &weights,
                            &left_flags,
                            has_value,
                            enabled,
                            hovered,
                            pressed,
                            is_open,
                            focused,
                            keyboard_focus,
                            is_dark,
                            &paint_colors,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            );

        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(metrics::FONT_SIZE_DEFAULT))
                    .text_color(if enabled {
                        colors.text_primary
                    } else {
                        colors.text_disabled
                    })
                    .child(header),
            );
        }

        let mut anchor_wrap = div().relative().child(trigger);

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let win_w = f32::from(viewport.width).max(self.width + 16.0);
                let win_h = f32::from(viewport.height).max(200.0);
                let full_w = f32::from(anchor.size.width)
                    .max(self.width)
                    .min(win_w - 16.0);
                let full_h = FLUX_PFLY_MAX_H.min(win_h - 16.0);
                let body_h = (full_h - FLUX_PFLY_ROW_H - 2.0 * FLUX_PFLY_BORDER).max(40.0);

                let ax = f32::from(anchor.origin.x);
                let ay = f32::from(anchor.origin.y);
                let ah = f32::from(anchor.size.height).max(FLUX_PICKER_BUTTON_H);
                let center_y = ay + ah * 0.5;
                let popup_x = pfly_constrain(ax, full_w, 8.0, win_w - 8.0, false).round();
                let popup_y = pfly_constrain(
                    center_y - (FLUX_PFLY_BORDER + body_h * 0.5),
                    full_h,
                    8.0,
                    win_h - 8.0,
                    true,
                )
                .round();
                let offset_from_center = center_y - (popup_y + full_h * 0.5);
                let split = eval_popup_split_frame(
                    full_h,
                    full_h * 0.5,
                    offset_from_center,
                    eased,
                    true,
                    closing,
                );

                let (draft_y, draft_m, draft_d) = draft;
                let days_count = days_in_month(draft_y, draft_m);
                let days_list: Vec<String> = (1..=days_count).map(|d| d.to_string()).collect();
                let years_list: Vec<String> =
                    (min_year..=max_year).map(|y| y.to_string()).collect();

                let make_key_cb = |col_idx: usize| -> KeyInterceptCallback {
                    let accept_cb = accept_flyout.clone();
                    let dismiss_cb = dismiss_flyout.clone();
                    Rc::new(move |ev: &KeyDownEvent, window, cx| {
                        let k = ev.keystroke.key.as_str();
                        let alt = ev.keystroke.modifiers.alt;
                        if k == "escape" {
                            dismiss_cb(window, cx);
                            return true;
                        }
                        if k == "enter" || k == "space" || (alt && (k == "up" || k == "down")) {
                            accept_cb(window, cx);
                            return true;
                        }
                        if k == "left" && col_idx > 0 {
                            looping_set_keyboard_focus(wheel_keys[col_idx - 1], true, cx);
                            let fh = looping_focus_handle(wheel_keys[col_idx - 1], cx);
                            window.focus(&fh, cx);
                            return true;
                        }
                        if k == "right" && col_idx + 1 < 3 {
                            looping_set_keyboard_focus(wheel_keys[col_idx + 1], true, cx);
                            let fh = looping_focus_handle(wheel_keys[col_idx + 1], cx);
                            window.focus(&fh, cx);
                            return true;
                        }
                        false
                    })
                };

                let cols = split_columns(&weights, (full_w - 2.0 * FLUX_PFLY_BORDER).max(0.0));
                let day_wheel_key = wheel_keys[1];

                let m_wheel =
                    LoopingSelector::new(wheel_ids[0].clone(), MONTH_NAMES, (draft_m - 1) as usize)
                        .width(cols[0].1)
                        .height(body_h)
                        .should_loop(true)
                        .accent(true)
                        .left_aligned(true)
                        .on_key_intercept(make_key_cb(0))
                        .on_select(move |idx, window, cx| {
                            let (new_days, new_day) = PickerStore::with_date(key, cx, |st| {
                                st.draft_month = (idx as u32 + 1).clamp(1, 12);
                                let last = days_in_month(st.draft_year, st.draft_month);
                                if st.draft_day > last {
                                    st.draft_day = last;
                                }
                                (last, st.draft_day)
                            });
                            looping_reset_wheel(
                                day_wheel_key,
                                new_days as usize,
                                (new_day - 1) as usize,
                                true,
                                cx,
                            );
                            window.refresh();
                        });

                let d_wheel = LoopingSelector::new(
                    wheel_ids[1].clone(),
                    days_list,
                    (draft_d.clamp(1, days_count) - 1) as usize,
                )
                .width(cols[1].1)
                .height(body_h)
                .should_loop(true)
                .accent(true)
                .on_key_intercept(make_key_cb(1))
                .on_select(move |idx, _, cx| {
                    PickerStore::with_date(key, cx, |st| {
                        st.draft_day = (idx as u32 + 1).clamp(1, 31);
                    });
                });

                let y_wheel = LoopingSelector::new(
                    wheel_ids[2].clone(),
                    years_list,
                    (draft_y - min_year).clamp(0, max_year - min_year) as usize,
                )
                .width(cols[2].1)
                .height(body_h)
                .should_loop(false)
                .accent(true)
                .on_key_intercept(make_key_cb(2))
                .on_select(move |idx, window, cx| {
                    let (new_days, new_day) = PickerStore::with_date(key, cx, |st| {
                        st.draft_year = (min_year + idx as i32).clamp(min_year, max_year);
                        let last = days_in_month(st.draft_year, st.draft_month);
                        if st.draft_day > last {
                            st.draft_day = last;
                        }
                        (last, st.draft_day)
                    });
                    looping_reset_wheel(
                        day_wheel_key,
                        new_days as usize,
                        (new_day - 1) as usize,
                        true,
                        cx,
                    );
                    window.refresh();
                });

                let shell = build_picker_flyout_shell(
                    &id_str,
                    full_w,
                    full_h,
                    false,
                    &weights,
                    vec![
                        m_wheel.into_any_element(),
                        d_wheel.into_any_element(),
                        y_wheel.into_any_element(),
                    ],
                    split.visible_top,
                    split.visible_h,
                    split.opacity,
                    &colors,
                    accept_flyout,
                    dismiss_flyout,
                );

                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(shell),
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

// ============================================================================
// TimePicker
// ============================================================================

/// WinUI 3 `TimePicker` segmented button + 2/3-wheel `PickerFlyout`.
#[derive(IntoElement)]
pub struct TimePicker {
    id: ElementId,
    header: Option<SharedString>,
    time: Option<Option<ClockTime>>,
    clock: ClockIdentifier,
    minute_increment: u32,
    width: f32,
    enabled: bool,
    controlled_open: Option<bool>,
    on_toggle: Option<BoolCallback>,
    on_change: Option<TimeCallback>,
}

impl TimePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            time: None,
            clock: ClockIdentifier::System,
            minute_increment: 1,
            width: FLUX_TIME_PICKER_W,
            enabled: true,
            controlled_open: None,
            on_toggle: None,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// Set the selected time (`None` = placeholder column names `"hour" | "minute" | "AM"`).
    pub fn time(mut self, time: Option<ClockTime>) -> Self {
        self.time = Some(time);
        self
    }

    pub fn clock(mut self, clock: ClockIdentifier) -> Self {
        self.clock = clock;
        self
    }

    /// Convenience alias for setting `ClockIdentifier::Hour24` vs `ClockIdentifier::Hour12`.
    pub fn use_24h(mut self, use_24h: bool) -> Self {
        self.clock = if use_24h {
            ClockIdentifier::Hour24
        } else {
            ClockIdentifier::Hour12
        };
        self
    }

    /// Step increment for the minute wheel (`1..=59`, `0` = only `00`, matching `flux_time_picker.c`).
    pub fn minute_increment(mut self, step: u32) -> Self {
        self.minute_increment = if step < 60 { step } else { 1 };
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.clamp(FLUX_TIME_PICKER_W, 456.0);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.controlled_open = Some(open);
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

pub fn time_picker(id: impl Into<ElementId>) -> TimePicker {
    TimePicker::new(id)
}

#[inline]
fn coerce_time(t: ClockTime, step: u32) -> ClockTime {
    let eff_step = if step > 0 { step } else { 60 };
    let m = (t.minute / eff_step) * eff_step;
    ClockTime::new(t.hour, m)
}

impl RenderOnce for TimePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let enabled = self.enabled;
        let h12 = self.clock.is_12h();
        let step_raw = self.minute_increment;
        let eff_step = if step_raw > 0 { step_raw } else { 60 };

        let (focus_handle, is_open, value, hovered, pressed, keyboard_focus, draft) =
            PickerStore::with_time(key, cx, |st| {
                if !st.initialized {
                    st.initialized = true;
                    st.value = self.time.flatten().map(|t| coerce_time(t, step_raw));
                    st.last_prop_value = self.time;
                } else if self.time.is_some() && self.time != st.last_prop_value {
                    st.last_prop_value = self.time;
                    st.value = self.time.flatten().map(|t| coerce_time(t, step_raw));
                }
                if let Some(t) = st.value {
                    st.value = Some(coerce_time(t, step_raw));
                }
                if let Some(ctrl_open) = self.controlled_open {
                    st.open = ctrl_open;
                }
                if !enabled {
                    st.open = false;
                    st.hovered = false;
                    st.pressed = false;
                }
                (
                    st.focus_handle.clone(),
                    st.open,
                    st.value,
                    st.hovered,
                    st.pressed,
                    st.keyboard_focus,
                    (st.draft_hour, st.draft_minute),
                )
            });

        let popup_key = anim_key(&ElementId::Name(format!("{id_str}-tp-popup").into()));
        let popup_anim =
            step_popup_open_progress(popup_key, is_open, PopupAnimStyle::Picker, window, cx);

        let wheel_ids = [
            ElementId::Name(format!("{id_str}-h").into()),
            ElementId::Name(format!("{id_str}-m").into()),
            ElementId::Name(format!("{id_str}-p").into()),
        ];
        let wheel_keys = [
            anim_key(&wheel_ids[0]),
            anim_key(&wheel_ids[1]),
            anim_key(&wheel_ids[2]),
        ];

        let col_count = if h12 { 3 } else { 2 };
        let min_count = ((60 + eff_step - 1) / eff_step) as usize;
        let on_toggle = self.on_toggle.clone();
        let on_change = self.on_change.clone();

        let open_flyout: Rc<dyn Fn(bool, &mut Window, &mut App)> = {
            let on_toggle = on_toggle.clone();
            Rc::new(move |via_keyboard, window, cx| {
                let (dh, dm) = PickerStore::with_time(key, cx, |st| {
                    let base = st.value.unwrap_or_else(ClockTime::now);
                    let c = coerce_time(base, step_raw);
                    st.draft_hour = c.hour;
                    st.draft_minute = c.minute;
                    st.open = true;
                    st.pressed = false;
                    (st.draft_hour, st.draft_minute)
                });
                let hour_count = if h12 { 12 } else { 24 };
                let hour_idx = if h12 { (dh % 12) as usize } else { dh as usize };
                let min_idx = (dm / eff_step) as usize;
                looping_reset_wheel(wheel_keys[0], hour_count, hour_idx, true, cx);
                looping_reset_wheel(wheel_keys[1], min_count, min_idx, step_raw > 0, cx);
                if h12 {
                    looping_reset_wheel(wheel_keys[2], 2, if dh >= 12 { 1 } else { 0 }, false, cx);
                }
                looping_set_keyboard_focus(wheel_keys[0], via_keyboard, cx);
                let first_fh = looping_focus_handle(wheel_keys[0], cx);
                window.focus(&first_fh, cx);
                if let Some(ref cb) = on_toggle {
                    cb(true, window, cx);
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
        };

        let accept_flyout: Rc<dyn Fn(&mut Window, &mut App)> = {
            let on_toggle = on_toggle.clone();
            let on_change = on_change.clone();
            let ret_fh = focus_handle.clone();
            Rc::new(move |window, cx| {
                let target_h = looping_target_index(wheel_keys[0], cx);
                let target_m = looping_target_index(wheel_keys[1], cx);
                let target_p = if h12 {
                    looping_target_index(wheel_keys[2], cx)
                } else {
                    None
                };
                let changed = PickerStore::with_time(key, cx, |st| {
                    if !st.open {
                        return None;
                    }
                    st.open = false;
                    if let Some(hi) = target_h {
                        if h12 {
                            let pm = target_p.map(|p| p == 1).unwrap_or(st.draft_hour >= 12);
                            st.draft_hour = (hi as u32 % 12) + if pm { 12 } else { 0 };
                        } else {
                            st.draft_hour = (hi as u32) % 24;
                        }
                    } else if let Some(pi) = target_p {
                        let pm = pi == 1;
                        st.draft_hour = (st.draft_hour % 12) + if pm { 12 } else { 0 };
                    }
                    if let Some(mi) = target_m {
                        st.draft_minute = ((mi as u32) * eff_step) % 60;
                    }
                    let picked =
                        coerce_time(ClockTime::new(st.draft_hour, st.draft_minute), step_raw);
                    let prev = st.value;
                    st.value = Some(picked);
                    if prev != Some(picked) {
                        Some(picked)
                    } else {
                        None
                    }
                });
                window.focus(&ret_fh, cx);
                if let Some(ref cb) = on_toggle {
                    cb(false, window, cx);
                }
                if let Some(t) = changed {
                    if let Some(ref cb) = on_change {
                        cb(t, window, cx);
                    }
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
        };

        let dismiss_flyout: Rc<dyn Fn(&mut Window, &mut App)> = {
            let on_toggle = on_toggle;
            let ret_fh = focus_handle.clone();
            Rc::new(move |window, cx| {
                let was_open = PickerStore::with_time(key, cx, |st| {
                    let was = st.open;
                    st.open = false;
                    was
                });
                if !was_open {
                    return;
                }
                window.focus(&ret_fh, cx);
                if let Some(ref cb) = on_toggle {
                    cb(false, window, cx);
                }
                FluentAnimator::schedule_frame(window, cx);
                window.refresh();
            })
        };

        let has_value = value.is_some();
        let texts = if let Some(t) = value {
            let h_str = if h12 {
                let h = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
                h.to_string()
            } else {
                t.hour.to_string()
            };
            let m_str = format!("{:02}", t.minute);
            if h12 {
                vec![
                    h_str,
                    m_str,
                    if t.hour >= 12 { "PM" } else { "AM" }.to_string(),
                ]
            } else {
                vec![h_str, m_str]
            }
        } else if h12 {
            vec!["hour".to_string(), "minute".to_string(), "AM".to_string()]
        } else {
            vec!["hour".to_string(), "minute".to_string()]
        };

        let weights: Vec<f32> = vec![1.0; col_count];
        let left_flags: Vec<bool> = vec![false; col_count];
        let focused = focus_handle.is_focused(window);

        let open_click = open_flyout.clone();
        let open_key = open_flyout;
        let fh_down = focus_handle.clone();
        let paint_colors = colors.clone();
        let paint_texts = texts;
        let paint_weights = weights.clone();

        let trigger = div()
            .id(ElementId::Name(format!("{id_str}-trg").into()))
            .track_focus(&focus_handle)
            .relative()
            .w(px(self.width))
            .h(px(FLUX_PICKER_BUTTON_H))
            .cursor_default()
            .on_hover(move |hov, window, cx| {
                if !enabled {
                    return;
                }
                PickerStore::with_time(key, cx, |st| {
                    st.hovered = *hov;
                    if !*hov {
                        st.pressed = false;
                    }
                });
                window.refresh();
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !enabled {
                    return;
                }
                window.focus(&fh_down, cx);
                PickerStore::with_time(key, cx, |st| {
                    st.pressed = true;
                    st.keyboard_focus = false;
                });
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                if !enabled {
                    return;
                }
                let should_open = PickerStore::with_time(key, cx, |st| {
                    let was_pressed = st.pressed;
                    st.pressed = false;
                    st.keyboard_focus = false;
                    was_pressed && !st.open
                });
                if should_open {
                    open_click(false, window, cx);
                } else {
                    window.refresh();
                }
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                let k = ev.keystroke.key.as_str();
                if k == "enter" || k == "space" {
                    cx.stop_propagation();
                    PickerStore::with_time(key, cx, |st| {
                        st.keyboard_focus = true;
                    });
                    open_key(true, window, cx);
                }
            })
            .child(anchor_bounds_tracker(key))
            .child(
                canvas(
                    move |_, _, _| {},
                    move |bounds, _, window, cx| {
                        paint_picker_trigger(
                            bounds,
                            &paint_texts,
                            &paint_weights,
                            &left_flags,
                            has_value,
                            enabled,
                            hovered,
                            pressed,
                            is_open,
                            focused,
                            keyboard_focus,
                            is_dark,
                            &paint_colors,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            );

        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(metrics::FONT_SIZE_DEFAULT))
                    .text_color(if enabled {
                        colors.text_primary
                    } else {
                        colors.text_disabled
                    })
                    .child(header),
            );
        }

        let mut anchor_wrap = div().relative().child(trigger);

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let win_w = f32::from(viewport.width).max(self.width + 16.0);
                let win_h = f32::from(viewport.height).max(200.0);
                let full_w = f32::from(anchor.size.width)
                    .max(self.width)
                    .min(win_w - 16.0);
                let full_h = FLUX_PFLY_MAX_H.min(win_h - 16.0);
                let body_h = (full_h - FLUX_PFLY_ROW_H - 2.0 * FLUX_PFLY_BORDER).max(40.0);

                let ax = f32::from(anchor.origin.x);
                let ay = f32::from(anchor.origin.y);
                let ah = f32::from(anchor.size.height).max(FLUX_PICKER_BUTTON_H);
                let center_y = ay + ah * 0.5;
                let popup_x = pfly_constrain(ax, full_w, 8.0, win_w - 8.0, false).round();
                let popup_y = pfly_constrain(
                    center_y - (FLUX_PFLY_BORDER + body_h * 0.5),
                    full_h,
                    8.0,
                    win_h - 8.0,
                    true,
                )
                .round();
                let offset_from_center = center_y - (popup_y + full_h * 0.5);
                let split = eval_popup_split_frame(
                    full_h,
                    full_h * 0.5,
                    offset_from_center,
                    eased,
                    true,
                    closing,
                );

                let (draft_h, draft_m) = draft;
                let hours_list: Vec<String> = if h12 {
                    (0..12)
                        .map(|i| {
                            if i == 0 {
                                "12".to_string()
                            } else {
                                i.to_string()
                            }
                        })
                        .collect()
                } else {
                    (0..24).map(|i| i.to_string()).collect()
                };
                let mins_list: Vec<String> = (0..60)
                    .step_by(eff_step as usize)
                    .map(|m| format!("{m:02}"))
                    .collect();

                let make_key_cb = |col_idx: usize| -> KeyInterceptCallback {
                    let accept_cb = accept_flyout.clone();
                    let dismiss_cb = dismiss_flyout.clone();
                    Rc::new(move |ev: &KeyDownEvent, window, cx| {
                        let k = ev.keystroke.key.as_str();
                        let alt = ev.keystroke.modifiers.alt;
                        if k == "escape" {
                            dismiss_cb(window, cx);
                            return true;
                        }
                        if k == "enter" || k == "space" || (alt && (k == "up" || k == "down")) {
                            accept_cb(window, cx);
                            return true;
                        }
                        if k == "left" && col_idx > 0 {
                            looping_set_keyboard_focus(wheel_keys[col_idx - 1], true, cx);
                            let fh = looping_focus_handle(wheel_keys[col_idx - 1], cx);
                            window.focus(&fh, cx);
                            return true;
                        }
                        if k == "right" && col_idx + 1 < col_count {
                            looping_set_keyboard_focus(wheel_keys[col_idx + 1], true, cx);
                            let fh = looping_focus_handle(wheel_keys[col_idx + 1], cx);
                            window.focus(&fh, cx);
                            return true;
                        }
                        false
                    })
                };

                let cols = split_columns(&weights, (full_w - 2.0 * FLUX_PFLY_BORDER).max(0.0));

                let h_sel_idx = if h12 {
                    (draft_h % 12) as usize
                } else {
                    draft_h as usize
                };
                let h_wheel = LoopingSelector::new(wheel_ids[0].clone(), hours_list, h_sel_idx)
                    .width(cols[0].1)
                    .height(body_h)
                    .should_loop(true)
                    .accent(true)
                    .on_key_intercept(make_key_cb(0))
                    .on_select(move |idx, _, cx| {
                        PickerStore::with_time(key, cx, |st| {
                            if h12 {
                                let pm = st.draft_hour >= 12;
                                st.draft_hour = (idx as u32 % 12) + if pm { 12 } else { 0 };
                            } else {
                                st.draft_hour = (idx as u32) % 24;
                            }
                        });
                    });

                let m_sel_idx = (draft_m / eff_step) as usize;
                let m_wheel = LoopingSelector::new(wheel_ids[1].clone(), mins_list, m_sel_idx)
                    .width(cols[1].1)
                    .height(body_h)
                    .should_loop(step_raw > 0)
                    .accent(true)
                    .on_key_intercept(make_key_cb(1))
                    .on_select(move |idx, _, cx| {
                        PickerStore::with_time(key, cx, |st| {
                            st.draft_minute = ((idx as u32) * eff_step) % 60;
                        });
                    });

                let mut wheels = vec![h_wheel.into_any_element(), m_wheel.into_any_element()];

                if h12 {
                    let p_wheel = LoopingSelector::new(
                        wheel_ids[2].clone(),
                        ["AM", "PM"],
                        if draft_h >= 12 { 1 } else { 0 },
                    )
                    .width(cols[2].1)
                    .height(body_h)
                    .should_loop(false)
                    .accent(true)
                    .on_key_intercept(make_key_cb(2))
                    .on_select(move |idx, _, cx| {
                        PickerStore::with_time(key, cx, |st| {
                            let pm = idx == 1;
                            st.draft_hour = (st.draft_hour % 12) + if pm { 12 } else { 0 };
                        });
                    });
                    wheels.push(p_wheel.into_any_element());
                }

                let shell = build_picker_flyout_shell(
                    &id_str,
                    full_w,
                    full_h,
                    true,
                    &weights,
                    wheels,
                    split.visible_top,
                    split.visible_h,
                    split.opacity,
                    &colors,
                    accept_flyout,
                    dismiss_flyout,
                );

                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(shell),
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
