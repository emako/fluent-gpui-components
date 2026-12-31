use crate::controls::callbacks::UiAction;
use std::collections::HashMap;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, ParentElement, Pixels, StatefulInteractiveElement, Styled, TextAlign, Window,
    anchored, canvas, deferred, div, point, px,
};

use crate::controls::datetime::{
    CalendarDate, ClockTime, FRect, paint_fill_rounded, paint_focus_rect, paint_stroke_rounded,
    paint_text_in_rect,
};
use crate::controls::primitives::{PopupSplitFrame, eval_popup_split_frame, paint_control_chrome};
use crate::icon::font_icon;
use crate::theme::{FluentThemeColors, metrics};

pub(crate) const DATE_PICKER_W: f32 = 296.0;
pub(crate) const TIME_PICKER_W: f32 = 242.0;
pub(crate) const PICKER_BUTTON_H: f32 = 32.0;

const PFLY_BORDER: f32 = 1.0;
const PFLY_SPACER: f32 = 1.0;
const PFLY_ROW_H: f32 = 41.0;
const PFLY_BAND_H: f32 = 40.0;
const PFLY_BAND_PAD: f32 = 4.0;
const PFLY_OVERLAY_PAD: f32 = 3.0;
const PFLY_MAX_H: f32 = 398.0;
const PFLY_RADIUS: f32 = 4.0;

pub(crate) const PICKER_BORDER: f32 = 1.0;
pub(crate) const PICKER_MONTH_INSET: f32 = 10.0;
pub(crate) const PICKER_LEFT_INSET: f32 = 12.0;

pub(crate) const DATE_DAY_WEIGHT: f32 = 78.0;
pub(crate) const DATE_MONTH_WEIGHT: f32 = 132.0;
pub(crate) const DATE_MAX_YEARS: i32 = 1000;
pub(crate) const DATE_CENTURY: i32 = 100;

/// Clock format selector matching WinUI 3 `ClockIdentifier`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClockIdentifier {
    #[default]
    System,
    Hour12,
    Hour24,
}

impl ClockIdentifier {
    #[inline]
    pub(crate) fn is_12h(self) -> bool {
        !matches!(self, Self::Hour24)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct DatePickerState {
    pub(crate) calendar: crate::CalendarIdentifier,
    pub(crate) initialized: bool,
    pub(crate) value: Option<CalendarDate>,
    pub(crate) last_prop_value: Option<Option<CalendarDate>>,
    pub(crate) open: bool,
    pub(crate) draft_year: i32,
    pub(crate) draft_month: u32,
    pub(crate) draft_day: u32,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) keyboard_focus: bool,
    pub(crate) focus_handle: FocusHandle,
}

impl DatePickerState {
    fn new(cx: &mut App) -> Self {
        let today = CalendarDate::today();
        Self {
            initialized: false,
            value: None,
            last_prop_value: None,
            open: false,
            calendar: Default::default(),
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
pub(crate) struct TimePickerState {
    pub(crate) initialized: bool,
    pub(crate) value: Option<ClockTime>,
    pub(crate) last_prop_value: Option<Option<ClockTime>>,
    pub(crate) open: bool,
    pub(crate) draft_hour: u32,   // 0..24
    pub(crate) draft_minute: u32, // 0..60
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) keyboard_focus: bool,
    pub(crate) focus_handle: FocusHandle,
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
pub(crate) struct PickerStore {
    dates: HashMap<u64, DatePickerState>,
    times: HashMap<u64, TimePickerState>,
}

impl Global for PickerStore {}

impl PickerStore {
    pub(crate) fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    pub(crate) fn with_date<R>(
        key: u64,
        cx: &mut App,
        f: impl FnOnce(&mut DatePickerState) -> R,
    ) -> R {
        Self::ensure(cx);
        let missing = !cx.global::<Self>().dates.contains_key(&key);
        if missing {
            let st = DatePickerState::new(cx);
            cx.global_mut::<Self>().dates.insert(key, st);
        }
        let st = cx.global_mut::<Self>().dates.get_mut(&key).unwrap();
        f(st)
    }

    pub(crate) fn with_time<R>(
        key: u64,
        cx: &mut App,
        f: impl FnOnce(&mut TimePickerState) -> R,
    ) -> R {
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

/// Split `inner_w` into weighted columns separated by 1px spacers.
fn split_columns(weights: &[f32], inner_w: f32) -> Vec<(f32, f32)> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let total: f32 = weights.iter().sum();
    let room = (inner_w - (n - 1) as f32 * PFLY_SPACER).max(0.0);
    let mut out = Vec::with_capacity(n);
    let mut x = PFLY_BORDER;
    for &w in weights {
        let cw = if total > 0.0 { room * w / total } else { 0.0 };
        out.push((x, cw));
        x += cw + PFLY_SPACER;
    }
    out
}

/// Paint the WinUI 3 segmented picker trigger button.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_picker_trigger(
    bounds: Bounds<Pixels>,
    texts: &[String],
    weights: &[f32],
    left_flags: &[bool],
    vertical: bool,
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
    if vertical && n > 0 {
        let h = bh / n as f32;
        for (i, text) in texts.iter().enumerate() {
            let y = i as f32 * h;
            if i != 0 {
                let rule = FRect::new(
                    PICKER_BORDER,
                    y,
                    (bw - 2. * PICKER_BORDER).max(0.),
                    PFLY_SPACER,
                );
                paint_fill_rounded(
                    rule.to_bounds(ox, oy),
                    0.,
                    colors.ctrl_stroke_default,
                    window,
                );
            }
            paint_text_in_rect(
                FRect::new(0., y, bw, h),
                ox,
                oy,
                text,
                metrics::FONT_SIZE_DEFAULT,
                FontWeight::NORMAL,
                TextAlign::Center,
                text_color,
                true,
                window,
                cx,
            );
        }
    } else if n > 0 && total > 0.0 {
        let room = (bw - 2.0 * PICKER_BORDER - (n - 1) as f32 * PFLY_SPACER).max(0.0);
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
                    PFLY_SPACER,
                    (bh - 2.0 * PICKER_BORDER).max(0.0),
                );
                paint_fill_rounded(
                    spacer.to_bounds(ox, oy),
                    0.0,
                    colors.ctrl_stroke_default,
                    window,
                );
                x += PFLY_SPACER;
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

pub(super) fn picker_header(
    custom_header: Option<AnyElement>,
    header: Option<gpui::SharedString>,
    enabled: bool,
    colors: &FluentThemeColors,
) -> Option<AnyElement> {
    custom_header.or_else(|| {
        header.map(|h| {
            div()
                .text_size(px(metrics::FONT_SIZE_DEFAULT))
                .text_color(if enabled {
                    colors.text_primary
                } else {
                    colors.text_disabled
                })
                .child(h)
                .into_any_element()
        })
    })
}

pub(super) struct PickerFlyout {
    position: gpui::Point<Pixels>,
    full_w: f32,
    full_h: f32,
    inner_w: f32,
    pub(super) body_h: f32,
    pub(super) cols: Vec<(f32, f32)>,
    weights: Vec<f32>,
    split: PopupSplitFrame,
}

impl PickerFlyout {
    pub(super) fn new(
        anchor: Bounds<Pixels>,
        width: f32,
        weights: Vec<f32>,
        eased: f32,
        closing: bool,
        window: &Window,
    ) -> Self {
        let viewport = window.viewport_size();
        let win_w = f32::from(viewport.width).max(width + 16.0);
        let win_h = f32::from(viewport.height).max(200.0);
        let full_w = f32::from(anchor.size.width).max(width).min(win_w - 16.0);
        let full_h = PFLY_MAX_H.min(win_h - 16.0);
        let body_h = (full_h - PFLY_ROW_H - 2.0 * PFLY_BORDER).max(40.0);

        let ax = f32::from(anchor.origin.x);
        let ay = f32::from(anchor.origin.y);
        let ah = f32::from(anchor.size.height).max(PICKER_BUTTON_H);
        let center_y = ay + ah * 0.5;
        let popup_x = pfly_constrain(ax, full_w, 8.0, win_w - 8.0, false).round();
        let popup_y = pfly_constrain(
            center_y - (PFLY_BORDER + body_h * 0.5),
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

        let inner_w = (full_w - 2.0 * PFLY_BORDER).max(0.0);
        Self {
            position: point(px(popup_x), px(popup_y + split.visible_top)),
            full_w,
            full_h,
            inner_w,
            body_h,
            cols: split_columns(&weights, inner_w),
            weights,
            split,
        }
    }

    pub(super) fn build(
        self,
        id_prefix: &str,
        is_time: bool,
        wheels: Vec<AnyElement>,
        colors: &FluentThemeColors,
        on_accept: UiAction,
        on_dismiss: UiAction,
    ) -> impl IntoElement + use<> {
        let Self {
            position,
            full_w,
            full_h,
            inner_w,
            body_h,
            cols,
            weights: weights_bg,
            split,
        } = self;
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
                    paint_fill_rounded(bounds, PFLY_RADIUS, colors_bg.flyout_background, window);
                    paint_stroke_rounded(
                        bounds,
                        PFLY_RADIUS,
                        colors_bg.flyout_border,
                        PFLY_BORDER,
                        window,
                    );

                    // Center accent selection band
                    let pad = if is_time {
                        PFLY_OVERLAY_PAD
                    } else {
                        PFLY_BAND_PAD
                    };
                    let band = FRect::new(
                        PFLY_BORDER + pad,
                        PFLY_BORDER + (body_h - PFLY_BAND_H) * 0.5,
                        (bw - 2.0 * (PFLY_BORDER + pad)).max(0.0),
                        PFLY_BAND_H,
                    );
                    paint_fill_rounded(
                        band.to_bounds(ox, oy),
                        PFLY_RADIUS,
                        colors_bg.accent_default,
                        window,
                    );

                    // Column vertical dividers
                    let split = split_columns(&weights_bg, (bw - 2.0 * PFLY_BORDER).max(0.0));
                    for col in split.iter().take(split.len().saturating_sub(1)) {
                        let sep = FRect::new(col.0 + col.1, PFLY_BORDER, PFLY_SPACER, body_h);
                        paint_fill_rounded(
                            sep.to_bounds(ox, oy),
                            0.0,
                            colors_bg.divider_stroke_default,
                            window,
                        );
                    }

                    // Bottom horizontal rule above Accept/Dismiss buttons
                    let rule = FRect::new(
                        PFLY_BORDER,
                        PFLY_BORDER + body_h,
                        (bw - 2.0 * PFLY_BORDER).max(0.0),
                        PFLY_SPACER,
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

        let row_y = PFLY_BORDER + body_h;
        let half = inner_w * 0.5;
        let btn_h = PFLY_ROW_H - 8.0;
        let accept_x = PFLY_BORDER + if is_time { 2.0 } else { 4.0 };
        let dismiss_x = PFLY_BORDER + half + 2.0;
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
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .on_click(move |_, w, cx| dismiss_btn_cb(w, cx))
            .child(font_icon("Cancel").size(14.0).color(icon_fg));

        let mut card = div()
            .relative()
            .top(px(-split.visible_top))
            .w(px(full_w))
            .h(px(full_h))
            .child(bg_layer);

        for (wheel, (cx_pos, cw)) in wheels.into_iter().zip(cols) {
            card = card.child(
                div()
                    .absolute()
                    .left(px(cx_pos))
                    .top(px(PFLY_BORDER))
                    .w(px(cw))
                    .h(px(body_h))
                    .child(wheel),
            );
        }

        card = card.child(accept_btn).child(dismiss_btn);

        let shell = div()
            .occlude()
            .relative()
            .w(px(full_w))
            .h(px(split.visible_h.max(1.0)))
            .opacity(split.opacity)
            .rounded(px(PFLY_RADIUS))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down_out(move |_, w, cx| {
                dismiss_out_cb(w, cx);
            })
            .child(card);
        deferred(anchored().position(position).snap_to_window().child(shell)).with_priority(10)
    }
}

/// Constrain popup position within `[lo, hi]`.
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
