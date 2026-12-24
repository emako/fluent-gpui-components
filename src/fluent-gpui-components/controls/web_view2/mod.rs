//! WebView2 host boundary. The embedding application owns the browser
//! runtime, profile, origin policy and native child/composition controller.
//! Only the host implements platform calls. The control owns the pending
//! operations, navigation events, and GPUI layout/visibility lifecycle.
use futures_channel::oneshot;
use gpui::{
    App, Bounds, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, Role, StatefulInteractiveElement, Styled, Window, canvas, div, px,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

pub type WebViewResult<T> = Result<T, WebViewError>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewError {
    Closed,
    Unavailable,
    HistoryBoundary,
    Host(String),
}
impl std::fmt::Display for WebViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Host(message) => write!(f, "{message}"),
            other => write!(f, "{other:?}"),
        }
    }
}
impl std::error::Error for WebViewError {}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WebView2Phase {
    #[default]
    Created,
    Initializing,
    Ready,
    Failed,
    Closed,
}
#[derive(Clone, Debug, PartialEq)]
pub enum WebView2Command {
    Navigate(String),
    NavigateToString(String),
    GoForward,
    GoBack,
    Reload,
    /// Logical bounds and current window scale. None hides the surface.
    Layout(Option<(Bounds<Pixels>, f32)>),
    Background(Hsla),
    Close,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebView2Event {
    CoreWebView2Initialized(WebViewResult<()>),
    NavigationStarting { source: String, cancelled: bool },
    NavigationCompleted { source: String, success: bool },
    WebMessageReceived { source: String, json: String },
    CoreProcessFailed(String),
    Closed,
}

/// Implement on the browser's UI thread. Report asynchronous results with
/// the supplied weak events sink. Never route a web message to a privileged
/// application operation without validating both its source and payload.
pub trait WebView2Host: 'static {
    fn initialize(&self, events: WebView2Events) -> WebViewResult<()>;
    fn command(&self, command: WebView2Command) -> WebViewResult<()>;
    fn execute_script(&self, id: u64, source: &str) -> WebViewResult<()>;
}
type Listener = Rc<dyn Fn(WebView2Event)>;
type Guard = Rc<dyn Fn(&str) -> bool>;
type Reply<T> = oneshot::Sender<WebViewResult<T>>;
#[derive(Default)]
struct Session {
    phase: WebView2Phase,
    source: Option<String>,
    error: Option<WebViewError>,
    back: bool,
    forward: bool,
    waiting: Vec<Reply<()>>,
    queued: Vec<WebView2Command>,
    next: u64,
    scripts: BTreeMap<u64, Reply<String>>,
}
struct Inner {
    host: Rc<dyn WebView2Host>,
    state: RefCell<Session>,
    listener: RefCell<Option<Listener>>,
    guard: RefCell<Option<Guard>>,
}
impl Inner {
    fn publish(&self, event: WebView2Event) {
        let listener = self.listener.borrow().clone();
        if let Some(f) = listener {
            f(event)
        }
    }
    fn stop(&self, reason: WebViewError) {
        let mut s = self.state.borrow_mut();
        s.phase = if reason == WebViewError::Closed {
            WebView2Phase::Closed
        } else {
            WebView2Phase::Failed
        };
        s.error = Some(reason.clone());
        s.queued.clear();
        s.forward = false;
        s.back = false;
        let waiters = std::mem::take(&mut s.waiting);
        let scripts = std::mem::take(&mut s.scripts);
        drop(s);
        for sender in waiters {
            let _ = sender.send(Err(reason.clone()));
        }
        for sender in scripts.into_values() {
            let _ = sender.send(Err(reason.clone()));
        }
    }
}
impl Drop for Inner {
    fn drop(&mut self) {
        if self.state.get_mut().phase != WebView2Phase::Closed {
            let _ = self.host.command(WebView2Command::Close);
        }
    }
}

/// The host can retain this sink without retaining the control.
#[derive(Clone)]
pub struct WebView2Events(Weak<Inner>);
impl WebView2Events {
    fn ready(&self) -> Option<Rc<Inner>> {
        self.0
            .upgrade()
            .filter(|v| v.state.borrow().phase == WebView2Phase::Ready)
    }
    pub fn is_closed(&self) -> bool {
        self.0
            .upgrade()
            .is_none_or(|v| v.state.borrow().phase == WebView2Phase::Closed)
    }
    pub fn initialized(&self, result: WebViewResult<()>) {
        let Some(view) = self.0.upgrade() else { return };
        if view.state.borrow().phase != WebView2Phase::Initializing {
            return;
        }
        if let Err(error) = result {
            view.stop(error.clone());
            view.publish(WebView2Event::CoreWebView2Initialized(Err(error)));
            return;
        }
        let (waiters, commands) = {
            let mut state = view.state.borrow_mut();
            state.phase = WebView2Phase::Ready;
            (
                std::mem::take(&mut state.waiting),
                std::mem::take(&mut state.queued),
            )
        };
        view.publish(WebView2Event::CoreWebView2Initialized(Ok(())));
        for sender in waiters {
            let _ = sender.send(if self.is_closed() {
                Err(WebViewError::Closed)
            } else {
                Ok(())
            });
        }
        for command in commands {
            if self.ready().is_none() {
                break;
            }
            if let Err(error) = view.host.command(command) {
                self.process_failed(error.to_string());
                break;
            }
        }
    }
    /// Return false to cancel the browser's navigation request, including redirects.
    pub fn navigation_starting(&self, source: &str) -> bool {
        let Some(view) = self.ready() else {
            return false;
        };
        let allowed = view.guard.borrow().as_ref().is_none_or(|f| f(source));
        view.publish(WebView2Event::NavigationStarting {
            source: source.into(),
            cancelled: !allowed,
        });
        allowed && self.ready().is_some()
    }
    pub fn navigation_completed(&self, source: &str, success: bool, back: bool, forward: bool) {
        if let Some(view) = self.ready() {
            let mut state = view.state.borrow_mut();
            if success {
                state.source = Some(source.into())
            }
            state.back = back;
            state.forward = forward;
            drop(state);
            view.publish(WebView2Event::NavigationCompleted {
                source: source.into(),
                success,
            });
        }
    }
    pub fn web_message_received(&self, source: &str, json: &str) {
        if let Some(view) = self.ready() {
            view.publish(WebView2Event::WebMessageReceived {
                source: source.into(),
                json: json.into(),
            })
        }
    }
    pub fn script_result(&self, id: u64, value: WebViewResult<String>) {
        if let Some(view) = self.ready() {
            let reply = view.state.borrow_mut().scripts.remove(&id);
            if let Some(reply) = reply {
                let _ = reply.send(value);
            }
        }
    }
    pub fn process_failed(&self, message: impl Into<String>) {
        if let Some(view) = self.ready() {
            let message = message.into();
            view.stop(WebViewError::Host(message.clone()));
            view.publish(WebView2Event::CoreProcessFailed(message));
        }
    }
}

#[derive(Clone)]
pub struct WebView2Handle(Rc<Inner>);
impl WebView2Handle {
    pub fn new(host: impl WebView2Host) -> Self {
        Self(Rc::new(Inner {
            host: Rc::new(host),
            state: Default::default(),
            listener: Default::default(),
            guard: Default::default(),
        }))
    }
    pub fn on_event(self, listener: impl Fn(WebView2Event) + 'static) -> Self {
        self.0.listener.replace(Some(Rc::new(listener)));
        self
    }
    pub fn on_navigation_starting(self, guard: impl Fn(&str) -> bool + 'static) -> Self {
        self.0.guard.replace(Some(Rc::new(guard)));
        self
    }
    pub fn phase(&self) -> WebView2Phase {
        self.0.state.borrow().phase
    }
    pub fn source(&self) -> Option<String> {
        self.0.state.borrow().source.clone()
    }
    pub fn is_closed(&self) -> bool {
        self.phase() == WebView2Phase::Closed
    }
    pub fn can_go_back(&self) -> bool {
        self.0.state.borrow().back
    }
    pub fn can_go_forward(&self) -> bool {
        self.0.state.borrow().forward
    }
    pub fn core_web_view2(&self) -> Option<&dyn WebView2Host> {
        (self.phase() == WebView2Phase::Ready).then_some(self.0.host.as_ref())
    }
    pub fn initialize(&self) -> WebViewResult<()> {
        let mut state = self.0.state.borrow_mut();
        if let Some(error) = state.error.clone() {
            return Err(error);
        }
        if state.phase != WebView2Phase::Created {
            return Ok(());
        }
        state.phase = WebView2Phase::Initializing;
        drop(state);
        let events = WebView2Events(Rc::downgrade(&self.0));
        if let Err(error) = self.0.host.initialize(events.clone()) {
            events.initialized(Err(error.clone()));
            return Err(error);
        }
        if let Some(error) = self.0.state.borrow().error.clone() {
            return Err(error);
        }
        Ok(())
    }
    pub async fn ensure_core_web_view2_async(&self) -> WebViewResult<()> {
        self.initialize()?;
        if self.phase() == WebView2Phase::Ready {
            return Ok(());
        }
        let (tx, rx) = oneshot::channel();
        self.0.state.borrow_mut().waiting.push(tx);
        rx.await.unwrap_or(Err(WebViewError::Closed))
    }
    fn dispatch(&self, command: WebView2Command) -> WebViewResult<()> {
        self.initialize()?;
        if self.phase() == WebView2Phase::Ready {
            return self.0.host.command(command);
        }
        let mut state = self.0.state.borrow_mut();
        // Layout and color are state. Coalesce changes made while the native
        // environment is starting, preserving navigation order.
        state.queued.retain(|old| {
            !matches!(
                (old, &command),
                (
                    WebView2Command::Background(_),
                    WebView2Command::Background(_)
                ) | (WebView2Command::Layout(_), WebView2Command::Layout(_))
            )
        });
        state.queued.push(command);
        Ok(())
    }
    pub fn navigate(&self, uri: impl Into<String>) -> WebViewResult<()> {
        self.dispatch(WebView2Command::Navigate(uri.into()))
    }
    pub fn navigate_to_string(&self, html: impl Into<String>) -> WebViewResult<()> {
        self.dispatch(WebView2Command::NavigateToString(html.into()))
    }
    pub fn reload(&self) -> WebViewResult<()> {
        self.dispatch(WebView2Command::Reload)
    }
    pub fn go_back(&self) -> WebViewResult<()> {
        if !self.can_go_back() {
            return Err(WebViewError::HistoryBoundary);
        }
        self.dispatch(WebView2Command::GoBack)
    }
    pub fn go_forward(&self) -> WebViewResult<()> {
        if !self.can_go_forward() {
            return Err(WebViewError::HistoryBoundary);
        }
        self.dispatch(WebView2Command::GoForward)
    }
    pub fn set_default_background_color(&self, color: Hsla) -> WebViewResult<()> {
        self.dispatch(WebView2Command::Background(color))
    }
    pub async fn execute_script_async(&self, script: &str) -> WebViewResult<String> {
        self.ensure_core_web_view2_async().await?;
        let (tx, rx) = oneshot::channel();
        let id = {
            let mut s = self.0.state.borrow_mut();
            s.next = s.next.wrapping_add(1).max(1);
            let id = s.next;
            s.scripts.insert(id, tx);
            id
        };
        struct Pending(Weak<Inner>, u64);
        impl Drop for Pending {
            fn drop(&mut self) {
                if let Some(view) = self.0.upgrade() {
                    view.state.borrow_mut().scripts.remove(&self.1);
                }
            }
        }
        let _pending = Pending(Rc::downgrade(&self.0), id);
        self.0.host.execute_script(id, script)?;
        rx.await.unwrap_or(Err(WebViewError::Closed))
    }
    pub fn close(&self) {
        if self.is_closed() {
            return;
        }
        self.0.stop(WebViewError::Closed);
        let _ = self.0.host.command(WebView2Command::Close);
        self.0.publish(WebView2Event::Closed);
        self.0.listener.take();
        self.0.guard.take();
    }
}

#[derive(IntoElement)]
pub struct WebView2 {
    id: ElementId,
    handle: WebView2Handle,
    source: Option<String>,
    color: Option<Hsla>,
    height: Option<f32>,
    close_on_unmount: bool,
}
pub fn web_view2(id: impl Into<ElementId>, handle: WebView2Handle) -> WebView2 {
    WebView2 {
        id: id.into(),
        handle,
        source: None,
        color: None,
        height: None,
        close_on_unmount: false,
    }
}
#[derive(Default)]
struct Mount {
    last: Cell<Option<(Bounds<Pixels>, f32)>>,
    source: RefCell<Option<String>>,
    color: Cell<Option<Hsla>>,
    close: Cell<bool>,
}
impl WebView2 {
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(1.));
        self
    }
    pub fn source(mut self, uri: impl Into<String>) -> Self {
        self.source = Some(uri.into());
        self
    }
    pub fn default_background_color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
    pub fn close_on_unmount(mut self, close: bool) -> Self {
        self.close_on_unmount = close;
        self
    }
}
impl RenderOnce for WebView2 {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let view = self.handle;
        let key = crate::anim_key(&self.id);
        let host = Rc::as_ptr(&view.0) as usize as u64;
        let mount = w.use_keyed_state(("web-host", key ^ host), cx, |_, cx| {
            let weak = Rc::downgrade(&view.0);
            cx.on_release(move |m: &mut Mount, _| {
                if let Some(v) = weak.upgrade() {
                    let h = WebView2Handle(v);
                    if m.close.get() {
                        h.close()
                    } else if !h.is_closed() {
                        let _ = h.dispatch(WebView2Command::Layout(None));
                    }
                }
            })
            .detach();
            Mount::default()
        });
        let previous = mount.read(cx);
        previous.close.set(self.close_on_unmount);
        let color = self.color;
        let source = self.source;
        let update_color = previous.color.replace(color) != color;
        let update_source = previous.source.replace(source.clone()) != source;
        if view.phase() == WebView2Phase::Created || update_color || update_source {
            let h = view.clone();
            w.defer(cx, move |_, _| {
                if h.initialize().is_err() {
                    return;
                }
                if update_color && let Some(color) = color {
                    let _ = h.set_default_background_color(color);
                }
                if update_source && let Some(source) = source {
                    let _ = h.navigate(source);
                }
            });
        }
        let mut area = div()
            .id(self.id)
            .role(Role::Document)
            .aria_label("Web content")
            .w_full()
            .overflow_hidden();
        if let Some(color) = self.color {
            area = area.bg(color)
        }
        area = if let Some(h) = self.height {
            area.h(px(h))
        } else {
            area.h_full()
        };
        area.child(
            canvas(
                move |bounds, w, cx| {
                    let visible = bounds.intersect(&w.content_mask().bounds);
                    let rect = (visible.size.width > px(0.) && visible.size.height > px(0.))
                        .then_some((visible, w.scale_factor()));
                    if mount.read(cx).last.replace(rect) != rect {
                        w.defer(cx, move |_, _| {
                            let _ = view.dispatch(WebView2Command::Layout(rect));
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .size_full(),
        )
    }
}
