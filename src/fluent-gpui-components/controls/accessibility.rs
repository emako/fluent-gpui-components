//! Common AccessKit value metadata. No native automation dependency is needed by the library.
use super::callbacks::UiEvent;
use gpui::{AccessibleAction, Div, Role, SharedString, Stateful, StatefulInteractiveElement};

pub(crate) struct NumericValue {
    pub name: Option<SharedString>,
    pub value: Option<f64>,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub enabled: bool,
}
impl NumericValue {
    pub fn bind(
        self,
        element: Stateful<Div>,
        role: Role,
        update: Option<UiEvent<f64>>,
    ) -> Stateful<Div> {
        let mut node = element.role(role);
        if let Some(name) = self.name {
            node = node.aria_label(name)
        }
        let set = update.filter(|_| self.enabled);
        let readonly = set.is_none();
        node = node.a11y_synthetic_children(move |tree| {
            if !self.enabled {
                tree.parent_node().set_disabled()
            }
            if readonly {
                tree.parent_node().set_read_only()
            }
        });
        let min = self.min;
        let max = self.max.max(min);
        if !min.is_finite() || !max.is_finite() {
            return node;
        }
        if let Some(value) = self.value.filter(|v| v.is_finite()) {
            let value = value.clamp(min, max);
            node = node
                .aria_numeric_value(value)
                .aria_min_numeric_value(min)
                .aria_max_numeric_value(max);
            if let Some(set) = set {
                let step = self.step;
                if step.is_finite() && step > 0. {
                    node = node.aria_numeric_value_step(step);
                    for (action, delta) in [
                        (AccessibleAction::Increment, step),
                        (AccessibleAction::Decrement, -step),
                    ] {
                        let change = set.clone();
                        node = node.on_a11y_action(action, move |_, w, cx| {
                            change((value + delta).clamp(min, max), w, cx)
                        });
                    }
                }
                node = node.on_a11y_action(AccessibleAction::SetValue, move |data, w, cx| {
                    if let Some(gpui::accesskit::ActionData::NumericValue(next)) = data
                        && next.is_finite()
                    {
                        set(next.clamp(min, max), w, cx)
                    }
                });
            }
        }
        node
    }
}

pub(crate) fn collection(
    element: Stateful<Div>,
    name: Option<SharedString>,
    count: usize,
    multiple: bool,
    enabled: bool,
) -> Stateful<Div> {
    let mut node = element.role(Role::ListBox).aria_size_of_set(count);
    if let Some(name) = name {
        node = node.aria_label(name);
    }
    node.a11y_synthetic_children(move |tree| {
        if multiple {
            tree.parent_node().set_multiselectable()
        }
        if !enabled {
            tree.parent_node().set_disabled()
        }
    })
}
pub(crate) fn option(
    element: Stateful<Div>,
    label: Option<SharedString>,
    index: usize,
    selected: bool,
    active: bool,
    enabled: bool,
) -> Stateful<Div> {
    let mut option = element
        .role(Role::ListBoxOption)
        .aria_position_in_set(index)
        .aria_selected(selected);
    if let Some(label) = label {
        option = option.aria_label(label)
    }
    if active {
        option = option.aria_active_descendant()
    }
    if !enabled {
        option = option.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
    }
    option
}
