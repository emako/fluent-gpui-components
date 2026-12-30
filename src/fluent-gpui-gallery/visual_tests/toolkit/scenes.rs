mod extra;
use super::*;
use gpui::{AnyElement, Div, rgb};
const PALETTE: [u32; 6] = [0xc7e5ff, 0xc3efda, 0xffd6c2, 0xded2fc, 0xffedb9, 0xc2edf2];
use std::sync::LazyLock;
static INPUT: LazyLock<serde_json::Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../tools/toolkit-parity/inputs.json")).unwrap()
});
fn value(key: &str, i: usize) -> usize {
    INPUT[key][i].as_u64().unwrap() as usize
}
fn string(key: &str, i: usize) -> &'static str {
    INPUT[key][i].as_str().unwrap()
}
fn count(key: &str) -> usize {
    INPUT[key].as_array().unwrap().len()
}
fn span(t: f32, a: f32, b: f32) -> f32 {
    a + (t * (b - a)).round()
}
fn tile(i: usize, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .size_full()
        .rounded(px(4.))
        .bg(rgb(PALETTE[i % 6]))
        .flex()
        .items_center()
        .justify_center()
        .child(fluent_text(text).color(rgb(0x192b3a).into()))
}
fn number(i: usize) -> Div {
    tile(i, (i + 1).to_string())
}
fn host(w: f32, h: f32) -> Div {
    div().flex_none().w(px(w)).h(px(h))
}
impl Capture {
    pub(super) fn prepare(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.prepare_extra(w, cx);
        if self.name == "ItemsRepeaterScrollHost" {
            self.host_view.scroll_to_vertical_offset(self.t * 360., w)
        }
        if self.name == "FocusTracker" {
            w.focus(&self.focus, cx)
        }
        let i = self.step;
        let text = match self.name {
            "TokenizingTextBox" if i == 3 => "Att",
            "RichSuggestBox" => string("comments", i),
            _ => "",
        };
        self.input.update(cx, |s, cx| {
            if self.name == "RichSuggestBox" && i >= 6 {
                let mut doc = RichSuggestDocument::default();
                doc.push_text("Review with ");
                doc.push_token(RichSuggestion::new('@', "user-1", "Alex Chen"));
                doc.push_text(" ");
                if i >= 7 {
                    doc.push_token(RichSuggestion::new('#', "topic-1", "Design"));
                }
                s.load_suggest_document(doc, cx).unwrap();
            } else {
                s.set_text_silent(text, cx);
            }
        });
        let sizer = match self.name {
            "GridSplitter" => Some("grip"),
            "ContentSizer" => Some("grip-h"),
            "PropertySizer" => Some("grip-p"),
            _ => None,
        };
        if let Some(id) = sizer {
            let key = anim_key(&id.into());
            FluentAnimator::set_hovered(key, matches!(i, 1 | 22), w, cx);
            FluentAnimator::set_pressed(key, (2..22).contains(&i), w, cx);
        }
        if self.name == "CameraPreview" {
            let sink = self.camera.start(w);
            assert!(sink.submit(480, 270, crate::pages::camera::signal(self.t)));
        }
    }

    pub(super) fn scene(&self, dark: bool) -> AnyElement {
        let (i, t) = (self.step, self.t);
        match self.name {
            "" => div().into_any_element(),
            "UniformGrid" => uniform_grid()
                .w(px(536.))
                .h(px(240.))
                .columns(value("columns", i))
                .spacing(6.)
                .first_column(i % 3)
                .orientation(if i >= 5 {
                    PanelOrientation::Vertical
                } else {
                    PanelOrientation::Horizontal
                })
                .cell_span(1, 1, 1, 2, number(0))
                .children((1..11).map(number))
                .into_any_element(),
            "DockPanel" => dock_panel()
                .w(px(544.))
                .h(px(240.))
                .spacing(6.)
                .dock_sized(Dock::Top, span(t, 42., 76.), tile(0, "Top"))
                .dock_sized(Dock::Left, span(t, 80., 200.), tile(1, "Left"))
                .dock_sized(Dock::Bottom, 44., tile(2, "Bottom"))
                .dock_sized(Dock::Right, 78., tile(3, "Right"))
                .child(tile(4, "Content"))
                .into_any_element(),
            "GridSplitter" | "ContentSizer" | "PropertySizer" => self.resize(),
            "RadialGauge" => radial_gauge("gauge", span(t, 0., 240.))
                .size(280.)
                .range(0., 240.)
                .unit("km/h")
                .angles(-150., 150.)
                .tick_spacing(15.)
                .needle(GaugeNeedle {
                    width: 4.,
                    length: 60.,
                    ..Default::default()
                })
                .into_any_element(),
            "TokenizingTextBox" => {
                let items = (0..value("tokenCounts", i)).map(|k| string("tokenNames", k));
                div()
                    .w(px(520.))
                    .child(
                        tokenizing_text_box("actions", self.input.clone())
                            .header("Start typing and select up to 5 actions")
                            .query_icon("Search")
                            .tokens(items)
                            .maximum_tokens(5)
                            .delimiters(",")
                            .placeholder("Add actions")
                            .enabled(i != 8),
                    )
                    .into_any_element()
            }
            "RichSuggestBox" => div()
                .w(px(504.))
                .child(
                    rich_suggest_box("rich", self.input.clone())
                        .header("Review comment")
                        .description("Use @ for people and # for topics")
                        .prefixes("@#")
                        .placeholder("Write a comment")
                        .enabled(i != 8),
                )
                .into_any_element(),
            "TabbedCommandBar" => self.ribbon(),
            "ImageCropper" => {
                let r = |n: usize| INPUT["crop"][i][n].as_f64().unwrap() as f32;
                let region = CropRegion {
                    x: r(0),
                    y: r(1),
                    width: r(2),
                    height: r(3),
                };
                image_cropper("owl", self.owl.clone(), region)
                    .size(336., 336.)
                    .padding(44.)
                    .aspect_ratio(if i == 6 || i == 7 {
                        region.width / region.height
                    } else {
                        0.
                    })
                    .thumb_placement(if i == 7 {
                        ThumbPlacement::Corners
                    } else {
                        ThumbPlacement::All
                    })
                    .shape(if i >= 8 {
                        CropShape::Circle
                    } else {
                        CropShape::Rectangle
                    })
                    .into_any_element()
            }
            "CameraPreview" => host(480., 270.)
                .child(camera_preview("signal", self.camera.clone()).height(270.))
                .into_any_element(),
            "ConstrainedBox" => constrained_box(tile(0, "16 × 9"))
                .w(px(520.))
                .h(px(272.))
                .scale(0.4 + t * 0.6, 1.)
                .multiples(8., 4.)
                .aspect_ratio(16. / 9.)
                .bg(rgb(if dark { 0x303030 } else { 0xe5e5e5 }))
                .into_any_element(),
            "StaggeredPanel" => host(span(1. - t, 364., 560.), 272.)
                .child(
                    staggered_panel()
                        .desired_column_width(112.)
                        .spacing(8.)
                        .children(
                            (0..count("heights"))
                                .map(|k| number(k).h(px(value("heights", k) as f32))),
                        ),
                )
                .into_any_element(),
            "StaggeredLayout" | "WrapLayout" => {
                let wrap = self.name == "WrapLayout";
                let layout = if wrap {
                    RepeaterLayout::from(
                        WrapLayout::new(|j| (value("widths", j) as f32, 42.)).spacing(8.),
                    )
                } else {
                    StaggeredLayout::new(|j, _| value("heights", j) as f32)
                        .items_stretch(if i < 12 {
                            StaggeredLayoutItemsStretch::None
                        } else {
                            StaggeredLayoutItemsStretch::Fill
                        })
                        .desired_column_width(112.)
                        .spacing(8.)
                        .into()
                };
                host(span(1. - t, 364., 560.), 272.)
                    .child(
                        items_repeater(
                            self.name,
                            if wrap {
                                count("widths")
                            } else {
                                count("heights")
                            },
                            number,
                        )
                        .layout(layout)
                        .height(272.),
                    )
                    .into_any_element()
            }
            "HeaderedContentControl" => headered_content_control(
                fluent_text("Preview"),
                host(320., 64. + (i % 4) as f32 * 26.).child(tile(0, "Content")),
            )
            .orientation(if i < 4 {
                PanelOrientation::Vertical
            } else {
                PanelOrientation::Horizontal
            })
            .into_any_element(),
            "HeaderedItemsControl" => div()
                .w(px(320.))
                .child(
                    headered_items_control("Recent files")
                        .items_source(1..=2 + i, |k| format!("Document {k}.md"))
                        .footer("All changes saved"),
                )
                .into_any_element(),
            "HeaderedTreeView" => {
                let children = ["Overview.md", "Presentation.pdf", "Notes.txt"]
                    .map(TreeNode::new)
                    .to_vec();
                let nodes = vec![
                    TreeNode::new("Documents")
                        .children(children)
                        .expanded(i > 0 && i < 5),
                    TreeNode::new("Pictures"),
                    TreeNode::new("Music"),
                ];
                let tree = tree_view("files", nodes)
                    .height(234.)
                    .selected_path((2..=4).contains(&i).then(|| vec![0, i - 2]));
                headered_tree_view("Folders", tree)
                    .viewport_height(272.)
                    .w(px(360.))
                    .footer("Project files")
                    .into_any_element()
            }
            "MetadataControl" => {
                let entries = ["Project", "Design", "Shared", "Review", "December"]
                    .into_iter()
                    .take(2 + if i < 4 { i } else { 6 - i })
                    .map(|label| {
                        let item = MetadataItem::new(label);
                        if label == "Shared" {
                            item.on_click(|_, _| {})
                        } else {
                            item
                        }
                    });
                metadata_control("meta", entries)
                    .separator(if i >= 4 { " / " } else { " • " })
                    .into_any_element()
            }
            "LayoutTransformControl" => layout_transform_control(180., 42., move |l| {
                l.surface().background(rgb(PALETTE[0]).into(), 4.).text(
                    "Layout Fixed Size.",
                    14.,
                    12.,
                    rgb(0x192b3a).into(),
                )
            })
            .rotate(span(t, -55., 55.))
            .scale(1.15, 1.15)
            .skew(-10., 0.)
            .into_any_element(),
            "SwitchPresenter" => switch_presenter(string("states", i))
                .case("file", || host(292., 96.).child(tile(0, "Files")))
                .case("edit", || host(372., 136.).child(tile(1, "Review")))
                .default_case(|| host(260., 70.).child(tile(2, "No recent activity")))
                .into_any_element(),
            _ => self.extra(),
        }
    }

    fn resize(&self) -> AnyElement {
        let panel = grid().w(px(520.)).h(px(200.));
        if self.name == "ContentSizer" {
            let h = span(self.t, 52., 140.);
            return panel
                .rows([h, 12., 188. - h])
                .cell(0, 0, tile(0, "Preview"))
                .cell(1, 0, content_sizer("grip-h", h).axis(ResizeAxis::Height))
                .cell(2, 0, tile(1, "Notes"))
                .into_any_element();
        }
        if self.name == "PropertySizer" {
            let value = span(self.t, 20., 100.);
            return div()
                .flex()
                .h(px(144.))
                .items_center()
                .gap(px(10.))
                .child(tile(0, "Opacity").w(px(260.)).opacity(value / 100.))
                .child(property_sizer("grip-p", value.into()).range(0., 100.))
                .child(
                    div()
                        .w(px(54.))
                        .font_features(fluent_gpui_components::typography::winui_text_features())
                        .child(format!("{value:.0}%")),
                )
                .into_any_element();
        }
        let n = span(self.t, 124., 352.);
        let grip = GridSplitter::new("grip");
        panel
            .columns([n, 12., 508. - n])
            .cell(0, 0, tile(0, "Folders"))
            .column_splitter(1, grip)
            .cell(0, 2, tile(1, "Files"))
            .into_any_element()
    }
    fn ribbon(&self) -> AnyElement {
        let mut tabs = Vec::new();
        let mut tab = |title: &'static str, items: &[(&'static str, &'static str)]| {
            let commands = items
                .iter()
                .map(|&(name, icon)| CommandBarItem::button(name, icon))
                .collect();
            tabs.push(
                TabbedCommandBarItem::new(
                    title,
                    command_bar(title, commands).label_position(CommandBarLabelPosition::Right),
                )
                .contextual(title == "Picture Format"),
            );
        };
        tab(
            "Home",
            &[
                ("Undo", "Undo"),
                ("Redo", "Redo"),
                ("Paste", "Paste"),
                ("Copy", "Copy"),
            ],
        );
        tab(
            "Insert",
            &[("Pictures", "Image"), ("Link", "Link"), ("Add", "Add")],
        );
        tab("View", &[("Zoom in", "ZoomIn"), ("Zoom out", "ZoomOut")]);
        if self.step >= 3 {
            tab(
                "Picture Format",
                &[("Crop", "crop"), ("Rotate", "arrow_rotate_clockwise")],
            );
        }
        div()
            .w(px(600.))
            .child(tabbed_command_bar("tabs", tabs, value("tabs", self.step)))
            .into_any_element()
    }
}
