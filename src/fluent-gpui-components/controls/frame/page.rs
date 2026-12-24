//! Frame-owned GPUI entities and the top/content/bottom page layout.
use super::{Frame, NavigationMode, PageStackEntry};
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render,
    RenderOnce, Styled, Window, div,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationCacheMode {
    /// Kept through redraws, released when leaving the page.
    #[default]
    Disabled,
    /// Participates in the frame's least-recently-used cache.
    Enabled,
    /// Retained separately from the transient cache until explicitly cleared.
    Required,
}

struct CachedPage<T> {
    route: T,
    view: AnyView,
    mode: NavigationCacheMode,
    revision: u64,
}
pub(super) struct PageCache<T> {
    size: usize,
    active: Option<CachedPage<T>>,
    stored: Vec<CachedPage<T>>,
}

impl<T> PageCache<T> {
    pub(super) fn new() -> Self {
        Self {
            size: 10,
            active: None,
            stored: Vec::new(),
        }
    }
    pub(super) fn leave(&mut self) {
        if let Some(old) = self.active.take()
            && old.mode != NavigationCacheMode::Disabled
        {
            self.stored.push(old);
            self.trim();
        }
    }
    fn trim(&mut self) {
        let used = usize::from(
            self.active
                .as_ref()
                .is_some_and(|p| p.mode == NavigationCacheMode::Enabled),
        );
        // Oldest first. A required page is never charged to the budget.
        let transient = self
            .stored
            .iter()
            .filter(|p| p.mode == NavigationCacheMode::Enabled)
            .count();
        let mut evict = (transient + used).saturating_sub(self.size);
        if evict > 0 {
            self.stored.retain(|p| {
                if evict == 0 || p.mode == NavigationCacheMode::Required {
                    return true;
                }
                evict -= 1;
                false
            });
        }
    }
}

impl<T, P> Frame<T, P> {
    /// Page entity resolved during this visit, if any.
    pub fn current_view(&self) -> Option<&AnyView> {
        self.pages.active.as_ref().map(|e| &e.view)
    }
    pub fn cache_size(&self) -> usize {
        self.pages.size
    }
    pub fn set_cache_size(&mut self, count: usize) {
        self.pages.size = count;
        self.pages.trim();
    }
    /// Discard inactive pages, including permanently cached ones.
    pub fn clear_page_cache(&mut self) {
        self.pages.stored.clear();
    }
}

impl<T: Clone + Eq, P> Frame<T, P> {
    /// Resolve the active GPUI view. Navigation parameters deliberately do not
    /// contribute to cache identity. The arrival callback runs exactly once per
    /// visit (including Refresh), even when the view comes from the cache.
    pub fn resolve_page<V: Render>(
        &mut self,
        mode: NavigationCacheMode,
        create: impl FnOnce(&PageStackEntry<T, P>, &mut Context<V>) -> V,
        on_navigated_to: impl FnOnce(&mut V, &PageStackEntry<T, P>, NavigationMode, &mut Context<V>),
        cx: &mut App,
    ) -> Entity<V> {
        let cache = &mut self.pages;
        let route = &self.current.page;
        if let Some(old) = &cache.active
            && old.revision == self.revision
            && old.mode == mode
            && let Ok(view) = old.view.clone().downcast::<V>()
        {
            return view;
        }
        let mut previous = None;
        if let Some(old) = cache.active.take() {
            previous = old
                .view
                .downcast::<V>()
                .ok()
                .map(|v| (v, old.revision == self.revision));
        } else if let Some(i) = cache.stored.iter().position(|p| &p.route == route) {
            let old = cache.stored.remove(i);
            if mode != NavigationCacheMode::Disabled {
                previous = old.view.downcast::<V>().ok().map(|v| (v, false));
            }
        }
        let (view, bound) =
            previous.unwrap_or_else(|| (cx.new(|cx| create(&self.current, cx)), false));
        if !bound {
            view.update(cx, |v, cx| {
                on_navigated_to(v, &self.current, self.mode, cx);
                cx.notify();
            })
        }
        cache.active = Some(CachedPage {
            route: route.clone(),
            view: view.clone().into(),
            mode,
            revision: self.revision,
        });
        cache.trim();
        view
    }
}

#[derive(IntoElement)]
pub struct Page {
    content: AnyElement,
    top: Option<AnyElement>,
    bottom: Option<AnyElement>,
}
pub fn page(content: impl IntoElement) -> Page {
    Page::new(content)
}
impl Page {
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
            top: None,
            bottom: None,
        }
    }
    pub fn top_app_bar(mut self, bar: impl IntoElement) -> Self {
        self.top = Some(bar.into_any_element());
        self
    }
    pub fn bottom_app_bar(mut self, bar: impl IntoElement) -> Self {
        self.bottom = Some(bar.into_any_element());
        self
    }
}
impl RenderOnce for Page {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let wrap = |bar: AnyElement| div().flex_shrink_0().w_full().child(bar);
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.top.map(wrap))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.content),
            )
            .children(self.bottom.map(wrap))
    }
}
