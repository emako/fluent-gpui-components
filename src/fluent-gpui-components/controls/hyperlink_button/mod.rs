use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::motion::{FluentAnimator, anim_key, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 `HyperlinkButton` ported 1-to-1 from `flux_control_record.c::flux_link_record`
/// and `flux_hyperlink_action.c`.
#[derive(IntoElement)]
pub struct HyperlinkButton {
    id: ElementId,
    click_mode: crate::ClickMode,
    content: Option<gpui::AnyElement>,
    focus: Option<gpui::FocusHandle>,
    label: SharedString,
    url: Option<SharedString>,
    command: Option<crate::FluentCommand>,
    enabled: bool,
    on_click: Option<ClickCallback>,
}

impl HyperlinkButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            click_mode: Default::default(),
            content: None,
            focus: None,
            label: label.into(),
            url: None,
            command: None,
            enabled: true,
            on_click: None,
        }
    }

    pub fn url(mut self, url: impl Into<SharedString>) -> Self {
        self.url = Some(url.into());
        self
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
    pub fn command(mut self, command: crate::FluentCommand) -> Self {
        self.command = Some(command);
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.enabled &= self.command.as_ref().is_none_or(|cmd| cmd.can_execute(cx));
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

        el = el.role(Role::Link);
        if !self.label.is_empty() {
            el = el.aria_label(self.label.clone())
        }
        if self.enabled {
            let activation = super::button::Activation {
                key,
                focus: self.focus,
                mode: self.click_mode,
                command: self.command,
                callback: Some(Rc::new(move |w, cx| {
                    if let Some(url) = self.url.as_ref().filter(|s| !s.is_empty()) {
                        cx.open_url(url.as_ref())
                    }
                    if let Some(cb) = &self.on_click {
                        cb(w, cx)
                    }
                })),
            };
            el = activation.bind(el.cursor_pointer(), None, window, cx)
        } else {
            el = el.a11y_synthetic_children(|s| s.parent_node().set_disabled())
        }
        let mut label_el = div().child(
            self.content
                .unwrap_or_else(|| self.label.into_any_element()),
        );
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
