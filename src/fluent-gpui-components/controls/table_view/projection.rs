//! Ordered source indices and hierarchy metadata. No GPUI cells are
//! constructed while sorting or expanding the logical projection.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Projection {
    pub rows: Vec<Row>,
    pub groups: Vec<TableViewGroup>,
    pub visible: HashMap<usize, usize>,
}
pub(super) struct Row {
    pub index: usize,
    pub level: usize,
    pub expandable: bool,
    pub expanded: bool,
}
#[derive(Clone, Debug)]
pub struct TableViewGroup {
    pub key: SharedString,
    pub item_count: usize,
    pub visible_count: usize,
    pub expanded: bool,
}
fn sort<T>(
    indices: &mut [usize],
    source: &ItemsSourceView<T>,
    column: &TableViewColumn<T>,
    direction: SortDir,
) {
    if indices.len() < 2 {
        return;
    }
    let desc = direction == SortDir::Descending;
    if let Some(cmp) = &column.compare {
        indices.sort_by(|&a, &b| {
            let order = cmp(source.get(a).unwrap(), source.get(b).unwrap());
            if desc { order.reverse() } else { order }
        });
    } else {
        let text = |i: &usize| (column.label)(source.get(*i).unwrap());
        if desc {
            indices.sort_by_cached_key(|i| std::cmp::Reverse(text(i)))
        } else {
            indices.sort_by_cached_key(text)
        }
    }
}

impl Projection {
    pub fn build<T>(view: &TableView<T>, state: &state::State) -> Self {
        let source = &view.source;
        let n = source.len();
        let get = |i| source.get(i).expect("index from the current source");
        let mut roots = vec![];
        let mut branches: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut parents = vec![None; n];
        if let Some(parent) = &view.parent {
            for (i, p) in parents.iter_mut().enumerate() {
                *p = parent(get(i))
                    .as_deref()
                    .and_then(|name| source.index_from_key(name))
                    .filter(|&j| i != j);
            }
            // A parent cycle is invalid data. Cut one link deterministically
            // instead of recursing forever or losing every member of the cycle.
            let mut visited = vec![false; n];
            for i in 0..n {
                if visited[i] {
                    continue;
                }
                let mut path = vec![];
                let mut p = Some(i);
                while let Some(node) = p {
                    if visited[node] {
                        if path.contains(&node) {
                            parents[node] = None
                        }
                        break;
                    }
                    visited[node] = true;
                    path.push(node);
                    p = parents[node];
                }
            }
        }
        for (i, parent) in parents.into_iter().enumerate() {
            if let Some(parent) = parent {
                branches.entry(parent).or_default().push(i)
            } else {
                roots.push(i)
            }
        }
        let mut groups: Vec<(SharedString, Vec<usize>)> = vec![];
        if let Some(group_by) = &view.group {
            let mut by_key = HashMap::new();
            for index in roots {
                let name = group_by(get(index));
                let position = *by_key.entry(name.clone()).or_insert_with(|| {
                    let pos = groups.len();
                    groups.push((name, vec![]));
                    pos
                });
                groups[position].1.push(index);
            }
        } else {
            groups.push(("".into(), roots))
        }
        if let Some(sort_spec) = &state.sort
            && let Some(column) = view.columns.iter().find(|c| c.key == sort_spec.column)
        {
            for (_, indices) in &mut groups {
                sort(indices, source, column, sort_spec.direction)
            }
            for children in branches.values_mut() {
                sort(children, source, column, sort_spec.direction)
            }
        }
        let mut result = Self::default();
        for (key, indices) in groups {
            let expanded = view.group.is_none() || state.groups.get(&key);
            let first = result.rows.len();
            if expanded {
                let mut work = indices
                    .iter()
                    .copied()
                    .rev()
                    .map(|i| (i, 0))
                    .collect::<Vec<_>>();
                while let Some((index, level)) = work.pop() {
                    let children = branches.get(&index);
                    let expandable = children.is_some();
                    let open = expandable && state.rows.get(source.key_from_index(index).unwrap());
                    result.visible.insert(index, result.rows.len());
                    result.rows.push(Row {
                        index,
                        level,
                        expandable,
                        expanded: open,
                    });
                    if open && let Some(items) = children {
                        work.extend(items.iter().rev().map(|&i| (i, level + 1)));
                    }
                }
            }
            if view.group.is_some() {
                result.groups.push(TableViewGroup {
                    key,
                    item_count: indices.len(),
                    visible_count: result.rows.len() - first,
                    expanded,
                });
            }
        }
        result
    }
}
