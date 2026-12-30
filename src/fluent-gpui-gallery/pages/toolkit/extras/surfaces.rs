use super::*;
use gpui::{Pixels, Point, point};

pub(crate) struct SurfaceDemo {
    pub selected: usize,
    pub labels: Vec<&'static str>,
    pub center: Point<Pixels>,
    pub phase: f32,
    pub scroll: ScrollViewerHandle,
}
impl Default for SurfaceDemo {
    fn default() -> Self {
        Self {
            selected: 0,
            labels: vec!["Design", "Photos", "Music"],
            center: point(px(112.), px(80.)),
            phase: 0.,
            scroll: Default::default(),
        }
    }
}
pub(crate) fn presenters(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.surface;
    let owner = cx.entity();
    let list = list_view_custom("revealed", 4, |i, state| {
        let label = [
            "Recent projects",
            "Shared documents",
            "Favorites",
            "Archive",
        ][i];
        let row = list_view_item_presenter(("project", i), state, label).height(48.);
        if i == 0 {
            row.into_any_element()
        } else {
            row.reveal().into_any_element()
        }
    })
    .item_height(48.)
    .height(192.)
    .selected(Some(d.selected))
    .on_select(move |index, _, cx| {
        if let Some(i) = index {
            owner.update(cx, |a, cx| {
                a.toolkit.extra.surface.selected = i;
                cx.notify()
            })
        }
    });
    let group = group_item(anchored("presenter-list", 380., 192., list))
        .header(fluent_text("Projects").style(TypeStyle::BodyStrong))
        .gap(px(8.));
    let samples = div()
        .grid()
        .grid_cols(2)
        .grid_rows(2)
        .gap(px(8.))
        .w(px(152.))
        .h(px(152.))
        .children((0..4).map(|i| {
            let state = ListItemState {
                selected: i == d.selected,
                ..Default::default()
            };
            grid_view_item_presenter(i, state, tile(i, (i + 1).to_string()))
        }));
    let next = d.scroll.clone();
    let first = d.scroll.clone();
    let scroll = scroll_content_presenter("project-scroll", d.scroll.clone())
        .height(108.)
        .content(div().flex().flex_col().children((0..14).map(|i| {
            tile(i, format!("Document {}", i + 1))
                .h(px(36.))
                .flex_none()
        })));
    let pager = row()
        .child(div().w(px(308.)).child(scroll))
        .child(anchored(
            "project-page",
            110.,
            32.,
            button("next-documents", "Next page").on_click(move |w, _| next.page_down(w)),
        ))
        .child(
            button("first-documents", "First")
                .on_click(move |w, _| first.scroll_to_vertical_offset(0., w)),
        );
    let desc = "Select a row to highlight its tile. The last three rows add a pointer highlight.";
    page("Item presenters", desc)
        .child(example_section(
            "GroupItem, ListViewItemPresenter and GridViewItemPresenter",
            row().child(group).child(samples),
            None,
        ))
        .child(example_section("ScrollContentPresenter", pager, None))
        .into_any_element()
}
pub(crate) fn parts(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.surface;
    let owner = cx.entity();
    let reset = owner.clone();
    let grip = image_cropper_thumb("thumb-center")
        .x(d.center.x.into())
        .y(d.center.y.into())
        .on_move(move |position, _, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.extra.surface.center = point(
                    position.x.clamp(px(12.), px(448.)),
                    position.y.clamp(px(12.), px(160.)),
                );
                cx.notify()
            })
        });
    let crop = div()
        .relative()
        .size_full()
        .rounded(px(4.))
        .bg(rgb(0x456989))
        .child(
            div()
                .absolute()
                .left(d.center.x)
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(gpui::white().opacity(0.3)),
        )
        .child(
            div()
                .absolute()
                .top(d.center.y)
                .left_0()
                .right_0()
                .h(px(1.))
                .bg(gpui::white().opacity(0.3)),
        )
        .child(grip);
    let tags = div()
        .flex()
        .gap(px(8.))
        .children(d.labels.iter().enumerate().map(|(i, &label)| {
            let remove = cx.entity();
            let clear = remove.clone();
            let tag = tokenizing_text_box_item(label, label)
                .selected(i == 0)
                .on_clear_clicked(move |_, cx| {
                    remove.update(cx, |a, cx| {
                        a.toolkit.extra.surface.labels.retain(|s| *s != label);
                        cx.notify()
                    })
                })
                .on_clear_all_action(move |_, cx| {
                    clear.update(cx, |a, cx| {
                        a.toolkit.extra.surface.labels.clear();
                        cx.notify()
                    })
                });
            let width = if label == "Music" { 80. } else { 86. };
            anchored(label, width, 30., tag)
        }));
    let panel = flyout_presenter(div().flex().items_center().gap(px(16.)).child(tags).child(
        button("reset-tags", "Restore").on_click(move |_, cx| {
            reset.update(cx, |a, cx| {
                a.toolkit.extra.surface.labels = SurfaceDemo::default().labels;
                cx.notify()
            })
        }),
    ))
    .is_default_shadow_enabled(false);
    let output = format!(
        "X   {:.0}     Y   {:.0}",
        f32::from(d.center.x),
        f32::from(d.center.y)
    );
    page(
        "Toolkit parts",
        "Drag the handle or use the arrow keys. Remove one tag or press Delete to clear the set.",
    )
    .child(example_section(
        "ImageCropperThumb",
        anchored("crop-surface", 460., 172., crop),
        Some(output),
    ))
    .child(example_section(
        "TokenizingTextBoxItem inside FlyoutPresenter",
        panel,
        None,
    ))
    .into_any_element()
}

// A deterministic BGRA producer. The same surface path accepts frames from
// a worker thread. No image files, video or graphics device are required.
fn pixels(phase: f32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(480 * 192 * 4);
    for i in 0..192 {
        for j in 0..480 {
            let x = j as f32 / 480.;
            let y = i as f32 / 192.;
            let v = (x * 7. + phase * std::f32::consts::TAU).sin();
            let first = 0.44 + 0.18 * v;
            let second = 0.68 + 0.19 * (x * 5. - phase * 5.).cos();
            let rgb = if y > second {
                [9, 47, 87]
            } else if y > first {
                [12, 119, 154]
            } else if (x - 0.24 - 0.5 * phase).powi(2) + (0.4 * (y - 0.33 + 0.14 * phase)).powi(2)
                < 0.0025
            {
                [255, 229, 150]
            } else {
                [104 + (110. * y) as u8, 183 + (59. * y) as u8, 224]
            };
            pixels.extend_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
        }
    }
    pixels
}
pub(crate) fn frames(app: &GalleryApp, w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let t = app.toolkit.extra.surface.phase;
    let session = w.use_keyed_state("scene-buffers", cx, |_, _| {
        (
            std::cell::Cell::new(-1.),
            SwapChainPanelHandle::default(),
            SwapChainPanelHandle::default(),
        )
    });
    let (prev, a, b) = session.read(cx);
    if prev.replace(t) != t {
        a.source().present_bgra(480, 192, pixels(t));
        b.source().present_bgra(480, 192, pixels(1. - t));
    }
    let overlay = div()
        .size_full()
        .flex()
        .items_end()
        .p(px(16.))
        .child(fluent_text("Coastal light").size(22.).color(gpui::white()));
    let fg = swap_chain_panel("software", a.clone())
        .w(px(480.))
        .h(px(192.))
        .rounded(px(8.))
        .child(overlay);
    let bg = div()
        .w(px(260.))
        .h(px(104.))
        .child(swap_chain_background_panel("background", b.clone()));
    let scale = format!("Composition scale   {:.2}×", a.composition_scale_x());
    let desc = "Drag the slider to submit BGRA frames. This example uses GPUI textures and a software producer.";
    page("SwapChainPanel", desc)
        .child(setting(cx, "Frame position", t, 0., 1., 0.01, |d, v| {
            d.extra.surface.phase = v
        }))
        .child(example_section(
            "SwapChainPanel with a text overlay",
            fg,
            Some(scale),
        ))
        .child(example_section("SwapChainBackgroundPanel", bg, None))
        .into_any_element()
}
