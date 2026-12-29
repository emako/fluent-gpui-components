use crate::controls::callbacks::UiEvent;
use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Toggled, Window, div, px,
};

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

    pub fn next(self, three_state: bool) -> Self {
        match (self, three_state) {
            (Self::Unchecked, _) => Self::Checked,
            (Self::Checked, true) => Self::Indeterminate,
            (Self::Indeterminate, false) => Self::Checked,
            _ => Self::Unchecked,
        }
    }
    pub(crate) fn toggled(self) -> Toggled {
        match self {
            Self::Unchecked => Toggled::False,
            Self::Checked => Toggled::True,
            Self::Indeterminate => Toggled::Mixed,
        }
    }
    pub fn is_checked(self) -> bool {
        matches!(self, CheckState::Checked)
    }
}

/// State events are raised after a *committed* change, unlike a click
/// or a request to update a controlled state.
#[derive(Default)]
pub(super) struct CheckEvents {
    pub checked: Option<super::callbacks::UiAction>,
    pub unchecked: Option<super::callbacks::UiAction>,
    pub indeterminate: Option<super::callbacks::UiAction>,
}
impl CheckEvents {
    pub fn observe(self, key: u64, current: CheckState, w: &mut Window, cx: &mut App) {
        let previous = w
            .use_keyed_state(("button-checked", key), cx, |_, _| {
                std::cell::Cell::new(current)
            })
            .read(cx)
            .replace(current);
        if current == previous {
            return;
        }
        let callback = match current {
            CheckState::Checked => self.checked,
            CheckState::Unchecked => self.unchecked,
            CheckState::Indeterminate => self.indeterminate,
        };
        if let Some(cb) = callback {
            w.defer(cx, move |w, cx| cb(w, cx))
        }
    }
}

/// WinUI 3 `CheckBox` with exact C animation fidelity from `flux_toggle_record.c`:
/// - Linear-sRGB box fill & border tween
/// - Exact 3-point checkmark vector stroke trim animation (`19/60s` draw-on `(0.55, 0, 0, 1)`,
///   `4/60s` erase-off `(0.167, 0.167, 0.833, 0.833)`) painted via GPUI `canvas` + `PathBuilder`.
#[derive(IntoElement)]
pub struct CheckBox {
    id: ElementId,
    click_mode: crate::ClickMode,
    content: Option<gpui::AnyElement>,
    focus: Option<gpui::FocusHandle>,
    events: super::checkbox::CheckEvents,
    click: Option<super::callbacks::UiAction>,
    label: SharedString,
    state: CheckState,
    three_state: bool,
    enabled: bool,
    command: Option<crate::FluentCommand>,
    on_change: Option<UiEvent<CheckState>>,
    change_bool: Option<UiEvent<bool>>,
}

impl CheckBox {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            click_mode: Default::default(),
            content: None,
            focus: None,
            events: Default::default(),
            click: None,
            label: label.into(),
            state: CheckState::Unchecked,
            three_state: false,
            enabled: true,
            command: None,
            on_change: None,
            change_bool: None,
        }
    }

    pub fn click_mode(mut self, mode: crate::ClickMode) -> Self {
        self.click_mode = mode;
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
    pub fn focus_handle(mut self, handle: gpui::FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
    pub fn on_checked(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.checked = Some(Rc::new(f));
        self
    }
    pub fn on_unchecked(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.unchecked = Some(Rc::new(f));
        self
    }
    pub fn on_indeterminate(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.indeterminate = Some(Rc::new(f));
        self
    }
    pub fn command(mut self, c: crate::FluentCommand) -> Self {
        self.command = Some(c);
        self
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
        self.change_bool = Some(Rc::new(f));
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.enabled &= self.command.as_ref().is_none_or(|c| c.can_execute(cx));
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

        let next = self.state.next(self.three_state);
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

        #[cfg(feature = "test-support")]
        {
            root = root.relative().child(crate::anchor_bounds_tracker(key));
        }
        self.events.observe(key, self.state, window, cx);
        root = root.role(Role::CheckBox).aria_toggled(self.state.toggled());
        if !self.label.is_empty() {
            root = root.aria_label(self.label.clone());
        }
        if self.content.is_some() || !self.label.is_empty() {
            root = root.child(
                div().text_size(px(14.)).text_color(label_fg).child(
                    self.content
                        .unwrap_or_else(|| self.label.into_any_element()),
                ),
            );
        }
        if self.enabled {
            let activation = super::button::Activation {
                key,
                focus: self.focus,
                mode: self.click_mode,
                command: self.command,
                callback: Some(Rc::new(move |w, cx| {
                    if let Some(cb) = &self.change_bool {
                        cb(next.is_checked(), w, cx)
                    }
                    if let Some(cb) = &self.on_change {
                        cb(next, w, cx)
                    }
                    if let Some(cb) = &self.click {
                        cb(w, cx)
                    }
                })),
            };
            root = activation.bind(root, None, window, cx);
        } else {
            root = root.a11y_synthetic_children(|s| s.parent_node().set_disabled());
        }
        root
    }
}

pub fn checkbox(id: impl Into<ElementId>, label: impl Into<SharedString>) -> CheckBox {
    CheckBox::new(id, label)
}
