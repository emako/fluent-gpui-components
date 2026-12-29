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
    pub fn virtual_fill(width: f32, desired: f32, x_gap: f32, y_gap: f32) -> Self {
        // StaggeredLayout's Fill mode subtracts epsilon at exact boundaries.
        let space = f64::from(width) + f64::from(x_gap) - 0.0001;
        let n = ((space / f64::from(desired + x_gap)).floor() as usize).max(1);
        Self {
            width: (space / n as f64 - f64::from(x_gap)).max(0.) as f32,
            ends: vec![0.; n],
            x_gap,
            y_gap,
        }
    }
    pub fn fixed(width: f32, desired: f32, x_gap: f32, y_gap: f32) -> Self {
        let width_per_column = width.min(desired);
        let count = ((width / (width_per_column + x_gap)).floor() as usize).max(1);
        Self {
            width: width_per_column,
            ends: vec![0.; count],
            x_gap,
            y_gap,
        }
    }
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
    // Panel.ArrangeOverride chooses the shortest content column before
    // adding inter-item gaps. VirtualizingLayout tracks the whole extent.
    fn place_child(&mut self, counts: &mut [usize], height: f32) -> Bounds<Pixels> {
        let (index, tall) = self
            .ends
            .iter_mut()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let x = index as f32 * (self.width + self.x_gap);
        let y = *tall + self.y_gap * counts[index] as f32;
        counts[index] += 1;
        *tall += height;
        Bounds::new(point(px(x), px(y)), size(px(self.width), px(height)))
    }
}
struct Geometry {
    desired: f32,
    x: f32,
    y: f32,
    height: Option<gpui::Entity<Pixels>>,
    padding: f32,
}
impl Arrange for Geometry {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let width = f64::from(f32::from(space.width));
        let gap = f64::from(self.x);
        let mut columns = Columns::new(space.width.into(), self.desired, self.x, self.y);
        // The Toolkit repeats the fit test during Arrange, in double precision.
        let n = columns.ends.len() as f64;
        let cell = (width - (n - 1.) * gap) / n;
        if n > 1. && cell + (n - 1.) * (cell + gap) > width {
            columns.ends.pop();
        }
        let measure = size(
            AvailableSpace::Definite(px(columns.width)),
            AvailableSpace::MaxContent,
        );
        let mut counts = vec![0usize; columns.ends.len()];
        let slots: Vec<_> = children
            .iter_mut()
            .map(|child| {
                let height = child.layout_as_root(measure, w, cx).height;
                columns.place_child(&mut counts, height.into())
            })
            .collect();
        if let Some(measured) = &self.height {
            let height = slots
                .iter()
                .map(|slot| slot.bottom())
                .max()
                .unwrap_or_default()
                + px(2. * self.padding);
            if (height - *measured.read(cx)).abs() > px(0.01) {
                let measured = measured.clone();
                w.defer(cx, move |_, cx| {
                    measured.update(cx, |old, cx| {
                        *old = height;
                        cx.notify();
                    })
                });
            }
        }
        slots
    }
}
/// With no explicit height the tallest column determines the panel height.
#[derive(IntoElement)]
pub struct StaggeredPanel {
    id: gpui::ElementId,
    panel: Div,
    geometry: Geometry,
    children: Vec<AnyElement>,
}
#[track_caller]
pub fn staggered_panel() -> StaggeredPanel {
    StaggeredPanel {
        id: gpui::ElementId::CodeLocation(*std::panic::Location::caller()),
        panel: div().w_full(),
        geometry: Geometry {
            desired: 250.,
            x: 0.,
            y: 0.,
            height: None,
            padding: 0.,
        },
        children: vec![],
    }
}
impl StaggeredPanel {
    pub fn padding(mut self, padding: f32) -> Self {
        self.geometry.padding = padding.max(0.);
        self.panel = self.panel.p(px(self.geometry.padding));
        self
    }
    /// Provide distinct IDs for multiple panels created by the same call site.
    pub fn id(mut self, id: impl Into<gpui::ElementId>) -> Self {
        self.id = id.into();
        self
    }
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
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.panel.style().size.height.is_none() {
            let height = w.use_keyed_state(
                ("staggered-height", crate::anim_key(&self.id)),
                cx,
                |_, _| px(1.),
            );
            self.panel = self.panel.h(*height.read(cx)).flex_shrink_0();
            self.geometry.height = Some(height);
        }
        self.panel.child(PanelBody {
            algorithm: self.geometry,
            children: self.children,
        })
    }
}
