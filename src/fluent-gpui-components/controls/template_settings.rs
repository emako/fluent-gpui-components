//! Read-only snapshots of a mounted control's layout and template values.
//! The window owns the value while the control is present. Retaining a
//! handle never retains the view, window, or a detached control.
use gpui::Window;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

type Slot<T> = RefCell<Option<T>>;
/// Use one handle per mounted instance. Read after layout, for example
/// from an event handler. A detached control returns None.
pub struct TemplateSettingsHandle<T>(Rc<RefCell<Weak<Slot<T>>>>);
impl<T> Clone for TemplateSettingsHandle<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T> Default for TemplateSettingsHandle<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}
impl<T: Clone> TemplateSettingsHandle<T> {
    pub fn get(&self) -> Option<T> {
        self.0.borrow().upgrade()?.borrow().clone()
    }
}
pub(crate) struct SettingsWriter<T>(Weak<Slot<T>>);
impl<T> SettingsWriter<T> {
    pub fn set(&self, value: T) {
        if let Some(slot) = self.0.upgrade() {
            slot.replace(Some(value));
        }
    }
}
impl<T: 'static> TemplateSettingsHandle<T> {
    pub(crate) fn bind(&self, key: u64, w: &mut Window) -> SettingsWriter<T> {
        w.with_global_id(("fluent-template", key).into(), |id, w| {
            w.with_element_state(id, |old: Option<Rc<Slot<T>>>, _| {
                let value = old
                    .filter(|v| Weak::ptr_eq(&Rc::downgrade(v), &self.0.borrow()))
                    .unwrap_or_default();
                let weak = Rc::downgrade(&value);
                self.0.replace(weak.clone());
                (SettingsWriter(weak), value)
            })
        })
    }
    pub(crate) fn publish(&self, key: u64, value: T, w: &mut Window) {
        self.bind(key, w).set(value);
    }
}
