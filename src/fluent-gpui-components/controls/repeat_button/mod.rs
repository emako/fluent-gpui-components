use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, Global, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::controls::button::ButtonStyle;
use crate::controls::primitives::control_chrome_layer;
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
struct RepeatEntry {
    generation: u64,
    active: bool,
    inside: bool,
}

#[derive(Default)]
struct RepeatButtonStore {
    entries: HashMap<u64, RepeatEntry>,
}

impl Global for RepeatButtonStore {}

impl RepeatButtonStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }
}

fn spawn_repeat_loop(
    key: u64,
    token: u64,
    delay_ms: u32,
    interval_ms: u32,
    cb: ClickCallback,
    window: &mut Window,
    cx: &mut App,
) {
    let delay = Duration::from_millis(delay_ms.max(10) as u64);
    let interval = Duration::from_millis(interval_ms.max(10) as u64);
    window
        .spawn(cx, async move |async_cx| {
            async_cx.background_executor().timer(delay).await;
            loop {
                let keep_going = async_cx
                    .update(|window, cx| {
                        let store = RepeatButtonStore::ensure(cx);
                        let Some(entry) = store.entries.get(&key) else {
                            return false;
                        };
                        if !entry.active || entry.generation != token {
                            return false;
                        }
                        let should_fire = entry.inside;
                        if should_fire {
                            cb(window, cx);
                            window.refresh();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
                async_cx.background_executor().timer(interval).await;
            }
        })
        .detach();
}

/// WinUI 3 `RepeatButton` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_repeat_button.c`.
/// Fires immediately on pointer down, then repeats after `delay_ms` (default 400ms)
/// every `interval_ms` (default 50ms) while pressed inside the button bounds.
#[derive(IntoElement)]
pub struct RepeatButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    style: ButtonStyle,
    enabled: bool,
    delay_ms: u32,
    interval_ms: u32,
    on_click: Option<ClickCallback>,
}

impl RepeatButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            style: ButtonStyle::Default,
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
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

        if self.enabled {
            let delay_ms = self.delay_ms;
            let interval_ms = self.interval_ms;
            let cb_down = self.on_click.clone();
            let cb_hover = self.on_click.clone();
            el = el
                .on_hover(move |h, w, cx| {
                    FluentAnimator::set_hovered(key, *h, w, cx);
                    let restart = {
                        let store = RepeatButtonStore::ensure(cx);
                        let entry = store.entries.entry(key).or_default();
                        if !entry.active {
                            entry.inside = *h;
                            None
                        } else if !*h {
                            entry.inside = false;
                            entry.generation = entry.generation.wrapping_add(1);
                            None
                        } else if !entry.inside {
                            entry.inside = true;
                            entry.generation = entry.generation.wrapping_add(1);
                            Some(entry.generation)
                        } else {
                            None
                        }
                    };
                    if let (Some(token), Some(cb)) = (restart, cb_hover.clone()) {
                        spawn_repeat_loop(key, token, delay_ms, interval_ms, cb, w, cx);
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                    let token = {
                        let store = RepeatButtonStore::ensure(cx);
                        let entry = store.entries.entry(key).or_default();
                        entry.generation = entry.generation.wrapping_add(1);
                        entry.active = true;
                        entry.inside = true;
                        entry.generation
                    };
                    if let Some(cb) = cb_down.clone() {
                        cb(w, cx);
                        spawn_repeat_loop(key, token, delay_ms, interval_ms, cb, w, cx);
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                    let store = RepeatButtonStore::ensure(cx);
                    if let Some(entry) = store.entries.get_mut(&key) {
                        entry.active = false;
                        entry.inside = false;
                        entry.generation = entry.generation.wrapping_add(1);
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                    let store = RepeatButtonStore::ensure(cx);
                    if let Some(entry) = store.entries.get_mut(&key) {
                        entry.active = false;
                        entry.inside = false;
                        entry.generation = entry.generation.wrapping_add(1);
                    }
                });
        }

        if let Some(icon) = self.icon {
            el = el.child(font_icon(icon).size(16.0).color(fg));
        }
        el.child(self.label)
    }
}

pub fn repeat_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> RepeatButton {
    RepeatButton::new(id, label)
}
