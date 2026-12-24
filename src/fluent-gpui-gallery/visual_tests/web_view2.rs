//! Concrete Windows host for integration testing the public GPUI boundary.
//! Uses a separate scratch profile and only the included local HTML page.
use fluent_gpui_components::{
    WebView2Command as Command, WebView2Event, WebView2Events, WebView2Handle, WebView2Host,
    WebView2Phase, WebViewError, WebViewResult, web_view2,
};
use gpui::{
    AppContext, Bounds, Context, IntoElement, Render, Window, WindowBounds, WindowOptions, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
        UI::Shell::SHCreateStreamOnFileEx,
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR},
};

fn host_error(e: windows::core::Error) -> WebViewError {
    WebViewError::Host(e.to_string())
}
fn failed(sink: &WebView2Events, msg: &str) {
    sink.initialized(Err(WebViewError::Host(msg.into())));
}
struct Core {
    controller: ICoreWebView2Controller,
    browser: ICoreWebView2,
    sink: WebView2Events,
}
#[derive(Clone)]
struct Host {
    parent: HWND,
    folder: HSTRING,
    core: Rc<RefCell<Option<Core>>>,
    version: Rc<RefCell<String>>,
}
fn connect(
    controller: ICoreWebView2Controller,
    sink: WebView2Events,
) -> windows::core::Result<Core> {
    // SAFETY: all interfaces run on the same UI apartment and remain valid
    // until Close. Each event string is freed with CoTaskMemPWSTR.
    unsafe {
        let browser = controller.CoreWebView2()?;
        let mut token = 0;
        let events = sink.clone();
        browser.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let uri = CoTaskMemPWSTR::from(uri).to_string();
                    if !events.navigation_starting(&uri) {
                        args.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let events = sink.clone();
        browser.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |view, args| {
                if let (Some(view), Some(args)) = (view, args) {
                    let mut source = PWSTR::null();
                    let (mut success, mut back, mut forward) = (BOOL(0), BOOL(0), BOOL(0));
                    view.Source(&mut source)?;
                    let source = CoTaskMemPWSTR::from(source).to_string();
                    args.IsSuccess(&mut success)?;
                    view.CanGoBack(&mut back)?;
                    view.CanGoForward(&mut forward)?;
                    events.navigation_completed(
                        &source,
                        success.as_bool(),
                        back.as_bool(),
                        forward.as_bool(),
                    );
                }
                Ok(())
            })),
            &mut token,
        )?;
        let events = sink.clone();
        browser.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut origin = PWSTR::null();
                    args.Source(&mut origin)?;
                    let origin = CoTaskMemPWSTR::from(origin).to_string();
                    let mut payload = PWSTR::null();
                    args.WebMessageAsJson(&mut payload)?;
                    events.web_message_received(&origin, &CoTaskMemPWSTR::from(payload).to_string())
                }
                Ok(())
            })),
            &mut token,
        )?;
        let events = sink.clone();
        browser.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, _| {
                events.process_failed("WebView2 renderer stopped");
                Ok(())
            })),
            &mut token,
        )?;
        Ok(Core {
            controller,
            browser,
            sink,
        })
    }
}

impl WebView2Host for Host {
    fn initialize(&self, sink: WebView2Events) -> WebViewResult<()> {
        let parent = self.parent;
        let shared = self.core.clone();
        let version = self.version.clone();
        // SAFETY: the environment and controller are created on GPUI's STA
        // without a nested message pump. The window lives through both callbacks.
        unsafe {
            let ready = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |status, environment| {
                    if sink.is_closed() {
                        return Ok(());
                    }
                    if let Err(error) = status {
                        sink.initialized(Err(host_error(error)));
                        return Ok(());
                    }
                    let Some(env) = environment else {
                        failed(&sink, "No environment");
                        return Ok(());
                    };
                    let mut v = PWSTR::null();
                    if env.BrowserVersionString(&mut v).is_ok() {
                        version.replace(CoTaskMemPWSTR::from(v).to_string());
                    }
                    let events = sink.clone();
                    let bound = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |status, controller| {
                            if let Err(error) = status {
                                events.initialized(Err(host_error(error)));
                                return Ok(());
                            }
                            let Some(controller) = controller else {
                                failed(&events, "No controller");
                                return Ok(());
                            };
                            if events.is_closed() {
                                controller.Close()?;
                                return Ok(());
                            }
                            match connect(controller, events.clone()) {
                                Ok(core) => {
                                    shared.replace(Some(core));
                                    events.initialized(Ok(()));
                                }
                                Err(err) => events.initialized(Err(host_error(err))),
                            }
                            Ok(())
                        },
                    ));
                    if let Err(err) = env.CreateCoreWebView2Controller(parent, &bound) {
                        sink.initialized(Err(host_error(err)))
                    }
                    Ok(())
                },
            ));
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &self.folder,
                None::<&ICoreWebView2EnvironmentOptions>,
                &ready,
            )
            .map_err(host_error)
        }
    }
    fn command(&self, cmd: Command) -> WebViewResult<()> {
        // SAFETY: interface calls are synchronous on the owning STA. The
        // strings and rectangles passed to them live through the call.
        unsafe {
            if matches!(cmd, Command::Close) {
                if let Some(core) = self.core.take() {
                    core.controller.Close().map_err(host_error)?
                }
                return Ok(());
            }
            let core = self.core.borrow();
            let core = core.as_ref().ok_or(WebViewError::Unavailable)?;
            match cmd {
                Command::Navigate(uri) => core.browser.Navigate(&HSTRING::from(uri)),
                Command::NavigateToString(html) => {
                    core.browser.NavigateToString(&HSTRING::from(html))
                }
                Command::Reload => core.browser.Reload(),
                Command::GoBack => core.browser.GoBack(),
                Command::GoForward => core.browser.GoForward(),
                Command::Layout(None) => core.controller.SetIsVisible(false),
                Command::Layout(Some((b, scale))) => {
                    let p = |v: gpui::Pixels| (f32::from(v) * scale).round() as i32;
                    core.controller
                        .SetBounds(RECT {
                            left: p(b.left()),
                            right: p(b.right()),
                            top: p(b.top()),
                            bottom: p(b.bottom()),
                        })
                        .map_err(host_error)?;
                    core.controller.SetIsVisible(true)
                }
                Command::Background(color) => {
                    let c = color.to_rgb();
                    let channel = |v: f32| (v * 255.).round() as u8;
                    core.controller
                        .cast::<ICoreWebView2Controller2>()
                        .map_err(host_error)?
                        .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                            A: channel(c.a),
                            R: channel(c.r),
                            G: channel(c.g),
                            B: channel(c.b),
                        })
                }
                Command::Close => unreachable!(),
            }
            .map_err(host_error)
        }
    }
    fn execute_script(&self, id: u64, source: &str) -> WebViewResult<()> {
        let core = self.core.borrow();
        let core = core.as_ref().ok_or(WebViewError::Unavailable)?;
        let sink = core.sink.clone();
        let reply = ExecuteScriptCompletedHandler::create(Box::new(move |status, json| {
            sink.script_result(id, status.map(|_| json).map_err(host_error));
            Ok(())
        }));
        // SAFETY: the script source is a local test constant. COM retains
        // the callback until completion.
        unsafe {
            core.browser
                .ExecuteScript(&HSTRING::from(source), &reply)
                .map_err(host_error)
        }
    }
}

struct WebSample(WebView2Handle, Host, f32);
impl Render for WebSample {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::{ParentElement, Styled};
        gpui::div().w(px(self.2)).h(px(272.)).child(
            web_view2("sample", self.0.clone())
                .default_background_color(gpui::rgb(0xf4f7fc))
                .close_on_unmount(true),
        )
    }
}

async fn within<T>(future: impl std::future::Future<Output = T>, app: &gpui::AsyncApp) -> T {
    use std::future::{Future, poll_fn};
    let mut operation = std::pin::pin!(future);
    let mut timeout = std::pin::pin!(
        app.background_executor()
            .timer(std::time::Duration::from_secs(30))
    );
    poll_fn(move |cx| {
        assert!(
            timeout.as_mut().poll(cx).is_pending(),
            "WebView2 operation timed out"
        );
        operation.as_mut().poll(cx)
    })
    .await
}

async fn wait_for(app: &gpui::AsyncApp, test: impl Fn() -> bool) {
    within(
        async {
            while !test() {
                app.background_executor()
                    .timer(std::time::Duration::from_millis(12))
                    .await;
            }
        },
        app,
    )
    .await
}

const PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Field notes</title>
<meta http-equiv="Content-Security-Policy" content="default-src 'none';style-src 'unsafe-inline';script-src 'unsafe-inline'">
<style>
*{box-sizing:border-box}body{background:#f4f7fc;color:#17324b;font:15px 'Segoe UI',sans-serif;margin:0;padding:26px 34px}
main{border:1px solid #d7e4ec;border-radius:12px;padding:20px 24px;background:white}
header{display:flex;align-items:center;gap:10px;color:#0862a6;font-weight:600}i{width:12px;height:12px;background:#1677cd;border-radius:50%}
h1{font-size:29px;font-weight:600;margin:12px 0 6px}p{line-height:1.6;color:#52667d;margin:0 0 18px}
button{font:inherit;color:#fff;background:#095eab;border:none;border-radius:6px;padding:8px 18px}
output{margin-left:16px;color:#076241;font-weight:600}
</style></head>
<body><main><header><i></i>WebView2 · Local document</header><h1>Field notes</h1>
<p>Three local entries are ready for review.</p>
<button id="review">Mark reviewed</button><output id="result">Pending</output></main>
<script>
document.getElementById("review").onclick=()=>{
 document.getElementById("result").textContent="Reviewed · 3";
 window.chrome.webview.postMessage({kind:"reviewed",count:3});
};
</script></body></html>"#;

fn capture(
    host: &Host,
    file: &Path,
    completion: Rc<Cell<Option<bool>>>,
) -> windows::core::Result<()> {
    let path = HSTRING::from(file.as_os_str());
    let core = host.core.borrow();
    let browser = &core.as_ref().unwrap().browser;
    // SAFETY: file is a test-owned path under the current evidence directory.
    // The stream stays alive in the completion handler until writing ends.
    unsafe {
        let stream = SHCreateStreamOnFileEx(
            &path,
            STGM_CREATE.0 | STGM_READWRITE.0 | STGM_SHARE_EXCLUSIVE.0,
            0,
            true,
            None::<&IStream>,
        )?;
        let retained = stream.clone();
        let callback = CapturePreviewCompletedHandler::create(Box::new(move |status| {
            let result = status.and_then(|_| retained.Commit(STGC_DEFAULT));
            completion.set(Some(result.is_ok()));
            Ok(())
        }));
        browser.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &callback,
        )
    }
}
pub(super) async fn check(out: &Path, app: &mut gpui::AsyncApp) {
    let profile = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/winui-tooling/webview2-test-profile");
    std::fs::create_dir_all(&profile).unwrap();
    let messages: Rc<RefCell<Vec<WebView2Event>>> = Default::default();
    let log = messages.clone();
    let win = app.update(|cx| {
        let bounds = Bounds::centered(None, size(px(660.), px(390.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                focus: false,
                show: false,
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Local host acceptance".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |w, cx| {
                let RawWindowHandle::Win32(raw) =
                    HasWindowHandle::window_handle(w).unwrap().as_raw()
                else {
                    unreachable!()
                };
                let host = Host {
                    parent: HWND(raw.hwnd.get() as *mut _),
                    folder: HSTRING::from(profile.as_os_str()),
                    core: Default::default(),
                    version: Default::default(),
                };
                let browser = WebView2Handle::new(host.clone())
                    .on_navigation_starting(|uri| {
                        uri == "about:blank" || uri.starts_with("data:text/html")
                    })
                    .on_event(move |event| log.borrow_mut().push(event));
                cx.new(|_| WebSample(browser, host, 474.))
            },
        )
        .unwrap()
    });
    let (browser, host) = app.update(|cx| {
        win.update(cx, |v, w, _| {
            w.resize(size(px(620.), px(304.)));
            (v.0.clone(), v.1.clone())
        })
        .unwrap()
    });
    app.update(|cx| {
        cx.update_window(*win, |_, w, cx| w.draw(cx).clear(cx))
            .unwrap()
    });
    within(browser.ensure_core_web_view2_async(), app)
        .await
        .expect("initializing the local WebView2 test host");
    assert_eq!(browser.phase(), WebView2Phase::Ready);
    browser.navigate_to_string(PAGE).unwrap();
    wait_for(app, || {
        messages
            .borrow()
            .iter()
            .any(|m| matches!(m, WebView2Event::NavigationCompleted { success: true, .. }))
    })
    .await;
    let result=within(browser.execute_script_async("document.getElementById('review').click(); [document.title,document.getElementById('result').textContent,6*7]"),app).await.unwrap();
    let response: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(response, json!(["Field notes", "Reviewed · 3", 42]));
    wait_for(app, || {
        messages
            .borrow()
            .iter()
            .any(|e| matches!(e, WebView2Event::WebMessageReceived { .. }))
    })
    .await;
    let (origin, message) = messages
        .borrow()
        .iter()
        .find_map(|e| match e {
            WebView2Event::WebMessageReceived { source, json } => Some((
                source.clone(),
                serde_json::from_str::<serde_json::Value>(json).unwrap(),
            )),
            _ => None,
        })
        .unwrap();
    assert_eq!(message, json!({"kind":"reviewed","count":3}));
    assert!(origin.starts_with("about:blank"));
    let before = within(browser.execute_script_async("window.innerWidth"), app)
        .await
        .unwrap();
    let scale = app.update(|cx| {
        win.update(cx, |view, w, cx| {
            view.2 = 588.;
            cx.notify();
            w.refresh();
            w.scale_factor()
        })
        .unwrap()
    });
    assert!(
        (before.parse::<i32>().unwrap() - 474).abs() <= 1,
        "initial width {before}"
    );
    let mut size = (0_i32, 0_i32);
    for _ in 0..100 {
        app.update(|cx| {
            cx.update_window(*win, |_, w, cx| w.draw(cx).clear(cx))
                .unwrap()
        });
        let text = within(
            browser.execute_script_async("[window.innerWidth, window.innerHeight]"),
            app,
        )
        .await
        .unwrap();
        size = serde_json::from_str(&text).unwrap();
        if (size.0 - 588).abs() <= 1 && (size.1 - 272).abs() <= 1 {
            break;
        }
        app.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
    }
    assert!(
        (size.0 - 588).abs() <= 1 && (size.1 - 272).abs() <= 1,
        "embedded size {size:?}"
    );
    let completed = Rc::new(Cell::new(None));
    let file = out.join("webview2.png");
    capture(&host, &file, completed.clone()).unwrap();
    wait_for(app, || completed.get().is_some()).await;
    assert_eq!(completed.get(), Some(true));
    let data = std::fs::read(&file).unwrap();
    assert!(
        data.starts_with(b"\x89PNG\r\n\x1a\n") && data.len() > 4000,
        "empty browser capture"
    );
    let image_size = [
        u32::from_be_bytes(data[16..20].try_into().unwrap()),
        u32::from_be_bytes(data[20..24].try_into().unwrap()),
    ];
    for (actual, expected) in image_size.into_iter().zip([588., 272.]) {
        assert!(
            (actual as f32 - expected * scale).abs() <= 2.,
            "native image {image_size:?}, scale {scale}"
        );
    }
    let version = host.version.borrow().clone();
    let source = browser.source();
    browser.close();
    assert!(host.core.borrow().is_none());
    assert_eq!(browser.phase(), WebView2Phase::Closed);
    app.update(|cx| cx.update_window(*win, |_, w, _| w.remove_window()).unwrap());
    let report = json!({"runtime":version,"document":source,"script_result":response,"message_origin":origin,"message":message,
        "view_css_px":size,"initial_width":before,"scale":scale,"capture_pixels":image_size,"closed":browser.is_closed(),"capture_size":data.len()});
    std::fs::write(
        out.join("webview2.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    println!(
        "\nPASS WebView2 runtime {version} resized 474 to 588, local HTML, script 42, received reviewed count 3, captured PNG and closed"
    );
}
