use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::animated_icon::action_icon;
use crate::controls::interaction::click_target;
use crate::controls::primitives::control_chrome_layer;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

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
    animated_icon: Option<crate::AnimatedIconSource>,
    icon_checked: Option<bool>,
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
            animated_icon: None,
            icon_checked: None,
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
        self.animated_icon = None;
        self.icon = Some(icon.into());
        self
    }

    /// Animate the icon in response to interaction with the whole button.
    pub fn animated_icon(mut self, source: crate::AnimatedIconSource) -> Self {
        self.icon = None;
        self.animated_icon = Some(source);
        self
    }

    pub fn icon_checked(mut self, checked: bool) -> Self {
        self.icon_checked = Some(checked);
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
            .id(self.id.clone())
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

        if let Some(source) = self.animated_icon {
            let mut icon = crate::animated_icon(self.id, source)
                .enabled(self.enabled)
                .color(fg);
            if let Some(checked) = self.icon_checked {
                icon = icon.checked(checked);
            }
            let (button, glyph) = icon.bind(el, window, cx);
            el = button.child(glyph);
        } else if let Some(icon) = self.icon {
            let (button, glyph) = action_icon(
                el,
                icon,
                16.0,
                fg,
                self.enabled && self.on_click.is_some(),
                window,
                cx,
            );
            el = button.child(glyph);
        }

        if self.enabled {
            el = click_target(el, key, window, cx).role(Role::Button);
            if let Some(cb) = self.on_click {
                el = el.on_click(move |_, w, cx| cb(w, cx));
            }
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

/// Copy text to the clipboard and play the WinUI Gallery success animation.
pub fn copy_button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Button {
    let text = text.into();
    icon_button(id, "Copy")
        .width(30.0)
        .height(30.0)
        .on_click(move |_, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
        })
}

pub fn icon_button(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Button {
    Button::new(id, "").icon(icon)
}
