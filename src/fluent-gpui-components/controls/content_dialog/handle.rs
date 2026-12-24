use super::DialogResult;
use gpui::Window;
use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Default)]
struct Session {
    result: Cell<Option<DialogResult>>,
    waiters: RefCell<Vec<Waker>>,
    exiting: Cell<bool>,
    hide: Cell<bool>,
}
impl Session {
    fn finish(&self, result: DialogResult) {
        self.result.set(Some(result));
        for waker in self.waiters.take() {
            waker.wake()
        }
    }
}

/// Bind the handle to a mounted dialog. Repeated calls while it is open
/// observe the same result. A subsequent show starts a new session.
#[derive(Default, Clone)]
pub struct ContentDialogHandle(Rc<RefCell<Option<Rc<Session>>>>);
impl ContentDialogHandle {
    pub fn show_async(&self, w: &mut Window) -> DialogFuture {
        let session = self
            .0
            .borrow_mut()
            .get_or_insert_with(Default::default)
            .clone();
        w.refresh();
        DialogFuture(session)
    }
    pub fn hide(&self, w: &mut Window) {
        if let Some(s) = self.0.borrow().as_ref() {
            s.hide.set(true);
            w.refresh();
        }
    }
    pub fn is_open(&self) -> bool {
        self.0.borrow().as_ref().is_some_and(|s| !s.exiting.get())
    }
    pub(super) fn requested(&self) -> bool {
        self.0
            .borrow()
            .as_ref()
            .is_some_and(|s| s.hide.replace(false))
    }
    pub(super) fn exit(&self) {
        if let Some(s) = self.0.borrow().as_ref() {
            s.exiting.set(true);
        }
    }
    pub(super) fn mount(&self) -> Option<MountedSession> {
        self.0.borrow().as_ref().map(|session| MountedSession {
            handle: self.clone(),
            session: session.clone(),
        })
    }
}

// Only the element's consecutive-frame state owns this guard. Neither a
// pending deferral nor a DialogFuture should keep a detached window alive.
pub(super) struct MountedSession {
    handle: ContentDialogHandle,
    session: Rc<Session>,
}
impl MountedSession {
    pub fn matches(&self, handle: &ContentDialogHandle) -> bool {
        handle
            .0
            .borrow()
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(&self.session, s))
    }
    pub fn finish(&self, result: DialogResult) {
        if self.matches(&self.handle) {
            self.handle.0.take();
            self.session.finish(result);
        }
    }
}
impl Drop for MountedSession {
    fn drop(&mut self) {
        self.finish(DialogResult::None);
    }
}
pub struct DialogFuture(Rc<Session>);
impl Future for DialogFuture {
    type Output = DialogResult;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(result) = self.0.result.get() {
            return Poll::Ready(result);
        }
        let mut wakers = self.0.waiters.borrow_mut();
        if !wakers.iter().any(|w| w.will_wake(cx.waker())) {
            wakers.push(cx.waker().clone());
        }
        Poll::Pending
    }
}
