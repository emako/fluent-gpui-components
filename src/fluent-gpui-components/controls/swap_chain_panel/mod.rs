//! GPUI frame-presentation host. The producer supplies tightly packed BGRA8
//! buffers. The last submitted frame wins, without queueing stale GPU uploads.
//! Software presentation uses GPUI textures. DXGI interop remains host-side.
//! Pointer samples originate on the GPUI thread and can be consumed elsewhere.
use super::callbacks::UiEvent;
use crate::anim_key;
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Point, RenderImage, RenderOnce, StyleRefinement, Styled, Window, canvas, div, img,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex, mpsc},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPointerKind {
    Pressed,
    Moved,
    Released,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelPointerSample {
    pub kind: PanelPointerKind,
    /// Physical pixel coordinates relative to the surface's origin.
    pub position: [f32; 2],
}
#[derive(Default)]
struct Frames {
    pending: Option<image::RgbaImage>,
    inputs: Vec<mpsc::SyncSender<PanelPointerSample>>,
}
/// Thread-safe producer. Call Window::refresh on the UI thread when using
/// an idle host, or enable continuous presentation on the mounted panel.
#[derive(Clone, Default)]
pub struct SwapChainSource(Arc<Mutex<Frames>>);
impl SwapChainSource {
    pub fn present_bgra(&self, width: u32, height: u32, bytes: Vec<u8>) -> bool {
        if width == 0
            || height == 0
            || width > 16384
            || height > 16384
            || bytes.len() != width as usize * height as usize * 4
        {
            return false;
        }
        let Some(image) = image::RgbaImage::from_raw(width, height, bytes) else {
            return false;
        };
        self.0.lock().unwrap().pending = Some(image);
        true
    }
    /// The queue is bounded to avoid blocking the UI when a consumer stalls.
    pub fn pointer_events(&self) -> mpsc::Receiver<PanelPointerSample> {
        let (tx, rx) = mpsc::sync_channel(128);
        self.0.lock().unwrap().inputs.push(tx);
        rx
    }
    fn dispatch(&self, event: PanelPointerSample) {
        self.0
            .lock()
            .unwrap()
            .inputs
            .retain(|tx| !matches!(tx.try_send(event), Err(mpsc::TrySendError::Disconnected(_))));
    }
}

#[derive(Clone, Default)]
pub struct SwapChainPanelHandle {
    source: SwapChainSource,
    scale: Rc<Cell<f32>>,
}
impl SwapChainPanelHandle {
    pub fn source(&self) -> SwapChainSource {
        self.source.clone()
    }
    pub fn composition_scale_x(&self) -> f32 {
        let scale = self.scale.get();
        if scale == 0. { 1. } else { scale }
    }
    pub fn composition_scale_y(&self) -> f32 {
        self.composition_scale_x()
    }
    pub fn present_bgra(&self, width: u32, height: u32, pixels: Vec<u8>, w: &mut Window) -> bool {
        if self.source.present_bgra(width, height, pixels) {
            w.refresh();
            true
        } else {
            false
        }
    }
}
#[derive(Default)]
struct Front {
    image: Option<Arc<RenderImage>>,
    source: std::sync::Weak<Mutex<Frames>>,
    origin: Cell<Point<Pixels>>,
}
#[derive(IntoElement)]
pub struct SwapChainPanel {
    root: Div,
    id: ElementId,
    handle: SwapChainPanelHandle,
    scale_changed: Option<UiEvent<f32>>,
    continuous: bool,
    children: Vec<AnyElement>,
}
pub fn swap_chain_panel(id: impl Into<ElementId>, handle: SwapChainPanelHandle) -> SwapChainPanel {
    SwapChainPanel {
        root: div().relative().overflow_hidden(),
        id: id.into(),
        handle,
        scale_changed: None,
        continuous: false,
        children: vec![],
    }
}
impl SwapChainPanel {
    pub fn on_composition_scale_changed(
        mut self,
        f: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.scale_changed = Some(Rc::new(f));
        self
    }
    pub fn continuous(mut self, v: bool) -> Self {
        self.continuous = v;
        self
    }
}
impl ParentElement for SwapChainPanel {
    fn extend(&mut self, items: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(items)
    }
}
impl Styled for SwapChainPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for SwapChainPanel {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let scale = w.scale_factor();
        if self.handle.scale.replace(scale) != scale
            && let Some(f) = self.scale_changed
        {
            w.defer(cx, move |w, cx| f(scale, w, cx))
        }
        let state = w.use_keyed_state(("swap-texture", anim_key(&self.id)), cx, |_, cx| {
            cx.on_release(|front: &mut Front, cx| {
                if let Some(old) = front.image.take() {
                    cx.drop_image(old, None)
                }
            })
            .detach();
            Front::default()
        });
        let source = self.handle.source;
        let next = source.0.lock().unwrap().pending.take();
        let weak = Arc::downgrade(&source.0);
        if next.is_some() || !weak.ptr_eq(&state.read(cx).source) {
            state.update(cx, |front, cx| {
                if let Some(old) = front.image.take() {
                    cx.drop_image(old, Some(w))
                }
                front.source = weak;
                front.image = next.map(|im| {
                    Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(im)]))
                });
            });
        }
        if self.continuous {
            w.request_animation_frame()
        }
        let mut root = self.root.id(self.id);
        if let Some(frame) = &state.read(cx).image {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(img(frame.clone()).size_full()),
            )
        }
        let anchor = state.clone();
        let send = move |kind, position: Point<Pixels>, cx: &App| {
            let p = position - state.read(cx).origin.get();
            source.dispatch(PanelPointerSample {
                kind,
                position: [f32::from(p.x) * scale, f32::from(p.y) * scale],
            });
        };
        let down = send.clone();
        let up = send.clone();
        root.child(
            canvas(
                move |b, _, cx| anchor.read(cx).origin.set(b.origin),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
            down(PanelPointerKind::Pressed, ev.position, cx)
        })
        .on_mouse_up(MouseButton::Left, move |ev, _, cx| {
            up(PanelPointerKind::Released, ev.position, cx)
        })
        .on_mouse_move(move |ev, _, cx| send(PanelPointerKind::Moved, ev.position, cx))
        .children(
            self.children
                .into_iter()
                .map(|el| div().absolute().inset_0().child(el)),
        )
    }
}

#[derive(IntoElement)]
pub struct SwapChainBackgroundPanel(SwapChainPanel);
pub fn swap_chain_background_panel(
    id: impl Into<ElementId>,
    handle: SwapChainPanelHandle,
) -> SwapChainBackgroundPanel {
    SwapChainBackgroundPanel(swap_chain_panel(id, handle).size_full())
}
impl ParentElement for SwapChainBackgroundPanel {
    fn extend(&mut self, c: impl IntoIterator<Item = AnyElement>) {
        self.0.extend(c)
    }
}
impl RenderOnce for SwapChainBackgroundPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_latest_complete_frame_is_presented() {
        let source = SwapChainSource::default();
        assert!(!source.present_bgra(0, 1, vec![]));
        assert!(!source.present_bgra(1, 1, vec![0; 3]));
        assert!(source.present_bgra(1, 1, vec![1; 4]));
        assert!(source.present_bgra(1, 1, vec![2; 4]));
        assert!(!source.present_bgra(1, 1, vec![8; 7]));
        assert_eq!(
            source.0.lock().unwrap().pending.take().unwrap().into_raw(),
            vec![2; 4]
        );
    }
    #[test]
    fn pointer_listener_disconnect_is_not_retained() {
        let s = SwapChainSource::default();
        let rx = s.pointer_events();
        let event = PanelPointerSample {
            kind: PanelPointerKind::Pressed,
            position: [2., 8.],
        };
        s.dispatch(event);
        assert_eq!(rx.try_recv(), Ok(event));
        drop(rx);
        s.dispatch(event);
        assert!(s.0.lock().unwrap().inputs.is_empty())
    }
}
