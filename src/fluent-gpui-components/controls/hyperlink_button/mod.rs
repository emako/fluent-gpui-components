use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::motion::{FluentAnimator, anim_key, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 `HyperlinkButton` ported 1-to-1 from `flux_control_record.c::flux_link_record`
/// and `flux_hyperlink_action.c`.
#[derive(IntoElement)]
pub struct HyperlinkButton {
    id: ElementId,
    label: SharedString,
    url: Option<SharedString>,
    enabled: bool,
    on_click: Option<ClickCallback>,
}

impl HyperlinkButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: None,
            enabled: true,
            on_click: None,
        }
    }

    pub fn url(mut self, url: impl Into<SharedString>) -> Self {
        self.url = Some(url.into());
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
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

        if self.enabled {
            let url = self.url.clone();
            let on_click = self.on_click;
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
                })
                .on_click(move |_, w, cx| {
                    if let Some(ref u) = url {
                        if !u.is_empty() {
                            cx.open_url(u.as_ref());
                        }
                    }
                    if let Some(ref cb) = on_click {
                        cb(w, cx);
                    }
                });
        }
        let mut label_el = div().child(self.label);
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
