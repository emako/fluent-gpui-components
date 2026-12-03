use fluent_gpui_components::{
    ActiveFluentTheme, Backdrop, BadgeMode, BadgeSeverity, FluentTheme, InfoBarSeverity, NavItem,
    NavPaneMode, ProgressState, SelectorBarItem, TabItem, TypeStyle, auto_suggest_box,
    breadcrumb_bar, button, card, checkbox, fluent_text, font_icon, icon_button, info_badge,
    info_bar, navigation_view, number_box, password_box, progress_bar, progress_ring,
    radio_buttons, rgba_u32, selector_bar, slider, tab_view, text_box, title_bar, tooltip,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::pages::home_settings::{example_section, page_header};
use crate::state::GalleryApp;

pub fn render_breadcrumb(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_sel = cx.entity().clone();
    let v_rst = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "BreadcrumbBar",
            "Hierarchical navigation path where clicking any ancestor trims the trail.",
        ))
        .child(example_section(
            "Click any parent breadcrumb to navigate up, or reset.",
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(breadcrumb_bar("bc-main", app.crumbs.clone()).on_select(
                    move |idx, _, cx| {
                        v_sel.update(cx, |a, cx| {
                            a.crumbs.truncate(idx + 1);
                            cx.notify();
                        });
                    },
                ))
                .child(button("bc-reset", "Reset path").on_click(move |_, cx| {
                    v_rst.update(cx, |a, cx| {
                        a.crumbs = vec![
                            "Home".into(),
                            "QuickLook".into(),
                            "src".into(),
                            "ui".into(),
                            "fluent-gpui-components".into(),
                        ];
                        cx.notify();
                    });
                })),
            Some(app.crumbs.join(" / ")),
        ))
        .into_any_element()
}

pub fn render_nav_view(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let items = vec![
        NavItem::item(0, Some("Home"), "Dashboard"),
        NavItem::item(1, Some("Mail"), "Inbox"),
        NavItem::item(2, Some("DateTime"), "Calendar"),
        NavItem::separator(3),
        NavItem::item(4, Some("Folder"), "Documents"),
        NavItem::footer(5, Some("Settings"), "Preferences"),
    ];
    let labels = [
        "Dashboard",
        "Inbox",
        "Calendar",
        "",
        "Documents",
        "Preferences",
    ];
    let cur = labels.get(app.mini_nav_sel).copied().unwrap_or("Dashboard");
    let v_sel = cx.entity().clone();
    let v_cmp = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "NavigationView",
            "Embedded NavigationView shell supporting Left, Compact, and Top modes.",
        ))
        .child(example_section(
            "Interactive embedded NavigationView.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    checkbox("nv-compact", "Compact pane")
                        .checked(app.mini_nav_compact)
                        .on_change(move |c, _, cx| {
                            v_cmp.update(cx, |a, cx| {
                                a.mini_nav_compact = c;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    div().w_full().h(px(240.0)).child(
                        navigation_view("nv-embed", items, app.mini_nav_sel)
                            .pane_width(180.0)
                            .mode(if app.mini_nav_compact {
                                NavPaneMode::Compact
                            } else {
                                NavPaneMode::Left
                            })
                            .content(
                                div().p(px(20.0)).child(
                                    fluent_text(format!("Active section: {cur}"))
                                        .style(TypeStyle::Subtitle),
                                ),
                            )
                            .on_select(move |id, _, cx| {
                                v_sel.update(cx, |a, cx| {
                                    a.mini_nav_sel = id;
                                    cx.notify();
                                });
                            }),
                    ),
                ),
            None,
        ))
        .into_any_element()
}

pub fn render_selector_bar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let items = vec![
        SelectorBarItem::new("Recent").icon("DateTime"),
        SelectorBarItem::new("Shared").icon("Share"),
        SelectorBarItem::new("Favorites").icon("Star"),
        SelectorBarItem::new("Pinned").icon("Pin"),
    ];
    let cur = items[app.selector_idx % items.len()].label.clone();
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "SelectorBar",
            "Segmented view switcher with Fluent accent bottom pill indicator.",
        ))
        .child(example_section(
            "Switch active view filter.",
            selector_bar("sb-main", items, app.selector_idx).on_select(move |idx, _, cx| {
                v.update(cx, |a, cx| {
                    a.selector_idx = idx;
                    cx.notify();
                });
            }),
            Some(format!("Selected: {cur}")),
        ))
        .into_any_element()
}

pub fn render_tabview(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_sel = cx.entity().clone();
    let v_cls = cx.entity().clone();
    let v_add = cx.entity().clone();
    let v_mv = cx.entity().clone();
    let active_title = app
        .tabs
        .get(app.tab_sel)
        .map(|t| t.title.to_string())
        .unwrap_or_else(|| "No tabs".into());

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TabView",
            "Browser-style Fluent tabs with add, close, and reorder controls (matching oxent `on_move`).",
        ))
        .child(example_section(
            "Add, switch, reorder (`<`/`>`), or close tabs.",
            tab_view("tv-tabs", app.tabs.clone(), app.tab_sel)
                .content(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(fluent_text(format!("Tab: {active_title}")).style(TypeStyle::BodyStrong))
                        .child(
                            fluent_text("Each tab supports custom Fluent icons, close action, and position reordering.")
                                .size(13.0)
                                .secondary(),
                        ),
                )
                .on_select(move |i, _, cx| {
                    v_sel.update(cx, |a, cx| {
                        a.tab_sel = i;
                        cx.notify();
                    });
                })
                .on_close(move |i, _, cx| {
                    v_cls.update(cx, |a, cx| {
                        if a.tabs.len() > 1 && i < a.tabs.len() {
                            a.tabs.remove(i);
                            if a.tab_sel >= a.tabs.len() {
                                a.tab_sel = a.tabs.len() - 1;
                            }
                            cx.notify();
                        }
                    });
                })
                .on_add(move |_, cx| {
                    v_add.update(cx, |a, cx| {
                        let n = a.tab_counter;
                        a.tab_counter += 1;
                        a.tabs.push(TabItem::new(format!("Document {n}")).icon("OpenFile"));
                        a.tab_sel = a.tabs.len() - 1;
                        cx.notify();
                    });
                })
                .on_move(move |from, to, _, cx| {
                    v_mv.update(cx, |a, cx| {
                        if from < a.tabs.len() && to < a.tabs.len() {
                            let item = a.tabs.remove(from);
                            a.tabs.insert(to, item);
                            a.tab_sel = to;
                            cx.notify();
                        }
                    });
                }),
            None,
        ))
        .into_any_element()
}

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
            "Non-intrusive notification indicators in dot, numeric, and icon variants.",
        ))
        .child(example_section(
            "Dot, numeric, icon, and semantic InfoBadges.",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(18.0))
                .child(info_badge().mode(BadgeMode::Dot))
                .child(info_badge().value(app.badge_value))
                .child(info_badge().icon("Mail"))
                .child(info_badge().severity(BadgeSeverity::Success).icon("Accept"))
                .child(info_badge().severity(BadgeSeverity::Caution).value(3))
                .child(info_badge().severity(BadgeSeverity::Critical).value(99))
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
    let mut stack = div().w_full().flex().flex_col().gap(px(8.0));
    for (i, (title, sev)) in specs.into_iter().enumerate() {
        if app.infobar_open[i] {
            let v = cx.entity().clone();
            stack = stack.child(
                info_bar(format!("ib-{i}"), title)
                    .message("Essential app status message with WinUI 3 severity palette.")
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
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "InfoBar",
            "Status banners for Informational, Success, Warning, and Error states.",
        ))
        .child(stack)
        .child(div().child(
            button("ib-restore", "Restore all info bars").on_click(move |_, cx| {
                v_rst.update(cx, |a, cx| {
                    a.infobar_open = [true; 4];
                    cx.notify();
                });
            }),
        ))
        .into_any_element()
}

pub fn render_progress(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v_val = cx.entity().clone();
    let v_ind = cx.entity().clone();
    let v_st = cx.entity().clone();
    let st_idx = match app.progress_state {
        ProgressState::Normal => 0,
        ProgressState::Paused => 1,
        ProgressState::Error => 2,
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "ProgressBar & ProgressRing",
            "Live WinUI 3 dual-bar 2.0s indeterminate wave, 0.367s smooth determinate reposition, and 900°-cycle breathing ProgressRing.",
        ))
        .child(example_section(
            "Configure value, indeterminate mode, and state (animates live at 60-120fps).",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            checkbox("pr-indet", "Indeterminate")
                                .checked(app.progress_indet)
                                .on_change(move |v, _, cx| {
                                    v_ind.update(cx, |a, cx| {
                                        a.progress_indet = v;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            radio_buttons("pr-state", ["Normal", "Paused", "Error"])
                                .horizontal(true)
                                .selected(st_idx)
                                .on_select(move |i, _, cx| {
                                    v_st.update(cx, |a, cx| {
                                        a.progress_state = match i {
                                            1 => ProgressState::Paused,
                                            2 => ProgressState::Error,
                                            _ => ProgressState::Normal,
                                        };
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    slider("pr-slider")
                        .header("Completion")
                        .range(0.0, 100.0)
                        .step(5.0)
                        .value((app.progress_val * 100.0).round())
                        .width(280.0)
                        .on_change(move |v, _, cx| {
                            v_val.update(cx, |a, cx| {
                                a.progress_val = v / 100.0;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    progress_bar(app.progress_val)
                        .id("gal-pbar")
                        .indeterminate(app.progress_indet)
                        .state(app.progress_state)
                        .width(340.0),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(20.0))
                        .child(
                            progress_ring()
                                .id("gal-pring-main")
                                .value(app.progress_val)
                                .indeterminate(app.progress_indet)
                                .size(40.0),
                        )
                        .child(
                            progress_ring()
                                .id("gal-pring-spin")
                                .indeterminate(true)
                                .size(32.0),
                        ),
                ),
            Some(format!("{:.0}%", app.progress_val * 100.0)),
        ))
        .into_any_element()
}

pub fn render_tooltip(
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
            "ToolTip",
            "Lightweight floating Fluent tooltip surface.",
        ))
        .child(example_section(
            "Toggle tooltip surface preview.",
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    button("tt-btn", "Toggle ToolTip preview").on_click(move |_, cx| {
                        v.update(cx, |a, cx| {
                            a.tooltip_preview = !a.tooltip_preview;
                            cx.notify();
                        });
                    }),
                )
                .children(
                    app.tooltip_preview
                        .then(|| tooltip("Opens the QuickLook file inspector (Space)")),
                ),
            None,
        ))
        .into_any_element()
}

pub fn render_autosuggest(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let catalog = [
        "Apple",
        "Apricot",
        "Avocado",
        "Banana",
        "Blueberry",
        "Cherry",
        "Dragonfruit",
        "Grapefruit",
        "Kiwi",
        "Mango",
        "Orange",
        "Peach",
        "Strawberry",
    ];
    let q = app.suggest_input.read(cx).text().to_lowercase();
    let matches: Vec<&str> = if q.is_empty() {
        Vec::new()
    } else {
        catalog
            .iter()
            .copied()
            .filter(|item| item.to_lowercase().contains(&q))
            .take(6)
            .collect()
    };
    let v = cx.entity().clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "AutoSuggestBox",
            "Live-filtered search input with anchored Fluent suggestions dropdown.",
        ))
        .child(example_section(
            "Type a fruit name (e.g. 'ap' or 'ba') and click a suggestion.",
            auto_suggest_box("as-fruit", app.suggest_input.clone())
                .placeholder("Type to search fruits...")
                .suggestions(matches)
                .width(300.0)
                .on_pick(move |picked, _, cx| {
                    v.update(cx, |a, cx| {
                        a.suggest_picked = picked.to_string();
                        cx.notify();
                    });
                }),
            Some(format!("Picked: {}", app.suggest_picked)),
        ))
        .into_any_element()
}

pub fn render_numberbox(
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
            "NumberBox",
            "Numeric input with WinUI 3 inline spin buttons, clamping, and decimal precision.",
        ))
        .child(example_section(
            "Integer and decimal NumberBox controls.",
            div()
                .flex()
                .flex_wrap()
                .gap(px(20.0))
                .child(
                    number_box("nb-int", app.number_val)
                        .header("Integer (0..100)")
                        .range(0.0, 100.0)
                        .step(1.0)
                        .precision(0)
                        .on_change(move |v, _, cx| {
                            v1.update(cx, |a, cx| {
                                a.number_val = v;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    number_box("nb-dec", app.number_step_val)
                        .header("Scale (0.5..4.0)")
                        .range(0.5, 4.0)
                        .step(0.25)
                        .precision(2)
                        .on_change(move |v, _, cx| {
                            v2.update(cx, |a, cx| {
                                a.number_step_val = v;
                                cx.notify();
                            });
                        }),
                ),
            Some(format!(
                "Int: {:.0} | Scale: {:.2}",
                app.number_val, app.number_step_val
            )),
        ))
        .into_any_element()
}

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
    let mut ramp_card = card().gap(8.0);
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
            "The WinUI 3 type ramp, explicit font_family overrides, and bundled Fluent System Icon glyphs.",
        ))
        .child(ramp_card)
        .child(example_section(
            "Text with explicit font_family.",
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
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
        .child(example_section(
            "FontIcon glyphs, sizes, and custom tints.",
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(18.0))
                .child(font_icon("Home").size(20.0))
                .child(font_icon("Settings").size(20.0))
                .child(font_icon("Search").size(20.0))
                .child(font_icon("Heart").size(26.0).color(rgba_u32(0xC42B_1CFF)))
                .child(font_icon("Refresh").size(26.0).color(rgba_u32(0x0078_D4FF)))
                .child(font_icon("Star").size(24.0))
                .child(font_icon("Forward").size(20.0).mirror_rtl(true)),
            None,
        ))
        .into_any_element()
}

pub fn render_textbox(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let txt_val = app.textbox_input.read(cx).text().to_string();
    let pwd_len = app.password_input.read(cx).text().chars().count();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TextBox & PasswordBox",
            "Pure-Rust GPUI text inputs with focus underline, clear button, clipboard shortcuts, and password reveal.",
        ))
        .child(example_section(
            "Click inside to focus and type (supports Backspace, Delete, arrows, Ctrl+C/V/X).",
            div()
                .flex()
                .flex_wrap()
                .gap(px(20.0))
                .child(
                    text_box("tb-main", app.textbox_input.clone())
                        .header("TextBox")
                        .placeholder("Enter text...")
                        .width(280.0),
                )
                .child(
                    password_box("pb-main", app.password_input.clone())
                        .header("PasswordBox")
                        .placeholder("Enter password...")
                        .width(280.0),
                ),
            Some(format!("Text: \"{txt_val}\" | Password length: {pwd_len}")),
        ))
        .into_any_element()
}

pub fn render_title_bar(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let v1 = cx.entity().clone();
    let v2 = cx.entity().clone();
    let colors = &cx.fluent_theme().colors;

    let mut preview = title_bar("tb-preview", "QuickLook Preview")
        .icon("PreviewLink")
        .tall(app.titlebar_tall)
        .show_back(true)
        .show_pane_toggle(true)
        .show_window_controls(false);
    if app.titlebar_subtitle {
        preview = preview.subtitle("v5.0 — Fluent GPUI");
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "TitleBar",
            "Custom Windows 11 Fluent TitleBar supporting drag regions, back/pane buttons, and caption controls.",
        ))
        .child(example_section(
            "Live TitleBar chrome preview.",
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .gap(px(16.0))
                        .child(
                            checkbox("tb-tall", "Tall (48px)")
                                .checked(app.titlebar_tall)
                                .on_change(move |v, _, cx| {
                                    v1.update(cx, |a, cx| {
                                        a.titlebar_tall = v;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            checkbox("tb-sub", "Show subtitle")
                                .checked(app.titlebar_subtitle)
                                .on_change(move |v, _, cx| {
                                    v2.update(cx, |a, cx| {
                                        a.titlebar_subtitle = v;
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .rounded(px(6.0))
                        .bg(colors.solid_background_secondary)
                        .border_1()
                        .border_color(colors.card_stroke_default)
                        .overflow_hidden()
                        .child(preview),
                ),
            None,
        ))
        .into_any_element()
}

pub fn render_materials(
    _app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let cur = cx.fluent_theme().backdrop;
    let v = cx.entity().clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Materials",
            "Switch the live Windows 11 window backdrop between Solid, Mica, Mica Alt, and Acrylic.",
        ))
        .child(example_section(
            "Live WindowBackgroundAppearance switcher.",
            radio_buttons(
                "mat-radio",
                ["None (Solid)", "Mica", "Mica Alt", "Acrylic"],
            )
            .horizontal(true)
            .selected(cur.index())
            .on_select(move |i, window, cx| {
                FluentTheme::set_backdrop(Backdrop::from_index(i), window, cx);
                v.update(cx, |_, cx| cx.notify());
            }),
            Some(format!("Active material: {}", cur.label())),
        ))
        .into_any_element()
}

pub fn render_drag_drop(
    app: &GalleryApp,
    _w: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let colors = &cx.fluent_theme().colors;
    let hover_bg = colors.subtle_fill_secondary;
    let accent = colors.accent_default;
    let text_primary = colors.text_primary;
    let sel = app.drag_selected;
    let len = app.drag_items.len();

    let mut list = div().w_full().flex().flex_col().gap(px(6.0));
    for (i, item) in app.drag_items.iter().enumerate() {
        let is_sel = sel == Some(i);
        let v_sel = cx.entity().clone();
        let v_up = cx.entity().clone();
        let v_dn = cx.entity().clone();

        list = list.child(
            div()
                .id(format!("dd-row-{i}"))
                .w_full()
                .h(px(40.0))
                .px(px(12.0))
                .rounded(px(6.0))
                .bg(if is_sel {
                    colors.layer_alt
                } else {
                    colors.layer_default
                })
                .border_1()
                .border_color(if is_sel {
                    accent
                } else {
                    colors.card_stroke_default
                })
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .on_click(move |_, _, cx| {
                    v_sel.update(cx, |a, cx| {
                        a.drag_selected = Some(i);
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_primary)
                        .child(item.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            icon_button(format!("dd-up-{i}"), "ChevronUp")
                                .subtle()
                                .enabled(i > 0)
                                .on_click(move |_, cx| {
                                    v_up.update(cx, |a, cx| {
                                        if i > 0 && i < a.drag_items.len() {
                                            a.drag_items.swap(i, i - 1);
                                            a.drag_selected = Some(i - 1);
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                        .child(
                            icon_button(format!("dd-dn-{i}"), "ChevronDown")
                                .subtle()
                                .enabled(i + 1 < len)
                                .on_click(move |_, cx| {
                                    v_dn.update(cx, |a, cx| {
                                        if i + 1 < a.drag_items.len() {
                                            a.drag_items.swap(i, i + 1);
                                            a.drag_selected = Some(i + 1);
                                            cx.notify();
                                        }
                                    });
                                }),
                        ),
                ),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Drag and drop",
            "Reorderable Fluent list items with selection feedback.",
        ))
        .child(example_section(
            "Select or reorder items in the stack.",
            list,
            None,
        ))
        .into_any_element()
}
