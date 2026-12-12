use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, div, px,
};

use crate::controls::radio_button::RadioButton;
use crate::theme::ActiveFluentTheme;

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// WinUI 3 `RadioButtons` grouped container.
#[derive(IntoElement)]
pub struct RadioButtons {
    id: ElementId,
    header: Option<SharedString>,
    items: Vec<SharedString>,
    selected: usize,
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
            header: None,
            items: items.into_iter().map(Into::into).collect(),
            selected: 0,
            horizontal: false,
            on_select: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn selected(mut self, idx: usize) -> Self {
        self.selected = idx;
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let on_select = self.on_select;
        let selected = self.selected;

        let mut list = if self.horizontal {
            div().flex().flex_wrap().gap(px(16.0))
        } else {
            div().flex().flex_col().gap(px(2.0))
        };

        for (i, label) in self.items.into_iter().enumerate() {
            let cb = on_select.clone();
            let mut rb = RadioButton::new(ElementId::Name(format!("{id_str}-{i}").into()), label)
                .checked(i == selected);
            if let Some(cb) = cb {
                rb = rb.on_select(move |w, cx| cb(i, w, cx));
            }
            list = list.child(rb);
        }

        let mut root = div().id(self.id).flex().flex_col().gap(px(6.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(header),
            );
        }
        root.child(list)
    }
}

pub fn radio_buttons(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> RadioButtons {
    RadioButtons::new(id, items)
}
