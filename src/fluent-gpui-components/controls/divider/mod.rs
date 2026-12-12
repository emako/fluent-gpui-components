use gpui::{App, IntoElement, RenderOnce, Styled, Window, div, px};

use crate::theme::ActiveFluentTheme;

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
