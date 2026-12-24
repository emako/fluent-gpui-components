use super::*;
use gpui::{Pixels, Point, anchored, deferred};
use std::cell::{Cell, RefCell};

/// A programmatically positioned context menu. Coordinates are relative to
/// the window, so a pointer location or a selection rectangle can be used.
#[derive(Clone, Default)]
pub struct MenuFlyoutHandle {
    position: Rc<Cell<Option<Point<Pixels>>>>,
    previous: Rc<RefCell<Option<gpui::FocusHandle>>>,
}
impl MenuFlyoutHandle {
    pub fn is_open(&self) -> bool {
        self.position.get().is_some()
    }
    pub fn show_at(&self, position: Point<Pixels>, w: &mut Window, cx: &mut App) {
        if !self.is_open() {
            self.previous.replace(w.focused(cx));
        }
        self.position.set(Some(position));
        w.refresh();
    }
    pub fn hide(&self, w: &mut Window, cx: &mut App) {
        if self.position.take().is_some() {
            if let Some(focus) = self.previous.take() {
                w.focus(&focus, cx);
            }
            w.refresh();
        }
    }
}

#[derive(IntoElement)]
pub struct AnchoredMenuFlyout {
    menu: MenuFlyout,
    handle: MenuFlyoutHandle,
}
impl MenuFlyout {
    pub fn anchored(self, handle: MenuFlyoutHandle) -> AnchoredMenuFlyout {
        AnchoredMenuFlyout { menu: self, handle }
    }
}
impl RenderOnce for AnchoredMenuFlyout {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Some(position) = self.handle.position.get() else {
            return div().into_any_element();
        };
        let selection = self.menu.on_select.take();
        let dismiss = self.menu.dismiss.take();
        let close = self.handle.clone();
        let escape = self.handle.clone();
        let menu = self
            .menu
            .on_select(move |index, w, cx| {
                close.hide(w, cx);
                if let Some(f) = &selection {
                    f(index, w, cx);
                }
            })
            .on_dismiss(move |w, cx| {
                escape.hide(w, cx);
                if let Some(f) = &dismiss {
                    f(w, cx);
                }
            });
        let surface = div()
            .occlude()
            .on_mouse_down_out(move |_, w, _| {
                self.handle.position.set(None);
                self.handle.previous.take();
                w.refresh();
            })
            .child(menu);
        deferred(
            anchored()
                .position(position)
                .snap_to_window()
                .child(surface),
        )
        .with_priority(42)
        .into_any_element()
    }
}
