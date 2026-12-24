use crate::controls::callbacks::{UiAction, UiEvent, UiPair};
use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored, canvas,
    deferred, div, point, px,
};

use crate::controls::datetime::ClockTime;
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

type TimeCallback = Rc<dyn Fn(ClockTime, &mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

// ============================================================================
// TimePicker
// ============================================================================

/// WinUI 3 `TimePicker` segmented button + 2/3-wheel `PickerFlyout`.
#[derive(IntoElement)]
pub struct TimePicker {
    id: ElementId,
    header_placement: crate::ControlHeaderPlacement,
    header: Option<SharedString>,
    custom_header: Option<gpui::AnyElement>,
    selected_changed: Option<UiPair<Option<ClockTime>, Option<ClockTime>>>,
    opened: Option<UiAction>,
    closed: Option<UiAction>,
    time: Option<Option<ClockTime>>,
    periods: [String; 2],
    hour_hint: String,
    minute_hint: String,
    clock: ClockIdentifier,
    minute_increment: u32,
    width: f32,
    enabled: bool,
    controlled_open: Option<bool>,
    overlay: bool,
    on_toggle: Option<BoolCallback>,
    on_change: Option<TimeCallback>,
}

impl TimePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header_placement: Default::default(),
            header: None,
            custom_header: None,
            selected_changed: None,
            opened: None,
            closed: None,
            time: None,
            periods: ["AM".into(), "PM".into()],
            hour_hint: "hour".into(),
            minute_hint: "minute".into(),
            clock: ClockIdentifier::System,
            minute_increment: 1,
            width: FLUX_TIME_PICKER_W,
            enabled: true,
            controlled_open: None,
            overlay: false,
            on_toggle: None,
            on_change: None,
        }
    }

    pub fn header_element(mut self, header: impl IntoElement) -> Self {
        self.custom_header = Some(header.into_any_element());
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opened = Some(Rc::new(f));
        self
    }
    pub fn on_closed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.closed = Some(Rc::new(f));
        self
    }
    pub fn on_selected_time_changed(
        mut self,
        f: impl Fn(Option<ClockTime>, Option<ClockTime>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.selected_changed = Some(Rc::new(f));
        self
    }
    pub fn header_placement(mut self, placement: crate::ControlHeaderPlacement) -> Self {
        self.header_placement = placement;
        self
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

    pub fn period_labels(mut self, am: impl Into<String>, pm: impl Into<String>) -> Self {
        self.periods = [am.into(), pm.into()];
        self
    }
    pub fn placeholders(mut self, hour: impl Into<String>, minute: impl Into<String>) -> Self {
        self.hour_hint = hour.into();
        self.minute_hint = minute.into();
        self
    }
    pub fn display_fields(&self, time: Option<ClockTime>) -> Vec<String> {
        let h12 = self.clock.is_12h();
        let mut result = if let Some(t) = time {
            let t = coerce_time(t, self.minute_increment);
            let h = if h12 { (t.hour + 11) % 12 + 1 } else { t.hour };
            vec![h.to_string(), format!("{:02}", t.minute)]
        } else {
            vec![self.hour_hint.clone(), self.minute_hint.clone()]
        };
        if h12 {
            result.push(self.periods[usize::from(time.is_some_and(|t| t.hour >= 12))].clone());
        }
        result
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

    pub fn light_dismiss_overlay(mut self, enabled: bool) -> Self {
        self.overlay = enabled;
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
                if self.controlled_open == Some(true) && !st.open {
                    let t = coerce_time(st.value.unwrap_or_else(ClockTime::now), step_raw);
                    st.draft_hour = t.hour;
                    st.draft_minute = t.minute;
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

        let texts = self.display_fields(value);
        let history = window.use_keyed_state(("picker-history", key), cx, |_, _| {
            std::cell::Cell::new((value, false))
        });
        let (previous, was_open) = history.read(cx).replace((value, is_open));
        if previous != value
            && let Some(cb) = self.selected_changed
        {
            window.defer(cx, move |w, cx| cb(previous, value, w, cx));
        }
        if is_open != was_open
            && let Some(cb) = if is_open { self.opened } else { self.closed }
        {
            window.defer(cx, move |w, cx| cb(w, cx));
        }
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

        let open_flyout: UiEvent<bool> = {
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

        let accept_flyout: UiAction = {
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

        let dismiss_flyout: UiAction = {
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
            .track_focus(&focus_handle.clone().tab_stop(enabled))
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
                            false,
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

        let root = div().id(self.id).relative().flex().flex_col().gap(px(4.));
        let header = self.custom_header.or_else(|| {
            self.header.map(|h| {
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
        });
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
                        self.periods,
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

                if self.overlay {
                    anchor_wrap = anchor_wrap.child(
                        crate::controls::interaction::light_dismiss_overlay(window, 9),
                    );
                }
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

        self.header_placement
            .wrap(header, root.child(anchor_wrap), 4.)
    }
}
