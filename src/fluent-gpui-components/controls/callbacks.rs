//! Shared callback signatures used by single-frame control builders.
use gpui::{AnyElement, App, SharedString, Window};
use std::rc::Rc;

pub(crate) type UiAction = Rc<dyn Fn(&mut Window, &mut App)>;
pub(crate) type UiEvent<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
pub(crate) type UiPair<A, B> = Rc<dyn Fn(A, B, &mut Window, &mut App)>;
pub(crate) type UiGuard<T> = Rc<dyn Fn(T, &mut Window, &mut App) -> bool>;
pub(crate) type RefGuard<T> = Rc<dyn Fn(&T, &mut Window, &mut App) -> bool>;
pub(crate) type ItemTemplate<T = SharedString> = Rc<dyn Fn(usize, &T) -> AnyElement>;

/// Preserve the short index callback and the richer item callback regardless
/// of the order in which a builder receives them.
pub(crate) fn combine_indices(
    first: Option<UiEvent<usize>>,
    second: Option<UiEvent<usize>>,
) -> Option<UiEvent<usize>> {
    match (first, second) {
        (Some(a), Some(b)) => Some(Rc::new(move |i, w, cx| {
            a(i, w, cx);
            b(i, w, cx)
        })),
        (one, None) | (None, one) => one,
    }
}
