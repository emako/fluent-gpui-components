//! Sibling constraints resolved independently in each axis. Forward
//! references and cross-axis dependencies are supported.
use super::panel_layout::{Arrange, PanelBody};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, Size, StyleRefinement, Styled, Window, div, point, px, size,
};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelativeLayoutError {
    Duplicate(SharedString),
    Unknown(SharedString),
    Cycle(SharedString),
}
#[derive(Clone)]
enum Edge {
    Panel,
    Same(SharedString),
    Opposite(SharedString),
}
#[derive(Default)]
struct Axis {
    start: Option<Edge>,
    end: Option<Edge>,
    center: Option<Edge>,
    extent: Option<f32>,
}
impl Axis {
    fn dependencies(&self) -> impl Iterator<Item = &SharedString> {
        [&self.start, &self.end, &self.center]
            .into_iter()
            .filter_map(|v| match v {
                Some(Edge::Same(k) | Edge::Opposite(k)) => Some(k),
                _ => None,
            })
    }
}

pub struct RelativeItem {
    name: SharedString,
    child: AnyElement,
    axes: [Axis; 2],
}
impl RelativeItem {
    pub fn new(name: impl Into<SharedString>, child: impl IntoElement) -> Self {
        Self {
            name: name.into(),
            child: div().size_full().child(child).into_any_element(),
            axes: Default::default(),
        }
    }
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.axes[0].extent = Some(width.max(0.));
        self.axes[1].extent = Some(height.max(0.));
        self
    }
    pub fn right_of(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[0].start = Some(Edge::Opposite(id.into()));
        self
    }
    pub fn left_of(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[0].end = Some(Edge::Opposite(id.into()));
        self
    }
    pub fn below(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[1].start = Some(Edge::Opposite(id.into()));
        self
    }
    pub fn above(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[1].end = Some(Edge::Opposite(id.into()));
        self
    }
    pub fn align_left_with(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[0].start = Some(Edge::Same(id.into()));
        self
    }
    pub fn align_right_with(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[0].end = Some(Edge::Same(id.into()));
        self
    }
    pub fn align_top_with(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[1].start = Some(Edge::Same(id.into()));
        self
    }
    pub fn align_bottom_with(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[1].end = Some(Edge::Same(id.into()));
        self
    }
    pub fn align_left_with_panel(mut self) -> Self {
        self.axes[0].start = Some(Edge::Panel);
        self
    }
    pub fn align_right_with_panel(mut self) -> Self {
        self.axes[0].end = Some(Edge::Panel);
        self
    }
    pub fn align_top_with_panel(mut self) -> Self {
        self.axes[1].start = Some(Edge::Panel);
        self
    }
    pub fn align_bottom_with_panel(mut self) -> Self {
        self.axes[1].end = Some(Edge::Panel);
        self
    }
    pub fn align_horizontal_center_with(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[0].center = Some(Edge::Same(id.into()));
        self
    }
    pub fn align_vertical_center_with(mut self, id: impl Into<SharedString>) -> Self {
        self.axes[1].center = Some(Edge::Same(id.into()));
        self
    }
    pub fn align_horizontal_center_with_panel(mut self) -> Self {
        self.axes[0].center = Some(Edge::Panel);
        self
    }
    pub fn align_vertical_center_with_panel(mut self) -> Self {
        self.axes[1].center = Some(Edge::Panel);
        self
    }
}

struct Order {
    keys: HashMap<SharedString, usize>,
    axes: [Vec<usize>; 2],
}
impl Order {
    fn for_items(items: &[RelativeItem]) -> Result<Self, RelativeLayoutError> {
        let mut keys = HashMap::new();
        for (index, item) in items.iter().enumerate() {
            if keys.insert(item.name.clone(), index).is_some() {
                return Err(RelativeLayoutError::Duplicate(item.name.clone()));
            }
        }
        let mut axes = [vec![], vec![]];
        for (axis, order) in axes.iter_mut().enumerate() {
            let mut incoming = vec![0; items.len()];
            let mut next = vec![vec![]; items.len()];
            let mut queue = VecDeque::new();
            for (index, item) in items.iter().enumerate() {
                for key in item.axes[axis].dependencies() {
                    let target = *keys
                        .get(key)
                        .ok_or_else(|| RelativeLayoutError::Unknown(key.clone()))?;
                    next[target].push(index);
                    incoming[index] += 1;
                }
                if incoming[index] == 0 {
                    queue.push_back(index)
                }
            }
            while let Some(i) = queue.pop_front() {
                order.push(i);
                for &child in &next[i] {
                    incoming[child] -= 1;
                    if incoming[child] == 0 {
                        queue.push_back(child)
                    }
                }
            }
            if let Some(i) = incoming.iter().position(|&n| n > 0) {
                return Err(RelativeLayoutError::Cycle(items[i].name.clone()));
            }
        }
        Ok(Self { keys, axes })
    }
}
struct Constraints {
    items: Vec<[Axis; 2]>,
    order: Order,
    spacing: f32,
}
impl Arrange for Constraints {
    fn arrange(
        &self,
        space: Size<Pixels>,
        children: &mut [AnyElement],
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let mut slots = vec![[(0_f32, 0_f32); 2]; children.len()];
        for (axis, available) in [f32::from(space.width), f32::from(space.height)]
            .into_iter()
            .enumerate()
        {
            for &i in &self.order.axes[axis] {
                let rules = &self.items[i][axis];
                let extent = rules.extent.unwrap_or_else(|| {
                    let width = if axis == 0 {
                        AvailableSpace::MaxContent
                    } else {
                        AvailableSpace::Definite(px(slots[i][0].1))
                    };
                    let size =
                        children[i].layout_as_root(size(width, AvailableSpace::MaxContent), w, cx);
                    if axis == 0 {
                        size.width.into()
                    } else {
                        size.height.into()
                    }
                });
                let get = |key: &SharedString| slots[self.order.keys[key]][axis];
                let start = rules.start.as_ref().map(|edge| match edge {
                    Edge::Panel => 0.,
                    Edge::Same(k) => get(k).0,
                    Edge::Opposite(k) => {
                        let (x, n) = get(k);
                        x + n + self.spacing
                    }
                });
                let end = rules.end.as_ref().map(|edge| match edge {
                    Edge::Panel => available,
                    Edge::Same(k) => {
                        let (x, n) = get(k);
                        x + n
                    }
                    Edge::Opposite(k) => get(k).0 - self.spacing,
                });
                let center = rules.center.as_ref().map(|edge| match edge {
                    Edge::Panel => available * 0.5,
                    Edge::Same(k) | Edge::Opposite(k) => {
                        let (x, n) = get(k);
                        x + n * 0.5
                    }
                });
                slots[i][axis] = match (start, end, center) {
                    (Some(x), Some(y), _) => (x, (y - x).max(0.)),
                    (Some(x), None, Some(mid)) => (x, ((mid - x) * 2.).max(0.)),
                    (None, Some(y), Some(mid)) => {
                        let n = ((y - mid) * 2.).max(0.);
                        (y - n, n)
                    }
                    (Some(x), _, _) => (x, extent),
                    (_, Some(y), _) => (y - extent, extent),
                    (_, _, Some(mid)) => (mid - extent / 2., extent),
                    _ => (0., extent),
                };
            }
        }
        slots
            .into_iter()
            .map(|[(x, w), (y, h)]| Bounds::new(point(px(x), px(y)), size(px(w), px(h))))
            .collect()
    }
}
#[derive(IntoElement)]
pub struct RelativePanel {
    panel: Div,
    items: Vec<RelativeItem>,
    spacing: f32,
}
pub fn relative_panel() -> RelativePanel {
    RelativePanel {
        panel: div().size_full(),
        items: vec![],
        spacing: 0.,
    }
}
impl RelativePanel {
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.);
        self
    }
    pub fn item(mut self, item: RelativeItem) -> Self {
        self.items.push(item);
        self
    }
    pub fn validate(&self) -> Result<(), RelativeLayoutError> {
        Order::for_items(&self.items).map(|_| ())
    }
    pub fn try_layout(self) -> Result<Div, RelativeLayoutError> {
        let order = Order::for_items(&self.items)?;
        let (items, children) = self
            .items
            .into_iter()
            .map(|item| (item.axes, item.child))
            .unzip();
        Ok(self.panel.child(PanelBody {
            children,
            algorithm: Constraints {
                items,
                order,
                spacing: self.spacing,
            },
        }))
    }
}
impl Styled for RelativePanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.panel.style()
    }
}
impl RenderOnce for RelativePanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.try_layout()
            .unwrap_or_else(|error| div().child(format!("RelativePanel {error:?}")))
    }
}
