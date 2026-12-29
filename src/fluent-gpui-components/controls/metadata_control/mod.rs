//! Inline text and commands. The spoken list has its own separator and labels.
use crate::{ActiveFluentTheme, FluentCommand, anim_key, controls::callbacks::UiAction};
use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct MetadataItem {
    pub label: SharedString,
    accessible: Option<SharedString>,
    click: Option<UiAction>,
    command: Option<FluentCommand>,
    url: Option<SharedString>,
}
impl MetadataItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            label: text.into(),
            accessible: None,
            click: None,
            command: None,
            url: None,
        }
    }
    pub fn accessible_label(mut self, text: impl Into<SharedString>) -> Self {
        self.accessible = Some(text.into());
        self
    }
    pub fn url(mut self, url: impl Into<SharedString>) -> Self {
        self.url = Some(url.into());
        self
    }
    /// Bind typed parameters when creating the command.
    pub fn command(mut self, command: FluentCommand) -> Self {
        self.command = Some(command);
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
    pub fn is_link(&self) -> bool {
        self.click.is_some() || self.command.is_some() || self.url.is_some()
    }
    fn spoken(&self) -> SharedString {
        self.accessible
            .clone()
            .unwrap_or_else(|| self.label.clone())
    }
}
#[derive(IntoElement)]
pub struct MetadataControl {
    id: ElementId,
    items: Vec<MetadataItem>,
    separator: SharedString,
    accessible_separator: SharedString,
    size: f32,
    foreground: Option<Hsla>,
}
pub fn metadata_control(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = MetadataItem>,
) -> MetadataControl {
    MetadataControl {
        id: id.into(),
        items: items.into_iter().collect(),
        separator: " • ".into(),
        accessible_separator: ", ".into(),
        size: 14.,
        foreground: None,
    }
}
impl MetadataControl {
    pub fn separator(mut self, text: impl Into<SharedString>) -> Self {
        self.separator = text.into();
        self
    }
    pub fn accessible_separator(mut self, text: impl Into<SharedString>) -> Self {
        self.accessible_separator = text.into();
        self
    }
    pub fn accessible_text(&self) -> String {
        self.items
            .iter()
            .map(|item| item.spoken().to_string())
            .collect::<Vec<_>>()
            .join(self.accessible_separator.as_ref())
    }
    pub fn font_size(mut self, size: f32) -> Self {
        self.size = size.max(1.);
        self
    }
    pub fn foreground(mut self, color: Hsla) -> Self {
        self.foreground = Some(color);
        self
    }
}
impl RenderOnce for MetadataControl {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.fluent_theme().colors.clone();
        let color = self.foreground.unwrap_or(c.text_primary);
        let scale = w.scale_factor();
        let line = (self.size * 1.33 * scale).ceil() / scale;
        let font_size = self.size;
        let label_width = |s: &str, w: &Window| {
            px(super::interaction::measure_text_w(
                w,
                s,
                font_size,
                gpui::FontWeight::NORMAL,
            ))
        };
        let mut row = div()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(self.accessible_text())
            .text_size(px(self.size))
            .line_height(px(line))
            .text_color(color)
            .flex()
            .flex_wrap()
            .items_center();
        // Keep consecutive runs together so DirectWrite can shape separators and spaces.
        let mut text = String::new();
        for (i, item) in self.items.into_iter().enumerate() {
            if i > 0 {
                text.push_str(&self.separator);
            }
            if !item.is_link() {
                text.push_str(&item.label);
                continue;
            }
            if !text.is_empty() {
                row = row.child(
                    div()
                        .w(label_width(&text, w))
                        .whitespace_nowrap()
                        .max_w_full()
                        .child(std::mem::take(&mut text)),
                );
            }
            let id = ElementId::Name(format!("{}-link-{i}", self.id).into());
            let key = anim_key(&id);
            let mut link = div()
                .id(id)
                .w(label_width(&item.label, w))
                .max_w_full()
                .whitespace_nowrap()
                .role(Role::Link)
                .aria_label(item.spoken())
                .child(item.label);
            if item.command.as_ref().is_none_or(|c| c.can_execute(cx)) {
                let activation = super::button::Activation {
                    key,
                    focus: None,
                    mode: crate::ClickMode::Release,
                    command: item.command,
                    callback: Some(Rc::new(move |w, cx| {
                        if let Some(url) = item.url.as_ref().filter(|s| !s.is_empty()) {
                            cx.open_url(url.as_ref());
                        }
                        if let Some(cb) = &item.click {
                            cb(w, cx)
                        }
                    })),
                };
                link = activation.bind(link.cursor_pointer().hover(|s| s.underline()), None, w, cx);
            } else {
                link = link
                    .text_color(c.text_disabled)
                    .a11y_synthetic_children(|tree| tree.parent_node().set_disabled());
            }
            row = row.child(link);
        }
        if !text.is_empty() {
            row = row.child(
                div()
                    .w(label_width(&text, w))
                    .whitespace_nowrap()
                    .max_w_full()
                    .child(text),
            );
        }
        row
    }
}
