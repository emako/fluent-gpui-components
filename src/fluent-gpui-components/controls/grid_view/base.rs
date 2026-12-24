use super::*;
use crate::{
    ContainerContentChanging, CurrentItem, IncrementalLoading, IncrementalLoadingTrigger,
    ListItemState, ListViewReorderMode, LoadMoreRequest, SwipeItems,
};
use gpui::StyleRefinement;
use std::time::Duration;
/// The selection and virtual-container contract is identical for list rows and grid cells.
pub type GridViewHandle = crate::ListViewHandle;
impl GridView {
    pub fn accessible_name(mut self, name: impl Into<gpui::SharedString>) -> Self {
        self.presenter.name = Some(name.into());
        self
    }
    pub fn item_accessible_name(
        mut self,
        label: impl Fn(usize) -> gpui::SharedString + 'static,
    ) -> Self {
        self.presenter.item_name = Some(Rc::new(label));
        self
    }

    pub fn multi_select_check_box_enabled(mut self, enabled: bool) -> Self {
        self.check_boxes = enabled;
        self
    }
    pub fn item_container_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.presenter.transitions[0] = Some(transition);
        self
    }
    pub fn header_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.presenter.transitions[1] = Some(transition);
        self
    }
    pub fn footer_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.presenter.transitions[2] = Some(transition);
        self
    }
    pub fn handle(mut self, handle: GridViewHandle) -> Self {
        self.presenter.handle = Some(handle);
        self
    }
    /// Share an item key with other selectors bound to the same source.
    pub fn synchronize_current_item(mut self, current: CurrentItem) -> Self {
        self.presenter.cursor = Some(current);
        self
    }
    pub fn on_container_content_changing(
        mut self,
        f: impl Fn(ContainerContentChanging, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.presenter.change = Some(Rc::new(f));
        self
    }
    pub fn item_container_style(self, style: StyleRefinement) -> Self {
        self.item_container_style_selector(move |_, _| style.clone())
    }
    pub fn item_container_style_selector(
        mut self,
        f: impl Fn(usize, ListItemState) -> StyleRefinement + 'static,
    ) -> Self {
        self.presenter.style = Some(Rc::new(f));
        self
    }
    pub fn choosing_item_container<E: IntoElement>(
        mut self,
        f: impl Fn(usize, ListItemState, AnyElement) -> E + 'static,
    ) -> Self {
        self.presenter.choose = Some(Rc::new(move |i, s, c| f(i, s, c).into_any_element()));
        self
    }
    pub fn choosing_group_header_container<E: IntoElement>(
        mut self,
        f: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.render_header = Some(Rc::new(move |i| f(i).into_any_element()));
        self
    }
    pub fn set_desired_container_update_duration(mut self, budget: Duration) -> Self {
        self.presenter.budget = Some(budget);
        self
    }
    pub fn scrolling_placeholder<E: IntoElement>(
        mut self,
        f: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.presenter.placeholder = Some(Rc::new(move |i| f(i).into_any_element()));
        self
    }
    pub fn swipe_enabled(mut self, enabled: bool) -> Self {
        self.presenter.swipe_enabled = Some(enabled);
        self
    }
    pub fn swipe_actions(mut self, f: impl Fn(usize) -> SwipeItems + 'static) -> Self {
        self.presenter.swipe = Some(Rc::new(f));
        self
    }
    pub fn reorder_mode(mut self, mode: ListViewReorderMode) -> Self {
        self.drag.reorder = mode == ListViewReorderMode::Enabled;
        self
    }
    pub fn data_fetch_size(mut self, count: usize) -> Self {
        self.presenter.fetch = Some(count.max(1));
        self
    }
    pub fn incremental_loading_trigger(mut self, trigger: IncrementalLoadingTrigger) -> Self {
        self.presenter.trigger = trigger;
        self
    }
    /// Fires once per item count when the remaining number of rows is below the threshold.
    /// Omit this builder for a frame to rearm a failed or exhausted request.
    pub fn on_load_more(
        mut self,
        threshold: usize,
        f: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.page_source = None;
        self.incremental = Some((threshold, Rc::new(f)));
        self
    }
    /// Request a new page near the end of the viewport. A failed page is
    /// retried explicitly through the handle, and stale responses are rejected.
    pub fn incremental_loading(
        mut self,
        handle: IncrementalLoading,
        threshold: usize,
        f: impl Fn(LoadMoreRequest, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.page_source = Some(PageSource {
            handle,
            threshold,
            callback: Rc::new(f),
        });
        self.incremental = None;
        self
    }
}
