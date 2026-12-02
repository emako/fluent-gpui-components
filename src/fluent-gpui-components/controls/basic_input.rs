use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, Entity, Focusable, FontWeight, Global, HitboxBehavior,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, canvas, deferred, div, hsla, point, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_combo_centered_layout,
    compute_popup_position, control_chrome_layer, eval_popup_split_frame, step_popup_open_progress,
};
use crate::controls::text_input::TextInputState;
use crate::icon::font_icon;
use crate::motion::{
    ANIM_FAST_SECS, Easing, FluentAnimator, anim_key, clamp01, ease_out_quad, lerp_color, lerpf,
};
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type FloatCallback = Rc<dyn Fn(f32, &mut Window, &mut App)>;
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

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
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

        let (target_bg, flat_stroke, fg) = if !self.enabled {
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
                            colors.text_primary,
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
                            colors.text_primary,
                        )
                    }
                }
            }
        };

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
        }

        if self.enabled {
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
                });
            if let Some(cb) = self.on_click {
                el = el.on_click(move |_, w, cx| cb(w, cx));
            }
        }

        if let Some(icon) = self.icon {
            el = el.child(font_icon(icon).size(14.0).color(fg));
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

pub fn repeat_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id, label)
}

/// WinUI 3 `HyperlinkButton` control.
#[derive(IntoElement)]
pub struct HyperlinkButton {
    id: ElementId,
    label: SharedString,
    enabled: bool,
    on_click: Option<ClickCallback>,
}

impl HyperlinkButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled: true,
            on_click: None,
        }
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
        let bg = lerp_color(
            lerp_color(
                gpui::transparent_black(),
                colors.subtle_fill_secondary,
                st.hover,
            ),
            colors.subtle_fill_tertiary,
            st.press,
        );
        let fg = if !self.enabled {
            colors.accent_text_disabled
        } else {
            lerp_color(
                colors.accent_text_primary,
                colors.accent_text_tertiary,
                st.press,
            )
        };

        let mut el = div()
            .id(self.id)
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .bg(bg)
            .text_size(px(14.0))
            .text_color(fg)
            .flex_shrink_0();

        if self.enabled {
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
                });
            if let Some(cb) = self.on_click {
                el = el.on_click(move |_, w, cx| cb(w, cx));
            }
        }
        el.child(self.label)
    }
}

pub fn hyperlink_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> HyperlinkButton {
    HyperlinkButton::new(id, label)
}

/// WinUI 3 `DropDownButton` with animated down-chevron bounce (`flux_rec_combo_chevron`).
#[derive(IntoElement)]
pub struct DropDownButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    enabled: bool,
    on_click: Option<ClickCallback>,
}

impl DropDownButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            enabled: true,
            on_click: None,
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
}

impl RenderOnce for DropDownButton {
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
        let use_elevation = self.enabled && !pressed;

        let mut el = div()
            .id(self.id)
            .relative()
            .min_h(px(32.0))
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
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

        if self.enabled {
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
                });
            if let Some(cb) = self.on_click {
                el = el.on_click(move |_, w, cx| cb(w, cx));
            }
        }
        if let Some(icon) = self.icon {
            el = el.child(font_icon(icon).size(14.0).color(fg));
        }
        el.child(self.label).child(
            div()
                .relative()
                .top(px(bounce_y))
                .child(font_icon("ChevronDown").size(10.0).color(fg)),
        )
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
                .cursor_pointer()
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
            primary = primary.child(font_icon(icon).size(14.0).color(fg));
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
                    .child(font_icon("ChevronDown").size(10.0).color(fg)),
            );
        if self.enabled {
            secondary = secondary
                .cursor_pointer()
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

fn slider_travel(width: f32, thumb: f32) -> f32 {
    (width - thumb).max(1.0)
}

/// Map a pointer x to a value, with the thumb center traveling `[origin + thumb/2, origin + width - thumb/2]`.
fn slider_value_from_x(
    pointer_x: f32,
    origin_x: f32,
    width: f32,
    thumb: f32,
    min: f32,
    max: f32,
    step: f32,
) -> f32 {
    let travel = slider_travel(width, thumb);
    let start = origin_x + thumb * 0.5;
    let t = ((pointer_x - start) / travel).clamp(0.0, 1.0);
    snap_slider(min + t * (max - min), min, max, step)
}

/// Thumb grab: keep the pointer-to-center offset and move the value by the pointer delta.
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

fn slider_pointer_on_thumb(
    pointer_x: f32,
    pointer_y: f32,
    bounds: Bounds<gpui::Pixels>,
    width: f32,
    visual_pct: f32,
    thumb: f32,
) -> bool {
    let travel = slider_travel(width, thumb);
    let center_x = f32::from(bounds.origin.x) + thumb * 0.5 + visual_pct.clamp(0.0, 1.0) * travel;
    let center_y = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
    let radius = thumb * 0.5;
    (pointer_x - center_x).abs() <= radius && (pointer_y - center_y).abs() <= radius
}

struct SliderCapture {
    key: u64,
    from_thumb: bool,
    origin_x: f32,
    value_at_start: f32,
    last: f32,
    tracking: bool,
    min: f32,
    max: f32,
    step: f32,
    on_change: Option<FloatCallback>,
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

    fn is_tracking(key: u64, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|state| state.capture.as_ref())
            .is_some_and(|cap| cap.key == key && cap.tracking)
    }

    fn begin(
        key: u64,
        pointer_x: f32,
        pointer_y: f32,
        bounds: Bounds<gpui::Pixels>,
        width: f32,
        thumb: f32,
        visual_pct: f32,
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        on_change: Option<FloatCallback>,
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

        let on_thumb =
            slider_pointer_on_thumb(pointer_x, pointer_y, bounds, width, visual_pct, thumb);
        let value_at_start = if on_thumb {
            min + visual_pct.clamp(0.0, 1.0) * (max - min)
        } else {
            value
        };
        Self::global_mut(cx).capture = Some(SliderCapture {
            key,
            from_thumb: on_thumb,
            origin_x: pointer_x,
            value_at_start,
            last: value,
            tracking: false,
            min,
            max,
            step,
            on_change,
        });
        FluentAnimator::set_pressed(key, true, window, cx);
        if !on_thumb {
            let snapped = slider_value_from_x(
                pointer_x,
                f32::from(bounds.origin.x),
                width,
                thumb,
                min,
                max,
                step,
            );
            Self::commit(key, snapped, window, cx);
        }
    }

    fn drag_to(
        key: u64,
        pointer_x: f32,
        origin_x: f32,
        width: f32,
        thumb: f32,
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

        let mut snapped_out = None;
        let mut callback = None;
        let mut refresh = false;
        {
            let cap = Self::global_mut(cx).capture.as_mut().unwrap();
            if !cap.tracking {
                if (pointer_x - cap.origin_x).abs() < SLIDER_DRAG_SLACK {
                    return;
                }
                cap.tracking = true;
                refresh = true;
            }
            let snapped = if cap.from_thumb {
                slider_value_from_thumb_drag(
                    pointer_x,
                    cap.origin_x,
                    cap.value_at_start,
                    width,
                    thumb,
                    cap.min,
                    cap.max,
                    cap.step,
                )
            } else {
                slider_value_from_x(
                    pointer_x, origin_x, width, thumb, cap.min, cap.max, cap.step,
                )
            };
            if (cap.last - snapped).abs() > 1e-4 {
                cap.last = snapped;
                snapped_out = Some(snapped);
                callback = cap.on_change.clone();
                refresh = true;
            }
        }
        if refresh {
            window.refresh();
        }
        if let (Some(snapped), Some(cb)) = (snapped_out, callback) {
            cb(snapped, window, cx);
        }
    }

    fn commit(key: u64, snapped: f32, window: &mut Window, cx: &mut App) {
        let callback = {
            let Some(cap) = Self::global_mut(cx).capture.as_mut() else {
                return;
            };
            if cap.key != key || (cap.last - snapped).abs() <= 1e-4 {
                return;
            }
            cap.last = snapped;
            cap.on_change.clone()
        };
        if let Some(cb) = callback {
            cb(snapped, window, cx);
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

/// WinUI 3 `Slider` with exact `flux_value_record.c` inner thumb scale animation
/// (`0.86` normal -> `1.167` hover -> `0.71` pressed) + smooth value glide.
/// Dragging the thumb keeps the grab offset; clicking the track jumps to that point.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    header: Option<SharedString>,
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    width: f32,
    enabled: bool,
    show_value: bool,
    on_change: Option<FloatCallback>,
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
            width: 240.0,
            enabled: true,
            show_value: true,
            on_change: None,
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

    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.001);
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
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
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let span = (self.max - self.min).max(1e-5);
        let target_pct = clamp01((self.value - self.min) / span);
        // While the pointer is dragging, skip the value glide so the thumb stays under the cursor.
        let glide = if SliderPointer::is_tracking(key, cx) {
            0.0
        } else {
            0.110
        };
        let pct = FluentAnimator::step_scalar(key, target_pct, glide, Easing::OutQuad, window, cx);
        let thumb_scale = FluentAnimator::step_slider_scale(key, self.enabled, window, cx);

        let accent = if self.enabled {
            colors.accent_default
        } else {
            colors.accent_disabled
        };
        let track_bg = colors.ctrl_strong_fill_disabled;
        let thumb_outer = colors.ctrl_solid_fill_default;
        let thumb_border = colors.ctrl_stroke_secondary;
        let width = self.width;
        let track_h = 28.0;
        let thumb_size = metrics::SLIDER_THUMB_OUTER;
        let inner_d = metrics::SLIDER_THUMB_INNER * thumb_scale;
        let thumb_left = pct * (width - thumb_size);
        let thumb_top = (track_h - thumb_size) * 0.5;

        let min = self.min;
        let max = self.max;
        let step = self.step;
        let value = self.value;
        let enabled = self.enabled;
        let on_change = self.on_change;

        let pointer_layer = canvas(
            |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _cx| {
                let origin_x = f32::from(bounds.origin.x);
                window.on_mouse_event({
                    let on_change = on_change.clone();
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
                        SliderPointer::begin(
                            key,
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            bounds,
                            width,
                            thumb_size,
                            pct,
                            value,
                            min,
                            max,
                            step,
                            on_change.clone(),
                            window,
                            cx,
                        );
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    // Button-up moves release a drag that never saw mouse-up (for example after
                    // the pointer left the window). Real drags report the left button via MK_LBUTTON.
                    if !event.dragging() {
                        SliderPointer::end_any(window, cx);
                        return;
                    }
                    SliderPointer::drag_to(
                        key,
                        f32::from(event.position.x),
                        origin_x,
                        width,
                        thumb_size,
                        window,
                        cx,
                    );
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
        .w(px(width))
        .h(px(track_h));

        let mut track = div()
            .id(self.id)
            .relative()
            .w(px(width))
            .h(px(track_h))
            .flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(px(4.0))
                    .rounded_full()
                    .bg(track_bg)
                    .overflow_hidden()
                    .child(div().h_full().w(gpui::relative(pct)).bg(accent)),
            )
            .child(pointer_layer)
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px(thumb_top))
                    .size(px(thumb_size))
                    .rounded_full()
                    .bg(thumb_outer)
                    .border_1()
                    .border_color(thumb_border)
                    .shadow_xs()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(inner_d)).rounded_full().bg(accent)),
            );

        if enabled {
            track = track
                .cursor_pointer()
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx));
        }

        let mut col = div().flex().flex_col().gap(px(4.0));
        if self.header.is_some() || self.show_value {
            let mut hdr = div()
                .w(px(width))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(13.0));
            if let Some(header) = self.header {
                hdr = hdr.child(div().text_color(colors.text_primary).child(header));
            } else {
                hdr = hdr.child(div());
            }
            if self.show_value {
                let formatted = if (self.step - 1.0).abs() < 1e-4 {
                    format!("{}", self.value.round() as i32)
                } else {
                    format!("{:.2}", self.value)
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
            (s.text().to_string(), s.cursor(), fh.is_focused(window))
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
            .child(control_chrome_layer(
                bg,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                use_elevation,
                false,
                is_dark,
                colors.clone(),
            ))
            .child(anchor_bounds_tracker(key));

        if let Some(w) = self.width {
            trigger = trigger.w(px(w));
        }

        if let Some(ref edit_state) = self.editable_state {
            let focus_handle = edit_state.read(cx).focus_handle(cx);
            let is_empty = edit_text.is_empty();
            let text_content = if is_empty {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .overflow_hidden()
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
                    .children(
                        edit_focused.then(|| div().w(px(1.5)).h(px(16.0)).bg(accent).ml(px(1.0))),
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
                    .children(edit_focused.then(|| div().w(px(1.5)).h(px(16.0)).bg(accent)))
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
                        .child(font_icon("ChevronDown").size(10.0).color(chevron_fg)),
                );

            if self.enabled {
                chevron_btn = chevron_btn
                    .cursor_pointer()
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

            trigger = trigger.child(editor_zone).child(chevron_btn).child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(1.0))
                    .right(px(1.0))
                    .h(px(if edit_focused { 2.0 } else { 1.0 }))
                    .rounded_b(px(metrics::CORNER_RADIUS))
                    .bg(if !self.enabled {
                        gpui::transparent_black()
                    } else if edit_focused {
                        accent
                    } else {
                        colors.ctrl_strong_stroke_default
                    }),
            );

            if self.enabled {
                trigger =
                    trigger.on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx));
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
                        .child(font_icon("ChevronDown").size(10.0).color(chevron_fg)),
                );

            if self.enabled {
                let on_toggle_click = on_toggle.clone();
                trigger = trigger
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

                let mut list_inner = div()
                    .id(ElementId::Name(format!("{id_str}-scroll").into()))
                    .track_scroll(&scroll_handle)
                    .w(px(popup_w))
                    .h(px((full_h - 2.0).max(1.0)))
                    .py(px(CB_CONTENT_MARGIN_Y))
                    .px(px(5.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col();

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
                        .cursor_pointer()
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
                    list_inner = list_inner.child(row);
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
                    .child(
                        div()
                            .relative()
                            .top(px(-split.visible_top))
                            .w_full()
                            .child(list_inner),
                    );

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

/// WinUI 3 `RatingControl` (interactive 5-star rating with clearable toggle and caption).
#[derive(IntoElement)]
pub struct RatingControl {
    id: ElementId,
    value: i32,
    max: i32,
    caption: Option<SharedString>,
    read_only: bool,
    clearable: bool,
    on_change: Option<Rc<dyn Fn(i32, &mut Window, &mut App)>>,
}

impl RatingControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: 3,
            max: 5,
            caption: None,
            read_only: false,
            clearable: true,
            on_change: None,
        }
    }

    pub fn value(mut self, value: i32) -> Self {
        self.value = value;
        self
    }

    pub fn max(mut self, max: i32) -> Self {
        self.max = max.max(1);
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

    pub fn on_change(mut self, f: impl Fn(i32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RatingControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let filled_color = colors.accent_default;
        let empty_color = colors.text_tertiary;
        let on_change = self.on_change;

        let mut row = div().id(self.id).flex().items_center().gap(px(4.0));
        for star in 1..=self.max {
            let filled = star <= self.value;
            let next_val = if self.clearable && star == self.value {
                0
            } else {
                star
            };
            let cb = on_change.clone();
            let mut btn = div()
                .id(ElementId::Name(format!("{id_str}-star-{star}").into()))
                .size(px(26.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    font_icon(if filled { "StarFilled" } else { "Star" })
                        .size(18.0)
                        .color(if filled { filled_color } else { empty_color }),
                );
            if !self.read_only {
                let hover_bg = colors.subtle_fill_secondary;
                btn = btn.cursor_pointer().hover(move |s| s.bg(hover_bg));
                if let Some(cb) = cb {
                    btn = btn.on_click(move |_, w, cx| cb(next_val, w, cx));
                }
            }
            row = row.child(btn);
        }

        if let Some(caption) = self.caption {
            row = row.child(
                div()
                    .pl(px(8.0))
                    .text_size(px(12.0))
                    .text_color(colors.text_secondary)
                    .child(caption),
            );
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
                    .bg(cell_color)
                    .cursor_pointer();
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
                .bg(hsla(h, 0.9, 0.5, 1.0))
                .cursor_pointer();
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
                .border_color(colors.ctrl_stroke_default)
                .cursor_pointer();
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
    use super::{slider_value_from_thumb_drag, slider_value_from_x, snap_slider};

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
}
