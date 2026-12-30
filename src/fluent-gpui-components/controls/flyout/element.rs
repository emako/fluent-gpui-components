//! Per-element GPUI host for SystemBackdrop. Reuse the material controller
//! lifecycle and high-contrast fallback without changing the owning window.
use super::*;
use gpui::{StyleRefinement, Styled, canvas};
#[derive(Default, Clone)]
pub struct SystemBackdropElementHandle(Rc<Cell<Option<BackdropState>>>);
impl SystemBackdropElementHandle {
    pub fn state(&self) -> Option<BackdropState> {
        self.0.get()
    }
}
#[derive(Default)]
struct Host {
    size: Cell<gpui::Size<Pixels>>,
    handle: SystemBackdropElementHandle,
    connection: RefCell<Option<backdrop::Connection>>,
}
#[derive(IntoElement)]
pub struct SystemBackdropElement {
    id: ElementId,
    root: gpui::Div,
    material: Option<SystemBackdrop>,
    handle: Option<SystemBackdropElementHandle>,
}
pub fn system_backdrop_element(id: impl Into<ElementId>) -> SystemBackdropElement {
    SystemBackdropElement {
        id: id.into(),
        root: div().relative().overflow_hidden(),
        material: None,
        handle: None,
    }
}
impl SystemBackdropElement {
    pub fn system_backdrop(mut self, material: impl Into<SystemBackdrop>) -> Self {
        self.material = Some(material.into());
        self
    }
    pub fn handle(mut self, handle: SystemBackdropElementHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn corner_radius(self, radius: f32) -> Self {
        self.rounded(px(radius.max(0.)))
    }
}
impl Styled for SystemBackdropElement {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for SystemBackdropElement {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let host = w.use_keyed_state(("material", anim_key(&self.id)), cx, |_, _| Host::default());
        let s = host.read(cx);
        let size = s.size.get();
        let state = self.handle.unwrap_or_else(|| s.handle.clone()).0;
        let mut connection = s.connection.take();
        let empty = self.material.is_none();
        let (fill, layer) = backdrop::Connection::layer(
            &mut connection,
            state,
            self.id,
            self.material,
            size,
            w,
            cx,
        );
        host.read(cx).connection.replace(connection);
        self.root
            .bg(if empty {
                gpui::transparent_black()
            } else {
                fill
            })
            .children(layer)
            .child(
                canvas(
                    move |b, w, cx| {
                        if host.read(cx).size.replace(b.size) != b.size {
                            w.defer(cx, |w, _| w.refresh())
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }
}
