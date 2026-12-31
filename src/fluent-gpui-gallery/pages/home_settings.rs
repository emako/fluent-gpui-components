use fluent_gpui_components::{
    ActiveFluentTheme, Backdrop, Button, ButtonStyle, FluentTheme, InfoBarSeverity, NavPaneMode,
    ThemeMode, TypeStyle, card, checkbox, combo_box, fluent_text, font_icon, info_bar, rgb_bytes,
    settings_card,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::gallery_pages::{self, Page};
use crate::state::GalleryApp;

pub fn page_header(title: &str, desc: &str) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(fluent_text(title.to_string()).style(TypeStyle::Title))
        .child(fluent_text(desc.to_string()).size(13.0).secondary())
}

pub fn example_section(
    caption: &str,
    content: impl IntoElement,
    output: Option<String>,
) -> impl IntoElement {
    example_frame(caption, content, output, true)
}

/// Same caption and output row as [`example_section`], without the Card surface.
pub fn example_plain(
    caption: &str,
    content: impl IntoElement,
    output: Option<String>,
) -> impl IntoElement {
    example_frame(caption, content, output, false)
}

fn example_frame(
    caption: &str,
    content: impl IntoElement,
    output: Option<String>,
    with_card: bool,
) -> impl IntoElement {
    let mut inner = div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(content);

    if let Some(out) = output {
        inner = inner.child(
            div()
                .min_w(px(220.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    fluent_text("Output:")
                        .style(TypeStyle::BodyStrong)
                        .size(12.0),
                )
                .child(fluent_text(out).size(13.0).secondary()),
        );
    }

    let mut section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(fluent_text(caption.to_string()).style(TypeStyle::BodyStrong));
    if with_card {
        section = section.child(card().w_full().child(inner));
    } else {
        section = section.child(inner);
    }
    section
}

pub fn render_home(
    _app: &GalleryApp,
    _window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let accent = cx.fluent_theme().colors.accent_default;

    let tile = |icon: &'static str, title: &'static str, body: &'static str, target: Page| {
        let view = cx.entity();
        div().flex().flex_1().min_w(px(248.0)).child(
            settings_card(format!("home-go-{title}"), title)
                .header_icon_element(font_icon(icon).size(20.0).color(accent))
                .wrap_thresholds(476.0, 248.0)
                .header(fluent_text(title).style(TypeStyle::BodyStrong))
                .description(body)
                .on_click(move |_, cx| {
                    view.update(cx, |a, cx| a.navigate(target, cx));
                }),
        )
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Fluent GPUI Gallery",
            "Explore Fluent Design controls built with Rust and GPUI.",
        ))
        .child(
            info_bar("home-welcome", "Try the controls").open(true).closable(false)
                .message("Choose a WinUI 3 or Community Toolkit sample, then switch between light and dark themes to compare how it looks.")
                .severity(InfoBarSeverity::Success),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(12.0))
                .child(tile(
                    "CheckboxComposite",
                    "Basic input",
                    "Buttons, checkboxes, color picker, Segmented, sliders, ratings, and switches.",
                    Page::Button,
                ))
                .child(tile(
                    "GlobalNavButton",
                    "Navigation & shell",
                    "NavigationView, TabView, BreadcrumbBar, SelectorBar, and custom Windows TitleBar.",
                    Page::Tabview,
                ))
                .child(tile(
                    "DateTime",
                    "Collections & pickers",
                    "TreeView, FlipView, DetailsHeader, CalendarView, DatePicker, and TimePicker.",
                    Page::Calendar,
                )),
        )
        .into_any_element()
}

pub fn render_category(
    _app: &GalleryApp,
    cat: Page,
    _window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let mut grid = div().w_full().flex().flex_wrap().gap(px(12.0));
    for child_page in gallery_pages::children_of(cat) {
        let view = cx.entity();
        let name = gallery_pages::label(child_page);
        grid = grid.child(
            div().w(px(248.0)).max_w_full().child(
                settings_card(format!("cat-card-{name}"), name)
                    .header(fluent_text(name).style(TypeStyle::BodyStrong))
                    .description("Open interactive sample")
                    .on_click(move |_, cx| {
                        view.update(cx, |a, cx| a.navigate(child_page, cx));
                    }),
            ),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            gallery_pages::label(cat),
            gallery_pages::blurb(cat),
        ))
        .child(grid)
        .into_any_element()
}

pub fn render_settings(
    app: &GalleryApp,
    _window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let theme = cx.fluent_theme().clone();
    let mode_idx = match theme.mode {
        ThemeMode::System => 0,
        ThemeMode::Light => 1,
        ThemeMode::Dark => 2,
    };
    let backdrop_idx = theme.backdrop.index();
    let top_nav = app.nav_mode == NavPaneMode::Top;
    let compact_nav = app.nav_mode == NavPaneMode::Compact;

    let view_mode = cx.entity().clone();
    let view_mode_sel = cx.entity().clone();
    let view_bd = cx.entity().clone();
    let view_bd_sel = cx.entity().clone();
    let view_top = cx.entity().clone();
    let view_compact = cx.entity().clone();
    let view_anim = cx.entity().clone();

    let accents: [(&str, Option<gpui::Hsla>); 6] = [
        ("Fluent Blue", None),
        ("Teal", Some(rgb_bytes(0x03, 0x83, 0x87))),
        ("Forest", Some(rgb_bytes(0x10, 0x7C, 0x10))),
        ("Plum", Some(rgb_bytes(0x88, 0x17, 0x98))),
        ("Amber", Some(rgb_bytes(0xCA, 0x50, 0x10))),
        ("Crimson", Some(rgb_bytes(0xC4, 0x2B, 0x1C))),
    ];

    let mut accent_row = div().flex().flex_wrap().gap(px(8.0));
    for (idx, (name, color)) in accents.into_iter().enumerate() {
        let view = cx.entity().clone();
        accent_row = accent_row.child(
            Button::new(format!("set-acc-{idx}"), name)
                .style(if theme.custom_accent == color {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Default
                })
                .on_click(move |_, cx| {
                    FluentTheme::set_accent(color, cx);
                    view.update(cx, |_, cx| cx.notify());
                }),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header("Settings", "Appearance, navigation shell, and library provenance."))
        .child(
            card()
                .child(fluent_text("App theme").style(TypeStyle::BodyStrong).size(15.0))
                .child(
                    fluent_text(format!(
                        "Current resolved appearance: {}",
                        if theme.is_dark() { "Dark" } else { "Light" }
                    ))
                    .size(13.0)
                    .secondary(),
                )
                .child(
                    combo_box(
                        "settings-theme",
                        ["Use system setting", "Light", "Dark"],
                    )
                    .width(220.0)
                    .selected(Some(mode_idx))
                    .open(app.settings_theme_open)
                    .on_toggle(move |open, _, cx| {
                        view_mode.update(cx, |a, cx| {
                            a.settings_theme_open = open;
                            if open {
                                a.settings_backdrop_open = false;
                            }
                            cx.notify();
                        });
                    })
                    .on_select(move |i, window, cx| {
                        let m = match i {
                            1 => ThemeMode::Light,
                            2 => ThemeMode::Dark,
                            _ => ThemeMode::System,
                        };
                        let origin = window.mouse_position();
                        FluentTheme::set_mode_with_ripple(m, origin, window, cx);
                        view_mode_sel.update(cx, |a, cx| {
                            a.settings_theme_open = false;
                            cx.notify();
                        });
                    }),
                ),
        )
        .child(
            card()
                .child(fluent_text("Accent color").style(TypeStyle::BodyStrong).size(15.0))
                .child(accent_row),
        )
        .child(
            card()
                .child(fluent_text("Window backdrop material").style(TypeStyle::BodyStrong).size(15.0))
                .child(
                    combo_box(
                        "settings-backdrop",
                        ["None (Solid)", "Mica", "Mica Alt", "Acrylic"],
                    )
                    .width(220.0)
                    .selected(Some(backdrop_idx))
                    .open(app.settings_backdrop_open)
                    .on_toggle(move |open, _, cx| {
                        view_bd.update(cx, |a, cx| {
                            a.settings_backdrop_open = open;
                            if open {
                                a.settings_theme_open = false;
                            }
                            cx.notify();
                        });
                    })
                    .on_select(move |i, window, cx| {
                        let bd = Backdrop::from_index(i);
                        FluentTheme::set_backdrop(bd, window, cx);
                        crate::state::save_backdrop(bd);
                        view_bd_sel.update(cx, |a, cx| {
                            a.settings_backdrop_open = false;
                            cx.notify();
                        });
                    }),
                ),
        )
        .child(
            card()
                .child(fluent_text("Navigation & motion").style(TypeStyle::BodyStrong).size(15.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(20.0))
                        .child(
                            checkbox("settings-top-nav", "Top navigation")
                                .checked(top_nav)
                                .on_change(move |v, _, cx| {
                                    view_top.update(cx, |a, cx| {
                                        a.nav_mode = if v {
                                            NavPaneMode::Top
                                        } else {
                                            NavPaneMode::Auto
                                        };
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            checkbox("settings-compact-nav", "Compact left pane")
                                .checked(compact_nav)
                                .on_change(move |v, _, cx| {
                                    view_compact.update(cx, |a, cx| {
                                        a.nav_mode = if v {
                                            NavPaneMode::Compact
                                        } else {
                                            NavPaneMode::Auto
                                        };
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            checkbox("settings-anim", "Enable Fluent motion")
                                .checked(theme.animations_enabled)
                                .on_change(move |v, _, cx| {
                                    FluentTheme::set_animations_enabled(v, cx);
                                    view_anim.update(cx, |_, cx| cx.notify());
                                }),
                        ),
                ),
        )
        .child(
            card()
                .child(fluent_text("About").style(TypeStyle::BodyStrong).size(15.0))
                .child(
                    fluent_text(
                        "This gallery showcases the Fluent Design controls in the fluent-gpui-components crate.",
                    )
                    .size(13.0)
                    .secondary(),
                ),
        )
        .into_any_element()
}
