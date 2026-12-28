use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::*;
use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Window, div, px,
};

pub struct ToolkitDemo {
    gauge: f32,
    property: f64,
    tab: usize,
    command: String,
    details: bool,
    draft: Entity<TextInputState>,
    masonry: StaggeredLayout,
    wrap: WrapLayout,
    region: Option<CropRegion>,
    shape: CropShape,
}
impl ToolkitDemo {
    pub fn new(cx: &mut Context<GalleryApp>) -> Self {
        Self {
            gauge: 68.,
            property: 0.6,
            tab: 0,
            command: "Choose a command".into(),
            details: false,
            draft: cx.new(|cx| TextInputState::new("Review with ", cx)),
            masonry: StaggeredLayout::new(|i, _| [68., 96., 48., 78., 56.][i % 5])
                .desired_column_width(120.)
                .spacing(6.),
            wrap: WrapLayout::new(|i| ([90., 126., 102., 78.][i % 4], 36.)).spacing(6.),
            region: None,
            shape: CropShape::Rectangle,
        }
    }
}
fn page(title: &str, desc: &str) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(page_header(title, desc))
}
pub fn headers(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let owner = cx.entity().clone();
    let colors = cx.fluent_theme().colors.clone();
    let info = metadata_control(
        "project-meta",
        [
            MetadataItem::new("Design team"),
            MetadataItem::new("3 files"),
            MetadataItem::new(if app.toolkit.details {
                "Hide details"
            } else {
                "Show details"
            })
            .on_click(move |_, cx| {
                owner.update(cx, |a, cx| {
                    a.toolkit.details = !a.toolkit.details;
                    cx.notify()
                })
            }),
        ],
    );
    let title = headered_content_control(
        fluent_text("Release notes").style(TypeStyle::Subtitle),
        info,
    );
    let files = headered_items_control(fluent_text("Recent files").style(TypeStyle::BodyStrong))
        .item_spacing(6.)
        .children(["Overview.md", "Components.rs", "Icons.svg"].map(|name| {
            div()
                .flex()
                .gap(px(8.))
                .items_center()
                .child(font_icon("Document"))
                .child(fluent_text(name))
        }))
        .footer(fluent_text("All changes saved").secondary());
    let mut group = div().flex().flex_col().gap(px(12.)).child(title);
    if app.toolkit.details {
        group =
            group.child(fluent_text("Shared with the design and engineering teams.").secondary());
    }
    let frame = constrained_box(
        div()
            .size_full()
            .rounded(px(6.))
            .bg(colors.subtle_fill_tertiary)
            .flex()
            .items_center()
            .justify_center()
            .child(fluent_text("16 × 9")),
    )
    .scale(0.9, 0.9)
    .multiples(8., 8.)
    .aspect_ratio(16. / 9.)
    .w_full()
    .h(px(164.))
    .bg(colors.subtle_fill_secondary);
    page(
        "Headered controls",
        "Group related information and constrain a preview to a fixed aspect ratio.",
    )
    .child(example_section(
        "HeaderedContentControl and MetadataControl",
        group,
        None,
    ))
    .child(example_section("HeaderedItemsControl", files, None))
    .child(example_section("ConstrainedBox", frame, None))
    .into_any_element()
}
pub fn layouts(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let colors = cx.fluent_theme().colors.clone();
    let tile = move |i: usize| {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .bg(if i % 3 == 0 {
                colors.subtle_fill_tertiary
            } else {
                colors.subtle_fill_secondary
            })
            .child(fluent_text(format!("Item {}", i + 1)))
    };
    let panel = staggered_panel()
        .w(px(444.))
        .max_w_full()
        .h(px(116.))
        .desired_column_width(120.)
        .spacing(6.)
        .children(
            [66., 38., 52., 62., 52., 32.]
                .into_iter()
                .enumerate()
                .map(|(i, h)| div().h(px(h)).child(tile(i))),
        );
    page("Staggered and wrap layouts","The first panel measures its children. Each scrollable example below contains 2,000 items.")
        .child(example_section("StaggeredPanel",panel,None))
        .child(example_section("StaggeredLayout",items_repeater("demo-masonry",2000,tile).layout(app.toolkit.masonry.clone()).height(178.),None))
        .child(example_section("WrapLayout",items_repeater("demo-wrap",2000,tile).layout(app.toolkit.wrap.clone()).height(126.),None))
        .into_any_element()
}
pub fn mentions(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let draft = app.toolkit.draft.clone();
    let tokens = draft
        .read(cx)
        .suggest_tokens()
        .iter()
        .map(|t| format!("{}{} ({})", t.item.prefix, t.item.label, t.item.id))
        .collect::<Vec<_>>();
    let report = if tokens.is_empty() {
        "No mentions yet".to_owned()
    } else {
        tokens.join("  ·  ")
    };
    let editor = rich_suggest_box("review-draft", draft).suggestions([
        RichSuggestion::new('@', "user-1", "Alex Morgan"),
        RichSuggestion::new('@', "user-2", "Avery Chen"),
        RichSuggestion::new('@', "user-3", "Sam Lee"),
        RichSuggestion::new('#', "topic-1", "Design"),
        RichSuggestion::new('#', "topic-2", "Layout"),
    ]);
    page("RichSuggestBox","Type @ for a teammate or # for a topic. Choose a suggestion with the arrow keys and Enter.")
        .child(example_section("Review comment",div().w_full().flex().flex_col().gap(px(12.)).child(editor).child(fluent_text(report).secondary()),None))
        .into_any_element()
}
pub fn gauge(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let owner = cx.entity().clone();
    let reset = cx.entity().clone();
    page(
        "RadialGauge",
        "Drag the needle, click the scale or use the arrow keys to change the value.",
    )
    .child(example_section(
        "Fan speed",
        div()
            .flex()
            .gap(px(32.))
            .items_center()
            .child(
                radial_gauge("speed", app.toolkit.gauge)
                    .accessible_name("Fan speed")
                    .unit("%")
                    .size(220.)
                    .on_change(move |v, _, cx| {
                        owner.update(cx, |a, cx| {
                            a.toolkit.gauge = v;
                            cx.notify()
                        })
                    }),
            )
            .child(button("reset-gauge", "Reset").on_click(move |_, cx| {
                reset.update(cx, |a, cx| {
                    a.toolkit.gauge = 68.;
                    cx.notify()
                })
            })),
        None,
    ))
    .into_any_element()
}
pub fn property(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> impl IntoElement + use<> {
    let owner = cx.entity().clone();
    example_section(
        "PropertySizer adjusts opacity",
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(54.))
            .child(
                div()
                    .w(px(116.))
                    .h_full()
                    .rounded(px(5.))
                    .bg(cx.fluent_theme().colors.accent_default)
                    .opacity(app.toolkit.property as f32),
            )
            .child(
                property_sizer("opacity", app.toolkit.property)
                    .accessible_name("Opacity")
                    .range(0., 1.)
                    .units_per_pixel(0.01)
                    .on_change(move |v, _, cx| {
                        owner.update(cx, |a, cx| {
                            a.toolkit.property = v;
                            cx.notify()
                        })
                    }),
            )
            .child(fluent_text(format!("{:.0}%", app.toolkit.property * 100.))),
        None,
    )
}
pub fn tabs(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let owner = cx.entity().clone();
    let mut tabs = vec![];
    for (title, actions) in [
        (
            "Home",
            [("Copy", "Copy"), ("Paste", "Paste"), ("Delete", "Delete")],
        ),
        (
            "Insert",
            [("Image", "Image"), ("Link", "Link"), ("Table", "Table")],
        ),
        (
            "View",
            [
                ("Zoom in", "ZoomIn"),
                ("Zoom out", "ZoomOut"),
                ("Reset", "Refresh"),
            ],
        ),
    ] {
        let owner = owner.clone();
        let bar = command_bar(
            gpui::ElementId::Name(format!("ribbon-{title}").into()),
            actions
                .map(|(name, icon)| CommandBarItem::button(name, icon))
                .to_vec(),
        )
        .label_position(CommandBarLabelPosition::Right)
        .on_invoke(move |i, _, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.command = format!("{title} / {}", actions[i].0);
                cx.notify()
            })
        });
        tabs.push(TabbedCommandBarItem::new(title, bar));
    }
    let ribbon = tabbed_command_bar("ribbon", tabs, app.toolkit.tab).on_select(move |i, _, cx| {
        owner.update(cx, |a, cx| {
            a.toolkit.tab = i;
            cx.notify()
        })
    });
    page("TabbedCommandBar","Select a tab to switch the available commands. The sample reports the last command you chose.")
        .child(example_section("Document commands",div().flex().flex_col().w_full().gap(px(14.)).child(ribbon).child(fluent_text(app.toolkit.command.clone()).secondary()),None))
        .into_any_element()
}
pub fn cropper(app: &GalleryApp, w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let source = w
        .use_keyed_state("crop-source", cx, |_, _| {
            CropSource::load(crate::gallery_assets::wallpaper()).ok()
        })
        .read(cx)
        .clone();
    let Some(source) = source else {
        return fluent_text("The sample image could not be decoded.").into_any_element();
    };
    let shape = app.toolkit.shape;
    let region = app
        .toolkit
        .region
        .unwrap_or_else(|| source.initial_region(shape));
    let owner = cx.entity().clone();
    let toggle = owner.clone();
    let reset = owner.clone();
    let editor = image_cropper("crop-image", source, region)
        .shape(shape)
        .size(440., 300.)
        .on_change(move |r, _, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.region = Some(r);
                cx.notify()
            })
        });
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(
            button(
                "crop-shape",
                if shape == CropShape::Rectangle {
                    "Use circle"
                } else {
                    "Use rectangle"
                },
            )
            .on_click(move |_, cx| {
                toggle.update(cx, |a, cx| {
                    a.toolkit.shape = if shape == CropShape::Rectangle {
                        CropShape::Circle
                    } else {
                        CropShape::Rectangle
                    };
                    a.toolkit.region = None;
                    cx.notify()
                })
            }),
        )
        .child(button("crop-reset", "Reset").on_click(move |_, cx| {
            reset.update(cx, |a, cx| {
                a.toolkit.region = None;
                cx.notify()
            })
        }))
        .child(fluent_text(format!("{:.0} × {:.0} px", region.width, region.height)).secondary());
    page(
        "ImageCropper",
        "Drag the selection to move it, drag the lower-right handle to resize, or scroll to zoom.",
    )
    .child(example_section(
        "Crop region",
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(editor)
            .child(actions),
        None,
    ))
    .into_any_element()
}
