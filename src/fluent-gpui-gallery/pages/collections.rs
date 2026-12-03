use fluent_gpui_components::{
    ActiveFluentTheme, DetailsColumn, GridTile, PipsNavVisibility, SortDir, TreeNode, card,
    details_header, flip_view, fluent_text, grid_view, list_box, list_view, metrics, pips_pager,
    refresh_container, tree_view,
};
use gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::pages::home_settings::{example_section, page_header};
use crate::state::GalleryApp;

pub fn render_flipview(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    const TITLES: [&str; 5] = ["Sunrise", "Forest", "Ocean", "Dunes", "Aurora"];
    let v_flip = cx.entity().clone();
    let v_pips = cx.entity().clone();

    let pages = TITLES.iter().enumerate().map(|(i, title)| {
        card()
            .w_full()
            .h_full()
            .gap(4.0)
            .items_center()
            .justify_center()
            .child(
                fluent_text(*title)
                    .size(32.0)
                    .weight(FontWeight::SEMIBOLD),
            )
            .child(fluent_text(format!("Page {} of {}", i + 1, TITLES.len())).size(13.0))
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "FlipView",
            "One page at a time: hover for the nav arrows, use the wheel or arrow keys, or drive it from the PipsPager below — both post the same message.",
        ))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(fluent_text("FlipView + PipsPager sharing one selected index.").size(14.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            flip_view("fv-main", TITLES.len(), app.flip_idx)
                                .width(560.0)
                                .height(300.0)
                                .pages(pages)
                                .on_change(move |idx, _, cx| {
                                    v_flip.update(cx, |a, cx| {
                                        a.flip_idx = idx;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            pips_pager("fv-pips", TITLES.len(), app.flip_idx)
                                .nav_visibility(PipsNavVisibility::OnHover)
                                .on_select(move |idx, _, cx| {
                                    v_pips.update(cx, |a, cx| {
                                        a.flip_idx = idx;
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_gridview(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let tiles = vec![
        GridTile::new("Documents", "24 files", "OpenFile"),
        GridTile::new("Pictures", "142 items", "SlideShow"),
        GridTile::new("Downloads", "18 archives", "Download"),
        GridTile::new("Music", "64 tracks", "Sound"),
        GridTile::new("Videos", "9 clips", "Video"),
        GridTile::new("Projects", "12 repos", "Folder"),
    ];
    let label = app
        .grid_sel
        .and_then(|i| tiles.get(i))
        .map(|t| t.title.to_string())
        .unwrap_or_else(|| "None".into());
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "GridView",
            "Responsive tile grid with WinUI 3 accent selection outline and check badge.",
        ))
        .child(example_section(
            "Click any tile to select.",
            grid_view("gv-main", tiles)
                .selected(app.grid_sel)
                .on_select(move |i, _, cx| {
                    v.update(cx, |a, cx| {
                        a.grid_sel = Some(i);
                        cx.notify();
                    });
                }),
            Some(format!("Selected tile: {label}")),
        ))
        .into_any_element()
}

pub fn render_items_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let colors = &cx.fluent_theme().colors;
    let hover_bg = colors.ctrl_fill_secondary;
    let press_bg = colors.ctrl_fill_tertiary;
    let card_bg = colors.card_bg_default;
    let card_stroke = colors.card_stroke_default;
    let text_secondary = colors.text_secondary;

    let inv = match app.items_invoked {
        Some(i) => format!("Invoked: {i}"),
        None => "Tap a cell to invoke.".to_string(),
    };

    let mut flow = div().w_full().flex().flex_wrap().gap(px(8.0));
    for i in 0..24usize {
        let v_inv = cx.entity().clone();
        flow = flow.child(
            div()
                .id(ElementId::Name(format!("items-view-cell-{i}").into()))
                .w(px(140.0))
                .h(px(96.0))
                .p(px(12.0))
                .rounded(px(metrics::CARD_CORNER_RADIUS))
                .bg(card_bg)
                .border_1()
                .border_color(card_stroke)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(press_bg))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .on_click(move |_, _, cx| {
                    v_inv.update(cx, |a, cx| {
                        a.items_invoked = Some(i);
                        cx.notify();
                    });
                })
                .child(
                    fluent_text(format!("Item {i}"))
                        .size(14.0)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(fluent_text("Tap to invoke").size(11.0).color(text_secondary)),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ItemsView",
            "ItemsRepeater + layout + ItemContainer chrome. Here: a wrapping flow of 24 cards.",
        ))
        .child(example_section(
            "Flow layout with ItemInvoked (no selection chrome).",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .id("items-view-scroll")
                        .w_full()
                        .h(px(360.0))
                        .overflow_y_scroll()
                        .child(flow),
                )
                .child(fluent_text(inv).size(13.0)),
            None,
        ))
        .into_any_element()
}

pub fn render_listview(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let items = [
        "Alice Chen — Design Systems",
        "Ben Park — GPU Rendering",
        "Chloe Rivera — Accessibility",
        "David Kim — Windowing & Mica",
        "Elena Rossi — Typography",
    ];
    let sel = app
        .listview_sel
        .and_then(|i| items.get(i))
        .copied()
        .unwrap_or("None");
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ListView",
            "Single-select vertical list with WinUI 3 accent indicator pill.",
        ))
        .child(example_section(
            "Team members ListView.",
            list_view("lv-main", items)
                .selected(app.listview_sel)
                .on_select(move |i, _, cx| {
                    v.update(cx, |a, cx| {
                        a.listview_sel = Some(i);
                        cx.notify();
                    });
                }),
            Some(format!("Selected: {sel}")),
        ))
        .into_any_element()
}

pub fn render_listbox(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let items = ["Blue", "Green", "Red", "Yellow", "Purple"];
    let sel = app
        .listbox_sel
        .and_then(|i| items.get(i))
        .copied()
        .unwrap_or("None");
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ListBox",
            "Bordered inline list control styled with the `list_box_bg` token.",
        ))
        .child(example_section(
            "Pick an item from ListBox.",
            div().w(px(260.0)).child(
                list_box("lb-main", items)
                    .selected(app.listbox_sel)
                    .on_select(move |i, _, cx| {
                        v.update(cx, |a, cx| {
                            a.listbox_sel = Some(i);
                            cx.notify();
                        });
                    }),
            ),
            Some(format!("Selected: {sel}")),
        ))
        .into_any_element()
}

pub fn render_pull_refresh(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v = cx.entity().clone();
    let colors = &cx.fluent_theme().colors;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(colors.text_primary)
                .child(format!("Feed snapshot #{}", app.refresh_count + 1)),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(colors.text_secondary)
                .child("Trigger refresh above to reload content."),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "PullToRefresh / RefreshContainer",
            "Container with refresh trigger header and live status indicator.",
        ))
        .child(example_section(
            "Click Pull / Refresh to increment the snapshot.",
            refresh_container("rc-main")
                .status(format!("Refreshed {} times", app.refresh_count))
                .content(body)
                .on_refresh(move |_, cx| {
                    v.update(cx, |a, cx| {
                        a.refresh_count += 1;
                        cx.notify();
                    });
                }),
            None,
        ))
        .into_any_element()
}

pub fn render_details(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let cols = vec![
        DetailsColumn::new("Name", 220.0),
        DetailsColumn::new("Type", 140.0),
        DetailsColumn::new("Size", 100.0),
    ];
    let mut rows: Vec<[&str; 3]> = vec![
        ["theme.rs", "Rust Source", "12 KB"],
        ["icon.rs", "Rust Source", "6 KB"],
        ["motion.rs", "Rust Source", "8 KB"],
        ["navigation.rs", "Rust Source", "16 KB"],
        ["datetime.rs", "Rust Source", "14 KB"],
    ];
    let col = app.details_sort_col.min(2);
    rows.sort_by(|a, b| match app.details_sort_dir {
        SortDir::Ascending => a[col].cmp(b[col]),
        SortDir::Descending => b[col].cmp(a[col]),
    });
    let row_strings = rows
        .into_iter()
        .map(|r| r.into_iter().map(Into::into).collect())
        .collect();
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Details header",
            "Sortable Explorer-style column header bar with ascending/descending indicators.",
        ))
        .child(example_section(
            "Click any column header to sort.",
            details_header("dh-main", cols, row_strings)
                .sort(app.details_sort_col, app.details_sort_dir)
                .on_sort(move |ci, _, cx| {
                    v.update(cx, |a, cx| {
                        if a.details_sort_col == ci {
                            a.details_sort_dir = match a.details_sort_dir {
                                SortDir::Ascending => SortDir::Descending,
                                SortDir::Descending => SortDir::Ascending,
                            };
                        } else {
                            a.details_sort_col = ci;
                            a.details_sort_dir = SortDir::Ascending;
                        }
                        cx.notify();
                    });
                }),
            None,
        ))
        .into_any_element()
}

pub fn render_tree_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_tog = cx.entity().clone();
    let v_sel = cx.entity().clone();
    let sel_str = app
        .tree_sel
        .as_ref()
        .map(|p| format!("{p:?}"))
        .unwrap_or_else(|| "None".into());

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TreeView",
            "Hierarchical tree control matching `oxent::TreeNode` with expand/collapse chevrons.",
        ))
        .child(example_section(
            "Workspace folder tree.",
            tree_view("tv-main", app.tree_nodes.clone())
                .selected_path(app.tree_sel.clone())
                .on_toggle(move |path, _, cx| {
                    v_tog.update(cx, |a, cx| {
                        TreeNode::toggle_at_path(&mut a.tree_nodes, &path);
                        cx.notify();
                    });
                })
                .on_select(move |path, _, cx| {
                    v_sel.update(cx, |a, cx| {
                        a.tree_sel = Some(path);
                        cx.notify();
                    });
                }),
            Some(format!("Selected path: {sel_str}")),
        ))
        .into_any_element()
}
