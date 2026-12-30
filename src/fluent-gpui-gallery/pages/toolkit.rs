mod cropper;
pub(crate) mod extras;
mod input;
mod ribbon;
use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
pub(crate) use cropper::render as cropper;
use fluent_gpui_components::*;
use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Window, div, px,
};
pub(crate) use input::{gauge, mentions, tokens};
pub(crate) use ribbon::render as tabs;

pub struct ToolkitDemo {
    pub(crate) extra: extras::ExtraDemo,
    angle: f32,
    scale: f32,
    skew: f32,
    pub(super) grid_columns: usize,
    pub(super) vertical_grid: bool,
    layout_width: f32,
    stretch: bool,
    vertical_wrap: bool,
    metadata_count: usize,
    header_items: usize,
    preview_scale: f32,
    pub(super) left_width: f32,
    wide_header: bool,
    mode: usize,
    input: input::InputDemo,
    ribbon: ribbon::RibbonDemo,
    property: f64,
    details: bool,
    masonry: StaggeredLayout,
    wrap: WrapLayout,
    crop: cropper::CropDemo,
}
impl ToolkitDemo {
    pub fn new(cx: &mut Context<GalleryApp>) -> Self {
        Self {
            extra: extras::ExtraDemo::new(cx),
            angle: 25.,
            scale: 1.,
            skew: 0.,
            grid_columns: 4,
            vertical_grid: false,
            layout_width: 560.,
            stretch: false,
            vertical_wrap: false,
            metadata_count: 2,
            header_items: 4,
            preview_scale: 0.9,
            left_width: 96.,
            wide_header: false,
            mode: 0,
            input: input::InputDemo::new(cx),
            ribbon: ribbon::RibbonDemo::new(cx),
            property: 0.6,
            details: false,
            masonry: StaggeredLayout::new(|i, _| HEIGHTS[i % HEIGHTS.len()])
                .desired_column_width(112.)
                .spacing(8.),
            wrap: WrapLayout::new(|i| (WIDTHS[i % WIDTHS.len()], 42.)).spacing(8.),
            crop: Default::default(),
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
const HEIGHTS: [f32; 9] = [74., 52., 90., 64., 44., 56., 66., 48., 38.];
const WIDTHS: [f32; 12] = [
    88., 116., 132., 90., 104., 76., 126., 86., 118., 96., 104., 88.,
];
pub(super) fn tile(i: usize, text: impl Into<gpui::SharedString>) -> gpui::Div {
    const PALETTE: [u32; 6] = [0xc7e5ff, 0xc3efda, 0xffd6c2, 0xded2fc, 0xffedb9, 0xc2edf2];
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(gpui::rgb(PALETTE[i % 6]))
        .child(fluent_text(text).color(gpui::rgb(0x192b3a).into()))
}
pub(super) fn setting(
    cx: &Context<GalleryApp>,
    name: &'static str,
    current: f32,
    min: f32,
    max: f32,
    step: f32,
    set: fn(&mut ToolkitDemo, f32),
) -> gpui::Div {
    let owner = cx.entity().clone();
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(fluent_text(format!("{name}    {current:.2}")))
        .child(
            div()
                .relative()
                .w(px(190.))
                .child(
                    slider(format!("toolkit-option-{name}"))
                        .accessible_name(name)
                        .range(min, max)
                        .value(current)
                        .step(step)
                        .width(190.)
                        .show_value(false)
                        .on_change(move |v, _, cx| {
                            owner.update(cx, |a, cx| {
                                set(&mut a.toolkit, v);
                                cx.notify();
                            })
                        }),
                )
                .child(anchor_bounds_tracker(anim_key(
                    &format!("toolkit-option-{name}").into(),
                ))),
        )
}
pub fn transform(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit;
    let colors = cx.fluent_theme().colors.clone();
    let preview = layout_transform_control(200., 50., move |l| {
        l.surface().background(colors.card_bg_default, 4.).text(
            "Layout Fixed Size.",
            14.,
            12.,
            colors.text_primary,
        )
    })
    .rotate(d.angle)
    .scale(d.scale, d.scale)
    .skew(d.skew, 0.);
    let size = preview.layout().size;
    let sample = div()
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(268.))
        .w_full()
        .flex_wrap()
        .gap(px(12.))
        .child(preview)
        .child(
            fluent_text(format!(
                "{:.0} × {:.0} px",
                f32::from(size.width),
                f32::from(size.height)
            ))
            .secondary(),
        );
    let controls = div()
        .flex()
        .flex_wrap()
        .gap(px(20.))
        .child(setting(cx, "Rotation", d.angle, -180., 180., 1., |d, v| {
            d.angle = v
        }))
        .child(setting(cx, "Scale", d.scale, 0.5, 1.5, 0.05, |d, v| {
            d.scale = v
        }))
        .child(setting(cx, "Skew X", d.skew, -30., 30., 1., |d, v| {
            d.skew = v
        }));
    page("LayoutTransformControl","The layout reserves the transformed bounds. Change rotation, scale and skew to see where the adjacent label moves.")
        .child(example_section("Fixed-size content",div().flex().flex_col().w_full().gap(px(20.)).child(sample).child(controls),None)).into_any_element()
}
pub fn presenter(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let mode = app.toolkit.mode;
    let owner = cx.entity().clone();
    let tabs = selector_bar(
        "switch-mode",
        ["Overview", "Files", "Activity"]
            .map(SelectorBarItem::new)
            .to_vec(),
        mode,
    )
    .on_select(move |i, _, cx| {
        owner.update(cx, |a, cx| {
            a.toolkit.mode = i;
            cx.notify()
        })
    });
    let selected = switch_presenter(mode)
        .case(0, || {
            fluent_text("Design project").style(TypeStyle::Subtitle)
        })
        .case(1, || {
            stack_panel()
                .spacing(6.)
                .child(fluent_text("Overview.md"))
                .child(fluent_text("Icons.svg"))
        })
        .default_case(|| fluent_text("No recent edits.").secondary());
    page(
        "SwitchPresenter",
        "Only the selected view is built. Activity uses the default case.",
    )
    .child(example_section(
        "Project view",
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(tabs)
            .child(selected),
        None,
    ))
    .into_any_element()
}
pub fn headers(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit;
    let colors = cx.fluent_theme().colors.clone();
    let owner = cx.entity().clone();
    let mut data = vec![MetadataItem::new("Project"), MetadataItem::new("Design")];
    for i in 2..d.metadata_count {
        data.push(
            MetadataItem::new(if i == 2 { "Shared" } else { "Review" })
                .accessible_label("Show details")
                .on_click({
                    let owner = owner.clone();
                    move |_, cx| {
                        owner.update(cx, |a, cx| {
                            a.toolkit.details = !a.toolkit.details;
                            cx.notify()
                        })
                    }
                }),
        );
    }
    data.truncate(d.metadata_count);
    let add = owner.clone();
    let clear = owner.clone();
    let info = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(metadata_control("project-meta", data).accessible_separator(", "))
        .children(
            d.details
                .then(|| fluent_text("Shared with design and engineering").secondary()),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    button("metadata-add", "Add item")
                        .enabled(d.metadata_count < 4)
                        .on_click(move |_, cx| {
                            add.update(cx, |a, cx| {
                                a.toolkit.metadata_count += 1;
                                cx.notify()
                            })
                        }),
                )
                .child(button("metadata-clear", "Clear").on_click(move |_, cx| {
                    clear.update(cx, |a, cx| {
                        a.toolkit.metadata_count = 0;
                        a.toolkit.details = false;
                        cx.notify()
                    })
                })),
        );
    let title = headered_content_control(
        "Rectangle content",
        div().w(px(276.)).h(px(110.)).bg(colors.accent_default),
    )
    .orientation(if d.wide_header {
        PanelOrientation::Horizontal
    } else {
        PanelOrientation::Vertical
    });
    let horizontal = checkbox("horizontal-header", "Horizontal")
        .checked(d.wide_header)
        .on_change(move |v, _, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.wide_header = v;
                cx.notify()
            })
        });
    let lists = div()
        .flex()
        .flex_wrap()
        .gap(px(60.))
        .child(
            headered_items_control("Header 1")
                .items_source(1..=d.header_items, |n| format!("Item {n}"))
                .footer("Footer 1"),
        )
        .child(
            headered_items_control(fluent_text("Header 2").style(TypeStyle::BodyStrong))
                .items_source(1..=d.header_items, |n| {
                    fluent_text(format!("Item {n}")).secondary()
                })
                .footer(fluent_text("Footer 2").style(TypeStyle::BodyStrong)),
        );
    let frame = constrained_box(tile(0, "16 × 9"))
        .scale(d.preview_scale, d.preview_scale)
        .multiples(8., 8.)
        .ratio(16, 9)
        .w_full()
        .h(px(164.))
        .bg(colors.subtle_fill_secondary);
    page("Headered controls","Compare default and custom headers, modify an inline metadata list and size a constrained preview.")
        .child(example_section("HeaderedContentControl",div().flex().flex_wrap().items_center().gap(px(20.)).child(title).child(horizontal),None))
        .child(example_section("HeaderedItemsControl",div().flex().items_start().flex_wrap().gap(px(44.)).child(lists)
            .child(setting(cx,"Items",d.header_items as f32,1.,8.,1.,|d,n|d.header_items=n as usize)),None))
        .child(example_section("MetadataControl",info,None))
        .child(example_section("ConstrainedBox",div().w_full().flex().flex_col().gap(px(8.))
            .child(setting(cx,"Preview scale",d.preview_scale,0.25,1.,0.05,|d,s|d.preview_scale=s))
            .child(frame),None)).into_any_element()
}

pub fn layouts(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit;
    let width = px(d.layout_width);
    let stretch = cx.entity().clone();
    let axis = stretch.clone();
    let controls = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(22.))
        .child(setting(
            cx,
            "Panel width",
            d.layout_width,
            320.,
            740.,
            4.,
            |d, v| d.layout_width = v,
        ))
        .child(
            checkbox("fill-columns", "Fill columns")
                .checked(d.stretch)
                .on_change(move |v, _, cx| {
                    stretch.update(cx, |a, cx| {
                        a.toolkit.stretch = v;
                        cx.notify()
                    })
                }),
        );
    let direction = checkbox("flow-vertical", "Vertical wrap")
        .checked(d.vertical_wrap)
        .on_change(move |v, _, cx| {
            axis.update(cx, |a, cx| {
                a.toolkit.vertical_wrap = v;
                cx.notify()
            })
        });
    let number = |i: usize| tile(i, (i + 1).to_string());
    let panel = staggered_panel()
        .id("gallery-staggered")
        .w(width)
        .max_w_full()
        .desired_column_width(112.)
        .spacing(8.)
        .children(HEIGHTS.iter().enumerate().map(|(i, h)| number(i).h(px(*h))));
    let masonry = d.masonry.clone().items_stretch(if d.stretch {
        StaggeredLayoutItemsStretch::Fill
    } else {
        StaggeredLayoutItemsStretch::None
    });
    let wrap = d.wrap.clone().orientation(if d.vertical_wrap {
        PanelOrientation::Vertical
    } else {
        PanelOrientation::Horizontal
    });
    let viewport = |id, layout: RepeaterLayout| {
        div()
            .w(width)
            .max_w_full()
            .child(items_repeater(id, 2000, number).layout(layout).height(204.))
    };
    page("Staggered and wrap layouts","Each virtualized example contains 2,000 items. Adjust the width or scroll to compare placement.")
        .child(controls)
        .child(example_section("StaggeredPanel",panel,None))
        .child(example_section("StaggeredLayout",viewport("demo-masonry",masonry.into()),None))
        .child(example_section("WrapLayout",div().flex().flex_col().gap(px(10.)).child(direction).child(viewport("demo-wrap",wrap.into())),None))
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
            .child(
                div()
                    .w(px(54.))
                    .font_features(fluent_gpui_components::typography::winui_text_features())
                    .child(format!("{:.0}%", app.toolkit.property * 100.)),
            ),
        None,
    )
}
