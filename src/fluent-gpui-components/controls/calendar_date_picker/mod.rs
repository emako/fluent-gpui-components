//! Calendar drop-down, sharing the CalendarView day rules and Flyout lifecycle.
use crate::controls::callbacks::UiEvent;
use crate::{
    CalendarDate, CalendarSelectionMode, CalendarView, FlyoutHandle, PopupPlacement, button,
    calendar_view, flyout,
};
use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, px,
};
use std::rc::Rc;

type Change = Rc<dyn Fn(Option<CalendarDate>, Option<CalendarDate>, &mut Window, &mut App)>;
type Event = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct CalendarDatePicker {
    id: ElementId,
    date: Option<CalendarDate>,
    min: Option<CalendarDate>,
    max: Option<CalendarDate>,
    format: Rc<dyn Fn(CalendarDate) -> String>,
    placeholder: SharedString,
    header: Option<AnyElement>,
    description: Option<AnyElement>,
    enabled: bool,
    width: f32,
    open: Option<bool>,
    calendar: Option<Box<dyn FnOnce(CalendarView) -> CalendarView>>,
    change: Option<Change>,
    opened: Option<Event>,
    closed: Option<Event>,
    toggle: Option<UiEvent<bool>>,
}
pub fn calendar_date_picker(id: impl Into<ElementId>) -> CalendarDatePicker {
    CalendarDatePicker::new(id)
}
impl CalendarDatePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            date: None,
            min: None,
            max: None,
            format: Rc::new(CalendarDate::format_iso),
            placeholder: "Select a date".into(),
            header: None,
            description: None,
            enabled: true,
            width: 240.,
            open: None,
            calendar: None,
            change: None,
            opened: None,
            closed: None,
            toggle: None,
        }
    }
    pub fn date(mut self, date: Option<CalendarDate>) -> Self {
        self.date = date;
        self
    }
    pub fn min_date(mut self, date: CalendarDate) -> Self {
        self.min = Some(date);
        self
    }
    pub fn max_date(mut self, date: CalendarDate) -> Self {
        self.max = Some(date);
        self
    }
    pub fn date_format(mut self, f: impl Fn(CalendarDate) -> String + 'static) -> Self {
        self.format = Rc::new(f);
        self
    }
    pub fn placeholder(mut self, s: impl Into<SharedString>) -> Self {
        self.placeholder = s.into();
        self
    }
    pub fn header(mut self, el: impl IntoElement) -> Self {
        self.header = Some(el.into_any_element());
        self
    }
    pub fn description(mut self, el: impl IntoElement) -> Self {
        self.description = Some(el.into_any_element());
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = w.max(80.);
        self
    }
    pub fn calendar_open(mut self, value: bool) -> Self {
        self.open = Some(value);
        self
    }
    pub fn calendar_view(mut self, f: impl FnOnce(CalendarView) -> CalendarView + 'static) -> Self {
        self.calendar = Some(Box::new(f));
        self
    }
    pub fn on_date_changed(
        mut self,
        f: impl Fn(Option<CalendarDate>, Option<CalendarDate>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.change = Some(Rc::new(f));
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
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.toggle = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for CalendarDatePicker {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = crate::anim_key(&self.id);
        let handle = w
            .use_keyed_state(("date-flyout", key), cx, |_, _| FlyoutHandle::default())
            .read(cx)
            .clone();
        let mut calendar = calendar_view(("date-grid", key));
        if let Some(f) = self.calendar {
            calendar = f(calendar)
        }
        if let Some(d) = self.min {
            calendar = calendar.min_date(d);
        }
        if let Some(d) = self.max {
            calendar = calendar.max_date(d);
        }
        let close = handle.clone();
        let date = self.date;
        let height = calendar.desired_size().1;
        let calendar = calendar
            .selection_mode(CalendarSelectionMode::Single)
            .date(date)
            .selected_dates(date)
            .on_selected_dates_changed(move |event, w, cx| {
                close.hide(w);
                if let Some(cb) = &self.change {
                    cb(date, event.selected.first().copied(), w, cx)
                }
            });
        let mut popup = flyout(("date-popup", key), calendar)
            .size(302., height + 2.)
            .padding(0.)
            .handle(handle)
            .placement(PopupPlacement::BottomEdgeLeft);
        if let Some(open) = self.open {
            popup = popup.open(open);
        }
        if let Some(cb) = self.toggle {
            popup = popup.on_toggle(move |o, w, cx| cb(o, w, cx));
        }
        if let Some(cb) = self.opened {
            popup = popup.on_opened(move |w, cx| cb(w, cx));
        }
        if let Some(cb) = self.closed {
            popup = popup.on_closed(move |w, cx| cb(w, cx));
        }
        let text = date.map_or(self.placeholder, |d| (self.format)(d).into());
        let trigger = button(self.id, "")
            .enabled(self.enabled)
            .width(self.width)
            .content(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(text)
                    .child(crate::font_icon("Calendar").size(16.)),
            )
            .flyout(popup);
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .w(px(self.width))
            .children(self.header)
            .child(trigger)
            .children(self.description.map(|d| div().text_size(px(12.)).child(d)))
    }
}
