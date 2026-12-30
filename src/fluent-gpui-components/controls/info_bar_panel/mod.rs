//! WinUI InfoBarPanel changes orientation at the measured content width.
use super::panel_layout::{Arrange, PanelBody};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, Edges, IntoElement, ParentElement, Pixels,
    RenderOnce, Size, StyleRefinement, Styled, Window, div, point, px, size,
};

#[derive(Default)]
struct Layout {
    padding: [Edges<Pixels>; 2],
    margins: Vec<[Edges<Pixels>; 2]>,
    min_height: Pixels,
}
impl Layout {
    fn positions(&self, width: Pixels, desired: &[Size<Pixels>]) -> Vec<Bounds<Pixels>> {
        let mut count = 0;
        let mut total = px(0.);
        let mut tallest = px(0.);
        for (item, m) in desired.iter().zip(&self.margins) {
            if item.width <= px(0.) || item.height <= px(0.) {
                continue;
            }
            total += item.width + if count > 0 { m[0].left } else { px(0.) };
            if count + 1 < desired.len() {
                total += m[0].right
            }
            tallest = tallest.max(item.height + m[0].top + m[0].bottom);
            count += 1;
        }
        let vertical =
            count == 1 || total > width || (self.min_height > px(0.) && tallest > self.min_height);
        let pad = self.padding[vertical as usize];
        let mut at = if vertical { pad.top } else { pad.left };
        let mut first = true;
        desired
            .iter()
            .copied()
            .enumerate()
            .map(|(i, mut desired_size)| {
                if desired_size.width <= px(0.) || desired_size.height <= px(0.) {
                    return Bounds::default();
                }
                let m = self.margins[i][vertical as usize];
                let origin = if vertical {
                    if !first {
                        at += m.top
                    }
                    let p = point(pad.left + m.left, at);
                    at += desired_size.height + m.bottom;
                    p
                } else {
                    if !first {
                        at += m.left
                    }
                    let p = point(at, pad.top + m.top);
                    if i + 1 == desired.len() {
                        desired_size.width = desired_size.width.max(width - at)
                    }
                    at += desired_size.width + m.right;
                    p
                };
                first = false;
                Bounds::new(origin, desired_size)
            })
            .collect()
    }
}
impl Arrange for Layout {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let desired: Vec<_> = children
            .iter_mut()
            .map(|c| {
                c.layout_as_root(
                    size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                    w,
                    cx,
                )
            })
            .collect();
        let mut slots = self.positions(space.width, &desired);
        // XAML stretches the last slot but centers a child with a fixed Width
        // inside it. Re-measure with the final width so stretch still works.
        if let Some((child, slot)) = children.last_mut().zip(slots.last_mut())
            && slot.size.width > desired.last().unwrap().width
        {
            let actual = child.layout_as_root(slot.size.into(), w, cx);
            slot.origin.x += (slot.size.width - actual.width).max(px(0.)) * 0.5;
        }
        slots
    }
}
#[derive(IntoElement)]
pub struct InfoBarPanel {
    root: Div,
    children: Vec<AnyElement>,
    layout: Layout,
}
pub fn info_bar_panel() -> InfoBarPanel {
    InfoBarPanel {
        root: div(),
        children: vec![],
        layout: Layout::default(),
    }
}
impl InfoBarPanel {
    pub fn horizontal_orientation_padding(mut self, pad: Edges<Pixels>) -> Self {
        self.layout.padding[0] = pad;
        self
    }
    pub fn vertical_orientation_padding(mut self, pad: Edges<Pixels>) -> Self {
        self.layout.padding[1] = pad;
        self
    }
    pub fn parent_min_height(mut self, h: f32) -> Self {
        self.layout.min_height = px(h);
        self
    }
    /// Per-child horizontal and vertical orientation margins.
    pub fn item(
        mut self,
        child: impl IntoElement,
        horizontal: Edges<Pixels>,
        vertical: Edges<Pixels>,
    ) -> Self {
        self.children.push(child.into_any_element());
        self.layout.margins.push([horizontal, vertical]);
        self
    }
}
impl ParentElement for InfoBarPanel {
    fn extend(&mut self, values: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(values);
        self.layout
            .margins
            .resize(self.children.len(), Default::default());
    }
}
impl Styled for InfoBarPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for InfoBarPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.root.child(PanelBody {
            algorithm: self.layout,
            children: self.children,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wraps_only_below_boundary_or_if_too_tall() {
        let mut l = Layout {
            margins: vec![[Edges::all(px(4.)); 2]; 2],
            ..Default::default()
        };
        let a = [size(px(20.), px(16.)); 2];
        assert_eq!(l.positions(px(48.), &a)[1].origin, point(px(28.), px(4.)));
        assert_eq!(l.positions(px(47.), &a)[1].origin, point(px(4.), px(24.)));
        l.min_height = px(22.);
        assert_eq!(l.positions(px(200.), &a)[1].origin, point(px(4.), px(24.)));
    }
}
