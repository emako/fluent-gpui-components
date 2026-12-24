use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Toggled, Window, div, px,
};

use crate::controls::interaction::click_target;
use crate::motion::{FluentAnimator, anim_key, lerp_color, lerpf};
use crate::theme::{ActiveFluentTheme, metrics};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// WinUI 3 `ToggleSwitch` with exact `flux_toggle_record.c` animation:
/// - Linear-sRGB track crossfade & fading off-border
/// - Smooth knob travel (`off_x -> on_x`) + press travel extension (`±3px`)
/// - Hover grow (`12 -> 14px`) + press horizontal stretch (`14 -> 17px`)!
#[derive(IntoElement)]
pub struct ToggleSwitch {
    settings: Option<crate::TemplateSettingsHandle<ToggleSwitchTemplateSettings>>,
    id: ElementId,
    header_placement: crate::ControlHeaderPlacement,
    header: Option<SharedString>,
    header_el: Option<gpui::AnyElement>,
    on_el: Option<gpui::AnyElement>,
    off_el: Option<gpui::AnyElement>,
    on_label: SharedString,
    off_label: SharedString,
    label_on_left: bool,
    is_on: bool,
    enabled: bool,
    on_change: Option<BoolCallback>,
}

impl ToggleSwitch {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<ToggleSwitchTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            settings: None,
            id: id.into(),
            header_placement: Default::default(),
            header: None,
            header_el: None,
            on_el: None,
            off_el: None,
            on_label: SharedString::from("On"),
            off_label: SharedString::from("Off"),
            label_on_left: false,
            is_on: false,
            enabled: true,
            on_change: None,
        }
    }

    pub fn header_placement(mut self, placement: crate::ControlHeaderPlacement) -> Self {
        self.header_placement = placement;
        self
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn header_element(mut self, el: impl IntoElement) -> Self {
        self.header_el = Some(el.into_any_element());
        self
    }
    pub fn on_content(mut self, el: impl IntoElement) -> Self {
        self.on_el = Some(el.into_any_element());
        self
    }
    pub fn off_content(mut self, el: impl IntoElement) -> Self {
        self.off_el = Some(el.into_any_element());
        self
    }
    pub fn labels(mut self, off: impl Into<SharedString>, on: impl Into<SharedString>) -> Self {
        self.off_label = off.into();
        self.on_label = on.into();
        self
    }

    /// Put the track at the trailing edge, as in a Toolkit SettingsCard.
    pub fn label_on_left(mut self, left: bool) -> Self {
        self.label_on_left = left;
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

        if let Some(settings) = self.settings {
            settings.publish(
                key,
                ToggleSwitchTemplateSettings {
                    knob_current_to_on_offset: on_x - thumb_x,
                    knob_current_to_off_offset: off_x - thumb_x,
                    knob_on_to_off_offset: off_x - on_x,
                    knob_off_to_on_offset: on_x - off_x,
                    curtain_current_to_on_offset: track_w * (1. - st.check),
                    curtain_current_to_off_offset: -track_w * st.check,
                    curtain_on_to_off_offset: -track_w,
                    curtain_off_to_on_offset: track_w,
                },
                window,
            );
        }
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
                div().text_size(px(14.0)).text_color(label_fg).child(
                    (if self.is_on { self.on_el } else { self.off_el })
                        .unwrap_or_else(|| state_label.into_any_element()),
                ),
            );

        if self.label_on_left {
            row = row.flex_row_reverse().min_h(px(36.0));
        }
        if self.enabled {
            row = click_target(row, key, window, cx)
                .role(Role::Switch)
                .aria_toggled(if self.is_on {
                    Toggled::True
                } else {
                    Toggled::False
                });
            if let Some(cb) = self.on_change {
                row = row.on_click(move |_, w, cx| cb(next, w, cx));
            }
        }

        let header = self
            .header_el
            .or_else(|| self.header.map(|s| s.into_any_element()))
            .map(|el| {
                div()
                    .text_size(px(14.))
                    .text_color(label_fg)
                    .child(el)
                    .into_any_element()
            });
        self.header_placement.wrap(header, row, 6.)
    }
}

pub fn toggle_switch(id: impl Into<ElementId>) -> ToggleSwitch {
    ToggleSwitch::new(id)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToggleSwitchTemplateSettings {
    pub knob_current_to_on_offset: f32,
    pub knob_current_to_off_offset: f32,
    pub knob_on_to_off_offset: f32,
    pub knob_off_to_on_offset: f32,
    /// The GPUI track fades rather than presenting a separate curtain.
    /// These offsets express that same transition as a clipped translation.
    pub curtain_current_to_on_offset: f32,
    pub curtain_current_to_off_offset: f32,
    pub curtain_on_to_off_offset: f32,
    pub curtain_off_to_on_offset: f32,
}
