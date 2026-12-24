use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
use std::{cell::RefCell, rc::Rc};

#[test]
fn calendar_applies_blackouts_density_selection_and_display_independently() {
    let day = |d| CalendarDate::new(2024, 2, d);
    let cal = calendar_view("test")
        .selection_mode(CalendarSelectionMode::Multiple)
        .selected_dates([day(28), day(27), day(28), day(29)])
        .min_date(day(27))
        .max_date(day(29))
        .display_date(day(27))
        .number_of_weeks_in_view(4)
        .on_day_item_changing(|date, item| {
            if date.day == 27 {
                item.is_blackout = true;
            }
            if date.day == 29 {
                item.set_density_colors([gpui::black(), gpui::white()]);
            }
        });
    assert_eq!(cal.effective_selected_dates(), vec![day(28), day(29)]);
    assert_eq!(cal.day_item(day(29)).density_colors.len(), 2);
    assert!(!cal.is_date_enabled(day(27)));
    assert!(!cal.is_date_enabled(day(26)));
    assert!(cal.is_date_enabled(day(29)));
}

#[test]
fn calendar_click_excludes_blackout_and_sends_one_deselection_delta() {
    struct Root(Rc<RefCell<Vec<SelectionChanged<CalendarDate>>>>);
    let first = CalendarDate::new(2024, 1, 7);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.0.clone();
            let first = CalendarDate::new(2024, 1, 7);
            calendar_view("cal")
                .min_date(first)
                .max_date(CalendarDate::new(2024, 1, 13))
                .date(Some(first))
                .blackout_dates([CalendarDate::new(2024, 1, 8)])
                .on_selected_dates_changed(move |ev, _, _| events.borrow_mut().push(ev))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let events = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(events.clone()));
    cx.simulate_click(point(px(65.), px(110.)), Modifiers::default());
    assert!(events.borrow().is_empty());
    cx.simulate_click(point(px(22.), px(110.)), Modifiers::default());
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(events.borrow()[0].removed, vec![first]);
}

#[test]
fn date_columns_can_be_reordered_localized_and_hidden() {
    let leap = CalendarDate::new(2024, 2, 29);
    let picker = date_picker("leap")
        .date_order(DateOrder::YearMonthDay)
        .month_format(|m| format!("{m}月"))
        .day_format(|d| format!("{d}日"))
        .year_format(|y| format!("{y}年"));
    assert_eq!(picker.display_fields(Some(leap)), ["2024年", "2月", "29日"]);
    let short = picker.year_visible(false);
    assert_eq!(short.display_fields(Some(leap)), ["2月", "29日"]);
    assert_eq!(
        short.placeholders("月", "日", "年").display_fields(None),
        ["月", "日"]
    );
    assert_eq!(
        time_picker("time")
            .period_labels("上午", "下午")
            .use_24h(false)
            .display_fields(Some(ClockTime::new(12, 5))),
        ["12", "05", "下午"]
    );
}

#[test]
fn calendar_identifiers_roundtrip_dates_era_boundaries_and_hebrew_leap_months() {
    use fluent_gpui_components::{CalendarDate as D, CalendarIdentifier::*};
    for calendar in [
        Gregorian, Hebrew, Hijri, Japanese, Julian, Korean, Persian, Taiwan, Thai, UmAlQura,
    ] {
        for date in [
            D::new(1912, 1, 1),
            D::new(2000, 2, 29),
            D::new(2019, 4, 30),
            D::new(2019, 5, 1),
            D::new(2024, 2, 29),
            D::new(2026, 12, 22),
        ] {
            let f = calendar.fields(date);
            assert_eq!(
                calendar.to_gregorian(f.year, f.month, f.day),
                Some(date),
                "{calendar:?} {f:?}"
            );
            assert!(calendar.days_in_month(f.year, f.month) >= f.day);
        }
    }
    let d = D::new(2024, 2, 29);
    assert_eq!(Thai.fields(d).year, 2567);
    assert_eq!(Taiwan.fields(d).year, 113);
    assert_eq!(Korean.fields(d).year, 4357);
    assert_eq!(Julian.fields(d).day, 16);
    assert_eq!(Japanese.fields(D::new(2019, 5, 1)).era_year, 1);
    assert_eq!(Hebrew.months_in_year(5784), 13);
    assert_eq!(Hebrew.months_in_year(5785), 12);
    assert!(Hebrew.to_gregorian(5785, 13, 1).is_none());
    let last = Hebrew.to_gregorian(5784, 13, 1).unwrap();
    assert_eq!(Hebrew.fields(Hebrew.shift_months(last, 1)).month, 1);
}

#[test]
fn year_wheel_commits_gregorian_values_and_handles_local_leap_months() {
    use CalendarIdentifier::*;
    struct Root(
        CalendarIdentifier,
        CalendarDate,
        Rc<RefCell<Vec<CalendarDate>>>,
    );
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let committed = self.2.clone();
            date_picker("dates")
                .date(Some(self.1))
                .date_order(DateOrder::YearMonthDay)
                .calendar_identifier(self.0)
                .orientation(DatePickerOrientation::Vertical)
                .min_year(2022)
                .max_year(2028)
                .light_dismiss_overlay(true)
                .on_change(move |date, _, _| committed.borrow_mut().push(date))
        }
    }
    let leap = CalendarDate::new(2024, 2, 29);
    assert_eq!(
        date_picker("thai")
            .calendar_identifier(Thai)
            .display_fields(Some(leap)),
        ["February", "29", "2567"]
    );
    let last = Hebrew.to_gregorian(5784, 13, 10).unwrap();
    for (calendar, start, expected) in [
        (Thai, leap, CalendarDate::new(2025, 2, 28)),
        (Hebrew, last, Hebrew.to_gregorian(5785, 12, 10).unwrap()),
    ] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
        });
        let stored = Rc::new(RefCell::new(vec![]));
        let (_, cx) = app.add_window_view(|_, _| Root(calendar, start, stored.clone()));
        cx.simulate_click(point(px(30.), px(18.)), Modifiers::default());
        cx.simulate_keystrokes("down escape");
        assert!(stored.borrow().is_empty());
        cx.simulate_keystrokes("enter down enter");
        assert_eq!(stored.borrow().as_slice(), &[expected], "{calendar:?}");
    }
}

#[test]
fn nullable_pickers_report_model_changes_once_and_partial_date_formats_hide_the_right_fields() {
    use gpui::{ParentElement, div};
    type Changes<T> = Rc<RefCell<Vec<(Option<T>, Option<T>)>>>;
    struct View(
        Rc<std::cell::Cell<bool>>,
        Changes<CalendarDate>,
        Changes<ClockTime>,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let day = self.1.clone();
            let time = self.2.clone();
            div()
                .child(
                    date_picker("nullable")
                        .date(self.0.get().then_some(CalendarDate::new(2024, 2, 29)))
                        .day_visible(false)
                        .on_selected_date_changed(move |a, b, _, _| day.borrow_mut().push((a, b))),
                )
                .child(
                    time_picker("clock")
                        .time(self.0.get().then_some(ClockTime::new(9, 15)))
                        .light_dismiss_overlay(true)
                        .on_selected_time_changed(move |a, b, _, _| time.borrow_mut().push((a, b))),
                )
        }
    }
    let d = CalendarDate::new(2024, 2, 29);
    let t = ClockTime::new(9, 15);
    let year = date_picker("y")
        .day_visible(false)
        .month_visible(false)
        .display_fields(Some(d));
    assert_eq!(year, ["2024"]);
    let mut app = TestAppContext::single();
    app.update(init);
    let present = Rc::new(std::cell::Cell::new(false));
    let dates = Changes::default();
    let times = Changes::default();
    let (_, cx) = app.add_window_view(|_, _| View(present.clone(), dates.clone(), times.clone()));
    for v in [true, true, false, false] {
        present.set(v);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(*dates.borrow(), [(None, Some(d)), (Some(d), None)]);
    assert_eq!(*times.borrow(), [(None, Some(t)), (Some(t), None)]);
}

#[test]
fn decade_display_uses_calendar_identifier_and_exposes_no_higher_view() {
    struct View(TemplateSettingsHandle<CalendarViewTemplateSettings>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            calendar_view("decade")
                .calendar_identifier(CalendarIdentifier::Thai)
                .display_date(CalendarDate::new(2024, 2, 29))
                .year_decade_display_dimensions(4, 3)
                .display_mode(CalendarViewDisplayMode::Decade)
                .style(CalendarViewStyle::default())
                .group_label_visible(false)
                .out_of_scope_enabled(false)
                .today_highlighted(false)
                .template_settings(self.0.clone())
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let h = TemplateSettingsHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone()));
    cx.run_until_parked();
    let layout = h.get().unwrap();
    assert!(!layout.has_more_views);
    assert!(layout.header_text.contains("25"), "{}", layout.header_text);
}

#[test]
fn custom_calendar_inks_reach_the_actual_quads_and_pointer_click_does_not_draw_focus() {
    struct View;
    let today = rgb_bytes(112, 27, 132);
    let selected = rgb_bytes(13, 176, 139);
    let strike = rgb_bytes(193, 28, 38);
    let focus = rgb_bytes(19, 138, 162);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let first = CalendarDate::new(2024, 1, 7);
            let label = CalendarTextStyle {
                font_family: Some("Test".into()),
                font_size: Some(13.),
                font_style: Some(gpui::FontStyle::Italic),
                font_weight: Some(gpui::FontWeight::MEDIUM),
                horizontal_alignment: Some(gpui::TextAlign::Left),
                vertical_alignment: CalendarVerticalAlignment::Top,
                margin: Some(2.),
            };
            let style = CalendarViewStyle {
                day_item: label.clone(),
                month_year_item: label.clone(),
                first_of_month_label: label.clone(),
                first_of_year_decade_label: label,
                group_label_visible: true,
                today_font_weight: Some(gpui::FontWeight::BOLD),
                focus_border_brush: Some(rgb_bytes(19, 138, 162)),
                today_background: Some(rgb_bytes(112, 27, 132)),
                today_selected_inner_border_brush: Some(rgb_bytes(13, 176, 139)),
                blackout_strikethrough_brush: Some(rgb_bytes(193, 28, 38)),
                calendar_item_border_thickness: Some(2.),
                calendar_item_corner_radius: Some(3.),
                ..Default::default()
            };
            calendar_view("custom")
                .min_date(first)
                .max_date(CalendarDate::new(2024, 1, 31))
                .display_date(first)
                .date(Some(first))
                .today(first)
                .style(style)
                .on_day_item_changing(|date, item| {
                    assert_eq!(item.date, date);
                    if date.day == 8 {
                        item.is_blackout = true;
                    }
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
    let quads = cx.update(|w, _| w.painted_quads());
    assert!(quads.iter().any(|q| q.background.as_solid() == Some(today)));
    assert!(
        quads
            .iter()
            .any(|q| q.background.as_solid() == Some(strike))
    );
    assert!(quads.iter().any(|q| q.border_color == selected));
    cx.simulate_click(point(px(22.), px(110.)), Modifiers::default());
    let ring = |w: &Window| w.painted_quads().iter().any(|q| q.border_color == focus);
    assert!(!cx.update(|w, _| ring(w)));
    cx.simulate_keystrokes("right right");
    assert!(cx.update(|w, _| ring(w)));
}

#[test]
fn calendar_date_picker_preserves_null_and_closes_only_after_a_valid_day() {
    use std::cell::Cell;
    type Log = Rc<RefCell<Vec<(Option<CalendarDate>, Option<CalendarDate>)>>>;
    struct Picker(Rc<Cell<Option<CalendarDate>>>, Log, Rc<Cell<bool>>);
    impl Render for Picker {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let d = CalendarDate::new(2024, 1, 7);
            let current = self.0.clone();
            let dates = self.1.clone();
            let open = self.2.clone();
            let close = open.clone();
            calendar_date_picker("booking")
                .date(current.get())
                .min_date(d)
                .max_date(CalendarDate::new(2024, 1, 13))
                .date_format(|d| format!("Day {}", d.day))
                .placeholder("Choose a day")
                .calendar_view(move |v| {
                    v.today(d)
                        .display_date(d)
                        .blackout_dates([CalendarDate::new(2024, 1, 8)])
                })
                .on_opened(move |_, _| open.set(true))
                .on_closed(move |_, _| close.set(false))
                .on_date_changed(move |before, after, w, _| {
                    dates.borrow_mut().push((before, after));
                    current.set(after);
                    w.refresh()
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let dates = Log::default();
    let active = Rc::new(Cell::new(false));
    let selection = Rc::new(Cell::new(None));
    let (_, cx) =
        app.add_window_view(|_, _| Picker(selection.clone(), dates.clone(), active.clone()));
    let click = |x, y| point(px(x), px(y));
    cx.simulate_click(click(35., 16.), Modifiers::default());
    cx.run_until_parked();
    assert!(active.get());
    cx.simulate_click(click(66., 151.), Modifiers::default());
    assert!(dates.borrow().is_empty());
    assert!(active.get());
    cx.simulate_click(click(22., 151.), Modifiers::default());
    cx.run_until_parked();
    let day = CalendarDate::new(2024, 1, 7);
    assert_eq!(selection.get(), Some(day));
    assert!(!active.get());
    cx.simulate_click(click(35., 16.), Modifiers::default());
    cx.simulate_click(click(22., 151.), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(*dates.borrow(), [(None, Some(day)), (Some(day), None)]);
}
