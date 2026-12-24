use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::controls::button::ButtonStyle;
use crate::controls::primitives::control_chrome_layer;
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Pointer,
    Keyboard,
    Hover,
}

struct RepeatSession {
    focus: FocusHandle,
    source: Cell<Option<Press>>,
    generation: Cell<u64>,
    inside: Cell<bool>,
    callback: std::cell::RefCell<Option<ClickCallback>>,
    mode: Cell<crate::ClickMode>,
}
impl RepeatSession {
    fn invoke(&self, w: &mut Window, cx: &mut App) {
        let callback = self.callback.borrow().clone();
        if let Some(cb) = callback {
            cb(w, cx)
        }
    }
    fn cancel(&self, key: u64, window: &mut Window, cx: &mut App) {
        self.generation.set(self.generation.get().wrapping_add(1));
        if self.source.take().is_some() {
            FluentAnimator::set_pressed(key, false, window, cx);
        }
    }
    fn next(&self) -> u64 {
        let next = self.generation.get().wrapping_add(1);
        self.generation.set(next);
        next
    }
}

/// Timer tasks only hold a weak reference. Dropping the rendered element,
/// disabling it or switching focus invalidates every pending tick.
#[derive(Clone)]
struct Repeater {
    key: u64,
    state: Rc<RepeatSession>,
    mode: crate::ClickMode,
    delay: Duration,
    interval: Duration,
}
impl Repeater {
    fn press(&self, source: Press, w: &mut Window, cx: &mut App) {
        if self.state.source.get().is_some() {
            return;
        }
        if source != Press::Hover {
            w.focus(&self.state.focus, cx);
        }
        self.state.source.set(Some(source));
        self.state.inside.set(true);
        FluentAnimator::set_pressed(self.key, true, w, cx);
        if self.mode != crate::ClickMode::Release {
            self.state.invoke(w, cx)
        }
        self.start(w, cx);
    }
    fn start(&self, window: &mut Window, cx: &mut App) {
        if self.state.callback.borrow().is_none() {
            return;
        }
        let token = self.state.next();
        let entry = Rc::downgrade(&self.state);
        let delay = self.delay;
        let interval = self.interval;
        let key = self.key;
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(delay).await;
                loop {
                    let active = cx
                        .update(|w, cx| {
                            let Some(state) = entry.upgrade() else {
                                return false;
                            };
                            if state.generation.get() != token || state.source.get().is_none() {
                                return false;
                            }
                            if (state.source.get() != Some(Press::Hover)
                                && !state.focus.is_focused(w))
                                || !w.is_window_active()
                            {
                                state.cancel(key, w, cx);
                                return false;
                            }
                            state.invoke(w, cx);
                            w.refresh();
                            true
                        })
                        .unwrap_or(false);
                    if !active {
                        break;
                    }
                    cx.background_executor().timer(interval).await;
                }
            })
            .detach();
    }
    fn release(&self, source: Press, w: &mut Window, cx: &mut App) {
        if self.state.source.get() == Some(source) {
            let fire = self.mode == crate::ClickMode::Release
                && (source == Press::Keyboard || self.state.inside.get());
            self.state.cancel(self.key, w, cx);
            if fire {
                self.state.invoke(w, cx)
            }
        }
    }
}

/// WinUI 3 `RepeatButton` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_repeat_button.c`.
/// Fires immediately on pointer down, then repeats after `delay_ms` (default 400ms)
/// every `interval_ms` (default 50ms) while pressed inside the button bounds.
#[derive(IntoElement)]
pub struct RepeatButton {
    id: ElementId,
    click_mode: crate::ClickMode,
    content: Option<gpui::AnyElement>,
    label: SharedString,
    icon: Option<SharedString>,
    style: ButtonStyle,
    command: Option<crate::FluentCommand>,
    enabled: bool,
    delay_ms: u32,
    interval_ms: u32,
    on_click: Option<ClickCallback>,
}

impl RepeatButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            click_mode: crate::ClickMode::Press,
            content: None,
            label: label.into(),
            icon: None,
            style: ButtonStyle::Default,
            command: None,
            enabled: true,
            delay_ms: 400,
            interval_ms: 50,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    pub fn accent(mut self) -> Self {
        self.style = ButtonStyle::Accent;
        self
    }

    pub fn subtle(mut self) -> Self {
        self.style = ButtonStyle::Subtle;
        self
    }

    pub fn click_mode(mut self, mode: crate::ClickMode) -> Self {
        self.click_mode = mode;
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
    pub fn command(mut self, command: crate::FluentCommand) -> Self {
        self.command = Some(command);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn delay_ms(mut self, delay_ms: u32) -> Self {
        self.delay_ms = if delay_ms < 10 { 400 } else { delay_ms };
        self
    }

    pub fn interval_ms(mut self, interval_ms: u32) -> Self {
        self.interval_ms = if interval_ms < 10 { 50 } else { interval_ms };
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RepeatButton {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(cmd) = self.command {
            self.enabled &= cmd.can_execute(cx);
            let original = self.on_click.take();
            self.on_click = Some(Rc::new(move |w, cx| {
                if cmd.execute(w, cx)
                    && let Some(cb) = &original
                {
                    cb(w, cx)
                }
            }));
        }
        let key = anim_key(&self.id);
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let pressed = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| c.pressed)
            .unwrap_or(false);
        let st = FluentAnimator::step_control_states(key, self.enabled, false, false, window, cx);

        let is_accent = self.style == ButtonStyle::Accent;
        let is_subtle = self.style == ButtonStyle::Subtle;
        let bg = if !self.enabled {
            if is_accent {
                colors.accent_disabled
            } else if is_subtle {
                gpui::transparent_black()
            } else {
                colors.ctrl_fill_disabled
            }
        } else if is_accent {
            lerp_color(
                lerp_color(colors.accent_default, colors.accent_secondary, st.hover),
                colors.accent_tertiary,
                st.press,
            )
        } else if is_subtle {
            lerp_color(
                lerp_color(
                    gpui::transparent_black(),
                    colors.subtle_fill_secondary,
                    st.hover,
                ),
                colors.subtle_fill_tertiary,
                st.press,
            )
        } else {
            lerp_color(
                lerp_color(
                    colors.ctrl_fill_default,
                    colors.ctrl_fill_secondary,
                    st.hover,
                ),
                colors.ctrl_fill_tertiary,
                st.press,
            )
        };
        let fg = if !self.enabled {
            if is_accent {
                colors.text_on_accent_disabled
            } else {
                colors.text_disabled
            }
        } else if is_accent {
            if pressed {
                colors.text_on_accent_secondary
            } else {
                colors.text_on_accent_primary
            }
        } else if pressed {
            colors.text_secondary
        } else {
            colors.text_primary
        };

        let use_elevation = self.enabled && !is_subtle && !pressed;
        let flat_stroke = if is_subtle || (is_accent && !self.enabled) || (is_accent && pressed) {
            gpui::transparent_black()
        } else {
            colors.ctrl_stroke_default
        };

        let mut el = div()
            .id(self.id)
            .relative()
            .min_h(px(32.0))
            .px(px(metrics::BTN_PAD_LEFT))
            .pt(px(metrics::BTN_PAD_TOP))
            .pb(px(metrics::BTN_PAD_BOTTOM))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(metrics::BTN_CONTENT_GAP))
            .text_size(px(metrics::FONT_SIZE_DEFAULT))
            .text_color(fg)
            .flex_shrink_0()
            .child(control_chrome_layer(
                bg,
                flat_stroke,
                metrics::CORNER_RADIUS,
                use_elevation,
                is_accent,
                is_dark,
                colors,
            ));

        el = el.role(gpui::Role::Button);
        if !self.label.is_empty() {
            el = el.aria_label(self.label.clone());
        }
        if self.enabled {
            let state = window.with_global_id(("repeat", key).into(), |id, w| {
                w.with_element_state(id, |old: Option<Rc<RepeatSession>>, w| {
                    let state = old.unwrap_or_else(|| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                        Rc::new(RepeatSession {
                            focus: cx.focus_handle().tab_stop(true),
                            source: Cell::new(None),
                            generation: Cell::new(0),
                            inside: Cell::new(false),
                            callback: Default::default(),
                            mode: Cell::new(self.click_mode),
                        })
                    });
                    (state.clone(), state)
                })
            });
            state.callback.replace(self.on_click);
            if state.mode.replace(self.click_mode) != self.click_mode
                || (state.source.get() != Some(Press::Hover) && !state.focus.is_focused(window))
                || !window.is_window_active()
            {
                state.cancel(key, window, cx);
            }
            let mode = self.click_mode;
            let repeat = Repeater {
                mode,
                key,
                state: state.clone(),
                delay: Duration::from_millis(self.delay_ms.into()),
                interval: Duration::from_millis(self.interval_ms.into()),
            };
            let accessible = state.clone();
            let down = repeat.clone();
            let up = repeat.clone();
            let hover = repeat.clone();
            let press = repeat.clone();
            let release = repeat.clone();
            el = crate::controls::interaction::focus_target(
                el,
                key,
                Some(state.focus.clone()),
                window,
                cx,
            )
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| {
                accessible.invoke(w, cx)
            })
            .on_key_down(move |ev, w, cx| {
                if mode != crate::ClickMode::Hover
                    && !ev.keystroke.modifiers.modified()
                    && matches!(ev.keystroke.key.as_str(), "space" | "enter")
                {
                    if !ev.is_held {
                        down.press(Press::Keyboard, w, cx);
                    }
                    cx.stop_propagation();
                }
            })
            .on_key_up(move |ev, w, cx| {
                if mode != crate::ClickMode::Hover
                    && matches!(ev.keystroke.key.as_str(), "space" | "enter")
                {
                    up.release(Press::Keyboard, w, cx);
                    cx.stop_propagation();
                }
            })
            .on_hover(move |inside, w, cx| {
                FluentAnimator::set_hovered(key, *inside, w, cx);
                if mode == crate::ClickMode::Hover {
                    if *inside {
                        hover.press(Press::Hover, w, cx)
                    } else {
                        hover.release(Press::Hover, w, cx)
                    }
                } else if state.inside.replace(*inside) != *inside
                    && state.source.get() == Some(Press::Pointer)
                {
                    if *inside {
                        hover.start(w, cx);
                    } else {
                        state.next();
                    }
                }
            })
            .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                if mode != crate::ClickMode::Hover {
                    press.press(Press::Pointer, w, cx)
                }
            })
            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                release.release(Press::Pointer, w, cx)
            })
            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                repeat.state.inside.set(false);
                repeat.release(Press::Pointer, w, cx)
            });
        } else {
            el = el.a11y_synthetic_children(|t| t.parent_node().set_disabled())
        }

        if let Some(icon) = self.icon {
            el = el.child(font_icon(icon).size(16.0).color(fg));
        }
        el.child(
            self.content
                .unwrap_or_else(|| self.label.into_any_element()),
        )
    }
}

pub fn repeat_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> RepeatButton {
    RepeatButton::new(id, label)
}
