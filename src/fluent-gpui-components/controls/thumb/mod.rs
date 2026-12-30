//! The Thumb primitive tracks displacement in window coordinates, including
//! when its owner moves the thumb during a gesture.
use super::callbacks::UiEvent;
use crate::{ActiveFluentTheme, Easing, FluentAnimator, anim_key};
use gpui::{
    App, Div, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Point, RenderOnce, StatefulInteractiveElement, StyleRefinement, Styled, Window, anchored,
    deferred, div, point, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbDragCompleted {
    pub change: Point<Pixels>,
    pub canceled: bool,
}
#[derive(Clone, Copy)]
struct Drag {
    origin: Point<Pixels>,
    last: Point<Pixels>,
}
#[derive(Clone, Default)]
pub struct ThumbHandle {
    drag: Rc<Cell<Option<Drag>>>,
    cancel: Rc<Cell<bool>>,
}
impl ThumbHandle {
    pub fn is_dragging(&self) -> bool {
        self.drag.get().is_some() && !self.cancel.get()
    }
    pub fn cancel_drag(&self, w: &mut Window) {
        if self.drag.get().is_some() {
            self.cancel.set(true);
            w.refresh()
        }
    }
    fn finish(&self, canceled: bool) -> Option<ThumbDragCompleted> {
        let drag = self.drag.take()?;
        let canceled = self.cancel.replace(false) || canceled;
        Some(ThumbDragCompleted {
            change: drag.last - drag.origin,
            canceled,
        })
    }
    fn advance(&self, position: Point<Pixels>) -> Option<Point<Pixels>> {
        let mut state = self.drag.get()?;
        if self.cancel.get() || state.last == position {
            return None;
        }
        let delta = position - state.last;
        state.last = position;
        self.drag.set(Some(state));
        Some(delta)
    }
}

#[derive(IntoElement)]
pub struct Thumb {
    id: ElementId,
    root: Div,
    handle: Option<ThumbHandle>,
    enabled: bool,
    background: Option<Hsla>,
    started: Option<UiEvent<Point<Pixels>>>,
    delta: Option<UiEvent<Point<Pixels>>>,
    completed: Option<UiEvent<ThumbDragCompleted>>,
}
pub fn thumb(id: impl Into<ElementId>) -> Thumb {
    Thumb {
        id: id.into(),
        root: div(),
        handle: None,
        enabled: true,
        background: None,
        started: None,
        delta: None,
        completed: None,
    }
}
impl Thumb {
    pub fn handle(mut self, v: ThumbHandle) -> Self {
        self.handle = Some(v);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn background(mut self, v: impl Into<Hsla>) -> Self {
        self.background = Some(v.into());
        self
    }
    pub fn on_drag_started(
        mut self,
        f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.started = Some(Rc::new(f));
        self
    }
    pub fn on_drag_delta(
        mut self,
        f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.delta = Some(Rc::new(f));
        self
    }
    pub fn on_drag_completed(
        mut self,
        f: impl Fn(ThumbDragCompleted, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.completed = Some(Rc::new(f));
        self
    }
}
impl Styled for Thumb {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for Thumb {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("thumb", key), cx, |_, _| ThumbHandle::default())
                .read(cx)
                .clone()
        });
        let bounds = w.use_keyed_state(("thumb-origin", key), cx, |_, _| {
            Cell::new(point(px(0.), px(0.)))
        });
        let capture = bounds.clone();
        if (!self.enabled || !w.is_window_active() || handle.cancel.get())
            && let Some(result) = handle.finish(true)
            && let Some(f) = self.completed.clone()
        {
            w.defer(cx, move |w, cx| f(result, w, cx));
        }
        let dragging = handle.is_dragging();
        let hovered = super::interaction::control_hover_press(key, cx).0;
        let c = &cx.fluent_theme().colors;
        let target = if dragging {
            c.ctrl_strong_fill_default
        } else if hovered {
            c.ctrl_strong_fill_disabled
        } else {
            self.background.unwrap_or(c.ctrl_strong_fill_default)
        };
        let color = FluentAnimator::step_color(key, target, 0.083, Easing::Linear, w, cx);
        let edge = px(w.scale_factor().round() / w.scale_factor());
        let mut root = self
            .root
            .id(self.id)
            .child(div().absolute().inset(edge).bg(color))
            .child(
                gpui::canvas(
                    move |b, _, cx| capture.read(cx).set(b.origin),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        if !self.enabled {
            return root.opacity(0.4);
        }
        let down = handle.clone();
        let finish = move |canceled: bool, w: &mut Window, cx: &mut App| {
            if let Some(event) = handle.finish(canceled) {
                if let Some(f) = &self.completed {
                    f(event, w, cx)
                }
                w.refresh()
            }
        };
        let release = finish.clone();
        let out = finish.clone();
        let moved = down.clone();
        root = root
            .on_hover(move |hover, w, cx| FluentAnimator::set_hovered(key, *hover, w, cx))
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                down.drag.set(Some(Drag {
                    origin: ev.position,
                    last: ev.position,
                }));
                let relative = ev.position - bounds.read(cx).get();
                if let Some(f) = &self.started {
                    f(relative, w, cx)
                }
                w.refresh();
                cx.stop_propagation();
            })
            .on_mouse_up(MouseButton::Left, move |_, w, cx| release(false, w, cx))
            .on_mouse_up_out(MouseButton::Left, move |_, w, cx| out(false, w, cx));
        if dragging {
            let viewport = w.viewport_size();
            let overlay = div()
                .w(viewport.width)
                .h(viewport.height)
                .occlude()
                .on_mouse_move(move |ev, w, cx| {
                    if !ev.dragging() {
                        finish(true, w, cx);
                        return;
                    }
                    if let Some(delta) = moved.advance(ev.position)
                        && let Some(f) = &self.delta
                    {
                        f(delta, w, cx)
                    }
                    cx.stop_propagation();
                });
            root = root.child(deferred(
                anchored().position(point(px(0.), px(0.))).child(overlay),
            ))
        }
        root
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deltas_are_incremental_and_completion_is_once() {
        let h = ThumbHandle::default();
        let origin = point(px(10.), px(20.));
        h.drag.set(Some(Drag {
            origin,
            last: origin,
        }));
        assert_eq!(
            h.advance(point(px(22.), px(15.))),
            Some(point(px(12.), px(-5.)))
        );
        assert_eq!(
            h.advance(point(px(20.), px(20.))),
            Some(point(px(-2.), px(5.)))
        );
        assert_eq!(
            h.finish(true),
            Some(ThumbDragCompleted {
                change: point(px(10.), px(0.)),
                canceled: true
            })
        );
        assert_eq!(h.finish(false), None);
    }
}
