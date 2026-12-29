use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::{
    ActiveFluentTheme, Dock, GridLength, GridSplitter, GridTrack, RelativeItem, ResizeAxis,
    TypeStyle, anchor_bounds_tracker, anim_key, border, button, canvas_panel, content_sizer,
    dock_panel, fluent_text, font_icon, grid, relative_panel, stack_panel, uniform_grid, viewbox,
    wrap_panel,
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
    use super::toolkit::tile;
    let dock = dock_panel()
        .w(px(width))
        .max_w_full()
        .h(px(220.))
        .spacing(6.)
        .dock_sized(Dock::Top, 54., tile(0, "Top"))
        .dock_sized(Dock::Left, app.toolkit.left_width, tile(1, "Left"))
        .dock_sized(Dock::Bottom, 44., tile(2, "Bottom"))
        .dock_sized(Dock::Right, 78., tile(3, "Right"))
        .fill(tile(4, "Content"));
    let cols = cx.entity().clone();
    let flip = cols.clone();
    let settings = div()
        .flex()
        .flex_wrap()
        .gap(px(16.))
        .items_center()
        .child(fluent_text("Columns"))
        .child(
            fluent_gpui_components::combo_box("grid-columns", ["3", "4", "5", "6"])
                .width(96.)
                .selected(Some(app.toolkit.grid_columns - 3))
                .on_select(move |i, _, cx| {
                    cols.update(cx, |a, cx| {
                        a.toolkit.grid_columns = i + 3;
                        cx.notify()
                    })
                }),
        )
        .child(
            fluent_gpui_components::checkbox("vertical-grid", "Fill vertically")
                .checked(app.toolkit.vertical_grid)
                .on_change(move |v, _, cx| {
                    flip.update(cx, |a, cx| {
                        a.toolkit.vertical_grid = v;
                        cx.notify()
                    })
                }),
        );
    let uniform = uniform_grid()
        .columns(app.toolkit.grid_columns)
        .spacing(6.)
        .w(px(width))
        .max_w_full()
        .h(px(210.))
        .orientation(if app.toolkit.vertical_grid {
            fluent_gpui_components::PanelOrientation::Vertical
        } else {
            fluent_gpui_components::PanelOrientation::Horizontal
        })
        .cell_span(1, 1, 1, 2, tile(0, "1"))
        .children((1..11).map(|i| tile(i, (i + 1).to_string())));
    div().w_full().flex().flex_col().gap(px(16.))
        .child(page_header("Panels","Resize the example. The icon spans three rows, the action stretches, and the tags wrap."))
        .child(example_section("Grid, Border, Canvas and Viewbox",
            stack_panel().w_full().spacing(12.)
                .child(div().flex().flex_wrap().gap(px(12.)).items_center().child(switch)
                    .child(fluent_text(format!("Width {width:.0} px    ·    Opens {}",app.panel_clicks)).secondary()))
                .child(file),None))
        .child(example_section("RelativePanel, StackPanel and WrapPanel",
            stack_panel().w(px(width)).max_w_full().spacing(12.).child(form).child(tags),None))
        .child(example_section("DockPanel",stack_panel().w_full().spacing(10.)
            .child(super::toolkit::setting(cx,"Left width",app.toolkit.left_width,48.,208.,4.,|d,v|d.left_width=v))
            .child(dock),None))
        .child(example_section("UniformGrid",stack_panel().w_full().spacing(12.).child(settings).child(uniform),None))
        .into_any_element()
}

pub fn render_sizers(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let colors = cx.fluent_theme().colors.clone();
    let pane = |label: &str, value: f32| {
        div()
            .size_full()
            .rounded(px(6.))
            .bg(colors.subtle_fill_secondary)
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap(px(4.))
            .child(fluent_text(label.to_owned()).style(TypeStyle::BodyStrong))
            .child(fluent_text(format!("{value:.0} px")).secondary())
    };
    let left = app.split_width;
    let right = 440. - left;
    let split = cx.entity().clone();
    let columns = grid()
        .w(px(452.))
        .h(px(146.))
        .columns([
            GridTrack::pixels(left).min(96.).max(320.),
            GridTrack::pixels(12.),
            GridTrack::star(1.).min(120.).max(344.),
        ])
        .cell(0, 0, pane("Folders", left))
        .column_splitter(
            1,
            GridSplitter::new("demo-columns").on_resize(move |a, _, _, cx| {
                split.update(cx, |app, cx| {
                    app.split_width = a;
                    cx.notify();
                })
            }),
        )
        .cell(0, 2, pane("Files", right));
    let preview = cx.entity().clone();
    let height = app.preview_height;
    let adjustable = div()
        .flex()
        .flex_col()
        .w(px(452.))
        .max_w_full()
        .child(div().h(px(height)).child(pane("Preview", height)))
        .child(
            content_sizer("demo-height", height)
                .axis(ResizeAxis::Height)
                .limits(64., 224.)
                .on_resize(move |h, _, cx| {
                    preview.update(cx, |app, cx| {
                        app.preview_height = h;
                        cx.notify();
                    })
                }),
        );
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(page_header(
            "Sizers",
            "Drag a grip or focus it with Tab and use the arrow keys. Hold Shift for larger steps.",
        ))
        .child(example_section(
            "GridSplitter redistributes space between two columns",
            columns,
            None,
        ))
        .child(example_section(
            "ContentSizer adjusts the preview height",
            adjustable,
            None,
        ))
        .child(super::toolkit::property(app, cx))
        .into_any_element()
}
