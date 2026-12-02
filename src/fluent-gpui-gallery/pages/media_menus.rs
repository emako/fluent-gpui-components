use fluent_gpui_components::{
    ActiveFluentTheme, ButtonStyle, CommandBarItem, ConnectedKind, ConnectedRect, FluentAnimator,
    ImageStretch, ImplicitTarget, MenuBarGroup, MenuFlyoutEntry, NavTransitionKind,
    ReducedMotionOverride, ThemeTransitionKind, TypeStyle, anim_key, button, card, command_bar,
    content_dialog, fluent_image, fluent_text, hyperlink_button, lerpf, menu_bar, person_picture,
    prop_mask, radio_buttons, rgb_bytes, rgba_bytes, rgba_u32, teaching_tip,
};
use gpui::{
    AnyElement, Context, ElementId, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::pages::home_settings::{example_section, page_header};
use crate::state::GalleryApp;

pub fn render_image(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let modes = [
        ImageStretch::None,
        ImageStretch::Fill,
        ImageStretch::Uniform,
        ImageStretch::UniformToFill,
    ];
    let cur_idx = modes
        .iter()
        .position(|m| *m == app.image_stretch)
        .unwrap_or(2);
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Image",
            "Fluent image frame supporting None, Fill, Uniform, and UniformToFill stretch modes.",
        ))
        .child(example_section(
            "Switch stretch mode to inspect how content fits the frame.",
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    radio_buttons("img-stretch", ["None", "Fill", "Uniform", "UniformToFill"])
                        .horizontal(true)
                        .selected(cur_idx)
                        .on_select(move |i, _, cx| {
                            v.update(cx, |a, cx| {
                                a.image_stretch = modes[i];
                                cx.notify();
                            });
                        }),
                )
                .child(
                    fluent_image(260.0, 150.0)
                        .stretch(app.image_stretch)
                        .caption(app.image_stretch.label()),
                ),
            Some(format!("Stretch: {}", app.image_stretch.label())),
        ))
        .into_any_element()
}

pub fn render_person_picture(
    _app: &GalleryApp,
    _w: &mut Window,
    _cx: &mut Context<GalleryApp>,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "PersonPicture",
            "Circular user avatars with automatic initials, deterministic Fluent colors, and badges.",
        ))
        .child(example_section(
            "Sizes, initials, icon fallback, and notification badges.",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(20.0))
                .child(person_picture("Ada Lovelace").size(64.0).badge_number(3))
                .child(person_picture("Grace Hopper").size(56.0).badge_icon("Accept"))
                .child(person_picture("Linus Torvalds").size(48.0))
                .child(person_picture("QuickLook").initials("QL").size(44.0))
                .child(person_picture("").size(40.0)),
            None,
        ))
        .into_any_element()
}

/// 1:1 interactive port of `vendor/oxent/oxent/examples/gallery/pages/motion.rs`
/// driven at 60-120fps by `FluentAnimator` (`flux_motion_*.c` pure-Rust port).
pub fn render_motion(
    app: &GalleryApp,
    window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let colors = cx.fluent_theme().colors.clone();
    let root_entity = cx.entity().clone();

    let pill = |id: &str,
                label: &str,
                active: bool,
                cb: Box<dyn Fn(&mut GalleryApp, &mut Context<GalleryApp>)>| {
        let view = root_entity.clone();
        button(id.to_string(), label.to_string())
            .style(if active {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .on_click(move |_, cx| {
                view.update(cx, |a, cx| {
                    cb(a, cx);
                    cx.notify();
                });
            })
    };

    // 1. Implicit Property Transitions (mid-flight retargeting on all 9 properties!)
    let imp_target = match app.imp_step {
        1 => ImplicitTarget {
            opacity: 0.72,
            tx: 110.0,
            ty: 0.0,
            sx: 1.12,
            sy: 1.12,
            rotation: 0.0,
            background: rgba_u32(0xC239_B3CC),
            border_color: rgba_u32(0xFF8C_00FF),
            corner_radius: 18.0,
        },
        2 => ImplicitTarget {
            opacity: 0.95,
            tx: 210.0,
            ty: 8.0,
            sx: 0.92,
            sy: 0.92,
            rotation: 8.0,
            background: rgba_u32(0x0082_72D8),
            border_color: rgba_u32(0x50E6_FFFF),
            corner_radius: 28.0,
        },
        _ => ImplicitTarget {
            opacity: 1.0,
            tx: 0.0,
            ty: 0.0,
            sx: 1.0,
            sy: 1.0,
            rotation: 0.0,
            background: rgba_u32(0x0078_D4CC),
            border_color: rgba_u32(0x60CD_FFFF),
            corner_radius: 8.0,
        },
    };
    let imp_key = anim_key(&ElementId::Name("motion-implicit-target".into()));
    let imp = FluentAnimator::step_implicit(imp_key, &imp_target, app.imp_mask, window, cx);

    let implicit_sec = example_section(
        "Implicit Property Transitions (click states rapidly to verify mid-flight retargeting)",
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(pill(
                        "imp-m-op",
                        "Opacity",
                        app.imp_mask & prop_mask::OPACITY != 0,
                        Box::new(|a, _| a.imp_mask ^= prop_mask::OPACITY),
                    ))
                    .child(pill(
                        "imp-m-tr",
                        "Translate",
                        app.imp_mask & prop_mask::TRANSLATE_X != 0,
                        Box::new(|a, _| a.imp_mask ^= prop_mask::TRANSLATE),
                    ))
                    .child(pill(
                        "imp-m-sc",
                        "Scale",
                        app.imp_mask & prop_mask::SCALE_X != 0,
                        Box::new(|a, _| a.imp_mask ^= prop_mask::SCALE),
                    ))
                    .child(pill(
                        "imp-m-rot",
                        "Rotation",
                        app.imp_mask & prop_mask::ROTATION != 0,
                        Box::new(|a, _| a.imp_mask ^= prop_mask::ROTATION),
                    ))
                    .child(pill(
                        "imp-m-br",
                        "Brush",
                        app.imp_mask & prop_mask::BACKGROUND != 0,
                        Box::new(|a, _| {
                            a.imp_mask ^= prop_mask::BACKGROUND | prop_mask::BORDER_COLOR
                        }),
                    ))
                    .child(pill(
                        "imp-m-rad",
                        "Radius",
                        app.imp_mask & prop_mask::CORNER_RADIUS != 0,
                        Box::new(|a, _| a.imp_mask ^= prop_mask::CORNER_RADIUS),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(pill(
                        "imp-st-a",
                        "State A",
                        app.imp_step == 0,
                        Box::new(|a, _| a.imp_step = 0),
                    ))
                    .child(pill(
                        "imp-st-b",
                        "State B",
                        app.imp_step == 1,
                        Box::new(|a, _| a.imp_step = 1),
                    ))
                    .child(pill(
                        "imp-st-c",
                        "State C",
                        app.imp_step == 2,
                        Box::new(|a, _| a.imp_step = 2),
                    )),
            )
            .child(
                div().relative().w_full().h(px(92.0)).child(
                    div()
                        .absolute()
                        .left(px(imp.tx))
                        .top(px(8.0 + imp.ty))
                        .w(px(180.0 * imp.sx))
                        .h(px(64.0 * imp.sy))
                        .rounded(px(imp.corner_radius))
                        .bg(imp.background)
                        .border_2()
                        .border_color(imp.border_color)
                        .opacity(imp.opacity)
                        .px(px(14.0))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb_bytes(255, 255, 255))
                                .child("Implicit Target"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgba_bytes(255, 255, 255, 0xd8))
                                .child(format!(
                                    "x:{:.0} s:{:.2} r:{:.0}px rot:{:.1}°",
                                    imp.tx, imp.sx, imp.corner_radius, imp.rotation
                                )),
                        ),
                ),
            ),
        None,
    );

    // 2. Enter, Exit & Reorder Theme Transitions (PVL stagger + retiring ghosts + reorder delta!)
    let list_key = anim_key(&ElementId::Name("motion-theme-list".into()));
    let item_visuals = FluentAnimator::step_theme_list(
        list_key,
        &app.motion_items,
        app.theme_kind,
        96.0,
        window,
        cx,
    );
    let mut items_row = div().flex().flex_wrap().gap(px(8.0)).min_h(px(48.0));
    for vis in item_visuals {
        items_row = items_row.child(
            div()
                .relative()
                .left(px(vis.tx))
                .top(px(vis.ty))
                .opacity(vis.opacity)
                .w(px(88.0))
                .h(px(38.0))
                .rounded(px(6.0))
                .bg(if vis.retiring {
                    colors.info_error.bg
                } else {
                    colors.layer_alt
                })
                .border_1()
                .border_color(colors.card_stroke_default)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .text_color(colors.text_primary)
                .child(format!("Item #{}", vis.id)),
        );
    }

    let v_add = cx.entity().clone();
    let v_rem = cx.entity().clone();
    let v_shf = cx.entity().clone();
    let enter_exit_sec = example_section(
        "Enter, Exit & Reorder Theme Transitions (PVL stagger, unloading ghosts & reorder glide)",
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(pill(
                        "th-ent",
                        "Entrance",
                        app.theme_kind == ThemeTransitionKind::Entrance,
                        Box::new(|a, _| a.theme_kind = ThemeTransitionKind::Entrance),
                    ))
                    .child(pill(
                        "th-add",
                        "AddDelete",
                        app.theme_kind == ThemeTransitionKind::AddDelete,
                        Box::new(|a, _| a.theme_kind = ThemeTransitionKind::AddDelete),
                    ))
                    .child(pill(
                        "th-cnt",
                        "Content",
                        app.theme_kind == ThemeTransitionKind::Content,
                        Box::new(|a, _| a.theme_kind = ThemeTransitionKind::Content),
                    ))
                    .child(pill(
                        "th-reo",
                        "Reorder",
                        app.theme_kind == ThemeTransitionKind::Reorder,
                        Box::new(|a, _| a.theme_kind = ThemeTransitionKind::Reorder),
                    ))
                    .child(pill(
                        "th-pop",
                        "Popup",
                        app.theme_kind == ThemeTransitionKind::Popup,
                        Box::new(|a, _| a.theme_kind = ThemeTransitionKind::Popup),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(button("th-act-add", "Add item").on_click(move |_, cx| {
                        v_add.update(cx, |a, cx| {
                            if a.motion_items.len() < 8 {
                                let id = a.motion_item_next;
                                a.motion_item_next += 1;
                                a.motion_items.push(id);
                                cx.notify();
                            }
                        });
                    }))
                    .child(button("th-act-rem", "Remove last").on_click(move |_, cx| {
                        v_rem.update(cx, |a, cx| {
                            a.motion_items.pop();
                            cx.notify();
                        });
                    }))
                    .child(button("th-act-shf", "Shift order").on_click(move |_, cx| {
                        v_shf.update(cx, |a, cx| {
                            if a.motion_items.len() >= 2 {
                                a.motion_items.rotate_left(1);
                                cx.notify();
                            }
                        });
                    })),
            )
            .child(items_row),
        None,
    );

    // 3. Frame NavigationTransitionInfo (all 6 WinUI 3 transition kinds & Back direction, outgoing + incoming!)
    const SUB_TITLES: [&str; 4] = ["Alpha", "Beta", "Gamma", "Delta"];
    let frame_key = anim_key(&ElementId::Name("motion-demo-frame".into()));
    let frame_sample = FluentAnimator::step_frame(
        frame_key,
        app.frame_page as u64 + 1,
        app.frame_kind,
        app.frame_back,
        window,
        cx,
    );

    let subpage_card = |idx: usize, pose: fluent_gpui_components::FramePose| {
        let title = SUB_TITLES[idx & 3];
        let base_w = 460.0;
        let base_h = 84.0;
        let w = base_w * pose.scale;
        let h = base_h * pose.scale;
        let cx_off = (base_w - w) * 0.5;
        let cy_off = (base_h - h) * 0.5;
        div()
            .absolute()
            .left(px(pose.tx + cx_off))
            .top(px(pose.ty + cy_off))
            .w(px(w))
            .h(px(h))
            .opacity(pose.opacity)
            .child(
                card()
                    .w_full()
                    .h_full()
                    .padding(14.0)
                    .gap(4.0)
                    .child(
                        fluent_text(format!("Subpage {title}"))
                            .style(TypeStyle::BodyStrong)
                            .size(16.0),
                    )
                    .child(
                        fluent_text(if app.frame_back {
                            "Direction: Back"
                        } else {
                            "Direction: Forward"
                        })
                        .size(12.0)
                        .secondary(),
                    ),
            )
    };

    let v_fb = cx.entity().clone();
    let v_fn = cx.entity().clone();
    let mut frame_stage = div().relative().w(px(480.0)).h(px(94.0)).overflow_hidden();
    if let Some((out_key, out_pose)) = frame_sample.outgoing {
        frame_stage =
            frame_stage.child(subpage_card((out_key.saturating_sub(1)) as usize, out_pose));
    }
    frame_stage = frame_stage.child(subpage_card(app.frame_page, frame_sample.incoming));

    let frame_sec = example_section(
        "Frame NavigationTransitionInfo (all 6 WinUI transition kinds & Back direction)",
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(pill(
                        "fr-ent",
                        "Entrance",
                        app.frame_kind == NavTransitionKind::Entrance,
                        Box::new(|a, _| a.frame_kind = NavTransitionKind::Entrance),
                    ))
                    .child(pill(
                        "fr-sr",
                        "SlideRight",
                        app.frame_kind == NavTransitionKind::SlideRight,
                        Box::new(|a, _| a.frame_kind = NavTransitionKind::SlideRight),
                    ))
                    .child(pill(
                        "fr-sl",
                        "SlideLeft",
                        app.frame_kind == NavTransitionKind::SlideLeft,
                        Box::new(|a, _| a.frame_kind = NavTransitionKind::SlideLeft),
                    ))
                    .child(pill(
                        "fr-sb",
                        "SlideBottom",
                        app.frame_kind == NavTransitionKind::SlideBottom,
                        Box::new(|a, _| a.frame_kind = NavTransitionKind::SlideBottom),
                    ))
                    .child(pill(
                        "fr-dr",
                        "DrillIn",
                        app.frame_kind == NavTransitionKind::DrillIn,
                        Box::new(|a, _| a.frame_kind = NavTransitionKind::DrillIn),
                    ))
                    .child(pill(
                        "fr-sup",
                        "Suppress",
                        app.frame_kind == NavTransitionKind::Suppress,
                        Box::new(|a, _| a.frame_kind = NavTransitionKind::Suppress),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(button("fr-back", "Back").on_click(move |_, cx| {
                        v_fb.update(cx, |a, cx| {
                            a.frame_back = true;
                            a.frame_page = (a.frame_page + 3) % 4;
                            cx.notify();
                        });
                    }))
                    .child(
                        button("fr-next", "Next page")
                            .accent()
                            .on_click(move |_, cx| {
                                v_fn.update(cx, |a, cx| {
                                    a.frame_back = false;
                                    a.frame_page = (a.frame_page + 1) % 4;
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .child(frame_stage),
        None,
    );

    // 4. Connected Animation (Gravity dip & dynamic elevation shadow, Direct, Basic + Coordinated Details!)
    let conn_key = anim_key(&ElementId::Name("motion-hero-flight".into()));
    let thumb_rect = ConnectedRect {
        x: 0.0,
        y: 18.0,
        w: 96.0,
        h: 64.0,
    };
    let detail_rect = ConnectedRect {
        x: 244.0,
        y: 8.0,
        w: 200.0,
        h: 100.0,
    };
    let flight = FluentAnimator::step_connected(
        conn_key,
        app.conn_detail,
        app.conn_kind,
        thumb_rect,
        detail_rect,
        window,
        cx,
    );

    let v_conn = cx.entity().clone();
    let coord_opacity = if app.conn_detail {
        flight.progress
    } else {
        1.0 - flight.progress
    };
    let coord_tx = if app.conn_detail {
        lerpf(-24.0, 0.0, flight.progress)
    } else {
        0.0
    };

    let mut conn_stage = div().relative().w(px(480.0)).h(px(164.0));

    if app.conn_detail {
        conn_stage = conn_stage.child(
            div()
                .absolute()
                .left(px(coord_tx))
                .top(px(28.0))
                .w(px(220.0))
                .opacity(coord_opacity)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    fluent_text("Coordinated Details")
                        .style(TypeStyle::BodyStrong)
                        .size(15.0),
                )
                .child(
                    fluent_text("Flies smoothly alongside the hero element")
                        .size(12.0)
                        .secondary(),
                ),
        );
    } else {
        conn_stage = conn_stage.child(
            div()
                .absolute()
                .left(px(116.0))
                .top(px(40.0))
                .opacity(if flight.active {
                    1.0 - flight.progress
                } else {
                    1.0
                })
                .child(
                    fluent_text(
                        "Thumbnail state — pick Gravity / Direct / Basic and click Expand detail",
                    )
                    .size(12.0)
                    .secondary(),
                ),
        );
    }

    // Dynamic Z elevation shadow matching `flux_motion_paint_shadow`!
    if flight.shadow_z > 0.5 {
        let dir_off = flight.shadow_z * 0.4;
        let dir_pad = flight.shadow_z * 0.35;
        conn_stage = conn_stage.child(
            div()
                .absolute()
                .left(px(flight.rect.x - dir_pad))
                .top(px(flight.rect.y + dir_off - dir_pad * 0.5))
                .w(px(flight.rect.w + dir_pad * 2.0))
                .h(px(flight.rect.h + dir_pad * 1.5))
                .rounded(px(10.0 + dir_pad * 0.5))
                .bg(rgba_bytes(0, 0, 0, (flight.shadow_z * 1.4).min(56.0) as u8)),
        );
    }

    conn_stage = conn_stage.child(
        div()
            .absolute()
            .left(px(flight.rect.x))
            .top(px(flight.rect.y))
            .w(px(flight.rect.w))
            .h(px(flight.rect.h))
            .rounded(px(10.0))
            .bg(rgba_u32(0x0078_D4E0))
            .border_1()
            .border_color(rgba_u32(0x60CD_FFCC))
            .p(px(12.0))
            .flex()
            .items_start()
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb_bytes(255, 255, 255))
                    .child("Hero"),
            ),
    );

    let connected_sec = example_section(
        "Connected Animation (Gravity dip & shadow, Direct, Basic + coordinated elements)",
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(pill(
                        "cn-grv",
                        "Gravity",
                        app.conn_kind == ConnectedKind::Gravity,
                        Box::new(|a, _| a.conn_kind = ConnectedKind::Gravity),
                    ))
                    .child(pill(
                        "cn-dir",
                        "Direct",
                        app.conn_kind == ConnectedKind::Direct,
                        Box::new(|a, _| a.conn_kind = ConnectedKind::Direct),
                    ))
                    .child(pill(
                        "cn-bas",
                        "Basic",
                        app.conn_kind == ConnectedKind::Basic,
                        Box::new(|a, _| a.conn_kind = ConnectedKind::Basic),
                    ))
                    .child(
                        button(
                            "cn-toggle",
                            if app.conn_detail {
                                "Collapse"
                            } else {
                                "Expand detail"
                            },
                        )
                        .accent()
                        .on_click(move |_, cx| {
                            v_conn.update(cx, |a, cx| {
                                a.conn_detail = !a.conn_detail;
                                cx.notify();
                            });
                        }),
                    ),
            )
            .child(conn_stage),
        None,
    );

    // 5. Reduced Motion (UISettings.AnimationsEnabled override)
    let anim_active = FluentAnimator::global(cx).animations_enabled();
    let reduced_sec = example_section(
        "Reduced Motion (UISettings.AnimationsEnabled)",
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(pill(
                "rm-sys",
                "System",
                app.reduced_override == ReducedMotionOverride::System,
                Box::new(|a, cx| {
                    a.reduced_override = ReducedMotionOverride::System;
                    FluentAnimator::set_override(ReducedMotionOverride::System, cx);
                }),
            ))
            .child(pill(
                "rm-off",
                "Force Off",
                app.reduced_override == ReducedMotionOverride::ForceOff,
                Box::new(|a, cx| {
                    a.reduced_override = ReducedMotionOverride::ForceOff;
                    FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
                }),
            ))
            .child(pill(
                "rm-on",
                "Force On",
                app.reduced_override == ReducedMotionOverride::ForceOn,
                Box::new(|a, cx| {
                    a.reduced_override = ReducedMotionOverride::ForceOn;
                    FluentAnimator::set_override(ReducedMotionOverride::ForceOn, cx);
                }),
            )),
        Some(
            if anim_active {
                "Active: Enabled"
            } else {
                "Active: Reduced Motion (Disabled)"
            }
            .into(),
        ),
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Motion",
            "Implicit property transitions, enter/exit/reorder theme transitions, Frame NavigationTransitionInfo, ConnectedAnimation, and Reduced Motion — 1:1 port of vendor/fluxent.",
        ))
        .child(implicit_sec)
        .child(enter_exit_sec)
        .child(frame_sec)
        .child(connected_sec)
        .child(reduced_sec)
        .into_any_element()
}

pub fn render_commandbar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let primary = vec![
        CommandBarItem::Button {
            label: "Add".into(),
            icon: "Add".into(),
        },
        CommandBarItem::Button {
            label: "Edit".into(),
            icon: "Edit".into(),
        },
        CommandBarItem::Button {
            label: "Share".into(),
            icon: "Share".into(),
        },
        CommandBarItem::Separator,
        CommandBarItem::Toggle {
            label: "Pin".into(),
            icon: "Pin".into(),
            checked: app.cmd_bold,
        },
        CommandBarItem::Toggle {
            label: "Mute".into(),
            icon: "Mute".into(),
            checked: app.cmd_italic,
        },
    ];
    let secondary = ["Settings", "Print", "Export"];
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let v3 = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "CommandBar",
            "App bar with primary icon/label commands, toggle commands, separators, and overflow menu.",
        ))
        .child(example_section(
            "Invoke primary or secondary overflow commands.",
            command_bar("cb-demo", primary)
                .secondary(secondary)
                .overflow_open(app.cmd_overflow)
                .on_primary(move |i, _, cx| {
                    v1.update(cx, |a, cx| {
                        match i {
                            0 => a.cmd_last = "Add clicked".into(),
                            1 => a.cmd_last = "Edit clicked".into(),
                            2 => a.cmd_last = "Share clicked".into(),
                            4 => {
                                a.cmd_bold = !a.cmd_bold;
                                a.cmd_last = format!("Pin: {}", a.cmd_bold);
                            }
                            5 => {
                                a.cmd_italic = !a.cmd_italic;
                                a.cmd_last = format!("Mute: {}", a.cmd_italic);
                            }
                            _ => {}
                        }
                        cx.notify();
                    });
                })
                .on_secondary(move |i, _, cx| {
                    let chosen = secondary[i].to_string();
                    v2.update(cx, |a, cx| {
                        a.cmd_last = format!("Overflow: {chosen}");
                        a.cmd_overflow = false;
                        cx.notify();
                    });
                })
                .on_toggle_overflow(move |_, cx| {
                    v3.update(cx, |a, cx| {
                        a.cmd_overflow = !a.cmd_overflow;
                        cx.notify();
                    });
                }),
            Some(format!("Last command: {}", app.cmd_last)),
        ))
        .into_any_element()
}

pub fn render_menus(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let groups = vec![
        MenuBarGroup {
            title: "File".into(),
            items: vec![
                MenuFlyoutEntry::with_shortcut("New", Some("Add"), "Ctrl+N"),
                MenuFlyoutEntry::with_shortcut("Open", Some("OpenFile"), "Ctrl+O"),
                MenuFlyoutEntry::with_shortcut("Save", Some("Save"), "Ctrl+S"),
                MenuFlyoutEntry::Separator,
                MenuFlyoutEntry::item("Exit"),
            ],
        },
        MenuBarGroup {
            title: "Edit".into(),
            items: vec![
                MenuFlyoutEntry::with_shortcut("Undo", Some("Undo"), "Ctrl+Z"),
                MenuFlyoutEntry::with_shortcut("Cut", Some("Cut"), "Ctrl+X"),
                MenuFlyoutEntry::with_shortcut("Copy", Some("Copy"), "Ctrl+C"),
                MenuFlyoutEntry::with_shortcut("Paste", Some("Paste"), "Ctrl+V"),
            ],
        },
        MenuBarGroup {
            title: "View".into(),
            items: vec![
                MenuFlyoutEntry::toggle("Word wrap", app.menu_word_wrap),
                MenuFlyoutEntry::with_icon("Zoom in", "ZoomIn"),
                MenuFlyoutEntry::with_icon("Zoom out", "ZoomOut"),
            ],
        },
    ];
    let v_tog = cx.entity().clone();
    let v_sel = cx.entity().clone();
    let v_link = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Menus & links",
            "MenuBar, MenuFlyout with icons/shortcuts/toggles, and HyperlinkButton.",
        ))
        .child(example_section(
            "Interactive MenuBar with dropdown MenuFlyouts.",
            menu_bar("mb-demo", groups)
                .open_group(app.menubar_open)
                .on_toggle_group(move |open, _, cx| {
                    v_tog.update(cx, |a, cx| {
                        a.menubar_open = open;
                        cx.notify();
                    });
                })
                .on_select(move |gi, ii, _, cx| {
                    v_sel.update(cx, |a, cx| {
                        if gi == 2 && ii == 0 {
                            a.menu_word_wrap = !a.menu_word_wrap;
                            a.menu_last = format!("Word wrap -> {}", a.menu_word_wrap);
                        } else {
                            a.menu_last = format!("Menu {gi}, item {ii}");
                        }
                        a.menubar_open = None;
                        cx.notify();
                    });
                }),
            Some(format!("Last menu item: {}", app.menu_last)),
        ))
        .child(example_section(
            "HyperlinkButton.",
            hyperlink_button("menus-link", "Open Fluent Design Guidelines").on_click(
                move |_, cx| {
                    v_link.update(cx, |a, cx| {
                        a.menu_last = "HyperlinkButton clicked".into();
                        cx.notify();
                    });
                },
            ),
            None,
        ))
        .into_any_element()
}

pub fn render_dialog(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_open = cx.entity().clone();
    let v_prim = cx.entity().clone();
    let v_sec = cx.entity().clone();
    let v_cls = cx.entity().clone();

    let mut page = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ContentDialog",
            "Modal Fluent dialog surface with Primary, Secondary, and Close actions.",
        ))
        .child(example_section(
            "Open a ContentDialog and choose an action.",
            button("dlg-open", "Show ContentDialog")
                .accent()
                .on_click(move |_, cx| {
                    v_open.update(cx, |a, cx| {
                        a.dialog_open = true;
                        cx.notify();
                    });
                }),
            Some(format!("Result: {}", app.dialog_result)),
        ));

    if app.dialog_open {
        page = page.child(
            content_dialog("dlg-main", "Save your work?")
                .body(fluent_text(
                    "Unsaved changes to QuickLook preview settings will be stored in your local profile.",
                ))
                .primary("Save", move |_, cx| {
                    v_prim.update(cx, |a, cx| {
                        a.dialog_result = "Saved (Primary)".into();
                        a.dialog_open = false;
                        cx.notify();
                    });
                })
                .secondary("Don't save", move |_, cx| {
                    v_sec.update(cx, |a, cx| {
                        a.dialog_result = "Discarded (Secondary)".into();
                        a.dialog_open = false;
                        cx.notify();
                    });
                })
                .close("Cancel", move |_, cx| {
                    v_cls.update(cx, |a, cx| {
                        a.dialog_result = "Cancelled (Close)".into();
                        a.dialog_open = false;
                        cx.notify();
                    });
                }),
        );
    }

    page.into_any_element()
}

pub fn render_teaching_tip(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_show = cx.entity().clone();
    let v_act = cx.entity().clone();
    let v_cls = cx.entity().clone();

    let mut body = div().flex().flex_col().gap(px(12.0)).child(
        button(
            "tip-toggle",
            if app.tip_open {
                "Hide TeachingTip"
            } else {
                "Show TeachingTip"
            },
        )
        .on_click(move |_, cx| {
            v_show.update(cx, |a, cx| {
                a.tip_open = !a.tip_open;
                a.tip_last = if a.tip_open {
                    "Visible".into()
                } else {
                    "Hidden".into()
                };
                cx.notify();
            });
        }),
    );

    if app.tip_open {
        body = body.child(
            teaching_tip(
                "tip-main",
                "Try Instant QuickLook Preview",
                "Press Space on any selected file in Explorer to inspect images, code, or PDFs with zero latency.",
            )
            .icon("Info")
            .action("Try now", move |_, cx| {
                v_act.update(cx, |a, cx| {
                    a.tip_last = "Action invoked".into();
                    a.tip_open = false;
                    cx.notify();
                });
            })
            .close("Dismiss", move |_, cx| {
                v_cls.update(cx, |a, cx| {
                    a.tip_last = "Dismissed".into();
                    a.tip_open = false;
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
            "TeachingTip",
            "Contextual callout card for onboarding tips and feature highlights.",
        ))
        .child(example_section(
            "Interactive TeachingTip callout.",
            body,
            Some(format!("Status: {}", app.tip_last)),
        ))
        .into_any_element()
}
