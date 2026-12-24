use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::{
    ActiveFluentTheme, GridLength, GridTrack, RelativeItem, TypeStyle, anchor_bounds_tracker,
    anim_key, border, button, canvas_panel, fluent_text, font_icon, grid, relative_panel,
    stack_panel, viewbox, wrap_panel,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

fn marked(id: &'static str, content: impl IntoElement) -> impl IntoElement {
    div()
        .relative()
        .child(content)
        .child(anchor_bounds_tracker(anim_key(&id.into())))
}

pub fn render(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let palette = cx.fluent_theme().colors.clone();
    let ink = palette.accent_text_primary;
    let stroke = palette.card_stroke_default;
    let width = if app.panel_narrow { 376. } else { 638. };
    let narrow = cx.entity().clone();
    let selection = cx.entity().clone();
    let switch = marked(
        "panel-width",
        button(
            "change-panel-width",
            if app.panel_narrow {
                "Widen example"
            } else {
                "Narrow example"
            },
        )
        .on_click(move |_, cx| {
            narrow.update(cx, |v, cx| {
                v.panel_narrow = !v.panel_narrow;
                cx.notify()
            })
        }),
    );
    let preview = viewbox(76., 76., move |fit| {
        let factor = fit.scale_x;
        canvas_panel()
            .size_full()
            .at(
                0.,
                0.,
                border(
                    div()
                        .size_full()
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(font_icon("Folder").size(36. * factor).color(ink)),
                )
                .size(px(fit.width))
                .background(palette.subtle_fill_secondary)
                .corner_radius(12. * factor),
            )
            .at_z(
                51. * factor,
                51. * factor,
                1,
                div()
                    .size(px(21. * factor))
                    .rounded_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .bg(palette.accent_default)
                    .child(
                        font_icon("Accept")
                            .size(14. * factor)
                            .color(palette.text_on_accent_primary),
                    ),
            )
    });
    let details = grid()
        .w_full()
        .h(px(108.))
        .column_spacing(14.)
        .row_spacing(6.)
        .columns([
            GridTrack::pixels(90.),
            GridTrack::auto(),
            GridTrack::star(1.).min(112.),
        ])
        .rows([
            GridLength::Pixel(28.),
            GridLength::Pixel(24.),
            GridLength::Star(1.),
        ])
        .cell_span(0, 0, 3, 1, preview)
        .cell_span(
            0,
            1,
            1,
            2,
            fluent_text("Project files").style(TypeStyle::BodyStrong),
        )
        .cell(1, 1, fluent_text("Status").secondary())
        .cell(1, 2, fluent_text("Up to date").color(ink))
        .cell_span(
            2,
            1,
            1,
            2,
            marked(
                "folder-action",
                button("folder", "Open folder")
                    .full_width(true)
                    .on_click(move |_, cx| {
                        selection.update(cx, |v, cx| {
                            v.panel_clicks += 1;
                            cx.notify()
                        })
                    }),
            ),
        );
    let file = border(details)
        .w(px(width))
        .max_w_full()
        .padding(12.)
        .border_thickness(1.)
        .border_brush(stroke)
        .corner_radius(8.);
    let form = relative_panel()
        .w_full()
        .h(px(40.))
        .spacing(12.)
        .item(
            RelativeItem::new(
                "label",
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(fluent_text("Destination")),
            )
            .size(92., 36.),
        )
        .item(
            RelativeItem::new(
                "status",
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(fluent_text("Synced").color(ink)),
            )
            .size(60., 36.)
            .align_right_with_panel(),
        )
        .item(
            RelativeItem::new(
                "path",
                border(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .child(fluent_text("Documents").secondary()),
                )
                .size_full()
                .border_brush(stroke)
                .border_thickness(1.)
                .corner_radius(4.),
            )
            .size(150., 36.)
            .right_of("label")
            .left_of("status"),
        );
    let tags = wrap_panel()
        .w(px(width))
        .max_w_full()
        .spacing(8.)
        .item_width(105.)
        .item_height(32.)
        .children(
            ["Design", "Notes", "Research", "Images", "Reports"].map(|name| {
                border(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(fluent_text(name)),
                )
                .size_full()
                .background(palette.subtle_fill_secondary)
                .corner_radius(5.)
            }),
        );
    div().w_full().flex().flex_col().gap(px(16.))
        .child(page_header("Panels","Resize the example. The icon spans three rows, the action stretches, and the tags wrap."))
        .child(example_section("Grid, Border, Canvas and Viewbox",
            stack_panel().w_full().spacing(12.)
                .child(div().flex().flex_wrap().gap(px(12.)).items_center().child(switch)
                    .child(fluent_text(format!("Width {width:.0} px    ·    Opens {}",app.panel_clicks)).secondary()))
                .child(file),None))
        .child(example_section("RelativePanel, StackPanel and WrapPanel",
            stack_panel().w(px(width)).max_w_full().spacing(12.).child(form).child(tags),None))
        .into_any_element()
}
