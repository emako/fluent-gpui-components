//! A latest-frame camera surface. The host opens a camera only on request
//! and sends BGRA frames through the thread-safe sink returned by start().
use crate::{anim_key, controls::callbacks::UiEvent, fluent_text};
use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderImage, RenderOnce, SharedString, Styled,
    Window, div, img, px,
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex, Weak},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CameraStatus {
    Stopped,
    Starting,
    Streaming,
    Failed(String),
}
#[derive(Clone)]
pub struct CameraFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<[u8]>,
}
struct Stream {
    status: CameraStatus,
    latest: Option<CameraFrame>,
    last: Option<std::time::Instant>,
}
/// Weak session identity prevents a late callback from restarting a stopped camera.
#[derive(Clone)]
pub struct CameraFrameSink(Weak<Mutex<Stream>>);
impl CameraFrameSink {
    pub fn stalled(&self, started: std::time::Instant, timeout: std::time::Duration) -> bool {
        self.0
            .upgrade()
            .is_some_and(|s| s.lock().unwrap().last.unwrap_or(started).elapsed() > timeout)
    }
    pub fn active(&self) -> bool {
        self.0.upgrade().is_some_and(|s| {
            matches!(
                s.lock().unwrap().status,
                CameraStatus::Starting | CameraStatus::Streaming
            )
        })
    }
    /// Submit a tightly packed, opaque BGRA8 frame. Returns false when
    /// the session has ended or the buffer dimensions are invalid.
    pub fn submit(&self, width: u32, height: u32, bgra: Vec<u8>) -> bool {
        let Some(stream) = self.0.upgrade() else {
            return false;
        };
        if width == 0
            || height == 0
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
                != Some(bgra.len())
        {
            self.fail("Invalid BGRA camera frame");
            return false;
        }
        let frame = CameraFrame {
            width,
            height,
            bgra: bgra.into(),
        };
        let mut s = stream.lock().unwrap();
        if matches!(s.status, CameraStatus::Failed(_)) {
            return false;
        }
        s.latest = Some(frame);
        s.last = Some(std::time::Instant::now());
        s.status = CameraStatus::Streaming;
        true
    }
    pub fn fail(&self, message: impl Into<String>) {
        if let Some(stream) = self.0.upgrade() {
            let mut s = stream.lock().unwrap();
            s.latest = None;
            s.status = CameraStatus::Failed(message.into());
        }
    }
}
#[derive(Default, Clone)]
pub struct CameraPreviewHandle(Rc<RefCell<Option<Arc<Mutex<Stream>>>>>);
impl CameraPreviewHandle {
    /// Keep the handle in view state. Stop invalidates every sink for this session.
    pub fn start(&self, w: &mut Window) -> CameraFrameSink {
        let stream = Arc::new(Mutex::new(Stream {
            status: CameraStatus::Starting,
            latest: None,
            last: None,
        }));
        let sink = CameraFrameSink(Arc::downgrade(&stream));
        self.0.replace(Some(stream));
        w.refresh();
        sink
    }
    pub fn stop(&self, w: &mut Window) {
        self.0.take();
        w.refresh();
    }
    pub fn status(&self) -> CameraStatus {
        self.0
            .borrow()
            .as_ref()
            .map(|s| s.lock().unwrap().status.clone())
            .unwrap_or(CameraStatus::Stopped)
    }
    pub fn frame(&self) -> Option<CameraFrame> {
        self.0.borrow().as_ref()?.lock().unwrap().latest.clone()
    }
}
#[derive(Default)]
struct Texture {
    session: Weak<Mutex<Stream>>,
    bytes: Option<Arc<[u8]>>,
    image: Option<Arc<RenderImage>>,
    error: Option<String>,
}
#[derive(IntoElement)]
pub struct CameraPreview {
    id: ElementId,
    handle: CameraPreviewHandle,
    height: f32,
    arrived: Option<UiEvent<CameraFrame>>,
    failed: Option<UiEvent<SharedString>>,
}
pub fn camera_preview(id: impl Into<ElementId>, handle: CameraPreviewHandle) -> CameraPreview {
    CameraPreview {
        id: id.into(),
        handle,
        height: 260.,
        arrived: None,
        failed: None,
    }
}
impl CameraPreview {
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }
    /// Called once per displayed frame. Superseded frames are discarded.
    pub fn on_frame(mut self, f: impl Fn(CameraFrame, &mut Window, &mut App) + 'static) -> Self {
        self.arrived = Some(Rc::new(f));
        self
    }
    pub fn on_preview_failed(
        mut self,
        f: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.failed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for CameraPreview {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = w.use_keyed_state(("camera-preview", anim_key(&self.id)), cx, |_, cx| {
            cx.on_release(|t: &mut Texture, cx| {
                if let Some(old) = t.image.take() {
                    cx.drop_image(old, None)
                }
            })
            .detach();
            Texture::default()
        });
        let (session, status, frame) = self
            .handle
            .0
            .borrow()
            .as_ref()
            .map(|s| {
                let stream = s.lock().unwrap();
                (
                    Arc::downgrade(s),
                    stream.status.clone(),
                    stream.latest.clone(),
                )
            })
            .unwrap_or((Weak::new(), CameraStatus::Stopped, None));
        if matches!(status, CameraStatus::Starting | CameraStatus::Streaming) {
            w.request_animation_frame();
        }
        let error = if let CameraStatus::Failed(e) = &status {
            Some(e.clone())
        } else {
            None
        };
        let texture = state.update(cx, |t, cx| {
            if !Weak::ptr_eq(&session, &t.session) || error != t.error {
                t.session = session;
                t.error = error.clone();
                if let (Some(message), Some(f)) = (error, self.failed) {
                    w.defer(cx, move |w, cx| f(message.into(), w, cx));
                }
            }
            if let (Some(bytes), Some(frame)) = (&t.bytes, &frame)
                && Arc::ptr_eq(bytes, &frame.bgra)
            {
                return t.image.clone();
            }
            if let Some(old) = t.image.take() {
                cx.drop_image(old, Some(w));
            }
            t.bytes = None;
            if let Some(frame) = frame {
                let pixels =
                    image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra.to_vec())
                        .expect("validated camera buffer");
                t.image = Some(Arc::new(RenderImage::new(smallvec::smallvec![
                    image::Frame::new(pixels)
                ])));
                t.bytes = Some(frame.bgra.clone());
                if let Some(f) = self.arrived {
                    w.defer(cx, move |w, cx| f(frame, w, cx));
                }
            }
            t.image.clone()
        });
        let panel = div()
            .w_full()
            .h(px(self.height))
            .bg(gpui::black())
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden();
        if let Some(image) = texture {
            panel.child(img(image).size_full())
        } else {
            let label = match status {
                CameraStatus::Stopped => "Camera off".to_owned(),
                CameraStatus::Failed(message) => message,
                _ => "Starting camera…".to_owned(),
            };
            panel.child(fluent_text(label).color(gpui::white()))
        }
    }
}
