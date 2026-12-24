//! Switch between a detailed collection and its grouped overview, retaining an item anchor.
use super::interaction::focus_target;
use crate::{ContentTransition, FluentAnimator, anim_key, icon_button};
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SemanticZoomLocation {
    pub item: Option<SharedString>,
    pub bounds: Option<Bounds<Pixels>>,
}
impl SemanticZoomLocation {
    pub fn new(item: impl Into<SharedString>) -> Self {
        Self {
            item: Some(item.into()),
            bounds: None,
        }
    }
    pub fn bounds(mut self, bounds: Bounds<Pixels>) -> Self {
        self.bounds = Some(bounds);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SemanticZoomViewChanged {
    /// True when the destination is the detailed view.
    pub zoomed_in: bool,
    pub anchor: Option<SharedString>,
    pub source: SemanticZoomLocation,
    pub destination: SemanticZoomLocation,
    /// A second change interrupted the transition to this destination.
    pub interrupted: bool,
}
impl SemanticZoomViewChanged {
    pub fn is_source_zoomed_in_view(&self) -> bool {
        !self.zoomed_in
    }
}

struct State {
    zoomed_in: Cell<bool>,
    allowed: Cell<bool>,
    location: RefCell<SemanticZoomLocation>,
    source: RefCell<SemanticZoomLocation>,
}

/// Shared with the two child views. Pass a stable item key when selecting a group.
/// For different source and destination keys, use [Self::change_view].
#[derive(Clone)]
pub struct SemanticZoomHandle(Rc<State>);
impl Default for SemanticZoomHandle {
    fn default() -> Self {
        Self::new(true)
    }
}
impl SemanticZoomHandle {
    pub fn new(zoomed_in: bool) -> Self {
        Self(Rc::new(State {
            zoomed_in: Cell::new(zoomed_in),
            allowed: Cell::new(true),
            location: RefCell::default(),
            source: RefCell::default(),
        }))
    }
    pub fn is_zoomed_in_view_active(&self) -> bool {
        self.0.zoomed_in.get()
    }
    pub fn can_change_views(&self) -> bool {
        self.0.allowed.get()
    }
    pub fn anchor(&self) -> Option<SharedString> {
        self.0.location.borrow().item.clone()
    }
    pub fn location(&self) -> SemanticZoomLocation {
        self.0.location.borrow().clone()
    }
    pub fn set_location(&self, location: SemanticZoomLocation) {
        self.0.location.replace(location);
    }
    pub fn change_view(
        &self,
        zoomed_in: bool,
        source: SemanticZoomLocation,
        destination: SemanticZoomLocation,
        w: &mut Window,
    ) -> bool {
        if !self.can_change_views() || self.0.zoomed_in.replace(zoomed_in) == zoomed_in {
            return false;
        }
        self.0.source.replace(source);
        self.set_location(destination);
        w.refresh();
        true
    }
    pub fn set_zoomed_in_view_active(&self, zoomed_in: bool, w: &mut Window) -> bool {
        let location = self.location();
        self.change_view(zoomed_in, location.clone(), location, w)
    }
    pub fn toggle_active_view(&self, w: &mut Window) -> bool {
        self.set_zoomed_in_view_active(!self.is_zoomed_in_view_active(), w)
    }
    pub fn show_overview(&self, anchor: Option<SharedString>, w: &mut Window) -> bool {
        self.change_view(
            false,
            self.location(),
            SemanticZoomLocation {
                item: anchor,
                bounds: None,
            },
            w,
        )
    }
    pub fn show_details(&self, anchor: Option<SharedString>, w: &mut Window) -> bool {
        self.change_view(
            true,
            self.location(),
            SemanticZoomLocation {
                item: anchor,
                bounds: None,
            },
            w,
        )
    }
}

type Callback = Rc<dyn Fn(SemanticZoomViewChanged, &mut Window, &mut App)>;
type MakeVisible = Box<dyn Fn(SemanticZoomLocation, &mut Window, &mut App)>;
#[derive(IntoElement)]
pub struct SemanticZoom {
    id: ElementId,
    handle: Option<SemanticZoomHandle>,
    details: AnyElement,
    overview: AnyElement,
    can_change: bool,
    zoom_out_button: bool,
    started: Option<Callback>,
    completed: Option<Callback>,
    make_visible: Option<MakeVisible>,
    transition: ContentTransition,
}

pub fn semantic_zoom(
    id: impl Into<ElementId>,
    details: impl IntoElement,
    overview: impl IntoElement,
) -> SemanticZoom {
    SemanticZoom::new(id, details, overview)
}

impl SemanticZoom {
    pub fn new(
        id: impl Into<ElementId>,
        details: impl IntoElement,
        overview: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            handle: None,
            details: details.into_any_element(),
            overview: overview.into_any_element(),
            can_change: true,
            zoom_out_button: true,
            started: None,
            completed: None,
            make_visible: None,
            transition: ContentTransition {
                offset_y: 0.,
                ..Default::default()
            },
        }
    }
    pub fn handle(mut self, handle: SemanticZoomHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn can_change_views(mut self, allowed: bool) -> Self {
        self.can_change = allowed;
        self
    }
    pub fn zoom_out_button_enabled(mut self, enabled: bool) -> Self {
        self.zoom_out_button = enabled;
        self
    }
    pub fn transition(mut self, transition: ContentTransition) -> Self {
        self.transition = transition;
        self
    }
    pub fn on_view_change_started(
        mut self,
        cb: impl Fn(SemanticZoomViewChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.started = Some(Rc::new(cb));
        self
    }
    pub fn on_view_change_completed(
        mut self,
        cb: impl Fn(SemanticZoomViewChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.completed = Some(Rc::new(cb));
        self
    }
    /// Scroll or focus the destination after it enters the tree.
    pub fn on_make_visible(
        mut self,
        cb: impl Fn(SemanticZoomLocation, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.make_visible = Some(Box::new(cb));
        self
    }
}

struct Mounted {
    previous: Cell<bool>,
    animating: RefCell<Option<(f64, SemanticZoomViewChanged)>>,
    pinch: Cell<f32>,
}

impl RenderOnce for SemanticZoom {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("semantic-handle", key), cx, |_, _| {
                SemanticZoomHandle::default()
            })
            .read(cx)
            .clone()
        });
        handle.0.allowed.set(self.can_change);
        let zoomed_in = handle.is_zoomed_in_view_active();
        let state = w.use_keyed_state(("semantic-mount", key), cx, |_, _| Mounted {
            previous: Cell::new(zoomed_in),
            animating: RefCell::default(),
            pinch: Cell::new(0.),
        });
        let mount = state.read(cx);
        let now = FluentAnimator::global(cx).now();
        let mut completed = None;
        let mut interrupted = None;
        let mut started = None;
        let mut animation = mount.animating.borrow_mut();
        if mount.previous.replace(zoomed_in) != zoomed_in {
            let change = SemanticZoomViewChanged {
                zoomed_in,
                anchor: handle.anchor(),
                source: handle.0.source.borrow().clone(),
                destination: handle.location(),
                interrupted: false,
            };
            if let Some((_, mut old)) = animation.replace((now, change.clone())) {
                old.interrupted = true;
                interrupted = Some(old);
            }
            started = Some(change);
        }
        let mut content = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(if zoomed_in {
                self.details
            } else {
                self.overview
            });
        let mut running = false;
        if let Some((begin, event)) = &*animation {
            let elapsed = Duration::from_secs_f64((now - *begin).max(0.));
            running = FluentAnimator::global(cx).animations_enabled()
                && elapsed < self.transition.duration;
            if running {
                let pose = self.transition.sample(elapsed, false);
                content = content
                    .left(px(pose.x))
                    .top(px(pose.y))
                    .opacity(pose.opacity);
            } else {
                completed = Some(event.clone());
                animation.take();
            }
        }
        drop(animation);
        if running {
            FluentAnimator::schedule_frame(w, cx);
        }
        if started.is_some() || completed.is_some() {
            w.defer(cx, move |w, cx| {
                if let (Some(e), Some(cb)) = (interrupted, &self.completed) {
                    cb(e, w, cx);
                }
                if let Some(e) = started {
                    if let Some(cb) = self.started {
                        cb(e.clone(), w, cx);
                    }
                    if let Some(cb) = self.make_visible {
                        cb(e.destination, w, cx);
                    }
                }
                if let (Some(e), Some(cb)) = (completed, self.completed) {
                    cb(e, w, cx);
                }
            });
        }
        let mut root = div().id(self.id).role(Role::Group).relative().size_full();
        if self.can_change {
            let kb = handle.clone();
            let wheel = handle.clone();
            let pinch = handle.clone();
            root = focus_target(root, anim_key(&("semantic-focus", key).into()), None, w, cx)
                .on_key_down(move |e, w, cx| {
                    let k = &e.keystroke;
                    let yes = match k.key.as_str() {
                        "-" | "subtract" if k.modifiers.control => false,
                        "+" | "=" | "add" if k.modifiers.control => true,
                        "escape" if !kb.is_zoomed_in_view_active() => true,
                        _ => return,
                    };
                    if kb.set_zoomed_in_view_active(yes, w) {
                        cx.stop_propagation()
                    }
                })
                // Handle Ctrl+wheel before a scrolling child consumes the event.
                // A popup above this view must still be able to occlude it.
                .child(
                    gpui::canvas(
                        |bounds, w, _| w.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                        move |_, hit, w, _| {
                            w.on_mouse_event(move |e: &gpui::ScrollEvent, phase, w, cx| {
                                if phase != gpui::DispatchPhase::Capture
                                    || !e.modifiers.control
                                    || e.touch_phase == gpui::TouchPhase::Cancelled
                                    || !hit.is_hovered(w)
                                {
                                    return;
                                }
                                let delta = e.delta.pixel_delta(px(16.));
                                let amount = delta.y + delta.x;
                                if amount != px(0.)
                                    && wheel.set_zoomed_in_view_active(amount > px(0.), w)
                                {
                                    cx.stop_propagation();
                                }
                            })
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .capture_pinch(move |e, w, cx| {
                    let amount = &state.read(cx).pinch;
                    if matches!(
                        e.phase,
                        gpui::TouchPhase::Started | gpui::TouchPhase::Cancelled
                    ) {
                        amount.set(0.);
                    }
                    if e.phase == gpui::TouchPhase::Cancelled {
                        return;
                    }
                    let delta = amount.get() + e.delta;
                    if delta.abs() >= 0.1 {
                        amount.set(0.);
                        pinch.set_zoomed_in_view_active(delta > 0., w);
                    } else {
                        amount.set(delta)
                    }
                    cx.stop_propagation()
                });
        }
        root = root.child(content);
        if self.can_change && self.zoom_out_button && zoomed_in {
            root = root.child(div().absolute().bottom(px(4.)).right(px(4.)).child(
                icon_button(("semantic-zoom-out", key), "ZoomOut").on_click(move |w, _| {
                    handle.set_zoomed_in_view_active(false, w);
                }),
            ));
        }
        root
    }
}
