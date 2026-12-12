use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored, canvas,
    deferred, div, point, px,
};

use crate::controls::datetime::{CalendarDate, MONTH_NAMES, days_in_month};
use crate::controls::looping_selector::{
    KeyInterceptCallback, LoopingSelector, looping_focus_handle, looping_reset_wheel,
    looping_set_keyboard_focus, looping_target_index,
};
use crate::controls::picker_flyout::*;
use crate::controls::primitives::{
    PopupAnimStyle, anchor_bounds_tracker, eval_popup_split_frame, step_popup_open_progress,
};
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type DateCallback = Rc<dyn Fn(CalendarDate, &mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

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
