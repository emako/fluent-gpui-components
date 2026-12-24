//! Check state survives the short-lived popup. Paths start with a group
//! index in MenuBar and at the first entry in a standalone MenuFlyout.
use super::MenuFlyoutEntry;
use gpui::SharedString;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuCheckChanged {
    pub path: Vec<usize>,
    pub checked: bool,
    pub group: Option<SharedString>,
    pub unchecked: Option<Vec<usize>>,
}
struct Entry {
    label: SharedString,
    supplied: bool,
    checked: bool,
    radio: bool,
    group: Option<SharedString>,
}
type Checks = BTreeMap<Vec<usize>, Entry>;
#[derive(Default, Clone)]
pub struct MenuCheckState(Rc<RefCell<Checks>>);
impl MenuCheckState {
    pub fn checked(&self, path: &[usize]) -> Option<bool> {
        self.0.borrow().get(path).map(|v| v.checked)
    }
    /// Reinitialize from the application-provided checks on the next draw.
    pub fn reset(&self, w: &mut gpui::Window) {
        self.0.borrow_mut().clear();
        w.refresh();
    }
    pub(crate) fn sync<'a>(
        &self,
        roots: impl IntoIterator<Item = (Vec<usize>, &'a [MenuFlyoutEntry])>,
    ) {
        fn add(
            prefix: &mut Vec<usize>,
            items: &[MenuFlyoutEntry],
            old: &Checks,
            next: &mut Checks,
            any: &mut BTreeMap<SharedString, Vec<usize>>,
        ) {
            for (i, item) in items.iter().enumerate() {
                let MenuFlyoutEntry::Item {
                    label,
                    checked,
                    radio,
                    group,
                    children,
                    ..
                } = item
                else {
                    continue;
                };
                prefix.push(i);
                if let Some(supplied) = *checked {
                    let prev = old
                        .get(prefix)
                        .filter(|e| e.label == *label && e.group == *group && e.radio == *radio);
                    let changed = prev.is_some_and(|e| e.supplied != supplied);
                    let mut checked = prev.filter(|_| !changed).map_or(supplied, |e| e.checked);
                    if checked
                        && *radio
                        && let Some(name) = group
                    {
                        if let Some(first) = any.get(name) {
                            if changed {
                                if let Some(old) = next.get_mut(first) {
                                    old.checked = false;
                                }
                            } else {
                                checked = false;
                            }
                        }
                        if checked {
                            any.insert(name.clone(), prefix.clone());
                        }
                    }
                    next.insert(
                        prefix.clone(),
                        Entry {
                            label: label.clone(),
                            checked,
                            supplied,
                            radio: *radio,
                            group: group.clone(),
                        },
                    );
                }
                if !children.is_empty() {
                    add(prefix, children, old, next, any);
                }
                prefix.pop();
            }
        }
        let mut next = Checks::default();
        let mut groups = BTreeMap::new();
        for (mut prefix, entries) in roots {
            add(
                &mut prefix,
                entries,
                &self.0.borrow(),
                &mut next,
                &mut groups,
            );
        }
        self.0.replace(next);
    }
    pub(super) fn choose(&self, path: Vec<usize>) -> Option<MenuCheckChanged> {
        let mut entries = self.0.borrow_mut();
        let target = entries.get_mut(&path)?;
        if target.radio && target.checked {
            return None;
        }
        target.checked = !target.checked;
        let checked = target.checked;
        let group = target.group.clone();
        let mut unchecked = None;
        if target.radio
            && let Some(name) = &group
        {
            for (at, e) in entries.iter_mut() {
                if *at != path && e.radio && e.checked && e.group.as_ref() == Some(name) {
                    e.checked = false;
                    unchecked = Some(at.clone());
                }
            }
        }
        Some(MenuCheckChanged {
            path,
            checked,
            group,
            unchecked,
        })
    }
}
