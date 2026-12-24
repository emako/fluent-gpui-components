use crate::controls::callbacks::ItemTemplate;
use gpui::StatefulInteractiveElement;
use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, div, px,
};

use crate::controls::radio_button::RadioButton;
use crate::theme::ActiveFluentTheme;

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// WinUI 3 `RadioButtons` grouped container.
#[derive(Clone)]
pub struct RadioButtonContainer {
    pub index: usize,
    pub label: SharedString,
    pub selected: bool,
    pub enabled: bool,
    focus: gpui::FocusHandle,
}
impl RadioButtonContainer {
    pub fn focus(&self, w: &mut Window, cx: &mut App) -> bool {
        if self.enabled {
            w.focus(&self.focus, cx);
        }
        self.enabled
    }
}

#[derive(Default, Clone)]
pub struct RadioButtonsHandle(Rc<std::cell::RefCell<Vec<RadioButtonContainer>>>);
impl RadioButtonsHandle {
    pub fn container_from_index(&self, index: usize) -> Option<RadioButtonContainer> {
        self.0.borrow().get(index).cloned()
    }
    pub fn selected_item(&self) -> Option<RadioButtonContainer> {
        self.0.borrow().iter().find(|i| i.selected).cloned()
    }
}
#[derive(IntoElement)]
pub struct RadioButtons {
    handle: Option<RadioButtonsHandle>,
    controlled: bool,
    id: ElementId,
    header: Option<SharedString>,
    items: Vec<SharedString>,
    selected: Option<usize>,
    max_columns: Option<usize>,
    enabled: bool,
    item_enabled: Rc<dyn Fn(usize) -> bool>,
    template: Option<ItemTemplate>,
    header_element: Option<gpui::AnyElement>,
    changed: Option<crate::controls::selection::SelectionHandler>,
    horizontal: bool,
    on_select: Option<IndexCallback>,
}

impl RadioButtons {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            handle: None,
            controlled: false,
            header: None,
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            max_columns: None,
            enabled: true,
            item_enabled: Rc::new(|_| true),
            template: None,
            header_element: None,
            changed: None,
            horizontal: false,
            on_select: None,
        }
    }

    pub fn handle(mut self, handle: RadioButtonsHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn from_source<T>(
        id: impl Into<ElementId>,
        source: &crate::ItemsSourceView<T>,
        display: impl Fn(&T) -> SharedString,
    ) -> Self {
        Self::new(id, source.labels(display))
    }
    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn selected_opt(mut self, index: Option<usize>) -> Self {
        self.controlled = true;
        self.selected = index;
        self
    }
    pub fn selected_index(&self) -> Option<usize> {
        self.selected.filter(|&i| i < self.items.len())
    }
    pub fn selected_item(mut self, label: &str) -> Self {
        self.controlled = true;
        self.selected = self.items.iter().position(|it| it.as_ref() == label);
        self
    }
    pub fn max_columns(mut self, count: usize) -> Self {
        self.max_columns = Some(count.max(1));
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn header_element(mut self, el: impl IntoElement) -> Self {
        self.header_element = Some(el.into_any_element());
        self
    }
    pub fn item_enabled(mut self, f: impl Fn(usize) -> bool + 'static) -> Self {
        self.item_enabled = Rc::new(f);
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, label| f(i, label).into_any_element()));
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn selected(mut self, idx: usize) -> Self {
        self.controlled = true;
        self.selected = Some(idx);
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RadioButtons {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = cx.fluent_theme().colors.text_primary;
        let id_str = self.id.to_string();
        let count = self.items.len();
        let current = window.use_keyed_state(
            ("radio-selection", crate::anim_key(&self.id)),
            cx,
            |_, _| std::cell::Cell::new(None),
        );
        let selected = if self.controlled {
            self.selected_index()
        } else {
            current.read(cx).get().filter(|i| *i < count)
        };
        let previous = window
            .use_keyed_state(("radio-reported", crate::anim_key(&self.id)), cx, |_, _| {
                std::cell::Cell::new(selected)
            })
            .read(cx)
            .replace(selected);
        if previous != selected
            && let Some(cb) = self.changed
        {
            let delta = crate::SelectionChanged::between(previous, selected);
            window.defer(cx, move |w, cx| cb(delta, w, cx));
        }
        let enabled = Rc::new(
            (0..count)
                .map(|i| self.enabled && (self.item_enabled)(i))
                .collect::<Vec<_>>(),
        );
        let handles = Rc::new(
            (0..count)
                .map(|i| {
                    window
                        .use_keyed_state(
                            ElementId::Name(format!("{id_str}-radio-fh-{i}").into()),
                            cx,
                            |_, cx| cx.focus_handle().tab_stop(true),
                        )
                        .read(cx)
                        .clone()
                })
                .collect::<Vec<_>>(),
        );
        if let Some(handle) = self.handle {
            handle.0.replace(
                self.items
                    .iter()
                    .enumerate()
                    .map(|(i, label)| RadioButtonContainer {
                        index: i,
                        label: label.clone(),
                        selected: selected == Some(i),
                        enabled: enabled[i],
                        focus: handles[i].clone(),
                    })
                    .collect(),
            );
        }
        let select = Rc::new(move |i: usize, w: &mut Window, cx: &mut App| {
            if selected != Some(i) {
                if !self.controlled {
                    current.read(cx).set(Some(i));
                    w.refresh();
                }
                if let Some(cb) = &self.on_select {
                    cb(i, w, cx);
                }
            }
        });
        let mut columns: Vec<_> = (0..self.max_columns.unwrap_or(1).min(count))
            .map(|_| div().flex().flex_col().gap(px(2.)))
            .collect();
        let per_column = count.div_ceil(columns.len().max(1)).max(1);
        let mut list = if self.horizontal {
            div().flex().flex_wrap().gap(px(16.0))
        } else {
            div().flex().flex_col().gap(px(2.0))
        };

        for (i, label) in self.items.into_iter().enumerate() {
            let cb = select.clone();
            let mut rb = RadioButton::new(
                ElementId::Name(format!("{id_str}-{i}").into()),
                label.clone(),
            )
            .enabled(enabled[i])
            .checked(selected == Some(i))
            .focus(handles[i].clone())
            .on_select(move |w, cx| cb(i, w, cx));
            if let Some(f) = &self.template {
                rb = rb.content(f(i, &label));
            }
            if self.max_columns.is_some() {
                let col = &mut columns[i / per_column];
                *col = std::mem::replace(col, div()).child(rb);
            } else {
                list = list.child(rb);
            }
        }
        if self.max_columns.is_some() {
            list = div().flex().gap(px(16.)).children(columns);
        }
        let mut root = div().id(self.id).flex().flex_col().gap(px(6.0));
        if let Some(custom) = self.header_element {
            root = root.child(custom);
        } else if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text)
                    .child(header),
            );
        }
        if !self.enabled {
            let focus = window
                .use_keyed_state(
                    (
                        "radio-scope",
                        crate::anim_key(&ElementId::Name(id_str.into())),
                    ),
                    cx,
                    |_, cx| cx.focus_handle(),
                )
                .read(cx)
                .clone();
            return crate::controls::interaction::disabled_scope(
                root.child(list),
                &focus,
                window,
                cx,
            );
        }
        root.child(list)
            .role(gpui::Role::RadioGroup)
            .on_key_down(move |ev, w, cx| {
                if count == 0 {
                    return;
                }
                let key = ev.keystroke.key.as_str();
                let current = handles
                    .iter()
                    .position(|fh| fh.is_focused(w))
                    .or(selected)
                    .unwrap_or(0);
                let next = match key {
                    "home" => (0..count).find(|&i| enabled[i]),
                    "end" => (0..count).rev().find(|&i| enabled[i]),
                    "down" | "right" => (1..=count)
                        .map(|delta| (current + delta) % count)
                        .find(|&i| enabled[i]),
                    "up" | "left" => (1..=count)
                        .map(|delta| (current + count - delta) % count)
                        .find(|&i| enabled[i]),
                    _ => return,
                };
                if let Some(i) = next {
                    w.focus(&handles[i], cx);
                    select(i, w, cx);
                    cx.stop_propagation();
                }
            })
    }
}

pub fn radio_buttons(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> RadioButtons {
    RadioButtons::new(id, items)
}
