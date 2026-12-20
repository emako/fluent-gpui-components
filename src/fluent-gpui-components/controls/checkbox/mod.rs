use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Toggled, Window, div, px,
};

use crate::controls::interaction::click_target;
use crate::motion::{FluentAnimator, anim_key, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics};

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
        let check_canvas = crate::controls::animated_icon::accept(
            metrics::CHECKBOX_SIZE,
            glyph_fg,
            trim_from,
            trim_to,
            is_indet,
        );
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
            root = click_target(root, key, window, cx)
                .role(Role::CheckBox)
                .aria_toggled(match self.state {
                    CheckState::Unchecked => Toggled::False,
                    CheckState::Checked => Toggled::True,
                    CheckState::Indeterminate => Toggled::Mixed,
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
