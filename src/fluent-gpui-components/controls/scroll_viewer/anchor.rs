//! Anchors use content coordinates. Scrolling changes their screen position,
//! while inserting rows above the anchor changes its content position.
type AnchorMemory = Rc<RefCell<Option<(SharedString, [f32; 2])>>>;
use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement, Pixels, SharedString, Styled, canvas, div,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Debug)]
pub struct ScrollAnchorCandidate {
    pub key: SharedString,
    /// Bounds in scrollable content coordinates, independent of scroll offset.
    pub bounds: Bounds<Pixels>,
}
pub(super) type ChooseAnchor = Rc<dyn Fn(&[ScrollAnchorCandidate]) -> Option<SharedString>>;
#[derive(Default, Clone)]
pub(super) struct Anchors {
    items: Rc<RefCell<Vec<ScrollAnchorCandidate>>>,
    last: AnchorMemory,
}

impl Anchors {
    pub fn marker(&self, key: SharedString, element: impl IntoElement) -> AnyElement {
        let items = self.items.clone();
        div()
            .relative()
            .flex_shrink_0()
            .child(element)
            .child(
                canvas(
                    move |bounds, _, _| {
                        items
                            .borrow_mut()
                            .push(ScrollAnchorCandidate { key, bounds })
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }
    pub fn current(&self) -> Option<SharedString> {
        self.last.borrow().as_ref().map(|(key, _)| key.clone())
    }
    pub fn begin(&self) {
        self.items.borrow_mut().clear()
    }
    pub fn arrange(
        &self,
        viewport: Bounds<Pixels>,
        offset: gpui::Point<Pixels>,
        mut requested: [Option<f32>; 2],
        ratios: [Option<f32>; 2],
        choose: Option<&ChooseAnchor>,
    ) -> [Option<f32>; 2] {
        if ratios == [None, None] && choose.is_none() {
            self.last.take();
            return requested;
        }
        let mut items = self.items.take();
        let size = [
            f32::from(viewport.size.width),
            f32::from(viewport.size.height),
        ];
        let pos = [-f32::from(offset.x), -f32::from(offset.y)];
        for item in &mut items {
            item.bounds.origin -= viewport.origin + offset;
        }
        let point = |a: &ScrollAnchorCandidate| {
            let b = a.bounds;
            [
                f32::from(b.origin.x)
                    + (f32::from(b.size.width) - size[0]) * ratios[0].unwrap_or(0.),
                f32::from(b.origin.y)
                    + (f32::from(b.size.height) - size[1]) * ratios[1].unwrap_or(0.),
            ]
        };
        if let Some((key, old)) = self.last.take()
            && let Some(item) = items.iter().find(|it| it.key == key)
        {
            let next = point(item);
            for axis in 0..2 {
                if ratios[axis].is_some() && requested[axis].is_none() {
                    let shift = next[axis] - old[axis];
                    if shift.abs() > 0.01 {
                        requested[axis] = Some(pos[axis] + shift);
                    }
                }
            }
        }
        let visible = [
            requested[0].unwrap_or(pos[0]),
            requested[1].unwrap_or(pos[1]),
        ];
        items.retain(|a| {
            f32::from(a.bounds.bottom()) > visible[1]
                && f32::from(a.bounds.top()) < visible[1] + size[1]
                && f32::from(a.bounds.right()) > visible[0]
                && f32::from(a.bounds.left()) < visible[0] + size[0]
        });
        let distance = |item: &ScrollAnchorCandidate| {
            let p = point(item);
            (0..2)
                .filter(|&i| ratios[i].is_some())
                .map(|i| (p[i] - visible[i]).powi(2))
                .sum::<f32>()
        };
        let chosen = choose
            .and_then(|f| f(&items))
            .and_then(|key| items.iter().find(|a| a.key == key))
            .or_else(|| {
                items
                    .iter()
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            });
        if let Some(chosen) = chosen {
            self.last.replace(Some((chosen.key.clone(), point(chosen))));
        }
        requested
    }
}
