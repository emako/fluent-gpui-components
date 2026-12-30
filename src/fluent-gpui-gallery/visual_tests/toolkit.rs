//! Independent GPUI scenes paired with tools/toolkit-parity/reference.
//! Every sample is rendered by the public control, without reference bitmaps.
mod scenes;
use fluent_gpui_components::*;
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, size,
};
use std::path::{Path, PathBuf};

const CASES: &str = include_str!("../../../tools/toolkit-parity/cases.tsv");
const EXTRA: &str = include_str!("../../../tools/toolkit-parity/extra.tsv");
fn scene_height(name: &str) -> f32 {
    if name == "ToolkitColorPicker" {
        520.
    } else {
        360.
    }
}
struct Capture {
    host_view: ScrollViewerHandle,
    focus: gpui::FocusHandle,
    name: &'static str,
    step: usize,
    t: f32,
    input: Entity<TextInputState>,
    camera: CameraPreviewHandle,
    owl: CropSource,
}
impl Render for Capture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.fluent_theme().is_dark();
        let frame = div()
            .w(px(640.))
            .h(px(scene_height(self.name)))
            .flex()
            .items_center()
            .justify_center()
            .font_family(UI_FONT_FAMILY)
            .text_size(px(14.))
            .line_height(px(19.))
            .text_color(cx.fluent_theme().colors.text_primary)
            .bg(gpui::rgb(if dark { 0x202020 } else { 0xf3f3f3 }));
        frame.child(Centered(self.scene(dark), scene_height(self.name)))
    }
}

// XAML's Grid places an odd number of spare device pixels on the leading
// edge. Taffy otherwise places it on the trailing edge. Apply the same host
// arrangement to both GPUI versions, independently of any reference image.
struct Centered(gpui::AnyElement, f32);

impl IntoElement for Centered {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for Centered {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<gpui::ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        (self.0.request_layout(w, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        b: Bounds<gpui::Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        let scale = w.scale_factor();
        let center = |outer: f32, inner: gpui::Pixels| {
            let spare = (outer * scale).round() - (f32::from(inner) * scale).round();
            px((spare / 2.).round() / scale)
        };
        let origin = gpui::point(center(640., b.size.width), center(self.1, b.size.height));
        w.with_element_offset(origin - b.origin, |w| self.0.prepaint(w, cx));
    }
    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(w, cx);
    }
}

fn selected(env: &str, name: &str) -> bool {
    std::env::var(env)
        .ok()
        .is_none_or(|v| v.is_empty() || v.split(',').any(|s| s == name))
}
async fn render_frames(win: gpui::WindowHandle<Capture>, out: &Path, cx: &mut gpui::AsyncApp) {
    // The Windows swap chain starts at 1x1 until the first native resize.
    for _ in 0..80 {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(25))
            .await;
        let ready = cx.update(|cx| {
            cx.update_window(*win, |_, w, cx| {
                w.draw(cx).clear(cx);
                w.render_to_image().is_ok_and(|im| im.width() > 1)
            })
            .unwrap()
        });
        if ready {
            break;
        }
    }
    for (theme, mode) in [("light", ThemeMode::Light), ("dark", ThemeMode::Dark)] {
        if !selected("TOOLKIT_THEMES", theme) {
            continue;
        }
        cx.update(|cx| FluentTheme::set_mode(mode, cx));
        let cases = if std::env::var("FLUENT_EXTRA_CONTROLS").as_deref() == Ok("1") {
            EXTRA
        } else {
            CASES
        };
        for line in cases.lines() {
            let mut fields = line.split('\t');
            let name = fields.next().unwrap();
            if !selected("TOOLKIT_CASES", name) {
                continue;
            }
            let count = fields.nth(1).unwrap().parse::<usize>().unwrap();
            let folder = out.join(theme).join(name);
            std::fs::create_dir_all(&folder).unwrap();
            for step in 0..count {
                if name != "RangeMotion" && !selected("TOOLKIT_PHASES", &step.to_string()) {
                    continue;
                }
                cx.update(|cx| {
                    win.update(cx, |v, w, cx| {
                        v.name = name;
                        v.step = step;
                        v.t = step as f32 / (count - 1) as f32;
                        v.prepare(w, cx);
                        cx.notify();
                    })
                    .unwrap()
                });
                // A first pass resolves auto heights and the virtualized viewport.
                // Let async image probes and their deferred subscriptions finish.
                let mut stable = 0;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
                while stable < 4 {
                    let pending = cx.update(|cx| {
                        cx.update_window(*win, |_, w, cx| super::draw_reference_frame(w, cx))
                            .unwrap();
                        FluentImageStore::global(cx).cache_stats().pending
                    });
                    assert!(
                        std::time::Instant::now() < deadline,
                        "{name} image loading timeout"
                    );
                    if pending == 0 {
                        stable += 1;
                    } else {
                        stable = 0;
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(8))
                            .await;
                    }
                }
                let (image, scale) = cx.update(|cx| {
                    cx.update_window(*win, |_, w, _| {
                        (w.render_to_image().unwrap(), w.scale_factor())
                    })
                    .unwrap()
                });
                let (width, height) = (
                    (640. * scale).round() as u32,
                    (scene_height(name) * scale).round() as u32,
                );
                assert!(
                    image.width() >= width && image.height() >= height,
                    "viewport too small {name}: {:?} vs {width}x{height} @ {scale}",
                    image.dimensions()
                );
                let frame = image::imageops::crop_imm(&image, 0, 0, width, height).to_image();
                frame.save(folder.join(format!("{step:03}.png"))).unwrap();
            }
            println!("Captured {theme}/{name}");
        }
    }
}
pub(super) fn run(out: PathBuf) {
    let checked = std::rc::Rc::new(std::cell::RefCell::new(None));
    let result = checked.clone();
    gpui_platform::application().run(move |cx| {
        crate::init_gallery(cx);
        // Compare settled samples. Pointer and keyboard sequences run separately.
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
        let area = Bounds::centered(None, size(px(884.), px(592.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(area)),
            show: false,
            focus: false,
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Toolkit captures".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        let win = cx
            .open_window(options, |w, cx| {
                FluentTheme::set_backdrop_initial(Backdrop::None, w, cx);
                let owl = CropSource::load(FluentImageSource::from_bytes(
                    "toolkit-owl.jpg",
                    include_bytes!("../assets/Owl.jpg").as_slice(),
                ))
                .expect("bundled sample image");
                let input = cx.new(|cx| TextInputState::new("", cx));
                cx.new(|cx| Capture {
                    host_view: ScrollViewerHandle::default(),
                    focus: cx.focus_handle(),
                    name: "",
                    step: 0,
                    t: 0.,
                    input,
                    owl,
                    camera: CameraPreviewHandle::default(),
                })
            })
            .unwrap();
        let result = result.clone();
        let out = out.clone();
        cx.spawn(async move |cx| {
            let status = super::check_async_render(render_frames(win, &out, cx)).await;
            result.replace(Some(status));
            cx.update(|cx| {
                let _ = cx.update_window(*win, |_, w, _| w.remove_window());
                cx.quit();
            });
        })
        .detach();
    });
    if let Err(e) = checked.take().expect("render task did not complete") {
        std::panic::resume_unwind(e)
    }
}
