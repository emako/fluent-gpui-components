use gpui::{
    AnyElement, App, Corners, Div, Edges, IntoElement, ParentElement, Refineable, RenderOnce,
    StyleRefinement, Styled, Window, div, px,
};
use smallvec::SmallVec;

use crate::controls::primitives::inner_border_surface_layer;
use crate::theme::{ActiveFluentTheme, metrics};

/// WinUI 3 Fluent Card surface (`card_bg_default`, `card_stroke_default`, 8px radius).
#[derive(IntoElement)]
pub struct Card {
    style: StyleRefinement,
    children: SmallVec<[AnyElement; 4]>,
    padding: f32,
    gap: f32,
}

impl Card {
    pub fn new() -> Self {
        Self {
            style: StyleRefinement::default(),
            children: SmallVec::new(),
            padding: 16.0,
            gap: 12.0,
        }
    }

    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Card {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let radius = px(metrics::CARD_CORNER_RADIUS);
        let mut el: Div = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(self.gap))
            .p(px(self.padding))
            .rounded(radius)
            .child(inner_border_surface_layer(
                colors.card_bg_default,
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ));
        el.style().refine(&self.style);
        el.children(self.children)
    }
}

pub fn card() -> Card {
    Card::new()
}
