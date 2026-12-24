use super::{TreeNode, TreeSelState, cascade_multi_state};
use crate::SelectionChanged;
use std::collections::HashMap;

// Explicit keys survive reparenting. The default uses the label path and
// duplicate occurrence, so swapping distinct siblings never swaps selection.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
enum Identity {
    Key(String),
    Label(Box<Option<Identity>>, String, usize),
}

#[derive(Clone, Debug, Default)]
pub struct TreeSelection {
    pub(super) states: HashMap<Vec<usize>, TreeSelState>,
    binding: HashMap<Identity, (Vec<usize>, bool)>,
}

impl TreeSelection {
    pub(super) fn is_bound(&self) -> bool {
        !self.binding.is_empty()
    }
    /// Remap checked paths to stable node identities, reporting index moves,
    /// removals and children realized under a previously checked node.
    pub fn reconcile(&mut self, nodes: &[TreeNode]) -> SelectionChanged<Vec<usize>> {
        let before = self.selected_paths();
        let previous = std::mem::take(self);
        fn visit(
            nodes: &[TreeNode],
            parent: Option<&Identity>,
            path: &mut Vec<usize>,
            inherit: bool,
            old: &TreeSelection,
            new: &mut TreeSelection,
        ) -> TreeSelState {
            let mut occurrences = HashMap::new();
            let mut full = true;
            let mut any = false;
            for (idx, node) in nodes.iter().enumerate() {
                path.push(idx);
                let occurrence = occurrences.entry(&node.text).or_insert(0);
                let id = match &node.key {
                    Some(key) => Identity::Key(key.clone()),
                    None => {
                        Identity::Label(Box::new(parent.cloned()), node.text.clone(), *occurrence)
                    }
                };
                *occurrence += 1;
                let existing = old.binding.get(&id);
                let previous = existing
                    .filter(|(_, checked)| *checked == node.checked)
                    .and_then(|(p, _)| old.states.get(p))
                    .copied();
                let checked = previous.map_or(
                    node.checked || (inherit && existing.is_none() && !node.disabled),
                    |s| s == TreeSelState::Selected,
                );
                let own = if checked {
                    TreeSelState::Selected
                } else {
                    TreeSelState::None
                };
                let state = if node.children.is_empty() {
                    own
                } else {
                    let children = visit(&node.children, Some(&id), path, checked, old, new);
                    if node.children.iter().all(|c| c.disabled) {
                        own
                    } else {
                        children
                    }
                };
                new.binding.insert(id, (path.clone(), node.checked));
                new.states.insert(path.clone(), state);
                if !node.disabled {
                    full &= state == TreeSelState::Selected;
                    any |= state != TreeSelState::None;
                }
                path.pop();
            }
            if !any {
                TreeSelState::None
            } else if full {
                TreeSelState::Selected
            } else {
                TreeSelState::Partial
            }
        }
        visit(nodes, None, &mut Vec::new(), false, &previous, self);
        SelectionChanged::between(before, self.selected_paths())
    }
    pub fn selected_paths(&self) -> Vec<Vec<usize>> {
        let mut selected: Vec<_> = self
            .states
            .iter()
            .filter(|(_, s)| **s == TreeSelState::Selected)
            .map(|(p, _)| p.clone())
            .collect();
        selected.sort_unstable();
        selected
    }
    pub fn set_selected(
        &mut self,
        nodes: &[TreeNode],
        path: &[usize],
        selected: bool,
    ) -> SelectionChanged<Vec<usize>> {
        self.reconcile(nodes);
        let before = self.selected_paths();
        cascade_multi_state(nodes, path, selected, &mut self.states);
        SelectionChanged::between(before, self.selected_paths())
    }
    pub fn select_all(&mut self, nodes: &[TreeNode]) -> SelectionChanged<Vec<usize>> {
        self.reconcile(nodes);
        let before = self.selected_paths();
        for (i, node) in nodes.iter().enumerate() {
            if !node.disabled {
                cascade_multi_state(nodes, &[i], true, &mut self.states)
            }
        }
        SelectionChanged::between(before, self.selected_paths())
    }
    pub fn deselect_all(&mut self) -> SelectionChanged<Vec<usize>> {
        let before = self.selected_paths();
        self.states
            .values_mut()
            .for_each(|v| *v = TreeSelState::None);
        SelectionChanged::between(before, [])
    }
}
