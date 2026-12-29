use super::*;
use std::{path::PathBuf, sync::OnceLock};

const RATIOS: [(&str, f32); 6] = [
    ("Custom", 0.),
    ("Square", 1.),
    ("Landscape (16:9)", 16. / 9.),
    ("Portrait (9:16)", 9. / 16.),
    ("4:3", 4. / 3.),
    ("3:2", 1.5),
];

#[derive(Default)]
pub(super) struct CropDemo {
    state: Option<CropState>,
    ratio: usize,
    corners: bool,
    message: String,
    pending: bool,
}
impl CropDemo {
    fn initial() -> CropState {
        static OWL: OnceLock<CropSource> = OnceLock::new();
        let source = OWL.get_or_init(|| {
            CropSource::load(FluentImageSource::from_bytes(
                "toolkit-owl.jpg",
                include_bytes!("../../assets/Owl.jpg").as_slice(),
            ))
            .expect("bundled owl JPEG")
        });
        CropState::new(source.clone()).expect("bundled owl fits the minimum crop")
    }
    fn model(&self) -> CropState {
        self.state.clone().unwrap_or_else(Self::initial)
    }
    fn edit(&mut self) -> &mut CropState {
        self.message.clear();
        self.state.get_or_insert_with(Self::initial)
    }
}
fn finish(
    owner: gpui::WeakEntity<GalleryApp>,
    cx: &mut gpui::AsyncApp,
    result: Result<Option<CropSource>, String>,
) {
    let _ = owner.update(cx, move |app, cx| {
        let demo = &mut app.toolkit.crop;
        demo.pending = false;
        match result {
            Ok(Some(image)) => {
                if let Err(e) = demo.edit().replace_source(image) {
                    demo.message = e.to_string();
                }
            }
            Ok(None) => demo.message = "Saved cropped image".into(),
            Err(e) => demo.message = e,
        }
        cx.notify();
    });
}
fn begin(owner: &Entity<GalleryApp>, cx: &mut gpui::App) {
    owner.update(cx, |app, cx| {
        app.toolkit.crop.pending = true;
        app.toolkit.crop.message.clear();
        cx.notify();
    });
}
fn encode_file(model: CropState, path: PathBuf) -> Result<Option<CropSource>, String> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = match extension.as_str() {
        "jpg" | "jpeg" => CropFileFormat::Jpeg,
        "png" | "" => CropFileFormat::Png,
        "gif" => CropFileFormat::Gif,
        "bmp" => CropFileFormat::Bmp,
        "tif" | "tiff" => CropFileFormat::Tiff,
        _ => return Err("Choose a PNG, JPEG, BMP, GIF or TIFF extension.".into()),
    };
    let path = if extension.is_empty() {
        path.with_extension("png")
    } else {
        path
    };
    let bytes = model.encode(format, false).map_err(|e| e.to_string())?;
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    Ok(None)
}

pub(crate) fn render(app: &GalleryApp, w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let demo = &app.toolkit.crop;
    let model = demo.model();
    let shape = model.constraints().shape;
    let region = model.cropped_region();
    let owner = cx.entity().clone();
    let available = f32::from(w.viewport_size().width);
    let side = if available < 720. {
        (available - 122.).clamp(200., 520.)
    } else {
        (available - 400.).clamp(280., 520.)
    };
    let editor = model
        .view("crop-image")
        .size(side, side)
        .padding(80f32.min(side * 0.16))
        .thumb_placement(if demo.corners {
            ThumbPlacement::Corners
        } else {
            ThumbPlacement::All
        })
        .on_change(move |r, _, cx| {
            owner.update(cx, |app, cx| {
                let _ = app.toolkit.crop.edit().try_set_cropped_region(r);
                cx.notify();
            })
        });
    let ratio = cx.entity().clone();
    let placement = ratio.clone();
    let toggle = ratio.clone();
    let options = div()
        .flex()
        .flex_col()
        .w(px(216.))
        .gap(px(14.))
        .child(
            headered_content_control(
                "Thumb placement",
                combo_box("crop-thumbs", ["All", "Corners"])
                    .width(216.)
                    .enabled(shape == CropShape::Rectangle)
                    .selected(Some(demo.corners as usize))
                    .on_select(move |i, _, cx| {
                        placement.update(cx, |a, cx| {
                            a.toolkit.crop.corners = i == 1;
                            cx.notify()
                        })
                    }),
            )
            .spacing(6.),
        )
        .child(
            headered_content_control(
                "Crop shape",
                combo_box("crop-shape", ["Rectangular", "Circular"])
                    .width(216.)
                    .selected(Some((shape == CropShape::Circle) as usize))
                    .on_select(move |i, _, cx| {
                        toggle.update(cx, |a, cx| {
                            let demo = &mut a.toolkit.crop;
                            let state = demo.edit();
                            if let Err(e) = state.set_constraints(CropConstraints {
                                shape: if i == 1 {
                                    CropShape::Circle
                                } else {
                                    CropShape::Rectangle
                                },
                                ..state.constraints()
                            }) {
                                demo.message = e.to_string();
                            }
                            cx.notify()
                        })
                    }),
            )
            .spacing(6.),
        )
        .child(
            headered_content_control(
                "Aspect ratio",
                combo_box("crop-ratio", RATIOS.map(|v| v.0))
                    .width(216.)
                    .selected(Some(demo.ratio))
                    .enabled(shape == CropShape::Rectangle)
                    .on_select(move |i, _, cx| {
                        ratio.update(cx, |a, cx| {
                            let demo = &mut a.toolkit.crop;
                            let state = demo.edit();
                            match state.set_constraints(CropConstraints {
                                aspect_ratio: (i > 0).then_some(RATIOS[i].1),
                                ..state.constraints()
                            }) {
                                Ok(()) => demo.ratio = i,
                                Err(e) => demo.message = e.to_string(),
                            }
                            cx.notify()
                        })
                    }),
            )
            .spacing(6.),
        )
        .child(
            fluent_text(format!("{:.0} × {:.0} px", region.width, region.height))
                .style(TypeStyle::BodyStrong),
        )
        .child(fluent_text(format!("X {:.0}    Y {:.0}", region.x, region.y)).secondary());
    let picker = cx.entity().clone();
    let save = picker.clone();
    let reset = picker.clone();
    let actions = div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .items_center()
        .child(
            button("pick-crop-source", "Pick image")
                .accent()
                .enabled(!demo.pending)
                .on_click(move |_, cx| {
                    let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
                        files: true,
                        directories: false,
                        multiple: false,
                        prompt: Some("Pick image".into()),
                    });
                    begin(&picker, cx);
                    let bg = cx.background_executor().clone();
                    let owner = picker.downgrade();
                    cx.spawn(async move |cx| {
                        let result = match receiver.await {
                            Ok(Ok(Some(paths))) if !paths.is_empty() => {
                                let path = paths[0].clone();
                                bg.spawn(async move {
                                    CropSource::load(path).map(Some).map_err(|e| e.to_string())
                                })
                                .await
                            }
                            Ok(Err(e)) => Err(e.to_string()),
                            _ => Err(String::new()),
                        };
                        finish(owner, cx, result);
                    })
                    .detach();
                }),
        )
        .child(
            button("save-crop", "Save")
                .accent()
                .enabled(!demo.pending)
                .on_click(move |_, cx| {
                    let directory = std::env::var_os("USERPROFILE")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let receiver = cx.prompt_for_new_path(&directory, Some("Cropped_Image.png"));
                    let model = model.clone();
                    let bg = cx.background_executor().clone();
                    let owner = save.downgrade();
                    begin(&save, cx);
                    cx.spawn(async move |cx| {
                        let result = match receiver.await {
                            Ok(Ok(Some(path))) => {
                                bg.spawn(async move { encode_file(model, path) }).await
                            }
                            Ok(Err(e)) => Err(e.to_string()),
                            _ => Err(String::new()),
                        };
                        finish(owner, cx, result);
                    })
                    .detach();
                }),
        )
        .child(button("crop-reset", "Reset").on_click(move |_, cx| {
            reset.update(cx, |a, cx| {
                a.toolkit.crop.edit().reset();
                cx.notify()
            })
        }));
    let content = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .w_full()
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(24.))
                .items_start()
                .child(editor)
                .child(options),
        )
        .child(actions)
        .children(
            (!demo.message.is_empty()).then(|| fluent_text(demo.message.clone()).secondary()),
        );
    page("ImageCropper","Drag a handle to crop, drag the picture to pan, or use the arrow keys on a focused handle. Save to a new file name.")
        .child(example_section("Crop a picture",content,None)).into_any_element()
}
