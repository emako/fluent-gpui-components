//! Versioned page requests shared by virtualized controls. Complete the
//! request on the UI thread before applying its rows to the bound source.
use gpui::{App, Window};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingState {
    #[default]
    Ready,
    Loading,
    Failed,
    Exhausted,
}

#[derive(Default)]
struct State {
    version: Cell<u64>,
    phase: Cell<LoadingState>,
    last_count: Cell<Option<usize>>,
}

/// Keep this handle beside the data source. Reset it whenever the query
/// changes, including when two queries have the same number of results.
#[derive(Clone, Default)]
pub struct IncrementalLoading(Rc<State>);
impl IncrementalLoading {
    pub fn state(&self) -> LoadingState {
        self.0.phase.get()
    }
    pub fn has_more_items(&self) -> bool {
        self.state() != LoadingState::Exhausted
    }
    pub fn reset(&self, w: &mut Window) {
        self.0.version.set(self.0.version.get().wrapping_add(1));
        self.0.last_count.set(None);
        self.0.phase.set(LoadingState::Ready);
        w.refresh()
    }
    pub fn retry(&self, w: &mut Window) -> bool {
        if self.state() != LoadingState::Failed {
            return false;
        }
        self.reset(w);
        true
    }
    pub fn load_more_items(&self, count: usize) -> Option<LoadMoreRequest> {
        if self.state() != LoadingState::Ready || self.0.last_count.get() == Some(count) {
            return None;
        }
        let version = self.0.version.get().wrapping_add(1);
        self.0.version.set(version);
        self.0.last_count.set(Some(count));
        self.0.phase.set(LoadingState::Loading);
        Some(LoadMoreRequest {
            start_index: count,
            requested_count: 1,
            version,
            owner: Rc::downgrade(&self.0),
        })
    }
}

#[must_use = "Complete or fail a page request when the data source responds"]
pub struct LoadMoreRequest {
    pub start_index: usize,
    pub requested_count: usize,
    version: u64,
    owner: Weak<State>,
}
impl LoadMoreRequest {
    fn owner(&self) -> Option<Rc<State>> {
        self.owner
            .upgrade()
            .filter(|s| s.version.get() == self.version && s.phase.get() == LoadingState::Loading)
    }
    pub fn check_current(&self) -> bool {
        self.owner().is_some()
    }
    /// Returns false for stale or superseded results. Append items only on true.
    pub fn complete(self, has_more: bool, w: &mut Window) -> bool {
        let Some(s) = self.owner() else { return false };
        s.phase.set(if has_more {
            LoadingState::Ready
        } else {
            LoadingState::Exhausted
        });
        w.refresh();
        true
    }
    pub fn fail(self, w: &mut Window) -> bool {
        let Some(s) = self.owner() else { return false };
        s.phase.set(LoadingState::Failed);
        w.refresh();
        true
    }
}
impl Drop for LoadMoreRequest {
    fn drop(&mut self) {
        if let Some(s) = self.owner() {
            s.phase.set(LoadingState::Failed)
        }
    }
}

type PageCallback = Rc<dyn Fn(LoadMoreRequest, &mut Window, &mut App)>;
pub(in crate::controls) struct PageSource {
    pub handle: IncrementalLoading,
    pub threshold: usize,
    pub callback: PageCallback,
}
impl PageSource {
    pub fn request(self, count: usize, fetch: usize, window: &mut Window, cx: &mut App) {
        if let Some(mut page) = self.handle.load_more_items(count) {
            page.requested_count = fetch.max(1);
            window.defer(cx, move |w, cx| {
                if page.check_current() {
                    (self.callback)(page, w, cx);
                }
            });
        }
    }
}
