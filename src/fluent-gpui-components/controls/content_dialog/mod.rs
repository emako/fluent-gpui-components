mod handle;
use crate::controls::closing::{CloseGate, CloseRequest, Closing};
pub use handle::{ContentDialogHandle, DialogFuture};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, Element, ElementId, FocusHandle, FontWeight,
    GlobalElementId, InspectorElementId, InteractiveElement, IntoElement, KeyDownEvent, LayoutId,
    MouseButton, MouseDownEvent, ParentElement, Pixels, RenderOnce, SharedString, Styled, Window,
    anchored, deferred, div, point, px, relative,
};

use crate::controls::button::{Button, ButtonStyle};
use crate::controls::primitives::{hairline_px, inner_border_stroke_layer};
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, rgba_bytes};

// Exact WinUI 3 ContentDialog metrics & timings ported from
// `vendor/fluxent/src/controls/behavior/flux_content_dialog.c`.
const DLG_MIN_W: f32 = 320.0;
const DLG_MAX_W: f32 = 548.0;
const DLG_MIN_H: f32 = 184.0;
const DLG_MAX_H: f32 = 756.0;
const DLG_CORNER: f32 = 8.0;
const DLG_PADDING: f32 = 24.0;
const DLG_BTN_SPACING: f32 = 8.0;
const DLG_TITLE_GAP: f32 = 12.0;
const DLG_TITLE_SIZE: f32 = 20.0;
const DLG_TITLE_H: f32 = 28.0;
const DLG_BTN_H: f32 = 32.0;
const DLG_ANIM_SECS: f64 = 0.250;
const DLG_CLOSE_SECS: f64 = 0.167;
const DLG_FADE_SECS: f64 = 0.083;

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type ResultCallback = Rc<dyn Fn(DialogResult, &mut Window, &mut App)>;

/// Result of closing a `ContentDialog`, matching `FluxDialogResult` (`flux_content_dialog_data.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum DialogResult {
    #[default]
    None = 0,
    Primary = 1,
    Secondary = 2,
}

impl DialogResult {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// Which button is accented and invoked by pressing `Enter`, matching `XtkDialogButton`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogButton {
    #[default]
    None,
    Primary,
    Secondary,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DialogPose {
    scale: f32,
    opacity: f32,
}

impl DialogPose {
    const HIDDEN: Self = Self {
        scale: 1.05,
        opacity: 0.0,
    };
    const SHOWN: Self = Self {
        scale: 1.0,
        opacity: 1.0,
    };

    fn place(self, child: impl IntoElement) -> DialogContent {
        DialogContent {
            scale: self.scale,
            child: child.into_any_element(),
        }
    }
}

// GPUI 0.3.12 has no subtree scale transform. Move each text block's leading
// edge and vertical center after layout, keeping shaped glyphs and line breaks
// stable. Prepainting at the transformed origin also moves child hitboxes.
struct DialogContent {
    scale: f32,
    child: AnyElement,
}

impl IntoElement for DialogContent {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for DialogContent {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let pivot = window.viewport_size().center();
        let anchor = point(bounds.left(), bounds.center().y);
        let offset = (anchor - pivot) * (self.scale - 1.0);
        window.with_element_offset(offset, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

// ContentDialog_themeresources.xaml targets BackgroundElement.ScaleTransform
// and LayoutRoot.Opacity independently. Sample the current pose on reversal.
struct DialogTransition {
    opening: bool,
    start: f64,
    from: DialogPose,
}

impl DialogTransition {
    fn opening(now: f64) -> Self {
        Self {
            opening: true,
            start: now,
            from: DialogPose::HIDDEN,
        }
    }

    fn sample(&self, now: f64) -> (DialogPose, bool) {
        let (to, duration) = if self.opening {
            (DialogPose::SHOWN, DLG_ANIM_SECS)
        } else {
            (DialogPose::HIDDEN, DLG_CLOSE_SECS)
        };
        let elapsed = (now - self.start).max(0.0);
        if elapsed >= duration || self.from == to {
            return (to, false);
        }
        // ControlFastOutSlowInKeySpline (0,0,0,1) has x(t) = t³ and y(t) = 3t² - 2t³.
        let t = (elapsed / duration).cbrt() as f32;
        let ease = t * t * (3.0 - 2.0 * t);
        let fade = (elapsed / DLG_FADE_SECS).min(1.0) as f32;
        (
            DialogPose {
                scale: self.from.scale + (to.scale - self.from.scale) * ease,
                opacity: self.from.opacity + (to.opacity - self.from.opacity) * fade,
            },
            true,
        )
    }

    fn step(&mut self, open: bool, now: f64, animate: bool) -> (DialogPose, bool) {
        if !animate {
            self.opening = open;
            self.from = if open {
                DialogPose::SHOWN
            } else {
                DialogPose::HIDDEN
            };
        } else if self.opening != open {
            self.from = self.sample(now).0;
            self.start = now;
            self.opening = open;
        }
        self.sample(now)
    }
}

struct DialogAnimState {
    session: Option<handle::MountedSession>,
    transition: DialogTransition,
    focus_handle: FocusHandle,
    restore: Option<FocusHandle>,
    gate: CloseGate,
    result: Rc<Cell<Option<DialogResult>>>,
    opened: bool,
}

/// TaskDialog retains the original Fluxent entrance easing.
pub(crate) fn eval_dialog_entrance(elapsed_secs: f64, animate: bool) -> (f32, f32, bool) {
    if !animate || elapsed_secs >= DLG_ANIM_SECS {
        return (1.0, 1.0, false);
    }
    let t = (elapsed_secs / DLG_ANIM_SECS).clamp(0.0, 1.0) as f32;
    let ease = 1.0 - (1.0 - t).powi(3);
    let fade = (elapsed_secs / DLG_FADE_SECS).clamp(0.0, 1.0) as f32;
    (1.05 - 0.05 * ease, fade, true)
}

/// WinUI 3 modal dialog. Keep the element mounted with `.open(false)` for its exit transition.
#[derive(IntoElement)]
pub struct ContentDialog {
    id: ElementId,
    title: SharedString,
    open: bool,
    body: Option<AnyElement>,
    primary_text: Option<SharedString>,
    secondary_text: Option<SharedString>,
    close_text: Option<SharedString>,
    default_button: DialogButton,
    width: f32,
    content_height: f32,
    on_primary: Option<ClickCallback>,
    on_secondary: Option<ClickCallback>,
    on_close: Option<ClickCallback>,
    on_result: Option<ResultCallback>,
    handle: Option<ContentDialogHandle>,
    primary_command: Option<crate::FluentCommand>,
    secondary_command: Option<crate::FluentCommand>,
    close_command: Option<crate::FluentCommand>,
    on_opened: Option<ClickCallback>,
    on_closed: Option<ResultCallback>,
    on_closing: Option<Closing<DialogResult>>,
    primary_enabled: bool,
    secondary_enabled: bool,
    full_size: bool,
    title_element: Option<AnyElement>,
    primary_style: Option<ButtonStyle>,
    secondary_style: Option<ButtonStyle>,
    close_style: Option<ButtonStyle>,
}

impl ContentDialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            open: true,
            body: None,
            primary_text: None,
            secondary_text: None,
            close_text: Some(SharedString::from("Close")),
            default_button: DialogButton::None,
            width: DLG_MIN_W,
            content_height: 0.0,
            on_primary: None,
            on_secondary: None,
            on_close: None,
            on_result: None,
            handle: None,
            primary_command: None,
            secondary_command: None,
            close_command: None,
            on_opened: None,
            on_closed: None,
            on_closing: None,
            primary_enabled: true,
            secondary_enabled: true,
            full_size: false,
            title_element: None,
            primary_style: None,
            secondary_style: None,
            close_style: None,
        }
    }

    pub fn handle(mut self, handle: ContentDialogHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn primary_command(mut self, c: crate::FluentCommand) -> Self {
        self.primary_command = Some(c);
        self
    }
    pub fn secondary_command(mut self, c: crate::FluentCommand) -> Self {
        self.secondary_command = Some(c);
        self
    }
    pub fn close_command(mut self, c: crate::FluentCommand) -> Self {
        self.close_command = Some(c);
        self
    }
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn title_element(mut self, element: impl IntoElement) -> Self {
        self.title_element = Some(element.into_any_element());
        self
    }
    pub fn full_size_desired(mut self, full: bool) -> Self {
        self.full_size = full;
        self
    }
    pub fn primary_button_enabled(mut self, enabled: bool) -> Self {
        self.primary_enabled = enabled;
        self
    }
    pub fn secondary_button_enabled(mut self, enabled: bool) -> Self {
        self.secondary_enabled = enabled;
        self
    }
    pub fn primary_button_style(mut self, style: ButtonStyle) -> Self {
        self.primary_style = Some(style);
        self
    }
    pub fn secondary_button_style(mut self, style: ButtonStyle) -> Self {
        self.secondary_style = Some(style);
        self
    }
    pub fn close_button_style(mut self, style: ButtonStyle) -> Self {
        self.close_style = Some(style);
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_opened = Some(Rc::new(f));
        self
    }
    pub fn on_closing(
        mut self,
        f: impl Fn(&CloseRequest<DialogResult>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_closing = Some(Rc::new(f));
        self
    }
    pub fn on_closed(mut self, f: impl Fn(DialogResult, &mut Window, &mut App) + 'static) -> Self {
        self.on_closed = Some(Rc::new(f));
        self
    }
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    pub fn primary_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.primary_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn secondary_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.secondary_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn close_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.close_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn default_button(mut self, button: DialogButton) -> Self {
        self.default_button = button;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn content_height(mut self, height: f32) -> Self {
        self.content_height = height;
        self
    }

    pub fn primary(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.primary_text = Some(label.into());
        self.on_primary = Some(Rc::new(f));
        self
    }

    pub fn secondary(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.secondary_text = Some(label.into());
        self.on_secondary = Some(Rc::new(f));
        self
    }

    pub fn close(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.close_text = Some(label.into());
        self.on_close = Some(Rc::new(f));
        self
    }

    /// With a handle this fires after exit. With controlled `.open(...)` the
    /// host uses this request to set open=false. `.on_closed` always follows exit.
    pub fn on_result(mut self, f: impl Fn(DialogResult, &mut Window, &mut App) + 'static) -> Self {
        self.on_result = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ContentDialog {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(handle) = &self.handle {
            self.open = handle.is_open();
        }
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        // Keep the lease in the frame itself so a removed dialog resolves
        // its waiters as soon as the frame is discarded.
        let life = window.with_global_id(("dialog", key).into(), |id, w| {
            w.with_element_state(
                id,
                |old: Option<Rc<RefCell<Option<DialogAnimState>>>>, _| {
                    let current = old.unwrap_or_default();
                    (current.clone(), current)
                },
            )
        });
        let mut life = life.borrow_mut();
        if let Some(st) = life.as_ref()
            && match (&st.session, &self.handle) {
                (Some(a), Some(b)) => !a.matches(b),
                (None, None) => false,
                _ => true,
            }
        {
            life.take();
        }
        if self.open && life.is_none() {
            *life = Some(DialogAnimState {
                session: self.handle.as_ref().and_then(|h| h.mount()),
                transition: DialogTransition::opening(now),
                focus_handle: cx.focus_handle(),
                restore: window.focused(cx),
                gate: CloseGate::default(),
                result: Rc::new(Cell::new(None)),
                opened: false,
            });
        }
        let Some(st) = life.as_mut() else {
            return div().into_any_element();
        };
        if self.open && !st.transition.opening {
            st.result.set(None);
            st.gate = CloseGate::default();
            st.opened = false;
        }
        if !self.open && st.transition.opening {
            st.gate = CloseGate::default();
        }
        let (pose, active) = st.transition.step(self.open, now, animate);
        let focus_handle = st.focus_handle.clone();
        let gate = st.gate.clone();
        let result = st.result.clone();
        let opened = self.open && !active && !st.opened;
        if opened {
            st.opened = true
        }
        let finished = !self.open && !active;
        let restore = if finished {
            life.take().and_then(|state| {
                if let Some(session) = state.session {
                    session.finish(result.get().unwrap_or_default());
                }
                state.restore
            })
        } else {
            None
        };
        drop(life);
        if finished {
            if self.handle.is_some()
                && let Some(cb) = self.on_result
            {
                let value = result.get().unwrap_or_default();
                window.defer(cx, move |w, cx| cb(value, w, cx));
            }
            if focus_handle.contains_focused(window, cx)
                && let Some(fh) = restore
            {
                window.focus(&fh, cx);
            }
            if let Some(cb) = self.on_closed {
                window.defer(cx, move |w, cx| cb(result.get().unwrap_or_default(), w, cx));
            }
            return div().into_any_element();
        }
        if opened && let Some(cb) = self.on_opened {
            window.defer(cx, move |w, cx| cb(w, cx));
        }
        if self.open && !focus_handle.contains_focused(window, cx) {
            window.focus(&focus_handle, cx);
        }
        if active {
            FluentAnimator::schedule_frame(window, cx);
        }

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let viewport = window.viewport_size();
        let hairline = hairline_px(window);

        let max_w = (f32::from(viewport.width) - 32.).clamp(1., DLG_MAX_W);
        let w = if self.full_size {
            max_w
        } else {
            self.width.clamp(DLG_MIN_W.min(max_w), max_w)
        };
        let scale = pose.scale;
        let corner = DLG_CORNER * scale;
        let btn_h = DLG_BTN_H * scale;

        let on_primary = self.on_primary;
        let on_secondary = self.on_secondary;
        let on_close = self.on_close;
        let on_result = self.on_result;

        let on_closing = self.on_closing;
        let enabled = |command: &Option<crate::FluentCommand>| {
            self.open && !gate.pending() && command.as_ref().is_none_or(|c| c.can_execute(cx))
        };
        let primary_enabled = self.primary_enabled && enabled(&self.primary_command);
        let secondary_enabled = self.secondary_enabled && enabled(&self.secondary_command);
        let close_enabled = enabled(&self.close_command);
        let requested = self.handle.as_ref().is_some_and(|h| h.requested());
        let controller = self.handle;
        let fire = Rc::new(move |res: DialogResult, w: &mut Window, cx: &mut App| {
            let (allowed, action, command) = match res {
                DialogResult::Primary => (
                    primary_enabled,
                    on_primary.clone(),
                    self.primary_command.clone(),
                ),
                DialogResult::Secondary => (
                    secondary_enabled,
                    on_secondary.clone(),
                    self.secondary_command.clone(),
                ),
                DialogResult::None => (close_enabled, on_close.clone(), self.close_command.clone()),
            };
            if !allowed {
                return;
            }
            let handle = controller.clone();
            let result = result.clone();
            let notify = on_result.clone();
            gate.request(res, &on_closing, w, cx, move |w, cx| {
                if let Some(command) = command
                    && !command.execute(w, cx)
                {
                    return false;
                }
                if let Some(handle) = &handle {
                    handle.exit();
                }
                result.set(Some(res));
                if let Some(cb) = action {
                    cb(w, cx)
                }
                if handle.is_none()
                    && let Some(cb) = notify
                {
                    cb(res, w, cx)
                }
                true
            });
        });

        if requested {
            let fire = fire.clone();
            window.defer(cx, move |w, cx| fire(DialogResult::None, w, cx));
        }
        let has_primary = self.primary_text.is_some();
        let has_secondary = self.secondary_text.is_some();
        let has_close = self.close_text.is_some();

        // Command area (`flux_content_dialog.c:434-441`): equal-width buttons (`flex_1`)
        // on card's `solid_background`, with `default_button` styled as `Accent`.
        let command_h = 2.0 * DLG_PADDING
            + if has_primary || has_secondary || has_close {
                DLG_BTN_H
            } else {
                0.0
            };
        let actions = window
            .use_keyed_state(("dialog-actions", key), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let mut command_area = div()
            .track_focus(&actions)
            .w_full()
            .h(px(command_h * scale))
            .flex_shrink_0()
            .px(px(DLG_PADDING * scale))
            .flex()
            .items_center()
            .gap(px(DLG_BTN_SPACING * scale));

        if let Some(p_lbl) = self.primary_text {
            let f = fire.clone();
            let style = if self.default_button == DialogButton::Primary {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            command_area = command_area.child(
                div().flex_1().child(
                    Button::new(ElementId::Name(format!("{id_str}-prim").into()), p_lbl)
                        .style(self.primary_style.unwrap_or(style))
                        .enabled(primary_enabled)
                        .full_width(true)
                        .height(btn_h)
                        .on_click(move |w, cx| f(DialogResult::Primary, w, cx)),
                ),
            );
        }
        if let Some(s_lbl) = self.secondary_text {
            let f = fire.clone();
            let style = if self.default_button == DialogButton::Secondary {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            command_area = command_area.child(
                div().flex_1().child(
                    Button::new(ElementId::Name(format!("{id_str}-sec").into()), s_lbl)
                        .style(self.secondary_style.unwrap_or(style))
                        .enabled(secondary_enabled)
                        .full_width(true)
                        .height(btn_h)
                        .on_click(move |w, cx| f(DialogResult::Secondary, w, cx)),
                ),
            );
        }
        if let Some(c_lbl) = self.close_text {
            let f = fire.clone();
            let style = if self.default_button == DialogButton::Close {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            command_area = command_area.child(
                div().flex_1().child(
                    Button::new(ElementId::Name(format!("{id_str}-cls").into()), c_lbl)
                        .style(self.close_style.unwrap_or(style))
                        .enabled(close_enabled)
                        .full_width(true)
                        .height(btn_h)
                        .on_click(move |w, cx| f(DialogResult::None, w, cx)),
                ),
            );
        }

        // The text column measures the card at its resting width. Never pass an
        // animated width, font size or line height to the text shaper.
        let mut content_region = div()
            .w_full()
            .p(px(DLG_PADDING))
            .pb(px(DLG_PADDING + 1.0))
            .flex()
            .flex_col()
            .gap(px(DLG_TITLE_GAP));

        if let Some(title) = self.title_element {
            content_region = content_region.child(title);
        } else if !self.title.is_empty() {
            content_region = content_region.child(
                pose.place(
                    div()
                        .w_full()
                        .min_h(px(DLG_TITLE_H))
                        .text_size(px(DLG_TITLE_SIZE))
                        .line_height(px(DLG_TITLE_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(self.title),
                ),
            );
        }
        content_region = content_region.child(
            pose.place(
                div()
                    .w_full()
                    .min_h(px(self.content_height))
                    .children(self.body),
            ),
        );

        // Scale the visual surface about (0.5, 0.5) independently of the text
        // column. The button hitboxes follow their rendered bounds.
        let inner_r = (corner - f32::from(hairline)).max(0.0);
        let surface = div()
            .absolute()
            .inset(relative((1.0 - scale) * 0.5))
            .rounded(px(corner))
            .p(hairline)
            .shadow_lg()
            .overflow_hidden()
            .child(
                div()
                    .size_full()
                    .rounded(px(inner_r))
                    .bg(colors.solid_background)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .bg(colors.layer_alt)
                            .border_b_1()
                            .border_color(colors.card_stroke_default),
                    )
                    .child(command_area),
            )
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(px(corner)),
                Edges::all(true),
            ));

        let card = div()
            .relative()
            .w(px(w))
            .min_h(px(if self.full_size {
                (f32::from(viewport.height) - 32.).clamp(1., DLG_MAX_H)
            } else {
                DLG_MIN_H
            }))
            .max_h(px(DLG_MAX_H))
            .p(hairline)
            .pb(hairline + px(command_h))
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .child(surface)
            .child(content_region.overflow_hidden());

        let default_btn = self.default_button;
        let fire_key = fire;
        let mut overlay = div()
            .id(self.id)
            .track_focus(&focus_handle)
            .tab_group()
            .w(viewport.width)
            .h(viewport.height)
            .opacity(pose.opacity)
            .bg(rgba_bytes(0, 0, 0, 0x4d))
            .flex()
            .items_center()
            .justify_center()
            // Lock hover, clicks, and scrolling for every control under the modal smoke backdrop.
            .occlude()
            .child(card);
        if self.open {
            overlay = overlay
                .capture_key_down(move |ev: &KeyDownEvent, w, cx| {
                    if ev.keystroke.key == "tab" && !ev.keystroke.modifiers.control {
                        crate::KeyboardNavigationMode::Cycle.navigate(
                            &focus_handle,
                            ev.keystroke.modifiers.shift,
                            w,
                            cx,
                        );
                        cx.stop_propagation();
                    }
                })
                .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                    match ev.keystroke.key.as_str() {
                        "escape" => {
                            fire_key(DialogResult::None, w, cx);
                            cx.stop_propagation();
                        }
                        // Focused buttons receive their own synthesized click on key up.
                        "enter" if !actions.contains_focused(w, cx) && !ev.is_held => {
                            let target = match default_btn {
                                DialogButton::Primary if has_primary => Some(DialogResult::Primary),
                                DialogButton::Secondary if has_secondary => {
                                    Some(DialogResult::Secondary)
                                }
                                DialogButton::Close if has_close => Some(DialogResult::None),
                                _ => None,
                            };
                            if let Some(res) = target {
                                fire_key(res, w, cx);
                                cx.stop_propagation();
                            }
                        }
                        _ => {}
                    }
                });
        } else {
            // The closing dialog must not fire a second result or click through.
            overlay = overlay
                .capture_key_down(|_, _, cx| cx.stop_propagation())
                .capture_key_up(|_, _, cx| cx.stop_propagation())
                .child(div().absolute().inset_0().occlude());
        }

        deferred(anchored().position(point(px(0.0), px(0.0))).child(overlay))
            .with_priority(50)
            .into_any_element()
    }
}

pub fn content_dialog(id: impl Into<ElementId>, title: impl Into<SharedString>) -> ContentDialog {
    ContentDialog::new(id, title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_dialog_follows_winui_keyframes() {
        let mut motion = DialogTransition::opening(0.0);
        assert_eq!(motion.sample(0.0), (DialogPose::HIDDEN, true));
        // With the WinUI spline, 1/8 of the duration gives 1/2 of the scale change.
        let (pose, active) = motion.sample(0.250 / 8.0);
        assert!(active);
        assert!((pose.scale - 1.025).abs() < 1e-6);
        assert!((pose.opacity - 0.03125 / 0.083).abs() < 1e-6);
        let (pose, active) = motion.sample(0.083);
        assert!(active && pose.scale > 1.0);
        assert_eq!(pose.opacity, 1.0);
        assert_eq!(motion.sample(0.250), (DialogPose::SHOWN, false));

        assert_eq!(motion.step(false, 1.0, true), (DialogPose::SHOWN, true));
        let (pose, _) = motion.sample(1.0 + 0.167 / 8.0);
        assert!((pose.scale - 1.025).abs() < 1e-6);
        assert!((pose.opacity - (1.0 - 0.020875 / 0.083)).abs() < 1e-6);
        assert_eq!(motion.sample(1.083).0.opacity, 0.0);
        assert_eq!(motion.sample(1.168), (DialogPose::HIDDEN, false));
    }

    #[test]
    fn content_dialog_reverses_without_jumping_and_respects_reduced_motion() {
        let mut motion = DialogTransition::opening(0.0);
        let during_open = motion.sample(0.040).0;
        assert_eq!(motion.step(false, 0.040, true).0, during_open);
        let during_close = motion.sample(0.060).0;
        assert_eq!(motion.step(true, 0.060, true).0, during_close);
        assert_eq!(motion.step(true, 0.070, false), (DialogPose::SHOWN, false));
        assert_eq!(
            motion.step(false, 0.080, false),
            (DialogPose::HIDDEN, false)
        );
    }

    #[test]
    fn dialog_entrance_matches_fluxent_250ms_scale_and_83ms_fade() {
        let (s0, f0, a0) = eval_dialog_entrance(0.0, true);
        assert!(a0);
        assert!((s0 - 1.05).abs() < 1e-4);
        assert!((f0 - 0.0).abs() < 1e-4);

        let (s_fade, f_fade, a_fade) = eval_dialog_entrance(0.083, true);
        assert!(a_fade);
        assert!((f_fade - 1.0).abs() < 1e-3);
        assert!(s_fade < 1.05 && s_fade > 1.0);

        let (s1, f1, a1) = eval_dialog_entrance(0.250, true);
        assert!(!a1);
        assert_eq!(s1, 1.0);
        assert_eq!(f1, 1.0);
    }
}
