use crate::controls::callbacks::UiEvent;
use std::rc::Rc;

use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 `SplitButton` / `ToggleSplitButton` with smooth checked color crossfade & chevron bounce.
#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    swatch: Option<Hsla>,
    checked: bool,
    flyout: Option<crate::Flyout>,
    enabled: bool,
    command: Option<crate::FluentCommand>,
    checked_changed: Option<UiEvent<bool>>,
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
            flyout: None,
            enabled: true,
            command: None,
            checked_changed: None,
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

    pub fn flyout(mut self, f: crate::Flyout) -> Self {
        self.flyout = Some(f);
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

    pub fn command(mut self, c: crate::FluentCommand) -> Self {
        self.command = Some(c);
        self
    }
    pub fn on_checked_changed(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.checked_changed = Some(Rc::new(f));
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.enabled &= self.command.as_ref().is_none_or(|c| c.can_execute(cx));
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let sec_id = ElementId::Name(format!("{id_str}-secondary").into());
        let sec_key = anim_key(&sec_id);

        let flyout = self
            .flyout
            .as_mut()
            .map(|f| f.keyboard_opener(key, window, cx));
        let open = self.on_secondary.clone();
        let can_open = self.command.clone();
        let open_key = move |ev: &gpui::KeyDownEvent, w: &mut Window, cx: &mut App| {
            if (ev.keystroke.key == "f4"
                || (ev.keystroke.modifiers.alt && ev.keystroke.key == "down"))
                && (flyout.is_some() || open.is_some())
                && can_open.as_ref().is_none_or(|c| c.can_execute(cx))
            {
                if let Some(show) = &flyout {
                    show(w, cx)
                }
                if let Some(cb) = &open {
                    cb(w, cx)
                }
                cx.stop_propagation();
            }
        };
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
            primary = crate::controls::interaction::click_target(primary, key, window, cx)
                .role(gpui::Role::Button)
                .on_key_down(open_key.clone())
                .on_click(move |_, w, cx| {
                    if self.command.as_ref().is_some_and(|cmd| !cmd.execute(w, cx)) {
                        return;
                    }
                    if let Some(cb) = &self.checked_changed {
                        cb(!self.checked, w, cx)
                    }
                    if let Some(cb) = &self.on_primary {
                        cb(w, cx)
                    }
                });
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
                    .child(crate::controls::animated_icon::down_icon(
                        bounce_y, fg, 12.0,
                    )),
            );
        if self.enabled {
            secondary = crate::controls::interaction::click_target(secondary, sec_key, window, cx)
                .on_key_down(open_key)
                .role(gpui::Role::Button)
                .hover(move |s| s.bg(bg_hover))
                .active(move |s| s.bg(bg_active));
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
            .child(
                if self.enabled
                    && let Some(f) = self.flyout
                {
                    f.button_trigger(secondary).into_any_element()
                } else {
                    secondary.into_any_element()
                },
            )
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
