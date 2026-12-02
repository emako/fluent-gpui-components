use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, Refineable, RenderOnce, StyleRefinement,
    Styled, Window, div, px,
};
use smallvec::SmallVec;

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
        let mut el: Div = div()
            .flex()
            .flex_col()
            .gap(px(self.gap))
            .p(px(self.padding))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .bg(colors.card_bg_default)
            .border_1()
            .border_color(colors.card_stroke_default);
        el.style().refine(&self.style);
        el.children(self.children)
    }
}

pub fn card() -> Card {
    Card::new()
}

/// Horizontal or vertical Fluent Design divider line (`divider_stroke_default`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DividerOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(IntoElement)]
pub struct Divider {
    orientation: DividerOrientation,
    length: Option<f32>,
}

impl Divider {
    pub fn horizontal() -> Self {
        Self {
            orientation: DividerOrientation::Horizontal,
            length: None,
        }
    }

    pub fn vertical() -> Self {
        Self {
            orientation: DividerOrientation::Vertical,
            length: None,
        }
    }

    pub fn length(mut self, len: f32) -> Self {
        self.length = Some(len);
        self
    }
}

impl RenderOnce for Divider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = cx.fluent_theme().colors.divider_stroke_default;
        match self.orientation {
            DividerOrientation::Horizontal => {
                let mut el = div().h(px(1.0)).bg(color).flex_shrink_0();
                if let Some(len) = self.length {
                    el = el.w(px(len));
                } else {
                    el = el.w_full();
                }
                el
            }
            DividerOrientation::Vertical => {
                let mut el = div().w(px(1.0)).bg(color).flex_shrink_0();
                if let Some(len) = self.length {
                    el = el.h(px(len));
                } else {
                    el = el.h_full();
                }
                el
            }
        }
    }
}

pub fn divider() -> Divider {
    Divider::horizontal()
}
