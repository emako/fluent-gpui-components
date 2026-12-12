use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::motion::{FluentAnimator, anim_key, ease_out_quad, lerp_color, lerpf};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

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
