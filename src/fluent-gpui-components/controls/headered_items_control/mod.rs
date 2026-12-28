//! A headed sequence with an optional footer and independently spaced items.
use crate::{PanelOrientation, StackPanel, headered_content_control, stack_panel};
use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, Window};

#[derive(IntoElement)]
pub struct HeaderedItemsControl {
    header: AnyElement,
    items: StackPanel,
    footer: Option<AnyElement>,
    spacing: f32,
}
pub fn headered_items_control(header: impl IntoElement) -> HeaderedItemsControl {
    HeaderedItemsControl {
        header: header.into_any_element(),
        items: stack_panel(),
        footer: None,
        spacing: 6.,
    }
}
impl HeaderedItemsControl {
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
    pub fn spacing(mut self, gap: f32) -> Self {
        self.spacing = gap;
        self
    }
    pub fn item_spacing(mut self, gap: f32) -> Self {
        self.items = self.items.spacing(gap);
        self
    }
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.items = self.items.orientation(axis);
        self
    }
}
impl ParentElement for HeaderedItemsControl {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.items.extend(children)
    }
}
impl RenderOnce for HeaderedItemsControl {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let panel = headered_content_control(self.header, self.items).spacing(self.spacing);
        if let Some(footer) = self.footer {
            panel.footer(footer)
        } else {
            panel
        }
    }
}
