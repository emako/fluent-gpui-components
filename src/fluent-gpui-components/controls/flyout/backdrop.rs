//! Surface-local system backdrop requests for an in-window GPUI flyout.
//! A host can supply its own material without changing other windows or
//! installing a different DWM backdrop on the whole owner.
use crate::{ActiveFluentTheme, Backdrop};
use gpui::{AnyElement, App, ElementId, Hsla, Pixels, Size, Window};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackdropState {
    /// DWM accepted a request for an independent popup window's material.
    System,
    /// A host-supplied layer covers the flyout surface.
    Custom,
    /// The window already uses the requested material. The flyout uses a
    /// translucent tint over the existing scene, without an extra blur pass.
    WindowTint,
    Fallback,
    HighContrast,
}
/// Render-time configuration. Sizes are logical pixels.
pub struct BackdropTarget {
    pub id: ElementId,
    pub size: Size<Pixels>,
    pub material: Backdrop,
    pub dark: bool,
    pub active: bool,
    pub fallback: Hsla,
}
/// Keep the controller in the owning view and clone its Rc into each builder.
/// Resources live across frames, and are released after the closing animation,
/// on replacement, and when an open flyout is unmounted.
pub trait SystemBackdropController {
    fn connect(&self, _id: &ElementId, _material: Backdrop) {}
    fn render(
        &self,
        target: &BackdropTarget,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement>;
    fn disconnect(&self, _id: &ElementId, _material: Backdrop) {}
}

#[derive(Clone)]
pub struct SystemBackdrop {
    material: Backdrop,
    fallback: Option<Hsla>,
    controller: Option<Rc<dyn SystemBackdropController>>,
}
impl From<Backdrop> for SystemBackdrop {
    fn from(kind: Backdrop) -> Self {
        Self::new(kind)
    }
}
impl SystemBackdrop {
    pub fn new(material: Backdrop) -> Self {
        Self {
            material,
            fallback: None,
            controller: None,
        }
    }
    pub fn fallback_color(mut self, color: Hsla) -> Self {
        self.fallback = Some(color);
        self
    }
    pub fn controller(mut self, controller: Rc<dyn SystemBackdropController>) -> Self {
        self.controller = Some(controller);
        self
    }
}

pub(super) struct Connection {
    id: ElementId,
    material: Backdrop,
    controller: Option<Rc<dyn SystemBackdropController>>,
    state: Rc<Cell<Option<BackdropState>>>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.state.set(None);
        if let Some(ctl) = &self.controller {
            ctl.disconnect(&self.id, self.material);
        }
    }
}
impl Connection {
    pub fn layer(
        slot: &mut Option<Self>,
        state: Rc<Cell<Option<BackdropState>>>,
        id: ElementId,
        settings: Option<SystemBackdrop>,
        size: Size<Pixels>,
        w: &mut Window,
        cx: &mut App,
    ) -> (Hsla, Option<AnyElement>) {
        let theme = cx.fluent_theme();
        let solid = theme.colors.flyout_background;
        let Some(settings) = settings else {
            *slot = None;
            return (solid, None);
        };
        let material = settings.material;
        let controller = settings.controller;
        let changed = slot.as_ref().is_none_or(|old| {
            old.material != material
                || old.id != id
                || !Rc::ptr_eq(&old.state, &state)
                || match (&old.controller, &controller) {
                    (Some(a), Some(b)) => !Rc::ptr_eq(a, b),
                    (None, None) => false,
                    _ => true,
                }
        });
        if changed {
            *slot = None;
            if let Some(ctl) = &controller {
                ctl.connect(&id, material);
            }
            *slot = Some(Self {
                id: id.clone(),
                material,
                controller: controller.clone(),
                state: state.clone(),
            });
        }
        #[cfg(target_os = "windows")]
        if crate::theme::win32_dwm::is_high_contrast() {
            state.set(Some(BackdropState::HighContrast));
            return (solid, None);
        }
        let fallback = settings.fallback.unwrap_or(solid);
        let active = w.is_window_active();
        if let Some(ctl) = controller {
            let target = BackdropTarget {
                id,
                material,
                size,
                dark: theme.is_dark(),
                active,
                fallback,
            };
            if let Some(layer) = ctl.render(&target, w, cx) {
                state.set(Some(BackdropState::Custom));
                return (gpui::transparent_black(), Some(layer));
            }
        } else if active
            && material != Backdrop::None
            && theme.surface_transparent
            && theme.backdrop == material
        {
            state.set(Some(BackdropState::WindowTint));
            return (
                solid.opacity(if material == Backdrop::Acrylic {
                    0.91
                } else {
                    0.96
                }),
                None,
            );
        }
        state.set(Some(BackdropState::Fallback));
        (fallback, None)
    }
}
