use super::*;
use gpui::Edges;

pub(crate) struct WinDemo {
    pub layout_index: usize,
    pub pinned: bool,
    pub files: usize,
    pub saved: Option<&'static str>,
    pub menu: MenuFlyoutHandle,
    pub grip: f32,
    pub thumb: ThumbHandle,
    pub ended: Option<ThumbDragCompleted>,
    pub sections: HubHandle,
    pub bar: CommandBarHandle,
    pub items: ItemsRepeaterHandle,
    pub panel: usize,
    pub shade: usize,
    pub info_width: f32,
    pub header: Option<usize>,
    pub compact: bool,
    pub host: ScrollViewerHandle,
}
impl Default for WinDemo {
    fn default() -> Self {
        Self {
            grip: 96.,
            layout_index: 0,
            pinned: false,
            files: 1,
            saved: None,
            menu: Default::default(),
            thumb: Default::default(),
            ended: None,
            sections: Default::default(),
            bar: Default::default(),
            items: Default::default(),
            panel: 0,
            shade: 0,
            info_width: 480.,
            header: None,
            compact: true,
            host: Default::default(),
        }
    }
}

pub(crate) fn grip(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.win;
    let owner = cx.entity();
    let finish = owner.clone();
    let c = &cx.fluent_theme().colors;
    let track = div()
        .relative()
        .w(px(512.))
        .h(px(42.))
        .child(
            div()
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .top(px(19.))
                .h(px(4.))
                .bg(c.ctrl_strong_fill_disabled),
        )
        .child(
            thumb("playhead")
                .absolute()
                .left(px(d.grip))
                .top(px(5.))
                .size(px(32.))
                .background(c.accent_default)
                .handle(d.thumb.clone())
                .on_drag_delta(move |delta, _, cx| {
                    owner.update(cx, |a, cx| {
                        let d = &mut a.toolkit.extra.win;
                        d.grip = (d.grip + f32::from(delta.x)).clamp(0., 480.);
                        cx.notify()
                    })
                })
                .on_drag_completed(move |result, _, cx| {
                    finish.update(cx, |a, cx| {
                        a.toolkit.extra.win.ended = Some(result);
                        cx.notify()
                    })
                }),
        );
    let output = if d.thumb.is_dragging() {
        format!("Dragging   {:.0} DIP", d.grip)
    } else if let Some(result) = d.ended {
        format!("DragCompleted   Δx {:+.0} DIP", f32::from(result.change.x))
    } else {
        "Drag the blue square.".into()
    };
    let scene = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(fluent_text(format!("{:.0}%", d.grip / 4.8)).style(TypeStyle::Subtitle))
        .child(anchored("thumb-track", 512., 42., track))
        .child(
            tick_bar()
                .w(px(512.))
                .h(px(9.))
                .tick_frequency(5.)
                .reserved_space(32.),
        )
        .child(
            div()
                .w(px(512.))
                .flex()
                .justify_between()
                .child(fluent_text("0"))
                .child(fluent_text("100")),
        );
    page(
        "Thumb",
        "Track a drag independently of the control that owns the value.",
    )
    .child(example_section("Thumb and TickBar", scene, Some(output)))
    .into_any_element()
}

const TITLES: [&str; 4] = ["Albums", "Artists", "Playlists", "Favorites"];
pub(crate) fn library(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.win;
    let owner = cx.entity();
    let sections = TITLES.iter().enumerate().map(|(i, title)| {
        let content = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(tile(i, format!("0{}", i + 1)).h(px(108.)))
            .child(
                fluent_text(
                    [
                        "New releases",
                        "In rotation",
                        "Weekend mix",
                        "Recently saved",
                    ][i],
                )
                .secondary(),
            );
        HubSection::new(*title)
            .extent(300.)
            .is_header_interactive(true)
            .content_template(content)
    });
    let library = hub("music")
        .header("Library")
        .sections(sections)
        .handle(d.sections.clone())
        .on_section_header_click(move |i, _, cx| {
            owner.update(cx, |app, cx| {
                app.toolkit.extra.win.header = Some(i);
                cx.notify()
            })
        });
    let nav = row().children(TITLES.iter().enumerate().map(|(i, title)| {
        let h = d.sections.clone();
        let id = ["albums", "artists", "playlists", "favorites"][i];
        anchored(
            id,
            100.,
            32.,
            button(id, *title).on_click(move |w, _| h.scroll_to_section(i, w)),
        )
    }));
    let visible = d
        .sections
        .sections_in_view()
        .into_iter()
        .filter_map(|i| TITLES.get(i).copied())
        .collect::<Vec<_>>()
        .join(", ");
    let details = d.header.map_or_else(
        || format!("In view   {visible}"),
        |i| format!("Header clicked   {}", TITLES[i]),
    );
    let description = "Jump to a section or click its header. The large title stays in place while the sections scroll.";
    page("Hub", description)
        .child(nav)
        .child(example_section(
            "HubSection and ScrollToSection",
            anchored("hub-viewport", 560., 280., library),
            Some(details),
        ))
        .into_any_element()
}
pub(crate) fn bar(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.win;
    let owner = cx.entity();
    let active = d.bar.is_open();
    let h = if d.compact { 48. } else { 24. };
    let surface = app_bar("workspace")
        .handle(d.bar.clone())
        .closed_display_mode(if d.compact {
            CommandBarClosedDisplayMode::Compact
        } else {
            CommandBarClosedDisplayMode::Minimal
        })
        .content(
            div()
                .flex()
                .gap(px(12.))
                .items_center()
                .child(font_icon("folder").size(20.))
                .child(fluent_text("Workspace").style(TypeStyle::BodyStrong)),
        );
    let bar = div()
        .flex()
        .flex_col()
        .gap(px(24.))
        .pt(px(20.))
        .child(anchored("workspace-bar", 480., h, surface))
        .child(anchored(
            "bar-compact",
            160.,
            32.,
            toggle_switch("compact")
                .labels("Minimal", "Compact")
                .on(d.compact)
                .on_change(move |v, _, cx| {
                    owner.update(cx, |a, cx| {
                        a.toolkit.extra.win.compact = v;
                        cx.notify()
                    })
                }),
        ));
    let mut panel = info_bar_panel()
        .w(px(d.info_width))
        .h(px(140.))
        .bg(cx.fluent_theme().colors.card_bg_default)
        .horizontal_orientation_padding(Edges::all(px(8.)))
        .vertical_orientation_padding(Edges::all(px(8.)));
    for (i, (title, width)) in [("Status", 88.), ("Sync complete", 156.), ("Dismiss", 112.)]
        .into_iter()
        .enumerate()
    {
        panel = panel.item(
            tile(i, title).w(px(width)).h(px(32.)),
            Edges {
                left: px(6.),
                right: px(6.),
                ..Default::default()
            },
            Edges {
                top: px(3.),
                bottom: px(3.),
                ..Default::default()
            },
        );
    }
    let description = "Open the action bar with the ellipsis. Select a closed display mode or resize the status panel below.";
    page("AppBar", description)
        .child(example_section(
            "Compact and Minimal",
            bar,
            Some(if active { "Open" } else { "Closed" }.into()),
        ))
        .child(example_section(
            "InfoBarPanel",
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(setting(
                    cx,
                    "Panel width",
                    d.info_width,
                    260.,
                    540.,
                    4.,
                    |d, v| d.extra.win.info_width = v,
                ))
                .child(panel),
            None,
        ))
        .into_any_element()
}

pub(crate) fn commands(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.win;
    let owner = cx.entity();
    let pin = owner.clone();
    let show = d.menu.clone();
    let create = app_bar_button("new-file", "New", "Add").on_click(move |_, cx| {
        owner.update(cx, |a, cx| {
            a.toolkit.extra.win.files += 1;
            cx.notify()
        })
    });
    let pinned =
        app_bar_toggle_button("pin-file", "Pin", "Pin", d.pinned).on_change(move |v, _, cx| {
            pin.update(cx, |a, cx| {
                a.toolkit.extra.win.pinned = v;
                cx.notify()
            })
        });
    let save = app_bar_button("save-file", "Save", "Save").on_click(move |w, cx| {
        if let Some(b) = FluentAnimator::anchor_bounds(anim_key(&"save-file-abb-0".into()), cx) {
            show.show_at(gpui::point(b.left(), b.bottom()), w, cx)
        }
    });
    let command = |title: &'static str| {
        let owner = cx.entity();
        FluentCommand::new(title, move |_, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.extra.win.saved = Some(title);
                cx.notify()
            })
        })
    };
    let menu = menu_flyout_presenter(
        "save-options",
        vec![
            MenuFlyoutEntry::split(
                command("Save").icon("Save"),
                vec![
                    MenuFlyoutEntry::command(command("Save a copy")),
                    MenuFlyoutEntry::command(command("Save as PDF")),
                ],
            ),
            MenuFlyoutEntry::command(command("Save all")),
        ],
    )
    .width(208.)
    .anchored(d.menu.clone());
    let tools = div()
        .flex()
        .items_center()
        .child(create)
        .child(AppBarSeparator::default())
        .child(pinned)
        .child(save)
        .child(menu);
    let status = format!(
        "Files   {}     •     {}     •     {}",
        d.files,
        if d.pinned { "Pinned" } else { "Unpinned" },
        d.saved.unwrap_or("Unsaved")
    );
    let container = AppBarElementContainer::new(fluent_text("Reading list"), 136.);
    let description = "Open Save. Choose the label to save immediately or use the chevron to choose a different format.";
    page("AppBar buttons", description)
        .child(example_section(
            "Standalone commands and SplitMenuFlyoutItem",
            tools,
            Some(status),
        ))
        .child(example_section(
            "AppBarElementContainer",
            div().w(px(380.)).child(
                command_bar("reading", vec![CommandBarItem::button("Books", "book")])
                    .element(container),
            ),
            None,
        ))
        .into_any_element()
}

pub(crate) fn collection(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.win;
    let owner = cx.entity();
    let panel: ItemsPanel = match d.panel {
        0 => ItemsStackPanel::default()
            .item_extent(48.)
            .cache_length(1.)
            .into(),
        1 => ItemsWrapGrid::default()
            .orientation(PanelOrientation::Horizontal)
            .item_width(92.)
            .item_height(48.)
            .into(),
        2 => WrapGrid::default()
            .orientation(PanelOrientation::Vertical)
            .item_width(92.)
            .item_height(48.)
            .into(),
        3 => VirtualizingStackPanel::default()
            .item_extent(48.)
            .are_scroll_snap_points_regular(true)
            .into(),
        _ => CarouselPanel::default()
            .item_extent(112.)
            .orientation(PanelOrientation::Horizontal)
            .into(),
    };
    let options = ["Stack", "Tiles", "Wrap", "Virtual", "Carousel"]
        .into_iter()
        .map(SegmentedItem::new)
        .collect();
    let selection = segmented("items-panel", options)
        .selected(d.panel)
        .on_select(move |s, w, cx| {
            if let Some(&i) = s.first() {
                owner.update(cx, |a, cx| {
                    let d = &mut a.toolkit.extra.win;
                    d.panel = i;
                    d.items.scroll_handle().scroll_to(0., 0., w);
                    cx.notify()
                })
            }
        });
    let items = items_control(("collection", d.panel), 10000, |i| {
        div()
            .size_full()
            .p(px(3.))
            .child(tile(i, (i + 1).to_string()))
    })
    .items_panel(panel)
    .handle(d.items.clone())
    .height(240.);
    let mut jump = row();
    for (id, index) in [("First", 0), ("Show 500", 499), ("Last", 9999)] {
        let h = d.items.clone();
        jump = jump.child(anchored(
            id,
            96.,
            32.,
            button(id, id).on_click(move |w, _| h.bring_into_view(index, w)),
        ))
    }
    let status = format!(
        "Visible   {} – {}     •     Cached   {} – {}",
        d.items.first_visible_index().unwrap_or(0) + 1,
        d.items.last_visible_index().unwrap_or(0) + 1,
        d.items.first_cache_index().unwrap_or(0) + 1,
        d.items.last_cache_index().unwrap_or(0) + 1
    );
    let anchor = d.host.clone();
    let viewer = scroll_viewer("anchored-scroll")
        .handle(anchor.clone())
        .h(112.)
        .child(div().flex().flex_col().children((0..28).map(|i| {
            anchor.anchor_candidate(
                format!("Row {i}"),
                tile(i, format!("Row {i}")).h(px(42.)).flex_none(),
            )
        })));
    let description = "Choose a panel and jump through 10,000 items. Only the visible and cached containers are realized.";
    page("ItemsControl", description)
        .child(selection)
        .child(example_section(
            "ItemsPanel",
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(anchored("items-viewport", 460., 240., items))
                .child(jump),
            Some(status),
        ))
        .child(example_section(
            "ItemsRepeaterScrollHost",
            div()
                .w(px(460.))
                .child(items_repeater_scroll_host(viewer).vertical_anchor_ratio(0.5)),
            anchor.current_anchor().map(|s| s.to_string()),
        ))
        .into_any_element()
}

pub(crate) fn content(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let index = app.toolkit.extra.win.layout_index;
    let owner = cx.entity();
    let labels = ["Start", "Center", "End"];
    let selector = segmented(
        "host-layout",
        labels.into_iter().map(SegmentedItem::new).collect(),
    )
    .selected(index)
    .on_select(move |v, _, cx| {
        if let Some(&i) = v.first() {
            owner.update(cx, |a, cx| {
                a.toolkit.extra.win.layout_index = i;
                cx.notify()
            })
        }
    });
    let align = [
        ContentAlignment::Start,
        ContentAlignment::Center,
        ContentAlignment::End,
    ][index];
    let c = &cx.fluent_theme().colors;
    let present = content_presenter(tile(index, labels[index]).w(px(112.)).h(px(52.)))
        .border_thickness(1.)
        .border_brush(c.card_stroke_default)
        .corner_radius(8.)
        .padding(12.)
        .horizontal_content_alignment(align)
        .vertical_content_alignment(align)
        .w(px(324.))
        .h(px(160.));
    let host = content_control(
        "demo-content",
        tile(index, labels[index]).w(px(112.)).h(px(52.)),
    )
    .bg(c.ctrl_alt_fill_secondary)
    .rounded(px(8.))
    .padding(12.)
    .w(px(324.))
    .h(px(160.))
    .horizontal_content_alignment(align)
    .vertical_content_alignment(align)
    .content_transition(index, ContentTransition::default());
    let collection = items_presenter(
        equal_panel()
            .w(px(480.))
            .h(px(52.))
            .spacing(6.)
            .children((0..index + 3).map(|i| tile(i, (i + 1).to_string()))),
    )
    .header(fluent_text("Recent files").style(TypeStyle::BodyStrong))
    .footer(fluent_text(format!("{} items", index + 3)).secondary())
    .gap(px(8.));
    let description = "Choose an alignment to move both samples. The left sample also applies a content transition.";
    page("ContentControl", description)
        .child(selector)
        .child(example_section(
            "ContentControl and ContentPresenter",
            row().child(host).child(present),
            None,
        ))
        .child(example_section(
            "UserControl with ItemsPresenter",
            user_control("user-files", collection),
            None,
        ))
        .into_any_element()
}

pub(crate) fn material(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let d = &app.toolkit.extra.win;
    let owner = cx.entity();
    let current = [
        gpui::transparent_black(),
        rgb(0x0078d4).into(),
        rgb(0xc239b3).into(),
        rgb(0x10893e).into(),
    ][d.shade];
    let choices = segmented(
        "overlay-ink",
        ["Original", "Ocean", "Orchid", "Forest"]
            .into_iter()
            .map(SegmentedItem::new)
            .collect(),
    )
    .selected(d.shade)
    .on_select(move |s, _, cx| {
        if let Some(&i) = s.first() {
            owner.update(cx, |a, cx| {
                a.toolkit.extra.win.shade = i;
                cx.notify()
            })
        }
    });
    let source = fluent_text("Fluent")
        .size(52.)
        .weight(gpui::FontWeight::SEMIBOLD);
    let text = monochromatic_overlay_presenter()
        .source_element(source)
        .replacement_color(current);
    let logo = fluent_image(FluentImageSource::from_bytes(
        "mask-logo.svg",
        include_bytes!("../../../assets/logo.svg").as_slice(),
    ))
    .id("ink-logo")
    .size(100., 100.);
    let icon = monochromatic_overlay_presenter()
        .source_element(logo)
        .replacement_color(current);
    let material = [
        Backdrop::Mica,
        Backdrop::MicaAlt,
        Backdrop::Acrylic,
        Backdrop::None,
    ][d.shade];
    let back = system_backdrop_element("local-material")
        .size_full()
        .corner_radius(8.)
        .system_backdrop(
            SystemBackdrop::new(material).fallback_color(cx.fluent_theme().colors.card_bg_default),
        );
    let card = div().relative().w(px(480.)).h(px(140.)).child(back).child(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(22.))
            .child(icon)
            .child(text),
    );
    page(
        "Overlay and backdrop",
        "Select a replacement color. Transparent preserves the source colors.",
    )
    .child(choices)
    .child(example_section(
        "MonochromaticOverlayPresenter and SystemBackdropElement",
        card,
        Some(format!("Requested material   {material:?}")),
    ))
    .into_any_element()
}
