//! Typed navigation and page parameters with cancellable history changes.
mod page;
use crate::{FluentAnimator, NavTransitionKind, anim_key};
use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px,
};
pub use page::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationState<T, P = ()> {
    pub current: PageStackEntry<T, P>,
    pub back: Vec<PageStackEntry<T, P>>,
    pub forward: Vec<PageStackEntry<T, P>>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameNavigationOptions {
    /// Override recording in the history for just this navigation.
    pub history: Option<bool>,
    pub transition: Option<NavTransitionKind>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationMode {
    New,
    Back,
    Forward,
    Refresh,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageStackEntry<T, P = ()> {
    pub page: T,
    pub parameter: P,
}
pub struct Navigating<'a, T, P> {
    pub source: &'a PageStackEntry<T, P>,
    pub target: &'a PageStackEntry<T, P>,
    pub mode: NavigationMode,
}
type Filter<T, P> = Box<dyn Fn(&Navigating<'_, T, P>) -> bool>;
type Observer<T, P> = Box<dyn Fn(&PageStackEntry<T, P>, NavigationMode)>;
type RouteEvent<T, P> = Box<dyn Fn(&Navigating<'_, T, P>)>;
type Failure<T, P> = Box<dyn Fn(&PageStackEntry<T, P>, &str)>;
/// Keep the frame on the host view, and call view() when rendering.
pub struct Frame<T, P = ()> {
    current: PageStackEntry<T, P>,
    back: Vec<PageStackEntry<T, P>>,
    forward: Vec<PageStackEntry<T, P>>,
    history: bool,
    capacity: usize,
    revision: u64,
    mode: NavigationMode,
    filter: Option<Filter<T, P>>,
    observer: Option<Observer<T, P>>,
    leaving: Option<Filter<T, P>>,
    left: Option<RouteEvent<T, P>>,
    stopped: Option<RouteEvent<T, P>>,
    failed: Option<Failure<T, P>>,
    pages: page::PageCache<T>,
    transition: NavTransitionKind,
}
impl<T, P> Frame<T, P> {
    pub fn new(page: T, parameter: P) -> Self {
        Self {
            current: PageStackEntry { page, parameter },
            back: vec![],
            forward: vec![],
            history: true,
            capacity: usize::MAX,
            revision: 1,
            mode: NavigationMode::New,
            filter: None,
            observer: None,
            leaving: None,
            left: None,
            stopped: None,
            failed: None,
            pages: page::PageCache::new(),
            transition: NavTransitionKind::Entrance,
        }
    }
    pub fn current(&self) -> &PageStackEntry<T, P> {
        &self.current
    }
    pub fn current_source_page_type(&self) -> &T {
        &self.current.page
    }
    pub fn back_stack_depth(&self) -> usize {
        self.back.len()
    }
    pub fn is_navigation_stack_enabled(&self) -> bool {
        self.history
    }
    /// Typed snapshot for application persistence. Only routes and parameters are saved.
    pub fn navigation_state(&self) -> NavigationState<T, P>
    where
        T: Clone,
        P: Clone,
    {
        NavigationState {
            current: self.current.clone(),
            back: self.back.clone(),
            forward: self.forward.clone(),
        }
    }
    /// Restore all stacks together, subject to the current leave policy and history limit.
    pub fn set_navigation_state(&mut self, state: NavigationState<T, P>) -> bool {
        if !self.allowed(&state.current, NavigationMode::Refresh) {
            return false;
        }
        self.back = state.back;
        self.forward = state.forward;
        self.set_history_capacity(self.capacity);
        self.commit(
            state.current,
            NavigationMode::Refresh,
            FrameNavigationOptions {
                history: Some(false),
                transition: None,
            },
        );
        true
    }
    pub fn back_stack(&self) -> &[PageStackEntry<T, P>] {
        &self.back
    }
    pub fn forward_stack(&self) -> &[PageStackEntry<T, P>] {
        &self.forward
    }
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    pub fn clear_history(&mut self) {
        self.back.clear();
        self.forward.clear();
    }
    pub fn set_history_enabled(&mut self, enabled: bool) {
        self.history = enabled
    }
    pub fn set_history_capacity(&mut self, count: usize) {
        self.capacity = count;
        for stack in [&mut self.back, &mut self.forward] {
            stack.drain(..stack.len().saturating_sub(count));
        }
    }
    pub fn before_navigate(&mut self, f: impl Fn(&Navigating<'_, T, P>) -> bool + 'static) {
        self.filter = Some(Box::new(f));
    }
    pub fn on_navigated(&mut self, f: impl Fn(&PageStackEntry<T, P>, NavigationMode) + 'static) {
        self.observer = Some(Box::new(f));
    }
    /// The leave guard is scoped to the active page and removed on a successful change.
    pub fn on_navigating_from(&mut self, f: impl Fn(&Navigating<'_, T, P>) -> bool + 'static) {
        self.leaving = Some(Box::new(f));
    }
    pub fn on_navigated_from(&mut self, f: impl Fn(&Navigating<'_, T, P>) + 'static) {
        self.left = Some(Box::new(f));
    }
    pub fn on_navigation_stopped(&mut self, f: impl Fn(&Navigating<'_, T, P>) + 'static) {
        self.stopped = Some(Box::new(f));
    }
    pub fn on_navigation_failed(&mut self, f: impl Fn(&PageStackEntry<T, P>, &str) + 'static) {
        self.failed = Some(Box::new(f));
    }
    fn allowed(&self, target: &PageStackEntry<T, P>, mode: NavigationMode) -> bool {
        let event = Navigating {
            source: &self.current,
            target,
            mode,
        };
        let allowed = self.filter.as_ref().is_none_or(|f| f(&event))
            && self.leaving.as_ref().is_none_or(|f| f(&event));
        if !allowed && let Some(stopped) = &self.stopped {
            stopped(&event)
        }
        allowed
    }
    fn commit(
        &mut self,
        entry: PageStackEntry<T, P>,
        mode: NavigationMode,
        options: FrameNavigationOptions,
    ) {
        let old = std::mem::replace(&mut self.current, entry);
        self.pages.leave();
        self.transition = options.transition.unwrap_or(NavTransitionKind::Entrance);
        self.mode = mode;
        self.revision = self.revision.wrapping_add(1);
        self.leaving = None;
        if let Some(f) = &self.observer {
            f(&self.current, mode);
        }
        if let Some(left) = self.left.take() {
            left(&Navigating {
                source: &old,
                target: &self.current,
                mode,
            });
        }
        if options.history.unwrap_or(self.history) && self.capacity > 0 {
            if mode == NavigationMode::New {
                self.forward.clear();
            }
            let dest = if mode == NavigationMode::Back {
                &mut self.forward
            } else {
                &mut self.back
            };
            if dest.len() >= self.capacity {
                dest.remove(0);
            }
            dest.push(old);
        }
    }
    pub fn navigate(&mut self, page: T, parameter: P) -> bool {
        self.navigate_with_options(page, parameter, FrameNavigationOptions::default())
    }
    pub fn navigate_with_options(
        &mut self,
        page: T,
        parameter: P,
        options: FrameNavigationOptions,
    ) -> bool {
        let dest = PageStackEntry { page, parameter };
        if !self.allowed(&dest, NavigationMode::New) {
            return false;
        }
        self.commit(dest, NavigationMode::New, options);
        true
    }
    /// Resolve a fallible destination before changing the current page or the journal.
    /// Cancellation returns Ok(false). A loader error is returned intact to the caller.
    pub fn try_navigate<E: std::fmt::Display>(
        &mut self,
        page: T,
        parameter: P,
        load: impl FnOnce(&PageStackEntry<T, P>) -> Result<(), E>,
    ) -> Result<bool, E> {
        let dest = PageStackEntry { page, parameter };
        if !self.allowed(&dest, NavigationMode::New) {
            return Ok(false);
        }
        if let Err(err) = load(&dest) {
            if let Some(cb) = &self.failed {
                cb(&dest, &err.to_string())
            }
            return Err(err);
        }
        self.commit(dest, NavigationMode::New, FrameNavigationOptions::default());
        Ok(true)
    }
    pub fn go_back(&mut self) -> bool {
        if !self
            .back
            .last()
            .is_some_and(|e| self.allowed(e, NavigationMode::Back))
        {
            return false;
        }
        let target = self.back.pop().unwrap();
        self.commit(
            target,
            NavigationMode::Back,
            FrameNavigationOptions::default(),
        );
        true
    }
    pub fn go_forward(&mut self) -> bool {
        if !self
            .forward
            .last()
            .is_some_and(|e| self.allowed(e, NavigationMode::Forward))
        {
            return false;
        }
        let target = self.forward.pop().unwrap();
        self.commit(
            target,
            NavigationMode::Forward,
            FrameNavigationOptions::default(),
        );
        true
    }
    pub fn refresh(&mut self) -> bool {
        if !self.allowed(&self.current, NavigationMode::Refresh) {
            return false;
        }
        self.mode = NavigationMode::Refresh;
        self.revision = self.revision.wrapping_add(1);
        if let Some(f) = &self.observer {
            f(&self.current, self.mode);
        }
        true
    }
    pub fn view<E: IntoElement>(
        &self,
        id: impl Into<ElementId>,
        render: impl FnOnce(&T, &P) -> E,
    ) -> FrameView {
        FrameView {
            id: id.into(),
            revision: self.revision,
            back: self.mode == NavigationMode::Back,
            transition: self.transition,
            content: render(&self.current.page, &self.current.parameter).into_any_element(),
        }
    }
}
#[derive(IntoElement)]
pub struct FrameView {
    id: ElementId,
    revision: u64,
    back: bool,
    transition: NavTransitionKind,
    content: AnyElement,
}
impl FrameView {
    pub fn transition(mut self, value: NavTransitionKind) -> Self {
        self.transition = value;
        self
    }
}
impl RenderOnce for FrameView {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let pose = FluentAnimator::step_frame(
            anim_key(&self.id),
            self.revision,
            self.transition,
            self.back,
            w,
            cx,
        )
        .incoming;
        div().size_full().overflow_hidden().child(
            div()
                .relative()
                .size_full()
                .top(px(pose.ty))
                .left(px(pose.tx))
                .opacity(pose.opacity)
                .child(self.content),
        )
    }
}
