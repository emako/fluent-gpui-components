use fluent_gpui_components::{
    ButtonStyle, CheckState, FluentAnimator, MenuFlyout, MenuFlyoutEntry, PopupAnimStyle,
    PopupPlacement, SliderSnap, TickPlacement, anchor_bounds_tracker, anim_key, button, checkbox,
    color_picker, combo_box, compute_popup_position, copy_button, dropdown_button,
    eval_popup_menu_frame_directed, hyperlink_button, icon_button, menu_flyout, radio_button,
    radio_buttons, rating_control, repeat_button, rgb_bytes, slider, split_button,
    step_popup_open_progress, toggle_button, toggle_split_button, toggle_switch, with_tooltip,
};
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Styled, Window,
    anchored, deferred, div, point, px,
};

use crate::pages::home_settings::{example_section, page_header};
use crate::state::GalleryApp;

pub fn render_button(app: &GalleryApp, w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let v3 = cx.entity().clone();
    let v4 = cx.entity().clone();
    let v5 = cx.entity().clone();
    let v6 = cx.entity().clone();
    let v7 = cx.entity().clone();

    let dd_key = anim_key(&ElementId::Name("dd-btn-anchor".into()));
    let mut dd_col = div().relative().flex().flex_col().gap(px(4.0)).child(
        div()
            .relative()
            .child(
                dropdown_button("dd-btn", format!("Email: {}", app.dropdown_choice))
                    .icon("Mail")
                    .on_click(move |_, cx| {
                        v6.update(cx, |a, cx| {
                            a.dropdown_open = !a.dropdown_open;
                            cx.notify();
                        });
                    }),
            )
            .child(anchor_bounds_tracker(dd_key)),
    );
    let dd_fly_id = ElementId::Name("dd-flyout".into());
    let dd_fly_key = anim_key(&dd_fly_id);
    if let Some((eased, _)) =
        step_popup_open_progress(dd_fly_key, app.dropdown_open, PopupAnimStyle::Menu, w, cx)
    {
        if let Some(anchor) = FluentAnimator::anchor_bounds(dd_key, cx) {
            let choices = ["Send", "Reply", "Reply all", "Forward"];
            let entries: Vec<MenuFlyoutEntry> =
                choices.iter().map(|c| MenuFlyoutEntry::item(*c)).collect();
            let full_h = MenuFlyout::estimated_height(&entries);
            let pos = compute_popup_position(
                anchor,
                220.0,
                full_h,
                PopupPlacement::BottomEdgeLeft,
                w.viewport_size(),
            );
            let upward = pos.final_placement.is_top();
            let reveal = eval_popup_menu_frame_directed(full_h, eased, upward);
            let draw_y = if upward && eased < 0.999 {
                pos.y + (full_h - reveal.visible_h)
            } else {
                pos.y
            };
            let v_dismiss = cx.entity().clone();
            dd_col = dd_col.child(
                deferred(
                    anchored()
                        .position(point(px(pos.x), px(draw_y)))
                        .snap_to_window()
                        .child(
                            div()
                                .on_mouse_down_out(move |ev, _, cx| {
                                    if anchor.contains(&ev.position) {
                                        return;
                                    }
                                    v_dismiss.update(cx, |a, cx| {
                                        a.dropdown_open = false;
                                        cx.notify();
                                    });
                                })
                                .child(
                                    menu_flyout(dd_fly_id, entries)
                                        .upward(upward)
                                        .progress(eased)
                                        .on_select(move |idx, _, cx| {
                                            let picked = choices[idx].to_string();
                                            v7.update(cx, |a, cx| {
                                                a.dropdown_choice = picked;
                                                a.dropdown_open = false;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                .with_priority(10),
            );
        } else {
            FluentAnimator::schedule_frame(w, cx);
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Button",
            "Standard, Accent, Subtle, Icon, Toggle, Repeat, Hyperlink, and DropDown buttons.",
        ))
        .child(example_section(
            "Standard, Accent, Subtle, Icon, and Disabled buttons.",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(button("btn-std", "Standard").on_click(move |_, cx| {
                    v1.update(cx, |a, cx| {
                        a.btn_clicks += 1;
                        cx.notify();
                    });
                }))
                .child(button("btn-acc", "Accent").accent().on_click(move |_, cx| {
                    v2.update(cx, |a, cx| {
                        a.btn_clicks += 1;
                        cx.notify();
                    });
                }))
                .child(button("btn-sub", "Subtle").subtle().on_click(move |_, cx| {
                    v3.update(cx, |a, cx| {
                        a.btn_clicks += 1;
                        cx.notify();
                    });
                }))
                .child(icon_button("btn-ico", "Heart").style(ButtonStyle::Default))
                .child(button("btn-dis", "Disabled").enabled(false)),
            Some(format!("Clicks: {}", app.btn_clicks)),
        ))
        .child(example_section(
            "CopyButton",
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child("Fluent GPUI Gallery")
                .child(with_tooltip(
                    "btn-copy-tip",
                    copy_button("btn-copy", "Fluent GPUI Gallery"),
                    "Copy to clipboard",
                )),
            None,
        ))
        .child(example_section(
            "ToggleButton, RepeatButton, and HyperlinkButton.",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(
                    toggle_button("btn-tog", "Bold")
                        .icon("Font")
                        .checked(app.toggle_btn_checked)
                        .on_change(move |v, _, cx| {
                            v4.update(cx, |a, cx| {
                                a.toggle_btn_checked = v;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    repeat_button("btn-rep", "Repeat +1")
                        .icon("Add")
                        .on_click(move |_, cx| {
                            v5.update(cx, |a, cx| {
                                a.repeat_clicks += 1;
                                cx.notify();
                            });
                        }),
                )
                .child(hyperlink_button("btn-link", "Learn Fluent Design")),
            Some(format!(
                "Toggle: {} | Repeat: {}",
                if app.toggle_btn_checked { "On" } else { "Off" },
                app.repeat_clicks
            )),
        ))
        .child(example_section(
            "DropDownButton with anchored MenuFlyout.",
            dd_col,
            Some(format!("Selected action: {}", app.dropdown_choice)),
        ))
        .into_any_element()
}

pub fn render_split(app: &GalleryApp, w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let swatches = [
        ("Fluent Blue", rgb_bytes(0, 95, 184)),
        ("Emerald", rgb_bytes(0x10, 0x7C, 0x10)),
        ("Crimson", rgb_bytes(0xC4, 0x2B, 0x1C)),
        ("Purple", rgb_bytes(0x88, 0x17, 0x98)),
    ];
    let (name, swatch) = swatches[app.split_swatch_idx % swatches.len()];
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let v3 = cx.entity().clone();

    let sp_key = anim_key(&ElementId::Name("split-btn-anchor".into()));
    let mut col = div().relative().flex().flex_col().gap(px(6.0)).child(
        div()
            .relative()
            .child(
                split_button("split-btn", name)
                    .swatch(swatch)
                    .on_primary(move |_, cx| {
                        v1.update(cx, |a, cx| {
                            a.split_clicks += 1;
                            cx.notify();
                        });
                    })
                    .on_secondary(move |_, cx| {
                        v2.update(cx, |a, cx| {
                            a.split_flyout_open = !a.split_flyout_open;
                            cx.notify();
                        });
                    }),
            )
            .child(anchor_bounds_tracker(sp_key)),
    );

    let sp_fly_id = ElementId::Name("split-fly".into());
    let sp_fly_key = anim_key(&sp_fly_id);
    if let Some((eased, _)) = step_popup_open_progress(
        sp_fly_key,
        app.split_flyout_open,
        PopupAnimStyle::Menu,
        w,
        cx,
    ) {
        if let Some(anchor) = FluentAnimator::anchor_bounds(sp_key, cx) {
            let entries: Vec<MenuFlyoutEntry> = swatches
                .iter()
                .map(|(n, _)| MenuFlyoutEntry::item(*n))
                .collect();
            let full_h = MenuFlyout::estimated_height(&entries);
            let pos = compute_popup_position(
                anchor,
                220.0,
                full_h,
                PopupPlacement::BottomEdgeLeft,
                w.viewport_size(),
            );
            let upward = pos.final_placement.is_top();
            let reveal = eval_popup_menu_frame_directed(full_h, eased, upward);
            let draw_y = if upward && eased < 0.999 {
                pos.y + (full_h - reveal.visible_h)
            } else {
                pos.y
            };
            let v_dismiss = cx.entity().clone();
            col = col.child(
                deferred(
                    anchored()
                        .position(point(px(pos.x), px(draw_y)))
                        .snap_to_window()
                        .child(
                            div()
                                .on_mouse_down_out(move |ev, _, cx| {
                                    if anchor.contains(&ev.position)
                                        && ev.position.x >= anchor.right() - px(31.0)
                                    {
                                        return;
                                    }
                                    v_dismiss.update(cx, |a, cx| {
                                        a.split_flyout_open = false;
                                        cx.notify();
                                    });
                                })
                                .child(
                                    menu_flyout(sp_fly_id, entries)
                                        .upward(upward)
                                        .progress(eased)
                                        .on_select(move |idx, _, cx| {
                                            v3.update(cx, |a, cx| {
                                                a.split_swatch_idx = idx;
                                                a.split_flyout_open = false;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                .with_priority(10),
            );
        } else {
            FluentAnimator::schedule_frame(w, cx);
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "SplitButton",
            "Combines a primary invoke action with a secondary dropdown flyout.",
        ))
        .child(example_section(
            "Color swatch SplitButton.",
            col,
            Some(format!("Color: {name} | Applied {}x", app.split_clicks)),
        ))
        .into_any_element()
}

pub fn render_toggle_split(
    app: &GalleryApp,
    w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let modes = ["Bullets", "Numbered", "Check list"];
    let cur = modes[app.toggle_split_mode % modes.len()];
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let v3 = cx.entity().clone();

    let tsp_key = anim_key(&ElementId::Name("tsplit-btn-anchor".into()));
    let mut col = div().relative().flex().flex_col().gap(px(6.0)).child(
        div()
            .relative()
            .child(
                toggle_split_button("tsplit-btn", cur)
                    .icon("List")
                    .checked(app.toggle_split_on)
                    .on_primary(move |_, cx| {
                        v1.update(cx, |a, cx| {
                            a.toggle_split_on = !a.toggle_split_on;
                            cx.notify();
                        });
                    })
                    .on_secondary(move |_, cx| {
                        v2.update(cx, |a, cx| {
                            a.toggle_split_open = !a.toggle_split_open;
                            cx.notify();
                        });
                    }),
            )
            .child(anchor_bounds_tracker(tsp_key)),
    );

    let tsp_fly_id = ElementId::Name("tsplit-fly".into());
    let tsp_fly_key = anim_key(&tsp_fly_id);
    if let Some((eased, _)) = step_popup_open_progress(
        tsp_fly_key,
        app.toggle_split_open,
        PopupAnimStyle::Menu,
        w,
        cx,
    ) {
        if let Some(anchor) = FluentAnimator::anchor_bounds(tsp_key, cx) {
            let entries: Vec<MenuFlyoutEntry> =
                modes.iter().map(|m| MenuFlyoutEntry::item(*m)).collect();
            let full_h = MenuFlyout::estimated_height(&entries);
            let pos = compute_popup_position(
                anchor,
                220.0,
                full_h,
                PopupPlacement::BottomEdgeLeft,
                w.viewport_size(),
            );
            let upward = pos.final_placement.is_top();
            let reveal = eval_popup_menu_frame_directed(full_h, eased, upward);
            let draw_y = if upward && eased < 0.999 {
                pos.y + (full_h - reveal.visible_h)
            } else {
                pos.y
            };
            let v_dismiss = cx.entity().clone();
            col = col.child(
                deferred(
                    anchored()
                        .position(point(px(pos.x), px(draw_y)))
                        .snap_to_window()
                        .child(
                            div()
                                .on_mouse_down_out(move |ev, _, cx| {
                                    if anchor.contains(&ev.position)
                                        && ev.position.x >= anchor.right() - px(31.0)
                                    {
                                        return;
                                    }
                                    v_dismiss.update(cx, |a, cx| {
                                        a.toggle_split_open = false;
                                        cx.notify();
                                    });
                                })
                                .child(
                                    menu_flyout(tsp_fly_id, entries)
                                        .upward(upward)
                                        .progress(eased)
                                        .on_select(move |idx, _, cx| {
                                            v3.update(cx, |a, cx| {
                                                a.toggle_split_mode = idx;
                                                a.toggle_split_on = true;
                                                a.toggle_split_open = false;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                .with_priority(10),
            );
        } else {
            FluentAnimator::schedule_frame(w, cx);
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ToggleSplitButton",
            "A SplitButton whose primary half toggles on and off.",
        ))
        .child(example_section(
            "List formatting ToggleSplitButton.",
            col,
            Some(format!(
                "Active: {} ({cur})",
                if app.toggle_split_on { "Yes" } else { "No" }
            )),
        ))
        .into_any_element()
}

pub fn render_checkbox(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let tri_label = match app.checkbox_tri {
        CheckState::Unchecked => "Unchecked",
        CheckState::Checked => "Checked",
        CheckState::Indeterminate => "Indeterminate",
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "CheckBox",
            "Two-state and three-state Fluent checkboxes with disabled states.",
        ))
        .child(example_section(
            "Two-state CheckBox.",
            div()
                .flex()
                .items_center()
                .gap(px(20.0))
                .child(
                    checkbox("cb-basic", "Enable preview animations")
                        .checked(app.checkbox_basic)
                        .on_change(move |v, _, cx| {
                            v1.update(cx, |a, cx| {
                                a.checkbox_basic = v;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    checkbox("cb-dis", "Disabled checked")
                        .checked(true)
                        .enabled(false),
                ),
            Some(format!("Checked: {}", app.checkbox_basic)),
        ))
        .child(example_section(
            "Three-state CheckBox.",
            checkbox("cb-tri", "Select all plugins")
                .three_state(true)
                .state(app.checkbox_tri)
                .on_state_change(move |st, _, cx| {
                    v2.update(cx, |a, cx| {
                        a.checkbox_tri = st;
                        cx.notify();
                    });
                }),
            Some(format!("State: {tri_label}")),
        ))
        .into_any_element()
}

pub fn render_color_picker(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v = cx.entity().clone();
    let rgba: gpui::Rgba = app.picker_color.into();
    let out = format!(
        "#{:02X}{:02X}{:02X} ({:.0}%)",
        (rgba.r * 255.0).round() as u8,
        (rgba.g * 255.0).round() as u8,
        (rgba.b * 255.0).round() as u8,
        rgba.a * 100.0
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ColorPicker",
            "Interactive spectrum grid, hue strip, alpha opacity slider, and Fluent presets.",
        ))
        .child(example_section(
            "Pick a color from the spectrum, hue strip, or swatches.",
            color_picker("cp-main", app.picker_color).on_change(move |c, _, cx| {
                v.update(cx, |a, cx| {
                    a.picker_color = c;
                    cx.notify();
                });
            }),
            Some(out),
        ))
        .into_any_element()
}

pub fn render_combo(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    const COLORS: [&str; 4] = ["Blue", "Green", "Red", "Yellow"];
    const FONTS: [&str; 28] = [
        "Arial",
        "Bahnschrift",
        "Cambria",
        "Candara",
        "Comic Sans MS",
        "Consolas",
        "Constantia",
        "Corbel",
        "Courier New",
        "Ebrima",
        "Gabriola",
        "Gadugi",
        "Georgia",
        "Impact",
        "Lucida Console",
        "MS Gothic",
        "MV Boli",
        "Marlett",
        "Segoe Print",
        "Segoe Script",
        "Segoe UI",
        "SimSun",
        "Sylfaen",
        "Symbol",
        "Tahoma",
        "Times New Roman",
        "Trebuchet MS",
        "Verdana",
    ];

    let picked_color = app
        .combo_color_selected
        .and_then(|i| COLORS.get(i))
        .map(|s| format!("Selected: {s}"))
        .unwrap_or_else(|| "Nothing selected yet".to_owned());

    let picked_font = app
        .combo_font_selected
        .and_then(|i| FONTS.get(i))
        .map(|s| format!("Selected: {s}"))
        .unwrap_or_else(|| "Nothing selected yet".to_owned());

    let edit_out = if let Some(sel) = app.combo_edit_selected.and_then(|i| COLORS.get(i)) {
        format!("Selected: {sel}")
    } else if !app.combo_edit_submitted.is_empty() {
        format!("Submitted: {}", app.combo_edit_submitted)
    } else {
        "Nothing submitted yet".to_owned()
    };

    let vc_tog = cx.entity().clone();
    let vc_sel = cx.entity().clone();
    let vf_tog = cx.entity().clone();
    let vf_sel = cx.entity().clone();
    let ve_tog = cx.entity().clone();
    let ve_sel = cx.entity().clone();
    let ve_sub = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ComboBox",
            "Use a ComboBox to let the user pick one item from a drop-down list.",
        ))
        .child(example_section(
            "A ComboBox with items defined inline.",
            combo_box("combo-color", COLORS)
                .placeholder("Pick a color")
                .selected(app.combo_color_selected)
                .open(app.combo_color_open)
                .on_toggle(move |open, _, cx| {
                    vc_tog.update(cx, |a, cx| {
                        a.combo_color_open = open;
                        if open {
                            a.combo_font_open = false;
                            a.combo_edit_open = false;
                        }
                        cx.notify();
                    });
                })
                .on_select(move |idx, _, cx| {
                    vc_sel.update(cx, |a, cx| {
                        a.combo_color_selected = Some(idx);
                        a.combo_color_open = false;
                        cx.notify();
                    });
                }),
            Some(picked_color),
        ))
        .child(example_section(
            "A ComboBox with a long scrolling list.",
            combo_box("combo-font", FONTS)
                .placeholder("Pick a font")
                .selected(app.combo_font_selected)
                .open(app.combo_font_open)
                .on_toggle(move |open, _, cx| {
                    vf_tog.update(cx, |a, cx| {
                        a.combo_font_open = open;
                        if open {
                            a.combo_color_open = false;
                            a.combo_edit_open = false;
                        }
                        cx.notify();
                    });
                })
                .on_select(move |idx, _, cx| {
                    vf_sel.update(cx, |a, cx| {
                        a.combo_font_selected = Some(idx);
                        a.combo_font_open = false;
                        cx.notify();
                    });
                }),
            Some(picked_font),
        ))
        .child(example_section(
            "An editable ComboBox: type to highlight a match, press Enter to submit any text.",
            combo_box("combo-edit", COLORS)
                .placeholder("Type or pick a color")
                .editable(app.combo_edit_input.clone())
                .selected(app.combo_edit_selected)
                .open(app.combo_edit_open)
                .on_toggle(move |open, _, cx| {
                    ve_tog.update(cx, |a, cx| {
                        a.combo_edit_open = open;
                        if open {
                            a.combo_color_open = false;
                            a.combo_font_open = false;
                        }
                        cx.notify();
                    });
                })
                .on_select(move |idx, _, cx| {
                    ve_sel.update(cx, |a, cx| {
                        a.combo_edit_selected = Some(idx);
                        a.combo_edit_submitted.clear();
                        a.combo_edit_open = false;
                        cx.notify();
                    });
                })
                .on_submit(move |text, _, cx| {
                    ve_sub.update(cx, |a, cx| {
                        a.combo_edit_selected = None;
                        a.combo_edit_submitted = text.to_string();
                        a.combo_edit_open = false;
                        cx.notify();
                    });
                }),
            Some(edit_out),
        ))
        .into_any_element()
}

pub fn render_radio(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let opts = ["Option A", "Option B", "Option C"];
    let mut col = div().flex().flex_col().gap(px(4.0));
    for (i, label) in opts.iter().enumerate() {
        let v = cx.entity().clone();
        col = col.child(
            radio_button(format!("rb-s-{i}"), *label)
                .checked(app.radio_single == i)
                .on_select(move |_, cx| {
                    v.update(cx, |a, cx| {
                        a.radio_single = i;
                        cx.notify();
                    });
                }),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "RadioButton",
            "Mutually exclusive circular selection controls.",
        ))
        .child(example_section(
            "Individual RadioButtons.",
            col,
            Some(format!("Selected: {}", opts[app.radio_single])),
        ))
        .into_any_element()
}

pub fn render_radio_buttons(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let opts = ["Green", "Blue", "Red", "Orange"];
    let v = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "RadioButtons",
            "Grouped RadioButtons container with header and horizontal/vertical layout.",
        ))
        .child(example_section(
            "Horizontal RadioButtons group.",
            radio_buttons("rbg-color", opts)
                .header("Background accent")
                .horizontal(true)
                .selected(app.radio_group)
                .on_select(move |i, _, cx| {
                    v.update(cx, |a, cx| {
                        a.radio_group = i;
                        cx.notify();
                    });
                }),
            Some(format!("Selected: {}", opts[app.radio_group])),
        ))
        .into_any_element()
}

pub fn render_rating(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v = cx.entity().clone();
    let out = if app.rating_val >= 0.0 {
        format!("Value: {:.0}", app.rating_val)
    } else {
        "Unset (-1). Click a star to rate.".to_owned()
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "RatingControl",
            "A star strip: hovering previews the prospective rating under the pointer, a click commits, and re-clicking the current rating clears it back to unset (-1).",
        ))
        .child(example_section(
            "An interactive RatingControl with a caption.",
            rating_control("rt-main")
                .value(app.rating_val)
                .clearable(true)
                .caption("Your rating")
                .on_change(move |val, _, cx| {
                    v.update(cx, |a, cx| {
                        a.rating_val = val;
                        cx.notify();
                    });
                }),
            Some(out),
        ))
        .child(example_section(
            "Read-only, displaying a fractional average as a partial fill.",
            rating_control("rt-ro")
                .value(3.5)
                .read_only(true)
                .caption("154 ratings"),
            Some("Value: 3.5".to_owned()),
        ))
        .into_any_element()
}

pub fn render_slider(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_basic = cx.entity().clone();
    let v_step = cx.entity().clone();
    let v_tick = cx.entity().clone();
    let v_vert = cx.entity().clone();
    let v_range = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Slider",
            "Use a Slider when users should be able to set a value along a continuous or stepped range.",
        ))
        .child(example_section(
            "A simple Slider.",
            slider("sl-basic")
                .width(300.0)
                .value(app.slider_basic)
                .show_value(false)
                .on_change(move |val, _, cx| {
                    v_basic.update(cx, |a, cx| {
                        a.slider_basic = val;
                        cx.notify();
                    });
                }),
            Some(format!("{:.0}", app.slider_basic)),
        ))
        .child(example_section(
            "A Slider with range and steps specified.",
            slider("sl-step")
                .width(300.0)
                .range(500.0, 1000.0)
                .value(app.slider_step)
                .step(10.0)
                .small_change(10.0)
                .large_change(100.0)
                .show_value(false)
                .on_change(move |val, _, cx| {
                    v_step.update(cx, |a, cx| {
                        a.slider_step = val;
                        cx.notify();
                    });
                }),
            Some(format!("{:.0}", app.slider_step)),
        ))
        .child(example_section(
            "A Slider with tick marks.",
            slider("sl-tick")
                .width(300.0)
                .value(app.slider_tick)
                .tick(20.0)
                .tick_placement(TickPlacement::Outside)
                .snap_to(SliderSnap::Ticks)
                .show_value(false)
                .on_change(move |val, _, cx| {
                    v_tick.update(cx, |a, cx| {
                        a.slider_tick = val;
                        cx.notify();
                    });
                }),
            Some(format!("{:.0}", app.slider_tick)),
        ))
        .child(example_section(
            "A vertical Slider: arrow keys move it, the minimum sits at the bottom.",
            slider("sl-vert")
                .vertical(true)
                .height(180.0)
                .value(app.slider_vert)
                .tick(20.0)
                .tick_placement(TickPlacement::Outside)
                .show_value(false)
                .on_change(move |val, _, cx| {
                    v_vert.update(cx, |a, cx| {
                        a.slider_vert = val;
                        cx.notify();
                    });
                }),
            Some(format!("{:.0}", app.slider_vert)),
        ))
        .child(example_section(
            "A range Slider: two thumbs that cannot cross, each reachable with Tab.",
            slider("sl-range")
                .width(300.0)
                .range_values(app.slider_lo, app.slider_hi)
                .tick(10.0)
                .tick_placement(TickPlacement::Outside)
                .show_value(false)
                .on_range(move |lo, hi, _, cx| {
                    v_range.update(cx, |a, cx| {
                        a.slider_lo = lo;
                        a.slider_hi = hi;
                        cx.notify();
                    });
                }),
            Some(format!("{:.0} - {:.0}", app.slider_lo, app.slider_hi)),
        ))
        .into_any_element()
}

pub fn render_toggle(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ToggleSwitch",
            "Physical switch control for immediate boolean settings.",
        ))
        .child(example_section(
            "Interactive ToggleSwitches.",
            div()
                .flex()
                .flex_wrap()
                .gap(px(28.0))
                .child(
                    toggle_switch("ts-wifi")
                        .header("Wi-Fi")
                        .on(app.switch_wifi)
                        .on_change(move |v, _, cx| {
                            v1.update(cx, |a, cx| {
                                a.switch_wifi = v;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    toggle_switch("ts-bt")
                        .header("Bluetooth")
                        .labels("Disconnected", "Connected")
                        .on(app.switch_bt)
                        .on_change(move |v, _, cx| {
                            v2.update(cx, |a, cx| {
                                a.switch_bt = v;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    toggle_switch("ts-dis")
                        .header("Disabled")
                        .on(true)
                        .enabled(false),
                ),
            Some(format!(
                "Wi-Fi: {} | Bluetooth: {}",
                if app.switch_wifi { "On" } else { "Off" },
                if app.switch_bt {
                    "Connected"
                } else {
                    "Disconnected"
                }
            )),
        ))
        .into_any_element()
}
