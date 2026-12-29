//! Top navigation with a single active command surface. Tab indices always
//! refer to the original collection, including hidden contextual items.
use crate::{
    ActiveFluentTheme, CommandBar, FluentAnimator, MenuFlyoutEntry, SelectorBarItem, anim_key,
    controls::{
        callbacks::UiEvent, interaction::measure_text_w, navigation_view::compute_top_overflow,
    },
    dropdown_button, selector_bar,
};
use gpui::{
    AnyElement, App, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, canvas, div, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandAlignment {
    #[default]
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverflowButtonAlignment {
    Start,
    Inline,
    #[default]
    End,
}

pub struct TabbedCommandBarItem {
    header: SelectorBarItem,
    contextual: bool,
    visible: bool,
    alignment: CommandAlignment,
    overflow: OverflowButtonAlignment,
    bar: CommandBar,
}
impl TabbedCommandBarItem {
    pub fn new(label: impl Into<SharedString>, bar: CommandBar) -> Self {
        Self {
            header: SelectorBarItem::new(label),
            bar,
            contextual: false,
            visible: true,
            alignment: Default::default(),
            overflow: Default::default(),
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
    pub fn contextual(mut self, value: bool) -> Self {
        self.contextual = value;
        self
    }
    pub fn visible(mut self, value: bool) -> Self {
        self.visible = value;
        self
    }
    pub fn command_alignment(mut self, alignment: CommandAlignment) -> Self {
        self.alignment = alignment;
        self
    }
    pub fn overflow_button_alignment(mut self, alignment: OverflowButtonAlignment) -> Self {
        self.overflow = alignment;
        self
    }
}

#[derive(IntoElement)]
pub struct TabbedCommandBar {
    id: ElementId,
    tabs: Vec<TabbedCommandBarItem>,
    selected: Option<usize>,
    changed: Option<UiEvent<usize>>,
    search: Option<(f32, AnyElement)>,
    footer: Option<(f32, AnyElement)>,
    custom: Option<AnyElement>,
}
pub fn tabbed_command_bar(
    id: impl Into<ElementId>,
    tabs: Vec<TabbedCommandBarItem>,
    selected: usize,
) -> TabbedCommandBar {
    TabbedCommandBar {
        id: id.into(),
        tabs,
        selected: Some(selected),
        changed: None,
        search: None,
        footer: None,
        custom: None,
    }
}
impl TabbedCommandBar {
    /// Self-managed selection. Use selected() to control the active tab externally.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            selected: None,
            ..tabbed_command_bar(id, vec![], 0)
        }
    }
    pub fn tab(mut self, tab: TabbedCommandBarItem) -> Self {
        self.tabs.push(tab);
        self
    }
    pub fn selected(mut self, index: usize) -> Self {
        self.selected = Some(index);
        self
    }
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn auto_suggest_box(mut self, width: f32, field: impl IntoElement) -> Self {
        self.search = Some((width.max(0.), field.into_any_element()));
        self
    }
    pub fn pane_footer(mut self, width: f32, footer: impl IntoElement) -> Self {
        self.footer = Some((width.max(0.), footer.into_any_element()));
        self
    }
    pub fn pane_custom_content(mut self, content: impl IntoElement) -> Self {
        self.custom = Some(content.into_any_element());
        self
    }
    fn resolve(&self, wanted: usize) -> Option<usize> {
        let valid = |item: &TabbedCommandBarItem| item.visible && !item.header.disabled;
        if self.tabs.get(wanted).is_some_and(valid) {
            Some(wanted)
        } else {
            self.tabs.iter().position(valid)
        }
    }
}
impl RenderOnce for TabbedCommandBar {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let state = w.use_keyed_state(("tabs-index", key), cx, |_, _| Cell::new(0usize));
        let selected = self.resolve(self.selected.unwrap_or(state.read(cx).get()));
        if let Some(i) = selected {
            state.read(cx).set(i);
        }
        let width = w.use_keyed_state(("tabs-width", key), cx, |_, _| Cell::new(0f32));
        let slots =
            self.search.as_ref().map_or(0., |s| s.0) + self.footer.as_ref().map_or(0., |s| s.0);
        let available = (width.read(cx).get() - slots - 8.).max(1.);
        let indices: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| t.visible.then_some(i))
            .collect();
        let widths = indices
            .iter()
            .map(|&i| {
                let tab = &self.tabs[i].header;
                32. + measure_text_w(w, &tab.label, 14., FontWeight::NORMAL).ceil()
                    + if tab.icon.is_some() { 24. } else { 0. }
            })
            .collect::<Vec<_>>();
        let (shown, hidden) = if width.read(cx).get() == 0. {
            (indices, vec![])
        } else {
            compute_top_overflow(&indices, &widths, available, selected)
        };
        let invoke: UiEvent<usize> = Rc::new(move |i, w, cx| {
            state.read(cx).set(i);
            if let Some(f) = &self.changed {
                f(i, w, cx);
            }
            w.refresh();
        });
        let mut strip = div()
            .relative()
            .w_full()
            .h(px(48.))
            .px(px(4.))
            .flex_none()
            .flex()
            .items_center()
            .child(
                canvas(
                    move |b, w, _| {
                        let actual = f32::from(b.size.width);
                        (actual, w.viewport_size())
                    },
                    move |_, (actual, _), w, cx| {
                        if (width.read(cx).replace(actual) - actual).abs() > 0.5 {
                            w.request_animation_frame();
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        if !shown.is_empty() {
            let headers = shown.iter().map(|&i| self.tabs[i].header.clone()).collect();
            let contextual = shown.iter().map(|&i| self.tabs[i].contextual).collect();
            let index = shown.iter().position(|i| Some(*i) == selected);
            let select = invoke.clone();
            let tabs = selector_bar(self.id.clone(), headers, index.unwrap_or_default())
                .selected_opt(index)
                .tab_strip(contextual)
                .on_select(move |i, w, cx| {
                    if let Some(&idx) = shown.get(i) {
                        select(idx, w, cx);
                    }
                });
            strip = strip.child(tabs);
        }
        if !hidden.is_empty() {
            let entries = hidden
                .iter()
                .map(|&i| {
                    MenuFlyoutEntry::item(self.tabs[i].header.label.clone())
                        .disabled(self.tabs[i].header.disabled)
                })
                .collect();
            let more = dropdown_button(("tabs-more", key), "").menu(entries, move |i, w, cx| {
                if let Some(&idx) = hidden.get(i) {
                    invoke(idx, w, cx);
                }
            });
            strip = strip.child(more);
        }
        let slot = |(width, el)| div().flex_none().w(px(width)).child(el);
        strip = strip
            .child(div().flex_1().min_w_0().children(self.custom))
            .children(self.search.map(slot))
            .children(self.footer.map(slot));
        let mut panel = div().w_full().flex().flex_col().child(strip);
        if let Some(index) = selected {
            let tab = self.tabs.into_iter().nth(index).unwrap();
            let c = cx.fluent_theme().colors.clone();
            let previous = w.use_keyed_state(("tab-content", key), cx, |_, _| Cell::new(index));
            let motion_key = anim_key(&ElementId::from(("tab-pop", key)));
            if previous.read(cx).replace(index) != index {
                FluentAnimator::step_scalar(motion_key, 0., 0., crate::Easing::Linear, w, cx);
            }
            let reveal =
                FluentAnimator::step_scalar(motion_key, 1., 0.167, crate::Easing::OutCubic, w, cx);
            let edge = (w.scale_factor().round() / w.scale_factor()).max(1.);
            panel = panel.child(
                div()
                    .w_full()
                    .rounded(px(8.))
                    .border(px(edge))
                    .border_color(c.card_stroke_default)
                    .relative()
                    // XAML Border fills only inside the translucent CardStroke.
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(8. - edge))
                            .bg(c.layer_default),
                    )
                    .child(
                        div()
                            .relative()
                            .top(px((1. - reveal) * 12.))
                            .opacity(reveal)
                            .w_full()
                            .child(tab.bar.tabbed(tab.alignment, tab.overflow)),
                    ),
            );
        }
        panel
    }
}
