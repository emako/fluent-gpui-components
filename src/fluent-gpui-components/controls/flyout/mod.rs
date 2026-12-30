//! Anchored, light-dismissable arbitrary content. The optional handle is local
//! to the UI thread and supports explicit positioning without a trigger widget.
mod backdrop;
mod element;
pub use element::*;
mod window;
use crate::{
    ActiveFluentTheme, FluentAnimator, PopupAnimStyle, PopupPlacement, anchor_bounds_tracker,
    anim_key, compute_popup_position, step_popup_open_progress,
};
pub use backdrop::{BackdropState, BackdropTarget, SystemBackdrop, SystemBackdropController};
use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, RenderOnce, StatefulInteractiveElement, Styled, Window, anchored,
    deferred, div, point, px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
pub use window::{Popup, PopupCloseReason, PopupHandle, popup};

type Event = Rc<dyn Fn(&mut Window, &mut App)>;
type Notify = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type Allow = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlyoutShowMode {
    #[default]
    Standard,
    Transient,
    TransientWithDismissOnPointerMoveAway,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlyoutInputDevice {
    #[default]
    Mouse,
    Keyboard,
    Touch,
    Pen,
    Gamepad,
}
/// Logical coordinates and scale of the GPUI window containing a flyout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlyoutRoot {
    pub window: gpui::AnyWindowHandle,
    pub size: gpui::Size<Pixels>,
    pub scale_factor: f32,
}
#[derive(Default, Clone)]
pub struct FlyoutHandle {
    root: crate::TemplateSettingsHandle<FlyoutRoot>,
    input: Rc<Cell<FlyoutInputDevice>>,
    visible: Rc<Cell<bool>>,
    material: Rc<Cell<Option<BackdropState>>>,
    hide_requested: Rc<Cell<bool>>,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
}
impl FlyoutHandle {
    pub fn window_root(&self) -> Option<FlyoutRoot> {
        self.root.get()
    }
    pub fn backdrop_state(&self) -> Option<BackdropState> {
        self.material.get()
    }
    pub fn is_open(&self) -> bool {
        self.visible.get()
    }
    pub fn input_device_prefers_primary_commands(&self) -> bool {
        self.is_open()
            && matches!(
                self.input.get(),
                FlyoutInputDevice::Touch | FlyoutInputDevice::Pen
            )
    }
    pub fn show_at(&self, target: Bounds<Pixels>, w: &mut Window) {
        self.show_at_with_input(target, FlyoutInputDevice::Mouse, w)
    }
    pub fn show_at_with_input(
        &self,
        target: Bounds<Pixels>,
        device: FlyoutInputDevice,
        w: &mut Window,
    ) {
        self.input.set(device);
        self.anchor.set(Some(target));
        self.hide_requested.set(false);
        self.visible.set(true);
        w.refresh();
    }
    pub fn show(&self, w: &mut Window) {
        self.input.set(FlyoutInputDevice::Mouse);
        self.anchor.set(None);
        self.hide_requested.set(false);
        self.visible.set(true);
        w.refresh();
    }
    pub fn hide(&self, w: &mut Window) {
        self.hide_requested.set(true);
        w.refresh();
    }
}

struct Life {
    focus: FocusHandle,
    previous: RefCell<Option<FocusHandle>>,
    local: FlyoutHandle,
    shown: Cell<bool>,
    announced: Cell<bool>,
    closing_since: Cell<Option<f64>>,
    entered: Cell<bool>,
    connection: RefCell<Option<backdrop::Connection>>,
}

enum Trigger {
    Custom(AnyElement),
    Button(Box<gpui::Stateful<gpui::Div>>),
    Action(Box<(gpui::Stateful<gpui::Div>, super::button::Activation)>),
}

#[derive(IntoElement)]
pub struct Flyout {
    default_shadow: bool,
    id: ElementId,
    content: AnyElement,
    trigger: Option<Trigger>,
    handle: Option<FlyoutHandle>,
    placement: PopupPlacement,
    width: f32,
    height: f32,
    padding: f32,
    controlled: Option<bool>,
    dismiss: bool,
    overlay: bool,
    pass_through: Option<Bounds<Pixels>>,
    sound: crate::ElementSoundMode,
    backdrop: Option<AnyElement>,
    material: Option<SystemBackdrop>,
    mode: FlyoutShowMode,
    enabled: bool,
    focus_disabled: bool,
    commands: Vec<crate::FluentCommand>,
    animate: bool,
    focus: bool,
    constrain: bool,
    opening: Option<Event>,
    opened: Option<Event>,
    closing: Option<Allow>,
    closed: Option<Event>,
    toggle: Option<Notify>,
    offset: Point<Pixels>,
}
impl Flyout {
    pub fn new(id: impl Into<ElementId>, content: impl IntoElement) -> Self {
        Self {
            default_shadow: true,
            id: id.into(),
            content: content.into_any_element(),
            trigger: None,
            handle: None,
            placement: PopupPlacement::Bottom,
            width: 280.,
            height: 160.,
            padding: 12.,
            controlled: None,
            dismiss: true,
            overlay: false,
            pass_through: None,
            sound: Default::default(),
            backdrop: None,
            material: None,
            mode: Default::default(),
            enabled: true,
            focus_disabled: false,
            commands: vec![],
            animate: true,
            focus: true,
            constrain: true,
            opening: None,
            opened: None,
            closing: None,
            closed: None,
            toggle: None,
            offset: Point::default(),
        }
    }
    pub fn trigger(mut self, el: impl IntoElement) -> Self {
        self.trigger = Some(Trigger::Custom(el.into_any_element()));
        self
    }
    pub(crate) fn keyboard_opener(&mut self, key: u64, w: &mut Window, cx: &mut App) -> Event {
        let handle = self
            .handle
            .get_or_insert_with(|| {
                w.use_keyed_state(("flyout-key", key), cx, |_, _| FlyoutHandle::default())
                    .read(cx)
                    .clone()
            })
            .clone();
        let toggle = self.toggle.clone();
        let enabled = self.enabled;
        Rc::new(move |w, cx| {
            if !enabled || handle.is_open() {
                return;
            }
            handle.show(w);
            handle.input.set(FlyoutInputDevice::Keyboard);
            if let Some(cb) = &toggle {
                cb(true, w, cx);
            }
        })
    }
    pub(crate) fn action_trigger(
        mut self,
        el: gpui::Stateful<gpui::Div>,
        handler: super::button::Activation,
    ) -> Self {
        self.trigger = Some(Trigger::Action(Box::new((el, handler))));
        self
    }
    pub(crate) fn button_trigger(mut self, el: gpui::Stateful<gpui::Div>) -> Self {
        self.trigger = Some(Trigger::Button(Box::new(el)));
        self
    }
    pub fn handle(mut self, handle: FlyoutHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn open(mut self, value: bool) -> Self {
        self.controlled = Some(value);
        self
    }
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width.max(1.);
        self.height = height.max(1.);
        self
    }
    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = point(px(x), px(y));
        self
    }
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding.max(0.);
        self
    }
    pub fn is_default_shadow_enabled(mut self, v: bool) -> Self {
        self.default_shadow = v;
        self
    }
    pub fn light_dismiss(mut self, enabled: bool) -> Self {
        self.dismiss = enabled;
        self
    }
    pub fn light_dismiss_overlay(mut self, visible: bool) -> Self {
        self.overlay = visible;
        self
    }
    pub fn show_mode(mut self, mode: FlyoutShowMode) -> Self {
        self.mode = mode;
        self
    }
    pub fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }
    pub fn allow_focus_when_disabled(mut self, yes: bool) -> Self {
        self.focus_disabled = yes;
        self
    }
    pub fn element_sound_mode(mut self, mode: crate::ElementSoundMode) -> Self {
        self.sound = mode;
        self
    }
    /// Leave a measured, window-relative element rectangle interactive underneath the overlay.
    pub fn overlay_input_pass_through(mut self, bounds: Bounds<Pixels>) -> Self {
        self.pass_through = Some(bounds);
        self
    }
    /// Use a surface-specific material. With no custom controller, a
    /// matching owner backdrop supplies the tint or a solid fallback is used.
    pub fn system_backdrop(mut self, material: impl Into<SystemBackdrop>) -> Self {
        self.backdrop = None;
        self.material = Some(material.into());
        self
    }
    pub fn backdrop(mut self, el: impl IntoElement) -> Self {
        self.material = None;
        self.backdrop = Some(el.into_any_element());
        self
    }
    pub fn keyboard_accelerator(mut self, command: crate::FluentCommand) -> Self {
        self.commands.push(command);
        self
    }
    pub fn try_invoke_keyboard_accelerator(
        &self,
        event: &gpui::KeyDownEvent,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.enabled
            && self
                .commands
                .iter()
                .any(|c| c.handle_key_down(event, w, cx))
    }
    pub fn allow_focus_on_interaction(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }
    pub fn animations_enabled(mut self, enabled: bool) -> Self {
        self.animate = enabled;
        self
    }
    pub fn constrain_to_root_bounds(mut self, enabled: bool) -> Self {
        self.constrain = enabled;
        self
    }
    pub fn on_opening(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opening = Some(Rc::new(f));
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opened = Some(Rc::new(f));
        self
    }
    pub fn on_closing(mut self, f: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.closing = Some(Rc::new(f));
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

pub fn flyout(id: impl Into<ElementId>, content: impl IntoElement) -> Flyout {
    Flyout::new(id, content)
}

impl RenderOnce for Flyout {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let state = w.with_global_id(("flyout", key).into(), |id, w| {
            w.with_element_state(id, |old: Option<Rc<Life>>, _| {
                let state = old.unwrap_or_else(|| {
                    Rc::new(Life {
                        focus: cx.focus_handle(),
                        previous: RefCell::default(),
                        local: FlyoutHandle::default(),
                        shown: Cell::new(false),
                        announced: Cell::new(false),
                        closing_since: Cell::new(None),
                        entered: Cell::new(false),
                        connection: RefCell::default(),
                    })
                });
                (state.clone(), state)
            })
        });

        let handle = self.handle.unwrap_or_else(|| state.local.clone());
        let open = self.controlled.unwrap_or_else(|| handle.is_open());
        handle.visible.set(open);
        let input = handle.input.clone();
        let material_state = handle.material.clone();
        let panel_root = handle.root.clone();
        let was_open = state.shown.get();
        let hide_requested = handle.hide_requested.replace(false);
        let focus = state.focus.clone();
        let anchor = handle
            .anchor
            .get()
            .or_else(|| FluentAnimator::anchor_bounds(key, cx));
        let has_target = self.trigger.is_some();
        let mut root = div().relative();
        let toggle = Rc::new(move |show: bool, w: &mut Window, cx: &mut App| {
            if show && !self.enabled {
                return;
            }
            if !show && self.closing.as_ref().is_some_and(|cb| !cb(w, cx)) {
                return;
            }
            handle.visible.set(show);
            if let Some(cb) = &self.toggle {
                cb(show, w, cx)
            }
            w.refresh();
        });
        if open && hide_requested {
            let hide = toggle.clone();
            w.defer(cx, move |w, cx| hide(false, w, cx));
        }
        if let Some(trigger) = self.trigger {
            let t = toggle.clone();
            let source = input.clone();
            let activate = move |event: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
                input.set(if matches!(event, gpui::ClickEvent::Keyboard(_)) {
                    FlyoutInputDevice::Keyboard
                } else {
                    FlyoutInputDevice::Mouse
                });
                t(!open, w, cx);
            };
            let anchor = div()
                .id(self.id.clone())
                .relative()
                .child(anchor_bounds_tracker(key));
            root = root.child(match trigger {
                Trigger::Custom(el) => anchor.child(el).on_click(activate),
                // GPUI synthesizes Enter/Space clicks on the focused button only.
                Trigger::Button(el) => anchor.child((*el).on_click(activate)),
                Trigger::Action(pair) => {
                    let (el, action) = *pair;
                    let toggle = toggle.clone();
                    anchor.child(action.bind(
                        el.aria_expanded(open),
                        Some(Rc::new(move |keyboard, w, cx| {
                            source.set(if keyboard {
                                FlyoutInputDevice::Keyboard
                            } else {
                                FlyoutInputDevice::Mouse
                            });
                            toggle(!open, w, cx);
                        })),
                        w,
                        cx,
                    ))
                }
            });
        }
        let frame = if self.animate {
            step_popup_open_progress(key, open, PopupAnimStyle::Flyout, w, cx)
        } else {
            open.then_some((1., false))
        };
        let mut alpha = frame.map_or(1., |(v, _)| v);
        if open {
            state.shown.set(true);
            state.closing_since.set(None);
        } else if was_open && self.animate && FluentAnimator::global(cx).animations_enabled() {
            let now = FluentAnimator::global(cx).now();
            let start = state.closing_since.get().unwrap_or(now);
            state.closing_since.set(Some(start));
            alpha = (1. - (now - start) / 0.083).clamp(0., 1.) as f32;
            if alpha > 0. {
                FluentAnimator::schedule_frame(w, cx);
            }
        } else {
            alpha = 0.;
        }
        if !open && alpha <= 0. {
            state.connection.take();
            if was_open {
                state.shown.set(false);
                state.entered.set(false);
                w.defer(cx, move |w, cx| {
                    self.sound.request(crate::ElementSoundKind::Hide, w, cx)
                });
                state.announced.set(false);
                let prev = state.previous.take();
                if focus.contains_focused(w, cx)
                    && let Some(prev) = prev
                {
                    w.focus(&prev, cx)
                }
                if let Some(cb) = self.closed {
                    w.defer(cx, move |w, cx| cb(w, cx))
                }
            }
            return root;
        }
        if !was_open {
            state.previous.replace(w.focused(cx));
            w.defer(cx, move |w, cx| {
                self.sound.request(crate::ElementSoundKind::Show, w, cx)
            });
            if let Some(cb) = self.opening {
                w.defer(cx, move |w, cx| cb(w, cx))
            }
        }
        if anchor.is_none() && has_target {
            w.request_animation_frame();
            return root;
        }
        let anchor =
            anchor.unwrap_or_else(|| Bounds::new(w.mouse_position(), size(px(0.), px(0.))));
        if open
            && alpha >= 0.999
            && !state.announced.replace(true)
            && let Some(cb) = self.opened
        {
            w.defer(cx, move |w, cx| cb(w, cx));
        }
        let vp = w.viewport_size();
        panel_root.publish(
            key,
            FlyoutRoot {
                window: w.window_handle(),
                size: vp,
                scale_factor: w.scale_factor(),
            },
            w,
        );
        let width = if self.constrain {
            self.width.min((f32::from(vp.width) - 16.).max(1.))
        } else {
            self.width
        };
        let height = if self.constrain {
            self.height.min((f32::from(vp.height) - 16.).max(1.))
        } else {
            self.height
        };
        let pos = compute_popup_position(anchor, width, height, self.placement, vp);
        let dismiss = toggle.clone();
        let light = self.dismiss;
        let colors = cx.fluent_theme().colors.clone();
        let (fill, material) = backdrop::Connection::layer(
            &mut state.connection.borrow_mut(),
            material_state,
            self.id.clone(),
            self.material,
            size(px(width), px(height)),
            w,
            cx,
        );
        let mut surface = super::presenters::flyout_surface(
            self.padding,
            self.default_shadow,
            fill,
            colors.flyout_border,
        )
        .id(gpui::ElementId::Name(format!("{}-surface", self.id).into()))
        .w(px(width))
        .h(px(height))
        .opacity(alpha)
        .children(
            material
                .or(self.backdrop)
                .map(|el| div().absolute().inset_0().child(el)),
        )
        .child(self.content)
        .on_key_down(move |ev, w, cx| {
            if self.enabled
                && open
                && self
                    .commands
                    .iter()
                    .any(|cmd| cmd.handle_key_down(ev, w, cx))
            {
                return;
            }
            if open && ev.keystroke.key == "escape" {
                dismiss(false, w, cx);
                cx.stop_propagation()
            }
        });
        if self.mode == FlyoutShowMode::TransientWithDismissOnPointerMoveAway && open {
            let over = state.clone();
            let hide = toggle.clone();
            surface = surface.on_hover(move |inside, w, cx| {
                if *inside {
                    over.entered.set(true);
                } else if over.entered.replace(false) {
                    hide(false, w, cx);
                }
            });
        }
        if self.focus
            && (self.enabled || self.focus_disabled)
            && self.mode == FlyoutShowMode::Standard
        {
            let need_focus = !focus.contains_focused(w, cx);
            if open
                && need_focus
                && (!was_open || !state.announced.get() || w.focused(cx).is_none())
            {
                w.focus(&focus, cx);
            }
            surface = surface.track_focus(&focus);
        }
        if !open || !self.enabled {
            surface = surface
                .relative()
                .child(div().absolute().inset_0().occlude())
                .capture_key_down(|_, _, cx| cx.stop_propagation());
        }
        if open && light {
            surface = surface.on_mouse_down_out(move |ev, w, cx| {
                if !has_target || !anchor.contains(&ev.position) {
                    toggle(false, w, cx);
                }
            });
        }
        if self.overlay {
            if let Some(hole) = self.pass_through {
                let x = hole.left().clamp(px(0.), vp.width);
                let y = hole.top().clamp(px(0.), vp.height);
                let right = hole.right().clamp(x, vp.width);
                let bottom = hole.bottom().clamp(y, vp.height);
                for (left, top, width, height) in [
                    (px(0.), px(0.), vp.width, y),
                    (px(0.), bottom, vp.width, vp.height - bottom),
                    (px(0.), y, x, bottom - y),
                    (right, y, vp.width - right, bottom - y),
                ] {
                    if width > px(0.) && height > px(0.) {
                        let panel = div()
                            .w(width)
                            .h(height)
                            .occlude()
                            .bg(crate::rgba_bytes(0, 0, 0, 60));
                        root = root.child(
                            deferred(anchored().position(point(left, top)).child(panel))
                                .with_priority(19),
                        );
                    }
                }
            } else {
                root = root.child(crate::controls::interaction::light_dismiss_overlay(w, 19));
            }
        }
        let mut placed = anchored()
            .position(point(px(pos.x), px(pos.y)) + self.offset)
            .child(surface);
        if self.constrain {
            placed = placed.snap_to_window();
        }
        root.child(deferred(placed).with_priority(20))
    }
}
