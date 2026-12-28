//! Inline metadata with optional actionable entries.
use crate::{controls::callbacks::UiAction, fluent_text, hyperlink_button};
use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct MetadataItem {
    text: SharedString,
    click: Option<UiAction>,
    url: Option<SharedString>,
}
impl MetadataItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            click: None,
            url: None,
        }
    }
    pub fn url(mut self, url: impl Into<SharedString>) -> Self {
        self.url = Some(url.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
}
#[derive(IntoElement)]
pub struct MetadataControl {
    id: ElementId,
    items: Vec<MetadataItem>,
    separator: SharedString,
}
pub fn metadata_control(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = MetadataItem>,
) -> MetadataControl {
    MetadataControl {
        id: id.into(),
        items: items.into_iter().collect(),
        separator: "•".into(),
    }
}
impl MetadataControl {
    pub fn separator(mut self, text: impl Into<SharedString>) -> Self {
        self.separator = text.into();
        self
    }
}
impl RenderOnce for MetadataControl {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().items_center().gap_x(px(6.));
        for (i, item) in self.items.into_iter().enumerate() {
            let mut entry = div().flex().items_center().gap(px(6.));
            if i > 0 {
                entry = entry.child(fluent_text(self.separator.clone()).secondary());
            }
            if item.click.is_some() || item.url.is_some() {
                let mut link = hyperlink_button(
                    ElementId::Name(format!("{}-link-{i}", self.id).into()),
                    item.text,
                );
                if let Some(url) = item.url {
                    link = link.url(url);
                }
                if let Some(f) = item.click {
                    link = link.on_click(move |w, cx| f(w, cx));
                }
                entry = entry.child(link);
            } else {
                entry = entry.child(fluent_text(item.text).secondary());
            }
            row = row.child(entry);
        }
        row
    }
}
