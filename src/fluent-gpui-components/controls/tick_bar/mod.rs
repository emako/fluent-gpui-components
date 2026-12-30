//! Tick marks use the same density and axis rules as Slider.
use crate::{ActiveFluentTheme, PanelOrientation};
use gpui::{
    App, Bounds, Div, Hsla, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled,
    Window, canvas, div, point, px, size,
};
#[derive(IntoElement)]
pub struct TickBar {
    root: Div,
    ink: Option<Hsla>,
    span: f32,
    frequency: f32,
    vertical: bool,
    inset: f32,
}
pub fn tick_bar() -> TickBar {
    TickBar {
        root: div().relative(),
        ink: None,
        span: 100.,
        frequency: 10.,
        vertical: false,
        inset: 0.,
    }
}
impl TickBar {
    pub fn fill(mut self, v: impl Into<Hsla>) -> Self {
        self.ink = Some(v.into());
        self
    }
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.span = (max - min).max(0.);
        self
    }
    pub fn tick_frequency(mut self, v: f32) -> Self {
        self.frequency = v;
        self
    }
    pub fn reserved_space(mut self, v: f32) -> Self {
        self.inset = v.max(0.) * 0.5;
        self
    }
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.vertical = axis == PanelOrientation::Vertical;
        self
    }
}
impl Styled for TickBar {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for TickBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = self
            .ink
            .unwrap_or(cx.fluent_theme().colors.ctrl_strong_fill_default);
        self.root.child(
            canvas(
                |_, _, _| (),
                move |b, _, w, _| {
                    let axis = f32::from(if self.vertical {
                        b.size.height
                    } else {
                        b.size.width
                    });
                    let inset = self.inset.max(0.5);
                    let travel = axis - inset * 2.;
                    if travel <= 0. {
                        return;
                    }
                    for offset in
                        super::slider::slider_tick_offsets(self.span, self.frequency, travel)
                    {
                        let (origin, sz) = if self.vertical {
                            (
                                point(px(0.), px(axis - inset - offset - 0.5)),
                                size(b.size.width, px(1.)),
                            )
                        } else {
                            (
                                point(px(inset + offset - 0.5), px(0.)),
                                size(px(1.), b.size.height),
                            )
                        };
                        w.paint_quad(gpui::fill(Bounds::new(b.origin + origin, sz), ink))
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}
