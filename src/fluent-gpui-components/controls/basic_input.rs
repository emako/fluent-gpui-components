use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, DispatchPhase, ElementId, Entity, FocusHandle, Focusable, FontWeight, Global,
    HitboxBehavior, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, RenderOnce,
    ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window, anchored, canvas,
    deferred, div, hsla, point, px,
};

use crate::controls::layout::{scroll_bar, scroll_event_delta};
use crate::controls::menus::{MenuFlyout, MenuFlyoutEntry};
use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_combo_centered_layout,
    compute_popup_position, control_chrome_layer, eval_popup_menu_frame_directed,
    eval_popup_split_frame, step_popup_open_progress, textbox_chrome_layer,
};
use crate::controls::text_input::TextInputState;
use crate::icon::{font_icon, icon_optical_size, resolve_icon};
use crate::motion::{
    ANIM_FAST_SECS, Easing, FluentAnimator, anim_key, clamp01, ease_out_quad, lerp_color, lerpf,
};
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type FloatCallback = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type RangeCallback = Rc<dyn Fn(f32, f32, &mut Window, &mut App)>;
type ColorCallback = Rc<dyn Fn(Hsla, &mut Window, &mut App)>;

/// Button visual style matching `oxent::ButtonStyle` / `flux_button_record.c`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    #[default]
    Default,
    Accent,
    Subtle,
}

/// WinUI 3 `Button` with 83ms linear-sRGB fill tween (`flux_rec_tweenfill`).
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    style: ButtonStyle,
    enabled: bool,
    width: Option<f32>,
    height: Option<f32>,
    full_width: bool,
    /// Idle ink follows title-bar caption buttons while the window is inactive.
    dim_when_window_inactive: bool,
    on_click: Option<ClickCallback>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            style: ButtonStyle::Default,
            enabled: true,
            width: None,
            height: None,
            full_width: false,
            dim_when_window_inactive: false,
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

    /// Idle label and icon use caption ink (`text_tertiary`) while the window is inactive.
    /// Hover and press keep their usual colors, matching title-bar caption buttons.
    pub fn dim_when_window_inactive(mut self, dim: bool) -> Self {
        self.dim_when_window_inactive = dim;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub fn full_width(mut self, full: bool) -> Self {
        self.full_width = full;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let (hovered, pressed) = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| (c.hovered, c.pressed))
            .unwrap_or((false, false));

        let is_accent = self.style == ButtonStyle::Accent;
        let is_subtle = self.style == ButtonStyle::Subtle;
        let use_elevation = self.enabled && !pressed && !is_subtle;
        let inactive_idle = self.dim_when_window_inactive && !window.is_window_active();

        let (target_bg, flat_stroke, mut fg) = if !self.enabled {
            match self.style {
                ButtonStyle::Accent => (
                    colors.accent_disabled,
                    gpui::transparent_black(),
                    colors.text_on_accent_disabled,
                ),
                ButtonStyle::Subtle => (
                    gpui::transparent_black(),
                    gpui::transparent_black(),
                    colors.text_disabled,
                ),
                ButtonStyle::Default => (
                    colors.ctrl_fill_disabled,
                    colors.ctrl_stroke_default,
                    colors.text_disabled,
                ),
            }
        } else {
            match self.style {
                ButtonStyle::Accent => {
                    if pressed {
                        (
                            colors.accent_tertiary,
                            gpui::transparent_black(),
                            colors.text_on_accent_secondary,
                        )
                    } else if hovered {
                        (
                            colors.accent_secondary,
                            gpui::transparent_black(),
                            colors.text_on_accent_primary,
                        )
                    } else {
                        (
                            colors.accent_default,
                            gpui::transparent_black(),
                            colors.text_on_accent_primary,
                        )
                    }
                }
                ButtonStyle::Subtle => {
                    if pressed {
                        (
                            colors.subtle_fill_tertiary,
                            gpui::transparent_black(),
                            colors.text_secondary,
                        )
                    } else if hovered {
                        (
                            colors.subtle_fill_secondary,
                            gpui::transparent_black(),
                            colors.text_primary,
                        )
                    } else {
                        (
                            gpui::transparent_black(),
                            gpui::transparent_black(),
                            if inactive_idle {
                                colors.text_tertiary
                            } else {
                                colors.text_primary
                            },
                        )
                    }
                }
                ButtonStyle::Default => {
                    if pressed {
                        (
                            colors.ctrl_fill_tertiary,
                            colors.ctrl_stroke_default,
                            colors.text_secondary,
                        )
                    } else if hovered {
                        (
                            colors.ctrl_fill_secondary,
                            colors.ctrl_stroke_default,
                            colors.text_primary,
                        )
                    } else {
                        (
                            colors.ctrl_fill_default,
                            colors.ctrl_stroke_default,
                            if inactive_idle {
                                colors.text_tertiary
                            } else {
                                colors.text_primary
                            },
                        )
                    }
                }
            }
        };

        if self.dim_when_window_inactive {
            fg = FluentAnimator::step_color(
                button_ink_key(&self.id),
                fg,
                ANIM_FAST_SECS,
                Easing::OutCubic,
                window,
                cx,
            );
        }

        // Exact 83ms linear-sRGB fill transition (`flux_rec_tweenfill`)
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);

        let mut el = div()
            .id(self.id)
            .relative()
            .min_h(px(32.0))
            .px(px(metrics::BTN_PAD_LEFT))
            .py(px(metrics::BTN_PAD_TOP))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(metrics::BTN_CONTENT_GAP))
            .text_size(px(metrics::FONT_SIZE_DEFAULT))
            .text_color(fg)
            .flex_shrink_0();

        if is_subtle {
            el = el.bg(bg);
        } else {
            el = el.child(control_chrome_layer(
                bg,
                flat_stroke,
                metrics::CORNER_RADIUS,
                use_elevation,
                is_accent,
                is_dark,
                colors,
            ));
        }
        if let Some(w) = self.width {
            el = el.w(px(w));
        } else if self.full_width {
            el = el.w_full();
        }
        if let Some(h) = self.height {
            el = el.h(px(h)).min_h(px(h));
        }

        if self.enabled {
            el = el
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                });
            if let Some(cb) = self.on_click {
                el = el.on_click(move |_, w, cx| cb(w, cx));
            }
        }

        if let Some(icon) = self.icon {
            el = el.child(font_icon(icon).size(16.0).color(fg));
        }
        if !self.label.is_empty() {
            el = el.child(self.label);
        }
        el
    }
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id, label)
}

fn button_ink_key(id: &ElementId) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    "ink".hash(&mut hasher);
    hasher.finish()
}

pub fn icon_button(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Button {
    Button::new(id, "").icon(icon)
}

/// WinUI 3 `ToggleButton` (smoothly crossfades to Accent style when checked).
#[derive(IntoElement)]
pub struct ToggleButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    checked: bool,
    enabled: bool,
    on_change: Option<BoolCallback>,
}

impl ToggleButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            checked: false,
            enabled: true,
            on_change: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ToggleButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let next = !self.checked;
        let on_change = self.on_change;
        let mut btn = Button::new(self.id, self.label)
            .style(if self.checked {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .enabled(self.enabled);
        if let Some(icon) = self.icon {
            btn = btn.icon(icon);
        }
        if let Some(cb) = on_change {
            btn = btn.on_click(move |w, cx| cb(next, w, cx));
        }
        btn
    }
}

pub fn toggle_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ToggleButton {
    ToggleButton::new(id, label)
}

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

/// WinUI 3 `HyperlinkButton` ported 1-to-1 from `flux_control_record.c::flux_link_record`
/// and `flux_hyperlink_action.c`.
#[derive(IntoElement)]
pub struct HyperlinkButton {
    id: ElementId,
    label: SharedString,
    url: Option<SharedString>,
    enabled: bool,
    on_click: Option<ClickCallback>,
}

impl HyperlinkButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: None,
            enabled: true,
            on_click: None,
        }
    }

    pub fn url(mut self, url: impl Into<SharedString>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for HyperlinkButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let st = FluentAnimator::step_control_states(key, self.enabled, false, false, window, cx);
        let bg = if self.enabled {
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
            gpui::transparent_black()
        };
        let fg = if !self.enabled {
            colors.text_disabled
        } else {
            lerp_color(
                lerp_color(colors.accent_default, colors.accent_secondary, st.hover),
                colors.accent_tertiary,
                st.press,
            )
        };

        let mut el = div()
            .id(self.id)
            .min_h(px(32.0))
            .px(px(metrics::BTN_PAD_LEFT))
            .pt(px(metrics::BTN_PAD_TOP))
            .pb(px(metrics::BTN_PAD_BOTTOM))
            .rounded(px(metrics::CORNER_RADIUS))
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(metrics::FONT_SIZE_DEFAULT))
            .text_color(fg)
            .flex_shrink_0();

        if self.enabled {
            let url = self.url.clone();
            let on_click = self.on_click;
            el = el
                .cursor_pointer()
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_click(move |_, w, cx| {
                    if let Some(ref u) = url {
                        if !u.is_empty() {
                            cx.open_url(u.as_ref());
                        }
                    }
                    if let Some(ref cb) = on_click {
                        cb(w, cx);
                    }
                });
        }
        let mut label_el = div().child(self.label);
        if self.enabled {
            label_el = label_el.underline();
        }
        el.child(label_el)
    }
}

pub fn hyperlink_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> HyperlinkButton {
    HyperlinkButton::new(id, label)
}

#[derive(Default)]
struct DropDownMenuStore {
    open: HashMap<u64, bool>,
}

impl Global for DropDownMenuStore {}

impl DropDownMenuStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn is_open(key: u64, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|s| s.open.get(&key).copied())
            .unwrap_or(false)
    }

    fn set_open(key: u64, open: bool, cx: &mut App) {
        Self::ensure(cx).open.insert(key, open);
    }
}

/// WinUI 3 `DropDownButton` ported 1-to-1 from `flux_button_record.c::flux_rec_build_dropdown`
/// and `flux_host_menu.c`, with animated down-chevron bounce and optional integrated `MenuFlyout`.
#[derive(IntoElement)]
pub struct DropDownButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    enabled: bool,
    on_click: Option<ClickCallback>,
    menu_entries: Option<Vec<MenuFlyoutEntry>>,
    on_select: Option<IndexCallback>,
}

impl DropDownButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            enabled: true,
            on_click: None,
            menu_entries: None,
            on_select: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Attach an integrated `MenuFlyout` that opens beneath the button with exact C
    /// `flux_host_menu.c` placement (`PopupPlacement::Bottom`) and 250ms menu reveal.
    pub fn menu(
        mut self,
        entries: Vec<MenuFlyoutEntry>,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu_entries = Some(entries);
        self.on_select = Some(Rc::new(on_select));
        self
    }
}

impl RenderOnce for DropDownButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let pressed = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| c.pressed)
            .unwrap_or(false);
        let st = FluentAnimator::step_control_states(key, self.enabled, false, false, window, cx);
        let bounce_y = FluentAnimator::step_down_chevron(key, self.enabled, window, cx);

        let bg = if !self.enabled {
            colors.ctrl_fill_disabled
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
            colors.text_disabled
        } else if pressed {
            colors.text_secondary
        } else {
            colors.text_primary
        };
        let chev_color = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let use_elevation = self.enabled && !pressed;
        let has_menu = self.menu_entries.is_some();

        let mut btn = div()
            .id(self.id)
            .relative()
            .min_h(px(32.0))
            .px(px(metrics::BTN_PAD_LEFT))
            .pt(px(metrics::BTN_PAD_TOP))
            .pb(px(metrics::BTN_PAD_BOTTOM))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .gap(px(metrics::BTN_CONTENT_GAP))
            .text_size(px(metrics::FONT_SIZE_DEFAULT))
            .text_color(fg)
            .flex_shrink_0()
            .child(control_chrome_layer(
                bg,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                use_elevation,
                false,
                is_dark,
                colors,
            ));

        if has_menu {
            btn = btn.child(anchor_bounds_tracker(key));
        }

        if self.enabled {
            let on_click = self.on_click;
            btn = btn
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_click(move |_, w, cx| {
                    if has_menu {
                        let next = !DropDownMenuStore::is_open(key, cx);
                        DropDownMenuStore::set_open(key, next, cx);
                        w.refresh();
                    }
                    if let Some(ref cb) = on_click {
                        cb(w, cx);
                    }
                });
        }
        if let Some(icon) = self.icon {
            btn = btn.child(font_icon(icon).size(16.0).color(fg));
        }
        btn = btn.child(self.label).child(
            div()
                .relative()
                .top(px(bounce_y))
                .w(px(12.0))
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon("ChevronDown").size(10.0).color(chev_color)),
        );

        let Some(entries) = self.menu_entries else {
            return btn.into_any_element();
        };

        let is_open = self.enabled && DropDownMenuStore::is_open(key, cx);
        let fly_id = ElementId::Name(format!("{id_str}-flyout").into());
        let fly_key = anim_key(&fly_id);
        let popup_anim =
            step_popup_open_progress(fly_key, is_open, PopupAnimStyle::Menu, window, cx);

        let mut wrap = div().relative().flex().items_center().child(btn);
        if let Some((eased, _)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let fly_w = MenuFlyout::measured_width(&entries);
                let fly_h = MenuFlyout::estimated_height(&entries);
                let pos = compute_popup_position(
                    anchor,
                    fly_w,
                    fly_h,
                    PopupPlacement::Bottom,
                    window.viewport_size(),
                );
                let upward = pos.final_placement.is_top();
                let reveal = eval_popup_menu_frame_directed(fly_h, eased, upward);
                let draw_y = if upward && eased < 0.999 {
                    pos.y + (fly_h - reveal.visible_h)
                } else {
                    pos.y
                };
                let on_select = self.on_select;
                let mut mf = MenuFlyout::new(fly_id, entries)
                    .width(fly_w)
                    .upward(upward)
                    .progress(eased);
                if let Some(cb) = on_select {
                    mf = mf.on_select(move |idx, w, cx| {
                        DropDownMenuStore::set_open(key, false, cx);
                        cb(idx, w, cx);
                        w.refresh();
                    });
                }
                let popup_wrap = div()
                    .on_mouse_down_out(move |ev, w, cx| {
                        if anchor.contains(&ev.position) {
                            return;
                        }
                        DropDownMenuStore::set_open(key, false, cx);
                        w.refresh();
                    })
                    .child(mf);
                wrap = wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(pos.x), px(draw_y)))
                            .snap_to_window()
                            .child(popup_wrap),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }
        wrap.into_any_element()
    }
}

pub fn dropdown_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> DropDownButton {
    DropDownButton::new(id, label)
}

/// WinUI 3 `SplitButton` / `ToggleSplitButton` with smooth checked color crossfade & chevron bounce.
#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    swatch: Option<Hsla>,
    checked: bool,
    enabled: bool,
    on_primary: Option<ClickCallback>,
    on_secondary: Option<ClickCallback>,
}

impl SplitButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            swatch: None,
            checked: false,
            enabled: true,
            on_primary: None,
            on_secondary: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn swatch(mut self, color: Hsla) -> Self {
        self.swatch = Some(color);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_primary(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_primary = Some(Rc::new(f));
        self
    }

    pub fn on_secondary(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_secondary = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for SplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let sec_id = ElementId::Name(format!("{id_str}-secondary").into());
        let sec_key = anim_key(&sec_id);

        let bounce_y = FluentAnimator::step_down_chevron(sec_key, self.enabled, window, cx);
        let target_bg = if !self.enabled {
            colors.ctrl_fill_disabled
        } else if self.checked {
            colors.accent_default
        } else {
            colors.ctrl_fill_default
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);

        let (bg_hover, bg_active, border, sep, fg) = if !self.enabled {
            (
                colors.ctrl_fill_disabled,
                colors.ctrl_fill_disabled,
                colors.ctrl_stroke_default,
                colors.ctrl_stroke_default,
                colors.text_disabled,
            )
        } else if self.checked {
            (
                colors.accent_secondary,
                colors.accent_tertiary,
                colors.ctrl_stroke_on_accent_default,
                colors.ctrl_stroke_on_accent_default,
                colors.text_on_accent_primary,
            )
        } else {
            (
                colors.ctrl_fill_secondary,
                colors.ctrl_fill_tertiary,
                colors.ctrl_stroke_default,
                colors.ctrl_stroke_default,
                colors.text_primary,
            )
        };

        let mut primary = div()
            .id(ElementId::Name(format!("{id_str}-primary").into()))
            .h_full()
            .px(px(11.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .text_color(fg);
        if self.enabled {
            primary = primary
                .hover(move |s| s.bg(bg_hover))
                .active(move |s| s.bg(bg_active));
            if let Some(cb) = self.on_primary {
                primary = primary.on_click(move |_, w, cx| cb(w, cx));
            }
        }
        if let Some(swatch) = self.swatch {
            primary = primary.child(
                div()
                    .size(px(16.0))
                    .rounded(px(3.0))
                    .bg(swatch)
                    .border_1()
                    .border_color(colors.ctrl_stroke_default),
            );
        }
        if let Some(icon) = self.icon {
            primary = primary.child(font_icon(icon).size(16.0).color(fg));
        }
        if !self.label.is_empty() {
            primary = primary.child(self.label);
        }

        let mut secondary = div()
            .id(sec_id)
            .h_full()
            .w(px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .top(px(bounce_y))
                    .child(font_icon("ChevronDown").size(12.0).color(fg)),
            );
        if self.enabled {
            secondary = secondary
                .hover(move |s| s.bg(bg_hover))
                .active(move |s| s.bg(bg_active))
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(sec_key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(sec_key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(sec_key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(sec_key, false, w, cx);
                });
            if let Some(cb) = self.on_secondary {
                secondary = secondary.on_click(move |_, w, cx| cb(w, cx));
            }
        }

        div()
            .id(self.id)
            .h(px(32.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .bg(bg)
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(primary)
            .child(div().w(px(1.0)).h_full().bg(sep))
            .child(secondary)
    }
}

pub fn split_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> SplitButton {
    SplitButton::new(id, label)
}

pub fn toggle_split_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> SplitButton {
    SplitButton::new(id, label)
}

/// Three-state CheckBox value matching `FluxCheckState` / `oxent::CheckState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    #[default]
    Unchecked,
    Checked,
    Indeterminate,
}

impl CheckState {
    pub fn from_bool(v: bool) -> Self {
        if v {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        }
    }

    pub fn is_checked(self) -> bool {
        matches!(self, CheckState::Checked)
    }
}

/// WinUI 3 `CheckBox` with exact C animation fidelity from `flux_toggle_record.c`:
/// - Linear-sRGB box fill & border tween
/// - Exact 3-point checkmark vector stroke trim animation (`19/60s` draw-on `(0.55, 0, 0, 1)`,
///   `4/60s` erase-off `(0.167, 0.167, 0.833, 0.833)`) painted via GPUI `canvas` + `PathBuilder`.
#[derive(IntoElement)]
pub struct CheckBox {
    id: ElementId,
    label: SharedString,
    state: CheckState,
    three_state: bool,
    enabled: bool,
    on_change: Option<Rc<dyn Fn(CheckState, &mut Window, &mut App)>>,
}

impl CheckBox {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            state: CheckState::Unchecked,
            three_state: false,
            enabled: true,
            on_change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.state = CheckState::from_bool(checked);
        self
    }

    pub fn state(mut self, state: CheckState) -> Self {
        self.state = state;
        self
    }

    pub fn three_state(mut self, three: bool) -> Self {
        self.three_state = three;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |st, w, cx| f(st.is_checked(), w, cx)));
        self
    }

    pub fn on_state_change(
        mut self,
        f: impl Fn(CheckState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CheckBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let filled = self.state != CheckState::Unchecked;

        let st = FluentAnimator::step_control_states(key, self.enabled, false, filled, window, cx);
        let (trim_from, trim_to) =
            FluentAnimator::step_check_trim(key, self.state == CheckState::Checked, window, cx);

        let (box_bg, box_border, glyph_fg) = if !self.enabled {
            if filled {
                (
                    colors.accent_disabled,
                    colors.ctrl_strong_stroke_disabled,
                    colors.text_on_accent_disabled,
                )
            } else {
                (
                    colors.ctrl_alt_fill_disabled,
                    colors.ctrl_strong_stroke_disabled,
                    colors.text_on_accent_disabled,
                )
            }
        } else {
            let off_bg = lerp_color(
                lerp_color(
                    colors.ctrl_alt_fill_secondary,
                    colors.ctrl_alt_fill_tertiary,
                    st.hover,
                ),
                colors.ctrl_alt_fill_quarternary,
                st.press,
            );
            let on_bg = lerp_color(
                lerp_color(colors.accent_default, colors.accent_secondary, st.hover),
                colors.accent_tertiary,
                st.press,
            );
            let fill = lerp_color(off_bg, on_bg, st.check);
            let off_stroke = lerp_color(
                colors.ctrl_strong_stroke_default,
                colors.ctrl_strong_stroke_disabled,
                st.press,
            );
            let stroke = lerp_color(off_stroke, on_bg, st.check);
            let glyph = lerp_color(
                colors.text_on_accent_primary,
                colors.text_on_accent_secondary,
                st.press,
            );
            (fill, stroke, glyph)
        };

        let label_fg = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };

        let next = if self.three_state {
            match self.state {
                CheckState::Unchecked => CheckState::Checked,
                CheckState::Checked => CheckState::Indeterminate,
                CheckState::Indeterminate => CheckState::Unchecked,
            }
        } else if self.state == CheckState::Checked {
            CheckState::Unchecked
        } else {
            CheckState::Checked
        };

        let is_indet = self.state == CheckState::Indeterminate;
        let check_canvas = canvas(
            |_bounds, _w, _cx| (),
            move |bounds, _, window, _cx| {
                let bx = f32::from(bounds.origin.x);
                let by = f32::from(bounds.origin.y);
                let sz = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
                let check_map = |v: f32, origin: f32| -> f32 {
                    let c = (v * 0.7 + origin - 24.0) * 1.05 + 24.0;
                    c * sz / 48.0
                };
                let stroke_w = 4.0 * 0.7 * 1.05 * sz / 48.0;

                if is_indet {
                    let y = by + check_map(-0.125, 24.0);
                    let mut pb = PathBuilder::stroke(px(stroke_w));
                    pb.move_to(point(px(bx + check_map(-11.75, 24.0)), px(y)));
                    pb.line_to(point(px(bx + check_map(11.875, 24.0)), px(y)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, glyph_fg);
                    }
                    return;
                }

                if trim_to <= trim_from + 0.001 {
                    return;
                }
                const PTS: [(f32, f32); 3] = [(-15.172, 0.016), (-5.0, 10.188), (15.337, -10.337)];
                let x = [
                    bx + check_map(PTS[0].0, 24.0),
                    bx + check_map(PTS[1].0, 24.0),
                    bx + check_map(PTS[2].0, 24.0),
                ];
                let y = [
                    by + check_map(PTS[0].1, 23.0) + 1.0,
                    by + check_map(PTS[1].1, 23.0) + 1.0,
                    by + check_map(PTS[2].1, 23.0) + 1.0,
                ];
                let l0 = (x[1] - x[0]).hypot(y[1] - y[0]);
                let l1 = (x[2] - x[1]).hypot(y[2] - y[1]);
                let total = l0 + l1;
                let s0 = trim_from * total;
                let s1 = trim_to * total;
                let starts = [0.0, l0];
                let lengths = [l0, l1];

                for seg in 0..2 {
                    let base = starts[seg];
                    let len = lengths[seg].max(1e-4);
                    let a = clamp01((s0 - base) / len);
                    let e = clamp01((s1 - base) / len);
                    if e <= a {
                        continue;
                    }
                    let ax = lerpf(x[seg], x[seg + 1], a);
                    let ay = lerpf(y[seg], y[seg + 1], a);
                    let ex = lerpf(x[seg], x[seg + 1], e);
                    let ey = lerpf(y[seg], y[seg + 1], e);
                    let mut pb = PathBuilder::stroke(px(stroke_w));
                    pb.move_to(point(px(ax), px(ay)));
                    pb.line_to(point(px(ex), px(ey)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, glyph_fg);
                    }
                }
            },
        )
        .size(px(metrics::CHECKBOX_SIZE));

        let box_el = div()
            .size(px(metrics::CHECKBOX_SIZE))
            .rounded(px(metrics::CHECKBOX_CORNER))
            .bg(box_bg)
            .border_1()
            .border_color(box_border)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(check_canvas);

        let mut root = div()
            .id(self.id)
            .min_h(px(32.0))
            .flex()
            .items_center()
            .gap(px(metrics::CHECKBOX_GAP))
            .child(box_el);

        if !self.label.is_empty() {
            root = root.child(
                div()
                    .text_size(px(14.0))
                    .text_color(label_fg)
                    .child(self.label),
            );
        }

        if self.enabled {
            root = root
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                });
            if let Some(cb) = self.on_change {
                root = root.on_click(move |_, w, cx| cb(next, w, cx));
            }
        }
        root
    }
}

pub fn checkbox(id: impl Into<ElementId>, label: impl Into<SharedString>) -> CheckBox {
    CheckBox::new(id, label)
}

/// WinUI 3 `RadioButton` with exact `flux_toggle_record.c` animation:
/// - Inner dot scales via `ease_out_quad(anim.check)`
/// - Hover grows dot radius `6 -> 7`, press shrinks `7 -> 5`
/// - Unchecked press displays press preview dot (`10px * anim.press`).
#[derive(IntoElement)]
pub struct RadioButton {
    id: ElementId,
    label: SharedString,
    checked: bool,
    enabled: bool,
    on_select: Option<ClickCallback>,
}

impl RadioButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked: false,
            enabled: true,
            on_select: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RadioButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let st =
            FluentAnimator::step_control_states(key, self.enabled, false, self.checked, window, cx);

        let (outer_bg, outer_border, dot_color) = if !self.enabled {
            if self.checked {
                (
                    colors.accent_disabled,
                    colors.accent_disabled,
                    colors.text_on_accent_disabled,
                )
            } else {
                (
                    colors.ctrl_alt_fill_disabled,
                    colors.ctrl_strong_stroke_disabled,
                    gpui::transparent_black(),
                )
            }
        } else {
            let off_bg = lerp_color(
                lerp_color(
                    colors.ctrl_alt_fill_secondary,
                    colors.ctrl_alt_fill_tertiary,
                    st.hover,
                ),
                colors.ctrl_alt_fill_quarternary,
                st.press,
            );
            let on_bg = lerp_color(
                lerp_color(colors.accent_default, colors.accent_secondary, st.hover),
                colors.accent_tertiary,
                st.press,
            );
            let fill = lerp_color(off_bg, on_bg, st.check);
            let off_stroke = lerp_color(
                colors.ctrl_strong_stroke_default,
                colors.ctrl_strong_stroke_disabled,
                st.press,
            );
            let stroke = lerp_color(off_stroke, on_bg, st.check);
            (fill, stroke, colors.text_on_accent_primary)
        };

        // Exact `radio_glyph_size` from `flux_toggle_record.c`
        let radius = lerpf(lerpf(6.0, 7.0, st.hover), 5.0, st.press);
        let checked_d = radius * 2.0 * ease_out_quad(st.check);
        let preview_d = if !self.checked && self.enabled {
            10.0 * st.press
        } else {
            0.0
        };
        let dot_d = checked_d.max(preview_d);

        let label_fg = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };

        let mut circle = div()
            .size(px(metrics::RADIO_SIZE))
            .rounded_full()
            .bg(outer_bg)
            .border_1()
            .border_color(outer_border)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0();

        if dot_d > 0.2 {
            circle = circle.child(div().size(px(dot_d)).rounded_full().bg(dot_color));
        }

        let mut root = div()
            .id(self.id)
            .min_h(px(32.0))
            .flex()
            .items_center()
            .gap(px(metrics::RADIO_GAP))
            .child(circle)
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(label_fg)
                    .child(self.label),
            );

        if self.enabled {
            root = root
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                });
            if let Some(cb) = self.on_select {
                root = root.on_click(move |_, w, cx| cb(w, cx));
            }
        }
        root
    }
}

pub fn radio_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> RadioButton {
    RadioButton::new(id, label)
}

/// WinUI 3 `RadioButtons` grouped container.
#[derive(IntoElement)]
pub struct RadioButtons {
    id: ElementId,
    header: Option<SharedString>,
    items: Vec<SharedString>,
    selected: usize,
    horizontal: bool,
    on_select: Option<IndexCallback>,
}

impl RadioButtons {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            header: None,
            items: items.into_iter().map(Into::into).collect(),
            selected: 0,
            horizontal: false,
            on_select: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn selected(mut self, idx: usize) -> Self {
        self.selected = idx;
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RadioButtons {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let on_select = self.on_select;
        let selected = self.selected;

        let mut list = if self.horizontal {
            div().flex().flex_wrap().gap(px(16.0))
        } else {
            div().flex().flex_col().gap(px(2.0))
        };

        for (i, label) in self.items.into_iter().enumerate() {
            let cb = on_select.clone();
            let mut rb = RadioButton::new(ElementId::Name(format!("{id_str}-{i}").into()), label)
                .checked(i == selected);
            if let Some(cb) = cb {
                rb = rb.on_select(move |w, cx| cb(i, w, cx));
            }
            list = list.child(rb);
        }

        let mut root = div().id(self.id).flex().flex_col().gap(px(6.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(header),
            );
        }
        root.child(list)
    }
}

pub fn radio_buttons(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> RadioButtons {
    RadioButtons::new(id, items)
}

/// WinUI 3 `ToggleSwitch` with exact `flux_toggle_record.c` animation:
/// - Linear-sRGB track crossfade & fading off-border
/// - Smooth knob travel (`off_x -> on_x`) + press travel extension (`±3px`)
/// - Hover grow (`12 -> 14px`) + press horizontal stretch (`14 -> 17px`)!
#[derive(IntoElement)]
pub struct ToggleSwitch {
    id: ElementId,
    header: Option<SharedString>,
    on_label: SharedString,
    off_label: SharedString,
    is_on: bool,
    enabled: bool,
    on_change: Option<BoolCallback>,
}

impl ToggleSwitch {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            on_label: SharedString::from("On"),
            off_label: SharedString::from("Off"),
            is_on: false,
            enabled: true,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn labels(mut self, off: impl Into<SharedString>, on: impl Into<SharedString>) -> Self {
        self.off_label = off.into();
        self.on_label = on.into();
        self
    }

    pub fn on(mut self, is_on: bool) -> Self {
        self.is_on = is_on;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ToggleSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let st =
            FluentAnimator::step_control_states(key, self.enabled, false, self.is_on, window, cx);

        let (off_n, off_h, off_p, on_n, on_h, on_p) = if self.enabled {
            (
                colors.ctrl_alt_fill_secondary,
                colors.ctrl_alt_fill_tertiary,
                colors.ctrl_alt_fill_quarternary,
                colors.accent_default,
                colors.accent_secondary,
                colors.accent_tertiary,
            )
        } else {
            (
                colors.ctrl_alt_fill_disabled,
                colors.ctrl_alt_fill_disabled,
                colors.ctrl_alt_fill_disabled,
                colors.accent_disabled,
                colors.accent_disabled,
                colors.accent_disabled,
            )
        };
        let off_c = lerp_color(lerp_color(off_n, off_h, st.hover), off_p, st.press);
        let on_c = lerp_color(lerp_color(on_n, on_h, st.hover), on_p, st.press);
        let track_fill = lerp_color(off_c, on_c, st.check);

        let off_stroke_base = if self.enabled {
            colors.ctrl_strong_stroke_default
        } else {
            colors.ctrl_strong_stroke_disabled
        };
        let stroke_fade = (1.0 - st.check * 2.0).max(0.0);
        let track_border = off_stroke_base.opacity(stroke_fade);

        let knob_off = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let knob_on = if self.enabled {
            colors.text_on_accent_primary
        } else {
            colors.text_on_accent_disabled
        };
        let knob_color = lerp_color(knob_off, knob_on, st.check);

        // Exact `switch_draw_knob` geometry from `flux_toggle_record.c`
        let track_w = metrics::TOGGLE_WIDTH;
        let track_h = metrics::TOGGLE_HEIGHT;
        let off_x = track_h * 0.5;
        let on_x = track_w - track_h * 0.5;
        let mut thumb_x = lerpf(off_x, on_x, st.check);
        if self.enabled {
            thumb_x += (1.0 - 2.0 * st.check) * 3.0 * st.press;
        }
        let (knob_w, knob_h) = if self.enabled {
            (
                metrics::TOGGLE_KNOB_NORMAL
                    + (metrics::TOGGLE_KNOB_HOVER - metrics::TOGGLE_KNOB_NORMAL) * st.hover
                    + (17.0 - metrics::TOGGLE_KNOB_HOVER) * st.press,
                metrics::TOGGLE_KNOB_NORMAL
                    + (metrics::TOGGLE_KNOB_HOVER - metrics::TOGGLE_KNOB_NORMAL) * st.hover,
            )
        } else {
            (metrics::TOGGLE_KNOB_NORMAL, metrics::TOGGLE_KNOB_NORMAL)
        };
        let knob_left = (thumb_x - knob_w * 0.5).clamp(2.0, track_w - knob_w - 2.0);
        let knob_top = (track_h - knob_h) * 0.5;

        let track = div()
            .relative()
            .w(px(track_w))
            .h(px(track_h))
            .rounded_full()
            .bg(track_fill)
            .border_1()
            .border_color(track_border)
            .flex_shrink_0()
            .child(
                div()
                    .absolute()
                    .left(px(knob_left))
                    .top(px(knob_top))
                    .w(px(knob_w))
                    .h(px(knob_h))
                    .rounded_full()
                    .bg(knob_color),
            );

        let label_fg = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let next = !self.is_on;
        let state_label = if self.is_on {
            self.on_label
        } else {
            self.off_label
        };

        let mut row = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(track)
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(label_fg)
                    .child(state_label),
            );

        if self.enabled {
            row = row
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                });
            if let Some(cb) = self.on_change {
                row = row.on_click(move |_, w, cx| cb(next, w, cx));
            }
        }

        if let Some(header) = self.header {
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(div().text_size(px(14.0)).text_color(label_fg).child(header))
                .child(row)
                .into_any_element()
        } else {
            row.into_any_element()
        }
    }
}

pub fn toggle_switch(id: impl Into<ElementId>) -> ToggleSwitch {
    ToggleSwitch::new(id)
}

const SLIDER_DRAG_SLACK: f32 = 2.0;
const SLIDER_TRACK_THICK: f32 = 4.0;
const SLIDER_TICK_GAP: f32 = 4.0;
const SLIDER_TICK_BAR: f32 = 4.0;
const SLIDER_TICK_MIN_GAP: f32 = 20.0;

/// Where `Slider` tick marks sit, matching `oxent::TickPlacement`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TickPlacement {
    /// Drawn across the track itself.
    #[default]
    Inline,
    /// Above a horizontal slider, or to the left of a vertical one.
    TopLeft,
    /// Below a horizontal slider, or to the right of a vertical one.
    BottomRight,
    /// Both outer sides.
    Outside,
    /// No tick marks.
    None,
}

/// What a `Slider` snaps pointer movement to. Arrow keys follow the same choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SliderSnap {
    /// Snap drags to `step`. Arrow keys move by `small_change`.
    #[default]
    Step,
    /// Snap drags and arrow keys to the tick frequency.
    Ticks,
}

fn snap_slider(raw: f32, min: f32, max: f32, step: f32) -> f32 {
    let max = max.max(min);
    let span = max - min;
    let step = if step <= f32::EPSILON { span } else { step };
    if step <= f32::EPSILON {
        return min;
    }
    let steps = ((raw - min) / step).round();
    (min + steps * step).clamp(min, max)
}

fn slider_travel(length: f32, thumb: f32) -> f32 {
    (length - thumb).max(1.0)
}

fn slider_pointer_delta(snap: SliderSnap, step: f32, tick: f32) -> f32 {
    if snap == SliderSnap::Ticks && tick > f32::EPSILON {
        tick
    } else {
        step
    }
}

fn slider_key_delta(snap: SliderSnap, tick: f32, small: f32, large: f32, page: bool) -> f32 {
    if page {
        return if large > f32::EPSILON { large } else { small };
    }
    if snap == SliderSnap::Ticks && tick > f32::EPSILON {
        tick
    } else {
        small
    }
}

/// `min_center` is the window coordinate of the minimum thumb center.
/// A vertical slider grows upward, so the minimum sits at the bottom.
fn slider_fraction(pointer: f32, min_center: f32, travel: f32, vertical: bool) -> f32 {
    let delta = if vertical {
        min_center - pointer
    } else {
        pointer - min_center
    };
    (delta / travel.max(1.0)).clamp(0.0, 1.0)
}

fn slider_value_from_main(
    pointer: f32,
    min_center: f32,
    travel: f32,
    vertical: bool,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    let t = slider_fraction(pointer, min_center, travel, vertical);
    snap_slider(min + t * (max - min), min, max, step)
}

#[cfg(test)]
fn slider_value_from_x(
    pointer_x: f32,
    origin_x: f32,
    width: f32,
    thumb: f32,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    slider_value_from_main(
        pointer_x,
        origin_x + thumb * 0.5,
        slider_travel(width, thumb),
        false,
        min,
        max,
        step,
    )
}

#[cfg(test)]
fn slider_value_from_thumb_drag(
    pointer_x: f32,
    grab_x: f32,
    value_at_start: f32,
    width: f32,
    thumb: f32,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    let travel = slider_travel(width, thumb);
    let delta = (pointer_x - grab_x) / travel * (max - min);
    snap_slider(value_at_start + delta, min, max, step)
}

fn clamp_range_thumb(index: u8, value: f32, other: f32, min: f32, max: f32) -> f32 {
    if index == 0 {
        value.clamp(min, other.min(max))
    } else {
        value.clamp(other.max(min), max)
    }
}

fn slider_thumb_key(id: &ElementId, part: u8) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    part.hash(&mut hasher);
    hasher.finish()
}

fn center_from_min_edge(pct: f32, main: f32, thumb: f32) -> f32 {
    thumb * 0.5 + pct.clamp(0.0, 1.0) * slider_travel(main, thumb)
}

/// Offsets from the minimum thumb center toward the maximum, in pixels.
/// Mirrors `slider_draw_ticks` in `flux_value_record.c`.
fn slider_tick_offsets(span: f32, frequency: f32, travel: f32) -> Vec<f32> {
    if frequency <= f32::EPSILON || span <= f32::EPSILON || travel <= f32::EPSILON {
        return Vec::new();
    }
    let num_intervals = (span / frequency).max(1.0);
    let mut count = num_intervals.floor() as i32;
    let mut interval_px = (travel / num_intervals).max(1.0);
    if interval_px < SLIDER_TICK_MIN_GAP {
        let ratio = (SLIDER_TICK_MIN_GAP / interval_px).ceil().max(1.0) as i32;
        interval_px *= ratio as f32;
        count /= ratio.max(1);
    }
    count += 1;
    let mut offsets = Vec::with_capacity(count.max(0) as usize);
    for j in 0..count.max(0) {
        let offset = j as f32 * interval_px;
        if offset <= travel + 0.01 {
            offsets.push(offset.min(travel));
        }
    }
    offsets
}

fn slider_pick_thumb(
    pointer_main: f32,
    min_center: f32,
    travel: f32,
    vertical: bool,
    range: bool,
    pct0: f32,
    pct1: f32,
) -> u8 {
    if !range {
        return 0;
    }
    let center = |pct: f32| {
        let along = pct.clamp(0.0, 1.0) * travel;
        if vertical {
            min_center - along
        } else {
            min_center + along
        }
    };
    let c0 = center(pct0);
    let c1 = center(pct1);
    let d0 = (pointer_main - c0).abs();
    let d1 = (pointer_main - c1).abs();
    if (d0 - d1).abs() > f32::EPSILON {
        if d1 < d0 { 1 } else { 0 }
    } else if vertical {
        if pointer_main < c0 { 1 } else { 0 }
    } else if pointer_main > c0 {
        1
    } else {
        0
    }
}

fn slider_on_key(
    name: &str,
    thumb: u8,
    range: bool,
    min: f32,
    max: f32,
    step: f32,
    tick: f32,
    snap: SliderSnap,
    small: f32,
    large: f32,
    v0: f32,
    v1: f32,
    on_change: &Option<FloatCallback>,
    on_range: &Option<RangeCallback>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let (forward, page, jump) = match name {
        "left" | "down" => (Some(false), false, None),
        "right" | "up" => (Some(true), false, None),
        "pagedown" => (Some(false), true, None),
        "pageup" => (Some(true), true, None),
        "home" => (None, false, Some(min)),
        "end" => (None, false, Some(max)),
        _ => return false,
    };
    let current = if thumb == 0 { v0 } else { v1 };
    let other = if thumb == 0 { v1 } else { v0 };
    let delta = slider_key_delta(snap, tick, small, large, page);
    let raw = if let Some(end) = jump {
        snap_slider(end, min, max, slider_pointer_delta(snap, step, tick))
    } else {
        let next = if forward.unwrap_or(false) {
            current + delta
        } else {
            current - delta
        };
        snap_slider(next, min, max, delta.max(0.001))
    };
    let snapped = if range {
        clamp_range_thumb(thumb, raw, other, min, max)
    } else {
        raw
    };
    if range {
        let (lo, hi) = if thumb == 0 {
            (snapped, v1)
        } else {
            (v0, snapped)
        };
        if (lo - v0).abs() > 1e-4 || (hi - v1).abs() > 1e-4 {
            if let Some(cb) = on_range {
                cb(lo, hi, window, cx);
            }
        }
    } else if (snapped - v0).abs() > 1e-4 {
        if let Some(cb) = on_change {
            cb(snapped, window, cx);
        }
    }
    true
}

fn style_thumb<E>(
    el: E,
    left: f32,
    top: f32,
    thumb: f32,
    inner: f32,
    fill: Hsla,
    border: Hsla,
    accent: Hsla,
) -> E
where
    E: Styled + ParentElement,
{
    el.absolute()
        .left(px(left))
        .top(px(top))
        .size(px(thumb))
        .rounded_full()
        .bg(fill)
        .border_1()
        .border_color(border)
        .shadow_xs()
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(inner)).rounded_full().bg(accent))
}

struct SliderCapture {
    key: u64,
    from_thumb: bool,
    origin_main: f32,
    value_at_start: f32,
    last: f32,
    tracking: bool,
    vertical: bool,
    thumb_index: u8,
    range: bool,
    other: f32,
    min: f32,
    max: f32,
    step: f32,
    on_change: Option<FloatCallback>,
    on_range: Option<RangeCallback>,
}

enum SliderChange {
    Value(f32, FloatCallback),
    Range(f32, f32, RangeCallback),
}

struct SliderPointer {
    capture: Option<SliderCapture>,
}

impl Global for SliderPointer {}

impl Default for SliderPointer {
    fn default() -> Self {
        Self { capture: None }
    }
}

impl SliderPointer {
    fn global_mut(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn captured_thumb(key: u64, cx: &App) -> Option<u8> {
        cx.try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .filter(|cap| cap.key == key)
            .map(|cap| cap.thumb_index)
    }

    fn tracking_thumb(key: u64, cx: &App) -> Option<u8> {
        cx.try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .filter(|cap| cap.key == key && cap.tracking)
            .map(|cap| cap.thumb_index)
    }

    fn begin(
        key: u64,
        pointer_main: f32,
        pointer_cross: f32,
        min_center: f32,
        cross_center: f32,
        travel: f32,
        thumb: f32,
        vertical: bool,
        range: bool,
        pct0: f32,
        pct1: f32,
        v0: f32,
        v1: f32,
        min: f32,
        max: f32,
        step: f32,
        on_change: Option<FloatCallback>,
        on_range: Option<RangeCallback>,
        focus_lo: FocusHandle,
        focus_hi: FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let previous = cx
            .try_global::<Self>()
            .and_then(|state| state.capture.as_ref().map(|cap| cap.key))
            .filter(|prev| *prev != key);
        if let Some(prev) = previous {
            FluentAnimator::set_pressed(prev, false, window, cx);
        }

        let idx = slider_pick_thumb(
            pointer_main,
            min_center,
            travel,
            vertical,
            range,
            pct0,
            pct1,
        );
        let center = |pct: f32| {
            let along = pct.clamp(0.0, 1.0) * travel;
            if vertical {
                min_center - along
            } else {
                min_center + along
            }
        };
        let visual = if idx == 0 { pct0 } else { pct1 };
        let logical = if idx == 0 { v0 } else { v1 };
        let other = if idx == 0 { v1 } else { v0 };
        let at = center(visual);
        let on_thumb = (pointer_main - at).abs() <= thumb * 0.5
            && (pointer_cross - cross_center).abs() <= thumb * 0.5;
        let value_at_start = if on_thumb {
            min + visual.clamp(0.0, 1.0) * (max - min)
        } else {
            logical
        };
        Self::global_mut(cx).capture = Some(SliderCapture {
            key,
            from_thumb: on_thumb,
            origin_main: pointer_main,
            value_at_start,
            last: logical,
            tracking: false,
            vertical,
            thumb_index: idx,
            range,
            other,
            min,
            max,
            step,
            on_change,
            on_range,
        });
        FluentAnimator::set_pressed(key, true, window, cx);
        let focus = if idx == 0 { &focus_lo } else { &focus_hi };
        window.focus(focus, cx);
        window.prevent_default();
        if !on_thumb {
            let raw =
                slider_value_from_main(pointer_main, min_center, travel, vertical, min, max, step);
            let snapped = if range {
                clamp_range_thumb(idx, raw, other, min, max)
            } else {
                raw
            };
            Self::emit(key, snapped, window, cx);
        }
    }

    fn drag_to(
        key: u64,
        pointer_main: f32,
        min_center: f32,
        travel: f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let armed = cx
            .try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .is_some_and(|cap| cap.key == key);
        if !armed {
            return;
        }

        let mut refresh = false;
        let mut snapped_out = None;
        {
            let cap = Self::global_mut(cx).capture.as_mut().unwrap();
            if !cap.tracking {
                if (pointer_main - cap.origin_main).abs() < SLIDER_DRAG_SLACK {
                    return;
                }
                cap.tracking = true;
                refresh = true;
            }
            let raw = if cap.from_thumb {
                let change = if cap.vertical {
                    cap.origin_main - pointer_main
                } else {
                    pointer_main - cap.origin_main
                };
                cap.value_at_start + change / travel.max(1.0) * (cap.max - cap.min)
            } else {
                let t = slider_fraction(pointer_main, min_center, travel, cap.vertical);
                cap.min + t * (cap.max - cap.min)
            };
            let mut snapped = snap_slider(raw, cap.min, cap.max, cap.step);
            if cap.range {
                snapped = clamp_range_thumb(cap.thumb_index, snapped, cap.other, cap.min, cap.max);
            }
            if (cap.last - snapped).abs() > 1e-4 {
                snapped_out = Some(snapped);
                refresh = true;
            }
        }
        if refresh {
            window.refresh();
        }
        if let Some(snapped) = snapped_out {
            Self::emit(key, snapped, window, cx);
        }
    }

    fn emit(key: u64, snapped: f32, window: &mut Window, cx: &mut App) {
        let change = {
            let Some(cap) = Self::global_mut(cx).capture.as_mut() else {
                return;
            };
            if cap.key != key || (cap.last - snapped).abs() <= 1e-4 {
                return;
            }
            cap.last = snapped;
            if cap.range {
                let (lo, hi) = if cap.thumb_index == 0 {
                    (snapped, cap.other)
                } else {
                    (cap.other, snapped)
                };
                cap.on_range
                    .clone()
                    .map(|cb| SliderChange::Range(lo, hi, cb))
            } else {
                cap.on_change
                    .clone()
                    .map(|cb| SliderChange::Value(snapped, cb))
            }
        };
        match change {
            Some(SliderChange::Value(value, cb)) => cb(value, window, cx),
            Some(SliderChange::Range(lo, hi, cb)) => cb(lo, hi, window, cx),
            None => {}
        }
    }

    fn end_any(window: &mut Window, cx: &mut App) {
        let key = {
            let Some(cap) = cx
                .try_global::<Self>()
                .and_then(|state| state.capture.as_ref())
            else {
                return;
            };
            cap.key
        };
        cx.global_mut::<Self>().capture = None;
        FluentAnimator::set_pressed(key, false, window, cx);
    }
}

struct SliderFocus {
    handles: HashMap<u64, (FocusHandle, FocusHandle)>,
    hot: HashMap<u64, u8>,
}

impl Global for SliderFocus {}

impl SliderFocus {
    fn pair(key: u64, cx: &mut App) -> (FocusHandle, FocusHandle) {
        if let Some(pair) = cx
            .try_global::<Self>()
            .and_then(|state| state.handles.get(&key).cloned())
        {
            return pair;
        }
        let pair = (cx.focus_handle(), cx.focus_handle());
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                handles: HashMap::new(),
                hot: HashMap::new(),
            });
        }
        cx.global_mut::<Self>().handles.insert(key, pair.clone());
        pair
    }

    fn hot(key: u64, cx: &App) -> Option<u8> {
        cx.try_global::<Self>()
            .and_then(|state| state.hot.get(&key).copied())
    }

    fn set_hot(key: u64, thumb: u8, window: &mut Window, cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                handles: HashMap::new(),
                hot: HashMap::new(),
            });
        }
        let hot = &mut cx.global_mut::<Self>().hot;
        if hot.get(&key).copied() != Some(thumb) {
            hot.insert(key, thumb);
            window.refresh();
        }
    }
}

/// WinUI 3 `Slider` with the `flux_value_record.c` thumb scale
/// (`0.86` normal, `1.167` hover, `0.71` pressed).
///
/// A horizontal slider drags along x. A vertical slider grows upward, so the
/// minimum sits at the bottom. A range slider has two thumbs that cannot cross;
/// Tab reaches each thumb.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    header: Option<SharedString>,
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    range_start: f32,
    range_end: f32,
    is_range: bool,
    vertical: bool,
    width: f32,
    height: f32,
    tick: f32,
    tick_placement: TickPlacement,
    snap: SliderSnap,
    small_change: f32,
    large_change: f32,
    enabled: bool,
    show_value: bool,
    on_change: Option<FloatCallback>,
    on_range: Option<RangeCallback>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            value: 50.0,
            range_start: 25.0,
            range_end: 75.0,
            is_range: false,
            vertical: false,
            width: 240.0,
            height: 180.0,
            tick: 0.0,
            tick_placement: TickPlacement::Inline,
            snap: SliderSnap::Step,
            small_change: 1.0,
            large_change: 10.0,
            enabled: true,
            show_value: true,
            on_change: None,
            on_range: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.001);
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self
    }

    /// Two thumbs that cannot cross. `start` is the lower value.
    pub fn range_values(mut self, start: f32, end: f32) -> Self {
        self.is_range = true;
        if start <= end {
            self.range_start = start;
            self.range_end = end;
        } else {
            self.range_start = end;
            self.range_end = start;
        }
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn tick(mut self, frequency: f32) -> Self {
        self.tick = frequency.max(0.0);
        self
    }

    pub fn tick_placement(mut self, placement: TickPlacement) -> Self {
        self.tick_placement = placement;
        self
    }

    pub fn snap_to(mut self, snap: SliderSnap) -> Self {
        self.snap = snap;
        self
    }

    pub fn small_change(mut self, change: f32) -> Self {
        self.small_change = change.max(0.0);
        self
    }

    pub fn large_change(mut self, change: f32) -> Self {
        self.large_change = change.max(0.0);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_range(mut self, f: impl Fn(f32, f32, &mut Window, &mut App) + 'static) -> Self {
        self.is_range = true;
        self.on_range = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = slider_thumb_key(&self.id, 0);
        let key_hi = slider_thumb_key(&self.id, 1);
        let id_label = self.id.to_string();
        let (focus_lo, focus_hi) = SliderFocus::pair(key, cx);
        let colors = cx.fluent_theme().colors.clone();
        let span = (self.max - self.min).max(1e-5);
        let v0 = if self.is_range {
            self.range_start
        } else {
            self.value
        };
        let v1 = if self.is_range {
            self.range_end
        } else {
            self.value
        };
        let pct0_target = clamp01((v0 - self.min) / span);
        let pct1_target = clamp01((v1 - self.min) / span);
        let tracking = SliderPointer::tracking_thumb(key, cx);
        let glide0 = if tracking == Some(0) { 0.0 } else { 0.110 };
        let glide1 = if tracking == Some(1) { 0.0 } else { 0.110 };
        let pct0 =
            FluentAnimator::step_scalar(key, pct0_target, glide0, Easing::OutQuad, window, cx);
        let pct1 = if self.is_range {
            FluentAnimator::step_scalar(key_hi, pct1_target, glide1, Easing::OutQuad, window, cx)
        } else {
            pct0
        };
        let live_scale = FluentAnimator::step_slider_scale(key, self.enabled, window, cx);
        let idle_scale = if self.enabled { 0.86 } else { live_scale };
        let hot = SliderPointer::captured_thumb(key, cx)
            .or_else(|| focus_hi.is_focused(window).then_some(1))
            .or_else(|| focus_lo.is_focused(window).then_some(0))
            .or_else(|| SliderFocus::hot(key, cx))
            .unwrap_or(0);
        let scale0 = if !self.is_range || hot == 0 {
            live_scale
        } else {
            idle_scale
        };
        let scale1 = if hot == 1 { live_scale } else { idle_scale };

        let accent = if self.enabled {
            colors.accent_default
        } else {
            colors.accent_disabled
        };
        let track_bg = colors.ctrl_strong_fill_disabled;
        let thumb_outer = colors.ctrl_solid_fill_default;
        let thumb_border = colors.ctrl_stroke_secondary;
        let tick_color = track_bg;
        let vertical = self.vertical;
        let main = if vertical { self.height } else { self.width };
        let has_ticks = self.tick > f32::EPSILON && self.tick_placement != TickPlacement::None;
        let ticks_outside = has_ticks && self.tick_placement != TickPlacement::Inline;
        let cross = if vertical || ticks_outside {
            32.0
        } else {
            28.0
        };
        let thumb = metrics::SLIDER_THUMB_OUTER;
        let travel = slider_travel(main, thumb);
        let inner0 = metrics::SLIDER_THUMB_INNER * scale0;
        let inner1 = metrics::SLIDER_THUMB_INNER * scale1;
        let along0 = pct0 * travel;
        let along1 = pct1 * travel;

        let min = self.min;
        let max = self.max;
        let snap_delta = slider_pointer_delta(self.snap, self.step, self.tick);
        let step = self.step;
        let tick = self.tick;
        let snap = self.snap;
        let small = self.small_change;
        let large = self.large_change;
        let enabled = self.enabled;
        let is_range = self.is_range;
        let on_change = self.on_change;
        let on_range = self.on_range;
        let placement = self.tick_placement;

        let pointer_layer = {
            let on_change = on_change.clone();
            let on_range = on_range.clone();
            let focus_lo = focus_lo.clone();
            let focus_hi = focus_hi.clone();
            canvas(
                |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _cx| {
                    let min_center = if vertical {
                        f32::from(bounds.origin.y) + main - thumb * 0.5
                    } else {
                        f32::from(bounds.origin.x) + thumb * 0.5
                    };
                    let cross_center = if vertical {
                        f32::from(bounds.origin.x) + cross * 0.5
                    } else {
                        f32::from(bounds.origin.y) + cross * 0.5
                    };
                    window.on_mouse_event({
                        let on_change = on_change.clone();
                        let on_range = on_range.clone();
                        let focus_lo = focus_lo.clone();
                        let focus_hi = focus_hi.clone();
                        let hitbox = hitbox.clone();
                        move |event: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble
                                || event.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            cx.stop_propagation();
                            if !enabled {
                                return;
                            }
                            let pointer_main = if vertical {
                                f32::from(event.position.y)
                            } else {
                                f32::from(event.position.x)
                            };
                            let pointer_cross = if vertical {
                                f32::from(event.position.x)
                            } else {
                                f32::from(event.position.y)
                            };
                            SliderPointer::begin(
                                key,
                                pointer_main,
                                pointer_cross,
                                min_center,
                                cross_center,
                                travel,
                                thumb,
                                vertical,
                                is_range,
                                pct0,
                                pct1,
                                v0,
                                v1,
                                min,
                                max,
                                snap_delta,
                                on_change.clone(),
                                on_range.clone(),
                                focus_lo.clone(),
                                focus_hi.clone(),
                                window,
                                cx,
                            );
                        }
                    });
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let pointer_main = if vertical {
                                f32::from(event.position.y)
                            } else {
                                f32::from(event.position.x)
                            };
                            if !event.dragging() {
                                if is_range && hitbox.is_hovered(window) {
                                    let idx = slider_pick_thumb(
                                        pointer_main,
                                        min_center,
                                        travel,
                                        vertical,
                                        true,
                                        pct0,
                                        pct1,
                                    );
                                    SliderFocus::set_hot(key, idx, window, cx);
                                }
                                SliderPointer::end_any(window, cx);
                                return;
                            }
                            SliderPointer::drag_to(
                                key,
                                pointer_main,
                                min_center,
                                travel,
                                window,
                                cx,
                            );
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                            SliderPointer::end_any(window, cx);
                        }
                    });
                },
            )
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w(px(if vertical { cross } else { main }))
            .h(px(if vertical { main } else { cross }))
        };

        let track_cross = (cross - SLIDER_TRACK_THICK) * 0.5;
        let (rail, fill) = if vertical {
            let rail = div()
                .absolute()
                .left(px(track_cross))
                .top(px(0.0))
                .w(px(SLIDER_TRACK_THICK))
                .h(px(main))
                .rounded_full()
                .bg(track_bg);
            let (top, height) = if is_range {
                let t0 = main - center_from_min_edge(pct0, main, thumb);
                let t1 = main - center_from_min_edge(pct1, main, thumb);
                (t0.min(t1), (t0 - t1).abs())
            } else {
                let center = center_from_min_edge(pct0, main, thumb);
                (main - center, center)
            };
            let fill = div()
                .absolute()
                .left(px(track_cross))
                .top(px(top))
                .w(px(SLIDER_TRACK_THICK))
                .h(px(height.max(0.0)))
                .rounded_full()
                .bg(accent);
            (rail, fill)
        } else {
            let rail = div()
                .absolute()
                .left(px(0.0))
                .top(px(track_cross))
                .w(px(main))
                .h(px(SLIDER_TRACK_THICK))
                .rounded_full()
                .bg(track_bg);
            let (left, width) = if is_range {
                let c0 = center_from_min_edge(pct0, main, thumb);
                let c1 = center_from_min_edge(pct1, main, thumb);
                (c0.min(c1), (c0 - c1).abs())
            } else {
                (0.0, center_from_min_edge(pct0, main, thumb))
            };
            let fill = div()
                .absolute()
                .left(px(left))
                .top(px(track_cross))
                .w(px(width.max(0.0)))
                .h(px(SLIDER_TRACK_THICK))
                .rounded_full()
                .bg(accent);
            (rail, fill)
        };

        let mut ticks: Vec<AnyElement> = Vec::new();
        if has_ticks {
            let (lead, trail) = {
                let near = track_cross;
                (
                    near - SLIDER_TICK_GAP - SLIDER_TICK_BAR,
                    near + SLIDER_TRACK_THICK + SLIDER_TICK_GAP,
                )
            };
            let draw_lead = matches!(
                placement,
                TickPlacement::TopLeft | TickPlacement::Outside | TickPlacement::Inline
            );
            let draw_trail = matches!(
                placement,
                TickPlacement::BottomRight | TickPlacement::Outside
            );
            let draw_inline = placement == TickPlacement::Inline;
            for offset in slider_tick_offsets(span, tick, travel) {
                let main_at = if vertical {
                    main - thumb * 0.5 - offset
                } else {
                    thumb * 0.5 + offset
                };
                let pos = main_at - 0.5;
                if vertical {
                    if draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(track_cross))
                                .top(px(pos))
                                .w(px(SLIDER_TRACK_THICK))
                                .h(px(1.0))
                                .bg(colors.ctrl_fill_input_active)
                                .into_any_element(),
                        );
                    }
                    if draw_lead && !draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(lead))
                                .top(px(pos))
                                .w(px(SLIDER_TICK_BAR))
                                .h(px(1.0))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                    if draw_trail {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(trail))
                                .top(px(pos))
                                .w(px(SLIDER_TICK_BAR))
                                .h(px(1.0))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                } else {
                    if draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(pos))
                                .top(px(track_cross))
                                .w(px(1.0))
                                .h(px(SLIDER_TRACK_THICK))
                                .bg(colors.ctrl_fill_input_active)
                                .into_any_element(),
                        );
                    }
                    if draw_lead && !draw_inline {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(pos))
                                .top(px(lead))
                                .w(px(1.0))
                                .h(px(SLIDER_TICK_BAR))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                    if draw_trail {
                        ticks.push(
                            div()
                                .absolute()
                                .left(px(pos))
                                .top(px(trail))
                                .w(px(1.0))
                                .h(px(SLIDER_TICK_BAR))
                                .bg(tick_color)
                                .into_any_element(),
                        );
                    }
                }
            }
        }

        let thumb_cross = (cross - thumb) * 0.5;
        let (left0, top0) = if vertical {
            (thumb_cross, main - thumb - along0)
        } else {
            (along0, thumb_cross)
        };
        let (left1, top1) = if vertical {
            (thumb_cross, main - thumb - along1)
        } else {
            (along1, thumb_cross)
        };

        let mut track = div()
            .id(self.id)
            .relative()
            .flex_shrink_0()
            .w(px(if vertical { cross } else { main }))
            .h(px(if vertical { main } else { cross }))
            .child(rail)
            .child(fill)
            .children(ticks)
            .child(pointer_layer)
            .child(style_thumb(
                div(),
                left0,
                top0,
                thumb,
                inner0,
                thumb_outer,
                thumb_border,
                accent,
            ));

        if is_range {
            let mut hi = style_thumb(
                div().id(ElementId::Name(format!("{id_label}-hi").into())),
                left1,
                top1,
                thumb,
                inner1,
                thumb_outer,
                thumb_border,
                accent,
            );
            if enabled {
                let on_change_hi = on_change.clone();
                let on_range_hi = on_range.clone();
                hi = hi.track_focus(&focus_hi).tab_index(1).on_key_down(
                    move |ev: &KeyDownEvent, window, cx| {
                        if slider_on_key(
                            ev.keystroke.key.as_str(),
                            1,
                            true,
                            min,
                            max,
                            step,
                            tick,
                            snap,
                            small,
                            large,
                            v0,
                            v1,
                            &on_change_hi,
                            &on_range_hi,
                            window,
                            cx,
                        ) {
                            cx.stop_propagation();
                        }
                    },
                );
            }
            track = track.child(hi);
        }

        let focused = focus_lo.is_focused(window) || (is_range && focus_hi.is_focused(window));
        if focused && enabled && window.last_input_was_keyboard() {
            track = track.child(
                div()
                    .absolute()
                    .inset(px(-3.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(accent),
            );
        }

        if enabled {
            let on_change_key = on_change.clone();
            let on_range_key = on_range.clone();
            track = track
                .tab_group()
                .tab_index(0)
                .track_focus(&focus_lo)
                .on_hover(move |hovered, w, cx| FluentAnimator::set_hovered(key, *hovered, w, cx))
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    if slider_on_key(
                        ev.keystroke.key.as_str(),
                        0,
                        is_range,
                        min,
                        max,
                        step,
                        tick,
                        snap,
                        small,
                        large,
                        v0,
                        v1,
                        &on_change_key,
                        &on_range_key,
                        window,
                        cx,
                    ) {
                        cx.stop_propagation();
                    }
                });
        }

        let show_value = self.show_value;
        let header = self.header;
        let value_text = self.value;
        let range_start = self.range_start;
        let range_end = self.range_end;
        let step_display = self.step;
        let mut col = div().flex().flex_col().gap(px(4.0)).flex_shrink_0();
        if header.is_some() || show_value {
            let header_w = if vertical { cross } else { main };
            let mut hdr = div()
                .w(px(header_w))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(13.0));
            if let Some(header) = header {
                hdr = hdr.child(div().text_color(colors.text_primary).child(header));
            } else {
                hdr = hdr.child(div());
            }
            if show_value {
                let fmt = |value: f32| {
                    if (step_display - step_display.round()).abs() < 1e-4 {
                        format!("{}", value.round() as i32)
                    } else {
                        format!("{:.2}", value)
                    }
                };
                let formatted = if is_range {
                    format!("{} - {}", fmt(range_start), fmt(range_end))
                } else {
                    fmt(value_text)
                };
                hdr = hdr.child(div().text_color(colors.text_secondary).child(formatted));
            }
            col = col.child(hdr);
        }
        col.child(track)
    }
}

pub fn slider(id: impl Into<ElementId>) -> Slider {
    Slider::new(id)
}

/// WinUI 3 `ComboBox` with exact 28-frame Down-Chevron bounce, editable input support,
/// and WinUI 3 `FLUX_POPUP_ANIM_SPLIT` bidirectional clip-reveal overlay animation.
#[derive(IntoElement)]
pub struct ComboBox {
    id: ElementId,
    header: Option<SharedString>,
    placeholder: SharedString,
    items: Vec<SharedString>,
    selected: Option<usize>,
    open: bool,
    enabled: bool,
    width: Option<f32>,
    editable_state: Option<Entity<TextInputState>>,
    on_toggle: Option<BoolCallback>,
    on_select: Option<IndexCallback>,
    on_submit: Option<Rc<dyn Fn(SharedString, &mut Window, &mut App)>>,
}

impl ComboBox {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            header: None,
            placeholder: SharedString::from("Select an option"),
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            open: false,
            enabled: true,
            width: None,
            editable_state: None,
            on_toggle: None,
            on_select: None,
            on_submit: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn selected(mut self, idx: Option<usize>) -> Self {
        self.selected = idx;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn editable(mut self, state: Entity<TextInputState>) -> Self {
        self.editable_state = Some(state);
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const CB_ROW_H: f32 = 36.0;
        const CB_CONTENT_MARGIN_Y: f32 = 4.0;
        const CB_MAX_HEIGHT: f32 = 360.0;

        let key = anim_key(&self.id);
        let popup_key = anim_key(&ElementId::Name(format!("{}-popup", self.id).into()));
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let id_str = self.id.to_string();
        let (hovered, pressed) = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| (c.hovered, c.pressed))
            .unwrap_or((false, false));

        let bounce_y = FluentAnimator::step_down_chevron(key, self.enabled, window, cx);
        let popup_anim = step_popup_open_progress(
            popup_key,
            self.open && self.enabled,
            PopupAnimStyle::Split,
            window,
            cx,
        );

        let is_editable = self.editable_state.is_some();
        let (edit_text, edit_cursor, edit_focused) = if let Some(ref st) = self.editable_state {
            let s = st.read(cx);
            let fh = s.focus_handle(cx);
            (
                s.text().to_string(),
                s.cursor(),
                fh.is_focused(window) && window.is_window_active(),
            )
        } else {
            (String::new(), 0, false)
        };

        let display = self
            .selected
            .and_then(|i| self.items.get(i).cloned())
            .unwrap_or_else(|| self.placeholder.clone());
        let is_placeholder = self.selected.is_none();

        let (target_bg, use_elevation, fg) = if !self.enabled {
            (colors.ctrl_fill_disabled, false, colors.text_disabled)
        } else if is_editable && edit_focused {
            (colors.ctrl_fill_input_active, false, colors.text_primary)
        } else if pressed {
            (
                colors.ctrl_fill_tertiary,
                false,
                if is_placeholder {
                    colors.text_tertiary
                } else {
                    colors.text_secondary
                },
            )
        } else if hovered {
            (
                colors.ctrl_fill_secondary,
                true,
                if is_placeholder {
                    colors.text_secondary
                } else {
                    colors.text_primary
                },
            )
        } else {
            (
                colors.ctrl_fill_default,
                true,
                if is_placeholder {
                    colors.text_secondary
                } else {
                    colors.text_primary
                },
            )
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);
        let chevron_fg = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let subtle_hover = colors.subtle_fill_secondary;
        let accent = colors.accent_default;

        let next_open = !self.open;
        let on_toggle = self.on_toggle;

        let chrome = if is_editable {
            textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                edit_focused,
                colors.clone(),
            )
        } else {
            control_chrome_layer(
                bg,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                use_elevation,
                false,
                is_dark,
                colors.clone(),
            )
        };

        let mut trigger = div()
            .id(ElementId::Name(format!("{id_str}-trigger").into()))
            .relative()
            .h(px(32.0))
            .min_w(px(if is_editable { 180.0 } else { 80.0 }))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(14.0))
            .text_color(fg)
            .child(chrome)
            .child(anchor_bounds_tracker(key));

        if let Some(w) = self.width {
            trigger = trigger.w(px(w));
        }

        if let Some(ref edit_state) = self.editable_state {
            let focus_handle = edit_state.read(cx).focus_handle(cx);
            let is_empty = edit_text.is_empty();
            let caret_visible = FluentAnimator::step_caret_blink(
                key,
                edit_focused && self.enabled,
                edit_cursor,
                window,
                cx,
            );
            let caret = || {
                div()
                    .relative()
                    .w(px(0.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(1.5))
                            .h(px(16.0))
                            .bg(accent),
                    )
            };
            let text_content = if is_empty {
                div()
                    .relative()
                    .flex_1()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .children(caret_visible.then(caret))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(if self.enabled {
                                colors.text_secondary
                            } else {
                                colors.text_disabled
                            })
                            .whitespace_nowrap()
                            .child(self.placeholder.clone()),
                    )
            } else {
                let safe_cursor = if edit_text.is_char_boundary(edit_cursor) {
                    edit_cursor
                } else {
                    edit_text.len()
                };
                let before = edit_text[..safe_cursor].to_string();
                let after = edit_text[safe_cursor..].to_string();
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .text_size(px(14.0))
                    .text_color(if self.enabled {
                        colors.text_primary
                    } else {
                        colors.text_disabled
                    })
                    .whitespace_nowrap()
                    .child(before)
                    .children(caret_visible.then(caret))
                    .child(after)
            };

            let state_for_focus = edit_state.clone();
            let state_for_key = edit_state.clone();
            let items_for_key = self.items.clone();
            let on_select_key = self.on_select.clone();
            let on_submit_key = self.on_submit.clone();
            let on_toggle_key = on_toggle.clone();
            let is_open_now = self.open;

            let mut editor_zone = div()
                .id(ElementId::Name(format!("{id_str}-editor").into()))
                .flex_1()
                .h_full()
                .pl(px(12.0))
                .pr(px(4.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .child(text_content);

            if self.enabled {
                editor_zone = editor_zone
                    .track_focus(&focus_handle)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        let fh = state_for_focus.read(cx).focus_handle(cx);
                        w.focus(&fh, cx);
                    })
                    .on_key_down(
                        move |ev: &KeyDownEvent, w, cx| match ev.keystroke.key.as_str() {
                            "enter" => {
                                let text = state_for_key.read(cx).text().trim().to_string();
                                if !text.is_empty() {
                                    if let Some(exact) = items_for_key
                                        .iter()
                                        .position(|it| it.eq_ignore_ascii_case(&text))
                                    {
                                        let matched = items_for_key[exact].clone();
                                        state_for_key.update(cx, |s, cx| {
                                            s.set_text(matched.to_string(), cx);
                                        });
                                        if let Some(ref cb) = on_select_key {
                                            cb(exact, w, cx);
                                        }
                                    } else if let Some(ref cb) = on_submit_key {
                                        cb(SharedString::from(text), w, cx);
                                    }
                                }
                                if is_open_now {
                                    if let Some(ref cb) = on_toggle_key {
                                        cb(false, w, cx);
                                    }
                                }
                            }
                            "escape" => {
                                if is_open_now {
                                    if let Some(ref cb) = on_toggle_key {
                                        cb(false, w, cx);
                                    }
                                }
                            }
                            "down" if !is_open_now => {
                                if let Some(ref cb) = on_toggle_key {
                                    cb(true, w, cx);
                                }
                            }
                            _ => {
                                state_for_key.update(cx, |s, cx| s.handle_key_down(ev, w, cx));
                            }
                        },
                    );
            }

            let on_toggle_btn = on_toggle.clone();
            let mut chevron_btn = div()
                .id(ElementId::Name(format!("{id_str}-drop").into()))
                .w(px(30.0))
                .h(px(24.0))
                .mr(px(4.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    div()
                        .relative()
                        .top(px(bounce_y))
                        .child(font_icon("ChevronDown").size(12.0).color(chevron_fg)),
                );

            if self.enabled {
                chevron_btn = chevron_btn
                    .hover(move |s| s.bg(subtle_hover))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(key, true, w, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    });
                if let Some(cb) = on_toggle_btn {
                    chevron_btn = chevron_btn.on_click(move |_, w, cx| cb(next_open, w, cx));
                }
            }

            let state_for_blur = edit_state.clone();
            trigger = trigger.child(editor_zone).child(chevron_btn);

            if self.enabled {
                trigger = trigger
                    .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                    .on_mouse_down_out(move |_: &MouseDownEvent, w, cx| {
                        let fh = state_for_blur.read(cx).focus_handle(cx);
                        if fh.is_focused(w) {
                            w.blur(cx);
                        }
                    });
            }
        } else {
            trigger = trigger
                .pl(px(12.0))
                .pr(px(14.0))
                .gap(px(12.0))
                .child(div().overflow_hidden().whitespace_nowrap().child(display))
                .child(
                    div()
                        .relative()
                        .top(px(bounce_y))
                        .w(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(font_icon("ChevronDown").size(12.0).color(chevron_fg)),
                );

            if self.enabled {
                let on_toggle_click = on_toggle.clone();
                trigger = trigger
                    .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(key, true, w, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    });
                if let Some(cb) = on_toggle_click {
                    trigger = trigger.on_click(move |_, w, cx| cb(next_open, w, cx));
                }
            }
        }

        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(13.0))
                    .text_color(colors.text_primary)
                    .child(header),
            );
        }

        let mut anchor_wrap = div().relative().child(trigger);

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let item_count = self.items.len();
                let max_chars = self
                    .items
                    .iter()
                    .map(|s| s.chars().count())
                    .max()
                    .unwrap_or(6);
                let anchor_w = f32::from(anchor.size.width).max(80.0);
                let est_w = (max_chars as f32 * 8.2 + 44.0).clamp(80.0, 280.0);
                let popup_w = self.width.unwrap_or(anchor_w).max(anchor_w).max(est_w);

                let (popup_x, popup_y, full_h, offset_from_center, scroll_y) =
                    if !is_editable && item_count > 0 {
                        let cl = compute_combo_centered_layout(
                            self.selected,
                            item_count,
                            CB_ROW_H,
                            anchor,
                            popup_w,
                            viewport,
                        );
                        (cl.x, cl.y, cl.height, cl.offset_from_center, cl.scroll_y)
                    } else {
                        let raw_h = 2.0 * CB_CONTENT_MARGIN_Y + item_count as f32 * CB_ROW_H + 2.0;
                        let h = raw_h.min(CB_MAX_HEIGHT).max(40.0);
                        let pos = compute_popup_position(
                            anchor,
                            popup_w,
                            h,
                            PopupPlacement::BottomEdgeLeft,
                            viewport,
                        );
                        let off = if pos.final_placement.is_top() {
                            h * 0.5 - 16.0
                        } else {
                            -h * 0.5 + 16.0
                        };
                        (pos.x, pos.y, h, off, 0.0)
                    };

                let scroll_handle = FluentAnimator::popup_scroll_handle(popup_key, cx);
                if eased < 0.02 {
                    scroll_handle.set_offset(point(px(0.0), px(-scroll_y)));
                }
                let _ = FluentAnimator::step_scroll(popup_key, window, cx);

                let split = eval_popup_split_frame(
                    full_h,
                    f32::from(anchor.size.height).max(32.0),
                    offset_from_center,
                    eased,
                    false,
                    closing,
                );

                let on_select = self.on_select;
                let edit_state_pick = self.editable_state.clone();
                let selected = self.selected;
                let text_primary = colors.text_primary;
                let prefix_match_idx = if is_editable && !edit_text.trim().is_empty() {
                    let q = edit_text.trim().to_ascii_lowercase();
                    self.items
                        .iter()
                        .position(|it| it.to_ascii_lowercase().starts_with(&q))
                } else {
                    None
                };

                let mut items_wrap = div()
                    .w_full()
                    .min_h_full()
                    .py(px(CB_CONTENT_MARGIN_Y))
                    .px(px(5.0))
                    .flex()
                    .flex_col()
                    .on_scroll(move |ev: &ScrollEvent, window, cx| {
                        let (dx, dy, smooth) = scroll_event_delta(ev, false, true);
                        if FluentAnimator::scroll_wheel(
                            popup_key, dx, dy, smooth, false, true, window, cx,
                        ) {
                            cx.stop_propagation();
                        }
                    });

                for (i, item) in self.items.into_iter().enumerate() {
                    let is_sel = selected == Some(i);
                    let is_match = !is_sel && prefix_match_idx == Some(i);
                    let cb = on_select.clone();
                    let st_pick = edit_state_pick.clone();
                    let item_text = item.clone();
                    let mut row = div()
                        .id(ElementId::Name(format!("{id_str}-opt-{i}").into()))
                        .h(px(CB_ROW_H - 4.0))
                        .my(px(2.0))
                        .pl(px(0.0))
                        .pr(px(11.0))
                        .rounded(px(3.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .bg(if is_sel || is_match {
                            subtle_hover
                        } else {
                            gpui::transparent_black()
                        })
                        .hover(move |s| s.bg(subtle_hover))
                        .child(div().w(px(3.0)).h(px(16.0)).rounded_full().bg(if is_sel {
                            accent
                        } else {
                            gpui::transparent_black()
                        }))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(text_primary)
                                .whitespace_nowrap()
                                .child(item),
                        );
                    row = row.on_click(move |_, w, cx| {
                        if let Some(ref st) = st_pick {
                            let s_val = item_text.to_string();
                            st.update(cx, |s, cx| s.set_text(s_val, cx));
                        }
                        if let Some(ref cb) = cb {
                            cb(i, w, cx);
                        }
                    });
                    items_wrap = items_wrap.child(row);
                }

                let list_inner = div()
                    .id(ElementId::Name(format!("{id_str}-scroll").into()))
                    .track_scroll(&scroll_handle)
                    .w(px(popup_w))
                    .h(px((full_h - 2.0).max(1.0)))
                    .overflow_y_scroll()
                    .child(items_wrap);

                let raw_content_h = 2.0 * CB_CONTENT_MARGIN_Y + item_count as f32 * CB_ROW_H + 2.0;
                let needs_scrollbar = raw_content_h > full_h + 1.0;

                let mut list_container = div()
                    .relative()
                    .top(px(-split.visible_top))
                    .w_full()
                    .h(px((full_h - 2.0).max(1.0)))
                    .child(list_inner);

                if needs_scrollbar {
                    list_container = list_container.child(
                        scroll_bar(ElementId::Name(format!("{id_str}-vscroll").into()))
                            .horizontal(false)
                            .overlay(true)
                            .scroll_key(popup_key)
                            .scroll_handle(
                                scroll_handle.clone(),
                                raw_content_h - 2.0,
                                (full_h - 2.0).max(1.0),
                            ),
                    );
                }

                let mut popup_shell = div()
                    .id(ElementId::Name(format!("{id_str}-popup-shell").into()))
                    .w(px(popup_w))
                    .h(px(split.visible_h.max(1.0)))
                    .opacity(split.opacity)
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .bg(colors.flyout_background)
                    .border_1()
                    .border_color(colors.flyout_border)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(list_container);

                if let Some(on_dismiss) = on_toggle {
                    popup_shell = popup_shell.on_mouse_down_out(move |_, w, cx| {
                        on_dismiss(false, w, cx);
                    });
                }

                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(popup_shell),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }

        root.child(anchor_wrap)
    }
}

pub fn combo_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ComboBox {
    ComboBox::new(id, items)
}

const FLUX_RATING_CAPTION_GAP: f32 = 12.0;

#[derive(Default)]
struct RatingPointer {
    hovered: HashMap<u64, f64>,
    pressed: Option<RatingPress>,
    focus_handles: HashMap<u64, FocusHandle>,
}

struct RatingPress {
    key: u64,
    hover_value: f64,
    strip_left: f32,
    strip_w: f32,
    max_rating: i32,
    old_value: f64,
    is_clear_enabled: bool,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl Global for RatingPointer {}

impl RatingPointer {
    fn global_mut(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn focus_handle(key: u64, cx: &mut App) -> FocusHandle {
        if let Some(handle) = cx
            .try_global::<Self>()
            .and_then(|s| s.focus_handles.get(&key).cloned())
        {
            return handle;
        }
        let handle = cx.focus_handle();
        Self::global_mut(cx)
            .focus_handles
            .insert(key, handle.clone());
        handle
    }

    fn preview_value(key: u64, enabled: bool, read_only: bool, cx: &App) -> f64 {
        if !enabled || read_only {
            return -1.0;
        }
        let Some(state) = cx.try_global::<Self>() else {
            return -1.0;
        };
        if let Some(press) = state.pressed.as_ref().filter(|p| p.key == key) {
            return press.hover_value;
        }
        state.hovered.get(&key).copied().unwrap_or(-1.0)
    }
}

fn rating_coerce(v: f64, max_rating: i32) -> f64 {
    if v < 0.0 {
        return -1.0;
    }
    if v <= 1.0 {
        return 1.0;
    }
    let hi = max_rating as f64;
    if v > hi { hi } else { v }
}

fn rating_committed_value(
    v: f64,
    old: f64,
    max_rating: i32,
    is_clear_enabled: bool,
    from_mouse: bool,
) -> f64 {
    if !is_clear_enabled && v <= 0.0 {
        return 1.0;
    }
    if v == old && is_clear_enabled && (v != max_rating as f64 || from_mouse) {
        return -1.0;
    }
    if v > 0.0 { v } else { -1.0 }
}

fn rating_value_at(local_x: f32, strip_w: f32, max_rating: i32, pointer_down: bool) -> f64 {
    if strip_w <= 0.0 {
        return -1.0;
    }
    if !pointer_down && (local_x < 0.0 || local_x > strip_w) {
        return -1.0;
    }
    let pct = ((local_x as f64) / (strip_w as f64)).max(0.0);
    let v = (pct * max_rating as f64).ceil();
    v.min(max_rating as f64)
}

fn rating_next_for_set(
    v: f64,
    old: f64,
    max_rating: i32,
    is_clear_enabled: bool,
    from_mouse: bool,
) -> Option<f64> {
    let clamped = v.clamp(0.0, max_rating as f64);
    if old <= -1.0 && clamped == 0.0 {
        return None;
    }
    Some(rating_committed_value(
        clamped,
        old,
        max_rating,
        is_clear_enabled,
        from_mouse,
    ))
}

fn rating_next_for_delta(
    old: f64,
    delta: i32,
    initial_set_value: i32,
    max_rating: i32,
    is_clear_enabled: bool,
) -> Option<f64> {
    if delta == 0 {
        return None;
    }
    let next = if old <= -1.0 {
        initial_set_value as f64
    } else if old.floor() != old {
        if delta < 0 {
            old.floor()
        } else {
            old.floor() + delta as f64
        }
    } else {
        old + delta as f64
    };
    rating_next_for_set(next, old, max_rating, is_clear_enabled, false)
}

/// WinUI 3 `RatingControl` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_rating.c`
/// and `vendor/fluxent/src/controls/draw/flux_value_record.c`.
#[derive(IntoElement)]
pub struct RatingControl {
    id: ElementId,
    value: f64,
    max: i32,
    placeholder_value: f64,
    initial_set_value: i32,
    caption: Option<SharedString>,
    read_only: bool,
    clearable: bool,
    enabled: bool,
    item_spacing: f32,
    star_size: f32,
    set_glyph: SharedString,
    unset_glyph: SharedString,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl RatingControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: -1.0,
            max: 5,
            placeholder_value: -1.0,
            initial_set_value: 1,
            caption: None,
            read_only: false,
            clearable: false,
            enabled: true,
            item_spacing: 8.0,
            star_size: 16.0,
            set_glyph: SharedString::from("StarFilled"),
            unset_glyph: SharedString::from("Star"),
            on_change: None,
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    pub fn max(mut self, max: i32) -> Self {
        self.max = max.max(1);
        self
    }

    pub fn placeholder_value(mut self, value: f64) -> Self {
        self.placeholder_value = value;
        self
    }

    pub fn initial_set_value(mut self, value: i32) -> Self {
        self.initial_set_value = value.max(1);
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn item_spacing(mut self, spacing: f32) -> Self {
        if spacing > 0.0 {
            self.item_spacing = spacing;
        }
        self
    }

    pub fn star_size(mut self, size: f32) -> Self {
        if size > 0.0 {
            self.star_size = size;
        }
        self
    }

    pub fn set_glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.set_glyph = glyph.into();
        self
    }

    pub fn unset_glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.unset_glyph = glyph.into();
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RatingControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let max_rating = self.max.max(1);
        let star_size = self.star_size;
        let gap = self.item_spacing;
        let strip_w = max_rating as f32 * star_size + (max_rating - 1) as f32 * gap;
        let value = if self.value > 0.0 {
            rating_coerce(self.value, max_rating)
        } else {
            -1.0
        };
        let placeholder_value = if self.placeholder_value != 0.0 {
            self.placeholder_value
        } else {
            -1.0
        };

        let key = anim_key(&self.id);
        let enabled = self.enabled;
        let read_only = self.read_only;
        let is_clear_enabled = self.clearable;
        let initial_set_value = self.initial_set_value;
        let hover_v = RatingPointer::preview_value(key, enabled, read_only, cx);
        let hovering = hover_v >= 0.0;
        let has_value = value >= 0.0;
        let display_v = if has_value {
            value
        } else {
            placeholder_value.max(0.0)
        };
        let fill_v = if hovering { hover_v } else { display_v };

        // Matches `rating_fill_color` and `rating_unselected_color` in `flux_value_record.c`.
        let fill_color = if !enabled {
            colors.text_disabled
        } else if hovering && !has_value {
            colors.ctrl_alt_fill_tertiary
        } else if has_value || hovering {
            colors.accent_default
        } else {
            colors.text_primary
        };
        let unselected_color = if enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };

        let (set_glyph, set_family) = resolve_icon(&self.set_glyph);
        let (unset_glyph, unset_family) = resolve_icon(&self.unset_glyph);
        let on_change = self.on_change;
        let focus_handle = if !read_only && enabled {
            Some(RatingPointer::focus_handle(key, cx))
        } else {
            None
        };

        let mut stars_row = div()
            .flex()
            .items_center()
            .gap(px(gap))
            .w(px(strip_w))
            .h(px(32.0));

        for i in 0..max_rating {
            let mut star_box = div()
                .relative()
                .w(px(star_size))
                .h(px(star_size))
                .flex_shrink_0()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(unset_family)
                        .text_size(px(icon_optical_size(star_size)))
                        .line_height(px(icon_optical_size(star_size)))
                        .text_color(unselected_color)
                        .child(unset_glyph.clone()),
                );

            let idx = i as f64;
            if idx < fill_v {
                if idx + 1.0 <= fill_v {
                    star_box = star_box.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(set_family)
                            .text_size(px(icon_optical_size(star_size)))
                            .line_height(px(icon_optical_size(star_size)))
                            .text_color(fill_color)
                            .child(set_glyph.clone()),
                    );
                } else {
                    let frac = (fill_v - fill_v.floor()) as f32;
                    star_box = star_box.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(px(star_size * frac))
                            .h(px(star_size))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(star_size))
                                    .h(px(star_size))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_family(set_family)
                                    .text_size(px(icon_optical_size(star_size)))
                                    .line_height(px(icon_optical_size(star_size)))
                                    .text_color(fill_color)
                                    .child(set_glyph.clone()),
                            ),
                    );
                }
            }

            stars_row = stars_row.child(star_box);
        }

        let mut strip = div()
            .relative()
            .w(px(strip_w))
            .h(px(32.0))
            .flex_shrink_0()
            .child(stars_row);

        if enabled && !read_only {
            let on_change_ptr = on_change.clone();
            let focus_ptr = focus_handle.clone();
            let pointer_layer = canvas(
                |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _cx| {
                    let strip_left = f32::from(bounds.origin.x);
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let state = RatingPointer::global_mut(cx);
                            if let Some(press) = state.pressed.as_mut().filter(|p| p.key == key) {
                                let local_x = f32::from(event.position.x) - press.strip_left;
                                let next_v =
                                    rating_value_at(local_x, press.strip_w, press.max_rating, true);
                                if (press.hover_value - next_v).abs() > f64::EPSILON {
                                    press.hover_value = next_v;
                                    state.hovered.insert(key, next_v);
                                    window.refresh();
                                }
                                return;
                            }
                            if hitbox.is_hovered(window) {
                                let local_x = f32::from(event.position.x) - strip_left;
                                let next_v = rating_value_at(local_x, strip_w, max_rating, false);
                                let prev = state.hovered.get(&key).copied().unwrap_or(-1.0);
                                if next_v >= 0.0 {
                                    if (prev - next_v).abs() > f64::EPSILON {
                                        state.hovered.insert(key, next_v);
                                        window.refresh();
                                    }
                                } else if state.hovered.remove(&key).is_some() {
                                    window.refresh();
                                }
                            } else if state.hovered.remove(&key).is_some() {
                                window.refresh();
                            }
                        }
                    });
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        let on_change = on_change_ptr.clone();
                        let focus_ptr = focus_ptr.clone();
                        move |event: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble
                                || event.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            cx.stop_propagation();
                            if let Some(fh) = focus_ptr.as_ref() {
                                window.focus(fh, cx);
                            }
                            let local_x = f32::from(event.position.x) - strip_left;
                            let v = rating_value_at(local_x, strip_w, max_rating, true);
                            let state = RatingPointer::global_mut(cx);
                            state.hovered.insert(key, v);
                            state.pressed = Some(RatingPress {
                                key,
                                hover_value: v,
                                strip_left,
                                strip_w,
                                max_rating,
                                old_value: value,
                                is_clear_enabled,
                                on_change: on_change.clone(),
                            });
                            window.refresh();
                        }
                    });
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |event: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                                return;
                            }
                            let taken = {
                                let state = RatingPointer::global_mut(cx);
                                if state.pressed.as_ref().is_some_and(|p| p.key == key) {
                                    let press = state.pressed.take();
                                    if !hitbox.is_hovered(window) {
                                        state.hovered.remove(&key);
                                    }
                                    press
                                } else {
                                    None
                                }
                            };
                            if let Some(press) = taken {
                                if press.hover_value >= 0.0 {
                                    if let Some(next) = rating_next_for_set(
                                        press.hover_value,
                                        press.old_value,
                                        press.max_rating,
                                        press.is_clear_enabled,
                                        true,
                                    ) {
                                        if let Some(cb) = press.on_change {
                                            cb(next, window, cx);
                                        }
                                    }
                                }
                                window.refresh();
                            }
                        }
                    });
                },
            )
            .absolute()
            .inset_0();
            strip = strip.child(pointer_layer);
        }

        let mut row = div()
            .id(self.id)
            .h(px(32.0))
            .flex()
            .items_center()
            .child(strip);

        if let Some(fh) = focus_handle {
            let on_change_key = on_change.clone();
            row = row
                .track_focus(&fh)
                .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                    let next = match ev.keystroke.key.as_str() {
                        "left" | "down" => rating_next_for_delta(
                            value,
                            -1,
                            initial_set_value,
                            max_rating,
                            is_clear_enabled,
                        ),
                        "right" | "up" => rating_next_for_delta(
                            value,
                            1,
                            initial_set_value,
                            max_rating,
                            is_clear_enabled,
                        ),
                        "home" => {
                            rating_next_for_set(0.0, value, max_rating, is_clear_enabled, false)
                        }
                        "end" => rating_next_for_set(
                            max_rating as f64,
                            value,
                            max_rating,
                            is_clear_enabled,
                            false,
                        ),
                        _ => return,
                    };
                    cx.stop_propagation();
                    if let (Some(next), Some(cb)) = (next, on_change_key.as_ref()) {
                        cb(next, w, cx);
                    }
                });
        }

        if let Some(caption) = self.caption {
            if !caption.is_empty() {
                row = row.child(
                    div()
                        .pl(px(FLUX_RATING_CAPTION_GAP))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(if enabled {
                            colors.text_secondary
                        } else {
                            colors.text_disabled
                        })
                        .child(caption),
                );
            }
        }
        row
    }
}

pub fn rating_control(id: impl Into<ElementId>) -> RatingControl {
    RatingControl::new(id)
}

/// WinUI 3 `ColorPicker` (interactive spectrum grid + hue strip + alpha slider + swatch & hex readout).
#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    color: Hsla,
    show_alpha: bool,
    on_change: Option<ColorCallback>,
}

impl ColorPicker {
    pub fn new(id: impl Into<ElementId>, color: Hsla) -> Self {
        Self {
            id: id.into(),
            color,
            show_alpha: true,
            on_change: None,
        }
    }

    pub fn show_alpha(mut self, show: bool) -> Self {
        self.show_alpha = show;
        self
    }

    pub fn on_change(mut self, f: impl Fn(Hsla, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ColorPicker {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let cur = self.color;
        let on_change = self.on_change;

        let mut spectrum = div()
            .w(px(240.0))
            .h(px(140.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .overflow_hidden()
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex()
            .flex_col();

        for row_i in 0..7 {
            let l = 0.85 - (row_i as f32 / 6.0) * 0.70;
            let mut row = div().flex_1().flex();
            for col_i in 0..12 {
                let s = 0.15 + (col_i as f32 / 11.0) * 0.85;
                let cell_color = hsla(cur.h, s, l, cur.a);
                let cb = on_change.clone();
                let mut cell = div()
                    .id(ElementId::Name(
                        format!("{id_str}-sp-{row_i}-{col_i}").into(),
                    ))
                    .flex_1()
                    .h_full()
                    .bg(cell_color);
                if let Some(cb) = cb {
                    cell = cell.on_click(move |_, w, cx| cb(cell_color, w, cx));
                }
                row = row.child(cell);
            }
            spectrum = spectrum.child(row);
        }

        let mut hue_bar = div()
            .w(px(240.0))
            .h(px(18.0))
            .rounded(px(4.0))
            .overflow_hidden()
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex();
        for hi in 0..18 {
            let h = hi as f32 / 18.0;
            let target = hsla(h, cur.s.max(0.65), cur.l.clamp(0.35, 0.65), cur.a);
            let cb = on_change.clone();
            let mut stop = div()
                .id(ElementId::Name(format!("{id_str}-hue-{hi}").into()))
                .flex_1()
                .h_full()
                .bg(hsla(h, 0.9, 0.5, 1.0));
            if let Some(cb) = cb {
                stop = stop.on_click(move |_, w, cx| cb(target, w, cx));
            }
            hue_bar = hue_bar.child(stop);
        }

        let rgba: gpui::Rgba = cur.into();
        let r = (rgba.r * 255.0).round() as u8;
        let g = (rgba.g * 255.0).round() as u8;
        let b = (rgba.b * 255.0).round() as u8;
        let a = (rgba.a * 255.0).round() as u8;
        let hex = format!("#{r:02X}{g:02X}{b:02X}{a:02X}");

        let mut root = div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(spectrum)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(48.0))
                                    .h(px(96.0))
                                    .rounded(px(metrics::CORNER_RADIUS))
                                    .bg(cur)
                                    .border_1()
                                    .border_color(colors.ctrl_stroke_default),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(hex),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(colors.text_secondary)
                                    .child(format!("R {r} G {g} B {b}")),
                            ),
                    ),
            )
            .child(hue_bar);

        if self.show_alpha {
            let alpha_cb = on_change.clone();
            root = root.child(
                Slider::new(ElementId::Name(format!("{id_str}-alpha").into()))
                    .header("Opacity")
                    .range(0.0, 100.0)
                    .step(5.0)
                    .value((cur.a * 100.0).round())
                    .width(240.0)
                    .on_change(move |v, w, cx| {
                        if let Some(ref cb) = alpha_cb {
                            cb(
                                hsla(cur.h, cur.s, cur.l, (v / 100.0).clamp(0.0, 1.0)),
                                w,
                                cx,
                            );
                        }
                    }),
            );
        }

        let presets: [(u8, u8, u8); 6] = [
            (0x00, 0x5F, 0xB8),
            (0x03, 0x83, 0x87),
            (0x10, 0x7C, 0x10),
            (0xCA, 0x50, 0x10),
            (0xC4, 0x2B, 0x1C),
            (0x88, 0x17, 0x98),
        ];
        let mut swatch_row = div().flex().items_center().gap(px(6.0));
        for (idx, (pr, pg, pb)) in presets.into_iter().enumerate() {
            let sw = rgb_bytes(pr, pg, pb);
            let cb = on_change.clone();
            let mut dot = div()
                .id(ElementId::Name(format!("{id_str}-preset-{idx}").into()))
                .size(px(24.0))
                .rounded(px(4.0))
                .bg(sw)
                .border_1()
                .border_color(colors.ctrl_stroke_default);
            if let Some(cb) = cb {
                dot = dot.on_click(move |_, w, cx| cb(sw, w, cx));
            }
            swatch_row = swatch_row.child(dot);
        }

        root.child(swatch_row)
    }
}

pub fn color_picker(id: impl Into<ElementId>, color: Hsla) -> ColorPicker {
    ColorPicker::new(id, color)
}

#[cfg(test)]
mod slider_tests {
    use super::{
        clamp_range_thumb, slider_tick_offsets, slider_value_from_main,
        slider_value_from_thumb_drag, slider_value_from_x, snap_slider,
    };

    #[test]
    fn snap_is_relative_to_min() {
        assert!((snap_slider(1.12, 0.0, 5.0, 0.25) - 1.0).abs() < 1e-4);
        assert!((snap_slider(100.0, 0.0, 100.0, 1.0) - 100.0).abs() < 1e-4);
        assert!((snap_slider(-10.0, 0.0, 100.0, 1.0) - 0.0).abs() < 1e-4);
    }

    #[test]
    fn absolute_x_maps_thumb_center_to_ends() {
        let thumb = 20.0;
        let width = 280.0;
        let origin = 10.0;
        let at_min =
            slider_value_from_x(origin + thumb * 0.5, origin, width, thumb, 0.0, 100.0, 1.0);
        let at_max = slider_value_from_x(
            origin + width - thumb * 0.5,
            origin,
            width,
            thumb,
            0.0,
            100.0,
            1.0,
        );
        assert!((at_min - 0.0).abs() < 1e-3);
        assert!((at_max - 100.0).abs() < 1e-3);
    }

    #[test]
    fn thumb_drag_keeps_grab_offset() {
        let thumb = 20.0;
        let width = 280.0;
        let moved = slider_value_from_thumb_drag(126.0, 100.0, 40.0, width, thumb, 0.0, 100.0, 1.0);
        // travel = 260px; 26px is 10% of the range.
        assert!((moved - 50.0).abs() < 1e-3);
    }

    #[test]
    fn vertical_minimum_sits_at_the_bottom() {
        let at_bottom = slider_value_from_main(200.0, 200.0, 160.0, true, 0.0, 100.0, 1.0);
        let at_top = slider_value_from_main(40.0, 200.0, 160.0, true, 0.0, 100.0, 1.0);
        assert!((at_bottom - 0.0).abs() < 1e-3);
        assert!((at_top - 100.0).abs() < 1e-3);
    }

    #[test]
    fn range_thumbs_cannot_cross() {
        assert!((clamp_range_thumb(0, 80.0, 70.0, 0.0, 100.0) - 70.0).abs() < 1e-4);
        assert!((clamp_range_thumb(1, 20.0, 30.0, 0.0, 100.0) - 30.0).abs() < 1e-4);
    }

    #[test]
    fn tick_marks_include_both_ends() {
        let offsets = slider_tick_offsets(100.0, 20.0, 200.0);
        assert_eq!(offsets.len(), 6);
        assert!((offsets[0] - 0.0).abs() < 1e-3);
        assert!((offsets[5] - 200.0).abs() < 1e-3);
    }

    #[test]
    fn rating_coercion_and_clear_semantics_match_fluxent() {
        use super::{rating_coerce, rating_next_for_set, rating_value_at};
        assert_eq!(rating_coerce(-1.0, 5), -1.0);
        assert_eq!(rating_coerce(0.4, 5), 1.0);
        assert_eq!(rating_coerce(3.5, 5), 3.5);
        assert_eq!(rating_coerce(9.0, 5), 5.0);

        // Clicking current rating clears back to -1.0 when clearable.
        assert_eq!(rating_next_for_set(3.0, 3.0, 5, true, true), Some(-1.0));
        // Clicking max rating clears back to -1.0 when from_mouse, but keyboard End keeps max.
        assert_eq!(rating_next_for_set(5.0, 5.0, 5, true, true), Some(-1.0));
        assert_eq!(rating_next_for_set(5.0, 5.0, 5, true, false), Some(5.0));
        // Unset + 0 is a no-op.
        assert_eq!(rating_next_for_set(0.0, -1.0, 5, true, true), None);
        // Non-clearable clamps 0 to 1.
        assert_eq!(rating_next_for_set(0.0, 3.0, 5, false, false), Some(1.0));
        // Hover value mapping along 112px strip (5 * 16 + 4 * 8).
        assert_eq!(rating_value_at(1.0, 112.0, 5, false), 1.0);
        assert_eq!(rating_value_at(60.0, 112.0, 5, false), 3.0);
        assert_eq!(rating_value_at(120.0, 112.0, 5, false), -1.0);
        assert_eq!(rating_value_at(120.0, 112.0, 5, true), 5.0);
    }
}
