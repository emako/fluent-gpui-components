use fluent_gpui_components::*;
use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div};
use std::{
    cell::{Cell, RefCell},
    io::Cursor,
    rc::Rc,
};
#[test]
fn image_completion_and_failure_arrive_once_per_source_and_allow_view_updates() {
    struct View {
        bad: Rc<Cell<bool>>,
        log: Rc<RefCell<Vec<String>>>,
        png: FluentImageSource,
        updates: usize,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let source = if self.bad.get() {
                FluentImageSource::from_bytes("bad.png", b"not an image".to_vec())
            } else {
                self.png.clone()
            };
            let owner = cx.entity().clone();
            let fail = owner.clone();
            div().child(
                fluent_image(source)
                    .id("test-image")
                    .size(88., 60.)
                    .stretch(ImageStretch::UniformToFill)
                    .nine_grid(1., 1., 1., 1.)
                    .on_opened(move |_, cx| {
                        owner.update(cx, |v, cx| {
                            v.updates += 1;
                            v.log.borrow_mut().push("opened".to_string());
                            cx.notify()
                        })
                    })
                    .on_image_failed(move |source, _, cx| {
                        fail.update(cx, |v, cx| {
                            v.updates += 1;
                            v.log.borrow_mut().push(source.cache_key());
                            cx.notify()
                        })
                    }),
            )
        }
    }
    let mut png = Cursor::new(vec![]);
    image::RgbaImage::from_pixel(8, 8, image::Rgba([34, 75, 180, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = FluentImageSource::from_bytes("ok.png", png.into_inner());
    let mut app = TestAppContext::single();
    app.update(init);
    let bad = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View {
        bad: bad.clone(),
        log: log.clone(),
        png,
        updates: 0,
    });
    for value in [false, true, false] {
        bad.set(value);
        for _ in 0..3 {
            cx.update(|w, _| w.refresh());
            cx.run_until_parked();
        }
    }
    assert_eq!(*log.borrow(), ["opened", "bytes:bad.png", "opened"]);
}
#[test]
fn rtl_icon_and_switchable_animated_source_share_fluent_fonts_without_changing_the_binding() {
    struct View(Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let direction = if self.0.get() {
                FlowDirection::Rtl
            } else {
                FlowDirection::Ltr
            };
            div()
                .flex()
                .child(
                    font_icon("Back")
                        .flow_direction(direction)
                        .color(gpui::blue()),
                )
                .child(
                    animated_icon("arrow", AnimatedIconSource::Back)
                        .flow_direction(direction)
                        .mirrored_when_right_to_left(true)
                        .fallback_icon_source("Back")
                        .checked(self.0.get())
                        .color(gpui::red()),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let rtl = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| View(rtl.clone()));
    let initial = font_icon("Back").resolved_glyph();
    rtl.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_ne!(
        initial,
        font_icon("Back")
            .flow_direction(FlowDirection::Rtl)
            .mirror_rtl(true)
            .resolved_glyph()
    );
}

#[test]
fn a_casting_source_streams_original_encoded_bytes_and_reports_the_media_type() {
    use std::io::Read;
    let mut bytes = Cursor::new(vec![]);
    image::RgbaImage::from_pixel(3, 5, image::Rgba([21, 31, 41, 200]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let bytes = bytes.into_inner();
    let picture =
        fluent_image(FluentImageSource::from_bytes("no-extension", bytes.clone())).size(20., 20.);
    let stream = picture.get_as_casting_source().unwrap();
    assert_eq!(stream.mime_type(), Some("image/png"));
    for _ in 0..2 {
        let mut read = Vec::new();
        stream.open().unwrap().read_to_end(&mut read).unwrap();
        assert_eq!(read, bytes);
    }
    let unavailable = fluent_image(FluentImageSource::from_path(
        "missing-asset-for-casting.png",
    ))
    .get_as_casting_source()
    .unwrap();
    assert!(unavailable.open().is_err());
}

#[test]
fn image_and_text_masks_are_reusable_and_keep_the_source_layout() {
    type Log = Rc<RefCell<Vec<gpui::Bounds<gpui::Pixels>>>>;
    struct View(FluentImageSource, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let image = fluent_image(self.0.clone()).size(32., 40.);
            let label = fluent_text("Masked 上海")
                .size(14.)
                .inline(0..6, TextFormat::default().bold().color(gpui::blue()));
            let m = image.get_alpha_mask();
            let t = label.get_alpha_mask();
            let log = self.1.clone();
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(image)
                .child(m.tint(gpui::red()))
                .child(m.tint(gpui::blue()))
                .child(label)
                .child(t.tint(gpui::red()))
                .child(t.tint(gpui::blue()))
                .on_children_prepainted(move |bounds, _, _| {
                    log.replace(bounds);
                })
        }
    }
    let mut bytes = Cursor::new(vec![]);
    image::RgbaImage::from_pixel(5, 5, image::Rgba([0, 0, 0, 170]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let picture = FluentImageSource::from_bytes("icon", bytes.into_inner());
    let log = Log::default();
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View(picture, log.clone()));
    cx.run_until_parked();
    let frames = log.borrow();
    assert_eq!(frames.len(), 6);
    for group in frames.chunks(3) {
        assert!(group[0].size.width > gpui::px(0.));
        assert_eq!(group[0].size, group[1].size);
        assert_eq!(group[1].size, group[2].size);
    }
}

#[test]
fn source_elements_share_only_the_description_and_path_geometry_uses_a_real_viewbox() {
    let shape = path_icon("M2 2h16v16H2z M5 5 Q8 2 12 5 T15 15 A4 4 0 0 1 5 5z").unwrap();
    assert!(path_icon("").is_err());
    assert!(path_icon("Z").is_err());
    assert!(path_icon("M0,0 L2").is_err());
    assert!(path_icon("M0 0 L0 5").is_err());
    assert!(path_icon("M0 0 L10 10 <image>").is_err());
    let square = path_icon("M1 2 h10v10H1Z").unwrap();
    assert_eq!(square.view_box(), [1., 2., 10., 10.]);
    let icon = IconSource::from(shape);
    let before = icon.clone();
    struct View(IconSource);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let small = self.0.create_icon_element().size(16.).color(gpui::blue());
            let large = self.0.create_icon_element().size(40.).color(gpui::red());
            div()
                .flex()
                .items_start()
                .child(small)
                .child(large)
                .child(
                    symbol_icon("Back")
                        .mirror_rtl(true)
                        .flow_direction(FlowDirection::Rtl),
                )
                .child(button("shape", "Path").icon_source(self.0.clone()))
                .on_children_prepainted(|b, _, _| {
                    assert_eq!(b[0].size.width, gpui::px(16.));
                    assert_eq!(b[1].size.height, gpui::px(40.));
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View(icon));
    cx.run_until_parked();
    assert_eq!(before.create_icon_element().requested_size(), 20.);
}
#[test]
fn bitmap_icons_are_monochrome_by_default_and_image_icons_retain_color() {
    let src = FluentImageSource::from_bytes("photo", b"example".to_vec());
    assert!(bitmap_icon(src.clone()).is_monochrome());
    assert!(
        !bitmap_icon(src.clone())
            .show_as_monochrome(false)
            .is_monochrome()
    );
    assert_eq!(image_icon(src.clone()).image_source(), &src);
}
