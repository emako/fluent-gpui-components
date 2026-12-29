//! Consume space from each edge in insertion order.
use super::panel_layout::{Arrange, PanelBody};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, IntoElement, ParentElement, Pixels, RenderOnce,
    Size, StyleRefinement, Styled, Window, div, point, px, size,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Left,
    Top,
    Right,
    Bottom,
}
impl Dock {
    fn horizontal(self) -> bool {
        matches!(self, Dock::Left | Dock::Right)
    }
    fn take(self, room: &mut Bounds<Pixels>, extent: Pixels, gap: Pixels) -> Bounds<Pixels> {
        let mut slot = *room;
        let (origin, length, slot_origin, slot_length) = if self.horizontal() {
            (
                &mut room.origin.x,
                &mut room.size.width,
                &mut slot.origin.x,
                &mut slot.size.width,
            )
        } else {
            (
                &mut room.origin.y,
                &mut room.size.height,
                &mut slot.origin.y,
                &mut slot.size.height,
            )
        };
        *slot_length = extent.max(px(0.)).min(*length);
        let used = (*slot_length + gap).min(*length);
        if matches!(self, Dock::Top | Dock::Left) {
            *origin += used;
        } else {
            *slot_origin += *length - *slot_length;
        }
        *length -= used;
        slot
    }
}
struct Geometry {
    edges: Vec<(Dock, Option<Pixels>)>,
    fill: bool,
    x: Pixels,
    y: Pixels,
}
impl Arrange for Geometry {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let mut room = Bounds::new(point(px(0.), px(0.)), space);
        children
            .iter_mut()
            .zip(&self.edges)
            .enumerate()
            .map(|(i, (child, &(edge, extent)))| {
                if self.fill && i + 1 == self.edges.len() {
                    return room;
                }
                let extent = extent.unwrap_or_else(|| {
                    use AvailableSpace::{Definite, MaxContent};
                    if edge.horizontal() {
                        child
                            .layout_as_root(size(MaxContent, Definite(room.size.height)), w, cx)
                            .width
                    } else {
                        child
                            .layout_as_root(size(Definite(room.size.width), MaxContent), w, cx)
                            .height
                    }
                });
                edge.take(
                    &mut room,
                    extent,
                    if edge.horizontal() { self.x } else { self.y },
                )
            })
            .collect()
    }
}
/// Children default to the left edge. The final child fills the remaining
/// rectangle unless last_child_fill(false) is set.
#[derive(IntoElement)]
pub struct DockPanel {
    panel: Div,
    geometry: Geometry,
    children: Vec<AnyElement>,
}
pub fn dock_panel() -> DockPanel {
    DockPanel {
        panel: div().size_full(),
        geometry: Geometry {
            edges: vec![],
            fill: true,
            x: px(0.),
            y: px(0.),
        },
        children: vec![],
    }
}
impl DockPanel {
    pub fn padding(mut self, padding: f32) -> Self {
        self.panel = self.panel.p(px(padding.max(0.)));
        self
    }
    /// Mark the final child as the remaining content. Add it after all docked children.
    pub fn fill(self, child: impl IntoElement) -> Self {
        self.last_child_fill(true).child(child)
    }
    pub fn last_child_fill(mut self, value: bool) -> Self {
        self.geometry.fill = value;
        self
    }
    pub fn horizontal_spacing(mut self, gap: f32) -> Self {
        self.geometry.x = px(gap.max(0.));
        self
    }
    pub fn vertical_spacing(mut self, gap: f32) -> Self {
        self.geometry.y = px(gap.max(0.));
        self
    }
    pub fn spacing(self, gap: f32) -> Self {
        self.horizontal_spacing(gap).vertical_spacing(gap)
    }
    pub fn dock(mut self, edge: Dock, child: impl IntoElement) -> Self {
        self.push(edge, None, child.into_any_element());
        self
    }
    /// Reserve a fixed width (left/right) or height (top/bottom).
    pub fn dock_sized(mut self, edge: Dock, extent: f32, child: impl IntoElement) -> Self {
        self.push(edge, Some(px(extent.max(0.))), child.into_any_element());
        self
    }
    fn push(&mut self, edge: Dock, extent: Option<Pixels>, child: AnyElement) {
        self.geometry.edges.push((edge, extent));
        self.children
            .push(div().size_full().child(child).into_any_element());
    }
}
impl Styled for DockPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl ParentElement for DockPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        for child in elements {
            self.push(Dock::Left, None, child)
        }
    }
}
impl RenderOnce for DockPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.panel.child(PanelBody {
            algorithm: self.geometry,
            children: self.children,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_consume_only_the_remaining_space() {
        let mut room = Bounds::new(point(px(0.), px(0.)), size(px(120.), px(90.)));
        assert_eq!(
            Dock::Top.take(&mut room, px(20.), px(4.)).size.width,
            px(120.)
        );
        assert_eq!(
            Dock::Right.take(&mut room, px(40.), px(2.)).origin,
            point(px(80.), px(24.))
        );
        assert_eq!(
            Dock::Bottom.take(&mut room, px(10.), px(0.)).size.width,
            px(78.)
        );
        assert_eq!(
            Dock::Left.take(&mut room, px(150.), px(12.)).size,
            size(px(78.), px(56.))
        );
        assert_eq!(room.size.width, px(0.));
    }
}
