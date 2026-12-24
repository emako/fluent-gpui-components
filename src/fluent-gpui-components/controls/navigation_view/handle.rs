use super::*;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NavigationViewOverflowLabelMode {
    MoreLabel,
    #[default]
    NoLabel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShoulderNavigation {
    Never,
    Always,
    #[default]
    WhenSelectionFollowsFocus,
}
#[derive(Clone, Debug)]
pub struct NavigationContainer {
    pub item: NavItem,
    pub parent_id: Option<usize>,
    pub is_selected: bool,
    pub is_child_selected: bool,
    pub has_unrealized_children: bool,
    pub is_expanded: bool,
}

#[derive(Default, Clone)]
pub struct NavigationViewHandle {
    mode: Rc<Cell<Option<NavDisplayMode>>>,
    containers: Rc<RefCell<Vec<NavigationContainer>>>,
    expansion: Rc<RefCell<HashMap<usize, bool>>>,
    shoulder: Rc<Cell<Option<bool>>>,
}
impl NavigationViewHandle {
    pub fn display_mode(&self) -> Option<NavDisplayMode> {
        self.mode.get()
    }
    pub fn container_from_menu_item(&self, id: usize) -> Option<NavigationContainer> {
        self.containers
            .borrow()
            .iter()
            .find(|c| c.item.id == id)
            .cloned()
    }
    pub fn menu_item_from_container(&self, container: &NavigationContainer) -> Option<NavItem> {
        self.container_from_menu_item(container.item.id)
            .map(|c| c.item)
    }
    pub fn selected_item(&self) -> Option<NavItem> {
        self.containers
            .borrow()
            .iter()
            .find(|c| c.is_selected)
            .map(|c| c.item.clone())
    }
    pub fn settings_item(&self) -> Option<NavItem> {
        self.container_from_menu_item(NAV_SETTINGS_ID)
            .map(|c| c.item)
    }
    fn set_expanded(&self, id: usize, expanded: bool, w: &mut Window) -> bool {
        if !self
            .container_from_menu_item(id)
            .is_some_and(|c| c.item.has_children)
        {
            return false;
        }
        self.expansion.borrow_mut().insert(id, expanded);
        w.refresh();
        true
    }
    pub fn expand(&self, id: usize, w: &mut Window) -> bool {
        self.set_expanded(id, true, w)
    }
    pub fn collapse(&self, id: usize, w: &mut Window) -> bool {
        self.set_expanded(id, false, w)
    }
    /// Called by the host's gamepad input adapter for a shoulder button.
    pub fn shoulder_navigation(&self, forward: bool, w: &mut Window) {
        self.shoulder.set(Some(forward));
        w.refresh();
    }
    pub(super) fn bind(
        &self,
        key: u64,
        view: &NavigationView,
        snap: &NavFrameSnapshot,
        children: &HashMap<usize, Vec<NavItem>>,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.mode.set(Some(snap.display_mode));
        let fly = snap.display_mode == NavDisplayMode::Top || !snap.pane_open;
        let mut containers = vec![];
        let mut owner = None;
        for item in view
            .items
            .iter()
            .chain(view.show_settings.then_some(&view.settings))
        {
            let parent = if item.kind == NavKind::Child {
                owner
            } else {
                None
            };
            if item.kind != NavKind::Child {
                owner = item.has_children.then_some(item.id);
            }
            let kids = children.get(&item.id);
            let expanded = if fly {
                snap.flyout_owner == NavFlyoutOwner::Group(item.id)
            } else {
                snap.expand_values.get(&item.id).is_some_and(|v| v.0)
            };
            containers.push(NavigationContainer {
                item: item.clone(),
                parent_id: parent,
                is_selected: item.id == view.selected,
                is_expanded: expanded,
                is_child_selected: kids
                    .is_some_and(|items| items.iter().any(|c| c.id == view.selected)),
                has_unrealized_children: item.has_children && kids.is_none_or(Vec::is_empty),
            });
        }
        self.containers.replace(containers);
        for (id, requested) in self.expansion.take() {
            if let Some(c) = self.container_from_menu_item(id)
                && c.item.has_children
                && c.is_expanded != requested
            {
                let toggle = view.on_toggle_group.clone();
                w.defer(cx, move |w, cx| {
                    toggle_navigation_group(key, id, c.is_expanded, fly, &toggle, w, cx)
                });
            }
        }
        if let Some(forward) = self.shoulder.take()
            && snap.display_mode == NavDisplayMode::Top
            && match view.shoulder {
                ShoulderNavigation::Always => true,
                ShoulderNavigation::WhenSelectionFollowsFocus => snap.following,
                ShoulderNavigation::Never => false,
            }
            && let Some(cb) = snap.move_selection.clone()
        {
            let ids = view
                .items
                .iter()
                .filter(|it| it.visible && it.kind == NavKind::Item && !it.has_children)
                .map(|it| it.id)
                .collect::<Vec<_>>();
            if let Some(i) = ids.iter().position(|&k| k == view.selected)
                && let Some(&id) = if forward {
                    ids.get(i + 1)
                } else {
                    i.checked_sub(1).and_then(|n| ids.get(n))
                }
            {
                w.defer(cx, move |w, cx| cb(id, w, cx));
            }
        }
    }
}
