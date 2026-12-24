use fluent_gpui_components::*;
use std::{
    cell::RefCell,
    pin::pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct Host {
    clients: Rc<RefCell<Vec<WebView2Events>>>,
    operations: Rc<RefCell<Vec<WebView2Command>>>,
    scripts: Rc<RefCell<Vec<(u64, String)>>>,
}
impl WebView2Host for Host {
    fn initialize(&self, events: WebView2Events) -> WebViewResult<()> {
        self.clients.borrow_mut().push(events);
        Ok(())
    }
    fn command(&self, action: WebView2Command) -> WebViewResult<()> {
        self.operations.borrow_mut().push(action);
        Ok(())
    }
    fn execute_script(&self, id: u64, source: &str) -> WebViewResult<()> {
        self.scripts.borrow_mut().push((id, source.to_owned()));
        Ok(())
    }
}
#[test]
fn ensure_is_shared_closing_settles_every_waiter_and_late_callbacks_are_ignored() {
    let host = Host::default();
    let browser = WebView2Handle::new(host.clone());
    let mut ctx = Context::from_waker(Waker::noop());
    let mut a = pin!(browser.ensure_core_web_view2_async());
    let mut b = pin!(browser.ensure_core_web_view2_async());
    assert_eq!(a.as_mut().poll(&mut ctx), Poll::Pending);
    assert_eq!(b.as_mut().poll(&mut ctx), Poll::Pending);
    assert_eq!(host.clients.borrow().len(), 1);
    let events = host.clients.borrow()[0].clone();
    events.initialized(Ok(()));
    assert_eq!(a.as_mut().poll(&mut ctx), Poll::Ready(Ok(())));
    assert_eq!(b.as_mut().poll(&mut ctx), Poll::Ready(Ok(())));
    let mut first = pin!(browser.execute_script_async("1+2"));
    let mut second = pin!(browser.execute_script_async("2*3"));
    assert_eq!(first.as_mut().poll(&mut ctx), Poll::Pending);
    assert_eq!(second.as_mut().poll(&mut ctx), Poll::Pending);
    let ids = host.scripts.borrow().clone();
    events.script_result(ids[1].0, Ok("6".into()));
    assert_eq!(second.as_mut().poll(&mut ctx), Poll::Ready(Ok("6".into())));
    browser.close();
    browser.close();
    assert_eq!(
        first.as_mut().poll(&mut ctx),
        Poll::Ready(Err(WebViewError::Closed))
    );
    events.script_result(ids[0].0, Ok("3".into()));
    events.initialized(Ok(()));
    assert!(browser.is_closed());
    assert_eq!(
        host.operations
            .borrow()
            .iter()
            .filter(|c| **c == WebView2Command::Close)
            .count(),
        1
    );
}
#[test]
fn navigation_is_deferred_until_ready_and_history_matches_the_committed_source() {
    let host = Host::default();
    let log = Rc::new(RefCell::new(vec![]));
    let events = log.clone();
    let browser = WebView2Handle::new(host.clone())
        .on_navigation_starting(|url| !url.ends_with("blocked"))
        .on_event(move |event| events.borrow_mut().push(event));
    browser.navigate("https://example.test/page").unwrap();
    assert!(host.operations.borrow().is_empty());
    let client = host.clients.borrow()[0].clone();
    client.initialized(Ok(()));
    assert!(matches!(
        host.operations.borrow()[0],
        WebView2Command::Navigate(_)
    ));
    assert!(!client.navigation_starting("https://example.test/blocked"));
    assert!(client.navigation_starting("https://example.test/page"));
    client.navigation_completed("https://example.test/page", true, true, false);
    client.web_message_received("https://example.test/page", "\"ok\"");
    assert_eq!(
        browser.source().as_deref(),
        Some("https://example.test/page")
    );
    assert!(browser.can_go_back() && !browser.can_go_forward());
    assert!(browser.go_back().is_ok());
    assert!(browser.go_forward().is_err());
    client.process_failed("rendering stopped");
    assert_eq!(browser.phase(), WebView2Phase::Failed);
    assert!(browser.reload().is_err());
    assert!(
        log.borrow()
            .iter()
            .any(|e| matches!(e, WebView2Event::WebMessageReceived { .. }))
    );
    assert!(
        log.borrow()
            .iter()
            .any(|e| matches!(e, WebView2Event::CoreProcessFailed(_)))
    );
}
#[test]
fn closing_during_initialization_drops_queued_navigation_without_resurrecting_the_host() {
    let host = Host::default();
    let browser = WebView2Handle::new(host.clone());
    browser.navigate_to_string("<p>queued</p>").unwrap();
    let mut ctx = Context::from_waker(Waker::noop());
    let mut future = pin!(browser.ensure_core_web_view2_async());
    assert_eq!(future.as_mut().poll(&mut ctx), Poll::Pending);
    browser.close();
    assert_eq!(
        future.as_mut().poll(&mut ctx),
        Poll::Ready(Err(WebViewError::Closed))
    );
    host.clients.borrow()[0].initialized(Ok(()));
    assert_eq!(*host.operations.borrow(), [WebView2Command::Close]);
}
