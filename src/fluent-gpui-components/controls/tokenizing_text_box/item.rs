use super::*;
use crate::controls::callbacks::UiAction;
use gpui::{Div, Refineable, Stateful, StyleRefinement};

pub(super) fn parts(
    (id, remove_id): (String, String),
    text: &SharedString,
    content: Option<AnyElement>,
    selected: bool,
    enabled: bool,
    w: &Window,
    cx: &App,
) -> (Stateful<Div>, Div, Stateful<Div>) {
    let c = cx.fluent_theme().colors.clone();
    let snap = |v: f32| (v * w.scale_factor()).ceil() / w.scale_factor();
    let hair = snap(1.);
    let ink = if selected {
        c.text_on_accent_primary
    } else {
        c.text_primary
    };
    let bg = if selected {
        c.accent_default
    } else {
        c.ctrl_fill_default
    };
    let border = if selected { bg } else { c.ctrl_stroke_default };
    // XAML BackgroundSizing=InnerBorderEdge. A translucent border
    // painted on top of the fill is too bright in the dark theme.
    let surface = div()
        .absolute()
        .inset_0()
        .rounded(px((2. - hair).max(0.)))
        .bg(bg);
    let surface = if enabled {
        surface.group_hover("token-item", move |s| {
            s.bg(if selected {
                c.accent_secondary
            } else {
                c.ctrl_fill_secondary
            })
        })
    } else {
        surface
    };
    let token = div()
        .id(ElementId::Name(id.into()))
        .role(gpui::Role::ListBoxOption)
        .aria_label(text.clone())
        .aria_selected(selected)
        .relative()
        .flex()
        .flex_none()
        .max_w_full()
        .h(px(26. + 2. * hair))
        .pl(px(8.))
        .pr(px(4.))
        .border(px(hair))
        .border_color(border)
        .gap(px(8.))
        .rounded(px(2.))
        .group("token-item")
        .child(surface)
        .text_color(ink)
        .items_center();
    let mut label = div()
        .min_w_0()
        .opacity(if enabled { 1. } else { 0.3 })
        .truncate()
        .text_size(px(14.))
        .line_height(px(19.));
    if let Some(content) = content {
        label = label.child(content);
    } else {
        let width = measure_text_w(w, text, 14., FontWeight::NORMAL);
        label = label.w(px(snap(width))).child(text.clone());
    }
    let remove = div()
        .id(ElementId::Name(remove_id.into()))
        .role(gpui::Role::Button)
        .aria_label(format!("Remove {text}"))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded_full()
        .child(
            font_icon("Close")
                .size(12.)
                .color(if enabled { ink } else { c.text_disabled }),
        );

    (token, label, remove)
}

#[derive(IntoElement)]
pub struct TokenizingTextBoxItem {
    id: ElementId,
    text: SharedString,
    selected: bool,
    enabled: bool,
    style: Option<Box<StyleRefinement>>,
    content: Option<AnyElement>,
    clear: Option<UiAction>,
    clear_all: Option<UiAction>,
    select: Option<UiAction>,
}
pub fn tokenizing_text_box_item(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
) -> TokenizingTextBoxItem {
    TokenizingTextBoxItem {
        id: id.into(),
        text: text.into(),
        selected: false,
        enabled: true,
        style: None,
        content: None,
        clear: None,
        clear_all: None,
        select: None,
    }
}
impl TokenizingTextBoxItem {
    pub fn selected(mut self, v: bool) -> Self {
        self.selected = v;
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn content(mut self, v: impl IntoElement) -> Self {
        self.content = Some(v.into_any_element());
        self
    }
    pub fn clear_button_style(mut self, style: StyleRefinement) -> Self {
        self.style = Some(Box::new(style));
        self
    }
    pub fn on_clear_clicked(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.clear = Some(Rc::new(f));
        self
    }
    pub fn on_clear_all_action(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.clear_all = Some(Rc::new(f));
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for TokenizingTextBoxItem {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let (mut token, label, mut remove) = parts(
            (self.id.to_string(), format!("{}-remove", self.id)),
            &self.text,
            self.content,
            self.selected,
            self.enabled,
            w,
            cx,
        );
        if let Some(style) = self.style {
            remove.style().refine(&style)
        }
        if self.enabled {
            let on_delete = self.clear_all.or_else(|| self.clear.clone());
            remove = remove
                .hover({
                    let color = cx.fluent_theme().colors.subtle_fill_tertiary;
                    move |s| s.bg(color)
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, w, cx| {
                    cx.stop_propagation();
                    if let Some(f) = &self.clear {
                        f(w, cx)
                    }
                });
            token = crate::controls::interaction::focus_target(token, key, None, w, cx)
                .on_click(move |_, w, cx| {
                    if let Some(f) = &self.select {
                        f(w, cx)
                    }
                })
                .on_key_down(move |ev, w, cx| {
                    if matches!(ev.keystroke.key.as_str(), "delete" | "backspace")
                        && let Some(f) = &on_delete
                    {
                        cx.stop_propagation();
                        f(w, cx)
                    }
                });
        } else {
            remove = remove.bg(cx.fluent_theme().colors.ctrl_fill_disabled);
        }
        token.child(label).child(remove)
    }
}
