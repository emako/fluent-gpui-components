//! Lazy conditional content. Only the first matching case is constructed.
use gpui::{AnyElement, App, IntoElement, RenderOnce, Window, div};

#[derive(IntoElement)]
pub struct SwitchPresenter<T: 'static> {
    value: T,
    selected: Option<AnyElement>,
    fallback: Option<Box<dyn FnOnce() -> AnyElement>>,
}
pub fn switch_presenter<T: 'static>(value: T) -> SwitchPresenter<T> {
    SwitchPresenter {
        value,
        selected: None,
        fallback: None,
    }
}
impl<T: 'static> SwitchPresenter<T> {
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
            self.selected = Some(content(&self.value).into_any_element());
        }
        self
    }
    pub fn default_case<E: IntoElement>(mut self, content: impl FnOnce() -> E + 'static) -> Self {
        self.fallback = Some(Box::new(move || content().into_any_element()));
        self
    }
}
impl<T: 'static> RenderOnce for SwitchPresenter<T> {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.selected
            .or_else(|| self.fallback.map(|f| f()))
            .unwrap_or_else(|| div().into_any_element())
    }
}
