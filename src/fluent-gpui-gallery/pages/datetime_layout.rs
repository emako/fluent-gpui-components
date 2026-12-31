use fluent_gpui_components::{
    ButtonStyle, CalendarDate, CalendarSelectionMode, ClockIdentifier, ClockTime, MONTH_NAMES,
    PagerButtonVisibility, PagerDisplayMode, SplitViewDisplayMode, SplitViewPlacement, button,
    calendar_view, card, checkbox, combo_box, date_picker, expander, fluent_text, font_icon,
    list_view, looping_selector, pager_control, scroll_bar, slider, split_view, time_picker,
    toggle_switch,
};
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

use crate::pages::home_settings::{example_plain, example_section, page_header};
use crate::state::GalleryApp;

fn calendar_date_text(date: Option<CalendarDate>) -> String {
    match date {
        Some(d) => format!("Selected: {}", d.format_iso()),
        None => "Nothing selected".into(),
    }
}

pub fn render_calendar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_single = cx.entity().clone();
    let v_multi = cx.entity().clone();
    let multi_count = app.calendar_multi.len();
    let multi_text = format!(
        "{multi_count} date{} selected",
        if multi_count == 1 { "" } else { "s" }
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "CalendarView",
            "A month grid that scrolls through MinDate..MaxDate. The header button zooms out to the year and decade views, the arrows page by month, year or decade, and Ctrl+Up / Ctrl+Down switch views from the keyboard.",
        ))
        .child(example_section(
            "Single selection with the 13th unavailable and activity markers on the 16th.",
            calendar_view("cal-single")
                .on_day_item_changing(|date, item| {
                    item.is_blackout = date.day == 13;
                    if date.day == 16 {
                        item.set_density_colors([
                            fluent_gpui_components::rgb_bytes(16, 124, 16),
                            fluent_gpui_components::rgb_bytes(0, 95, 184),
                        ]);
                    }
                })
                .date(app.calendar_date)
                .selection_mode(CalendarSelectionMode::Single)
                .on_date(move |date, selected, _, cx| {
                    v_single.update(cx, |a, cx| {
                        if selected {
                            a.calendar_date = Some(date);
                        } else if a.calendar_date == Some(date) {
                            a.calendar_date = None;
                        }
                        cx.notify();
                    });
                }),
            Some(calendar_date_text(app.calendar_date)),
        ))
        .child(example_section(
            "SelectionMode Multiple: each click toggles a date.",
            calendar_view("cal-multi").selected_dates(app.calendar_multi.iter().copied())
                .selection_mode(CalendarSelectionMode::Multiple)
                .on_date(move |date, selected, _, cx| {
                    v_multi.update(cx, |a, cx| {
                        if selected {
                            a.calendar_multi.insert(date);
                        } else {
                            a.calendar_multi.remove(&date);
                        }
                        cx.notify();
                    });
                }),
            Some(multi_text),
        ))
        .child(example_section(
            "MinDate and MaxDate limit the range; the arrows disable at the ends.",
            calendar_view("cal-range")
                .date(Some(CalendarDate::new(2026, 4, 15)))
                .min_date(CalendarDate::new(2026, 3, 10))
                .max_date(CalendarDate::new(2026, 7, 20)),
            None,
        ))
        .child(example_section(
            "A disabled CalendarView.",
            calendar_view("cal-disabled").enabled(false),
            None,
        ))
        .into_any_element()
}

fn picker_date_text(date: Option<CalendarDate>) -> String {
    match date {
        Some(d) => format!("Picked: {}", d.format_iso()),
        None => "(no date)".into(),
    }
}

pub fn render_date_picker(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v = cx.entity().clone();
    let calendar_owner = v.clone();
    let converted = v.clone();
    let sample = app
        .date_picker_date
        .unwrap_or_else(|| CalendarDate::new(2024, 2, 29));
    let thai = date_picker("dp-thai")
        .calendar_identifier(fluent_gpui_components::CalendarIdentifier::Thai)
        .date(Some(sample))
        .light_dismiss_overlay(true)
        .on_change(move |date, _, cx| {
            converted.update(cx, |app, cx| {
                app.date_picker_date = Some(date);
                cx.notify();
            });
        });
    div().w_full().flex().flex_col().gap(px(20.0)).child(page_header(
            "DatePicker",
            "Choose a date with the calendar or the wheels. Press Enter to accept, or Escape to cancel.",
        ))
        .child(example_section(
            "A DatePicker with a header. Escape or a click outside dismisses it unchanged.",
            date_picker("dp-main")
                .header("Pick a date")
                .date(app.date_picker_date)
                .on_change(move |d, _, cx| {
                    v.update(cx, |a, cx| {
                        a.date_picker_date = Some(d);
                        cx.notify();
                    });
                }),
            Some(picker_date_text(app.date_picker_date)),
        ))
        .child(example_section(
            "CalendarDatePicker with the same selected date.",
            fluent_gpui_components::calendar_date_picker("dp-calendar").date(app.date_picker_date)
                .on_date_changed(move|_,date,_,cx|calendar_owner.update(cx,|a,cx|{a.date_picker_date=date;cx.notify();})),
            None,
        ))
        .child(example_section(
            "Thai Buddhist year with a Gregorian value.",
        thai,
        Some(sample.format_iso()),
    ))
    .child(example_section(
        "Localized year, month and day.",
            date_picker("dp-cn").date_order(fluent_gpui_components::DateOrder::YearMonthDay)
              .year_format(|y|format!("{y}年")).month_format(|m|format!("{m}月")).day_format(|d|format!("{d}日"))
              .date(Some(CalendarDate::new(2024,2,29))),
            None,
        ))
        .child(example_section(
            "With no date each column shows its name.",
            date_picker("dp-empty").header("Birthday").header_placement(fluent_gpui_components::ControlHeaderPlacement::Left),
            None,
        ))
        .child(example_section(
            "Years are limited to a range with MinYear and MaxYear.",
            date_picker("dp-range")
                .header("2024 to 2030")
                .date(Some(CalendarDate::new(2027, 6, 15)))
                .min_year(2024)
                .max_year(2030),
            None,
        ))
        .child(example_section(
            "A disabled DatePicker.",
            date_picker("dp-disabled")
                .header("Disabled")
                .date(app.date_picker_date)
                .enabled(false),
            None,
        ))
        .into_any_element()
}

fn picker_time_text(t: ClockTime) -> String {
    format!("Picked: {}", t.format_24h())
}

pub fn render_time_picker(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v12 = cx.entity().clone();
    let v24 = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TimePicker",
            "Like the DatePicker, a button over a flyout of looping selectors. The clock follows the system unless the control says 12 or 24 hours, and the minutes step by the minute increment.",
        ))
        .child(example_section(
            "A 12-hour TimePicker.",
            time_picker("tp-12h")
                .header("Alarm")
                .time(Some(app.time_picker_12))
                .clock(ClockIdentifier::Hour12)
                .on_change(move |t, _, cx| {
                    v12.update(cx, |a, cx| {
                        a.time_picker_12 = t;
                        cx.notify();
                    });
                }),
            Some(picker_time_text(app.time_picker_12)),
        ))
        .child(example_section(
            "A 24-hour clock with a 15 minute increment.",
            time_picker("tp-24h")
                .header("Departure")
                .time(Some(app.time_picker_24))
                .clock(ClockIdentifier::Hour24)
                .minute_increment(15)
                .on_change(move |t, _, cx| {
                    v24.update(cx, |a, cx| {
                        a.time_picker_24 = t;
                        cx.notify();
                    });
                }),
            Some(picker_time_text(app.time_picker_24)),
        ))
        .child(example_section(
            "With no time each column shows its name.",
            time_picker("tp-empty").header("Reminder").header_placement(fluent_gpui_components::ControlHeaderPlacement::Left),
            None,
        ))
        .child(example_section(
            "A disabled TimePicker.",
            time_picker("tp-disabled")
                .header("Disabled")
                .time(Some(ClockTime::new(8, 0)))
                .enabled(false),
            None,
        ))
        .into_any_element()
}

pub fn render_looping(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    use fluent_gpui_components::ActiveFluentTheme;
    let ink = cx.fluent_theme().colors.accent_default;
    const SPEEDS: [&str; 5] = ["Slowest", "Slow", "Normal", "Fast", "Fastest"];
    let v = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "LoopingSelector",
            "A LoopingSelector is the wheel the date and time pickers spin. It snaps to whole items, so whichever item comes to rest in the middle is the selection.",
        ))
        .child(example_section(
            "A looping wheel. Spinning past either end carries on from the other.",
            looping_selector("lp-months", MONTH_NAMES, app.looping_idx)
                .width(140.0)
                .height(200.0)
                .should_loop(true)
                .on_select(move |idx, _, cx| {
                    v.update(cx, |a, cx| {
                        a.looping_idx = idx;
                        cx.notify();
                    });
                }),
            Some(MONTH_NAMES[app.looping_idx % MONTH_NAMES.len()].into()),
        ))
        .child(example_section(
            "Without looping the wheel stops at the first and last item.",
            looping_selector("lp-speeds", SPEEDS, 2)
                    .item_element_template(move|i,label,state|{
                        let bars=div().flex().gap(px(2.)).items_end().w(px(28.))
                            .children((0..=i).map(|v|div().rounded(px(1.)).bg(ink).w(px(3.)).h(px(4.+v as f32*3.))));
                        div().w_full().flex().items_center().gap(px(12.)).pl(px(8.)).child(bars).child(fluent_text(label.clone()).weight(if state.selected{FontWeight::SEMIBOLD}else{FontWeight::NORMAL}))
                    })
                    .width(160.0)
                .height(200.0)
                .should_loop(false),
            None,
        ))
        .child(example_section(
            "A disabled LoopingSelector.",
            looping_selector("lp-disabled", MONTH_NAMES, 0)
                .width(140.0)
                .height(200.0)
                .should_loop(true)
                .enabled(false),
            None,
        ))
        .into_any_element()
}

pub fn render_expander(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_exp = cx.entity().clone();
    let v_chk = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Expander",
            "An Expander shows a header and reveals a content region when toggled.",
        ))
        .child(example_plain(
            "An Expander with interactive content.",
            expander("exp-main", "This Expander is bound to the model")
                .expanded(app.exp_open)
                .child(fluent_text(
                    "Anything can live in here — it is a normal container.",
                ))
                .child(
                    checkbox("exp-check", "Even this checkbox from the CheckBox page")
                        .checked(app.checkbox_basic)
                        .on_change(move |checked, _, cx| {
                            v_chk.update(cx, |a, cx| {
                                a.checkbox_basic = checked;
                                cx.notify();
                            });
                        }),
                )
                .on_toggle(move |open, _, cx| {
                    v_exp.update(cx, |a, cx| {
                        a.exp_open = open;
                        cx.notify();
                    });
                }),
            None,
        ))
        .into_any_element()
}

pub fn render_split_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    const MODES: [&str; 4] = ["Inline", "CompactInline", "Overlay", "CompactOverlay"];
    const NAV: [&str; 4] = ["People", "Globe", "Message", "Mail"];

    let v_toggle = cx.entity().clone();
    let v_open = cx.entity().clone();
    let v_place = cx.entity().clone();
    let v_mode_toggle = cx.entity().clone();
    let v_mode_sel = cx.entity().clone();
    let v_open_len = cx.entity().clone();
    let v_compact_len = cx.entity().clone();
    let v_nav = cx.entity().clone();

    let is_right = app.split_view_placement == SplitViewPlacement::Right;
    let mode_idx = match app.split_view_mode {
        SplitViewDisplayMode::Inline => 0,
        SplitViewDisplayMode::CompactInline => 1,
        SplitViewDisplayMode::Overlay => 2,
        SplitViewDisplayMode::CompactOverlay => 3,
    };

    let pane = div()
        .size_full()
        .pt(px(12.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div().ml(px(60.0)).child(
                fluent_text("PANE CONTENT")
                    .size(14.0)
                    .weight(FontWeight::SEMIBOLD),
            ),
        )
        .child(
            list_view("sv-nav-list", NAV.len(), move |i| {
                let icon = font_icon(NAV[i]).size(16.0);
                let label = fluent_text(NAV[i]).size(14.0);
                if is_right {
                    div()
                        .w_full()
                        .pr(px(2.0))
                        .flex()
                        .items_center()
                        .gap(px(24.0))
                        .child(div().flex_1().child(label))
                        .child(icon)
                } else {
                    div()
                        .w_full()
                        .pl(px(2.0))
                        .flex()
                        .items_center()
                        .gap(px(24.0))
                        .child(icon)
                        .child(label)
                }
            })
            .height(250.0)
            .item_height(40.0)
            .selected(app.split_view_nav)
            .on_select(move |sel, _, cx| {
                v_nav.update(cx, |a, cx| {
                    a.split_view_nav = sel;
                    cx.notify();
                });
            }),
        );

    let page_label = app
        .split_view_nav
        .and_then(|i| NAV.get(i))
        .map(|name| format!("{name} Page"))
        .unwrap_or_default();

    let content = div()
        .pl(px(12.0))
        .pt(px(12.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            fluent_text("SPLITVIEW CONTENT")
                .size(14.0)
                .weight(FontWeight::SEMIBOLD),
        )
        .child(fluent_text(page_label).size(14.0));

    let option = |header: &'static str, control: AnyElement| {
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(fluent_text(header).size(14.0))
            .child(control)
    };

    let options = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(
            button("sv-toggle", "IsPaneOpen")
                .style(if app.split_view_open {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Default
                })
                .on_click(move |_, cx| {
                    v_toggle.update(cx, |a, cx| {
                        a.split_view_open = !a.split_view_open;
                        cx.notify();
                    });
                }),
        )
        .child(option(
            "Placement",
            toggle_switch("sv-place")
                .labels("Left", "Right")
                .on(is_right)
                .on_change(move |right, _, cx| {
                    v_place.update(cx, |a, cx| {
                        a.split_view_placement = if right {
                            SplitViewPlacement::Right
                        } else {
                            SplitViewPlacement::Left
                        };
                        cx.notify();
                    });
                })
                .into_any_element(),
        ))
        .child(option(
            "DisplayMode",
            combo_box("sv-mode", MODES)
                .width(196.0)
                .selected(Some(mode_idx))
                .open(app.split_view_mode_open)
                .on_toggle(move |open, _, cx| {
                    v_mode_toggle.update(cx, |a, cx| {
                        a.split_view_mode_open = open;
                        cx.notify();
                    });
                })
                .on_select(move |idx, _, cx| {
                    v_mode_sel.update(cx, |a, cx| {
                        a.split_view_mode = match idx {
                            1 => SplitViewDisplayMode::CompactInline,
                            2 => SplitViewDisplayMode::Overlay,
                            3 => SplitViewDisplayMode::CompactOverlay,
                            _ => SplitViewDisplayMode::Inline,
                        };
                        a.split_view_mode_open = false;
                        cx.notify();
                    });
                })
                .into_any_element(),
        ))
        .child(option(
            "OpenPaneLength",
            slider("sv-open-len")
                .width(196.0)
                .min(128.0)
                .max(500.0)
                .step(8.0)
                .value(app.split_view_open_len)
                .show_value(false)
                .on_change(move |val, _, cx| {
                    v_open_len.update(cx, |a, cx| {
                        a.split_view_open_len = val;
                        cx.notify();
                    });
                })
                .into_any_element(),
        ))
        .child(option(
            "CompactPaneLength",
            slider("sv-compact-len")
                .width(196.0)
                .min(24.0)
                .max(128.0)
                .step(8.0)
                .value(app.split_view_compact_len)
                .show_value(false)
                .on_change(move |val, _, cx| {
                    v_compact_len.update(cx, |a, cx| {
                        a.split_view_compact_len = val;
                        cx.notify();
                    });
                })
                .into_any_element(),
        ));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "SplitView",
            "A collapsible side pane beside main content: Inline and CompactInline push the content; Overlay and CompactOverlay float the pane over it.",
        ))
        .child(example_plain(
            "A basic SplitView.",
            div()
                .flex()
                .flex_wrap()
                .gap(px(24.0))
                .child(
                    split_view("sv-demo")
                        .width(400.0)
                        .height(300.0)
                        .pane_open(app.split_view_open)
                        .on_open(move |open, _, cx| {
                            v_open.update(cx, |a, cx| {
                                a.split_view_open = open;
                                cx.notify();
                            });
                        })
                        .display_mode(app.split_view_mode)
                        .placement(app.split_view_placement)
                        .open_pane_length(app.split_view_open_len)
                        .compact_pane_length(app.split_view_compact_len)
                        .pane(pane)
                        .content(content),
                )
                .child(options),
            None,
        ))
        .into_any_element()
}

pub fn render_pager(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let v_panel = cx.entity().clone();
    let v_number = cx.entity().clone();
    let v_combo = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "PagerControl",
            "A numeric/arrow pager (distinct from the dot PipsPager): First/Previous/Next/Last buttons around a number panel with ellipses, a NumberBox, or a ComboBox.",
        ))
        .child(example_plain(
            "Number panel (32 pages) with First/Last buttons.",
            card()
                .w_full()
                .gap(12.0)
                .items_start()
                .child(
                    pager_control("pg-panel", 32, app.pager_page)
                        .display_mode(PagerDisplayMode::ButtonPanel)
                        .first_button_visibility(PagerButtonVisibility::Visible)
                        .last_button_visibility(PagerButtonVisibility::Visible)
                        .on_select(move |p, _, cx| {
                            v_panel.update(cx, |a, cx| {
                                a.pager_page = p;
                                cx.notify();
                            });
                        }),
                )
                .child(fluent_text(format!("Page {} of 32", app.pager_page + 1)).size(13.0)),
            None,
        ))
        .child(example_plain(
            "NumberBox display.",
            pager_control("pg-number", 32, app.pager_page)
                .display_mode(PagerDisplayMode::NumberBox)
                .on_select(move |p, _, cx| {
                    v_number.update(cx, |a, cx| {
                        a.pager_page = p;
                        cx.notify();
                    });
                }),
            None,
        ))
        .child(example_plain(
            "ComboBox display.",
            pager_control("pg-combo", 32, app.pager_page)
                .display_mode(PagerDisplayMode::ComboBox)
                .on_select(move |p, _, cx| {
                    v_combo.update(cx, |a, cx| {
                        a.pager_page = p;
                        cx.notify();
                    });
                }),
            None,
        ))
        .into_any_element()
}

fn scroll_bar_palette(cx: &gpui::App) -> impl IntoElement {
    use fluent_gpui_components::ActiveFluentTheme;
    const COLORS: [(&str, u32); 18] = [
        ("Glacier", 0x81D4FA),
        ("Cobalt", 0x688CF7),
        ("Lavender", 0xAE9BFF),
        ("Orchid", 0xCA83DE),
        ("Rose", 0xEE83A0),
        ("Coral", 0xFE9373),
        ("Apricot", 0xFFBA79),
        ("Honey", 0xF9CE64),
        ("Lime", 0xBDDA73),
        ("Fern", 0x79CC93),
        ("Jade", 0x5CC7B2),
        ("Lagoon", 0x54C6DB),
        ("Azure", 0x519DE8),
        ("Slate", 0x8F9DB8),
        ("Mist", 0xC1D1DD),
        ("Sand", 0xD6C4A2),
        ("Copper", 0xC6936E),
        ("Poppy", 0xE77171),
    ];

    let colors = &cx.fluent_theme().colors;
    div()
        .flex()
        .flex_col()
        .w_full()
        .children(COLORS.map(|(name, hex)| {
            div()
                .w_full()
                .h(px(40.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .pl(px(16.))
                .pr(px(32.))
                .gap(px(12.))
                .child(div().size(px(22.)).rounded(px(5.)).bg(gpui::rgb(hex)))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(colors.text_primary)
                        .child(name),
                )
                .child(
                    div()
                        .w(px(68.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(colors.text_secondary)
                        .child(format!("#{hex:06X}")),
                )
        }))
}

pub fn render_scroll_bar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    use fluent_gpui_components::{
        ActiveFluentTheme, FluentAnimator, ScrollBarIndicatorMode as Mode, scroll_viewer,
    };
    let preview = cx.entity();
    let view = cx.entity();
    let auto_hide = app
        .scroll_bar_auto_hide
        .unwrap_or_else(|| FluentAnimator::global(cx).auto_hide_scroll_bars());
    let modes = [
        ("Auto", None),
        ("MouseIndicator", Some(Mode::Mouse)),
        ("TouchIndicator", Some(Mode::Touch)),
        ("None", Some(Mode::None)),
    ];
    let mode = app.viewer_indicator_mode;
    let help = match mode {
        Some(Mode::None) => "The indicator is hidden. You can still scroll the list.",
        Some(Mode::Touch) => "Scroll the list to move the thin indicator. It cannot be dragged.",
        None if auto_hide => {
            "Touch pans show a thin indicator. Move the mouse over the bar to reveal the arrows."
        }
        _ if auto_hide => {
            "Move over the list to see the thin indicator. Pause on it to reveal the arrows."
        }
        _ => "The track and arrows stay visible while auto-hide is off.",
    };
    let options = div()
        .w(px(248.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            combo_box("sb-viewer-mode", modes.map(|(label, _)| label))
                .header("IndicatorMode")
                .width(192.)
                .selected(modes.iter().position(|&(_, value)| value == mode))
                .on_select(move |index, _, cx| {
                    view.update(cx, |a, cx| {
                        a.viewer_indicator_mode = modes[index].1;
                        cx.notify();
                    });
                }),
        )
        .child(
            toggle_switch("sb-auto-hide")
                .header("Automatically hide scroll bars")
                .on(auto_hide)
                .on_change(move |value, _, cx| {
                    preview.update(cx, |a, cx| {
                        a.scroll_bar_auto_hide = Some(value);
                        cx.notify();
                    });
                }),
        )
        .child(fluent_text(help).size(13.).secondary())
        .child(
            fluent_text("Only the samples on this page change.")
                .size(12.)
                .secondary(),
        );
    let mut viewer = scroll_viewer("sb-colors")
        .h(240.)
        .auto_hide_scroll_bars(auto_hide);
    if let Some(mode) = mode {
        viewer = viewer.indicator_mode(mode);
    }
    let palette = div()
        .w(px(288.))
        .max_w_full()
        .rounded(px(4.))
        .overflow_hidden()
        .bg(cx.fluent_theme().colors.solid_background)
        .child(viewer.child(scroll_bar_palette(cx)));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ScrollBar",
            "Scroll the color list or drag its thumb. The size of the thumb shows how much of the content fits in the viewport.",
        ))
        .child(example_plain(
            "ScrollViewer with an overlay ScrollBar",
            card().w_full().child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(28.))
                    .child(palette)
                    .child(options),
            ),
            None,
        ))
        .child(standalone_scroll_bars(app, auto_hide, cx))
        .into_any_element()
}

fn standalone_scroll_bars(
    app: &GalleryApp,
    auto_hide: bool,
    cx: &mut Context<GalleryApp>,
) -> impl IntoElement {
    use fluent_gpui_components::{ScrollBarIndicatorMode as Mode, TypeStyle};

    let mode = app.scroll_indicator_mode;
    let modes = [
        ("MouseIndicator", Mode::Mouse),
        ("TouchIndicator", Mode::Touch),
        ("None", Mode::None),
    ];
    let view = cx.entity();
    let selector = combo_box("sb-indicator-mode", modes.map(|(label, _)| label))
        .header("IndicatorMode")
        .width(192.)
        .selected(modes.iter().position(|&(_, value)| value == mode))
        .on_select(move |index, _, cx| {
            view.update(cx, |a, cx| {
                a.scroll_indicator_mode = modes[index].1;
                cx.notify();
            });
        });
    let help = match mode {
        Mode::Mouse => "Drag either thumb. The disabled indicator follows the horizontal bar.",
        Mode::Touch => "The thin bars show position only. Switch to MouseIndicator to drag.",
        Mode::None => "Both bars are hidden. Their values are preserved.",
    };
    let v = cx.entity();
    let vertical = scroll_bar("sb-v")
        .indicator_mode(mode)
        .always_visible(!auto_hide)
        .length(200.)
        .max(1000.)
        .value(app.scroll_v)
        .viewport_size(200.)
        .on_change(move |value, _, cx| {
            v.update(cx, |a, cx| {
                a.scroll_v = value;
                cx.notify();
            });
        });
    let horizontal_bar = |id: &'static str| {
        scroll_bar(id)
            .horizontal(true)
            .length(300.)
            .max(500.)
            .value(app.scroll_h)
            .viewport_size(100.)
    };
    let h = cx.entity();
    let horizontal = horizontal_bar("sb-h")
        .indicator_mode(mode)
        .always_visible(!auto_hide)
        .small_change(5.)
        .large_change(100.)
        .on_change(move |value, _, cx| {
            h.update(cx, |a, cx| {
                a.scroll_h = value;
                cx.notify();
            });
        });
    let follower = horizontal_bar("sb-disabled")
        .indicator_mode(Mode::Touch)
        .enabled(false);
    let caption = |text| fluent_text(text).size(13.).secondary();
    let column = || div().flex().flex_col().gap(px(8.));
    example_section(
        "Standalone scroll bars",
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(28.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(vertical)
                    .child(
                        column()
                            .w(px(248.))
                            .child(
                                fluent_text(format!("Vertical   {:.0} / 1000", app.scroll_v))
                                    .style(TypeStyle::BodyStrong),
                            )
                            .child(caption("Viewport 200  ·  Steps 1 / 10"))
                            .child(selector)
                            .child(div().min_h(px(36.)).child(caption(help))),
                    ),
            )
            .child(
                column()
                    .w(px(300.))
                    .child(
                        fluent_text(format!("Horizontal   {:.0} / 500", app.scroll_h))
                            .style(TypeStyle::BodyStrong),
                    )
                    .child(caption("Viewport 100  ·  Steps 5 / 100"))
                    .child(horizontal)
                    .child(
                        div()
                            .mt(px(12.))
                            .child(caption("TouchIndicator (disabled)")),
                    )
                    .child(follower),
            ),
        None,
    )
}

pub fn render_scroll_view(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    use fluent_gpui_components::{
        ActiveFluentTheme, AnnotatedScrollBarLabel, ScrollBarVisibility, ZoomMode,
        anchor_bounds_tracker, anim_key, annotated_scroll_bar, scroll_view,
    };
    let controller = app.document_scroll.clone();
    let view = controller.view();
    let zoom = view.zoom_factor.max(1.);
    let home = controller.clone();
    let bigger = controller.clone();
    let smaller = controller.clone();
    let ink = cx.fluent_theme().colors.accent_default;
    const CHAPTERS: [(&str, &str); 5] = [
        (
            "Overview",
            "Start with the task a reader needs to complete. Use plain language and a clear first action.",
        ),
        (
            "Layout",
            "Keep related controls together. Let text wrap and keep the main action visible when space is tight.",
        ),
        (
            "Color",
            "Use a neutral surface for content. Pair color with a label, a shape or a symbol to communicate state.",
        ),
        (
            "Motion",
            "Show how items move from one place to another. Respect the system preference for reduced motion.",
        ),
        (
            "Input",
            "Support pointer and keyboard navigation. Keep focus on the current item when the layout changes.",
        ),
    ];
    let document = scroll_view("book")
        .presenter(controller.clone())
        .height(320.)
        .configure(move |v| {
            v.vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden)
                .zoom_mode(ZoomMode::Enabled)
                .zoom_range(1., 1.5)
                .zoom_content(move |z| {
                    let mut body = div().w_full().flex().flex_col();
                    for (index, (title, paragraph)) in CHAPTERS.iter().enumerate() {
                        let h = if index + 1 == CHAPTERS.len() {
                            320.
                        } else {
                            200. * z
                        };
                        body = body.child(
                            div()
                                .w_full()
                                .flex_shrink_0()
                                .h(px(h))
                                .p(px(15. * z))
                                .flex()
                                .flex_col()
                                .gap(px(9. * z))
                                .child(
                                    fluent_text(format!("{:02}", index + 1))
                                        .color(ink)
                                        .size(12. * z),
                                )
                                .child(
                                    fluent_text(*title)
                                        .size(22. * z)
                                        .weight(FontWeight::SEMIBOLD),
                                )
                                .child(fluent_text(*paragraph).size(14. * z).text_wrapping(true)),
                        );
                    }
                    body
                })
        })
        .on_view_changed(|_, w, _| w.refresh());
    let labels = CHAPTERS
        .iter()
        .enumerate()
        .map(|(i, (title, _))| AnnotatedScrollBarLabel::new(*title, 200. * i as f32 * zoom));
    let markers = div()
        .relative()
        .w(px(108.))
        .h(px(320.))
        .flex_shrink_0()
        .child(
            annotated_scroll_bar("chapter-titles", controller)
                .width(108.)
                .height(320.)
                .labels(labels)
                .small_change(32.)
                .detail_label(|y| format!("{y:.0} px").into()),
        )
        .child(anchor_bounds_tracker(anim_key(&"chapter-index".into())));
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(20.))
        .child(page_header(
            "ScrollView",
            "Click a chapter on the right or focus the rail and use the arrow keys.",
        ))
        .child(example_section(
            "Zoom and position",
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(button("chapter-home", "Start").on_click(move |w, _| {
                    home.scroll_to(0., 0., w);
                }))
                .child(
                    button("chapter-out", "Zoom out")
                        .enabled(zoom > 1.)
                        .on_click(move |w, _| {
                            smaller.zoom_by(-0.25, None, w);
                        }),
                )
                .child(
                    button("chapter-in", "Zoom in")
                        .enabled(zoom < 1.5)
                        .on_click(move |w, _| {
                            bigger.zoom_by(0.25, None, w);
                        }),
                ),
            Some(format!(
                "{:.0}%   ·   {:.0} / {:.0} px",
                100. * zoom,
                view.vertical_offset,
                view.scrollable_height()
            )),
        ))
        .child(example_plain(
            "AnnotatedScrollBar",
            card().w_full().child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().child(document))
                    .child(markers),
            ),
            None,
        ))
        .into_any_element()
}
