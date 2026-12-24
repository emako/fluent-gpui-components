//! Opt-in item gestures shared by list, grid and tree. Keep gesture memory
//! window-local; callbacks belong to the current frame, not the retained state.
use crate::controls::callbacks::{RefGuard, UiEvent, UiPair};
use gpui::{App, MouseMoveEvent, Pixels, Point, Window};
use std::{cell::RefCell, rc::Rc};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragItemsCompleted<T = usize> {
    pub source: T,
    pub target: Option<T>,
    pub reordered: bool,
}

pub(crate) struct ItemDrag<T> {
    pub enabled: bool,
    pub reorder: bool,
    pub starting: Option<RefGuard<T>>,
    pub completed: Option<UiEvent<DragItemsCompleted<T>>>,
    pub moved: Option<UiPair<T, T>>,
}
impl<T> Default for ItemDrag<T> {
    fn default() -> Self {
        Self {
            enabled: false,
            reorder: false,
            starting: None,
            completed: None,
            moved: None,
        }
    }
}
#[derive(Clone)]
struct Press<T> {
    source: T,
    origin: Point<Pixels>,
    permitted: Option<bool>,
}
pub(crate) struct Gesture<T> {
    config: ItemDrag<T>,
    press: Rc<RefCell<Option<Press<T>>>>,
}
impl<T: Clone + Eq + 'static> ItemDrag<T> {
    pub fn bind(self, key: u64, w: &mut Window, cx: &mut App) -> Rc<Gesture<T>> {
        let press = w
            .use_keyed_state(("item-drag", key), cx, |_, _| {
                Rc::new(RefCell::new(None::<Press<T>>))
            })
            .read(cx)
            .clone();
        if !self.enabled && !self.reorder {
            press.take();
        }
        Rc::new(Gesture {
            config: self,
            press,
        })
    }
}
impl<T: Clone + Eq> Gesture<T> {
    pub fn active_source(&self) -> Option<T> {
        self.press
            .borrow()
            .as_ref()
            .filter(|p| p.permitted == Some(true))
            .map(|p| p.source.clone())
    }
    pub fn arm(&self, source: Option<T>, origin: Point<Pixels>) {
        if self.config.enabled || self.config.reorder {
            self.press.replace(source.map(|source| Press {
                source,
                origin,
                permitted: None,
            }));
        }
    }
    pub fn track(&self, ev: &MouseMoveEvent, w: &mut Window, cx: &mut App) {
        if !ev.dragging() {
            self.press.take();
            return;
        }
        let Some(press) = self.press.borrow().clone() else {
            return;
        };
        if press.permitted.is_some() {
            return;
        }
        let delta = ev.position - press.origin;
        if delta.x.abs().max(delta.y.abs()) < gpui::px(4.) {
            return;
        }
        let allow = self
            .config
            .starting
            .as_ref()
            .is_none_or(|cb| cb(&press.source, w, cx));
        if let Some(p) = self.press.borrow_mut().as_mut() {
            p.permitted = Some(allow)
        }
        w.refresh();
    }
    pub fn finish(&self, target: Option<T>, w: &mut Window, cx: &mut App) -> bool {
        let Some(press) = self.press.take() else {
            return false;
        };
        let Some(allow) = press.permitted else {
            return false;
        };
        if allow {
            let source = press.source;
            let mut reordered = false;
            if self.config.reorder
                && let Some(to) = &target
                && *to != source
                && let Some(cb) = &self.config.moved
            {
                cb(source.clone(), to.clone(), w, cx);
                reordered = true;
            }
            if let Some(cb) = &self.config.completed {
                cb(
                    DragItemsCompleted {
                        source,
                        target,
                        reordered,
                    },
                    w,
                    cx,
                )
            }
        }
        w.refresh();
        true
    }
}
