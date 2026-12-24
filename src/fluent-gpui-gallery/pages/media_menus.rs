use fluent_gpui_components::{
    ActiveFluentTheme, ButtonStyle, CommandBarClosedDisplayMode, CommandBarItem,
    CommandBarLabelPosition, ConnectedKind, ConnectedRect, DialogButton, DialogResult,
    FluentAnimator, ImageStretch, ImplicitTarget, MenuBarGroup, MenuFlyoutEntry, NavTransitionKind,
    ReducedMotionOverride, ScaledTwoLineCard, TaskDialogIcon, TaskDialogOptions,
    TaskDialogProgress, TaskDialogResult, ThemeTransitionKind, TransformedCard, TypeStyle,
    anim_key, button, card, checkbox, command_bar, connected_shadow, content_dialog,
    dropdown_button, fluent_image, fluent_text, hyperlink_button, menu_bar, open_message_info_ok,
    open_message_retry_cancel, open_message_yes_no, open_progress_task_dialog, open_task_dialog,
    person_picture, prop_mask, repeat_button, rgb_bytes, rgba_u32, task_dialog, teaching_tip,
};
use gpui::{
    AnyElement, Context, ElementId, FontWeight, IntoElement, ParentElement, Styled, Window, canvas,
    div, px,
};

use crate::gallery_assets;
use crate::pages::home_settings::{example_plain, example_section, page_header};
use crate::state::GalleryApp;

fn labeled_image(img: impl IntoElement, caption: &str) -> gpui::Div {
    let sample = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(img)
        .child(fluent_text(caption.to_string()).size(12.0));
    #[cfg(test)]
    let sample = {
        let key = anim_key(&ElementId::Name(format!("media-check-{caption}").into()));
        // The first child contains the drawing. Do not count the label.
        sample.on_children_prepainted(move |children, _, cx| {
            if let Some(bounds) = children.first() {
                FluentAnimator::set_anchor_bounds(key, *bounds, cx);
            }
        })
    };
    sample
}

/// All instances share their source data. A size change rebuilds the display
/// elements and their hit regions without changing the source.
pub fn render_icon_sources(w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    use fluent_gpui_components::{
        IconSource, bitmap_icon, image_icon, path_icon, slider, symbol_icon,
    };
    let side = w.use_keyed_state("icons-size", cx, |_, _| std::cell::Cell::new(36f32));
    let size = side.read(cx).get();
    let reset = side.clone();
    let ink = cx.fluent_theme().colors.accent_default;
    let geometry = path_icon("M12 1L23 12L12 23L1 12Z M17 7L10 10L7 17L14 14Z")
        .and_then(|p| p.with_view_box([0., 0., 24., 24.]))
        .expect("static compass geometry");
    let shared = geometry.source();
    let row = |icon: AnyElement, label: &'static str| {
        div()
            .w(px(112.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .h(px(70.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon),
            )
            .child(fluent_text(label).size(13.))
    };
    let source = gallery_assets::logo_svg();
    let glyph = IconSource::from(fluent_gpui_components::font_icon("Ω").font_family("Georgia"));
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(page_header(
            "Icon sources",
            "Adjust the size to compare font, vector and image icons.",
        ))
        .child(example_section(
            "Icon size",
            slider("icon-source-size")
                .range(16., 64.)
                .step(4.)
                .value(size)
                .width(320.)
                .show_value(false)
                .on_change(move |v, w, cx| {
                    side.read(cx).set(v);
                    w.refresh()
                }),
            Some(format!("{size:.0} px")),
        ))
        .child(example_plain(
            "The same size for five different sources.",
            card().w_full().child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(18.))
                    .child(row(
                        symbol_icon("Save").size(size).into_any_element(),
                        "SymbolIcon",
                    ))
                    .child(row(
                        glyph.create_icon_element().size(size).into_any_element(),
                        "FontIcon",
                    ))
                    .child(row(
                        geometry.size(size).color(ink).into_any_element(),
                        "PathIcon",
                    ))
                    .child(row(
                        bitmap_icon(gallery_assets::spinner_gif())
                            .size(size)
                            .color(ink)
                            .into_any_element(),
                        "BitmapIcon",
                    ))
                    .child(row(
                        image_icon(source).size(size).into_any_element(),
                        "ImageIcon",
                    )),
            ),
            None,
        ))
        .child(example_plain(
            "Each instance can have its own size and foreground.",
            card().w_full().child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(18.))
                    .items_center()
                    .child(shared.create_icon_element().size(20.))
                    .child(shared.create_icon_element().size(32.).color(ink))
                    .child(
                        shared
                            .create_icon_element()
                            .size(44.)
                            .color(rgb_bytes(14, 149, 112)),
                    )
                    .child(
                        shared
                            .create_icon_element()
                            .size(56.)
                            .color(rgb_bytes(189, 95, 55)),
                    )
                    .child(
                        button("icon-compass", "Reset size")
                            .icon_source(shared)
                            .on_click({
                                move |w, cx| {
                                    reset.read(cx).set(36.);
                                    w.refresh()
                                }
                            }),
                    ),
            ),
            None,
        ))
        .into_any_element()
}

/// Image sizing, stretch modes, masks and NineGrid.
pub fn render_image(
    _app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let source = gallery_assets::wallpaper();
    let logo = gallery_assets::logo_svg();
    let spinner = gallery_assets::spinner_gif();
    let bounce = gallery_assets::bounce_apng();
    let frame = gallery_assets::frame_png();
    let ink = if cx.fluent_theme().is_dark() {
        rgb_bytes(218, 152, 249)
    } else {
        rgb_bytes(128, 42, 164)
    };
    let mask = fluent_image(spinner.clone())
        .size(64., 64.)
        .id("spinner-mask")
        .get_alpha_mask();
    let text_mask = fluent_text("Aa")
        .size(46.)
        .weight(FontWeight::SEMIBOLD)
        .get_alpha_mask();

    let stretch_col = |id: &str, stretch: ImageStretch, label: &str| {
        labeled_image(
            fluent_image(source.clone())
                .id(id.to_string())
                .size(180.0, 110.0)
                .stretch(stretch),
            label,
        )
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Image",
            "Images decoded asynchronously with the WinUI stretch modes.",
        ))
        .child(example_plain(
            "The same source under each Stretch mode.",
            card().w_full().child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(24.0))
                    .child(stretch_col("img-s-uni", ImageStretch::Uniform, "Uniform"))
                    .child(stretch_col("img-s-fill", ImageStretch::Fill, "Fill"))
                    .child(stretch_col(
                        "img-s-utf",
                        ImageStretch::UniformToFill,
                        "UniformToFill",
                    )),
            ),
            None,
        ))
        .child(example_plain(
            "Natural sizes, a scaled SVG and two alpha masks tinted with the same color.",
            card().w_full().child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(px(24.0))
                    .child(labeled_image(
                        fluent_image(logo.clone())
                            .id("img-nat-svg")
                            .stretch(ImageStretch::Uniform),
                        "SVG",
                    ))
                    .child(labeled_image(
                        fluent_image(spinner)
                            .id("img-nat-gif")
                            .stretch(ImageStretch::Uniform),
                        "Animated GIF",
                    ))
                    .child(labeled_image(
                        fluent_image(bounce)
                            .id("img-nat-apng")
                            .stretch(ImageStretch::Uniform),
                        "APNG",
                    ))
                    .child(labeled_image(
                        fluent_image(logo)
                            .id("img-nat-svg-192")
                            .size(192.0, 192.0)
                            .stretch(ImageStretch::Uniform),
                        "SVG at 192 × 192",
                    ))
                    .child(labeled_image(mask.tint(ink), "Image mask"))
                    .child(labeled_image(text_mask.tint(ink), "Text mask")),
            ),
            None,
        ))
        .child(example_plain(
            "NineGrid = 12: corners keep their size, edges and center stretch.",
            card().w_full().child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(24.0))
                    .child(labeled_image(
                        fluent_image(frame.clone())
                            .id("img-9g-fill")
                            .size(240.0, 80.0)
                            .stretch(ImageStretch::Fill),
                        "Fill",
                    ))
                    .child(labeled_image(
                        fluent_image(frame)
                            .id("img-9g-nine")
                            .size(240.0, 80.0)
                            .stretch(ImageStretch::Fill)
                            .nine_grid_uniform(12.0),
                        "Fill + NineGrid",
                    )),
            ),
            None,
        ))
        .into_any_element()
}

fn avatar_labeled(caption: &str, avatar: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.0))
        .child(avatar)
        .child(fluent_text(caption.to_string()).size(12.0))
}

/// 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/media/avatar.c`.
pub fn render_person_picture(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_dec = cx.entity().clone();
    let v_inc = cx.entity().clone();
    let v_grp = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "PersonPicture",
            "A circular avatar that shows a profile photo, initials derived from a display name, or a placeholder glyph — with an optional badge.",
        ))
        .child(example_plain(
            "Content modes.",
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(24.0))
                .child(avatar_labeled("Display name", person_picture("John Smith")))
                .child(avatar_labeled("Initials", person_picture("").initials("AB")))
                .child(avatar_labeled("Placeholder", person_picture("")))
                .child(avatar_labeled("Group", person_picture("").group(true))),
            None,
        ))
        .child(example_plain(
            "Badges.",
            div()
                .pt(px(4.0))
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(24.0))
                .child(avatar_labeled(
                    "Number",
                    person_picture("Ada Lovelace")
                        .badge_number(4)
                        .badge_text("messages"),
                ))
                .child(avatar_labeled(
                    "Overflow",
                    person_picture("Grace Hopper").badge_number(128),
                ))
                .child(avatar_labeled(
                    "Glyph",
                    person_picture("Alan Turing").badge_glyph("Mail"),
                ))
                .child(avatar_labeled(
                    "Image",
                    person_picture("Katherine Johnson")
                        .badge_image(gallery_assets::wallpaper())
                        .badge_text("landscape photo"),
                )),
            None,
        ))
        .child(example_plain(
            "Live badge + group toggle.",
            card().w_full().gap(16.0).child(
                div()
                    .w_full()
                    .pt(px(4.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        person_picture("Fluxent User")
                            .size(96.0)
                            .badge_number(app.pp_badge)
                            .group(app.pp_group),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(12.0))
                            .child(button("pp-badge-dec", "Badge -").on_click(move |_, cx| {
                                v_dec.update(cx, |a, cx| {
                                    a.pp_badge = (a.pp_badge - 1).max(0);
                                    cx.notify();
                                });
                            }))
                            .child(fluent_text(format!("Badge: {}", app.pp_badge)).size(13.0))
                            .child(button("pp-badge-inc", "Badge +").on_click(move |_, cx| {
                                v_inc.update(cx, |a, cx| {
                                    a.pp_badge += 1;
                                    cx.notify();
                                });
                            })),
                    )
                    .child(
                        checkbox("pp-group", "Group mode")
                            .checked(app.pp_group)
                            .on_change(move |v, _, cx| {
                                v_grp.update(cx, |a, cx| {
                                    a.pp_group = v;
                                    cx.notify();
                                });
                            }),
                    ),
            ),
            None,
        ))
        .into_any_element()
}

/// 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/shell/motion.c`
/// driven at 60-120fps by `FluentAnimator` (`flux_motion_*.c` pure-Rust port).
pub fn render_motion(
    app: &GalleryApp,
    window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let is_dark = cx.fluent_theme().is_dark();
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

    // 1. Implicit Property Transitions (mid-flight retargeting on all 9 properties, with real 2D rotation & scale!)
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

    let implicit_sec = example_plain(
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
                div().relative().w_full().h(px(104.0)).pt(px(8.0)).child(
                    TransformedCard::new(180.0, 64.0, "Implicit Target")
                        .translate(imp.tx, imp.ty)
                        .scale(imp.sx, imp.sy)
                        .rotation(imp.rotation)
                        .corner_radius(imp.corner_radius)
                        .background(imp.background)
                        .border(imp.border_color, 1.5)
                        .opacity(imp.opacity)
                        .font_size(13.0)
                        .text_color(rgb_bytes(255, 255, 255))
                        .align_center(true),
                ),
            ),
        None,
    );

    // 2. Enter, Exit & Reorder Theme Transitions (PVL stagger + in-place retiring ghosts + 2D reorder delta!)
    let list_key = anim_key(&ElementId::Name("motion-theme-list".into()));
    let item_visuals = FluentAnimator::step_theme_list(
        list_key,
        &app.motion_items,
        app.theme_kind,
        84.0,
        window,
        cx,
    );

    let mut live_row = div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .min_h(px(40.0));
    let mut ghost_layer = div().absolute().inset_0();
    let mut has_ghosts = false;

    for vis in item_visuals {
        if vis.retiring {
            if let Some(rect) = vis.ghost_rect {
                has_ghosts = true;
                ghost_layer = ghost_layer.child(
                    div()
                        .absolute()
                        .left(px(rect.x))
                        .top(px(rect.y))
                        .w(px(rect.w))
                        .h(px(rect.h))
                        .opacity(vis.opacity)
                        .child(
                            card()
                                .w_full()
                                .h_full()
                                .px(px(12.0))
                                .py(px(8.0))
                                .child(fluent_text(format!("Item #{}", vis.id)).size(13.0)),
                        ),
                );
            }
            continue;
        }
        let item_id = vis.id;
        let vis_tx = vis.tx;
        let vis_ty = vis.ty;
        live_row = live_row.child(
            div()
                .relative()
                .left(px(vis.tx))
                .top(px(vis.ty))
                .opacity(vis.opacity)
                .child(
                    card()
                        .px(px(12.0))
                        .py(px(8.0))
                        .child(fluent_text(format!("Item #{}", vis.id)).size(13.0)),
                )
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            // Record the item's true un-offset layout slot for 2D reorder & ghost positioning.
                            FluentAnimator::record_theme_list_item(
                                list_key,
                                item_id,
                                f32::from(bounds.origin.x) - vis_tx,
                                f32::from(bounds.origin.y) - vis_ty,
                                f32::from(bounds.size.width),
                                f32::from(bounds.size.height),
                                cx,
                            );
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                ),
        );
    }

    let mut items_stage = div()
        .relative()
        .w_full()
        .min_h(px(40.0))
        .child(
            canvas(
                move |bounds, _, cx| {
                    FluentAnimator::record_theme_list_container(
                        list_key,
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y),
                        f32::from(bounds.size.width),
                        cx,
                    );
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(live_row);
    if has_ghosts {
        items_stage = items_stage.child(ghost_layer);
    }

    let v_add = cx.entity().clone();
    let v_rem = cx.entity().clone();
    let v_shf = cx.entity().clone();
    let enter_exit_sec = example_plain(
        "Enter, Exit & Reorder Theme Transitions (with PVL stagger & unloading ghost storage)",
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
            .child(items_stage),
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

    let subpage_card = |idx: usize, is_back: bool, pose: fluent_gpui_components::FramePose| {
        let title = SUB_TITLES[idx & 3];
        let dir_text = if is_back {
            "Direction: Back"
        } else {
            "Direction: Forward"
        };
        div().absolute().top_0().left_0().child(
            ScaledTwoLineCard::new(480.0, 90.0, format!("Subpage {title}"), dir_text)
                .translate(pose.tx, pose.ty)
                .scale(pose.scale, pose.scale)
                .opacity(pose.opacity)
                .font_sizes(16.0, 12.0)
                .padding(16.0, 14.0),
        )
    };

    let v_fb = cx.entity().clone();
    let v_fn = cx.entity().clone();
    let mut frame_stage = div().relative().w(px(480.0)).h(px(90.0)).overflow_hidden();
    if let Some((out_key, out_pose)) = frame_sample.outgoing {
        frame_stage = frame_stage.child(subpage_card(
            (out_key.saturating_sub(1)) as usize,
            frame_sample.outgoing_back,
            out_pose,
        ));
    }
    frame_stage = frame_stage.child(subpage_card(
        app.frame_page,
        app.frame_back,
        frame_sample.incoming,
    ));

    let frame_sec = example_plain(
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

    // 4. Connected Animation (Gravity dip & dual-layer shadow, Direct, Basic + Coordinated Details!)
    let conn_key = anim_key(&ElementId::Name("motion-hero-flight".into()));
    let thumb_rect = ConnectedRect {
        x: 0.0,
        y: 36.0,
        w: 96.0,
        h: 64.0,
    };
    let detail_rect = ConnectedRect {
        x: 244.0,
        y: 18.0,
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
    let mut conn_stage = div().relative().w_full().h(px(140.0));

    if app.conn_detail {
        let coord_dst = ConnectedRect {
            x: 0.0,
            y: 44.0,
            w: 220.0,
            h: 48.0,
        };
        let cp = flight.coord_pose(coord_dst);
        conn_stage = conn_stage.child(
            div().absolute().top_0().left_0().child(
                ScaledTwoLineCard::new(
                    coord_dst.w,
                    coord_dst.h,
                    "Coordinated Details",
                    "Flies along alongside the hero element",
                )
                .card_surface(false)
                .pivot_origin()
                .translate(cp.x, cp.y)
                .scale(cp.scale_x, cp.scale_y)
                .opacity(cp.opacity)
                .font_sizes(15.0, 12.0)
                .padding(0.0, 0.0),
            ),
        );
    } else {
        conn_stage = conn_stage.child(
            div()
                .absolute()
                .left(px(112.0))
                .top(px(58.0))
                .opacity(if flight.active { flight.progress } else { 1.0 })
                .child(
                    fluent_text("Thumbnail state - select a mode and click Expand detail")
                        .size(12.0),
                ),
        );
    }

    // Exact dual-layer Z elevation shadow matching `flux_motion_paint_shadow`.
    if flight.shadow_z > 0.5 {
        conn_stage = conn_stage.child(connected_shadow(
            flight.shadow_rect,
            flight.shadow_z,
            10.0,
            is_dark,
        ));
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
            .px(px(12.0))
            .py(px(10.0))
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

    let connected_sec = example_plain(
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
    let reduced_sec = example_plain(
        "Reduced Motion (UISettings.AnimationsEnabled)",
        div()
            .flex()
            .flex_wrap()
            .items_center()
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
            ))
            .child(
                div()
                    .w(px(260.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        fluent_text("Output:")
                            .style(TypeStyle::BodyStrong)
                            .size(12.0),
                    )
                    .child(
                        fluent_text(if anim_active {
                            "Active: Enabled"
                        } else {
                            "Active: Reduced Motion (Disabled)"
                        })
                        .size(14.0),
                    ),
            ),
        None,
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Motion",
            "Implicit property transitions, enter/exit/reorder theme transitions, Frame NavigationTransitionInfo, ConnectedAnimation, and UISettings.AnimationsEnabled.",
        ))
        .child(implicit_sec)
        .child(enter_exit_sec)
        .child(frame_sec)
        .child(connected_sec)
        .child(reduced_sec)
        .into_any_element()
}

const CB_COMMANDS: [&str; 10] = [
    "Add", "Edit", "Share", "Save", "Delete", "Copy", "Cut", "Paste", "Settings", "Print",
];

/// Share one command across the button, the menu, the toolbar and the focused shortcut.
fn shared_command_example(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    use fluent_gpui_components::{CommandScope, FluentCommand};
    let view = cx.entity();
    let toggle = view.clone();
    let allowed = app.save_enabled;
    let save = FluentCommand::new("Save", move |_, cx| {
        view.update(cx, |app, cx| {
            app.save_count += 1;
            cx.notify();
        })
    })
    .icon("Save")
    .accelerator(gpui::Keystroke::parse("ctrl-s").unwrap())
    .can_execute_when(move |_| allowed);
    let bar = command_bar("cmd-shared", vec![CommandBarItem::button("Save", "Save")])
        .command(0, save.clone())
        .label_position(CommandBarLabelPosition::Right);
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .child(
            checkbox("cmd-enable", "Allow saving")
                .checked(allowed)
                .on_change(move |checked, _, cx| {
                    toggle.update(cx, |app, cx| {
                        app.save_enabled = checked;
                        cx.notify();
                    })
                }),
        )
        .child(button("cmd-button", "Save").command(save.clone()))
        .child(
            dropdown_button("cmd-menu", "Actions")
                .menu_items(vec![MenuFlyoutEntry::command(save.clone())]),
        )
        .child(div().w(px(140.)).child(bar));
    example_section(
        "One Save command. Focus a control here and press Ctrl+S, or use the button, menu or toolbar.",
        CommandScope::new([save], controls),
        Some(format!("Saved {} times", app.save_count)),
    )
    .into_any_element()
}

pub fn render_command_flyout(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    use fluent_gpui_components::{
        FluentCommand, anchor_bounds_tracker, command_bar_flyout, toggle_switch,
    };
    let owner = cx.entity();
    let action = |label: &'static str, icon: &'static str| {
        let owner = owner.clone();
        FluentCommand::new(label, move |_, cx| {
            owner.update(cx, |app, cx| {
                app.flyout_action = Some(label);
                cx.notify();
            })
        })
        .icon(icon)
    };
    let menu = command_bar_flyout("file-actions")
        .handle(app.editor_menu.clone())
        .trigger(button("file-actions-open", "File actions").icon("More"))
        .always_expanded(app.flyout_expanded)
        .primary_commands([
            action("Copy", "Copy"),
            action("Paste", "Paste").can_execute_when(|_| false),
            action("Cut", "Cut"),
        ])
        .secondary_commands([action("Rename", "Rename"), action("Properties", "Info")]);
    div().w_full().flex().flex_col().gap(px(20.))
        .child(page_header("CommandBarFlyout","Primary actions stay on the toolbar. More opens the secondary commands."))
        .child(example_section("Simulate an action on a file.",div().relative().child(menu)
                .child(anchor_bounds_tracker(anim_key(&"file-actions-anchor".into()))),
                Some(app.flyout_action.unwrap_or("No action selected").to_owned())))
        .child(example_plain("Presentation",toggle_switch("command-expand")
            .header("Always show secondary commands").on(app.flyout_expanded)
            .on_change(move|v,_,cx|owner.update(cx,|app,cx|{app.flyout_expanded=v;cx.notify()})),None))
        .child(fluent_text("Use ← and → to move between actions. Press ↓ to open the list or Esc to close the flyout.").secondary())
        .into_any_element()
}

pub fn render_commandbar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let status = match app.cmd_last {
        Some(i) if i < CB_COMMANDS.len() => format!("You clicked: {}", CB_COMMANDS[i]),
        _ => "Click a command.".to_string(),
    };

    let cmd = |i: usize, secondary: bool, accel: &str| {
        let item = CommandBarItem::button(CB_COMMANDS[i], CB_COMMANDS[i]).secondary(secondary);
        if accel.is_empty() {
            item
        } else {
            item.accel(accel)
        }
    };

    let bar_card = |bar: fluent_gpui_components::CommandBar, status: &str| {
        card()
            .w_full()
            .gap(12.0)
            .child(fluent_text(status.to_string()).size(14.0))
            .child(bar)
    };

    // Bar 1: Labels show when open; secondary commands go to overflow menu.
    let v1_act = cx.entity().clone();
    let v1_open = cx.entity().clone();
    let labeled_items = vec![
        cmd(0, false, ""),
        cmd(1, false, ""),
        cmd(2, false, ""),
        CommandBarItem::separator(),
        CommandBarItem::toggle("Favorite", "Favorite", app.cmd_fav),
        cmd(8, true, "Ctrl+I"),
        cmd(9, true, "Ctrl+P"),
    ];
    let labeled_bar = command_bar("cb-labeled", labeled_items)
        .animated_icon(4, fluent_gpui_components::AnimatedIconSource::Favorite)
        .open(app.cmd_open)
        .on_open(move |open, _, cx| {
            v1_open.update(cx, |a, cx| {
                a.cmd_open = open;
                cx.notify();
            });
        })
        .on_invoke(move |idx, _, cx| {
            v1_act.update(cx, |a, cx| {
                match idx {
                    0 => a.cmd_last = Some(0),
                    1 => a.cmd_last = Some(1),
                    2 => a.cmd_last = Some(2),
                    4 => a.cmd_fav = !a.cmd_fav,
                    5 => a.cmd_last = Some(8),
                    6 => a.cmd_last = Some(9),
                    _ => {}
                }
                cx.notify();
            });
        });

    // Bar 2: Labels on the right with dynamic overflow.
    let v2_act = cx.entity().clone();
    let dynamic_items = vec![
        cmd(0, false, ""),
        cmd(1, false, ""),
        cmd(2, false, ""),
        cmd(3, false, ""),
        CommandBarItem::separator(),
        cmd(4, false, ""),
        cmd(5, false, ""),
        cmd(6, false, ""),
        cmd(7, false, ""),
        CommandBarItem::toggle("Bold", "Font", app.cmd_bold).secondary(true),
        cmd(8, true, "Ctrl+I"),
    ];
    let dynamic_bar = command_bar("cb-dynamic", dynamic_items)
        .animated_icon(5, fluent_gpui_components::AnimatedIconSource::Delete)
        .label_position(CommandBarLabelPosition::Right)
        .dynamic_overflow(true)
        .on_invoke(move |idx, _, cx| {
            v2_act.update(cx, |a, cx| {
                match idx {
                    0..=3 => a.cmd_last = Some(idx),
                    5..=8 => a.cmd_last = Some(idx - 1),
                    9 => a.cmd_bold = !a.cmd_bold,
                    10 => a.cmd_last = Some(8),
                    _ => {}
                }
                cx.notify();
            });
        });

    // Bar 3: Minimal closed display mode.
    let v3_act = cx.entity().clone();
    let minimal_items = vec![cmd(0, false, ""), cmd(1, false, ""), cmd(9, true, "Ctrl+P")];
    let minimal_bar = command_bar("cb-minimal", minimal_items)
        .closed_display_mode(CommandBarClosedDisplayMode::Minimal)
        .on_invoke(move |idx, _, cx| {
            v3_act.update(cx, |a, cx| {
                match idx {
                    0 => a.cmd_last = Some(0),
                    1 => a.cmd_last = Some(1),
                    2 => a.cmd_last = Some(9),
                    _ => {}
                }
                cx.notify();
            });
        });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "CommandBar",
            "A toolbar for primary commands, with secondary commands in an overflow menu.",
        ))
        .child(shared_command_example(app, cx))
        .child(example_plain(
            "Open the toolbar to show labels and secondary commands.",
            bar_card(labeled_bar, &status),
            None,
        ))
        .child(example_plain(
            "Labels on the right with dynamic overflow. Narrow the window to move commands into the menu.",
            bar_card(dynamic_bar, &status),
            None,
        ))
        .child(example_plain(
            "Minimal closed display mode.",
            bar_card(minimal_bar, &status),
            None,
        ))
        .into_any_element()
}

const MENU_CHOICES: [&str; 10] = [
    "(nothing yet)",
    "Send email",
    "Open calendar",
    "Print",
    "File > New",
    "File > Open...",
    "File > Exit",
    "Edit > Undo",
    "Edit > Redo",
    "Help > About",
];

/// 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/menus/menubar.c`.
pub fn render_menus(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let choice_idx = if app.menu_choice < MENU_CHOICES.len() {
        app.menu_choice
    } else {
        0
    };
    let groups = vec![
        MenuBarGroup {
            title: "File".into(),
            items: vec![
                MenuFlyoutEntry::item("New"),
                MenuFlyoutEntry::item("Open..."),
                MenuFlyoutEntry::Separator,
                MenuFlyoutEntry::item("Exit"),
            ],
        },
        MenuBarGroup {
            title: "Edit".into(),
            items: vec![
                MenuFlyoutEntry::with_icon("Undo", "Undo"),
                MenuFlyoutEntry::with_icon("Redo", "Redo"),
            ],
        },
        MenuBarGroup {
            title: "Help".into(),
            items: vec![MenuFlyoutEntry::item("About")],
        },
    ];

    let dropdown_entries = vec![
        MenuFlyoutEntry::with_icon("Send email", "Mail"),
        MenuFlyoutEntry::with_icon("Open calendar", "Forward"),
        MenuFlyoutEntry::Separator,
        MenuFlyoutEntry::with_icon("Print", "Print"),
    ];

    let v_mb = cx.entity().clone();
    let v_dd = cx.entity().clone();
    let v_rep = cx.entity().clone();
    let plural = if app.menu_repeats == 1 { "" } else { "s" };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Menus & links",
            "MenuBar and DropDownButton open flyout menus; RepeatButton fires while held; HyperlinkButton opens a URL.",
        ))
        .child(example_plain(
            "A MenuBar with File / Edit / Help menus.",
            card().w_full().child(
                menu_bar("mb-demo", groups).on_select(move |gi, ii, _, cx| {
                    let mapped = match (gi, ii) {
                        (0, 0) => 4,
                        (0, 1) => 5,
                        (0, 3) => 6,
                        (1, 0) => 7,
                        (1, 1) => 8,
                        (2, 0) => 9,
                        _ => 0,
                    };
                    v_mb.update(cx, |a, cx| {
                        a.menu_choice = mapped;
                        cx.notify();
                    });
                }),
            ),
            None,
        ))
        .child(example_section(
            "A DropDownButton with a menu.",
            dropdown_button("menus-dd-actions", "Actions").menu(
                dropdown_entries,
                move |idx, _, cx| {
                    let mapped = match idx {
                        0 => 1,
                        1 => 2,
                        3 => 3,
                        _ => 0,
                    };
                    v_dd.update(cx, |a, cx| {
                        a.menu_choice = mapped;
                        cx.notify();
                    });
                },
            ),
            Some(format!("Last choice: {}", MENU_CHOICES[choice_idx])),
        ))
        .child(example_section(
            "A RepeatButton keeps firing while pressed.",
            repeat_button("menus-repeat", "Click and hold").on_click(move |_, cx| {
                v_rep.update(cx, |a, cx| {
                    a.menu_repeats += 1;
                    cx.notify();
                });
            }),
            Some(format!("Fired {} time{plural}", app.menu_repeats)),
        ))
        .child(example_plain(
            "A HyperlinkButton opens the project page.",
            card().w_full().items_start().child(
                hyperlink_button("menus-link", "FluXent on GitHub")
                    .url("https://github.com/Project-Xent"),
            ),
            None,
        ))
        .into_any_element()
}

/// Demonstrates a veto, an asynchronous save, and a single final result.
fn review_dialog_example(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let handle = app.review_dialog.clone();
    let open = handle.clone();
    let toggle = cx.entity();
    let state = cx.entity();
    let host = cx.entity().downgrade();
    let checked = app.review_checked;
    let result = match app.review_result {
        None => "No result yet",
        Some(DialogResult::Primary) => "Saved",
        _ => "Cancelled",
    };
    let launch = button("review-open", "Review changes").on_click(move |w, cx| {
        if open.is_open() {
            return;
        }
        let result = open.show_async(w);
        let host = host.clone();
        w.spawn(cx, async move |cx| {
            let value = result.await;
            let _ = cx.update(|_, cx| {
                let _ = host.update(cx, |app, cx| {
                    app.review_result = Some(value);
                    app.review_checked = false;
                    app.review_feedback.clear();
                    cx.notify();
                });
            });
        })
        .detach();
    });
    let body = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            checkbox("review-confirm", "I reviewed the changes")
                .checked(checked)
                .on_change(move |value, _, cx| {
                    toggle.update(cx, |app, cx| {
                        app.review_checked = value;
                        app.review_feedback.clear();
                        cx.notify();
                    });
                }),
        )
        .child(
            fluent_text(app.review_feedback.clone())
                .size(13.)
                .secondary(),
        );
    let modal = content_dialog("review-save", "Save changes?")
        .handle(handle)
        .primary_text("Save")
        .close_text("Cancel")
        .default_button(DialogButton::Primary)
        .body(body)
        .content_height(82.)
        .on_closing(move |request, w, cx| {
            if request.result != DialogResult::Primary {
                return;
            }
            if !checked {
                request.cancel();
                state.update(cx, |app, cx| {
                    app.review_feedback = "Check the box before saving.".into();
                    cx.notify();
                });
                return;
            }
            let pending = request.get_deferral();
            state.update(cx, |app, cx| {
                app.review_feedback = "Saving…".into();
                cx.notify()
            });
            let live = state.downgrade();
            w.spawn(cx, async move |cx| {
                // Simulate an asynchronous save without writing any file.
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(350))
                    .await;
                let _ = cx.update(|w, cx| {
                    let allow = live.upgrade().is_some_and(|v| v.read(cx).review_checked);
                    pending.complete(allow, w, cx);
                });
            })
            .detach();
        });
    div().child(example_section(
        "Try Save before checking the box. After confirmation, Save waits for a simulated operation.",
        launch, Some(result.to_owned())
    )).child(modal).into_any_element()
}

pub fn render_dialog(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_open = cx.entity().clone();
    let v_res = cx.entity().clone();

    let result_label = match app.dialog_result {
        Some(DialogResult::None) => "Cancelled",
        Some(DialogResult::Primary) => "Deleted",
        Some(DialogResult::Secondary) => "Secondary",
        None => "(none yet)",
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ContentDialog",
            "Confirm an action, cancel an invalid request, or await a result.",
        ))
        .child(example_section(
            "A dialog with Delete / Cancel buttons. Cancel is the default.",
            button("dlg-open", "Show dialog").on_click(move |_, cx| {
                v_open.update(cx, |a, cx| {
                    a.dialog_open = true;
                    cx.notify();
                });
            }),
            Some(format!("Last result: {result_label}")),
        ))
        .child(review_dialog_example(app, cx))
        .child(
            content_dialog("dlg-main", "Delete file?")
                .open(app.dialog_open)
                .primary_text("Delete")
                .close_text("Cancel")
                .default_button(DialogButton::Close)
                .width(400.0)
                .content_height(56.0)
                .body(
                    fluent_text("This file will be permanently removed. This cannot be undone.")
                        .size(14.0),
                )
                .on_result(move |res, _, cx| {
                    v_res.update(cx, |a, cx| {
                        a.dialog_open = false;
                        a.dialog_result = Some(res);
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

pub fn render_task_dialog(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_info = cx.entity().clone();
    let v_warn = cx.entity().clone();
    let v_err = cx.entity().clone();
    let v_three = cx.entity().clone();
    let v_custom = cx.entity().clone();
    let v_scroll = cx.entity().clone();

    let v_prog_open = cx.entity().clone();
    let v_prog_25 = cx.entity().clone();
    let v_prog_65 = cx.entity().clone();
    let v_prog_100 = cx.entity().clone();
    let v_prog_indet = cx.entity().clone();
    let v_prog_close = cx.entity().clone();

    let v_modal_open = cx.entity().clone();
    let v_modal_res = cx.entity().clone();
    let root_entity = cx.entity().clone();

    let prog_open = app
        .task_dlg_progress_handle
        .as_ref()
        .is_some_and(|h| h.is_open(cx));

    let modal_icon = match app.task_dlg_modal_icon {
        1 => TaskDialogIcon::Information,
        2 => TaskDialogIcon::Warning,
        3 => TaskDialogIcon::Error,
        4 => TaskDialogIcon::Custom(gallery_assets::logo_svg()),
        _ => TaskDialogIcon::None,
    };
    let modal_progress = match app.task_dlg_modal_progress {
        1 => Some(TaskDialogProgress::Determinate(0.62)),
        2 => Some(TaskDialogProgress::Indeterminate),
        _ => None,
    };

    let icon_pill = |idx: usize, label: &'static str| {
        let view = root_entity.clone();
        button(format!("td-m-icon-{idx}"), label)
            .style(if app.task_dlg_modal_icon == idx {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .on_click(move |_, cx| {
                view.update(cx, |a, cx| {
                    a.task_dlg_modal_icon = idx;
                    cx.notify();
                });
            })
    };

    let prog_pill = |idx: usize, label: &'static str| {
        let view = root_entity.clone();
        button(format!("td-m-prog-{idx}"), label)
            .style(if app.task_dlg_modal_progress == idx {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .on_click(move |_, cx| {
                view.update(cx, |a, cx| {
                    a.task_dlg_modal_progress = idx;
                    cx.notify();
                });
            })
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TaskDialog (Fluent xdialog)",
            "Standalone top-level and in-window Fluent task dialogs modeled after Velopack's xdialog Direct2D Fluent backend.",
        ))
        .child(example_section(
            "Standalone top-level message dialogs (xdialog Fluent look).",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(button("td-info", "Info (OK)").on_click(move |_, cx| {
                    let v = v_info.clone();
                    open_message_info_ok(
                        "My App Updater",
                        "You're up to date",
                        "Fluent GPUI Gallery is already running the latest version.",
                        move |_, cx| {
                            v.update(cx, |a, cx| {
                                a.task_dlg_last_result = "Info OK closed".into();
                                cx.notify();
                            });
                        },
                        cx,
                    );
                }))
                .child(button("td-warn", "Warning (Yes / No)").on_click(move |_, cx| {
                    let v = v_warn.clone();
                    open_message_yes_no(
                        "My App Incorporated",
                        "New version available",
                        "Would you like to download and install version 2.4.0 now?",
                        TaskDialogIcon::Warning,
                        move |yes, _, cx| {
                            v.update(cx, |a, cx| {
                                a.task_dlg_last_result = if yes {
                                    "Warning Yes/No -> Yes".into()
                                } else {
                                    "Warning Yes/No -> No / Closed".into()
                                };
                                cx.notify();
                            });
                        },
                        cx,
                    );
                }))
                .child(button("td-err", "Error (Retry / Cancel)").on_click(move |_, cx| {
                    let v = v_err.clone();
                    open_message_retry_cancel(
                        "Network Error",
                        "Download failed",
                        "Could not reach the release server. Check your connection and try again.",
                        TaskDialogIcon::Error,
                        move |retry, _, cx| {
                            v.update(cx, |a, cx| {
                                a.task_dlg_last_result = if retry {
                                    "Error Retry/Cancel -> Retry".into()
                                } else {
                                    "Error Retry/Cancel -> Cancel / Closed".into()
                                };
                                cx.notify();
                            });
                        },
                        cx,
                    );
                }))
                .child(button("td-three", "3 Buttons (Save)").on_click(move |_, cx| {
                    let v = v_three.clone();
                    let opts = TaskDialogOptions::new("Unsaved changes")
                        .main_instruction("Save changes to release-notes.md?")
                        .message("Your changes will be lost if you close without saving.")
                        .icon(TaskDialogIcon::Warning)
                        .buttons(["Cancel", "Don't save", "Save"]);
                    open_task_dialog(
                        opts,
                        move |res, _, cx| {
                            v.update(cx, |a, cx| {
                                a.task_dlg_last_result = match res {
                                    TaskDialogResult::ButtonPressed(2) => "Save (index 2)".into(),
                                    TaskDialogResult::ButtonPressed(1) => {
                                        "Don't save (index 1)".into()
                                    }
                                    TaskDialogResult::ButtonPressed(0) => "Cancel (index 0)".into(),
                                    TaskDialogResult::ButtonPressed(i) => {
                                        format!("ButtonPressed({i})")
                                    }
                                    TaskDialogResult::WindowClosed => "WindowClosed".into(),
                                };
                                cx.notify();
                            });
                        },
                        cx,
                    );
                }))
                .child(button("td-custom", "Custom 48px Icon").on_click(move |_, cx| {
                    let v = v_custom.clone();
                    let opts = TaskDialogOptions::new("Fluent GPUI")
                        .main_instruction("Install Fluent GPUI Components?")
                        .message("A custom 48×48 icon leads the entire content column with a 16px gap, matching xdialog's XDialogIcon::Custom layout.")
                        .icon(TaskDialogIcon::Custom(gallery_assets::logo_svg()))
                        .buttons(["Cancel", "Install"]);
                    open_task_dialog(
                        opts,
                        move |res, _, cx| {
                            v.update(cx, |a, cx| {
                                a.task_dlg_last_result = format!("Custom icon -> {res:?}");
                                cx.notify();
                            });
                        },
                        cx,
                    );
                }))
                .child(button("td-scroll", "Long Scrollable Body").on_click(move |_, cx| {
                    let v = v_scroll.clone();
                    let body = "Release notes item: improved Direct2D-style Fluent TaskDialog layout with automatic wrapping, equal-width reversed buttons, keyboard-only focus rings, and an overlay ScrollViewer when content exceeds the height limit.\n\n".repeat(10);
                    let opts = TaskDialogOptions::new("Release Notes")
                        .main_instruction("What's new in 4.1")
                        .message(body)
                        .icon(TaskDialogIcon::Information)
                        .max_height(360.0)
                        .buttons(["Close", "Update now"]);
                    open_task_dialog(
                        opts,
                        move |res, _, cx| {
                            v.update(cx, |a, cx| {
                                a.task_dlg_last_result = format!("Scrollable -> {res:?}");
                                cx.notify();
                            });
                        },
                        cx,
                    );
                })),
            Some(format!("Last result: {}", app.task_dlg_last_result)),
        ))
        .child(example_section(
            "Standalone top-level Progress TaskDialog (live updates + keep-open Cancel callback).",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    button("td-prog-launch", "Open Progress Window")
                        .style(ButtonStyle::Accent)
                        .on_click(move |_, cx| {
                            let v = v_prog_open.clone();
                            let v_cb = v_prog_open.clone();
                            let opts = TaskDialogOptions::new("My App Updater")
                                .main_instruction("Installing update...")
                                .message("Downloading package (35%)...")
                                .icon(TaskDialogIcon::Information)
                                .progress_value(0.35)
                                .buttons(["Cancel"]);
                            let handle = open_progress_task_dialog(
                                opts,
                                move |_idx, proxy, _, cx| {
                                    proxy.set_main_instruction("Cancelling update...", cx);
                                    proxy.set_message(
                                        "Cleaning up temporary files. Click Close above to dismiss.",
                                        cx,
                                    );
                                    proxy.set_indeterminate(cx);
                                    v_cb.update(cx, |a, cx| {
                                        a.task_dlg_last_result =
                                            "Progress Cancel clicked (kept open)".into();
                                        cx.notify();
                                    });
                                    true
                                },
                                cx,
                            );
                            v.update(cx, |a, cx| {
                                a.task_dlg_progress_handle = handle;
                                a.task_dlg_progress_val = 0.35;
                                a.task_dlg_last_result = "Progress window opened".into();
                                cx.notify();
                            });
                        }),
                )
                .child(
                    button("td-prog-25", "Set 25%")
                        .enabled(prog_open)
                        .on_click(move |_, cx| {
                            let handle = v_prog_25.update(cx, |a, cx| {
                                a.task_dlg_progress_val = 0.25;
                                cx.notify();
                                a.task_dlg_progress_handle.clone()
                            });
                            if let Some(h) = handle {
                                h.set_value(0.25, cx);
                                h.set_message("Downloading package (25%)...", cx);
                            }
                        }),
                )
                .child(
                    button("td-prog-65", "Set 65%")
                        .enabled(prog_open)
                        .on_click(move |_, cx| {
                            let handle = v_prog_65.update(cx, |a, cx| {
                                a.task_dlg_progress_val = 0.65;
                                cx.notify();
                                a.task_dlg_progress_handle.clone()
                            });
                            if let Some(h) = handle {
                                h.set_value(0.65, cx);
                                h.set_message("Extracting files (65%)...", cx);
                            }
                        }),
                )
                .child(
                    button("td-prog-100", "Set 100%")
                        .enabled(prog_open)
                        .on_click(move |_, cx| {
                            let handle = v_prog_100.update(cx, |a, cx| {
                                a.task_dlg_progress_val = 1.0;
                                cx.notify();
                                a.task_dlg_progress_handle.clone()
                            });
                            if let Some(h) = handle {
                                h.set_value(1.0, cx);
                                h.set_message("Verifying installation (100%)...", cx);
                            }
                        }),
                )
                .child(
                    button("td-prog-indet", "Indeterminate")
                        .enabled(prog_open)
                        .on_click(move |_, cx| {
                            let handle = v_prog_indet.update(cx, |a, cx| {
                                cx.notify();
                                a.task_dlg_progress_handle.clone()
                            });
                            if let Some(h) = handle {
                                h.set_indeterminate(cx);
                                h.set_message("Wrapping up installation...", cx);
                            }
                        }),
                )
                .child(
                    button("td-prog-close", "Close Window")
                        .enabled(prog_open)
                        .on_click(move |_, cx| {
                            let handle = v_prog_close
                                .update(cx, |a, cx| {
                                    a.task_dlg_last_result = "Progress window closed".into();
                                    cx.notify();
                                    a.task_dlg_progress_handle.take()
                                });
                            if let Some(h) = handle {
                                h.close(cx);
                            }
                        }),
                ),
            Some(if prog_open {
                format!(
                    "Progress window is open ({:.0}%)",
                    app.task_dlg_progress_val * 100.0
                )
            } else {
                "Progress window is closed".into()
            }),
        ))
        .child(example_section(
            "In-window modal TaskDialog preview.",
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(fluent_text("Icon:").size(13.0))
                        .child(icon_pill(0, "None"))
                        .child(icon_pill(1, "Info"))
                        .child(icon_pill(2, "Warning"))
                        .child(icon_pill(3, "Error"))
                        .child(icon_pill(4, "Custom")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(fluent_text("Progress:").size(13.0))
                        .child(prog_pill(0, "None"))
                        .child(prog_pill(1, "Determinate 62%"))
                        .child(prog_pill(2, "Indeterminate")),
                )
                .child(
                    div().pt(px(4.0)).child(
                        button("td-modal-open", "Show In-Window TaskDialog").on_click(
                            move |_, cx| {
                                v_modal_open.update(cx, |a, cx| {
                                    a.task_dlg_modal_open = true;
                                    cx.notify();
                                });
                            },
                        ),
                    ),
                ),
            None,
        ))
        .child(
            task_dialog("td-modal-main", "In-Window TaskDialog")
                .open(app.task_dlg_modal_open)
                .main_instruction("Apply configuration changes?")
                .message("This modal uses the exact xdialog Fluent layout: 32px severity icon (or 48px custom icon), 4px ProgressBar, reversed equal-width buttons, and keyboard-only focus rings.")
                .icon(modal_icon)
                .progress(modal_progress)
                .buttons(["Cancel", "Apply"])
                .on_result(move |res, _, cx| {
                    v_modal_res.update(cx, |a, cx| {
                        a.task_dlg_modal_open = false;
                        a.task_dlg_last_result = format!("In-window modal -> {res:?}");
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

/// 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/dialogs/teachtip.c`.
pub fn render_teaching_tip(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_toggle = cx.entity().clone();
    let v_act = cx.entity().clone();
    let v_cls = cx.entity().clone();

    let status = if app.tip_open {
        "Tip is open."
    } else {
        "Tip is closed."
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TeachingTip",
            "A lightweight teaching surface with subtitle, action, and close affordances.",
        ))
        .child(example_section(
            "Untargeted tip toggled from the model.",
            button(
                "tip-toggle",
                if app.tip_open { "Hide tip" } else { "Show tip" },
            )
            .on_click(move |_, cx| {
                v_toggle.update(cx, |a, cx| {
                    a.tip_open = !a.tip_open;
                    cx.notify();
                });
            }),
            Some(status.to_string()),
        ))
        .child(
            teaching_tip(
                "tip-main",
                "Welcome to Fluent GPUI",
                "Explore the WinUI 3 control gallery.",
            )
            .open(app.tip_open)
            .icon("Lightbulb")
            .action_button_content(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(fluent_gpui_components::font_icon("Accept").size(14.))
                    .child("Got it"),
            )
            .action_button_style(ButtonStyle::Accent)
            .close_button_content("Dismiss")
            .untargeted(true)
            .on_action(move |_, cx| {
                v_act.update(cx, |a, cx| {
                    a.tip_actions += 1;
                    cx.notify();
                });
            })
            .on_close_reason(move |reason, _, cx| {
                v_cls.update(cx, |a, cx| {
                    a.tip_open = false;
                    a.tip_close_reason = reason.as_i32();
                    cx.notify();
                });
            }),
        )
        .child(example_plain(
            "Tip events.",
            card().w_full().child(
                fluent_text(format!(
                    "Action clicks: {}. Last close reason: {}.",
                    app.tip_actions, app.tip_close_reason
                ))
                .size(13.0),
            ),
            None,
        ))
        .into_any_element()
}
