//! Nonvirtualizing WinUI LayoutPanel. The same measuring algorithms are
//! shared with ItemsRepeater, but every child participates in layout here.
use super::panel_layout::{Arrange, PanelBody};
use crate::{PanelOrientation, RepeaterLayout};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, Hsla, IntoElement, ParentElement, Pixels,
    RenderOnce, Size, StyleRefinement, Styled, Window, div, point, px, size,
};

#[derive(Clone)]
pub struct StackLayout {
    orientation: PanelOrientation,
    spacing: f32,
}
impl Default for StackLayout {
    fn default() -> Self {
        Self {
            orientation: PanelOrientation::Vertical,
            spacing: 0.,
        }
    }
}
impl StackLayout {
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.orientation = axis;
        self
    }
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.);
        self
    }
}
#[derive(Default, Clone)]
pub enum PanelLayout {
    #[default]
    Overlay,
    Stack(StackLayout),
    Repeater(RepeaterLayout),
}
impl From<StackLayout> for PanelLayout {
    fn from(v: StackLayout) -> Self {
        Self::Stack(v)
    }
}
impl From<RepeaterLayout> for PanelLayout {
    fn from(v: RepeaterLayout) -> Self {
        Self::Repeater(v)
    }
}
impl From<crate::WrapLayout> for PanelLayout {
    fn from(v: crate::WrapLayout) -> Self {
        Self::Repeater(v.into())
    }
}
impl From<crate::StaggeredLayout> for PanelLayout {
    fn from(v: crate::StaggeredLayout) -> Self {
        Self::Repeater(v.into())
    }
}

impl Arrange for PanelLayout {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        match self {
            Self::Overlay => vec![Bounds::new(point(px(0.), px(0.)), space); children.len()],
            Self::Repeater(layout) => {
                let cross = if layout.sideways() {
                    space.height
                } else {
                    space.width
                };
                layout.measure(cross.into(), children.len()).rects
            }
            Self::Stack(layout) => {
                let vertical = layout.orientation == PanelOrientation::Vertical;
                let mut offset = px(0.);
                let mut available: Size<AvailableSpace> = space.into();
                if vertical {
                    available.height = AvailableSpace::MaxContent
                } else {
                    available.width = AvailableSpace::MaxContent
                }
                children
                    .iter_mut()
                    .map(|child| {
                        let desired = child.layout_as_root(available, w, cx);
                        let slot = if vertical {
                            Bounds::new(point(px(0.), offset), size(space.width, desired.height))
                        } else {
                            Bounds::new(point(offset, px(0.)), size(desired.width, space.height))
                        };
                        offset += px(layout.spacing)
                            + if vertical {
                                desired.height
                            } else {
                                desired.width
                            };
                        slot
                    })
                    .collect()
            }
        }
    }
}
#[derive(IntoElement)]
pub struct LayoutPanel {
    root: Div,
    layout: PanelLayout,
    children: Vec<AnyElement>,
}
pub fn layout_panel() -> LayoutPanel {
    LayoutPanel {
        root: div(),
        layout: PanelLayout::Overlay,
        children: vec![],
    }
}
impl LayoutPanel {
    pub fn layout(mut self, value: impl Into<PanelLayout>) -> Self {
        self.layout = value.into();
        self
    }
    pub fn padding(self, value: f32) -> Self {
        self.p(px(value.max(0.)))
    }
    pub fn border_thickness(self, value: f32) -> Self {
        self.border(px(value.max(0.)))
    }
    pub fn border_brush(self, value: impl Into<Hsla>) -> Self {
        self.border_color(value.into())
    }
    pub fn corner_radius(self, value: f32) -> Self {
        self.rounded(px(value.max(0.)))
    }
}
impl Styled for LayoutPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl ParentElement for LayoutPanel {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children)
    }
}
impl RenderOnce for LayoutPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.root.child(PanelBody {
            algorithm: self.layout,
            children: self.children,
        })
    }
}
