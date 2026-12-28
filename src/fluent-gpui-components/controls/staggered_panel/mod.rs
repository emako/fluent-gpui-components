//! Masonry placement, measuring each child at its final column width.
use super::panel_layout::{Arrange, PanelBody};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, IntoElement, ParentElement, Pixels, RenderOnce,
    Size, StyleRefinement, Styled, Window, div, point, px, size,
};

pub(super) struct Columns {
    pub width: f32,
    pub ends: Vec<f32>,
    x_gap: f32,
    y_gap: f32,
}
impl Columns {
    pub fn new(width: f32, desired: f32, x_gap: f32, y_gap: f32) -> Self {
        let count = (((width + x_gap) / (desired + x_gap)).floor() as usize).max(1);
        Self {
            width: ((width + x_gap) / count as f32 - x_gap).max(0.),
            ends: vec![0.; count],
            x_gap,
            y_gap,
        }
    }
    pub fn push(&mut self, height: f32) -> Bounds<Pixels> {
        let (col, end) = self
            .ends
            .iter_mut()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let x = col as f32 * (self.width + self.x_gap);
        let y = *end;
        *end += height + self.y_gap;
        Bounds::new(point(px(x), px(y)), size(px(self.width), px(height)))
    }
}
struct Geometry {
    desired: f32,
    x: f32,
    y: f32,
}
impl Arrange for Geometry {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let mut columns = Columns::new(space.width.into(), self.desired, self.x, self.y);
        let measure = size(
            AvailableSpace::Definite(px(columns.width)),
            AvailableSpace::MaxContent,
        );
        children
            .iter_mut()
            .map(|child| {
                let height = child.layout_as_root(measure, w, cx).height;
                columns.push(height.into())
            })
            .collect()
    }
}
/// Assign a height to the panel and give its children their natural heights.
#[derive(IntoElement)]
pub struct StaggeredPanel {
    panel: Div,
    geometry: Geometry,
    children: Vec<AnyElement>,
}
pub fn staggered_panel() -> StaggeredPanel {
    StaggeredPanel {
        panel: div().size_full(),
        geometry: Geometry {
            desired: 250.,
            x: 0.,
            y: 0.,
        },
        children: vec![],
    }
}
impl StaggeredPanel {
    pub fn desired_column_width(mut self, value: f32) -> Self {
        self.geometry.desired = value.max(1.);
        self
    }
    pub fn column_spacing(mut self, value: f32) -> Self {
        self.geometry.x = value.max(0.);
        self
    }
    pub fn row_spacing(mut self, value: f32) -> Self {
        self.geometry.y = value.max(0.);
        self
    }
    pub fn spacing(self, value: f32) -> Self {
        self.column_spacing(value).row_spacing(value)
    }
}
impl Styled for StaggeredPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl ParentElement for StaggeredPanel {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(
            children
                .into_iter()
                .map(|child| div().w_full().child(child).into_any_element()),
        )
    }
}
impl RenderOnce for StaggeredPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.panel.child(PanelBody {
            algorithm: self.geometry,
            children: self.children,
        })
    }
}
