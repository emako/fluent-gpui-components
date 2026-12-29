//! Lazy conditional content. Only the first matching case is constructed.
use gpui::{AnyElement, App, IntoElement, RenderOnce, Window, div};

type Fallback<T> = Box<dyn FnOnce(&T) -> AnyElement>;

#[derive(IntoElement)]
pub struct SwitchPresenter<T: 'static> {
    value: T,
    selected: Option<AnyElement>,
    fallback: Option<Fallback<T>>,
    cases: usize,
    matched: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchCase {
    Match(usize),
    Default,
}
pub fn switch_presenter<T: 'static>(value: T) -> SwitchPresenter<T> {
    SwitchPresenter {
        value,
        selected: None,
        fallback: None,
        cases: 0,
        matched: None,
    }
}
impl<T: 'static> SwitchPresenter<T> {
    pub fn new(value: T) -> Self {
        switch_presenter(value)
    }
    /// Report the winning case in declaration order, without constructing the fallback.
    pub fn current_case(&self) -> Option<SwitchCase> {
        self.matched
            .map(SwitchCase::Match)
            .or_else(|| self.fallback.as_ref().map(|_| SwitchCase::Default))
    }
    pub fn value(&self) -> &T {
        &self.value
    }
    pub fn case<E: IntoElement>(self, value: T, content: impl FnOnce() -> E) -> Self
    where
        T: PartialEq,
    {
        self.case_when(|current| *current == value, |_| content())
    }
    pub fn case_when<E: IntoElement>(
        mut self,
        test: impl FnOnce(&T) -> bool,
        content: impl FnOnce(&T) -> E,
    ) -> Self {
        if self.selected.is_none() && test(&self.value) {
            self.matched = Some(self.cases);
            self.selected = Some(content(&self.value).into_any_element());
        }
        self.cases += 1;
        self
    }
    pub fn default_case<E: IntoElement>(self, content: impl FnOnce() -> E + 'static) -> Self {
        self.default_with(move |_| content())
    }
    pub fn default_with<E: IntoElement>(mut self, content: impl FnOnce(&T) -> E + 'static) -> Self {
        self.fallback = Some(Box::new(move |value| content(value).into_any_element()));
        self
    }
}
impl<T: 'static> RenderOnce for SwitchPresenter<T> {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.selected
            .or_else(|| self.fallback.map(|f| f(&self.value)))
            .unwrap_or_else(|| div().into_any_element())
    }
}
