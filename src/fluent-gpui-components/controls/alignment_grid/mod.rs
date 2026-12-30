//! Non-interactive Community Toolkit layout guide.
use crate::ActiveFluentTheme;
use gpui::{
    App, Bounds, Div, Hsla, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled,
    Window, canvas, div, fill, point, px, size,
};

#[derive(IntoElement)]
pub struct AlignmentGrid {
    root: Div,
    horizontal: f32,
    vertical: f32,
    brush: Option<Hsla>,
}

pub fn alignment_grid() -> AlignmentGrid {
    AlignmentGrid {
        root: div().relative().opacity(0.5),
        horizontal: 20.,
        vertical: 20.,
        brush: None,
    }
}
impl AlignmentGrid {
    pub fn horizontal_step(mut self, value: f32) -> Self {
        self.horizontal = value;
        self
    }
    pub fn vertical_step(mut self, value: f32) -> Self {
        self.vertical = value;
        self
    }
    pub fn line_brush(mut self, color: impl Into<Hsla>) -> Self {
        self.brush = Some(color.into());
        self
    }
}
impl Styled for AlignmentGrid {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for AlignmentGrid {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self
            .brush
            .unwrap_or(cx.fluent_theme().colors.accent_default);
        self.root.child(
            canvas(
                |_, _, _| (),
                move |b, _, w, _| {
                    for (step, length, x) in [
                        (self.horizontal, b.size.width, true),
                        (self.vertical, b.size.height, false),
                    ] {
                        if !(step.is_finite() && step > 0.) {
                            continue;
                        }
                        // Avoid unbounded subpixel overdraw for tiny developer-specified steps.
                        let step = step.max(1. / w.scale_factor());
                        for i in 0..(f32::from(length) / step).ceil() as usize {
                            // Rectangle edges in XAML retain fractional coverage.
                            // GPUI snaps a filled quad, so cover each boundary pixel explicitly.
                            let scale = w.scale_factor();
                            let start = i as f32 * step * scale;
                            let end = start + scale;
                            for j in start.floor() as usize..end.ceil() as usize {
                                let coverage =
                                    (end.min(j as f32 + 1.) - start.max(j as f32)).clamp(0., 1.);
                                let p = px(j as f32 / scale);
                                let width = px(1. / scale);
                                let line = if x {
                                    Bounds::new(
                                        b.origin + point(p, px(0.)),
                                        size(width, b.size.height),
                                    )
                                } else {
                                    Bounds::new(
                                        b.origin + point(px(0.), p),
                                        size(b.size.width, width),
                                    )
                                };
                                w.paint_quad(fill(line, color.opacity(coverage)));
                            }
                        }
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}
