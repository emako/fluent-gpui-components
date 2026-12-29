//! Supplement the paired property sweeps with real Gallery event dispatch.
//! Capture the DirectX frame after ticking the animation clock, never an OS
//! desktop. Only the test window receives input.
use super::{GalleryApp, GalleryProbe, Page, click_at};
use fluent_gpui_components::{FluentAnimator, ReducedMotionOverride, anim_key};
use gpui::{AppContext, Pixels, Point, point, px};
use std::{io::Write, path::Path, time::Duration};

struct Film<'a> {
    name: &'static str,
    frame: usize,
    probe: GalleryProbe<'a>,
    timeline: std::fs::File,
}
impl Film<'_> {
    fn drag(&mut self, id: &str, dx: f32, dy: f32) {
        use gpui::{InputEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
        let p = self.target(id, (0., 0.));
        let button = MouseButton::Left;
        let modifiers = Default::default();
        self.probe.window(|w, cx| {
            w.dispatch_event(
                MouseMoveEvent {
                    position: p,
                    pressed_button: None,
                    modifiers,
                }
                .to_platform_input(),
                cx,
            );
            w.dispatch_event(
                MouseDownEvent {
                    position: p,
                    button,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
        });
        self.record(110, "Press", Some(p));
        let mut position = p;
        for i in 1..=15 {
            let t = i as f32 / 15.;
            position = p + point(px(dx * t), px(dy * t));
            self.probe.window(|w, cx| {
                w.dispatch_event(
                    MouseMoveEvent {
                        position,
                        pressed_button: Some(button),
                        modifiers,
                    }
                    .to_platform_input(),
                    cx,
                );
            });
            self.record(40, "Drag", Some(position));
        }
        self.probe.window(|w, cx| {
            w.dispatch_event(
                MouseUpEvent {
                    position,
                    button,
                    modifiers,
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
        });
        for _ in 0..9 {
            self.record(40, "Release", None);
        }
    }
    fn start(&mut self, page: Page, name: &'static str) {
        self.name = name;
        self.frame = 0;
        std::fs::create_dir_all(self.probe.out.join(name)).unwrap();
        self.probe.window(|w, cx| {
            w.blur(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
            super::draw_reference_frame(w, cx);
        });
        self.probe.navigate(page, |_| ());
        let bottom = matches!(
            name,
            "UniformGrid" | "DockPanel" | "MetadataControl" | "ConstrainedBox" | "WrapLayout"
        );
        self.probe.window(|w, cx| {
            let key = anim_key(&("page-scroll", page as usize).into());
            let extent = f32::from(FluentAnimator::scroll_handle(key, cx).max_offset().y);
            FluentAnimator::scroll_set_immediate(
                key,
                None,
                Some(if bottom { extent } else { 0. }),
                w,
                cx,
            );
        });
        self.probe.draw();
        self.probe
            .window(|_, cx| FluentAnimator::set_override(ReducedMotionOverride::ForceOn, cx));
        self.record(450, "Open", None);
    }
    fn target(&mut self, id: &str, offset: (f32, f32)) -> Point<Pixels> {
        self.probe.window(|w, cx| {
            let bounds = FluentAnimator::anchor_bounds(
                anim_key(&gpui::ElementId::Name(id.to_owned().into())),
                cx,
            )
            .unwrap_or_else(|| panic!("no hit target for {id}"));
            let p = bounds.center() + point(px(offset.0), px(offset.1));
            assert!(bounds.contains(&p), "offset outside {id}");
            let viewport = w.viewport_size();
            assert!(
                p.x >= px(276.) && p.y >= px(48.) && p.x < viewport.width && p.y < viewport.height,
                "{id} at {p:?} outside viewport {viewport:?}"
            );
            p
        })
    }
    fn record(&mut self, ms: u64, label: &str, position: Option<Point<Pixels>>) {
        self.probe.draw();
        let (image, scale) = self
            .probe
            .window(|w, _| (w.render_to_image().unwrap(), w.scale_factor()));
        let (x, y) = ((276. * scale).round() as u32, (48. * scale).round() as u32);
        let frame = image::imageops::crop_imm(&image, x, y, image.width() - x, image.height() - y)
            .to_image();
        let folder = self.probe.out.join(self.name);
        frame
            .save(folder.join(format!("{:03}.png", self.frame)))
            .unwrap();
        let (mx, my) = position.map_or((-1., -1.), |p| {
            (
                f32::from(p.x) * scale - x as f32,
                f32::from(p.y) * scale - y as f32,
            )
        });
        writeln!(
            self.timeline,
            "{}\t{}\t{}\t{}\t{:.0}\t{:.0}",
            self.name, self.frame, ms, label, mx, my
        )
        .unwrap();
        self.frame += 1;
        self.probe
            .window(|_, cx| FluentAnimator::advance_reference_frame(Duration::from_millis(ms), cx));
    }
    fn click(&mut self, id: &str, offset: (f32, f32), label: &str) {
        let p = self.target(id, offset);
        self.probe.window(|w, cx| click_at(p, w, cx));
        for _ in 0..6 {
            self.record(40, label, Some(p));
        }
        self.record(320, label, None);
    }
    fn key(&mut self, k: &'static str, ms: u64) {
        self.probe.key(k);
        self.record(ms, k, None);
    }
    fn finish(&mut self) {
        self.record(620, "Result", None);
        println!("{}: {} input samples", self.name, self.frame);
    }
}

pub(super) async fn run(win: gpui::WindowHandle<GalleryApp>, out: &Path, app: &mut gpui::AsyncApp) {
    app.background_executor()
        .timer(Duration::from_millis(180))
        .await;
    // A hidden window receives no WM_ACTIVATE from the OS, which would
    // suppress IME suggestions and cancel pointer capture. Send just that
    // notification to our own test HWND. Never take desktop foreground focus.
    app.update(|cx| {
        cx.update_window(*win, |_, w, _| {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            use windows::Win32::{
                Foundation::{HWND, LPARAM, WPARAM},
                UI::WindowsAndMessaging::{PostMessageW, WA_ACTIVE, WM_ACTIVATE},
            };
            let RawWindowHandle::Win32(raw) = w.window_handle().unwrap().as_raw() else {
                unreachable!()
            };
            // SAFETY: the window is alive on the current thread, no pointers in the message.
            unsafe {
                PostMessageW(
                    Some(HWND(raw.hwnd.get() as _)),
                    WM_ACTIVATE,
                    WPARAM(WA_ACTIVE as usize),
                    LPARAM(0),
                )
                .unwrap();
            }
        })
        .unwrap()
    });
    for _ in 0..50 {
        if app.update(|cx| {
            cx.update_window(*win, |_, w, _| w.is_window_active())
                .unwrap()
        }) {
            break;
        }
        app.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
    app.update(|cx| {
        cx.update_window(*win, |_, w, _| assert!(w.is_window_active()))
            .unwrap()
    });
    app.update(|cx| FluentAnimator::hold_reference_frame(true, cx));
    let mut film = Film {
        name: "",
        frame: 0,
        probe: GalleryProbe { win, app, out },
        timeline: std::fs::File::create(out.join("events.tsv")).unwrap(),
    };
    film.start(Page::LayoutTransformControl, "LayoutTransformControl");
    film.drag("toolkit-option-Rotation", -72., 0.);
    film.drag("toolkit-option-Skew X", 56., 0.);
    film.finish();

    film.start(Page::Panels, "DockPanel");
    film.drag("toolkit-option-Left width", 80., 0.);
    film.finish();
    film.start(Page::Panels, "UniformGrid");
    film.click("vertical-grid", (0., 0.), "Vertical fill");
    film.click("vertical-grid", (0., 0.), "Horizontal fill");
    film.finish();

    film.start(Page::HeaderedControls, "HeaderedContentControl");
    film.click("horizontal-header", (0., 0.), "Horizontal header");
    film.click("horizontal-header", (0., 0.), "Vertical header");
    film.finish();

    film.start(Page::HeaderedControls, "HeaderedItemsControl");
    film.drag("toolkit-option-Items", 78., 0.);
    film.finish();

    film.start(Page::HeaderedControls, "MetadataControl");
    film.click("metadata-add", (0., 0.), "Add link");
    film.click("metadata-add", (0., 0.), "Add link");
    film.click("metadata-clear", (0., 0.), "Clear");
    film.click("metadata-add", (0., 0.), "Add label");
    film.finish();

    film.start(Page::HeaderedControls, "ConstrainedBox");
    film.drag("toolkit-option-Preview scale", -78., 0.);
    film.finish();

    film.start(Page::FlowLayouts, "StaggeredLayout");
    film.click("fill-columns", (0., 0.), "Fill columns");
    film.click("fill-columns", (0., 0.), "Desired width");
    film.finish();
    film.start(Page::FlowLayouts, "StaggeredPanel");
    film.drag("toolkit-option-Panel width", 74., 0.);
    film.finish();
    film.start(Page::FlowLayouts, "WrapLayout");
    film.click("flow-vertical", (0., 0.), "Vertical wrap");
    film.click("flow-vertical", (0., 0.), "Horizontal wrap");
    film.finish();

    // Exercise the synthetic input and snapshot buttons exclusively. The
    // hardware start and device switching paths are never called by this test.
    film.start(Page::CameraPreview, "CameraPreview");
    film.click("camera-signal", (0., 0.), "Test signal");
    for _ in 0..24 {
        film.probe
            .app
            .background_executor()
            .timer(Duration::from_millis(38))
            .await;
        film.record(60, "Color bars", None);
    }
    film.click("camera-capture", (0., 0.), "Save to memory");
    for _ in 0..5 {
        film.probe
            .app
            .background_executor()
            .timer(Duration::from_millis(54))
            .await;
        film.record(80, "Snapshot", None);
    }
    film.finish();

    film.start(Page::RadialGauge, "RadialGauge");
    for (x, y) in [
        (0., -110.),
        (110., 0.),
        (62., 96.),
        (-80., 60.),
        (-92., -60.),
        (0., -110.),
    ] {
        film.click("speed", (x, y), "Set speed");
    }
    film.finish();

    film.start(Page::TabbedCommandBar, "TabbedCommandBar");
    for tab in [1, 2, 0, 1, 0] {
        film.click(&format!("ribbon-sel-{tab}"), (0., 0.), "Select tab");
    }
    film.finish();

    film.start(Page::SwitchPresenter, "SwitchPresenter");
    for tab in [1, 2, 0, 2, 1] {
        film.click(&format!("switch-mode-sel-{tab}"), (0., 0.), "Change view");
    }
    film.finish();

    for (id, name, forward, back) in [
        ("demo-columns", "GridSplitter", "right", "left"),
        ("demo-height", "ContentSizer", "down", "up"),
        ("opacity", "PropertySizer", "left", "right"),
    ] {
        film.start(Page::Sizers, name);
        let (dx, dy) = match name {
            "GridSplitter" => (72., 0.),
            "ContentSizer" => (0., 56.),
            _ => (-16., 0.),
        };
        film.drag(id, dx, dy);
        for _ in 0..5 {
            film.key(forward, 135);
        }
        for _ in 0..7 {
            film.key(back, 135);
        }
        film.finish();
    }
    film.start(Page::TreeView, "HeaderedTreeView");
    film.click("tv-main", (-24., -118.), "Select row");
    for key in [
        "home", "left", "right", "down", "down", "down", "right", "down", "home",
    ] {
        film.key(key, 300);
    }
    film.finish();

    film.start(Page::ImageCropper, "ImageCropper");
    film.drag("crop-image-thumb-UpperLeft", 82., 46.);
    for _ in 0..3 {
        film.key("shift-right", 75);
        film.key("shift-down", 75);
    }
    for _ in 0..9 {
        film.record(40, "Fit selection", None);
    }
    film.finish();

    film.start(Page::TokenizingTextBox, "TokenizingTextBox");
    film.click("project-tags-input", (0., 0.), "Focus editor");
    for key in [
        "a",
        "t",
        "t",
        "down",
        "enter",
        "left",
        "shift-left",
        "right",
        "end",
        "backspace",
    ] {
        film.key(key, 220);
        if key == "down" {
            for _ in 0..5 {
                film.record(50, "Suggestions", None);
            }
        }
    }
    film.finish();

    film.start(Page::RichSuggestBox, "RichSuggestBox");
    film.click("review-draft", (-20., 0.), "Focus editor");
    for key in [
        "r", "e", "v", "i", "e", "w", "space", "@", "a", "l", "down", "enter", "enter", "n", "o",
        "t", "e", "s",
    ] {
        film.key(key, 165);
        if key == "down" {
            for _ in 0..5 {
                film.record(50, "Suggestions", None);
            }
        }
    }
    film.finish();
    film.probe
        .window(|_, cx| FluentAnimator::hold_reference_frame(false, cx));
}
