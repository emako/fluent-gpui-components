//! State-driven Fluent icons. Use stable, unique IDs just like Button.
//!
//!     # use fluent_gpui_components::{AnimatedIconSource, animated_icon, button};
//!     let arrow = animated_icon("branch", AnimatedIconSource::ChevronRightDown).checked(true);
//!     let refresh = button("reload", "Refresh").animated_icon(AnimatedIconSource::Refresh);
//!
//! The eight WinUI visual sources share the same input and scheduling layer as
//! the Gallery copy storyboard and the additional custom symbols.
mod accept;
mod chevrons;
mod copy;
mod custom;
mod lock;
mod navigation;
mod paths;

use crate::icon::font_icon;
use crate::motion::{Easing, FluentAnimator, MotionTween, chevron};
use crate::theme::ActiveFluentTheme;
use gpui::{
    AnyElement, App, ClickEvent, Div, Element, ElementId, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, RenderOnce, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, div, px,
};

pub(crate) use accept::{accept, accept_canvas};
pub(crate) use chevrons::{down_icon, navigation_scale, up_down_icon};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnimatedIconSource {
    Menu,
    Settings,
    Back,
    Find,
    Accept,
    ChevronDown,
    ChevronUpDown,
    ChevronRightDown,
    /// Success feedback only. Use `copy_button` for a clipboard action.
    Copy,
    // Custom Fluent-style extensions.
    Favorite,
    PlayPause,
    Refresh,
    Delete,
    Mute,
    Password,
    /// KeysFlyout padlock. Checked means locked, unchecked means unlocked.
    Lock,
    Theme,
    Download,
}

#[derive(Default)]
struct State {
    source: Option<AnimatedIconSource>,
    press: navigation::Playback,
    checked: bool,
    clicked: Option<f64>,
    toggle: MotionTween,
    chevron: chevron::IconPlayback,
    disclosure: chevrons::Disclosure,
}

/// A standalone interactive icon, or a controlled glyph inside a larger target.
/// Toggle sources own their value until `checked` is supplied by the host.
#[derive(IntoElement)]
pub struct AnimatedIcon {
    id: ElementId,
    source: AnimatedIconSource,
    size: f32,
    color: Option<Hsla>,
    enabled: bool,
    checked: Option<bool>,
    pressed: Option<bool>,
    fallback: Option<SharedString>,
    mirror: bool,
    direction: crate::FlowDirection,
}

pub fn animated_icon(id: impl Into<ElementId>, source: AnimatedIconSource) -> AnimatedIcon {
    AnimatedIcon::new(id, source)
}

impl AnimatedIcon {
    pub fn new(id: impl Into<ElementId>, source: AnimatedIconSource) -> Self {
        Self {
            id: id.into(),
            source,
            size: 16.0,
            color: None,
            enabled: true,
            checked: None,
            pressed: None,
            fallback: None,
            mirror: false,
            direction: Default::default(),
        }
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(1.0);
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn fallback_icon_source(mut self, icon: impl Into<SharedString>) -> Self {
        self.fallback = Some(icon.into());
        self
    }
    pub fn mirrored_when_right_to_left(mut self, enabled: bool) -> Self {
        self.mirror = enabled;
        self
    }
    pub fn flow_direction(mut self, direction: crate::FlowDirection) -> Self {
        self.direction = direction;
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
    /// Supply the host's press state instead of attaching independent input handlers.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Attach feedback to the entire host (including its label). The returned
    /// glyph may be placed anywhere inside the returned button.
    pub fn bind(
        self,
        mut button: Stateful<Div>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Stateful<Div>, AnyElement) {
        let source = self.source;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| State::default());
        let color = self.color.unwrap_or_else(|| {
            let colors = &cx.fluent_theme().colors;
            if self.enabled {
                colors.text_primary
            } else {
                colors.text_disabled
            }
        });
        let glyph = state.update(cx, |s, cx| {
            if s.source != Some(source) {
                *s = State {
                    source: Some(source),
                    ..Default::default()
                };
            }
            self.sample(s, color, window, cx)
        });
        if !self.enabled || self.pressed.is_some() {
            return (button, glyph);
        }
        let input = state.clone();
        let change = move |pressed, w: &mut Window, cx: &mut App| {
            if input.read(cx).press.target() == pressed {
                return;
            }
            input.update(cx, |s, cx| {
                let anim = FluentAnimator::global(cx);
                s.press
                    .change(pressed, anim.now(), source, anim.animations_enabled());
            });
            w.refresh();
        };
        let down = change.clone();
        let up = change.clone();
        let outside = change.clone();
        // The navigation pane consumes mouse-down in the bubble phase.
        button = button
            .capture_any_mouse_down(move |ev, w, cx| {
                if ev.button == MouseButton::Left {
                    down(true, w, cx);
                }
            })
            .capture_any_mouse_up(move |ev, w, cx| {
                if ev.button == MouseButton::Left {
                    up(false, w, cx);
                }
            })
            .on_mouse_up_out(MouseButton::Left, move |_, w, cx| outside(false, w, cx))
            .on_click(move |ev, w, cx| {
                if matches!(ev, ClickEvent::Keyboard(_) | ClickEvent::Touch(_)) {
                    change(true, w, cx);
                    change(false, w, cx);
                }
                state.update(cx, |s, cx| {
                    s.checked = !s.checked;
                    s.clicked = Some(FluentAnimator::global(cx).now());
                });
                if source == AnimatedIconSource::Copy {
                    copy::wake_after_hold(w, cx);
                }
                w.refresh();
            });
        (button, glyph)
    }

    fn sample(&self, s: &mut State, color: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        use AnimatedIconSource::*;
        let animator = FluentAnimator::global(cx);
        let now = animator.now();
        let animate = self.enabled && animator.animations_enabled();
        let mirrored = self.mirror && self.direction == crate::FlowDirection::Rtl;
        if !animate && let Some(glyph) = &self.fallback {
            return font_icon(glyph.clone())
                .size(self.size)
                .color(color)
                .mirror_rtl(self.mirror)
                .flow_direction(self.direction)
                .into_any_element();
        }
        if !self.enabled {
            s.clicked = None;
            s.press = Default::default();
        }
        if let Some(pressed) = self.pressed {
            s.press
                .change(self.enabled && pressed, now, self.source, animate);
        }
        let pressed = s.press.target();
        let checked = self.checked.unwrap_or(s.checked);
        let elapsed = s
            .clicked
            .map_or(f32::INFINITY, |start| ((now - start) * 1000.0) as f32);
        let size = self.size;
        match self.source {
            Menu | Settings | Back | Find | ChevronDown => {
                let pose = s.press.sample(now, self.source, animate);
                if s.press.running() {
                    FluentAnimator::schedule_frame(window, cx);
                }
                if self.source == ChevronDown {
                    let frame = match pose {
                        navigation::Pose::Rest => 0.0,
                        navigation::Pose::Press(f) => f,
                        navigation::Pose::Release(f) => 10.0 + f,
                    };
                    down_icon(chevron::down_bounce_offset(frame), color, size)
                } else {
                    self.source.draw(pose, color, size, mirrored)
                }
            }
            Copy => copy::render(elapsed, size, color, window, cx),
            Lock => {
                let (angle, bounce) = lock::sample(&mut s.toggle, checked, now, animate);
                if s.toggle.active {
                    FluentAnimator::schedule_frame(window, cx);
                }
                lock::draw(angle, bounce, color, size)
            }
            ChevronRightDown => {
                let (angle, offset, running) = s.disclosure.sample(checked, pressed, now, animate);
                if running {
                    FluentAnimator::schedule_frame(window, cx);
                }
                chevrons::arrow(if mirrored { -angle } else { angle }, offset, color, size)
            }
            ChevronUpDown => {
                let state = match (checked, pressed) {
                    (true, true) => chevron::PRESSED_ON,
                    (false, true) => chevron::PRESSED_OFF,
                    (true, false) => chevron::NORMAL_ON,
                    (false, false) => chevron::NORMAL_OFF,
                };
                let (frame, running) = s.chevron.up_down_frame(state, now, animate);
                if running {
                    FluentAnimator::schedule_frame(window, cx);
                }
                up_down_icon(frame, color, size)
            }
            Accept => {
                let (duration, easing) = if checked {
                    (19.0 / 60.0, Easing::Bezier(0.55, 0.0, 0.0, 1.0))
                } else {
                    (4.0 / 60.0, Easing::Linear)
                };
                let (v, running) =
                    s.toggle
                        .update(checked as u8 as f32, duration, now, easing, animate);
                if running {
                    FluentAnimator::schedule_frame(window, cx);
                }
                let (start, end) = if checked { (0.0, v) } else { (1.0 - v, 1.0) };
                accept(size, color, start, end, false)
            }
            source => {
                let (t, running) =
                    custom::progress(source, &mut s.toggle, checked, elapsed, now, animate);
                if running {
                    FluentAnimator::schedule_frame(window, cx);
                }
                custom::draw(source, t, color, size)
            }
        }
    }
}

impl RenderOnce for AnimatedIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let root = div()
            .id(self.id.clone())
            .size(px(self.size))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center();
        let (root, icon) = self.bind(root, window, cx);
        root.child(icon)
    }
}

impl AnimatedIconSource {
    pub(crate) fn bind(
        self,
        button: Stateful<Div>,
        color: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> (Stateful<Div>, AnyElement) {
        let id = Element::id(&button).expect("stateful icon host");
        animated_icon(id, self)
            .color(color)
            .bind(button, window, cx)
    }
    pub(crate) fn button(
        self,
        button: Stateful<Div>,
        color: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let (button, icon) = self.bind(button, color, window, cx);
        button.child(icon)
    }
    pub(crate) fn disabled(self, color: Hsla) -> AnyElement {
        self.draw(navigation::Pose::Rest, color, 16.0, false)
    }
}

pub(crate) fn action_icon(
    button: Stateful<Div>,
    icon: SharedString,
    size: f32,
    color: Hsla,
    enabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, AnyElement) {
    if enabled && matches!(icon.as_ref(), "Copy" | "copy") {
        let id = Element::id(&button).expect("stateful copy button");
        animated_icon(id, AnimatedIconSource::Copy)
            .size(size)
            .color(color)
            .bind(button, window, cx)
    } else {
        (
            button,
            font_icon(icon).size(size).color(color).into_any_element(),
        )
    }
}
