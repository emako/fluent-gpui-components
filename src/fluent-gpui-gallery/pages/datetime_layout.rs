use fluent_gpui_components::{
    ActiveFluentTheme, ExpandDirection, PagerDisplayMode, SplitViewDisplayMode, SplitViewPlacement,
    button, calendar_view, checkbox, date_picker, expander, fluent_text, looping_selector,
    pager_control, radio_buttons, scroll_bar, scroll_viewer, split_view, time_picker,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::pages::home_settings::{example_section, page_header};
use crate::state::GalleryApp;

pub fn render_calendar(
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
            "CalendarView",
            "Pure-Rust Gregorian month calendar with today ring and accent selection.",
        ))
        .child(example_section(
            "Select a date or switch months.",
            calendar_view("cal-main", app.calendar_date).on_select(move |date, _, cx| {
                v.update(cx, |a, cx| {
                    a.calendar_date = date;
                    cx.notify();
                });
            }),
            Some(app.calendar_date.format_long()),
        ))
        .into_any_element()
}

pub fn render_date_picker(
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
            "DatePicker",
            "Segmented WinUI 3 DatePicker with LoopingSelector wheels.",
        ))
        .child(example_section(
            "Click the date bar to expand the wheel flyout.",
            date_picker("dp-main", app.date_picker_date)
                .header("Release date")
                .open(app.date_picker_open)
                .on_toggle(move |open, _, cx| {
                    v1.update(cx, |a, cx| {
                        a.date_picker_open = open;
                        cx.notify();
                    });
                })
                .on_change(move |d, _, cx| {
                    v2.update(cx, |a, cx| {
                        a.date_picker_date = d;
                        cx.notify();
                    });
                }),
            Some(app.date_picker_date.format_long()),
        ))
        .into_any_element()
}

pub fn render_time_picker(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let v3 = cx.entity().clone();
    let formatted = if app.time_picker_24h {
        app.time_picker_time.format_24h()
    } else {
        app.time_picker_time.format_12h()
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TimePicker",
            "Segmented WinUI 3 TimePicker supporting 12-hour and 24-hour clocks.",
        ))
        .child(example_section(
            "Pick a time and toggle 24-hour formatting.",
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    checkbox("tp-24h", "Use 24-hour clock")
                        .checked(app.time_picker_24h)
                        .on_change(move |b, _, cx| {
                            v3.update(cx, |a, cx| {
                                a.time_picker_24h = b;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    time_picker("tp-main", app.time_picker_time)
                        .header("Alarm time")
                        .use_24h(app.time_picker_24h)
                        .open(app.time_picker_open)
                        .on_toggle(move |open, _, cx| {
                            v1.update(cx, |a, cx| {
                                a.time_picker_open = open;
                                cx.notify();
                            });
                        })
                        .on_change(move |t, _, cx| {
                            v2.update(cx, |a, cx| {
                                a.time_picker_time = t;
                                cx.notify();
                            });
                        }),
                ),
            Some(formatted),
        ))
        .into_any_element()
}

pub fn render_looping(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let cities = [
        "Seattle", "Tokyo", "Shanghai", "London", "Berlin", "Sydney", "Toronto",
    ];
    let v = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "LoopingSelector",
            "Wrap-around drum selector that powers DatePicker and TimePicker flyouts.",
        ))
        .child(example_section(
            "Click items above or below center to loop.",
            looping_selector("lp-city", cities, app.looping_idx)
                .width(160.0)
                .on_select(move |idx, _, cx| {
                    v.update(cx, |a, cx| {
                        a.looping_idx = idx;
                        cx.notify();
                    });
                }),
            Some(format!(
                "Selected: {}",
                cities[app.looping_idx % cities.len()]
            )),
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
