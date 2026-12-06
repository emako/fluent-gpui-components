use fluent_gpui_components::{
    ActiveFluentTheme, CalendarDate, CalendarSelectionMode, ClockIdentifier, ClockTime,
    ExpandDirection, MONTH_NAMES, PagerDisplayMode, SplitViewDisplayMode, SplitViewPlacement,
    button, calendar_view, checkbox, date_picker, expander, fluent_text, looping_selector,
    pager_control, radio_buttons, scroll_bar, scroll_viewer, split_view, time_picker,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::pages::home_settings::{example_section, page_header};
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
            "A CalendarView with single selection (the default).",
            calendar_view("cal-single")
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
            calendar_view("cal-multi")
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
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "DatePicker",
            "A button that shows the date in the system locale's order. It opens a flyout of looping selectors, and the date is only committed when the check button (or Enter) accepts it.",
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
            "With no date each column shows its name.",
            date_picker("dp-empty").header("Birthday"),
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
            time_picker("tp-empty").header("Reminder"),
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
                .width(140.0)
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
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Expander",
            "Collapsible Fluent card supporting downward and upward expansion.",
        ))
        .child(
            expander("exp-down", "Expand down")
                .subtitle("Click the header to reveal details")
                .icon("Info")
                .expanded(app.exp_down_open)
                .content(fluent_text(
                    "Inside an Expander you can place forms, toggles, descriptions, or nested controls.",
                ))
                .on_toggle(move |open, _, cx| {
                    v1.update(cx, |a, cx| {
                        a.exp_down_open = open;
                        cx.notify();
                    });
                }),
        )
        .child(
            expander("exp-up", "Expand up")
                .subtitle("Opens content above the header")
                .icon("ChevronUp")
                .direction(ExpandDirection::Up)
                .expanded(app.exp_up_open)
                .content(fluent_text("Upward-expanding Fluent Expander body."))
                .on_toggle(move |open, _, cx| {
                    v2.update(cx, |a, cx| {
                        a.exp_up_open = open;
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

pub fn render_split_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_open = cx.entity().clone();
    let v_mode = cx.entity().clone();
    let v_place = cx.entity().clone();

    let mode_idx = match app.split_view_mode {
        SplitViewDisplayMode::Inline => 0,
        SplitViewDisplayMode::Overlay => 1,
        SplitViewDisplayMode::CompactInline => 2,
        SplitViewDisplayMode::CompactOverlay => 3,
    };

    let pane = div()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(fluent_text("SplitView Pane").size(14.0))
        .child(
            fluent_text("Inline, Overlay, or Compact")
                .size(12.0)
                .secondary(),
        );

    let content = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(fluent_text("Main Content Area").size(15.0))
        .child(
            fluent_text(format!(
                "Mode: {:?} | Placement: {:?} | Open: {}",
                app.split_view_mode, app.split_view_placement, app.split_view_open
            ))
            .size(13.0)
            .secondary(),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "SplitView",
            "Collapsible side pane + content layout ported from the WinUI 3 SplitView sample.",
        ))
        .child(example_section(
            "Configure SplitView pane open state, display mode, and placement.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            button(
                                "sv-toggle",
                                if app.split_view_open {
                                    "Close pane"
                                } else {
                                    "Open pane"
                                },
                            )
                            .on_click(move |_, cx| {
                                v_open.update(cx, |a, cx| {
                                    a.split_view_open = !a.split_view_open;
                                    cx.notify();
                                });
                            }),
                        )
                        .child(
                            checkbox("sv-right", "Right placement")
                                .checked(app.split_view_placement == SplitViewPlacement::Right)
                                .on_change(move |right, _, cx| {
                                    v_place.update(cx, |a, cx| {
                                        a.split_view_placement = if right {
                                            SplitViewPlacement::Right
                                        } else {
                                            SplitViewPlacement::Left
                                        };
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    radio_buttons(
                        "sv-mode",
                        ["Inline", "Overlay", "CompactInline", "CompactOverlay"],
                    )
                    .horizontal(true)
                    .selected(mode_idx)
                    .on_select(move |i, _, cx| {
                        v_mode.update(cx, |a, cx| {
                            a.split_view_mode = match i {
                                1 => SplitViewDisplayMode::Overlay,
                                2 => SplitViewDisplayMode::CompactInline,
                                3 => SplitViewDisplayMode::CompactOverlay,
                                _ => SplitViewDisplayMode::Inline,
                            };
                            cx.notify();
                        });
                    }),
                )
                .child(
                    split_view("sv-demo")
                        .pane_open(app.split_view_open)
                        .display_mode(app.split_view_mode)
                        .placement(app.split_view_placement)
                        .height(180.0)
                        .pane(pane)
                        .content(content),
                ),
            None,
        ))
        .into_any_element()
}

pub fn render_pager(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let mode_idx = match app.pager_mode {
        PagerDisplayMode::Auto | PagerDisplayMode::ButtonPanel => 0,
        PagerDisplayMode::ComboBox => 1,
        PagerDisplayMode::NumberBox => 2,
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "PagerControl",
            "Pagination bar with first/previous/next/last navigation and display modes.",
        ))
        .child(example_section(
            "Interactive 12-page PagerControl.",
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    radio_buttons("pg-mode", ["ButtonPanel", "ComboBox", "NumberBox"])
                        .horizontal(true)
                        .selected(mode_idx)
                        .on_select(move |i, _, cx| {
                            v2.update(cx, |a, cx| {
                                a.pager_mode = match i {
                                    1 => PagerDisplayMode::ComboBox,
                                    2 => PagerDisplayMode::NumberBox,
                                    _ => PagerDisplayMode::ButtonPanel,
                                };
                                cx.notify();
                            });
                        }),
                )
                .child(
                    pager_control("pg-main", 12, app.pager_page)
                        .display_mode(app.pager_mode)
                        .on_select(move |p, _, cx| {
                            v1.update(cx, |a, cx| {
                                a.pager_page = p;
                                cx.notify();
                            });
                        }),
                ),
            Some(format!("Page {} of 12", app.pager_page + 1)),
        ))
        .into_any_element()
}

pub fn render_scroll_bar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ScrollBar",
            "Fluent Design horizontal and vertical scrollbar indicators.",
        ))
        .child(example_section(
            "Horizontal and vertical ScrollBar controls.",
            div()
                .flex()
                .items_center()
                .gap(px(28.0))
                .child(
                    scroll_bar("sb-h")
                        .horizontal(true)
                        .length(280.0)
                        .value(app.scroll_h)
                        .on_change(move |val, _, cx| {
                            v1.update(cx, |a, cx| {
                                a.scroll_h = val;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    scroll_bar("sb-v")
                        .horizontal(false)
                        .length(160.0)
                        .value(app.scroll_v)
                        .on_change(move |val, _, cx| {
                            v2.update(cx, |a, cx| {
                                a.scroll_v = val;
                                cx.notify();
                            });
                        }),
                ),
            Some(format!(
                "H: {:.0}% | V: {:.0}%",
                app.scroll_h * 100.0,
                app.scroll_v * 100.0
            )),
        ))
        .child({
            let colors = cx.fluent_theme().colors.clone();
            let mut rows = div().w_full().flex().flex_col().gap(px(6.0));
            for i in 1..=24 {
                rows = rows.child(
                    div()
                        .w_full()
                        .h(px(34.0))
                        .px(px(12.0))
                        .rounded(px(4.0))
                        .bg(colors.ctrl_fill_default)
                        .border_1()
                        .border_color(colors.ctrl_stroke_default)
                        .flex()
                        .items_center()
                        .text_size(px(13.0))
                        .text_color(colors.text_primary)
                        .child(format!(
                            "Smooth ScrollViewer item #{i:02} — 160ms cubic ease-out + retargeting"
                        )),
                );
            }
            example_section(
                "ScrollViewer with 160ms cubic ease-out wheel smoothing. The overlay bar appears slim, then opens to the standard bar on hover.",
                div()
                    .w(px(460.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(colors.card_stroke_default)
                    .bg(colors.layer_default)
                    .overflow_hidden()
                    .child(
                        scroll_viewer("sb-demo-viewer")
                            .h(220.0)
                            .p(10.0)
                            .child(rows),
                    ),
                Some("First show: slim | Hover: standard | Wheel: 160ms OutCubic | Hold: 0.6s | Fade: 0.4s".into()),
            )
        })
        .into_any_element()
}
