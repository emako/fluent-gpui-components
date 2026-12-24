use super::*;
use crate::controls::items_repeater::ItemKeys;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum TableViewSortCycle {
    #[default]
    AscendingDescending,
    AscendingDescendingNone,
    DescendingAscending,
    DescendingAscendingNone,
}
impl TableViewSortCycle {
    fn next(self, current: SortDir) -> SortDir {
        let descending_first = matches!(
            self,
            Self::DescendingAscending | Self::DescendingAscendingNone
        );
        let (first, second) = if descending_first {
            (SortDir::Descending, SortDir::Ascending)
        } else {
            (SortDir::Ascending, SortDir::Descending)
        };
        if current == first {
            second
        } else if current == second
            && matches!(
                self,
                Self::AscendingDescendingNone | Self::DescendingAscendingNone
            )
        {
            SortDir::None
        } else {
            first
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableViewSort {
    pub column: SharedString,
    pub direction: SortDir,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableViewColumnReordered {
    pub column: SharedString,
    pub old_index: usize,
    pub new_index: usize,
}
#[derive(Default)]
pub(super) struct Expansion {
    default: bool,
    overrides: HashMap<SharedString, bool>,
}
impl Expansion {
    pub fn get(&self, k: &str) -> bool {
        self.overrides.get(k).copied().unwrap_or(self.default)
    }
    fn all(&mut self, open: bool) {
        self.default = open;
        self.overrides.clear()
    }
}

pub(super) struct ColumnState {
    pub min: f32,
    pub max: f32,
    pub cycle: Option<TableViewSortCycle>,
}
#[derive(Default)]
pub(super) struct State {
    pub keys: Option<Rc<ItemKeys>>,
    pub mode: TableViewSelectionMode,
    pub selected: Option<SharedString>,
    pub order: Vec<SharedString>,
    pub columns: HashMap<SharedString, ColumnState>,
    pub widths: HashMap<SharedString, f32>,
    pub actual: HashMap<SharedString, f32>,
    pub reordered: Vec<TableViewColumnReordered>,
    pub pending: Option<TableViewSort>,
    pub sort: Option<TableViewSort>,
    pub display: Rc<Projection>,
    pub changed: bool,
    pub groups: Expansion,
    pub rows: Expansion,
    pub loaders: [bool; 2],
}
impl State {
    pub fn reconcile<T>(
        &mut self,
        source: &Rc<ItemKeys>,
        columns: &[TableViewColumn<T>],
        mode: TableViewSelectionMode,
        loaders: [bool; 2],
    ) {
        let new = self
            .keys
            .as_ref()
            .is_none_or(|old| !Rc::ptr_eq(old, source));
        self.changed |= new || self.loaders != loaders;
        self.loaders = loaders;
        self.keys = Some(source.clone());
        self.mode = mode;
        if mode == TableViewSelectionMode::None
            || self
                .selected
                .as_ref()
                .is_some_and(|key| source.position(key).is_none())
        {
            self.selected = None;
        }
        let mut seen = HashSet::new();
        self.columns.clear();
        for col in columns {
            if !col.visible || !seen.insert(col.key.clone()) {
                continue;
            }
            self.columns.insert(
                col.key.clone(),
                ColumnState {
                    min: col.min,
                    max: col.max,
                    cycle: col.can_sort.then_some(col.cycle),
                },
            );
            if !self.order.contains(&col.key) {
                self.order.push(col.key.clone())
            }
        }
        self.order.retain(|name| seen.contains(name));
        self.widths.retain(|k, _| seen.contains(k));
        if self.sort.as_ref().is_some_and(|s| {
            self.columns
                .get(&s.column)
                .is_none_or(|c| c.cycle.is_none())
        }) {
            self.sort = None;
            self.changed = true
        }
        if new {
            self.rows
                .overrides
                .retain(|k, _| source.position(k).is_some());
        }
    }
}
/// Selection indices refer to the original ItemsSourceView. A sorted or
/// collapsed projection changes the view index without changing selection.
#[derive(Clone)]
pub struct TableViewHandle(pub(super) Rc<RefCell<State>>);
impl Default for TableViewHandle {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(State {
            groups: Expansion {
                default: true,
                ..Default::default()
            },
            ..Default::default()
        })))
    }
}
impl TableViewHandle {
    pub fn selected_key(&self) -> Option<SharedString> {
        self.0.borrow().selected.clone()
    }
    pub fn selected_index(&self) -> Option<usize> {
        let state = self.0.borrow();
        state.keys.as_ref()?.position(state.selected.as_ref()?)
    }
    pub fn selected_item<'a, T>(&self, source: &'a ItemsSourceView<T>) -> Option<&'a T> {
        source.item_from_key(&self.selected_key()?)
    }
    pub fn selected_view_index(&self) -> Option<usize> {
        let index = self.selected_index()?;
        self.0.borrow().display.visible.get(&index).copied()
    }
    pub fn display_order(&self) -> Vec<usize> {
        self.0
            .borrow()
            .display
            .rows
            .iter()
            .map(|r| r.index)
            .collect()
    }
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected_index() == Some(index)
    }
    pub fn select(&self, index: usize, w: &mut Window) -> bool {
        let mut state = self.0.borrow_mut();
        if state.mode == TableViewSelectionMode::None {
            return false;
        }
        let Some(key) = state.keys.as_ref().and_then(|m| m.get(index)).cloned() else {
            return false;
        };
        if state.selected.as_ref() == Some(&key) {
            return false;
        }
        state.selected = Some(key);
        w.refresh();
        true
    }
    pub fn deselect(&self, index: usize, w: &mut Window) -> bool {
        self.is_selected(index) && self.deselect_all(w)
    }
    pub fn deselect_all(&self, w: &mut Window) -> bool {
        let cleared = self.0.borrow_mut().selected.take().is_some();
        if cleared {
            w.refresh()
        }
        cleared
    }
    pub fn column_order(&self) -> Vec<SharedString> {
        self.0.borrow().order.clone()
    }
    pub fn column_width(&self, column: &str) -> Option<f32> {
        self.0.borrow().actual.get(column).copied()
    }
    pub fn sort(&self) -> Option<TableViewSort> {
        self.0.borrow().sort.clone()
    }
    /// Queue a sort. The table consults on_sorting before accepting it.
    pub fn sort_by_column(&self, column: &str, direction: SortDir, w: &mut Window) -> bool {
        let mut state = self.0.borrow_mut();
        if state.columns.get(column).is_none_or(|c| c.cycle.is_none()) {
            return false;
        }
        let request = TableViewSort {
            column: column.to_owned().into(),
            direction,
        };
        let old = state.pending.as_ref().or(state.sort.as_ref());
        if old == Some(&request) || (old.is_none() && direction == SortDir::None) {
            return false;
        }
        state.pending = Some(request);
        w.refresh();
        true
    }
    pub fn toggle_sort_direction(&self, column: &str, w: &mut Window) -> bool {
        let next = {
            let state = self.0.borrow();
            let Some(cycle) = state.columns.get(column).and_then(|v| v.cycle) else {
                return false;
            };
            let old = state
                .pending
                .as_ref()
                .or(state.sort.as_ref())
                .filter(|s| s.column.as_ref() == column);
            cycle.next(old.map_or(SortDir::None, |s| s.direction))
        };
        self.sort_by_column(column, next, w)
    }
    pub fn clear_sort(&self, w: &mut Window) -> bool {
        let col = {
            let state = self.0.borrow();
            state
                .pending
                .as_ref()
                .or(state.sort.as_ref())
                .map(|s| s.column.clone())
        };
        col.is_some_and(|c| self.sort_by_column(&c, SortDir::None, w))
    }
    pub fn resize_column(&self, column: &str, width: f32, w: &mut Window) -> bool {
        if !width.is_finite() {
            return false;
        }
        let mut s = self.0.borrow_mut();
        let Some(c) = s.columns.get(column) else {
            return false;
        };
        let width = width.clamp(c.min, c.max);
        if s.widths.get(column) == Some(&width) {
            return false;
        }
        s.widths.insert(column.to_owned().into(), width);
        w.refresh();
        true
    }
    pub fn reorder_column(&self, key: &str, to: usize, w: &mut Window) -> bool {
        let mut s = self.0.borrow_mut();
        let Some(old_index) = s.order.iter().position(|v| v.as_ref() == key) else {
            return false;
        };
        let new_index = to.min(s.order.len() - 1);
        if old_index == new_index {
            return false;
        }
        let column = s.order.remove(old_index);
        s.order.insert(new_index, column.clone());
        s.reordered.push(TableViewColumnReordered {
            column,
            old_index,
            new_index,
        });
        w.refresh();
        true
    }
    /// Re-evaluate closures which depend on data outside the immutable source.
    pub fn invalidate(&self, w: &mut Window) {
        self.0.borrow_mut().changed = true;
        w.refresh()
    }
    pub fn expand_all_rows(&self, w: &mut Window) {
        self.0.borrow_mut().rows.all(true);
        self.invalidate(w)
    }
    pub fn collapse_all_rows(&self, w: &mut Window) {
        self.0.borrow_mut().rows.all(false);
        self.invalidate(w)
    }
    pub fn expand_all_groups(&self, w: &mut Window) {
        self.0.borrow_mut().groups.all(true);
        self.invalidate(w)
    }
    pub fn collapse_all_groups(&self, w: &mut Window) {
        self.0.borrow_mut().groups.all(false);
        self.invalidate(w)
    }
    pub fn set_group_expanded(&self, key: impl Into<SharedString>, expanded: bool, w: &mut Window) {
        self.0
            .borrow_mut()
            .groups
            .overrides
            .insert(key.into(), expanded);
        self.invalidate(w)
    }
    pub fn set_row_expanded(&self, key: impl Into<SharedString>, expanded: bool, w: &mut Window) {
        self.0
            .borrow_mut()
            .rows
            .overrides
            .insert(key.into(), expanded);
        self.invalidate(w)
    }
}
