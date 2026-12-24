//! A target window owns the decision to accept a tab. The host continues
//! to own both collections and can transfer the document along with its key.
use super::{TabDragCallback, TabDragEvent, TabItem, TabRequest};
use gpui::{App, ElementId, Pixels, Point, Window, WindowId};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

type Check = Rc<dyn Fn(&TabDragEvent, &mut Window, &mut App) -> bool>;
pub(super) type WindowRequest =
    Rc<dyn Fn(&TabDragEvent, &mut Window, &mut App) -> Option<WindowId>>;

#[derive(Default, Clone)]
pub(super) struct DropPolicy {
    pub allow: bool,
    pub drag_over: Option<Check>,
    pub dropping: Option<Check>,
    pub dropped: Option<TabDragCallback>,
    pub strip_drop: Option<TabDragCallback>,
}
impl DropPolicy {
    pub fn accept(
        &self,
        event: &TabDragEvent,
        external: bool,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.allow
            && self.drag_over.as_ref().is_none_or(|f| f(event, w, cx))
            && (!external || self.dropping.as_ref().is_none_or(|f| f(event, w, cx)))
    }
    pub fn notify(&self, event: &TabDragEvent, external: bool, w: &mut Window, cx: &mut App) {
        if let Some(cb) = &self.strip_drop {
            cb(event.clone(), w, cx)
        }
        if external && let Some(cb) = &self.dropped {
            cb(event.clone(), w, cx)
        }
    }
}
struct Target {
    window: WindowId,
    items: Rc<Vec<TabItem>>,
    policy: DropPolicy,
    selected: Option<usize>,
}

/// A weak view of the mounted tab strip. Use the target window's context
/// when handing off a drag from a different window.
#[derive(Default, Clone)]
pub struct TabViewHandle(Rc<RefCell<Weak<Target>>>);
impl TabViewHandle {
    pub(super) fn mount(
        &self,
        key: u64,
        items: Rc<Vec<TabItem>>,
        selected: Option<usize>,
        policy: DropPolicy,
        w: &mut Window,
    ) {
        let target = Rc::new(Target {
            window: w.window_handle().window_id(),
            items,
            policy,
            selected,
        });
        self.0.replace(Rc::downgrade(&target));
        w.with_global_id(ElementId::from(("tab-target", key)), |id, w| {
            w.with_element_state(id, |_: Option<Rc<Target>>, _| ((), target))
        });
    }
    pub fn window_id(&self) -> Option<WindowId> {
        Some(self.0.borrow().upgrade()?.window)
    }
    pub fn container_from_index(&self, index: usize) -> Option<TabRequest> {
        let target = self.0.borrow().upgrade()?;
        Some(TabRequest {
            index,
            item: target.items.get(index)?.clone(),
        })
    }
    pub fn container_from_key(&self, key: &str) -> Option<TabRequest> {
        let target = self.0.borrow().upgrade()?;
        let index = target
            .items
            .iter()
            .position(|t| t.key.as_deref() == Some(key))?;
        self.container_from_index(index)
    }
    pub fn selected_item(&self) -> Option<TabRequest> {
        self.container_from_index(self.0.borrow().upgrade()?.selected?)
    }
    pub fn try_drop_external(
        &self,
        source: TabRequest,
        index: usize,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(target) = self.0.borrow().upgrade() else {
            return false;
        };
        if target.window != w.window_handle().window_id()
            || index > target.items.len()
            || (target.policy.dropped.is_none() && target.policy.strip_drop.is_none())
            || source
                .item
                .key
                .as_ref()
                .is_some_and(|k| target.items.iter().any(|t| t.key.as_ref() == Some(k)))
        {
            return false;
        }
        let event = TabDragEvent {
            source,
            position,
            destination: Some(index),
            new_window_id: Some(target.window),
        };
        if !target.policy.accept(&event, true, w, cx) {
            return false;
        }
        target.policy.notify(&event, true, w, cx);
        w.refresh();
        true
    }
}
