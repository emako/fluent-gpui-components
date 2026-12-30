use super::*;
pub(crate) mod surfaces;
pub(crate) mod winui;
use gpui::{FocusHandle, Hsla, rgb};

pub(crate) struct ExtraDemo {
    pub surface: surfaces::SurfaceDemo,
    pub win: winui::WinDemo,
    pub range: (f32, f32),
    pub color: Hsla,
    pub committed: Option<RangeChangedEventArgs>,
    pub dragging: bool,
    pub order: Vec<&'static str>,
    pub color_panel: ColorPickerPanel,
    pub viewer: ScrollViewerHandle,
    focus: [FocusHandle; 3],
    active: bool,
    vertical: bool,
    gap: f32,
    grid_step: f32,
    shift: f32,
}
impl ExtraDemo {
    pub fn new(cx: &mut Context<GalleryApp>) -> Self {
        Self {
            range: (20., 76.),
            color: rgb(0x2769ae).into(),
            committed: None,
            dragging: false,
            order: vec![],
            color_panel: Default::default(),
            viewer: Default::default(),
            win: Default::default(),
            surface: Default::default(),
            focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            active: true,
            vertical: false,
            gap: 8.,
            grid_step: 24.,
            shift: 120.,
        }
    }
}
fn anchored(id: &'static str, width: f32, height: f32, child: impl IntoElement) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .child(child)
        .child(anchor_bounds_tracker(anim_key(&id.into())))
}
fn row() -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(24.))
}
pub(crate) fn ranges(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra;
    let (a, b) = d.range;
    let make = |id, vertical| {
        let owner = cx.entity();
        let (start, finish, commit) = (owner.clone(), owner.clone(), owner.clone());
        let slider = range_selector(id)
            .maximum(100.)
            .range_start(a)
            .range_end(b)
            .step_frequency(2.)
            .accessible_name("Price")
            .width(340.)
            .height(200.)
            .orientation(if vertical {
                PanelOrientation::Vertical
            } else {
                PanelOrientation::Horizontal
            })
            .on_thumb_drag_started(move |_, _, cx| {
                start.update(cx, |app, cx| {
                    let d = &mut app.toolkit.extra;
                    d.dragging = true;
                    d.order.clear();
                    d.order.push("Started");
                    cx.notify()
                })
            })
            .on_range(move |a, b, _, cx| {
                owner.update(cx, |app, cx| {
                    let d = &mut app.toolkit.extra;
                    d.range = (a, b);
                    if d.dragging && d.order.len() == 1 {
                        d.order.push("Input")
                    }
                    cx.notify()
                })
            })
            .on_thumb_drag_completed(move |_, _, cx| {
                finish.update(cx, |app, cx| {
                    let d = &mut app.toolkit.extra;
                    d.dragging = false;
                    d.order.push("Completed");
                    cx.notify()
                })
            })
            .on_value_changed(move |event, _, cx| {
                commit.update(cx, |app, cx| {
                    let d = &mut app.toolkit.extra;
                    d.committed = Some(event);
                    if d.order.last() != Some(&"Completed") {
                        d.order.clear()
                    }
                    d.order.push("Changed");
                    cx.notify()
                })
            });
        if vertical {
            anchored(id, 32., 200., slider)
        } else {
            anchored(id, 340., 32., slider)
        }
    };
    let chart = div()
        .flex()
        .items_end()
        .h(px(88.))
        .gap(px(2.))
        .children((0..40).map(|i| {
            let x = i as f32 * 2.5;
            let color = if x >= a && x <= b {
                cx.fluent_theme().colors.accent_default
            } else {
                cx.fluent_theme().colors.ctrl_strong_fill_disabled
            };
            div()
                .w(px(6.5))
                .rounded_t(px(2.))
                .h(px(12. + ((i * 17 + i * i * 3) % 53) as f32))
                .bg(color)
        }));
    let status = if d.dragging {
        "Dragging".to_string()
    } else if let Some(e) = d.committed {
        format!(
            "{}    {:.0} → {:.0}",
            d.order.join(" → "),
            e.old_value,
            e.new_value
        )
    } else {
        "Drag either thumb or use the arrow keys.".into()
    };
    page(
        "RangeSelector",
        "Filter a price distribution. Both selectors edit the same range.",
    )
    .child(example_section(
        "RangeStart and RangeEnd",
        row()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(fluent_text(format!("${a:.0} – ${b:.0}")).style(TypeStyle::Subtitle))
                    .child(chart)
                    .child(make("price-horizontal", false)),
            )
            .child(make("price-vertical", true)),
        Some(status),
    ))
    .child(example_section(
        "Disabled",
        range_selector("disabled-price")
            .maximum(100.)
            .range_start(a)
            .range_end(b)
            .width(340.)
            .enabled(false),
        None,
    ))
    .into_any_element()
}

pub(crate) fn colors(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra;
    let owner = cx.entity();
    let changed = move |color: Hsla, _: &mut Window, cx: &mut gpui::App| {
        owner.update(cx, |app, cx| {
            app.toolkit.extra.color = color;
            cx.notify()
        })
    };
    let toggle = cx.entity();
    let picker = toolkit_color_picker("studio", d.color)
        .alpha_enabled(true)
        .on_change(changed.clone())
        .on_panel_changed(move |panel, _, cx| {
            toggle.update(cx, |app, cx| {
                app.toolkit.extra.color_panel = panel;
                cx.notify()
            })
        });
    let btn = color_picker_button("studio-button", d.color)
        .width(144.)
        .color_picker_style(|p| p.alpha_enabled(true))
        .on_change(changed.clone());
    let value = HsvColor::from(d.color);
    let change = changed.clone();
    let controls = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .w(px(208.))
        .child(fluent_text("Selected color").style(TypeStyle::BodyStrong))
        .child(anchored("picker-button-anchor", 144., 33., btn))
        .child(fluent_text(format_color_hex(d.color, true)).secondary())
        .child(fluent_text("Brightness").style(TypeStyle::BodyStrong))
        .child(anchored(
            "studio-shades",
            208.,
            40.,
            color_previewer("shade")
                .w(px(208.))
                .h(px(40.))
                .hsv_color(value)
                .on_color_change_requested(move |h, w, cx| change(h.into(), w, cx)),
        ))
        .child(fluent_text("Hue").style(TypeStyle::BodyStrong))
        .child(anchored(
            "studio-hue",
            208.,
            32.,
            color_picker_slider("hue")
                .width(208.)
                .accessible_name("Hue")
                .hsv_color(value)
                .color_representation(ColorRepresentation::Hsva)
                .range(0., 359.)
                .value(value.h)
                .on_change(move |h, w, cx| changed(HsvColor { h, ..value }.into(), w, cx)),
        ));
    page(
        "Toolkit ColorPicker",
        "Choose a color from the spectrum or palette, or enter exact channel values.",
    )
    .child(example_section(
        "ColorPicker, ColorPickerButton, ColorPreviewer and ColorPickerSlider",
        row()
            .child(anchored("studio-picker", 360., 472., picker))
            .child(controls),
        None,
    ))
    .into_any_element()
}

pub(crate) fn developer(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra;
    let mut tracker = focus_tracker().is_active(d.active).w(px(230.));
    let mut actions = div().flex().flex_col().gap(px(16.)).w(px(208.));
    for (i, name) in ["Create", "Edit", "Save"].into_iter().enumerate() {
        tracker = tracker.target(
            &d.focus[i],
            FocusDetails {
                name: name.into(),
                control_type: "Button".into(),
                automation_name: format!("{name} file").into(),
                named_parent: "Actions".into(),
            },
        );
        let id = ["focus-create", "focus-edit", "focus-save"][i];
        actions = actions.child(anchored(
            id,
            112.,
            32.,
            button(name, format!("{name} file")).focus_handle(d.focus[i].clone()),
        ));
    }
    let owner = cx.entity();
    actions = actions.child(
        toggle_switch("track-focus")
            .on(d.active)
            .labels("Tracking off", "Tracking on")
            .on_change(move |on, _, cx| {
                owner.update(cx, |app, cx| {
                    app.toolkit.extra.active = on;
                    cx.notify()
                })
            }),
    );
    let guide = div()
        .relative()
        .w(px(320.))
        .h(px(96.))
        .child(tile(0, "AlignmentGrid"))
        .child(
            alignment_grid()
                .absolute()
                .inset_0()
                .horizontal_step(d.grid_step)
                .vertical_step(d.grid_step),
        );
    page(
        "Developer tools",
        "Use Tab or click an action to inspect the focused element.",
    )
    .child(example_section(
        "FocusTracker",
        row().child(actions).child(tracker),
        None,
    ))
    .child(example_section(
        "AlignmentGrid",
        row().child(guide).child(setting(
            cx,
            "Grid step",
            d.grid_step,
            8.,
            64.,
            4.,
            |d, v| d.extra.grid_step = v,
        )),
        None,
    ))
    .into_any_element()
}
pub(crate) fn tiles(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra;
    let axis = if d.vertical {
        PanelOrientation::Vertical
    } else {
        PanelOrientation::Horizontal
    };
    let owner = cx.entity();
    let options = row()
        .child(setting(cx, "Cell spacing", d.gap, 0., 24., 1., |d, v| {
            d.extra.gap = v
        }))
        .child(anchored(
            "layout-direction",
            144.,
            32.,
            toggle_switch("vertical-layout")
                .on(d.vertical)
                .labels("Horizontal", "Vertical")
                .on_change(move |v, _, cx| {
                    owner.update(cx, |app, cx| {
                        app.toolkit.extra.vertical = v;
                        cx.notify()
                    })
                }),
        ));
    let equal = equal_panel()
        .orientation(axis)
        .w(px(456.))
        .h(px(if d.vertical { 208. } else { 56. }))
        .spacing(d.gap)
        .children(
            ["Files", "Shared", "Favorites", "Recent"]
                .into_iter()
                .enumerate()
                .map(|(i, s)| tile(i, s)),
        );
    let mut grid = variable_sized_wrap_grid()
        .w(px(456.))
        .h(px(240.))
        .item_width(76.)
        .item_height(48.)
        .orientation(axis);
    for i in 0..15 {
        grid = grid.cell_span(
            if i == 0 || i == 6 { 2 } else { 1 },
            if i == 0 || i == 4 { 2 } else { 1 },
            div()
                .size_full()
                .p(px(2.))
                .child(tile(i, format!("{}", i + 1))),
        );
    }
    let panel = layout_panel()
        .w(px(456.))
        .h(px(172.))
        .padding(8.)
        .border_thickness(1.)
        .border_brush(cx.fluent_theme().colors.card_stroke_default)
        .corner_radius(8.)
        .layout(WrapLayout::fixed(94., 34.).spacing(d.gap))
        .children((0..9).map(|i| tile(i, (i + 1).to_string())));
    page(
        "Tile layouts",
        "Compare equal tracks, variable spans and a reusable wrapping layout.",
    )
    .child(options)
    .child(example_section("EqualPanel", equal, None))
    .child(example_section("VariableSizedWrapGrid", grid, None))
    .child(example_section("LayoutPanel with WrapLayout", panel, None))
    .into_any_element()
}
pub(crate) fn parallax(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra;
    let owl = FluentImageSource::from_bytes(
        "parallax-owl",
        include_bytes!("../../assets/Owl.jpg").as_slice(),
    );
    let back = parallax_view()
        .size_full()
        .source(d.viewer.clone())
        .vertical_shift(d.shift)
        .child(
            fluent_image(owl)
                .id("parallax-photo")
                .size(460., 260. + d.shift.abs())
                .stretch(ImageStretch::UniformToFill),
        );
    let cards = div()
        .flex()
        .flex_col()
        .gap(px(136.))
        .pt(px(176.))
        .pb(px(24.))
        .px(px(16.))
        .children(
            [
                "A closer look",
                "Feather patterns",
                "Eyes in the dark",
                "Back to the canopy",
            ]
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                div()
                    .h(px(60.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(18.))
                    .rounded(px(6.))
                    .bg(rgba_bytes(18, 27, 36, 190))
                    .child(
                        fluent_text(format!("0{}     {label}", i + 1))
                            .style(TypeStyle::Subtitle)
                            .color(gpui::white()),
                    )
            }),
        );
    let foreground = scroll_viewer("owl-scroll")
        .handle(d.viewer.clone())
        .h(260.)
        .on_view_changing(|_, w, _| w.refresh())
        .child(cards);
    let scene = anchored(
        "owl-viewport",
        460.,
        260.,
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(back)
            .child(div().absolute().inset_0().child(foreground)),
    );
    let viewer = d.viewer.clone();
    let pos = d.viewer.view();
    let options = row()
        .child(setting(
            cx,
            "Vertical shift",
            d.shift,
            -200.,
            200.,
            10.,
            |d, v| d.extra.shift = v,
        ))
        .child(anchored(
            "parallax-offset",
            240.,
            60.,
            div()
                .flex()
                .flex_col()
                .child(fluent_text("Scroll position"))
                .child(
                    slider("parallax-progress")
                        .accessible_name("Scroll position")
                        .show_value(false)
                        .width(240.)
                        .range(0., 100.)
                        .value(pos.vertical_offset / pos.scrollable_height().max(1.) * 100.)
                        .on_change(move |v, w, _| {
                            viewer.scroll_to_vertical_offset(
                                v * viewer.view().scrollable_height() / 100.,
                                w,
                            )
                        }),
                ),
        ));
    let description = "Scroll the photograph or drag the position slider. Negative shifts reverse the background direction.";
    page("ParallaxView", description)
        .child(example_section(
            "ScrollViewer source",
            div()
                .flex()
                .flex_col()
                .gap(px(18.))
                .child(scene)
                .child(options),
            Some(format!("Vertical offset  {:.0} DIP", pos.vertical_offset)),
        ))
        .into_any_element()
}
