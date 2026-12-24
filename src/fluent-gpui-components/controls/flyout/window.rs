//! Opt-in, independent window for a system-material flyout. An ordinary
//! Flyout stays in its owner's GPUI scene. A Popup owns a separate scene and
//! can request its own desktop material without changing the owner.
use super::{BackdropState, Flyout};
use crate::{ActiveFluentTheme, Backdrop, PopupPlacement, compute_popup_position};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Bounds, Context, ElementId, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, Styled, Subscription,
    Window, WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupCloseReason {
    Escape,
    LightDismiss,
    Programmatic,
    System,
    OwnerClosed,
}
type RenderContent = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Guard = Rc<dyn Fn(PopupCloseReason, &mut Window, &mut App) -> bool>;
type Closed = Rc<dyn Fn(PopupCloseReason, &mut App)>;

struct Session {
    owner: AnyWindowHandle,
    target: Cell<Option<AnyWindowHandle>>,
    reason: Cell<Option<PopupCloseReason>>,
    backdrop: Cell<Option<BackdropState>>,
    status: Cell<Option<i32>>,
    closing: Option<Guard>,
    closed: Option<Closed>,
}
impl Session {
    fn request(&self, reason: PopupCloseReason, w: &mut Window, cx: &mut App) -> bool {
        if self.target.get() != Some(w.window_handle()) || self.reason.get().is_some() {
            return false;
        }
        if reason != PopupCloseReason::OwnerClosed
            && self
                .closing
                .as_ref()
                .is_some_and(|test| !test(reason, w, cx))
        {
            return false;
        }
        self.reason.set(Some(reason));
        true
    }
    fn close(&self, reason: PopupCloseReason, w: &mut Window, cx: &mut App) {
        if self.request(reason, w, cx) {
            w.remove_window();
        }
    }
    fn finished(&self, cx: &mut App) {
        if self.target.take().is_none() {
            return;
        }
        self.backdrop.set(None);
        if let Some(cb) = &self.closed {
            cb(self.reason.get().unwrap_or(PopupCloseReason::System), cx);
        }
    }
}
#[derive(Clone)]
pub struct PopupHandle(Rc<Session>);
impl PopupHandle {
    pub fn window(&self) -> Option<AnyWindowHandle> {
        self.0.target.get()
    }
    pub fn owner(&self) -> AnyWindowHandle {
        self.0.owner
    }
    pub fn is_open(&self) -> bool {
        self.window().is_some()
    }
    pub fn backdrop_state(&self) -> Option<BackdropState> {
        self.0.backdrop.get()
    }
    /// HRESULT returned by the Windows system backdrop request. None means
    /// the platform did not receive a request (for example high contrast).
    pub fn backdrop_result(&self) -> Option<i32> {
        self.0.status.get()
    }
    pub fn hide(&self, cx: &mut App) {
        self.close(PopupCloseReason::Programmatic, cx)
    }
    fn close(&self, reason: PopupCloseReason, cx: &mut App) {
        let session = self.0.clone();
        // The invocation may originate inside the popup's own view.
        cx.defer(move |cx| {
            if let Some(target) = session.target.get() {
                let _ = target.update(cx, |_, w, cx| session.close(reason, w, cx));
            }
        });
    }
}

/// Open from a GPUI event handler. The content factory runs in the popup's
/// window, which has a separate element arena and focus chain.
#[derive(Clone)]
pub struct Popup {
    id: ElementId,
    content: RenderContent,
    width: f32,
    height: f32,
    offset: Point<Pixels>,
    placement: PopupPlacement,
    backdrop: Backdrop,
    light_dismiss: bool,
    visible: bool,
    constrain: bool,
    padding: f32,
    opened: Option<crate::controls::callbacks::UiAction>,
    closing: Option<Guard>,
    closed: Option<Closed>,
}
pub fn popup<E: IntoElement>(
    id: impl Into<ElementId>,
    content: impl Fn(&mut Window, &mut App) -> E + 'static,
) -> Popup {
    Popup {
        id: id.into(),
        content: Rc::new(move |w, cx| content(w, cx).into_any_element()),
        width: 280.,
        height: 160.,
        offset: Default::default(),
        placement: PopupPlacement::Bottom,
        backdrop: Backdrop::None,
        light_dismiss: true,
        visible: true,
        constrain: true,
        padding: 12.,
        opened: None,
        closing: None,
        closed: None,
    }
}
impl Flyout {
    /// Use a separate GPUI window when the flyout requires a native backdrop.
    pub fn windowed<E: IntoElement>(
        id: impl Into<ElementId>,
        content: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Popup {
        popup(id, content)
    }
}
impl Popup {
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
    pub fn padding(mut self, value: f32) -> Self {
        self.padding = value.max(0.);
        self
    }
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = point(px(x), px(y));
        self
    }
    pub fn placement(mut self, value: PopupPlacement) -> Self {
        self.placement = value;
        self
    }
    pub fn system_backdrop(mut self, value: Backdrop) -> Self {
        self.backdrop = value;
        self
    }
    pub fn light_dismiss(mut self, enabled: bool) -> Self {
        self.light_dismiss = enabled;
        self
    }
    /// Restrict placement to the owner's viewport. If false, use the active
    /// display's work area instead.
    pub fn constrain_to_root_bounds(mut self, enabled: bool) -> Self {
        self.constrain = enabled;
        self
    }
    /// Set the initial visibility. Useful for off-screen rendering.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opened = Some(Rc::new(f));
        self
    }
    pub fn on_closing(
        mut self,
        f: impl Fn(PopupCloseReason, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.closing = Some(Rc::new(f));
        self
    }
    pub fn on_closed(mut self, f: impl Fn(PopupCloseReason, &mut App) + 'static) -> Self {
        self.closed = Some(Rc::new(f));
        self
    }

    /// The anchor is in logical owner-window coordinates. The OS places
    /// this independent window once, when it is shown.
    pub fn show_at(
        &self,
        mut anchor: Bounds<Pixels>,
        owner: &mut Window,
        cx: &mut App,
    ) -> Result<PopupHandle, String> {
        let display = owner.display(cx);
        let viewport = Bounds::new(owner.bounds().origin, owner.viewport_size());
        let area = if self.constrain {
            viewport
        } else {
            display.as_ref().map_or(viewport, |d| d.visible_bounds())
        };
        if ![self.width, self.height]
            .iter()
            .all(|d| d.is_finite() && *d > 0.)
            || ![
                self.offset.x,
                self.offset.y,
                anchor.left(),
                anchor.top(),
                anchor.right(),
                anchor.bottom(),
            ]
            .iter()
            .all(|v| f32::from(*v).is_finite())
        {
            return Err("Invalid popup geometry".into());
        }
        anchor.origin += viewport.origin - area.origin;
        let extent = size(
            px(self.width).min(area.size.width),
            px(self.height).min(area.size.height),
        );
        let pos = compute_popup_position(
            anchor,
            extent.width.into(),
            extent.height.into(),
            self.placement,
            area.size,
        );
        let at = point(px(pos.x), px(pos.y)) + self.offset;
        let origin = area.origin
            + point(
                at.x.clamp(px(0.), area.size.width - extent.width),
                at.y.clamp(px(0.), area.size.height - extent.height),
            );
        let options = WindowOptions {
            kind: WindowKind::PopUp,
            titlebar: None,
            show: self.visible,
            focus: self.visible,
            display_id: display.as_ref().map(|d| d.id()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, extent))),
            window_background: self.backdrop.to_gpui(),
            is_resizable: false,
            is_movable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let handle = PopupHandle(Rc::new(Session {
            owner: owner.window_handle(),
            target: Cell::new(None),
            reason: Cell::new(None),
            backdrop: Cell::new(None),
            status: Cell::new(None),
            closing: self.closing.clone(),
            closed: self.closed.clone(),
        }));
        let state = handle.clone();
        let settings = self.clone();
        cx.open_window(options, move |w, cx| {
            let target = w.window_handle();
            state.0.target.set(Some(target));
            // GPUI defers initial placement until ShowWindow for a hidden
            // Win32 popup. Set the requested content size for offscreen draws.
            #[cfg(target_os = "windows")]
            if !settings.visible && crate::theme::win32_dwm::hwnd_of(w).is_some() {
                w.resize(extent);
            }
            apply_material(&state, settings.backdrop, w);
            let system = state.clone();
            w.on_window_should_close(cx, move |w, cx| {
                system.0.request(PopupCloseReason::System, w, cx)
            });
            if let Some(open) = settings.opened.clone() {
                w.defer(cx, move |w, cx| open(w, cx));
            }
            cx.new(|cx| {
                let observer = state.clone();
                let closed = cx.on_window_closed(move |cx, id| {
                    if id == target.window_id() {
                        observer.0.finished(cx);
                    } else if id == observer.owner().window_id() {
                        observer.close(PopupCloseReason::OwnerClosed, cx);
                    }
                });
                let activation = cx.observe_window_activation(w, |view: &mut PopupView, w, cx| {
                    if w.is_window_active() {
                        view.activated = true;
                    } else if view.activated && view.settings.light_dismiss {
                        view.handle.0.close(PopupCloseReason::LightDismiss, w, cx)
                    }
                });
                let focus = cx.focus_handle();
                w.focus(&focus, cx);
                PopupView {
                    focus,
                    settings,
                    handle: state,
                    activated: w.is_window_active(),
                    _subscriptions: [closed, activation],
                }
            })
        })
        .map_err(|e| e.to_string())?;
        Ok(handle)
    }
}

fn apply_material(handle: &PopupHandle, backdrop: Backdrop, w: &Window) {
    let mut state = BackdropState::Fallback;
    #[cfg(target_os = "windows")]
    {
        use crate::theme::win32_dwm;
        if win32_dwm::is_high_contrast() {
            state = BackdropState::HighContrast;
        } else if backdrop != Backdrop::None && Backdrop::os_supported() {
            let result = win32_dwm::request_backdrop(w, backdrop);
            handle.0.status.set(result);
            if result == Some(0) {
                state = BackdropState::System;
            }
        }
    }
    if state != BackdropState::System {
        Backdrop::None.apply(w)
    }
    handle.0.backdrop.set(Some(state));
}

struct PopupView {
    focus: FocusHandle,
    settings: Popup,
    handle: PopupHandle,
    activated: bool,
    _subscriptions: [Subscription; 2],
}
impl Render for PopupView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.handle.0.clone();
        let base = cx.fluent_theme().colors.flyout_background;
        let tint = if self.handle.backdrop_state() == Some(BackdropState::System) {
            base.opacity(0.22)
        } else {
            base
        };
        div()
            .id(self.settings.id.clone())
            .size_full()
            .occlude()
            .bg(tint)
            .p(px(self.settings.padding))
            .track_focus(&self.focus)
            .on_key_down(move |ev, w, cx| {
                if ev.keystroke.key == "escape" {
                    session.close(PopupCloseReason::Escape, w, cx);
                    cx.stop_propagation();
                }
            })
            .child((self.settings.content)(w, cx))
    }
}
