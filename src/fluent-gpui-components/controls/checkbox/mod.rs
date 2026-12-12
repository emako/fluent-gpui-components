use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, PathBuilder, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, point, px,
};

use crate::motion::{FluentAnimator, anim_key, clamp01, lerp_color, lerpf};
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
