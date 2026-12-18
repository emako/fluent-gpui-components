use fluent_gpui_components::{
    ActiveFluentTheme, Backdrop, BadgeMode, ButtonStyle, DropOperation, FluentTheme,
    InfoBarSeverity, NAV_SETTINGS_ID, NavItem, NavPaneMode, ProgressState, SelectorBarItem,
    TabItem, TitleBarHeight, TypeStyle, auto_suggest_box, breadcrumb_bar, button, card, checkbox,
    combo_box, drag_drop, fluent_text, font_icon, icon_button, info_badge, info_bar,
    navigation_view, number_box, password_box, progress_bar, progress_ring, rgba_u32, selector_bar,
    slider, system_caption_height, tab_view, text_box, title_bar, with_tooltip,
};
use gpui::{
    AnyElement, Context, Focusable, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::pages::home_settings::{example_plain, example_section, page_header};
use crate::state::GalleryApp;

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/menus/breadcrumb.c`.
pub fn render_breadcrumb(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    const CRUMBS: [&str; 4] = ["Home", "Documents", "Projects", "FluXent"];
    let folders: Vec<String> = (1..=150).map(|i| format!("Folder {i}")).collect();
    let v_basic = cx.entity().clone();
    let v_ovf = cx.entity().clone();
    let status = match app.breadcrumb_click {
        Some(idx) => format!("Last clicked segment: {}", idx + 1),
        None => "Click a crumb to navigate.".to_string(),
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "BreadcrumbBar",
            "Shows the path to the current location. Every crumb posts ItemClicked.",
        ))
        .child(example_section(
            "A four-segment breadcrumb.",
            breadcrumb_bar("bc-basic", CRUMBS).on_select(move |idx, _, cx| {
                v_basic.update(cx, |a, cx| {
                    a.breadcrumb_click = Some(idx);
                    cx.notify();
                });
            }),
            None,
        ))
        .child(example_section(
            "A path with 150 segments. Open the ellipsis to scroll through the hidden folders.",
            breadcrumb_bar("bc-overflow", folders).on_select(move |idx, _, cx| {
                v_ovf.update(cx, |a, cx| {
                    a.breadcrumb_click = Some(idx);
                    cx.notify();
                });
            }),
            None,
        ))
        .child(fluent_text(status).size(13.0))
        .into_any_element()
}

const NAV_DEMO_HOME: usize = 1;
const NAV_DEMO_MODES: [&str; 5] = ["LeftCompact", "LeftMinimal", "Top", "Left", "Auto"];
const NAV_DEMO_PANE_MODES: [NavPaneMode; 5] = [
    NavPaneMode::Compact,
    NavPaneMode::Minimal,
    NavPaneMode::Top,
    NavPaneMode::Left,
    NavPaneMode::Auto,
];

fn nav_demo_title(selected: usize) -> &'static str {
    if selected == NAV_SETTINGS_ID {
        return "Settings";
    }
    match selected {
        0 => "Tools",
        1 => "Home",
        2 => "Documents",
        3 => "Favorites",
        4 => "Info",
        5 => "Help",
        _ => "None",
    }
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/shell/navigationview.c`
/// and `vendor/fluxent/examples/gallery_shared/gallery_nav_demo.c`.
pub fn render_nav_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let mode = NAV_DEMO_PANE_MODES[app.nav_demo_mode % NAV_DEMO_PANE_MODES.len()];
    let is_top = mode == NavPaneMode::Top;

    let items = vec![
        NavItem::header(0, "Tools"),
        NavItem::item(1, Some("Home"), "Home"),
        NavItem::item(2, Some("Folder"), "Documents"),
        NavItem::item(3, Some("Favorite"), "Favorites"),
        NavItem::footer_header(4, "Info"),
        NavItem::footer(5, Some("Help"), "Help"),
    ];

    let v_mode_toggle = cx.entity().clone();
    let v_mode_sel = cx.entity().clone();
    let v_hide_set = cx.entity().clone();
    let v_pick_set = cx.entity().clone();
    let v_hide_hdr = cx.entity().clone();
    let v_sel = cx.entity().clone();
    let v_back = cx.entity().clone();
    let v_pick_sug = cx.entity().clone();

    let options_row = div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .child(
            combo_box("nv-demo-mode", NAV_DEMO_MODES)
                .placeholder("Pane display mode")
                .width(180.0)
                .selected(Some(app.nav_demo_mode))
                .open(app.nav_demo_mode_open)
                .on_toggle(move |open, _, cx| {
                    v_mode_toggle.update(cx, |a, cx| {
                        a.nav_demo_mode_open = open;
                        cx.notify();
                    });
                })
                .on_select(move |idx, _, cx| {
                    v_mode_sel.update(cx, |a, cx| {
                        a.nav_demo_mode = idx;
                        a.nav_demo_mode_open = false;
                        cx.notify();
                    });
                }),
        )
        .child(
            checkbox("nv-demo-hide-settings", "Hide Settings")
                .checked(app.nav_demo_hide_settings)
                .on_change(move |c, _, cx| {
                    v_hide_set.update(cx, |a, cx| {
                        a.nav_demo_hide_settings = c;
                        cx.notify();
                    });
                }),
        )
        .child(
            button("nv-demo-pick-settings", "Select Settings").on_click(move |_, cx| {
                v_pick_set.update(cx, |a, cx| {
                    a.nav_demo_sel = NAV_SETTINGS_ID;
                    cx.notify();
                });
            }),
        )
        .child(
            checkbox("nv-demo-hide-header", "Hide page header outside Minimal")
                .checked(app.nav_demo_hide_header)
                .on_change(move |c, _, cx| {
                    v_hide_hdr.update(cx, |a, cx| {
                        a.nav_demo_hide_header = c;
                        cx.notify();
                    });
                }),
        );

    let search_focus = app.nav_demo_search.read(cx).focus_handle(cx);
    let search = auto_suggest_box("nv-demo-search", app.nav_demo_search.clone())
        .placeholder("Find a page")
        .suggestions(["Documents", "Favorites"])
        .on_pick(move |picked, _, cx| {
            v_pick_sug.update(cx, |a, cx| {
                a.nav_demo_search.update(cx, |s, cx| s.clear(cx));
                if picked.as_ref() == "Documents" {
                    a.nav_demo_sel = 2;
                } else if picked.as_ref() == "Favorites" {
                    a.nav_demo_sel = 3;
                }
                cx.notify();
            });
        });

    let page_hdr = div()
        .pl(px(16.0))
        .pt(px(8.0))
        .pr(px(16.0))
        .text_size(px(28.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child("Page header");

    let overlay = div()
        .px(px(8.0))
        .py(px(6.0))
        .text_size(px(12.0))
        .child("Navigation preview");

    let body = div()
        .px(px(16.0))
        .py(px(12.0))
        .text_size(px(14.0))
        .child(format!("Selected: {}", nav_demo_title(app.nav_demo_sel)));

    let mut nav = navigation_view("nv-demo", items, app.nav_demo_sel)
        .mode(mode)
        .pane_title("Navigation")
        .show_settings(!app.nav_demo_hide_settings)
        .show_back(true)
        .back_enabled(app.nav_demo_sel != NAV_DEMO_HOME)
        .always_show_header(!app.nav_demo_hide_header)
        .search(search)
        .on_search_open(move |window, cx| window.focus(&search_focus, cx))
        .page_header(page_hdr)
        .content_overlay(overlay)
        .content(body)
        .on_select(move |id, _, cx| {
            v_sel.update(cx, |a, cx| {
                a.nav_demo_sel = id;
                cx.notify();
            });
        })
        .on_back(move |_, cx| {
            v_back.update(cx, |a, cx| {
                a.nav_demo_sel = NAV_DEMO_HOME;
                cx.notify();
            });
        });

    if is_top {
        nav = nav.pane_header(
            div()
                .h(px(48.0))
                .flex()
                .items_center()
                .text_size(px(14.0))
                .whitespace_nowrap()
                .child("Menu"),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(page_header(
            "NavigationView",
            "Try the pane modes, Back, and the built-in Settings item.",
        ))
        .child(options_row)
        .child(div().w_full().h(px(440.0)).child(nav))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/menus/selector.c`.
pub fn render_selector_bar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let items = vec![
        SelectorBarItem::new("All").icon("List"),
        SelectorBarItem::new("Music").icon("music_note_2"),
        SelectorBarItem::new("Video").icon("Video"),
        SelectorBarItem::new("Photos").icon("image"),
    ];
    let status = items
        .get(app.selector_idx)
        .map(|it| format!("Filter: {}", it.label))
        .unwrap_or_else(|| "No filter selected.".into());
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "SelectorBar",
            "A horizontal strip of pill toggles — one selected item at a time.",
        ))
        .child(example_section(
            "Icon+text selector items.",
            selector_bar("sb-main", items, app.selector_idx).on_select(move |idx, _, cx| {
                v.update(cx, |a, cx| {
                    a.selector_idx = idx;
                    cx.notify();
                });
            }),
            Some(status),
        ))
        .into_any_element()
}

fn tab_selection_after_close(ntab: usize, cur_sel: usize, closed: usize) -> usize {
    if ntab <= 1 {
        return 0;
    }
    if cur_sel > closed {
        cur_sel - 1
    } else if cur_sel != closed {
        cur_sel
    } else if closed < ntab - 1 {
        closed
    } else {
        ntab - 2
    }
}

fn tab_selection_after_move(sel: usize, from: usize, to: usize) -> usize {
    if sel == from {
        to
    } else if from < sel && sel <= to {
        sel - 1
    } else if to <= sel && sel < from {
        sel + 1
    } else {
        sel
    }
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/menus/tabs.c`.
pub fn render_tabview(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_sel = cx.entity().clone();
    let v_cls = cx.entity().clone();
    let v_add = cx.entity().clone();
    let v_mv = cx.entity().clone();

    let tabs: Vec<TabItem> = app
        .tab_ids
        .iter()
        .map(|id| TabItem::new(format!("Document {id}")).icon("OpenFile"))
        .collect();
    let sel = if app.tab_sel < app.tab_ids.len() {
        app.tab_sel
    } else {
        0
    };

    let mut tv = tab_view("tv-tabs", tabs, sel)
        .height(280.0)
        .on_select(move |i, _, cx| {
            v_sel.update(cx, |a, cx| {
                a.tab_sel = i;
                cx.notify();
            });
        })
        .on_close(move |i, _, cx| {
            v_cls.update(cx, |a, cx| {
                if i < a.tab_ids.len() {
                    let next_sel = tab_selection_after_close(a.tab_ids.len(), a.tab_sel, i);
                    a.tab_ids.remove(i);
                    a.tab_sel = next_sel;
                    cx.notify();
                }
            });
        })
        .on_add(move |_, cx| {
            v_add.update(cx, |a, cx| {
                if a.tab_ids.len() < 8 {
                    let n = a.next_tab_id;
                    a.next_tab_id += 1;
                    a.tab_sel = a.tab_ids.len();
                    a.tab_ids.push(n);
                    cx.notify();
                }
            });
        })
        .on_move(move |from, to, _, cx| {
            v_mv.update(cx, |a, cx| {
                if from < a.tab_ids.len() && to < a.tab_ids.len() && from != to {
                    let id = a.tab_ids.remove(from);
                    a.tab_ids.insert(to, id);
                    a.tab_sel = tab_selection_after_move(a.tab_sel, from, to);
                    cx.notify();
                }
            });
        });

    if let Some(&doc_id) = app.tab_ids.get(sel) {
        tv = tv.content(
            div()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Document {doc_id}")),
                )
                .child(
                    fluent_text(
                        "This page is a function of the model's selection — the same view subtree follows it.",
                    )
                    .size(13.0),
                ),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TabView",
            "Tabs live in the model: selection, close, and add update the retained control.",
        ))
        .child(example_plain(
            "A TabView with closable tabs and an add button.",
            div().w_full().child(tv),
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/status/badge.c`.
pub fn render_badge(app: &GalleryApp, _w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let v_add = cx.entity().clone();
    let v_sub = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "InfoBadge",
            "InfoBadges are non-intrusive notification indicators: dot, number, or icon.",
        ))
        .child(example_section(
            "Dot, numeric, and icon badges sharing one counter.",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(24.0))
                .child(info_badge().mode(BadgeMode::Dot))
                .child(info_badge().value(app.badge_value))
                .child(info_badge().icon("Mail"))
                .child(icon_button("bdg-add", "Add").on_click(move |_, cx| {
                    v_add.update(cx, |a, cx| {
                        a.badge_value += 1;
                        cx.notify();
                    });
                }))
                .child(icon_button("bdg-sub", "Minus").on_click(move |_, cx| {
                    v_sub.update(cx, |a, cx| {
                        a.badge_value = (a.badge_value - 1).max(0);
                        cx.notify();
                    });
                })),
            Some(format!("Badge value: {}", app.badge_value)),
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/status/infobar.c`.
pub fn render_infobar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let specs = [
        ("Informational", InfoBarSeverity::Informational),
        ("Success", InfoBarSeverity::Success),
        ("Warning", InfoBarSeverity::Warning),
        ("Error", InfoBarSeverity::Error),
    ];
    let mut bars = div().w_full().flex().flex_col().gap(px(8.0));
    for (i, (title, sev)) in specs.into_iter().enumerate() {
        if app.infobar_open[i] {
            let v = cx.entity().clone();
            bars = bars.child(
                info_bar(format!("bar-{i}"), title)
                    .message("Essential app message; closable like the real control.")
                    .severity(sev)
                    .on_close(move |_, cx| {
                        v.update(cx, |a, cx| {
                            a.infobar_open[i] = false;
                            cx.notify();
                        });
                    }),
            );
        }
    }
    let v_rst = cx.entity().clone();
    let any_open = app.infobar_open.iter().any(|&o| o);
    let mut stack = div().w_full().flex().flex_col().gap(px(8.0));
    if any_open {
        stack = stack.child(bars);
    }
    stack = stack.child(div().flex().items_start().child(
        button("ib-restore", "Restore all info bars").on_click(move |_, cx| {
            v_rst.update(cx, |a, cx| {
                a.infobar_open = [true; 4];
                cx.notify();
            });
        }),
    ));
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "InfoBar",
            "Use an InfoBar for essential status messages. Closing one just flips a model flag.",
        ))
        .child(example_plain(
            "One bar per severity; close them, then restore.",
            stack,
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/status/progress.c`.
pub fn render_progress(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_val = cx.entity().clone();
    let v_ind = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Progress",
            "ProgressBar and ProgressRing show determinate progress or indeterminate activity.",
        ))
        .child(example_plain(
            "Bar and ring bound to the same slider.",
            card()
                .w_full()
                .gap(16.0)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            slider("pr-slider")
                                .range(0.0, 100.0)
                                .value(app.progress_val)
                                .width(300.0)
                                .on_change(move |v, _, cx| {
                                    v_val.update(cx, |a, cx| {
                                        a.progress_val = v;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(fluent_text(format!("{:.0}%", app.progress_val)))
                        .child(
                            checkbox("pr-indet", "Indeterminate")
                                .checked(app.progress_indet)
                                .on_change(move |v, _, cx| {
                                    v_ind.update(cx, |a, cx| {
                                        a.progress_indet = v;
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    progress_bar(app.progress_val)
                        .id("pr-main-bar")
                        .range(0.0, 100.0)
                        .indeterminate(app.progress_indet),
                )
                .child(
                    progress_ring()
                        .id("pr-main-ring")
                        .range(0.0, 100.0)
                        .value(app.progress_val)
                        .indeterminate(app.progress_indet),
                ),
            None,
        ))
        .child(example_plain(
            "ProgressBar can be paused or show an error, determinate or not.",
            card()
                .w_full()
                .gap(16.0)
                .child(
                    progress_bar(app.progress_val)
                        .id("pr-st-norm")
                        .range(0.0, 100.0)
                        .width(400.0),
                )
                .child(
                    progress_bar(app.progress_val)
                        .id("pr-st-paused")
                        .range(0.0, 100.0)
                        .state(ProgressState::Paused)
                        .width(400.0),
                )
                .child(
                    progress_bar(app.progress_val)
                        .id("pr-st-error")
                        .range(0.0, 100.0)
                        .state(ProgressState::Error)
                        .width(400.0),
                )
                .child(
                    progress_bar(0.0)
                        .id("pr-st-ind-paused")
                        .indeterminate(true)
                        .state(ProgressState::Paused)
                        .width(400.0),
                )
                .child(
                    progress_bar(0.0)
                        .id("pr-st-ind-error")
                        .indeterminate(true)
                        .state(ProgressState::Error)
                        .width(400.0),
                ),
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/status/tooltip.c`.
pub fn render_tooltip(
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
            "ToolTip",
            "Attach a tooltip to any element with with_tooltip; it shows after a short hover.",
        ))
        .child(example_plain(
            "A Button with a ToolTip.",
            card().w_full().child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(with_tooltip(
                        "tt-hover",
                        button("tt-btn-hover", "Hover me"),
                        "A simple ToolTip on a Button",
                    ))
                    .child(with_tooltip(
                        "tt-save",
                        icon_button("tt-btn-save", "Save"),
                        "Icon-only buttons especially need one",
                    )),
            ),
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/text/suggest.c`.
pub fn render_autosuggest(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    const CITIES: [&str; 38] = [
        "Amsterdam",
        "Athens",
        "Auckland",
        "Bangkok",
        "Barcelona",
        "Beijing",
        "Berlin",
        "Boston",
        "Brussels",
        "Budapest",
        "Cairo",
        "Chicago",
        "Dublin",
        "Helsinki",
        "Istanbul",
        "Jakarta",
        "Lisbon",
        "London",
        "Madrid",
        "Melbourne",
        "Mumbai",
        "Munich",
        "Nairobi",
        "Oslo",
        "Paris",
        "Prague",
        "Rome",
        "Seattle",
        "Seoul",
        "Shanghai",
        "Singapore",
        "Stockholm",
        "Sydney",
        "Tokyo",
        "Toronto",
        "Vienna",
        "Warsaw",
        "Zurich",
    ];
    let q = app.suggest_input.read(cx).text().to_lowercase();
    let matches: Vec<&str> = if q.is_empty() {
        Vec::new()
    } else {
        CITIES
            .iter()
            .copied()
            .filter(|city| city.to_lowercase().starts_with(&q))
            .take(8)
            .collect()
    };
    let status = match app.suggest_query.as_deref() {
        Some(submitted) => format!("Submitted: {submitted}"),
        None => "Type a city name.".to_string(),
    };
    let v_query = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "AutoSuggestBox",
            "Typing posts the text; the model filters its data; the next frame's suggestions open the list. Down/Up preview, Enter or the query button submit.",
        ))
        .child(example_plain(
            "Prefix search over city names.",
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    auto_suggest_box("as-cities", app.suggest_input.clone())
                        .placeholder("Search cities...")
                        .suggestions(matches)
                        .query_icon("Search")
                        .width(320.0)
                        .on_query(move |submitted, _, _, cx| {
                            v_query.update(cx, |a, cx| {
                                a.suggest_query = Some(submitted.to_string());
                                cx.notify();
                            });
                        }),
                )
                .child(fluent_text(status).size(13.0)),
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/text/number.c`.
pub fn render_numberbox(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "NumberBox",
            "Use a NumberBox for numeric input with spin buttons, wheel, and keyboard support.",
        ))
        .child(example_section(
            "A NumberBox with spin buttons (0–100).",
            number_box("nb-qty", app.quantity)
                .range(0.0, 100.0)
                .step(1.0)
                .on_change(move |val, _, cx| {
                    v.update(cx, |a, cx| {
                        a.quantity = val;
                        cx.notify();
                    });
                }),
            Some(format!("Quantity: {:.0}", app.quantity)),
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/text/typography.c`.
pub fn render_typography(
    _app: &GalleryApp,
    _w: &mut Window,
    _cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let ramp = [
        ("Caption — 12", TypeStyle::Caption),
        ("Body — 14", TypeStyle::Body),
        ("Body Strong — 14 SemiBold", TypeStyle::BodyStrong),
        ("Body Large — 18", TypeStyle::BodyLarge),
        ("Subtitle — 20 SemiBold", TypeStyle::Subtitle),
        ("Title — 28 SemiBold", TypeStyle::Title),
        ("Title Large — 40 SemiBold", TypeStyle::TitleLarge),
        ("Display — 68 SemiBold", TypeStyle::Display),
    ];
    let mut ramp_card = card().w_full().gap(10.0);
    for (lbl, st) in ramp {
        ramp_card = ramp_card.child(fluent_text(lbl).style(st));
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Typography",
            "The WinUI 3 type ramp, explicit font_family, and FontIcon.",
        ))
        .child(ramp_card)
        .child(example_plain(
            "Text with explicit font_family.",
            card()
                .w_full()
                .gap(8.0)
                .child(
                    fluent_text("Cascadia Code — Monospace sample")
                        .font_family("Cascadia Code")
                        .size(16.0),
                )
                .child(
                    fluent_text("Consolas — Fallback monospace sample")
                        .font_family("Consolas")
                        .size(16.0),
                )
                .child(
                    fluent_text("Georgia — Serif editorial sample")
                        .font_family("Georgia")
                        .size(16.0),
                ),
            None,
        ))
        .child(example_plain(
            "FontIcon glyphs, sizes, colors, and RTL mirroring.",
            card().w_full().child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.0))
                    .child(font_icon("Home").size(20.0))
                    .child(font_icon("Settings").size(20.0))
                    .child(font_icon("Search").size(20.0))
                    .child(font_icon("Heart").size(28.0).color(rgba_u32(0xC42B_1CFF)))
                    .child(font_icon("Refresh").size(28.0).color(rgba_u32(0x0078_D4FF)))
                    .child(font_icon("\u{F70F}").size(24.0))
                    .child(font_icon("Forward").size(20.0).mirror_rtl(true)),
            ),
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/text/textbox.c`.
pub fn render_textbox(
    app: &GalleryApp,
    _w: &mut Window,
    _cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let name = app.textbox_input.read(_cx).text().to_string();
    let pass_chars = app.password_input.read(_cx).text().chars().count();
    let hello = if name.is_empty() {
        "Waiting for input…".to_string()
    } else {
        format!("Hello, {name}!")
    };
    let pass_out = format!(
        "{pass_chars} character{}",
        if pass_chars == 1 { "" } else { "s" }
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TextBox",
            "A TextBox posts its content on every edit; the model decides what to keep.",
        ))
        .child(example_section(
            "A simple TextBox.",
            text_box("tb-name", app.textbox_input.clone())
                .placeholder("Enter your name")
                .width(300.0),
            Some(hello),
        ))
        .child(example_section(
            "A PasswordBox hides what you type.",
            password_box("pb-pass", app.password_input.clone())
                .placeholder("Enter a password")
                .width(300.0),
            Some(pass_out),
        ))
        .into_any_element()
}

fn format_dip(value: f32) -> String {
    let tenths = (value * 10.0).round() / 10.0;
    if (tenths - tenths.round()).abs() < 0.05 {
        format!("{}", tenths.round() as i32)
    } else {
        format!("{tenths:.1}")
    }
}

fn height_demo(id: &'static str, label: String, mode: TitleBarHeight) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(fluent_text(label).size(12.0).secondary())
        .child(
            card().w_full().padding(0.0).gap(0.0).child(
                title_bar(id, "FluXent Gallery")
                    .subtitle("Preview")
                    .icon("Home")
                    .height(mode)
                    .integrate_window(false),
            ),
        )
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/shell/titlebar.c`.
pub fn render_title_bar(
    app: &GalleryApp,
    window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_back = cx.entity().clone();
    let v_pane1 = cx.entity().clone();
    let v_pane2 = cx.entity().clone();
    let v_pane3 = cx.entity().clone();
    let slots_visible = (app.tb_pane_clicks & 1) != 0;

    let mut slots_bar = title_bar("tb-demo-slots", "FluXent Gallery")
        .subtitle("Preview")
        .integrate_window(false);
    if slots_visible {
        slots_bar = slots_bar
            .left_header(fluent_text("Left header").size(12.0))
            .content(
                button("tb-remove-slots", "Remove slots").on_click(move |_, cx| {
                    v_pane3.update(cx, |a, cx| {
                        a.tb_pane_clicks += 1;
                        cx.notify();
                    });
                }),
            )
            .right_header(fluent_text("Right header").size(12.0));
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TitleBar",
            "A window title-bar band: an app icon, title and subtitle, plus optional back and pane-toggle buttons. Opt into window integration to make the band drag the window.",
        ))
        .child(example_plain(
            "System, compact, and tall.",
            div().w_full().flex().flex_col().gap(px(12.0)).child(height_demo(
                "tb-h-system",
                format!(
                    "System caption, {}px.",
                    format_dip(system_caption_height(window))
                ),
                TitleBarHeight::System,
            ))
            .child(height_demo(
                "tb-h-compact",
                "WinUI compact, 32px.".to_string(),
                TitleBarHeight::Compact,
            ))
            .child(height_demo(
                "tb-h-tall",
                "WinUI tall, 48px.".to_string(),
                TitleBarHeight::Tall,
            )),
            None,
        ))
        .child(example_plain(
            "Icon, title, subtitle, back and pane-toggle buttons.",
            card().w_full().padding(0.0).gap(0.0).child(
                title_bar("tb-demo-basic", "FluXent Gallery")
                    .subtitle("Preview")
                    .icon("Home")
                    .show_back(true)
                    .show_pane_toggle(true)
                    .integrate_window(false)
                    .on_back(move |_, cx| {
                        v_back.update(cx, |a, cx| {
                            a.tb_back_clicks += 1;
                            cx.notify();
                        });
                    })
                    .on_pane_toggle(move |_, cx| {
                        v_pane1.update(cx, |a, cx| {
                            a.tb_pane_clicks += 1;
                            cx.notify();
                        });
                    }),
            ),
            None,
        ))
        .child(example_plain(
            "Content, left header, and right header",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().flex().items_start().child(
                    button("tb-toggle-slots", "Toggle title bar slots").on_click(move |_, cx| {
                        v_pane2.update(cx, |a, cx| {
                            a.tb_pane_clicks += 1;
                            cx.notify();
                        });
                    }),
                ))
                .child(slots_bar),
            None,
        ))
        .child(example_plain(
            "Button events.",
            card().w_full().child(
                fluent_text(format!(
                    "Back clicks: {}.  Pane-toggle clicks: {}.",
                    app.tb_back_clicks, app.tb_pane_clicks
                ))
                .size(13.0),
            ),
            None,
        ))
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/shell/materials.c`.
pub fn render_materials(
    _app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let cur = cx.fluent_theme().backdrop;
    let choices = [
        Backdrop::None,
        Backdrop::Mica,
        Backdrop::MicaAlt,
        Backdrop::Acrylic,
    ];

    let mut btn_row = div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0));
    for bd in choices {
        let v = cx.entity().clone();
        btn_row = btn_row.child(
            button(format!("mat-bd-{}", bd.index()), bd.short_label())
                .style(if cur == bd {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Default
                })
                .on_click(move |window, cx| {
                    FluentTheme::set_backdrop(bd, window, cx);
                    crate::state::save_backdrop(bd);
                    v.update(cx, |_, cx| cx.notify());
                }),
        );
    }

    let bare_patch = div()
        .flex_1()
        .px(px(16.0))
        .py(px(14.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            fluent_text("Bare page")
                .size(14.0)
                .weight(FontWeight::SEMIBOLD),
        )
        .child(fluent_text("Nothing paints here - the backdrop is the background.").size(12.0));

    let card_patch = card()
        .flex_1()
        .padding(0.0)
        .gap(6.0)
        .px(px(16.0))
        .py(px(14.0))
        .child(fluent_text("Card").size(14.0).weight(FontWeight::SEMIBOLD))
        .child(fluent_text("Cards paint card_bg_default, which hides the material.").size(12.0));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Materials",
            "System backdrops (Mica, Mica Alt, Acrylic) applied to the real window. These are DWM materials: Fluxent asks for one, then keeps the client area transparent wherever nothing is painted.",
        ))
        .child(example_plain("Backdrop", btn_row, None))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    fluent_text(format!("Active: {}  ({})", cur.short_label(), cur.dwm_name()))
                        .size(13.0)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(fluent_text(cur.description()).size(12.0)),
        )
        .child(example_plain(
            "See-through vs painted",
            div()
                .w_full()
                .flex()
                .items_stretch()
                .gap(px(12.0))
                .child(bare_patch)
                .child(card_patch),
            None,
        ))
        .child(
            fluent_text(
                "The backdrop belongs to the window, not to elements inside it: anything that paints an opaque background covers it. Requires Windows 11 22H2 (build 22621) or newer; below that Fluxent clamps the backdrop to None. Your choice is written to fluxent-gallery.ini under LOCALAPPDATA and restored on the next run.",
            )
            .size(12.0),
        )
        .into_any_element()
}

/// Exact 1:1 port of `vendor/fluxent/examples/gallery_decl/pages/shell/dragdrop.c`
/// and `gallery_dd_prompt` / `gallery_dd_result` / `gallery_dd_completed` in `gallery_model.c`.
pub fn render_drag_drop(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let prompt = if app.dd_hover {
        "Release to drop."
    } else {
        "Drag files from Explorer or text from another app onto this card."
    };
    let kind_label = if app.dd_files { "Files:" } else { "Text:" };
    let result = app.dd_drop.as_deref().unwrap_or("Nothing dropped yet.");
    let completed = match app.dd_done {
        Some(DropOperation::None) => "Last drag was cancelled.",
        Some(DropOperation::Copy) => "Last drag was copied.",
        Some(DropOperation::Move) => "Last drag was moved.",
        Some(DropOperation::Link) => "Last drag was linked.",
        None => "Drag a card into Explorer, another app, or the target above.",
    };

    let v_hover = cx.entity().clone();
    let v_files = cx.entity().clone();
    let v_text = cx.entity().clone();
    let v_done1 = cx.entity().clone();
    let v_done2 = cx.entity().clone();

    let target = drag_drop("dd-target")
        .w_full()
        .drop_op(DropOperation::Copy)
        .on_drag_hover(move |hovering, _, cx| {
            v_hover.update(cx, |a, cx| {
                if a.dd_hover != hovering {
                    a.dd_hover = hovering;
                    cx.notify();
                }
            });
        })
        .on_drop_files(move |files, _, cx| {
            v_files.update(cx, |a, cx| {
                a.dd_drop = Some(files);
                a.dd_files = true;
                cx.notify();
            });
        })
        .on_drop_text(move |text, _, cx| {
            v_text.update(cx, |a, cx| {
                a.dd_drop = Some(text);
                a.dd_files = false;
                cx.notify();
            });
        })
        .child(
            card()
                .w_full()
                .gap(12.0)
                .child(fluent_text(prompt).size(14.0).weight(FontWeight::SEMIBOLD))
                .child(fluent_text(kind_label).size(12.0))
                .child(fluent_text(result.to_string()).size(14.0)),
        );

    let source_text = drag_drop("dd-src-text")
        .drag_text("Hello from Xent")
        .on_drag_completed(move |op, _, cx| {
            v_done1.update(cx, |a, cx| {
                a.dd_done = Some(op);
                cx.notify();
            });
        })
        .child(card().child(fluent_text("Drag this text").size(14.0)));

    let source_file = drag_drop("dd-src-file")
        .drag_files(app.dd_exe.clone())
        .on_drag_completed(move |op, _, cx| {
            v_done2.update(cx, |a, cx| {
                a.dd_done = Some(op);
                cx.notify();
            });
        })
        .child(card().child(fluent_text("Drag this program file").size(14.0)));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Drag and drop",
            "OLE drag and drop: drop targets, drag sources, and the system drag image.",
        ))
        .child(example_plain(
            "A drop target that copies files or text.",
            target,
            None,
        ))
        .child(example_plain(
            "Drag sources. The file card offers this gallery's executable.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(12.0))
                        .child(source_text)
                        .child(source_file),
                )
                .child(fluent_text(completed).size(14.0)),
            None,
        ))
        .into_any_element()
}
