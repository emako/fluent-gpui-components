mod animated_icon;
pub mod basic;
pub(crate) mod camera;
pub mod collections;
pub mod datetime_layout;
pub mod home_settings;
pub(crate) mod ink;
mod maps;
pub mod media_menus;
pub mod nav_status_text_win;
mod panels;
pub(crate) mod player;
pub mod segmented;
pub mod settings_controls;
pub(crate) mod toolkit;
pub(crate) mod views;

use gpui::{AnyElement, Context, Window};

use crate::gallery_pages::{self, Page};
use crate::state::GalleryApp;

pub fn render_page(
    app: &GalleryApp,
    window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    if gallery_pages::is_category(app.page) {
        return home_settings::render_category(app, app.page, window, cx);
    }

    match app.page {
        Page::Home | Page::Sep => home_settings::render_home(app, window, cx),
        Page::Settings => home_settings::render_settings(app, window, cx),

        // Basic input
        Page::AnimatedIcon => animated_icon::render(),
        Page::IconSources => media_menus::render_icon_sources(window, cx),
        Page::Button => basic::render_button(app, window, cx),
        Page::Split => basic::render_split(app, window, cx),
        Page::ToggleSplit => basic::render_toggle_split(app, window, cx),
        Page::Checkbox => basic::render_checkbox(app, window, cx),
        Page::ColorPicker => basic::render_color_picker(app, window, cx),
        Page::ToolkitColorPicker => toolkit::extras::colors(app, cx),
        Page::RangeSelector => toolkit::extras::ranges(app, cx),
        Page::DeveloperTools => toolkit::extras::developer(app, cx),
        Page::ParallaxView => toolkit::extras::parallax(app, cx),
        Page::TileLayouts => toolkit::extras::tiles(app, cx),
        Page::Combo => basic::render_combo(app, window, cx),
        Page::Radio => basic::render_radio(app, window, cx),
        Page::RadioButtons => basic::render_radio_buttons(app, window, cx),
        Page::Rating => basic::render_rating(app, window, cx),
        Page::Segmented => segmented::render_segmented(app, window, cx),
        Page::Slider => basic::render_slider(app, window, cx),
        Page::Thumb => toolkit::extras::winui::grip(app, cx),
        Page::AppBar => toolkit::extras::winui::bar(app, cx),
        Page::AppBarButtons => toolkit::extras::winui::commands(app, cx),
        Page::Hub => toolkit::extras::winui::library(app, cx),
        Page::ItemsControl => toolkit::extras::winui::collection(app, cx),
        Page::OverlayPresenter => toolkit::extras::winui::material(app, cx),
        Page::Toggle => basic::render_toggle(app, window, cx),

        // Collections
        Page::Flipview => collections::render_flipview(app, window, cx),
        Page::Gridview => collections::render_gridview(app, window, cx),
        Page::ItemsView => collections::render_items_view(app, window, cx),
        Page::Selection => views::render_selection(app, cx),
        Page::Listview => collections::render_listview(app, window, cx),
        Page::Listbox => collections::render_listbox(app, window, cx),
        Page::PullRefresh => collections::render_pull_refresh(app, window, cx),
        Page::Details => collections::render_details(app, window, cx),
        Page::DetailsPane => collections::render_details_pane(app, window, cx),
        Page::Table => collections::render_table(app, window, cx),
        Page::TreeView => collections::render_tree_view(app, window, cx),
        Page::SemanticZoom => views::render_zoom(app, cx),

        // Date & time
        Page::Calendar => datetime_layout::render_calendar(app, window, cx),
        Page::DatePicker => datetime_layout::render_date_picker(app, window, cx),
        Page::TimePicker => datetime_layout::render_time_picker(app, window, cx),
        Page::Looping => datetime_layout::render_looping(app, window, cx),

        // Layout & scrolling
        Page::Expander => datetime_layout::render_expander(app, window, cx),
        Page::Panels => panels::render(app, cx),
        Page::ContentHosts => toolkit::extras::winui::content(app, cx),
        Page::Presenters => toolkit::extras::surfaces::presenters(app, cx),
        Page::Parts => toolkit::extras::surfaces::parts(app, cx),
        Page::SwapChain => toolkit::extras::surfaces::frames(app, window, cx),
        Page::LayoutTransformControl => toolkit::transform(app, cx),
        Page::SwitchPresenter => toolkit::presenter(app, cx),
        Page::CameraPreview => camera::render(window, cx),
        Page::HeaderedControls => toolkit::headers(app, cx),
        Page::FlowLayouts => toolkit::layouts(app, cx),
        Page::RichSuggestBox => toolkit::mentions(app, cx),
        Page::RadialGauge => toolkit::gauge(app, cx),
        Page::TabbedCommandBar => toolkit::tabs(app, cx),
        Page::ImageCropper => toolkit::cropper(app, window, cx),
        Page::Sizers => panels::render_sizers(app, cx),
        Page::SettingsControls => settings_controls::render_settings_controls(app, cx),
        Page::SplitView => datetime_layout::render_split_view(app, window, cx),
        Page::Pager => datetime_layout::render_pager(app, window, cx),
        Page::ScrollBar => datetime_layout::render_scroll_bar(app, window, cx),
        Page::ScrollView => datetime_layout::render_scroll_view(app, cx),

        // Media & motion
        Page::Image => media_menus::render_image(app, window, cx),
        Page::Ink => ink::render(app),
        Page::Map => maps::render(app, cx),
        Page::Player => player::render(app),
        Page::PersonPicture => media_menus::render_person_picture(app, window, cx),
        Page::Motion => media_menus::render_motion(app, window, cx),

        // Menus, dialogs & flyouts
        Page::Commandbar => media_menus::render_commandbar(app, window, cx),
        Page::CommandFlyout => media_menus::render_command_flyout(app, cx),
        Page::Menus => media_menus::render_menus(app, window, cx),
        Page::Dialog => media_menus::render_dialog(app, window, cx),
        Page::TaskDialog => media_menus::render_task_dialog(app, window, cx),
        Page::TeachingTip => media_menus::render_teaching_tip(app, window, cx),

        // Navigation
        Page::Breadcrumb => nav_status_text_win::render_breadcrumb(app, window, cx),
        Page::Frame => views::render_frame(app, cx),
        Page::NavigationView => nav_status_text_win::render_nav_view(app, window, cx),
        Page::SelectorBar => nav_status_text_win::render_selector_bar(app, window, cx),
        Page::Pivot => views::render_pivot(app, cx),
        Page::Tabview => nav_status_text_win::render_tabview(app, window, cx),

        // Status & info
        Page::Badge => nav_status_text_win::render_badge(app, window, cx),
        Page::Infobar => nav_status_text_win::render_infobar(app, window, cx),
        Page::Progress => nav_status_text_win::render_progress(app, window, cx),
        Page::Tooltip => nav_status_text_win::render_tooltip(app, window, cx),

        // Text
        Page::Autosuggest => nav_status_text_win::render_autosuggest(app, window, cx),
        Page::TokenizingTextBox => toolkit::tokens(app, cx),
        Page::Numberbox => nav_status_text_win::render_numberbox(app, window, cx),
        Page::Typography => nav_status_text_win::render_typography(app, window, cx),
        Page::TextFlow => nav_status_text_win::render_text_flow(window, cx),
        Page::Textbox => nav_status_text_win::render_textbox(app, window, cx),

        // Windowing & system
        Page::TitleBar => nav_status_text_win::render_title_bar(app, window, cx),
        Page::Materials => nav_status_text_win::render_materials(app, window, cx),
        Page::DragDrop => nav_status_text_win::render_drag_drop(app, window, cx),

        _ => home_settings::render_home(app, window, cx),
    }
}
