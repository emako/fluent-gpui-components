use std::sync::LazyLock;

use fluent_gpui_components::{
    ActiveFluentTheme, Button, DetailsColumn, ListSelectionMode, PipsNavVisibility, SortDir,
    TreeNode, card, details_header, flip_view, fluent_text, grid_view, list_box, list_view,
    metrics, pips_pager, refresh_container, tree_view,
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
            .child(fluent_text(*title).size(32.0).weight(FontWeight::SEMIBOLD))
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

const GRID_GROUPS: [i32; 10] = [7, 12, 3, 18, 5, 9, 14, 2, 11, 6];

fn grid_cell(i: usize) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            fluent_text(i.to_string())
                .size(20.0)
                .weight(FontWeight::SEMIBOLD),
        )
        .child(fluent_text(format!("Item {i}")).size(11.0))
}

fn grid_header(group: usize) -> impl IntoElement {
    fluent_text(format!("Group {}", group + 1)).size(20.0)
}

pub fn render_gridview(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let status = match app.grid_sel {
        Some(i) => format!("Selected cell: {i}"),
        None => "Nothing selected yet.".to_string(),
    };
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "GridView",
            "The same virtualized items host wrapping cells across auto-fit columns. Arrow keys navigate in 2D; the selection ring is the WinUI accent border.",
        ))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(fluent_text("10,000 uniform cells; columns follow the width.").size(14.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            grid_view("gv-main", 10_000, grid_cell)
                                .item_size(152.0, 104.0)
                                .height(420.0)
                                .selected(app.grid_sel)
                                .on_select(move |i, _, cx| {
                                    v.update(cx, |a, cx| {
                                        a.grid_sel = i;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(fluent_text(status).size(13.0)),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(fluent_text(
                    "Grouped: each group starts a new row under its header; headers stick while the group is in view.",
                ).size(14.0))
                .child(
                    grid_view("gv-grouped", 0, grid_cell)
                        .item_size(152.0, 104.0)
                        .height(420.0)
                        .groups(GRID_GROUPS, grid_header),
                ),
        )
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
                .child(
                    fluent_text("Tap to invoke")
                        .size(11.0)
                        .color(text_secondary),
                ),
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
    const FIRST_NAMES: [&str; 12] = [
        "Ada", "Grace", "Alan", "Edsger", "Donald", "Barbara", "John", "Ken", "Dennis", "Bjarne",
        "Anders", "Lin",
    ];
    const LAST_NAMES: [&str; 12] = [
        "Lovelace",
        "Hopper",
        "Turing",
        "Dijkstra",
        "Knuth",
        "Liskov",
        "Backus",
        "Thompson",
        "Ritchie",
        "Stroustrup",
        "Hejlsberg",
        "Xu",
    ];
    const WORDS: [&str; 22] = [
        "layout",
        "measures",
        "every",
        "realized",
        "row",
        "while",
        "the",
        "rest",
        "of",
        "the",
        "list",
        "uses",
        "an",
        "average",
        "so",
        "scrolling",
        "stays",
        "smooth",
        "even",
        "when",
        "heights",
        "vary",
    ];

    static CONTACT_GROUPS: LazyLock<Vec<i32>> = LazyLock::new(|| {
        (0..26)
            .map(|i| if i % 9 == 8 { 0 } else { 2 + (i * 7) % 11 })
            .collect()
    });
    static CONTACT_NAMES: LazyLock<Vec<String>> = LazyLock::new(|| {
        let contact_group = |index: i32| -> usize {
            let mut rem = index;
            for (i, &size) in CONTACT_GROUPS.iter().enumerate() {
                if rem < size {
                    return i;
                }
                rem -= size;
            }
            25
        };
        let count = CONTACT_GROUPS.iter().sum::<i32>().min(256);
        (0..count)
            .map(|i| {
                let letter = (b'A' + contact_group(i) as u8) as char;
                format!(
                    "{letter}. {} (#{i})",
                    FIRST_NAMES[i as usize % FIRST_NAMES.len()]
                )
            })
            .collect()
    });

    let list_row = |i: usize| {
        let first = FIRST_NAMES[i % FIRST_NAMES.len()];
        let last = LAST_NAMES[(i / 7) % LAST_NAMES.len()];
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .w(px(64.0))
                    .child(fluent_text(i.to_string()).size(12.0)),
            )
            .child(fluent_text(format!("{first} {last}")).size(14.0))
    };

    let note_row = |i: usize| {
        let nwords = 3 + (i * 7) % 41;
        let body = (0..nwords)
            .map(|w| WORDS[(i + w * 5) % WORDS.len()])
            .collect::<Vec<_>>()
            .join(" ");
        div()
            .w_full()
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(fluent_text(format!("Note {i}")).weight(FontWeight::SEMIBOLD))
            .child(fluent_text(format!("{body}.")).size(13.0))
    };

    let contact_header = |group: usize| {
        let letter = (b'A' + group as u8) as char;
        fluent_text(letter.to_string()).size(20.0)
    };

    let contact_row = |i: usize| {
        let name = CONTACT_NAMES.get(i).cloned().unwrap_or_default();
        fluent_text(name).size(14.0)
    };

    let example = |caption: &str, content: AnyElement| {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(fluent_text(caption.to_string()).size(14.0))
            .child(content)
    };

    let status = match app.listview_sel {
        Some(i) => format!("Selected row: {i}"),
        None => "Nothing selected yet.".to_string(),
    };
    let multi_status = match app.listview_multi_lead {
        Some(i) => format!("Lead selection: row {i}"),
        None => "Selection is control-retained; the lead index posts here.".to_string(),
    };

    let v_sel = cx.entity().clone();
    let v_multi = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ListView",
            "A virtualized list: 100,000 rows, but only the viewport's worth of controls exist. Scrolling recycles rows in place.",
        ))
        .child(example(
            "Click a row to select it.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    list_view("lv-virtual", 100_000, list_row)
                        .height(420.0)
                        .item_height(40.0)
                        .selected(app.listview_sel)
                        .on_select(move |sel, _, cx| {
                            v_sel.update(cx, |a, cx| {
                                a.listview_sel = sel;
                                cx.notify();
                            });
                        }),
                )
                .child(fluent_text(status).size(13.0))
                .into_any_element(),
        ))
        .child(example(
            "SelectionMode Extended: Ctrl+click toggles, Shift+click ranges, Ctrl+A selects all. Drag from the empty area below the rows to box-select; Ctrl inverts, Shift extends.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    list_view("lv-extended", 12, list_row)
                        .height(600.0)
                        .item_height(40.0)
                        .selection_mode(ListSelectionMode::Extended)
                        .rect_select(true)
                        .on_select(move |lead, _, cx| {
                            v_multi.update(cx, |a, cx| {
                                a.listview_multi_lead = lead;
                                cx.notify();
                            });
                        }),
                )
                .child(fluent_text(multi_status).size(13.0))
                .into_any_element(),
        ))
        .child(example(
            "Variable-height rows: 10,000 notes measured as they are realized; resize the window to rewrap.",
            list_view("lv-notes", 10_000, note_row)
                .height(360.0)
                .into_any_element(),
        ))
        .child(example(
            "Grouped with sticky headers: the current group's header stays pinned until the next one pushes it out.",
            list_view("lv-grouped", 0, contact_row)
                .height(360.0)
                .item_height(40.0)
                .groups(CONTACT_GROUPS.iter().copied(), contact_header)
                .names(CONTACT_NAMES.iter().cloned())
                .into_any_element(),
        ))
        .into_any_element()
}

pub fn render_listbox(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    const FONTS: [&str; 10] = [
        "Arial",
        "Calibri",
        "Cambria",
        "Consolas",
        "Courier New",
        "Georgia",
        "Segoe UI",
        "Tahoma",
        "Times New Roman",
        "Verdana",
    ];
    let status = app
        .listbox_sel
        .and_then(|i| FONTS.get(i))
        .map(|font| format!("Font: {font}"))
        .unwrap_or_else(|| "Pick a font.".to_string());
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ListBox",
            "The bordered list surface with accent-filled selection.",
        ))
        .child(example_section(
            "Selection fills the row with the accent at WinUI's 0.6/0.8/0.9 opacities.",
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                .child(
                    div().w(px(260.0)).child(
                        list_box("lb-main", FONTS)
                            .height(320.0)
                            .item_height(40.0)
                            .selected(app.listbox_sel)
                            .on_select(move |i, _, cx| {
                                v.update(cx, |a, cx| {
                                    a.listbox_sel = Some(i);
                                    cx.notify();
                                });
                            }),
                    ),
                )
                .child(fluent_text(status).size(13.0)),
            None,
        ))
        .into_any_element()
}

pub fn render_pull_refresh(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_refresh = cx.entity().clone();
    let v_done = cx.entity().clone();
    let phase = if app.refresh_busy {
        "Refreshing…"
    } else {
        "Idle"
    };
    let row = |i: usize| fluent_text(format!("Row {i}")).size(14.0);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "PullToRefresh",
            "A RefreshContainer wrapping scrollable content. Pull from the top edge to refresh.",
        ))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(fluent_text("List inside a top-edge pull container.").size(14.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.0))
                        .child(
                            refresh_container("ptr")
                                .height(360.0)
                                .refreshing(app.refresh_busy)
                                .scroll_list("ptr-rows")
                                .content(
                                    list_view("ptr-rows", 40, row)
                                        .height(360.0)
                                        .item_height(40.0)
                                        .selection_mode(ListSelectionMode::None),
                                )
                                .on_refresh(move |_, cx| {
                                    v_refresh.update(cx, |a, cx| {
                                        a.refresh_busy = true;
                                        a.refresh_count += 1;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            fluent_text(format!("Refresh count: {}. {phase}", app.refresh_count))
                                .size(13.0),
                        )
                        .child(
                            Button::new("ptr-done", "End refresh")
                                .enabled(app.refresh_busy)
                                .on_click(move |_, cx| {
                                    v_done.update(cx, |a, cx| {
                                        a.refresh_busy = false;
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        )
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
