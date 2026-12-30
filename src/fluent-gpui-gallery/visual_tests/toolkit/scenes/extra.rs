use super::*;
impl Capture {
    pub(super) fn prepare_extra(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.name == "RangeMotion" {
            let step = self.step;
            let state = step.saturating_sub(1) / 17;
            if step == 0 {
                FluentAnimator::hold_reference_frame(true, cx);
                FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
            } else {
                FluentAnimator::set_override(ReducedMotionOverride::ForceOn, cx);
                FluentAnimator::advance_reference_frame(std::time::Duration::from_millis(16), cx);
            }
            set_slider_reference_state(
                "range-motion".into(),
                step != 0 && state != 3,
                state == 1,
                w,
                cx,
            );
        } else if self.step == 0 {
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
            FluentAnimator::hold_reference_frame(false, cx);
        }
    }
    pub(super) fn extra(&self) -> AnyElement {
        use PanelOrientation::{Horizontal, Vertical};
        let (i, t) = (self.step, self.t);
        let color = rgba_bytes(
            span(t, 34., 234.) as u8,
            96,
            span(t, 205., 55.) as u8,
            span(t, 95., 255.) as u8,
        );
        match self.name {
            "ImageCropperThumb" => {
                let (x, y) = (span(t, 24., 160.), span(t, 24., 84.));
                let mut root = host(420., 216.).relative().bg(rgb(0x456989));
                for (k, (x, y)) in [(x, y), (x, 216. - y), (420. - x, y), (420. - x, 216. - y)]
                    .into_iter()
                    .enumerate()
                {
                    root = root.child(image_cropper_thumb(("crop-handle", k)).x(x).y(y));
                }
                root.into_any_element()
            }
            "TokenizingTextBoxItem" => div()
                .flex()
                .gap(px(8.))
                .children(["Design", "Photos", "Music"].into_iter().enumerate().map(
                    |(k, label)| {
                        tokenizing_text_box_item(("tag", k), label)
                            .selected(k == i % 3)
                            .enabled(i < 3 || k != 1)
                    },
                ))
                .into_any_element(),
            "RangeMotion" => range_selector("range-motion")
                .maximum(100.)
                .range_start(25.)
                .range_end(75.)
                .width(384.)
                .into_any_element(),
            "ContentControl" | "ContentPresenter" | "UserControl" => {
                let child = tile(i, "Content").w(px(112.)).h(px(52.));
                let aligns = [
                    ContentAlignment::Start,
                    ContentAlignment::Center,
                    ContentAlignment::End,
                ];
                match self.name {
                    "UserControl" => user_control("user", child).into_any_element(),
                    "ContentControl" => content_control("content", child)
                        .w(px(400.))
                        .h(px(220.))
                        .padding(12.)
                        .horizontal_content_alignment(aligns[i % 3])
                        .vertical_content_alignment(aligns[i / 3])
                        .into_any_element(),
                    _ => content_presenter(child)
                        .w(px(400.))
                        .h(px(220.))
                        .padding(12.)
                        .horizontal_content_alignment(aligns[i % 3])
                        .vertical_content_alignment(aligns[i / 3])
                        .into_any_element(),
                }
            }
            "CarouselPanel" => host(240., 240.)
                .child(
                    items_control("carousel", 5, move |k| tile(i + k, k.to_string()))
                        .height(240.)
                        .items_panel(CarouselPanel::default().item_extent(48.)),
                )
                .into_any_element(),
            "AppBarButtons" => div()
                .flex()
                .child(app_bar_button("new", "New", "Add").is_compact(i >= 3))
                .child(AppBarSeparator::default().is_compact(i >= 3))
                .child(app_bar_toggle_button("pin", "Pin", "Pin", i % 3 == 1).is_compact(i >= 3))
                .child(
                    app_bar_button("save", "Save", "Save")
                        .is_compact(i >= 3)
                        .enabled(i % 3 != 2),
                )
                .into_any_element(),
            "InfoBarPanel" => {
                let mut panel = info_bar_panel()
                    .w(px(span(t, 300., 556.)))
                    .h(px(188.))
                    .horizontal_orientation_padding(gpui::Edges::all(px(8.)))
                    .vertical_orientation_padding(gpui::Edges::all(px(16.)));
                for (k, width) in [96., 204., 104.].into_iter().enumerate() {
                    panel = panel.item(
                        number(k).w(px(width)).h(px(44.)),
                        gpui::Edges {
                            left: px(8.),
                            right: px(8.),
                            ..Default::default()
                        },
                        gpui::Edges {
                            top: px(4.),
                            bottom: px(4.),
                            ..Default::default()
                        },
                    );
                }
                panel.into_any_element()
            }
            "Thumb" => host(480., 60.)
                .relative()
                .child(
                    thumb("grip-thumb")
                        .absolute()
                        .left(px(span(t, 0., 448.)))
                        .top(px(14.))
                        .size(px(32.))
                        .background(rgb(0x2783ad)),
                )
                .into_any_element(),
            "AppBar" => host(480., if i % 2 == 0 { 48. } else { 24. })
                .child(
                    app_bar("appbar")
                        .closed_display_mode(if i % 2 == 0 {
                            CommandBarClosedDisplayMode::Compact
                        } else {
                            CommandBarClosedDisplayMode::Minimal
                        })
                        .content(tile(i, "Workspace").w(px(184.)).h(px(32.))),
                )
                .into_any_element(),
            "Hub" => host(560., 280.)
                .child(
                    hub("hub")
                        .header("Library")
                        .default_section_index(i % 3)
                        .sections(
                            ["Albums", "Artists", "Playlists"]
                                .into_iter()
                                .map(|s| HubSection::new(s).is_header_interactive(i > 2)),
                        ),
                )
                .into_any_element(),
            "ItemsRepeaterScrollHost" => host(360., 240.)
                .child(items_repeater_scroll_host(
                    scroll_viewer("host-view")
                        .h(240.)
                        .handle(self.host_view.clone())
                        .vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .w_full()
                                .children((0..10).map(|k| number(k).h(px(60.)).flex_none())),
                        ),
                ))
                .into_any_element(),
            "ItemsControl"
            | "ItemsStackPanel"
            | "ItemsWrapGrid"
            | "WrapGrid"
            | "VirtualizingStackPanel" => {
                let wrap = self.name.ends_with("Grid");
                let axis = if i < 4 && self.name != "ItemsControl" {
                    Horizontal
                } else {
                    Vertical
                };
                let extent = if axis == Horizontal { 82. } else { 48. };
                let panel: ItemsPanel = match self.name {
                    "WrapGrid" => WrapGrid::default()
                        .orientation(axis)
                        .maximum_rows_or_columns(3 + i % 4)
                        .item_width(82.)
                        .item_height(48.)
                        .into(),
                    "ItemsWrapGrid" => ItemsWrapGrid::default()
                        .orientation(axis)
                        .maximum_rows_or_columns(3 + i % 4)
                        .item_width(82.)
                        .item_height(48.)
                        .into(),
                    "VirtualizingStackPanel" => VirtualizingStackPanel::default()
                        .orientation(axis)
                        .item_extent(extent)
                        .into(),
                    _ => ItemsStackPanel::default()
                        .orientation(axis)
                        .item_extent(extent)
                        .into(),
                };
                host(492., 240.)
                    .child(
                        items_control(self.name, if wrap { 14 } else { 5 }, move |k| {
                            host(82., 48.).p(px(2.)).child(tile(i + k, k.to_string()))
                        })
                        .height(240.)
                        .items_panel(panel),
                    )
                    .into_any_element()
            }
            "RangeSelector" => div()
                .flex()
                .items_center()
                .gap(px(54.))
                .child(
                    range_selector("horizontal")
                        .width(384.)
                        .maximum(100.)
                        .range_start(span(t, 5., 48.))
                        .range_end((98. - 46. * t).round()),
                )
                .child(
                    range_selector("vertical")
                        .height(240.)
                        .orientation(Vertical)
                        .maximum(100.)
                        .range_start(span(t, 32., 0.))
                        .range_end(span(t, 56., 100.)),
                )
                .into_any_element(),
            "EqualPanel" => equal_panel()
                .w(px(if i < 6 { 480. } else { 184. }))
                .h(px(if i < 6 { 48. } else { 264. }))
                .spacing((i % 6 * 4) as f32)
                .orientation(if i < 6 { Horizontal } else { Vertical })
                .children((0..4).map(number))
                .into_any_element(),
            "AlignmentGrid" => alignment_grid()
                .w(px(480.))
                .h(px(240.))
                .horizontal_step(12. + i as f32 * 4.)
                .vertical_step(54. - i as f32 * 4.)
                .line_brush(rgb(0x2783ad))
                .into_any_element(),
            "FocusTracker" => {
                let name = ["Create", "Edit", "Save", "Close"][i];
                div()
                    .relative()
                    .child(focus_tracker().is_active(true).w(px(248.)).target(
                        &self.focus,
                        FocusDetails {
                            name: name.into(),
                            control_type: "Button".into(),
                            automation_name: format!("{name} file").into(),
                            named_parent: "Actions".into(),
                        },
                    ))
                    .child(
                        div()
                            .absolute()
                            .opacity(0.)
                            .child(button("target", name).focus_handle(self.focus.clone())),
                    )
                    .into_any_element()
            }
            "ColorPreviewer" => color_previewer("preview")
                .w(px(392.))
                .h(px(64.))
                .show_accent_colors(i < 14)
                .hsv_color(HsvColor {
                    h: i as f32 * 20.,
                    s: 80.,
                    v: 75.,
                    a: 1.,
                })
                .into_any_element(),
            "ColorPickerSlider" => div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .children(
                    [
                        ColorChannel::Channel1,
                        ColorChannel::Channel2,
                        ColorChannel::Channel3,
                        ColorChannel::Alpha,
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(j, channel)| {
                        color_picker_slider(("channel", j))
                            .width(384.)
                            .color(rgb(0x2260cd))
                            .color_channel(channel)
                            .color_representation(if i < 11 {
                                ColorRepresentation::Hsva
                            } else {
                                ColorRepresentation::Rgba
                            })
                            .value(span(t, 0., 100.))
                    }),
                )
                .into_any_element(),
            "ColorPickerButton" => color_picker_button("button", color)
                .width(144.)
                .into_any_element(),
            "ToolkitColorPicker" => toolkit_color_picker("picker", color)
                .alpha_enabled(i >= 3)
                .show_accent_colors(i != 5)
                .panel(
                    [
                        ColorPickerPanel::Spectrum,
                        ColorPickerPanel::Palette,
                        ColorPickerPanel::Channels,
                    ][i % 3],
                )
                .into_any_element(),
            "ParallaxView" => parallax_view()
                .w(px(360.))
                .h(px(200.))
                .vertical_shift(160.)
                .vertical_source_offset_kind(ParallaxSourceOffsetKind::Absolute)
                .vertical_source_end_offset(800.)
                .source_view(ScrollViewState {
                    vertical_offset: 800. * t,
                    extent_height: 1000.,
                    viewport_height: 200.,
                    zoom_factor: 1.,
                    ..Default::default()
                })
                .child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .children((0..6).map(|k| number(k).h(px(60.)).flex_none())),
                )
                .into_any_element(),
            "VariableSizedWrapGrid" => {
                let mut grid = variable_sized_wrap_grid()
                    .item_width(60.)
                    .item_height(48.)
                    .w(px(480.))
                    .h(px(288.))
                    .maximum_rows_or_columns(6)
                    .orientation(if i < 6 { Horizontal } else { Vertical });
                for k in 0..14 {
                    grid = grid.cell_span(
                        if k == 6 - i % 6 { 2 } else { 1 },
                        if k == i % 6 { 3 } else { 1 },
                        div().size_full().p(px(2.)).child(number(k)),
                    );
                }
                grid.into_any_element()
            }
            name => panic!("Unknown toolkit fixture {name}"),
        }
    }
}
