//! Recolor a visual while retaining the original pixel coverage.
//! Element types with a GPUI alpha mask can implement MonochromaticSource.
use crate::{AlphaMask, FluentImage, FluentText};
use gpui::{
    AnyElement, App, Hsla, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
    div,
};

pub trait MonochromaticSource: IntoElement {
    fn alpha_mask(&self) -> AlphaMask;
}
impl MonochromaticSource for FluentImage {
    fn alpha_mask(&self) -> AlphaMask {
        self.get_alpha_mask()
    }
}
impl MonochromaticSource for FluentText {
    fn alpha_mask(&self) -> AlphaMask {
        self.get_alpha_mask()
    }
}

#[derive(IntoElement)]
pub struct MonochromaticOverlayPresenter {
    root: gpui::Div,
    source: Option<(AlphaMask, AnyElement)>,
    color: Hsla,
    children: Vec<AnyElement>,
}
pub fn monochromatic_overlay_presenter() -> MonochromaticOverlayPresenter {
    MonochromaticOverlayPresenter {
        root: div().relative(),
        source: None,
        color: gpui::transparent_black(),
        children: vec![],
    }
}
impl MonochromaticOverlayPresenter {
    pub fn source_element(mut self, element: impl MonochromaticSource) -> Self {
        self.source = Some((element.alpha_mask(), element.into_any_element()));
        self
    }
    pub fn replacement_color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = color.into();
        self
    }
}
impl Styled for MonochromaticOverlayPresenter {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl ParentElement for MonochromaticOverlayPresenter {
    fn extend(&mut self, e: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(e)
    }
}
impl RenderOnce for MonochromaticOverlayPresenter {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut root = self.root;
        if let Some((mask, original)) = self.source {
            // The XAML color matrix treats alpha zero as identity. For any
            // other alpha only the RGB channels are replaced (M44 = 1).
            root = root.child(if self.color.a == 0. {
                original
            } else {
                mask.tint(Hsla {
                    a: 1.,
                    ..self.color
                })
            });
        }
        root.children(
            self.children
                .into_iter()
                .map(|c| div().absolute().inset_0().child(c)),
        )
    }
}
