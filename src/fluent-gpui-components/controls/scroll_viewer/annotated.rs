//! A labelled vertical controller for ScrollPresenter.
use super::ScrollPresenter;
use crate::{
    ActiveFluentTheme, PopupPlacement, anim_key, controls::interaction::focus_target, fluent_text,
    font_icon, with_tooltip,
};
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, px, size,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedScrollBarLabel {
    pub content: SharedString,
    pub scroll_offset: f32,
}
impl AnnotatedScrollBarLabel {
    pub fn new(content: impl Into<SharedString>, scroll_offset: f32) -> Self {
        Self {
            content: content.into(),
            scroll_offset,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotatedScrollKind {
    Click,
    Drag,
    IncrementButton,
    DecrementButton,
    Keyboard,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnnotatedScrollRequest {
    pub scroll_offset: f32,
    pub kind: AnnotatedScrollKind,
}
type ScrollGuard = Rc<dyn Fn(AnnotatedScrollRequest, &mut Window, &mut App) -> bool>;
type Label = Rc<dyn Fn(&AnnotatedScrollBarLabel) -> AnyElement>;
type Detail = Rc<dyn Fn(f32) -> SharedString>;
#[derive(IntoElement)]
pub struct AnnotatedScrollBar {
    id: ElementId,
    presenter: ScrollPresenter,
    height: f32,
    width: f32,
    change: f32,
    labels: Vec<AnnotatedScrollBarLabel>,
    template: Option<Label>,
    detail: Option<Detail>,
    request: Option<ScrollGuard>,
}
pub fn annotated_scroll_bar(
    id: impl Into<ElementId>,
    presenter: ScrollPresenter,
) -> AnnotatedScrollBar {
    AnnotatedScrollBar {
        id: id.into(),
        presenter,
        height: 280.,
        width: 104.,
        change: 32.,
        labels: vec![],
        template: None,
        detail: None,
        request: None,
    }
}
impl AnnotatedScrollBar {
    pub fn labels(mut self, items: impl IntoIterator<Item = AnnotatedScrollBarLabel>) -> Self {
        self.labels = items
            .into_iter()
            .filter(|l| l.scroll_offset.is_finite() && l.scroll_offset >= 0.)
            .collect();
        self.labels
            .sort_by(|a, b| a.scroll_offset.total_cmp(&b.scroll_offset));
        self
    }
    pub fn height(mut self, number: f32) -> Self {
        self.height = number.max(64.);
        self
    }
    pub fn width(mut self, number: f32) -> Self {
        self.width = number.max(36.);
        self
    }
    pub fn small_change(mut self, v: f32) -> Self {
        self.change = v.max(0.);
        self
    }
    pub fn label_template<E: IntoElement>(
        mut self,
        f: impl Fn(&AnnotatedScrollBarLabel) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |l| f(l).into_any_element()));
        self
    }
    pub fn detail_label(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.detail = Some(Rc::new(f));
        self
    }
    pub fn on_scrolling(
        mut self,
        f: impl Fn(AnnotatedScrollRequest, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.request = Some(Rc::new(f));
        self
    }
}
#[derive(Default)]
struct Pointer {
    bounds: Cell<Bounds<Pixels>>,
    hover: Cell<Option<f32>>,
    dragging: Cell<bool>,
}
impl RenderOnce for AnnotatedScrollBar {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let state = w
            .use_keyed_state(("annotated", key), cx, |_, _| Rc::new(Pointer::default()))
            .read(cx)
            .clone();
        let view = self.presenter.view();
        let limit = view.scrollable_height();
        let current = view.vertical_offset;
        let colors = &cx.fluent_theme().colors;
        let margin = 24.;
        let span = self.height - margin * 2.;
        let y = |offset: f32| margin + span * (offset / limit.max(1.)).clamp(0., 1.);
        let at = move |pos: f32| ((pos - margin) / span).clamp(0., 1.) * limit;
        let measure = state.clone();
        let presenter = self.presenter.clone();
        let mut rail = div()
            .id(self.id)
            .relative()
            .w(px(self.width))
            .h(px(self.height))
            .flex_shrink_0()
            .role(gpui::Role::ScrollBar)
            .aria_orientation(gpui::Orientation::Vertical)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(limit as f64)
            .aria_numeric_value(current as f64)
            .child(
                canvas(
                    move |b, w, cx| {
                        measure.bounds.set(b);
                        if presenter.view() != view {
                            w.defer(cx, |w, _| w.refresh());
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(px(margin))
                    .w(px(2.))
                    .h(px(span))
                    .bg(colors.ctrl_stroke_default),
            )
            .child(
                div()
                    .absolute()
                    .left(px(4.))
                    .top(px(y(current) - 5.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(colors.accent_default),
            );
        for (name, top) in [("ChevronUp", 0.), ("ChevronDown", self.height - 20.)] {
            rail = rail.child(
                div()
                    .absolute()
                    .top(px(top))
                    .left_0()
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(font_icon(name).size(12.)),
            );
        }
        let mut last = f32::NEG_INFINITY;
        for label in self
            .labels
            .iter()
            .filter(|item| item.scroll_offset <= limit)
        {
            let top = y(label.scroll_offset);
            if top - last < 21. {
                continue;
            }
            last = top;
            let content = self.template.as_ref().map_or_else(
                || {
                    fluent_text(label.content.clone())
                        .size(12.)
                        .into_any_element()
                },
                |f| f(label),
            );
            rail = rail.child(
                div()
                    .absolute()
                    .left(px(20.))
                    .right_0()
                    .top(px(top - 10.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(content),
            );
        }
        if limit <= 0. {
            return rail;
        }
        if let Some(hover) = state.hover.get()
            && let Some(detail) = self.detail
        {
            let pos = state.bounds.get().origin + point(px(0.), px(hover));
            rail = rail.child(
                with_tooltip(("details", key), div().absolute(), detail(at(hover)))
                    .open(true)
                    .placement_rect(Bounds::new(pos, size(px(1.), px(1.))))
                    .placement(PopupPlacement::Left),
            );
        }
        let submit = move |offset: f32, kind: AnnotatedScrollKind, w: &mut Window, cx: &mut App| {
            let view = self.presenter.view();
            let request = AnnotatedScrollRequest {
                scroll_offset: offset.clamp(0., view.scrollable_height()),
                kind,
            };
            if self.request.as_ref().is_none_or(|f| f(request, w, cx)) {
                self.presenter
                    .scroll_to(view.horizontal_offset, request.scroll_offset, w);
            }
        };
        let press = submit.clone();
        let drag = submit.clone();
        let down = state.clone();
        let movement = state.clone();
        let up = state.clone();
        let leave = state.clone();
        let focus = w
            .use_keyed_state(("annotated-fh", key), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        focus_target(rail, key, Some(focus.clone()), w, cx)
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                w.focus(&focus, cx);
                let pos = f32::from(ev.position.y - down.bounds.get().top());
                if pos < 20. {
                    press(
                        current - self.change,
                        AnnotatedScrollKind::DecrementButton,
                        w,
                        cx,
                    )
                } else if pos > self.height - 20. {
                    press(
                        current + self.change,
                        AnnotatedScrollKind::IncrementButton,
                        w,
                        cx,
                    )
                } else {
                    down.dragging.set(true);
                    press(at(pos), AnnotatedScrollKind::Click, w, cx)
                }
                cx.stop_propagation();
            })
            .on_mouse_move(move |ev, w, cx| {
                let pos = f32::from(ev.position.y - movement.bounds.get().top());
                movement.hover.set(Some(pos));
                if ev.dragging() && movement.dragging.get() {
                    drag(at(pos), AnnotatedScrollKind::Drag, w, cx);
                }
                w.refresh();
            })
            .on_hover(move |inside, w, _| {
                if !inside {
                    leave.hover.set(None);
                    w.refresh()
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _, _| up.dragging.set(false))
            .on_mouse_up_out(MouseButton::Left, move |_, _, _| state.dragging.set(false))
            .on_key_down(move |ev, w, cx| {
                let offset = match ev.keystroke.key.as_str() {
                    "home" => 0.,
                    "end" => limit,
                    "down" => current + self.change,
                    "up" => current - self.change,
                    "pageup" => current - view.viewport_height,
                    "pagedown" => current + view.viewport_height,
                    _ => return,
                };
                submit(offset, AnnotatedScrollKind::Keyboard, w, cx);
                cx.stop_propagation();
            })
    }
}
