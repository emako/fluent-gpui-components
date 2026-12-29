//! A headed sequence with an optional footer and independently spaced items.
use crate::{PanelOrientation, StackPanel, headered_content_control, stack_panel};
use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
};

#[derive(IntoElement)]
pub struct HeaderedItemsControl {
    header: AnyElement,
    items: StackPanel,
    footer: Option<AnyElement>,
    style: StyleRefinement,
    spacing: f32,
}
pub fn headered_items_control(header: impl IntoElement) -> HeaderedItemsControl {
    HeaderedItemsControl {
        header: header.into_any_element(),
        items: stack_panel(),
        footer: None,
        style: Default::default(),
        spacing: 0.,
    }
}
impl HeaderedItemsControl {
    pub fn items_source<T, E: IntoElement>(
        self,
        items: impl IntoIterator<Item = T>,
        template: impl FnMut(T) -> E,
    ) -> Self {
        self.children(items.into_iter().map(template))
    }
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = header.into_any_element();
        self
    }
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
impl Styled for HeaderedItemsControl {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl ParentElement for HeaderedItemsControl {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.items.extend(children)
    }
}
impl RenderOnce for HeaderedItemsControl {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut panel = headered_content_control(self.header, self.items).spacing(self.spacing);
        gpui::Refineable::refine(panel.style(), &self.style);
        if let Some(footer) = self.footer {
            panel.footer(footer)
        } else {
            panel
        }
    }
}
