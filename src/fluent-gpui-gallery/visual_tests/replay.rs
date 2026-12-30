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
        self.drag_from(id, (0., 0.), dx, dy)
    }
    fn drag_from(&mut self, id: &str, start: (f32, f32), dx: f32, dy: f32) {
        use gpui::{InputEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
        let p = self.target(id, start);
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
        if self.name == "Thumb" {
            assert!(
                self.probe.window(|w, _| w.is_window_active()),
                "lost activation on press"
            );
            self.inspect(|d| assert!(d.win.thumb.is_dragging(), "press missed thumb"));
        }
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
    fn inspect<T>(&mut self, f: impl FnOnce(&crate::pages::toolkit::extras::ExtraDemo) -> T) -> T {
        self.probe.app.update(|cx| {
            self.probe
                .win
                .update(cx, |view, _, _| f(&view.toolkit.extra))
                .unwrap()
        })
    }
    async fn extra_controls(&mut self) {
        self.start(Page::Presenters, "Presenters");
        for (i, y) in [(1, -24.), (3, 72.), (2, 24.)] {
            self.click("presenter-list", (0., y), "Select group item");
            self.inspect(|d| assert_eq!(d.surface.selected, i));
        }
        self.click("project-page", (-16., 0.), "Page down");
        self.inspect(|d| assert!(d.surface.scroll.view().vertical_offset >= 100.));
        self.finish();
        self.start(Page::Parts, "ToolkitParts");
        self.drag_from("crop-surface", (-118., -6.), 186., 52.);
        self.inspect(|d| {
            assert!(
                (f32::from(d.surface.center.x) - 298.).abs() < 2.,
                "crop {:?}",
                d.surface.center
            )
        });
        self.click("Photos", (27., 0.), "Remove tag");
        self.inspect(|d| assert_eq!(d.surface.labels, ["Design", "Music"]));
        self.click("Design", (-18., 0.), "Focus token");
        self.key("delete", 350);
        self.inspect(|d| assert!(d.surface.labels.is_empty()));
        self.finish();
        self.start(Page::SwapChain, "SwapChainPanel");
        self.drag_from("toolkit-option-Frame position", (-84., 0.), 165., 0.);
        self.inspect(|d| assert!(d.surface.phase > 0.90));
        self.finish();
        use fluent_gpui_components::{ColorPickerPanel, RangeSelectorProperty};
        self.start(Page::RangeSelector, "RangeSelector");
        self.drag_from("price-horizontal", (-96.6, 0.), 64.4, 0.);
        self.inspect(|d| {
            assert_eq!(d.range, (40., 76.));
            assert_eq!(d.order, ["Started", "Input", "Completed", "Changed"]);
            let e = d.committed.unwrap();
            assert_eq!(
                (e.old_value, e.new_value, e.changed_range_property),
                (20., 40., RangeSelectorProperty::MinimumValue)
            );
        });
        self.key("right", 200);
        self.inspect(|d| assert_eq!(d.range, (42., 76.)));
        self.drag_from("price-vertical", (0., -47.32), 0., 29.12);
        self.inspect(|d| {
            assert_eq!(d.range, (42., 60.));
            let e = d.committed.unwrap();
            assert_eq!(
                (e.old_value, e.new_value, e.changed_range_property),
                (76., 60., RangeSelectorProperty::MaximumValue)
            );
        });
        self.key("up", 200);
        self.inspect(|d| assert_eq!(d.range, (42., 62.)));
        self.record(1080, "Keyboard tooltip", None);
        self.finish();

        self.start(Page::ToolkitColorPicker, "ToolkitColorPicker");
        let prior = self.inspect(|d| d.color);
        self.drag_from("studio-picker", (-87., -62.), 163., 108.);
        self.inspect(|d| assert_ne!(prior, d.color));
        self.click("studio-tabs-segment-1", (0., 0.), "Palette");
        self.inspect(|d| assert_eq!(d.color_panel, ColorPickerPanel::Palette));
        let previous = self.inspect(|d| d.color);
        self.click("studio-picker", (-88., -63.), "Swatch");
        self.inspect(|d| assert_ne!(d.color, previous));
        self.click("studio-tabs-segment-2", (0., 0.), "Channels");
        self.inspect(|d| assert_eq!(d.color_panel, ColorPickerPanel::Channels));
        let previous = self.inspect(|d| d.color);
        self.drag_from("studio-R-track", (91., 0.), -125., 0.);
        self.inspect(|d| {
            let (old, new) = (previous.to_rgb(), d.color.to_rgb());
            assert!(new.r < old.r - 0.5);
            assert!((new.g - old.g).abs() < 0.005 && (new.b - old.b).abs() < 0.005);
        });
        self.click("studio-tabs-segment-0", (0., 0.), "Spectrum");
        let previous = self.inspect(|d| d.color);
        self.click("studio-shades", (-82., 0.), "Darker");
        self.inspect(|d| assert!(d.color.l < previous.l));
        self.drag_from("studio-hue", (-70., 0.), 134., 0.);
        self.finish();

        self.start(Page::ToolkitColorPicker, "ColorPickerButton");
        self.click("picker-button-anchor", (0., 0.), "Open picker");
        self.click("studio-button-picker-tabs-segment-1", (0., 0.), "Palette");
        self.key("escape", 45);
        for _ in 0..8 {
            self.record(40, "Close picker", None)
        }
        self.finish();

        self.start(Page::DeveloperTools, "FocusTracker");
        for name in ["focus-create", "focus-edit", "focus-save"] {
            self.click(name, (-20., 0.), "Focus");
        }
        self.key("shift-tab", 350);
        self.drag_from("toolkit-option-Grid step", (-36., 0.), 100., 0.);
        self.finish();

        self.start(Page::TileLayouts, "TileLayouts");
        self.drag_from("toolkit-option-Cell spacing", (-28., 0.), 100., 0.);
        self.click("layout-direction", (-52., 0.), "Vertical");
        self.drag_from("toolkit-option-Cell spacing", (72., 0.), -145., 0.);
        self.click("layout-direction", (-52., 0.), "Horizontal");
        self.finish();

        // Decode and upload the photograph before the first recorded scroll frame.
        self.probe.navigate(Page::ParallaxView, |_| ());
        for _ in 0..80 {
            self.probe.draw();
            self.probe
                .app
                .background_executor()
                .timer(Duration::from_millis(25))
                .await;
            if self.probe.window(|_, cx| {
                fluent_gpui_components::FluentImageStore::global(cx)
                    .cache_stats()
                    .pending
                    == 0
            }) {
                break;
            }
        }
        self.start(Page::ParallaxView, "ParallaxView");
        let p = self.target("owl-viewport", (0., -76.));
        let photo = |w: &mut gpui::Window, _: &mut gpui::App| {
            let s = w.scale_factor();
            let image = w.render_to_image().unwrap();
            image
                .get_pixel((f32::from(p.x) * s) as u32, (f32::from(p.y) * s) as u32)
                .0
        };
        let first = self.probe.window(photo);
        assert!(
            first[..3].iter().any(|&v| v < 235),
            "missing parallax background"
        );
        self.drag_from("parallax-offset", (-109., 4.), 217., 0.);
        assert_ne!(first, self.probe.window(photo), "photo did not scroll");
        self.inspect(|d| {
            assert!(
                d.viewer.view().vertical_offset > 200.,
                "view {:?}",
                d.viewer.view()
            )
        });
        self.drag_from("parallax-offset", (108., 4.), -216., 0.);
        self.inspect(|d| assert!(d.viewer.view().vertical_offset < 32.));
        self.finish();
        self.winui().await;
    }
    async fn winui(&mut self) {
        self.start(Page::ContentHosts, "ContentHosts");
        for i in [1, 2, 0] {
            self.click(
                &format!("host-layout-segment-{i}"),
                (0., 0.),
                "Change alignment",
            );
            self.inspect(|d| assert_eq!(d.win.layout_index, i));
        }
        self.finish();
        self.start(Page::AppBarButtons, "AppBarButtons");
        self.click("new-file-abb-0", (0., 0.), "New");
        self.click("pin-file-abb-0", (0., 0.), "Pin");
        self.inspect(|d| assert!(d.win.pinned && d.win.files == 2));
        self.click("save-file-abb-0", (0., 0.), "Open menu");
        self.click("save-options-mi-0", (-35., 0.), "Primary action");
        self.inspect(|d| assert_eq!(d.win.saved, Some("Save")));
        self.click("save-file-abb-0", (0., 0.), "Open menu");
        self.click("save-options-mi-0", (84., 0.), "Open submenu");
        self.inspect(|d| assert!(d.win.menu.is_open()));
        self.click("save-options-mi-2", (0., 0.), "Save as PDF");
        self.inspect(|d| assert_eq!(d.win.saved, Some("Save as PDF")));
        self.click("save-file-abb-0", (0., 0.), "Keyboard menu");
        self.key("home", 120);
        self.key("right", 210);
        self.key("enter", 320);
        self.inspect(|d| assert_eq!(d.win.saved, Some("Save a copy")));
        self.finish();
        ensure_activation(self.probe.win, self.probe.app).await;
        self.start(Page::Thumb, "Thumb");
        self.drag_from("thumb-track", (-144., 0.), 252., 0.);
        self.inspect(|d| {
            assert!((d.win.grip - 348.).abs() < 2., "thumb {}", d.win.grip);
            assert!(!d.win.ended.unwrap().canceled);
            assert!(!d.win.thumb.is_dragging());
        });
        self.finish();
        self.start(Page::ItemsControl, "ItemsControl");
        for panel in [0, 1, 2, 3, 4] {
            self.click(
                &format!("items-panel-segment-{panel}"),
                (0., 0.),
                "ItemsPanel",
            );
            self.inspect(|d| assert_eq!(d.win.panel, panel));
            for (label, index) in [("Show 500", 499), ("Last", 9999)] {
                self.click(label, (-20., 0.), label);
                self.inspect(|d| {
                    let h = &d.win.items;
                    let cells = h.realized_items();
                    assert!(cells.len() < 240, "unbounded realization");
                    assert!(
                        h.try_get_element(index).is_some(),
                        "panel {panel} missing {index}, range {:?}..{:?}",
                        h.first_cache_index(),
                        h.last_cache_index()
                    );
                    assert!(
                        h.first_visible_index().is_some_and(|v| v <= index)
                            && h.last_visible_index().is_some_and(|v| v >= index),
                        "panel {panel}, visible {:?}..{:?}, index {index}",
                        h.first_visible_index(),
                        h.last_visible_index()
                    );
                })
            }
        }
        self.finish();
        self.start(Page::Hub, "Hub");
        for (id, i) in [
            ("artists", 1),
            ("playlists", 2),
            ("favorites", 3),
            ("albums", 0),
        ] {
            self.click(id, (-16., 0.), "Scroll to section");
            self.inspect(|d| {
                assert!(
                    d.win.sections.sections_in_view().contains(&i),
                    "missing {id} in {:?}",
                    d.win.sections.sections_in_view()
                )
            });
        }
        self.click("hub-viewport", (-236., -61.), "Section header");
        self.inspect(|d| assert_eq!(d.win.header, Some(0)));
        self.finish();
        self.start(Page::AppBar, "AppBar");
        self.click("workspace-bar", (216., 0.), "Expand");
        self.inspect(|d| assert!(d.win.bar.is_open()));
        self.key("escape", 40);
        for _ in 0..8 {
            self.record(40, "Dismiss", None)
        }
        self.inspect(|d| assert!(!d.win.bar.is_open()));
        self.click("bar-compact", (-56., 0.), "Minimal");
        self.inspect(|d| assert!(!d.win.compact));
        self.drag_from("toolkit-option-Panel width", (48., 0.), -120., 0.);
        self.inspect(|d| assert!(d.win.info_width < 350.));
        self.finish();
        self.probe.navigate(Page::OverlayPresenter, |_| ());
        self.probe
            .app
            .background_executor()
            .timer(Duration::from_millis(200))
            .await;
        self.start(Page::OverlayPresenter, "OverlayPresenter");
        for i in [1, 2, 3, 0] {
            self.click(
                &format!("overlay-ink-segment-{i}"),
                (0., 0.),
                "Replacement color",
            );
            self.inspect(|d| assert_eq!(d.win.shade, i));
        }
        self.finish();
    }
}

async fn ensure_activation(win: gpui::WindowHandle<GalleryApp>, app: &mut gpui::AsyncApp) {
    if app.update(|cx| {
        cx.update_window(*win, |_, w, _| w.is_window_active())
            .unwrap()
    }) {
        return;
    }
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
}

pub(super) async fn run(win: gpui::WindowHandle<GalleryApp>, out: &Path, app: &mut gpui::AsyncApp) {
    app.background_executor()
        .timer(Duration::from_millis(180))
        .await;
    ensure_activation(win, app).await;
    app.update(|cx| {
        if std::env::var("FLUENT_REPLAY_THEME").as_deref() == Ok("dark") {
            fluent_gpui_components::FluentTheme::set_mode(
                fluent_gpui_components::ThemeMode::Dark,
                cx,
            );
        }
        FluentAnimator::hold_reference_frame(true, cx)
    });
    let mut film = Film {
        name: "",
        frame: 0,
        probe: GalleryProbe { win, app, out },
        timeline: std::fs::File::create(out.join("events.tsv")).unwrap(),
    };
    if std::env::var("FLUENT_EXTRA_CONTROLS").as_deref() == Ok("1") {
        film.extra_controls().await;
        film.probe
            .window(|_, cx| FluentAnimator::hold_reference_frame(false, cx));
        return;
    }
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
