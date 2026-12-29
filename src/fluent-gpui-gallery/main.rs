#![windows_subsystem = "windows"]

mod gallery_assets;
mod gallery_pages;
mod pages;
mod state;
#[cfg(all(test, windows))]
mod visual_tests;

use fluent_gpui_components::{
    ActiveFluentTheme, AnimatedIconSource, ButtonStyle, FluentAnimator, FluentTheme, NavItem,
    NavKind, NavPaneMode, NavigationView, ThemeMode, UI_FONT_FAMILY, anim_key, auto_suggest_box,
    button, nav_transition, navigation_view, scroll_viewer, theme_ripple_overlay, title_bar,
};
use gpui::{
    App, AppContext, Bounds, Context, ElementId, Focusable, IntoElement, ParentElement, Render,
    Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};

use crate::gallery_pages::ENTRIES;
use crate::state::GalleryApp;

const GALLERY_NAV_ID: &str = "gallery-nav";

impl Render for GalleryApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        FluentTheme::sync_window_appearance(window, cx);
        let theme = cx.fluent_theme().clone();
        let bg = theme.window_bg();

        // Build NavigationView item list respecting expanded categories
        let nav_items: Vec<NavItem> = ENTRIES
            .iter()
            .enumerate()
            .map(|(idx, entry)| {
                let is_cat = gallery_pages::is_category(entry.page);
                let visible = match entry.category {
                    Some(cat) => self.expanded_groups.contains(&cat),
                    None => true,
                };
                NavItem {
                    id: idx,
                    kind: entry.kind,
                    icon: entry.icon.map(Into::into),
                    label: entry.label.unwrap_or("").into(),
                    expanded: is_cat && self.expanded_groups.contains(&entry.page),
                    has_children: is_cat,
                    visible,
                }
            })
            .collect();

        // Live control search suggestions
        let search = auto_suggest_box("gallery-search", self.search_input.clone());
        let query = search.query_text(cx);
        let suggestions = gallery_pages::search(&query);
        let view_pick = cx.entity().clone();
        let search = search
            .placeholder("Search controls")
            .suggestions(suggestions)
            .on_pick(move |picked, _, cx| {
                if let Some(target) = gallery_pages::find(picked.as_ref()) {
                    view_pick.update(cx, |a, cx| {
                        a.search_input.update(cx, |s, cx| s.clear(cx));
                        a.navigate(target, cx);
                    });
                }
            });

        let view_back = cx.entity().clone();
        let search_focus = self.search_input.read(cx).focus_handle(cx);
        let view_theme = cx.entity().clone();
        let view_nav = cx.entity().clone();
        let view_grp = cx.entity().clone();

        let next_mode = if theme.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        let theme_toggle_btn = button("tb-theme-toggle", "")
            .animated_icon(AnimatedIconSource::Theme)
            .icon_checked(!theme.is_dark())
            .style(ButtonStyle::Subtle)
            .dim_when_window_inactive(true)
            .on_click(move |window, cx| {
                let origin = window.mouse_position();
                if FluentTheme::set_mode_with_ripple(next_mode, origin, window, cx) {
                    view_theme.update(cx, |_, cx| cx.notify());
                }
            });

        let tb = title_bar("gallery-titlebar", "Fluent GPUI Gallery")
            .subtitle("WinUI 3 Pure Rust")
            .tall(true)
            .show_back(!self.history.is_empty())
            .trailing(theme_toggle_btn)
            .on_back(move |_, cx| {
                view_back.update(cx, |a, cx| a.go_back(cx));
            })
            .on_pane_toggle(|window, cx| NavigationView::toggle_pane(GALLERY_NAV_ID, window, cx))
            .show_pane_toggle(self.nav_mode != NavPaneMode::Top);

        let transition_kind = nav_transition(
            self.prev_page as i32,
            self.page as i32,
            self.nav_mode == NavPaneMode::Top,
        );
        let page_frame_key = anim_key(&ElementId::Name("gallery-page-frame".into()));
        let frame_sample = FluentAnimator::step_frame(
            page_frame_key,
            self.page as u64 + 1,
            transition_kind,
            self.nav_is_back,
            window,
            cx,
        );

        // SettingsPageExample uses the same entrance easing with a 50px offset
        // instead of the Gallery frame's standard 140px.
        let mut incoming = frame_sample.incoming;
        if self.page == gallery_pages::Page::SettingsControls
            && transition_kind == fluent_gpui_components::NavTransitionKind::Entrance
        {
            incoming.ty *= 50.0 / 140.0;
        }
        let page_content = scroll_viewer(("page-scroll", self.page as usize))
            .px(36.0)
            .py(28.0)
            .child(
                div()
                    .relative()
                    .left(px(incoming.tx))
                    .top(px(incoming.ty))
                    .opacity(incoming.opacity)
                    .child(pages::render_page(self, window, cx)),
            );

        let shell = navigation_view(GALLERY_NAV_ID, nav_items, self.page as usize)
            .mode(self.nav_mode)
            .show_settings(false)
            .pane_width(276.0)
            .window_title_bar(true)
            .search(search)
            .on_search_open(move |window, cx| window.focus(&search_focus, cx))
            .content(page_content)
            .on_select(move |idx, _, cx| {
                if let Some(entry) = ENTRIES.get(idx) {
                    if entry.kind != NavKind::Separator {
                        view_nav.update(cx, |a, cx| a.navigate(entry.page, cx));
                    }
                }
            })
            .on_toggle_group(move |idx, _, cx| {
                if let Some(entry) = ENTRIES.get(idx) {
                    view_grp.update(cx, |a, cx| a.toggle_group(entry.page, cx));
                }
            });

        #[cfg(test)]
        let shell = shell.handle(self.nav_probe.clone());
        div()
            .relative()
            .size_full()
            .bg(bg)
            .font_family(UI_FONT_FAMILY)
            .text_color(theme.colors.text_primary)
            .flex()
            .flex_col()
            .child(tb)
            .child(div().flex_1().w_full().overflow_hidden().child(shell))
            .child(theme_ripple_overlay())
    }
}

fn init_gallery(cx: &mut App) {
    fluent_gpui_components::init(cx);
    // Match XAML's grayscale antialiasing in the Gallery and its recordings.
    // Applications embedding the component library retain their own policy.
    #[cfg(target_os = "windows")]
    cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        init_gallery(cx);
        // Give controls (e.g. text inputs) first refusal before moving between tab stops.
        cx.observe_keystrokes(|event, window, cx| {
            let key = &event.keystroke;
            let m = &key.modifiers;
            if key.key == "tab" && !(m.control || m.alt || m.platform || m.function) {
                if m.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            }
        })
        .detach();
        let initial_backdrop = crate::state::load_saved_backdrop().clamp_supported();
        let bounds = Bounds::centered(None, size(px(1160.0), px(780.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: initial_backdrop.to_gpui(),
            titlebar: Some(TitlebarOptions {
                title: Some("Fluent GPUI Gallery".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(480.0), px(540.0))),
            ..Default::default()
        };

        let _ = cx.open_window(options, |window, cx| {
            FluentTheme::sync_window_appearance(window, cx);
            FluentTheme::set_backdrop_initial(initial_backdrop, window, cx);
            let app = cx.new(GalleryApp::new);
            let app_for_obs = app.clone();
            window
                .observe_window_appearance(move |window, cx| {
                    FluentTheme::sync_window_appearance(window, cx);
                    app_for_obs.update(cx, |_, cx| cx.notify());
                })
                .detach();
            app
        });
        cx.activate(true);
    });
}
