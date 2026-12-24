//! A cancellable request with a scoped, single-use completion. The view owns
//! the gate. A task returning after the view was unmounted cannot dismiss its
//! replacement, even if the replacement uses the same element ID.
use gpui::{App, Window};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

type Finish = Box<dyn FnOnce(&mut Window, &mut App) -> bool>;
pub(crate) type Closing<T> = Rc<dyn Fn(&CloseRequest<T>, &mut Window, &mut App)>;
#[derive(Clone, Default)]
pub(crate) struct CloseGate(Rc<Cell<bool>>);

struct Pending {
    gate: Weak<Cell<bool>>,
    waiters: Cell<usize>,
    cancelled: Cell<bool>,
    finish: RefCell<Option<Finish>>,
}
impl Pending {
    fn release(&self, allow: bool, w: &mut Window, cx: &mut App) {
        if !allow {
            self.cancelled.set(true)
        }
        self.waiters.set(self.waiters.get() - 1);
        if self.waiters.get() != 0 {
            return;
        }
        let Some(gate) = self.gate.upgrade() else {
            return;
        };
        if self.cancelled.get() {
            gate.set(false);
        } else if let Some(finish) = self.finish.take() {
            gate.set(finish(w, cx));
        }
        w.refresh();
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        // An abandoned asynchronous operation is a rejection, never consent.
        if self.waiters.get() != 0
            && let Some(gate) = self.gate.upgrade()
        {
            gate.set(false);
        }
    }
}

pub struct CloseRequest<T> {
    pub result: T,
    pending: Rc<Pending>,
}
impl<T> CloseRequest<T> {
    pub fn cancel(&self) {
        self.pending.cancelled.set(true)
    }
    pub fn is_cancelled(&self) -> bool {
        self.pending.cancelled.get()
    }
    pub fn get_deferral(&self) -> CloseDeferral {
        self.pending.waiters.set(self.pending.waiters.get() + 1);
        CloseDeferral(Some(self.pending.clone()))
    }
}
#[must_use = "complete the deferral when the operation finishes"]
pub struct CloseDeferral(Option<Rc<Pending>>);
impl CloseDeferral {
    pub fn complete(mut self, allow: bool, window: &mut Window, cx: &mut App) {
        if let Some(pending) = self.0.take() {
            pending.release(allow, window, cx);
        }
    }
}
impl Drop for CloseDeferral {
    fn drop(&mut self) {
        if let Some(pending) = self.0.take() {
            pending.cancelled.set(true);
            if pending.waiters.get() > 1 {
                pending.waiters.set(pending.waiters.get() - 1);
            }
        }
    }
}
impl CloseGate {
    pub fn pending(&self) -> bool {
        self.0.get()
    }
    pub fn request<T>(
        &self,
        result: T,
        closing: &Option<Closing<T>>,
        w: &mut Window,
        cx: &mut App,
        finish: impl FnOnce(&mut Window, &mut App) -> bool + 'static,
    ) {
        if self.0.replace(true) {
            return;
        }
        let req = CloseRequest {
            result,
            pending: Rc::new(Pending {
                gate: Rc::downgrade(&self.0),
                waiters: Cell::new(1),
                cancelled: Cell::new(false),
                finish: RefCell::new(Some(Box::new(finish))),
            }),
        };
        if let Some(cb) = closing {
            cb(&req, w, cx)
        }
        req.pending.release(true, w, cx);
        w.refresh();
    }
}
