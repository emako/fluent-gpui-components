use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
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
    click_mode: crate::ClickMode,
    events: super::checkbox::CheckEvents,
    click: Option<super::callbacks::UiAction>,
    label: SharedString,
    checked: bool,
    controlled: bool,
    focus: Option<gpui::FocusHandle>,
    group: Option<SharedString>,
    content: Option<gpui::AnyElement>,
    command: Option<crate::FluentCommand>,
    enabled: bool,
    on_select: Option<ClickCallback>,
}

impl RadioButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            click_mode: Default::default(),
            events: Default::default(),
            click: None,
            label: label.into(),
            checked: false,
            controlled: false,
            focus: None,
            group: None,
            content: None,
            command: None,
            enabled: true,
            on_select: None,
        }
    }

    /// Bind a named, window-local group. Use RadioButtons for arrow navigation.
    pub fn group_name(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }
    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.content = Some(el.into_any_element());
        self
    }
    pub fn focus_handle(self, handle: gpui::FocusHandle) -> Self {
        self.focus(handle)
    }
    pub(crate) fn focus(mut self, fh: gpui::FocusHandle) -> Self {
        self.focus = Some(fh);
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self.controlled = true;
        self
    }

    /// Read the active member of a named group in this window.
    pub fn group_selection(
        group: impl Into<SharedString>,
        window: &Window,
        cx: &App,
    ) -> Option<ElementId> {
        cx.try_global::<Groups>()?
            .0
            .get(&(window.window_handle().window_id(), group.into()))
            .and_then(|weak| weak.upgrade())
            .and_then(|selected| selected.borrow().clone())
    }
    pub fn click_mode(mut self, mode: crate::ClickMode) -> Self {
        self.click_mode = mode;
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
    pub fn command(mut self, command: crate::FluentCommand) -> Self {
        self.command = Some(command);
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

type GroupId = (gpui::WindowId, SharedString);
type Active = std::cell::RefCell<Option<ElementId>>;
#[derive(Default)]
struct Groups(std::collections::HashMap<GroupId, std::rc::Weak<Active>>);
impl gpui::Global for Groups {}

struct Member {
    group: GroupId,
    key: ElementId,
    selected: Rc<Active>,
}
impl Drop for Member {
    fn drop(&mut self) {
        if self.selected.borrow().as_ref() == Some(&self.key) {
            self.selected.take();
        }
    }
}
impl Member {
    fn bind(key: ElementId, group: GroupId, window: &mut Window, cx: &mut App) -> Rc<Active> {
        if !cx.has_global::<Groups>() {
            cx.set_global(Groups::default());
        }
        window.with_global_id(key.clone(), |id, w| {
            w.with_element_state(id, |current: Option<Self>, _| {
                let member = current.filter(|m| m.group == group).unwrap_or_else(|| {
                    let groups = &mut cx.global_mut::<Groups>().0;
                    groups.retain(|_, entry| entry.strong_count() > 0);
                    let selected = groups
                        .get(&group)
                        .and_then(|weak| weak.upgrade())
                        .unwrap_or_default();
                    groups.insert(group.clone(), Rc::downgrade(&selected));
                    Self {
                        group,
                        key,
                        selected,
                    }
                });
                (member.selected.clone(), member)
            })
        })
    }
}

impl RenderOnce for RadioButton {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.enabled &= self.command.as_ref().is_none_or(|cmd| cmd.can_execute(cx));
        let key = anim_key(&self.id);
        let id = self.id.clone();
        let group = self.group.map(|name| {
            Member::bind(
                id.clone(),
                (window.window_handle().window_id(), name),
                window,
                cx,
            )
        });
        if let Some(active) = &group {
            if self.controlled {
                if self.checked {
                    active.replace(Some(id.clone()));
                } else if active.borrow().as_ref() == Some(&id) {
                    active.take();
                }
            } else {
                self.checked = active.borrow().as_ref() == Some(&id);
            }
        }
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

        self.events
            .observe(key, crate::CheckState::from_bool(self.checked), window, cx);
        let mut root = div()
            .id(self.id)
            .min_h(px(32.0))
            .flex()
            .items_center()
            .gap(px(metrics::RADIO_GAP))
            .role(gpui::Role::RadioButton)
            .aria_label(self.label.clone())
            .aria_toggled(crate::CheckState::from_bool(self.checked).toggled())
            .child(circle)
            .child(
                div().text_size(px(14.0)).text_color(label_fg).child(
                    self.content
                        .unwrap_or_else(|| self.label.into_any_element()),
                ),
            );

        if self.enabled {
            let activation = super::button::Activation {
                key,
                mode: self.click_mode,
                focus: self.focus,
                command: self.command,
                callback: Some(Rc::new(move |w, cx| {
                    if !self.controlled
                        && let Some(g) = &group
                    {
                        g.replace(Some(id.clone()));
                        w.refresh()
                    }
                    if let Some(cb) = &self.on_select {
                        cb(w, cx)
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

pub fn radio_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> RadioButton {
    RadioButton::new(id, label)
}
