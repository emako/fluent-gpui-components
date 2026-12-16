//! Community Toolkit `SettingsPageExample.xaml`, with a width switch so the two
//! card breakpoints are reachable even at the Gallery's minimum window size.

use fluent_gpui_components::{
    SegmentedItem, SettingsCardContentAlignment, TypeStyle, button, checkbox, combo_box,
    fluent_image, fluent_text, hyperlink_button, segmented, settings_card, settings_expander,
    toggle_switch,
};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::gallery_assets;
use crate::gallery_pages::Page;
use crate::pages::home_settings::page_header;
use crate::state::GalleryApp;

const REPO: &str = "https://github.com/emako/fluent-gpui-components";
const CARD_DOCS: &str =
    "https://learn.microsoft.com/windows/communitytoolkit/controls/settingscard";
const EXPANDER_DOCS: &str =
    "https://learn.microsoft.com/windows/communitytoolkit/controls/settingsexpander";
const PREVIEWS: [(&str, f32); 3] = [("Auto", 1000.0), ("475 px", 475.0), ("285 px", 285.0)];

#[derive(Default)]
pub struct SettingsDemo {
    preview: usize,
    hide_images: bool,
    reading_open: bool,
    size_index: usize,
    extra_spacing: bool,
    layout: usize,
    layout_open: bool,
    about_open: bool,
}

fn section(title: &'static str) -> impl IntoElement {
    div()
        .ml(px(1.0))
        .mt(px(30.0))
        .mb(px(6.0))
        .child(fluent_text(title).style(TypeStyle::BodyStrong))
}

pub fn render_settings_controls(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let demo = &app.settings_demo;
    let change = |update: fn(&mut SettingsDemo, bool)| {
        let view = cx.entity();
        move |value, _: &mut Window, cx: &mut App| {
            view.update(cx, |a, cx| {
                update(&mut a.settings_demo, value);
                cx.notify();
            });
        }
    };
    let navigate = |page| {
        let view = cx.entity();
        move |_: &mut Window, cx: &mut App| view.update(cx, |a, cx| a.navigate(page, cx))
    };
    let preview_view = cx.entity();
    let preview = segmented(
        "settings-width",
        PREVIEWS.map(|(name, _)| SegmentedItem::new(name)).to_vec(),
    )
    .accessible_name("Preview width")
    .selected(demo.preview)
    .on_select(move |indices, _, cx| {
        if let Some(&index) = indices.first() {
            preview_view.update(cx, |a, cx| {
                a.settings_demo.preview = index;
                cx.notify();
            });
        }
    });

    let reset = cx.entity();
    let resize = cx.entity();
    let font_size = [14, 16, 18, 20][demo.size_index];
    let reading = settings_expander("reading-options", "Text and spacing")
        .header_icon("text_font")
        .description(format!(
            "{font_size} px · {} spacing",
            if demo.extra_spacing {
                "Extra"
            } else {
                "Normal"
            }
        ))
        .content(
            button("reset-reading", "Reset")
                .accent()
                .on_click(move |_, cx| {
                    reset.update(cx, |a, cx| {
                        a.settings_demo.size_index = 0;
                        a.settings_demo.extra_spacing = false;
                        cx.notify();
                    });
                }),
        )
        .expanded(demo.reading_open)
        .on_toggle(change(|d, open| d.reading_open = open))
        .item(
            settings_card("reading-size", "Text size")
                .description(fluent_text("The quick brown fox").size(font_size as f32))
                .content(
                    button(
                        "reading-larger",
                        if font_size == 20 {
                            "Smallest"
                        } else {
                            "Increase"
                        },
                    )
                    .on_click(move |_, cx| {
                        resize.update(cx, |a, cx| {
                            a.settings_demo.size_index = (a.settings_demo.size_index + 1) % 4;
                            cx.notify();
                        });
                    }),
                ),
        )
        .item(
            settings_card("reading-typography", "Typography")
                .description("Explore the Fluent type ramp.")
                .on_click(navigate(Page::Typography)),
        )
        .item(
            settings_card("reading-spacing", "")
                .content_alignment(SettingsCardContentAlignment::Left)
                .content(
                    checkbox("reading-extra-spacing", "Use extra spacing")
                        .checked(demo.extra_spacing)
                        .on_change(change(|d, checked| d.extra_spacing = checked)),
                ),
        );

    let pick = cx.entity();
    let layout = combo_box("settings-layout-combo", ["List", "Grid", "Compact"])
        .width(120.0)
        .selected(Some(demo.layout))
        .open(demo.layout_open)
        .on_toggle(change(|d, open| d.layout_open = open))
        .on_select(move |index, _, cx| {
            pick.update(cx, |a, cx| {
                a.settings_demo.layout = index;
                a.settings_demo.layout_open = false;
                cx.notify();
            });
        });

    let links = div()
        .flex()
        .flex_col()
        .items_start()
        .ml(px(-12.0))
        .child(hyperlink_button("settings-repo", "Source code").url(REPO))
        .child(hyperlink_button("settings-card-docs", "SettingsCard").url(CARD_DOCS))
        .child(hyperlink_button("settings-expander-docs", "SettingsExpander").url(EXPANDER_DOCS));
    let about = settings_expander("settings-about", "Fluent GPUI Gallery")
        .header_icon_element(fluent_image(gallery_assets::logo_svg()).size(20.0, 20.0))
        .description("Built with Rust and GPUI.")
        .content(fluent_text(concat!("Version ", env!("CARGO_PKG_VERSION"))).secondary())
        .expanded(demo.about_open)
        .on_toggle(change(|d, open| d.about_open = open))
        .item(
            settings_card("settings-links", "")
                .content_alignment(SettingsCardContentAlignment::Left)
                .content(links),
        );

    let column = div()
        .w_full()
        .max_w(px(PREVIEWS[demo.preview].1))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(section("Reading"))
        .child(
            settings_card("reading-images", "Show images")
                .header_icon("image")
                .description("Include illustrations when reading articles.")
                .content(
                    toggle_switch("reading-images-toggle")
                        .label_on_left(true)
                        .on(!demo.hide_images)
                        .on_change(change(|d, on| d.hide_images = !on)),
                ),
        )
        .child(reading)
        .child(section("Personalization"))
        .child(
            settings_card("settings-layout", "Default view")
                .header_icon("apps")
                .description("Choose how to display your library.")
                .content(layout),
        )
        .child(
            settings_card("settings-color", "Accent color")
                .header_icon("color")
                .description("Try the color picker sample.")
                .content(
                    button("settings-pick-color", "Pick a color")
                        .on_click(navigate(Page::ColorPicker)),
                ),
        )
        .child(
            settings_card("settings-gallery", "Gallery settings")
                .header_icon("settings")
                .description("Theme, backdrop and navigation.")
                .on_click(navigate(Page::Settings)),
        )
        .child(
            settings_card("settings-view-switch", "Explore Segmented")
                .header_icon("options")
                .description("Open another sample without an action icon.")
                .action_icon_visible(false)
                .on_click(navigate(Page::Segmented)),
        )
        .child(
            settings_card("settings-docs", "SettingsCard documentation")
                .header_icon("book_open")
                .action_icon("open")
                .action_icon_tooltip("Open in new window")
                .on_click(|_, cx| cx.open_url(CARD_DOCS)),
        )
        .child(section("About"))
        .child(about)
        .child(
            div().mt(px(8.0)).flex().child(
                hyperlink_button("settings-feedback", "Send feedback")
                    .url(format!("{REPO}/issues/new")),
            ),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .child(page_header(
            "Settings Controls",
            "SettingsCard and SettingsExpander adapt to the available width.",
        ))
        .child(
            div()
                .mt(px(20.0))
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(12.0))
                .child(fluent_text("Preview width"))
                .child(preview),
        )
        .child(div().w_full().flex().justify_center().child(column))
        .into_any_element()
}
