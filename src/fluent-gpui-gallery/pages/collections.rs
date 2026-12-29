use std::sync::LazyLock;

use fluent_gpui_components::{
    ActiveFluentTheme, Button, DetailsColumn, ListItemState, ListSelectionMode, PipsNavVisibility,
    SortDir, TreeNode, TreeSelectionMode, card, details_header, flip_view, fluent_text, grid_view,
    list_box, list_box_items, list_view, list_view_custom, metrics, pips_pager, refresh_container,
    reorder_column_slots, tree_view,
};
use gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::pages::home_settings::{example_plain, example_section, page_header};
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

    let owner = cx.entity().clone();
    let flow = fluent_gpui_components::items_view("items-view-scroll", 10000, move |i| {
        div()
            .id(ElementId::Name(format!("item-{i}").into()))
            .size_full()
            .p(px(12.))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .bg(card_bg)
            .border_1()
            .border_color(card_stroke)
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(press_bg))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(
                fluent_text(format!("Item {i}"))
                    .size(14.)
                    .weight(FontWeight::SEMIBOLD),
            )
            .child(fluent_text("Tap to invoke").size(11.).color(text_secondary))
    })
    .height(360.)
    .item_size(140., 96.)
    .gap(8.)
    .selection_mode(ListSelectionMode::Extended)
    .on_item_invoked(move |i, _, cx| {
        owner.update(cx, |a, cx| {
            a.items_invoked = Some(i);
            cx.notify();
        })
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ItemsView",
            "Browse 10,000 virtualized cards. Use Ctrl or Shift to select multiple items.",
        ))
        .child(example_section(
            "ItemsRepeater with responsive columns and keyboard navigation.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(flow)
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
    let multi_status = format!(
        "{} selected · {:?}",
        app.listview_multi_indices.len(),
        app.listview_multi_indices
    );

    const WINDOWS: [(&str, &str, bool); 8] = [
        ("Design Spec - Fluent GPUI", "code.exe · PID 4812", false),
        ("Floating Inspector", "inspect.exe · PID 9104", true),
        (
            "Terminal - PowerShell",
            "WindowsTerminal.exe · PID 3320",
            false,
        ),
        (
            "Debug Overlay (Monitor 2)",
            "renderdoc.exe · PID 7741",
            true,
        ),
        ("WinUI 3 Gallery", "WinUIGallery.exe · PID 5120", false),
        ("Profiler Trace", "traceview.exe · PID 6088", false),
        ("Detached Palette", "figma.exe · PID 8490", true),
        ("Build Log", "cargo.exe · PID 2219", false),
    ];
    let colors = cx.fluent_theme().colors.clone();
    let custom_status = match app.listview_custom_sel {
        Some(i) => WINDOWS
            .get(i)
            .map(|(t, p, _)| format!("Selected card: {t} ({p})"))
            .unwrap_or_default(),
        None => "Select a window card.".to_string(),
    };

    let v_sel = cx.entity().clone();
    let v_multi = cx.entity().clone();
    let v_custom = cx.entity().clone();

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
            "Custom card rows with flex_1() sidebar viewport (subtle fill + animated Fluent selection pill).",
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(340.0))
                        .h(px(320.0))
                        .p(px(10.0))
                        .rounded(px(metrics::CARD_CORNER_RADIUS))
                        .bg(colors.layer_default)
                        .border_1()
                        .border_color(colors.card_stroke_default)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            fluent_text("OPEN WINDOWS")
                                .size(11.0)
                                .weight(FontWeight::SEMIBOLD)
                                .color(colors.text_secondary),
                        )
                        .child({
                            let c = colors.clone();
                            list_view_custom("lv-custom-cards", WINDOWS.len(), move |i, state: ListItemState| {
                                let (title, proc_info, offscreen) = WINDOWS[i];
                                let bg = if state.pressed {
                                    if state.selected {
                                        c.subtle_fill_secondary
                                    } else {
                                        c.subtle_fill_tertiary
                                    }
                                } else if state.selected && state.hovered {
                                    c.subtle_fill_tertiary
                                } else if state.selected || state.hovered {
                                    c.subtle_fill_secondary
                                } else {
                                    c.card_bg_default
                                };
                                let pill_h = state.pill_height(22.0);
                                let pill_opacity = state.pill_opacity;
                                let mut meta = div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        fluent_text(proc_info)
                                            .size(11.0)
                                            .color(c.text_secondary),
                                    );
                                if offscreen {
                                    meta = meta.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(99.0))
                                            .bg(c.info_warning.bg)
                                            .child(
                                                fluent_text("Off-screen")
                                                    .size(10.0)
                                                    .weight(FontWeight::SEMIBOLD)
                                                    .color(c.info_warning.icon_bg),
                                            ),
                                    );
                                }
                                let mut card_el = div()
                                    .relative()
                                    .w_full()
                                    .h_full()
                                    .pl(px(14.0))
                                    .pr(px(10.0))
                                    .py(px(8.0))
                                    .rounded(px(6.0))
                                    .bg(bg)
                                    .border_1()
                                    .border_color(c.card_stroke_default)
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .gap(px(3.0))
                                    .child(
                                        fluent_text(title)
                                            .size(13.0)
                                            .weight(FontWeight::SEMIBOLD),
                                    )
                                    .child(meta);
                                if pill_h > 0.5 && pill_opacity > 0.002 {
                                    card_el = card_el.child(
                                        div()
                                            .absolute()
                                            .left(px(0.0))
                                            .top(px(0.0))
                                            .bottom(px(0.0))
                                            .w(px(3.0))
                                            .flex()
                                            .items_center()
                                            .child(
                                                div()
                                                    .w(px(3.0))
                                                    .h(px(pill_h))
                                                    .rounded(px(1.5))
                                                    .bg(c.accent_default.opacity(pill_opacity)),
                                            ),
                                    );
                                }
                                let mut row_wrap = div()
                                    .relative()
                                    .w_full()
                                    .h_full()
                                    .px(px(3.0))
                                    .py(px(3.0))
                                    .child(card_el);
                                if state.focused {
                                    row_wrap = row_wrap.child(
                                        div()
                                            .absolute()
                                            .inset_0()
                                            .rounded(px(8.0))
                                            .border_2()
                                            .border_color(c.focus_stroke_outer)
                                            .child(
                                                div()
                                                    .size_full()
                                                    .rounded(px(6.0))
                                                    .border_1()
                                                    .border_color(c.focus_stroke_inner),
                                            ),
                                    );
                                }
                                row_wrap
                            })
                            .flex_1()
                            .item_height(64.0)
                            .gap(2.0)
                            .selected(app.listview_custom_sel)
                            .on_select(move |sel, _, cx| {
                                v_custom.update(cx, |a, cx| {
                                    a.listview_custom_sel = sel;
                                    cx.notify();
                                });
                            })
                        }),
                )
                .child(fluent_text(custom_status).size(13.0))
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
                        .selected_indices(app.listview_multi_indices.iter().copied())
                        .on_selection_changed(move |change, _, cx| {
                            v_multi.update(cx, |a, cx| {
                                a.listview_multi_indices = change.selected;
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
    const PROCESSES: [(&str, &str, bool); 6] = [
        ("Main Editor", "code.exe · 1920x1080", false),
        ("Floating Toolbox", "photoshop.exe · (-1840, 120)", true),
        ("Local Docs", "msedge.exe · 1440x900", false),
        ("Detached Log", "windbg.exe · (-920, 480)", true),
        ("Audio Mixer", "sndvol.exe · 640x480", false),
        (
            "Gallery Preview",
            "fluent-gpui-gallery.exe · 1280x820",
            false,
        ),
    ];
    let colors = cx.fluent_theme().colors.clone();
    let status = app
        .listbox_sel
        .and_then(|i| FONTS.get(i))
        .map(|font| format!("Font: {font}"))
        .unwrap_or_else(|| "Pick a font.".to_string());
    let custom_status = app
        .listbox_custom_sel
        .and_then(|i| PROCESSES.get(i))
        .map(|(title, proc_info, _)| format!("Selected: {title} ({proc_info})"))
        .unwrap_or_else(|| "Pick a window item.".to_string());
    let v = cx.entity().clone();
    let v_custom = cx.entity().clone();

    let custom_rows = PROCESSES.iter().map(|(title, info, offscreen)| {
        let mut sub = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(fluent_text(*info).size(11.0).color(colors.text_secondary));
        if *offscreen {
            sub = sub.child(
                div()
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded(px(99.0))
                    .bg(colors.info_warning.bg)
                    .child(
                        fluent_text("Off-screen")
                            .size(10.0)
                            .weight(FontWeight::SEMIBOLD)
                            .color(colors.info_warning.icon_bg),
                    ),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(fluent_text(*title).size(13.0).weight(FontWeight::SEMIBOLD))
            .child(sub)
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ListBox",
            "The bordered list surface with accent-filled selection, supporting plain text or rich custom rows.",
        ))
        .child(example_plain(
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
        .child(example_plain(
            "Custom multi-line rows (`list_box_items`) with auto row height and `flex_1()` viewport.",
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(320.0))
                        .h(px(280.0))
                        .flex()
                        .flex_col()
                        .child(
                            list_box_items("lb-custom-rows", custom_rows)
                                .flex_1()
                                .selected(app.listbox_custom_sel)
                                .on_select(move |i, _, cx| {
                                    v_custom.update(cx, |a, cx| {
                                        a.listbox_custom_sel = Some(i);
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(fluent_text(custom_status).size(13.0)),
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
                                .refresh_visualizer(fluent_gpui_components::refresh_visualizer(
                                    "ptr-indicator",
                                ))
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

const DET_HEADERS: [&str; 4] = ["Name", "Date modified", "Type", "Size"];

struct DetRow {
    cells: [&'static str; 4],
    size: i64,
}

const DET_DATA: [DetRow; 12] = [
    DetRow {
        cells: ["Assets", "2026/10/02 14:21", "File folder", ""],
        size: -1,
    },
    DetRow {
        cells: ["Builds", "2026/11/12 09:03", "File folder", ""],
        size: -1,
    },
    DetRow {
        cells: [
            "design-notes.md",
            "2026/11/14 22:47",
            "Markdown Source",
            "18 KB",
        ],
        size: 18,
    },
    DetRow {
        cells: ["gallery.png", "2026/09/30 11:15", "PNG File", "412 KB"],
        size: 412,
    },
    DetRow {
        cells: ["installer.exe", "2026/11/15 08:30", "Application", "818 KB"],
        size: 818,
    },
    DetRow {
        cells: ["LICENSE", "2026/08/14 10:00", "File", "1 KB"],
        size: 1,
    },
    DetRow {
        cells: ["notes.txt", "2026/07/21 16:42", "Text Document", "3 KB"],
        size: 3,
    },
    DetRow {
        cells: [
            "palette.json",
            "2026/10/18 13:05",
            "JSON Source File",
            "6 KB",
        ],
        size: 6,
    },
    DetRow {
        cells: [
            "release.zip",
            "2026/11/14 23:59",
            "Compressed Folder",
            "1,154 KB",
        ],
        size: 1154,
    },
    DetRow {
        cells: [
            "roadmap.docx",
            "2026/06/02 09:12",
            "Microsoft Word Doc",
            "54 KB",
        ],
        size: 54,
    },
    DetRow {
        cells: ["screenshot-2.png", "2026/11/01 20:40", "PNG File", "980 KB"],
        size: 980,
    },
    DetRow {
        cells: ["theme.xaml", "2026/05/11 18:27", "XAML File", "22 KB"],
        size: 22,
    },
];

fn det_fit(col: usize) -> f32 {
    let longest = DET_DATA
        .iter()
        .map(|row| row.cells[col].len())
        .chain(std::iter::once(DET_HEADERS[col].len()))
        .max()
        .unwrap_or(0);
    longest as f32 * 7.0 + 36.0 + 12.0
}

pub fn render_details(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let sort_col = app.details_sort_col.min(DET_HEADERS.len() - 1);
    let mut order: Vec<usize> = (0..DET_DATA.len()).collect();
    order.sort_by(|&a, &b| {
        let cmp = if sort_col == 3 {
            DET_DATA[a].size.cmp(&DET_DATA[b].size)
        } else {
            DET_DATA[a].cells[sort_col].cmp(DET_DATA[b].cells[sort_col])
        };
        if app.details_sort_dir == SortDir::Descending {
            cmp.reverse()
        } else {
            cmp
        }
    });
    let columns: Vec<DetailsColumn> = app
        .details_order
        .iter()
        .map(|&key| {
            DetailsColumn::new(DET_HEADERS[key], app.details_widths[key])
                .key(key)
                .min_width(50.0)
                .max_width(800.0)
        })
        .collect();
    let rows: Vec<Vec<SharedString>> = order
        .iter()
        .map(|&index| {
            DET_DATA[index]
                .cells
                .iter()
                .copied()
                .map(SharedString::from)
                .collect()
        })
        .collect();
    let v_sort = cx.entity().clone();
    let v_resize = cx.entity().clone();
    let v_fit = cx.entity().clone();
    let v_reorder = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Details header",
            "File Explorer's column header over a list, as Files builds it.",
        ))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    fluent_text(
                        "Click a header to sort, drag a divider to resize, double-click it to fit, drag a header to reorder.",
                    )
                    .size(14.0),
                )
                .child(details_header("dh-main", columns, rows)
                .height(420.0)
                .sort(sort_col, app.details_sort_dir)
                .on_sort(move |key, _, cx| {
                    v_sort.update(cx, |a, cx| {
                        a.details_sort_dir = if a.details_sort_col == key {
                            match a.details_sort_dir {
                                SortDir::Descending => SortDir::Ascending,
                                SortDir::Ascending | SortDir::None => SortDir::Descending,
                            }
                        } else {
                            SortDir::Ascending
                        };
                        a.details_sort_col = key;
                        cx.notify();
                    });
                })
                .on_resize(move |key, width, _, cx| {
                    v_resize.update(cx, |a, cx| {
                        if let Some(slot) = a.details_widths.get_mut(key) {
                            *slot = width;
                            cx.notify();
                        }
                    });
                })
                .on_fit(move |key, _, cx| {
                    v_fit.update(cx, |a, cx| {
                        if let Some(slot) = a.details_widths.get_mut(key) {
                            *slot = det_fit(key);
                            cx.notify();
                        }
                    });
                })
                .on_reorder(move |key, slot, _, cx| {
                    v_reorder.update(cx, |a, cx| {
                        reorder_column_slots(&mut a.details_order, key, slot);
                        cx.notify();
                    });
                }),
        ))
        .into_any_element()
}

pub fn render_details_pane(
    app: &GalleryApp,
    _window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    use fluent_gpui_components::{
        DetailsPaneMode, TypeStyle, anchor_bounds_tracker, anim_key, checkbox, copy_button,
        details_pane, font_icon,
    };
    let view = cx.entity();
    let close = view.clone();
    let mode = view.clone();
    let colors = &cx.fluent_theme().colors;
    let accent = colors.accent_text_primary;
    let icon = |row: &DetRow| match row.cells[2] {
        "File folder" => "folder",
        "Compressed Folder" => "folder_zip",
        "PNG File" => "image",
        "Application" => "apps",
        "JSON Source File" | "XAML File" => "code",
        _ => "document_text",
    };
    let files = list_view("details-files", DET_DATA.len(), move |i| {
        let file = &DET_DATA[i];
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(font_icon(icon(file)).size(20.).color(accent))
            .child(fluent_text(file.cells[0]))
    })
    .flex_1()
    .item_height(44.)
    .names(DET_DATA.iter().map(|row| row.cells[0]))
    .selected(app.details_open.then_some(app.details_file))
    .on_select(move |index, _, cx| {
        view.update(cx, |app, cx| {
            if let Some(i) = index {
                app.details_file = i;
            }
            app.details_open = index.is_some();
            cx.notify();
        });
    });

    let file = &DET_DATA[app.details_file];
    let [name, modified, kind, size] = file.cells;
    let property = |label: &'static str, value: &'static str| {
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .justify_between()
            .gap(px(8.))
            .child(fluent_text(label).secondary())
            .child(fluent_text(value))
    };
    let details = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .w_full()
                .h(px(112.))
                .rounded(px(6.))
                .bg(colors.subtle_fill_secondary)
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon(icon(file)).size(56.).color(accent)),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    fluent_text(name)
                        .style(TypeStyle::BodyLarge)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(
                    copy_button("details-copy-name", name)
                        .subtle()
                        .accessible_name("Copy file name"),
                ),
        )
        .child(property("Type", kind))
        .children((!size.is_empty()).then(|| property("Size", size)))
        .child(property("Modified", modified));

    let inspector = details_pane("file-inspector")
        .open(app.details_open)
        .display_mode(if app.details_overlay {
            DetailsPaneMode::Overlay
        } else {
            DetailsPaneMode::Auto
        })
        .height(400.)
        .content(files)
        .details(details)
        .on_close(move |_, cx| {
            close.update(cx, |app, cx| {
                app.details_open = false;
                cx.notify();
            });
        });
    div().w_full().flex().flex_col().gap(px(16.))
        .child(page_header("DetailsPane", "Select a file to inspect it. In a narrow window, the details slide over the list."))
        .child(div().w_full().flex().items_center().justify_between().flex_wrap().gap(px(8.))
            .child(fluent_text("Project files").style(TypeStyle::BodyStrong))
            .child(checkbox("details-overlay", "Always overlay")
                .checked(app.details_overlay)
                .on_change(move |overlay, _, cx| {
                    mode.update(cx, |app, cx| {
                        app.details_overlay = overlay;
                        cx.notify();
                    });
                })))
        .child(card().w_full().padding(0.).gap(0.).overflow_hidden()
            .child(inspector)
            .child(anchor_bounds_tracker(anim_key(&"details-demo".into()))))
        .child(fluent_text("Press Esc or use the close button to dismiss the pane. In overlay mode you can also click outside it.").secondary().size(13.))
        .into_any_element()
}

pub fn render_tree_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_tog = cx.entity().clone();
    let v_sel = cx.entity().clone();
    let v_inv = cx.entity().clone();
    let v_multi_tog = cx.entity().clone();

    let sel = app
        .tree_sel
        .as_ref()
        .and_then(|path| fluent_gpui_components::TreeNode::at_path(&app.tree_nodes, path))
        .map(|node| format!("Selected item   ·   {}", node.text))
        .unwrap_or_else(|| "Nothing selected.".into());
    let inv = match app.tree_invoke {
        Some(i) => format!("Last invoked: {i}"),
        None => "Click a row to invoke.".to_string(),
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TreeView",
            "Hierarchical data flattened into a virtualized list. Chevron toggles expand; row selects and invokes.",
        ))
        .child(example_plain(
            "HeaderedTreeView",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    fluent_gpui_components::headered_tree_view(
                        fluent_text("Folders").style(fluent_gpui_components::TypeStyle::BodyStrong),
                        tree_view("tv-main", app.tree_nodes.clone())
                        .height(280.0)
                        .accessible_name("Folders").selected_path(app.tree_sel.clone())
                        .on_toggle(move |path, _, cx| {
                            v_tog.update(cx, |a, cx| {
                                TreeNode::toggle_at_path(&mut a.tree_nodes, &path);
                                cx.notify();
                            });
                        })
                        .on_select(move |path,_,cx|{
                            v_sel.update(cx, |a, cx| {
                                a.tree_sel=Some(path);
                                cx.notify();
                            });
                        })
                        .on_invoke(move |flat, _, cx| {
                            v_inv.update(cx, |a, cx| {
                                a.tree_invoke = Some(flat);
                                cx.notify();
                            });
                        }),
                )
                    .viewport_height(306.).footer(fluent_text(sel).size(13.0)))
                .child(fluent_text(inv).size(13.0)),
            None,
        ))
        .child(example_plain(
            "Multiple selection with cascading tri-state checkboxes.",
            tree_view("tv-multi",app.tree_multi_nodes.clone()).accessible_name("Work files")
                .height(260.0)
                .selection_mode(TreeSelectionMode::Multiple)
                .on_toggle(move |path, _, cx| {
                    v_multi_tog.update(cx, |a, cx| {
                        TreeNode::toggle_at_path(&mut a.tree_multi_nodes, &path);
                        cx.notify();
                    });
                }),
            None,
        ))
        .into_any_element()
}

pub fn render_table(
    app: &GalleryApp,
    window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    use fluent_gpui_components::{
        ActiveFluentTheme, DetailsAlign, ItemsSourceView, TableViewColumn,
        TableViewGridLinesVisibility, TableViewSortCycle, anchor_bounds_tracker, anim_key, button,
        table_view,
    };
    use std::rc::Rc;
    struct Document {
        name: &'static str,
        team: &'static str,
        kind: &'static str,
        kb: u32,
    }
    let files = window
        .use_keyed_state("table-files", cx, |_, _| {
            let docs = [
                ("Walkthrough", "Design", "Video", 6800),
                ("Type scale", "Design", "Document", 85),
                ("Layouts", "Design", "Presentation", 1200),
                ("Feedback", "Research", "Workbook", 510),
                ("Survey", "Research", "Document", 34),
                ("Contact sheet", "Research", "Image", 2480),
                ("Schedule", "Planning", "Workbook", 64),
                ("Milestones", "Planning", "Document", 86),
            ]
            .map(|(name, team, kind, kb)| Document {
                name,
                team,
                kind,
                kb,
            });
            Rc::new(ItemsSourceView::new(docs, |d| d.name).unwrap())
        })
        .read(cx)
        .clone();
    let h = app.table.clone();
    let selected = h
        .selected_item(&files)
        .map_or("No selection", |item| item.name);
    let position = h
        .selected_view_index()
        .map(|i| format!("    ·    Visible row {}", i + 1))
        .unwrap_or_default();
    let clear = h.clone();
    let ink = cx.fluent_theme().colors.accent_text_primary;
    let muted = cx.fluent_theme().colors.subtle_fill_secondary;
    let table = table_view("project-files", files)
        .height(366.)
        .accessible_name("Project files")
        .handle(h.clone())
        .can_user_reorder_columns(true)
        .grid_lines_visibility(TableViewGridLinesVisibility::Horizontal)
        .alternating_row_background(muted)
        .column(
            TableViewColumn::new("file", "File", |item: &Document| item.name.into())
                .width(214.)
                .min_width(120.)
                .cell_template(move |item| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            fluent_gpui_components::font_icon("Document")
                                .color(ink)
                                .size(16.),
                        )
                        .child(fluent_text(item.name))
                }),
        )
        .column(
            TableViewColumn::new("team", "Team", |item: &Document| item.team.into()).width(126.),
        )
        .column(
            TableViewColumn::new("kind", "Type", |item: &Document| item.kind.into()).width(140.),
        )
        .column(
            TableViewColumn::new("size", "Size", |item: &Document| {
                format!("{} KB", item.kb).into()
            })
            .min_width(110.)
            .align(DetailsAlign::Right)
            .sort_cycle(TableViewSortCycle::AscendingDescendingNone)
            .compare(|a, b| a.kb.cmp(&b.kb)),
        )
        .on_sorted(|_, w, _| w.refresh())
        .on_selection_changed(|_, w, _| w.refresh());
    let sort = h
        .sort()
        .map(|s| format!("{} · {:?}", s.column, s.direction))
        .unwrap_or("Original order".into());
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(page_header(
            "TableView",
            "Preview. Sort by Size, drag a divider to resize, or move a header to reorder columns.",
        ))
        .child(example_section(
            "Project files",
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(18.))
                .child(
                    button("reset-file-sort", "Clear sort")
                        .enabled(h.sort().is_some())
                        .on_click(move |w, _| {
                            clear.clear_sort(w);
                        }),
                )
                .child(fluent_text(sort).secondary()),
            Some(format!("{selected}{position}")),
        ))
        .child(
            div()
                .relative()
                .w_full()
                .h(px(366.))
                .child(table)
                .child(anchor_bounds_tracker(anim_key(&"project-table".into()))),
        )
        .into_any_element()
}
