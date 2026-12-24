//! Correlated scroll and zoom requests. Reuse ScrollViewer's layout, snap
//! points, rails, input routing, anchors, zoom content and visual scrollbars.
use super::{Request, ScrollViewState, ScrollViewer, ScrollViewerHandle, SnapPointsType};
use crate::{FluentAnimator, controls::callbacks::UiEvent};
use gpui::{
    App, ElementId, IntoElement, ParentElement, Pixels, Point, RenderOnce, Styled, Window, div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollingInteractionState {
    #[default]
    Idle,
    Interaction,
    Animation,
    Inertia,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollResult {
    Completed,
    Interrupted,
    Cancelled,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollOperation {
    Scroll,
    Zoom,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollCompletion {
    pub id: u64,
    pub operation: ScrollOperation,
    pub result: ScrollResult,
    pub view: ScrollViewState,
}
#[derive(Clone, Copy)]
enum Goal {
    Position(f32, f32),
    Zoom(f32, Option<Point<Pixels>>),
}
#[derive(Clone, Copy)]
struct Movement {
    id: u64,
    input_revision: u64,
    from: ScrollViewState,
    start: Option<f64>,
    goal: Goal,
    inertia: bool,
}
impl Movement {
    fn kind(self) -> ScrollOperation {
        match self.goal {
            Goal::Position(..) => ScrollOperation::Scroll,
            Goal::Zoom(..) => ScrollOperation::Zoom,
        }
    }
    fn finish(self, result: ScrollResult, view: ScrollViewState) -> ScrollCompletion {
        ScrollCompletion {
            id: self.id,
            result,
            operation: self.kind(),
            view,
        }
    }
    fn position(&mut self, now: f64, animate: bool) -> f32 {
        if !animate {
            return 1.;
        }
        let elapsed = (now - *self.start.get_or_insert(now)).max(0.);
        if self.inertia {
            // Integrate exponentially decaying velocity. Snap to the final
            // position when less than 0.25% of the displacement remains.
            if elapsed >= 0.6 {
                1.
            } else {
                1. - (-10. * elapsed).exp() as f32
            }
        } else {
            let t = (elapsed / 0.25).clamp(0., 1.) as f32;
            1. - (1. - t).powi(3)
        }
    }
    fn sample(self, t: f32, viewer: &ScrollViewer) -> Request {
        let lerp = |a: f32, b: f32| if t == 1. { b } else { a + (b - a) * t };
        match self.goal {
            Goal::Position(x, y) => Request {
                x: Some(lerp(self.from.horizontal_offset, x)),
                y: Some(lerp(self.from.vertical_offset, y)),
                zoom: None,
            },
            Goal::Zoom(z, center) => {
                let old = if self.from.zoom_factor > 0. {
                    self.from.zoom_factor
                } else {
                    1.
                };
                let (lo, hi) = viewer.zoom_range;
                let final_zoom = viewer.zoom_snap.fit(z, 0., hi).clamp(lo, hi);
                let zoom = lerp(old, final_zoom);
                let (x, y) = center.map_or(
                    (
                        self.from.viewport_width * 0.5,
                        self.from.viewport_height * 0.5,
                    ),
                    |p| (p.x.into(), p.y.into()),
                );
                let adjust = |offset: f32, pivot: f32| (offset + pivot) * (zoom / old) - pivot;
                Request {
                    x: Some(adjust(self.from.horizontal_offset, x)),
                    y: Some(adjust(self.from.vertical_offset, y)),
                    zoom: Some(zoom),
                }
            }
        }
    }
}

#[derive(Default)]
struct OperationState {
    next: u64,
    movement: Option<Movement>,
    finished: Vec<ScrollCompletion>,
}
/// One presenter controls one ScrollView. Operation IDs increase per presenter.
/// Relative requests accumulate from the latest requested destination even
/// when multiple inputs arrive before the next layout.
#[derive(Clone, Default)]
pub struct ScrollPresenter {
    controller: ScrollViewerHandle,
    requests: Rc<RefCell<OperationState>>,
    state: Rc<Cell<ScrollingInteractionState>>,
}
impl ScrollPresenter {
    pub fn view(&self) -> ScrollViewState {
        let mut view = self.controller.view();
        view.is_intermediate |= matches!(
            self.state(),
            ScrollingInteractionState::Inertia | ScrollingInteractionState::Animation
        );
        view
    }
    pub fn state(&self) -> ScrollingInteractionState {
        self.state.get()
    }
    pub fn scroll_controller(&self) -> ScrollViewerHandle {
        self.controller.clone()
    }
    pub fn current_anchor(&self) -> Option<gpui::SharedString> {
        self.controller.current_anchor()
    }
    fn start(&self, goal: Goal, inertia: bool, w: &mut Window) -> Option<u64> {
        let valid = match goal {
            Goal::Position(x, y) => x.is_finite() && y.is_finite(),
            Goal::Zoom(z, c) => {
                z.is_finite()
                    && z > 0.
                    && c.is_none_or(|p| f32::from(p.x).is_finite() && f32::from(p.y).is_finite())
            }
        };
        if !valid {
            return None;
        }
        let mut data = self.requests.borrow_mut();
        let from = self.controller.view();
        if let Some(moving) = data.movement.take() {
            data.finished
                .push(moving.finish(ScrollResult::Interrupted, from));
        }
        data.next = data.next.wrapping_add(1).max(1);
        let id = data.next;
        data.movement = Some(Movement {
            id,
            from,
            input_revision: self.controller.input_revision.get(),
            goal,
            inertia,
            start: None,
        });
        self.state.set(if inertia {
            ScrollingInteractionState::Inertia
        } else {
            ScrollingInteractionState::Animation
        });
        w.refresh();
        Some(id)
    }
    pub fn cancel(&self, id: u64, w: &mut Window) -> bool {
        let mut data = self.requests.borrow_mut();
        if data.movement.is_none_or(|m| m.id != id) {
            return false;
        }
        let m = data.movement.take().unwrap();
        data.finished
            .push(m.finish(ScrollResult::Cancelled, self.controller.view()));
        self.state.set(ScrollingInteractionState::Idle);
        w.refresh();
        true
    }
    pub fn scroll_to(&self, x: f32, y: f32, w: &mut Window) -> Option<u64> {
        self.start(Goal::Position(x, y), false, w)
    }
    fn offset(&self) -> (f32, f32) {
        match self.requests.borrow().movement.map(|m| m.goal) {
            Some(Goal::Position(x, y)) => (x, y),
            _ => {
                let v = self.view();
                (v.horizontal_offset, v.vertical_offset)
            }
        }
    }
    pub fn scroll_by(&self, dx: f32, dy: f32, w: &mut Window) -> Option<u64> {
        let (x, y) = self.offset();
        self.scroll_to(x + dx, y + dy, w)
    }
    pub fn zoom_to(&self, zoom: f32, center: Option<Point<Pixels>>, w: &mut Window) -> Option<u64> {
        self.start(Goal::Zoom(zoom, center), false, w)
    }
    fn last_zoom(&self) -> f32 {
        match self.requests.borrow().movement.map(|m| m.goal) {
            Some(Goal::Zoom(z, _)) => z,
            _ => {
                let z = self.view().zoom_factor;
                if z > 0. { z } else { 1. }
            }
        }
    }
    pub fn zoom_by(
        &self,
        delta: f32,
        center: Option<Point<Pixels>>,
        w: &mut Window,
    ) -> Option<u64> {
        self.zoom_to(self.last_zoom() + delta, center, w)
    }
    /// Velocity is expressed in logical pixels per second.
    pub fn add_scroll_velocity(&self, dx: f32, dy: f32, w: &mut Window) -> Option<u64> {
        let (x, y) = self.offset();
        self.start(Goal::Position(x + dx / 10., y + dy / 10.), true, w)
    }
    /// Velocity is expressed in zoom factor units per second.
    pub fn add_zoom_velocity(
        &self,
        delta: f32,
        center: Option<Point<Pixels>>,
        w: &mut Window,
    ) -> Option<u64> {
        let target = self.last_zoom() + delta / 10.;
        if !target.is_finite() {
            return None;
        }
        self.start(Goal::Zoom(target.max(0.001), center), true, w)
    }
}

#[derive(Default)]
struct Events {
    scroll: Option<UiEvent<ScrollCompletion>>,
    zoom: Option<UiEvent<ScrollCompletion>>,
    view: Option<UiEvent<ScrollViewState>>,
    extent: Option<UiEvent<gpui::Size<Pixels>>>,
    state: Option<UiEvent<ScrollingInteractionState>>,
}
#[derive(IntoElement)]
pub struct ScrollView {
    viewer: ScrollViewer,
    presenter: Option<ScrollPresenter>,
    events: Events,
    animate: bool,
}
pub fn scroll_view(id: impl Into<ElementId>) -> ScrollView {
    ScrollView {
        viewer: ScrollViewer::new(id),
        presenter: None,
        events: Events::default(),
        animate: true,
    }
}
impl ScrollView {
    pub fn presenter(mut self, handle: ScrollPresenter) -> Self {
        self.presenter = Some(handle);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.viewer = self.viewer.h(h);
        self
    }
    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.viewer = self.viewer.child(el);
        self
    }
    pub fn animations_enabled(mut self, value: bool) -> Self {
        self.animate = value;
        self
    }
    /// Configure the underlying viewport. The presenter supplies its handle.
    pub fn configure(mut self, f: impl FnOnce(ScrollViewer) -> ScrollViewer) -> Self {
        self.viewer = f(self.viewer);
        self
    }
    pub fn on_scroll_completed(
        mut self,
        f: impl Fn(ScrollCompletion, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.scroll = Some(Rc::new(f));
        self
    }
    pub fn on_zoom_completed(
        mut self,
        f: impl Fn(ScrollCompletion, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.zoom = Some(Rc::new(f));
        self
    }
    pub fn on_state_changed(
        mut self,
        f: impl Fn(ScrollingInteractionState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.state = Some(Rc::new(f));
        self
    }
    pub fn on_extent_changed(
        mut self,
        f: impl Fn(gpui::Size<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.extent = Some(Rc::new(f));
        self
    }
    pub fn on_view_changed(
        mut self,
        f: impl Fn(ScrollViewState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.view = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for ScrollView {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut v = self.viewer;
        let key = crate::anim_key(&v.id);
        let presenter = self.presenter.unwrap_or_else(|| {
            w.use_keyed_state(("presenter", key), cx, |_, _| ScrollPresenter::default())
                .read(cx)
                .clone()
        });
        let engine = FluentAnimator::global(cx);
        {
            let mut requests = presenter.requests.borrow_mut();
            let bar_active = engine
                .scrolls
                .get(&key)
                .is_some_and(|s| s.dragging || s.inc_pressed || s.dec_pressed);
            if let Some(motion) = requests.movement
                && (bar_active
                    || motion.input_revision != presenter.controller.input_revision.get())
            {
                requests.movement = None;
                requests
                    .finished
                    .push(motion.finish(ScrollResult::Interrupted, presenter.controller.view()));
            }
        }
        let moving = presenter.requests.borrow_mut().movement.as_mut().map(|m| {
            let t = m.position(engine.now(), self.animate && engine.animations_enabled());
            v.zoom_inertia = false;
            v.control = None;
            let req = m.sample(t, &v);
            if t < 1. {
                v.snap[0].kind = SnapPointsType::None;
                v.snap[1].kind = SnapPointsType::None;
                v.zoom_snap.kind = SnapPointsType::None;
            }
            presenter.controller.pivot.set(None);
            presenter.controller.request.set(Some(req));
            (m.id, t < 1.)
        });
        let holder = w.use_keyed_state(("presenter-view", key), cx, |_, _| {
            Cell::new((ScrollViewState::default(), ScrollingInteractionState::Idle))
        });
        let height = v.height;
        let inner = v.handle(presenter.controller.clone());
        let events = self.events;
        let mut root = div().w_full().min_h_0();
        if let Some(h) = height {
            root = root.h(px(h))
        } else {
            root = root.h_full()
        }
        root.child(inner).on_children_prepainted(move |_, w, cx| {
            let mut current = presenter.controller.view();
            if current.viewport_width <= 0. || current.viewport_height <= 0. {
                return;
            }
            let mut ops = presenter.requests.borrow_mut();
            if let (Some((id, active)), Some(motion)) = (moving, ops.movement)
                && motion.id == id
            {
                if active {
                    current.is_intermediate = true;
                    w.request_animation_frame();
                } else if !current.is_intermediate {
                    ops.movement.take();
                    ops.finished
                        .push(motion.finish(ScrollResult::Completed, current));
                }
            }
            let status = if ops.movement.is_some() {
                presenter.state()
            } else if current.is_intermediate {
                ScrollingInteractionState::Interaction
            } else {
                ScrollingInteractionState::Idle
            };
            presenter.state.set(status);
            let (old, last) = holder.read(cx).replace((current, status));
            let finished = std::mem::take(&mut ops.finished);
            drop(ops);
            if status != last
                && let Some(f) = events.state.clone()
            {
                w.defer(cx, move |w, cx| f(status, w, cx));
            }
            if (old.extent_width, old.extent_height)
                != (current.extent_width, current.extent_height)
                && let Some(f) = events.extent.clone()
            {
                w.defer(cx, move |w, cx| {
                    f(
                        gpui::size(px(current.extent_width), px(current.extent_height)),
                        w,
                        cx,
                    )
                });
            }
            if current != old
                && let Some(f) = events.view.clone()
            {
                w.defer(cx, move |w, cx| f(current, w, cx));
            }
            for event in finished {
                let cb = match event.operation {
                    ScrollOperation::Zoom => &events.zoom,
                    ScrollOperation::Scroll => &events.scroll,
                };
                if let Some(f) = cb.clone() {
                    w.defer(cx, move |w, cx| f(event, w, cx));
                }
            }
        })
    }
}
