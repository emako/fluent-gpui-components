use gpui::{App, SharedString, Window};
use std::{collections::BTreeSet, rc::Rc};

/// Stable, sorted snapshots. A lead index alone cannot distinguish removal from
/// addition, particularly for marquee, Shift ranges, or cascading tree changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionChanged<T = usize> {
    pub selected: Vec<T>,
    pub added: Vec<T>,
    pub removed: Vec<T>,
}
impl<T: Ord + Clone> SelectionChanged<T> {
    pub fn between(
        before: impl IntoIterator<Item = T>,
        after: impl IntoIterator<Item = T>,
    ) -> Self {
        let before: BTreeSet<_> = before.into_iter().collect();
        let after: BTreeSet<_> = after.into_iter().collect();
        Self {
            added: after.difference(&before).cloned().collect(),
            removed: before.difference(&after).cloned().collect(),
            selected: after.into_iter().collect(),
        }
    }
    pub fn changed(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty()
    }
}

pub(crate) type SelectionHandler<T = usize> =
    Rc<dyn Fn(SelectionChanged<T>, &mut Window, &mut App)>;

pub(crate) fn announce<T: Ord + Clone>(
    cb: &Option<SelectionHandler<T>>,
    event: SelectionChanged<T>,
    window: &mut Window,
    cx: &mut App,
) {
    if event.changed()
        && let Some(cb) = cb
    {
        cb(event, window, cx)
    }
}

use crate::{ListSelectionMode, SelectionModel};

#[derive(Clone)]
pub(crate) struct ChoiceBinding {
    model: gpui::Entity<SelectionModel>,
    mode: ListSelectionMode,
    changed: Option<SelectionHandler>,
}
pub(crate) struct ChoiceConfig {
    pub count: usize,
    pub mode: ListSelectionMode,
    pub selected: Option<SelectionModel>,
    pub source: Option<Rc<super::items_repeater::ItemKeys>>,
    pub changed: Option<SelectionHandler>,
}
impl ChoiceConfig {
    pub fn synchronized(mut self, current: Option<crate::CurrentItem>) -> Self {
        if self.mode == ListSelectionMode::Single
            && let (Some(cursor), Some(keys)) = (current, self.source.clone())
        {
            let index = cursor.key().and_then(|key| keys.position(&key));
            self.selected
                .get_or_insert_with(|| SelectionModel::from_indices(self.count, index));
            let original = self.changed.take();
            self.changed = Some(Rc::new(move |event, w, cx| {
                cursor.move_to(
                    event.selected.first().and_then(|i| keys.get(*i)).cloned(),
                    w,
                );
                if let Some(cb) = &original {
                    cb(event, w, cx)
                }
            }));
        }
        self
    }
}

/// Key changes are separate from index changes. A pure reorder should only
/// notify the latter, even if every visible label is identical.
pub(crate) fn observe_keys(
    key: u64,
    selected: impl IntoIterator<Item = usize>,
    keys: Option<&super::items_repeater::ItemKeys>,
    handler: Option<SelectionHandler<SharedString>>,
    w: &mut Window,
    cx: &mut App,
) {
    if let (Some(cb), Some(keys)) = (handler, keys) {
        let now = keys.for_selection(selected);
        let previous = w
            .use_keyed_state(("selection-values", key), cx, |_, _| {
                std::cell::RefCell::new(now.clone())
            })
            .read(cx)
            .replace(now.clone());
        let change = SelectionChanged::between(previous, now);
        if change.changed() {
            w.defer(cx, move |w, cx| cb(change, w, cx))
        }
    }
}
impl ChoiceBinding {
    pub fn bind(key: u64, config: ChoiceConfig, w: &mut Window, cx: &mut App) -> Self {
        let ChoiceConfig {
            count,
            mode,
            selected,
            source,
            changed,
        } = config;
        let model = w.use_keyed_state(key, cx, |_, _| SelectionModel::new(count));
        let prior = w.use_keyed_state(("choice-keys", key), cx, |_, _| {
            std::cell::RefCell::new(None)
        });
        // A controlled host may decline a request and repaint with the same
        // value. Only a different bound value is a programmatic change.
        let previous = prior
            .read(cx)
            .replace(Some((source.clone(), selected.clone())));
        let controlled = selected.is_some();
        let assigned = controlled
            && previous
                .as_ref()
                .is_some_and(|(_, bound)| *bound != selected);
        let old = previous.and_then(|(keys, _)| keys);
        let prev = model.read(cx).clone();
        let mut reindexed = false;
        model.update(cx, |m, _| {
            if let (Some(old), Some(new)) = (old, source)
                && !old.same_order(&new)
            {
                m.relocate(&old, &new, count);
                reindexed = true;
            }
            m.bind_items(count, mode, selected);
        });
        if (assigned || (!controlled && reindexed) || prev.item_count() > count)
            && let Some(cb) = changed.clone()
        {
            let delta = SelectionChanged::between(
                prev.selected_indices(),
                model.read(cx).selected_indices(),
            );
            if delta.changed() {
                w.defer(cx, move |w, cx| cb(delta, w, cx));
            }
        }
        Self {
            model,
            mode,
            changed,
        }
    }
    pub fn snapshot(&self, cx: &App) -> SelectionModel {
        self.model.read(cx).clone()
    }
    pub fn first_selected(&self, cx: &App) -> Option<usize> {
        self.model.read(cx).first_selected()
    }
    pub fn contains(&self, index: usize, cx: &App) -> bool {
        self.model.read(cx).is_selected(index)
    }
    fn update(&self, edit: impl FnOnce(&mut SelectionModel), w: &mut Window, cx: &mut App) {
        let before = self.model.read(cx).clone();
        self.model.update(cx, |m, _| edit(m));
        if self.changed.is_some() {
            announce(
                &self.changed,
                SelectionChanged::between(
                    before.selected_indices(),
                    self.model.read(cx).selected_indices(),
                ),
                w,
                cx,
            );
        }
        w.refresh()
    }
    pub fn select_all(&self, w: &mut Window, cx: &mut App) -> bool {
        if !self.mode.is_multi() {
            return false;
        }
        self.update(SelectionModel::select_all, w, cx);
        true
    }
    pub fn activate(&self, i: usize, mods: gpui::Modifiers, w: &mut Window, cx: &mut App) {
        if self.mode != ListSelectionMode::None {
            self.update(
                |m| m.activate(self.mode, i, mods.control || mods.platform, mods.shift),
                w,
                cx,
            )
        }
    }
}
