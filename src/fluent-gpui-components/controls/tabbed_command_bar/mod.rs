//! SelectorBar navigation over a shared command surface.
use crate::{CommandBar, SelectorBarItem, controls::callbacks::UiEvent, selector_bar};
use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use std::rc::Rc;

pub struct TabbedCommandBarItem {
    header: SelectorBarItem,
    bar: CommandBar,
}
impl TabbedCommandBarItem {
    pub fn new(label: impl Into<SharedString>, bar: CommandBar) -> Self {
        Self {
            header: SelectorBarItem::new(label),
            bar,
        }
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.header.disabled = !value;
        self
    }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.header.icon = Some(icon.into());
        self
    }
}
#[derive(IntoElement)]
pub struct TabbedCommandBar {
    id: ElementId,
    tabs: Vec<TabbedCommandBarItem>,
    selected: usize,
    changed: Option<UiEvent<usize>>,
}
pub fn tabbed_command_bar(
    id: impl Into<ElementId>,
    tabs: Vec<TabbedCommandBarItem>,
    selected: usize,
) -> TabbedCommandBar {
    TabbedCommandBar {
        id: id.into(),
        tabs,
        selected,
        changed: None,
    }
}
impl TabbedCommandBar {
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for TabbedCommandBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let selected = Some(self.selected)
            .filter(|&i| self.tabs.get(i).is_some_and(|t| !t.header.disabled))
            .or_else(|| self.tabs.iter().position(|t| !t.header.disabled));
        let mut headers = Vec::new();
        let mut active = None;
        for (i, tab) in self.tabs.into_iter().enumerate() {
            headers.push(tab.header);
            if Some(i) == selected {
                active = Some(tab.bar);
            }
        }
        let mut panel = div().w_full().flex().flex_col();
        if !headers.is_empty() {
            panel = panel.child(
                selector_bar(self.id, headers, selected.unwrap_or_default())
                    .selected_opt(selected)
                    .on_select(move |i, w, cx| {
                        if let Some(f) = &self.changed {
                            f(i, w, cx)
                        }
                    }),
            );
        }
        panel.children(active)
    }
}
