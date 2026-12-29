use std::collections::HashSet;

use fluent_gpui_components::{
    Backdrop, CalendarDate, CheckState, ClockTime, ConnectedKind, DialogResult, DropOperation,
    NavPaneMode, NavTransitionKind, ReducedMotionOverride, SortDir, SplitViewDisplayMode,
    SplitViewPlacement, TaskDialogHandle, TextInputEvent, TextInputState, ThemeTransitionKind,
    TreeNode, prop_mask, rgb_bytes,
};
use gpui::{AppContext, Context, Entity, Hsla, Subscription};

use crate::gallery_pages::Page;

/// Single source of truth for the entire interactive gallery application.
pub struct GalleryApp {
    pub page: Page,
    pub prev_page: Page,
    pub nav_is_back: bool,
    pub history: Vec<Page>,
    pub nav_mode: NavPaneMode,
    #[cfg(test)]
    pub nav_probe: fluent_gpui_components::NavigationViewHandle,
    #[cfg(test)]
    pub tip_probe: fluent_gpui_components::TemplateSettingsHandle<
        fluent_gpui_components::ToolTipTemplateSettings,
    >,
    pub settings_theme_open: bool,
    pub settings_backdrop_open: bool,
    pub segmented: crate::pages::segmented::SegmentedDemo,
    pub settings_demo: crate::pages::settings_controls::SettingsDemo,
    pub toolkit: crate::pages::toolkit::ToolkitDemo,
    pub expanded_groups: HashSet<Page>,
    pub search_input: Entity<TextInputState>,
    pub _subscriptions: Vec<Subscription>,

    // Basic input
    pub btn_clicks: i32,
    pub toggle_btn_checked: bool,
    pub repeat_clicks: i32,
    pub dropdown_open: bool,
    pub dropdown_choice: String,
    pub split_swatch_idx: usize,
    pub split_flyout_open: bool,
    pub split_clicks: i32,
    pub toggle_split_on: bool,
    pub toggle_split_mode: usize,
    pub toggle_split_open: bool,
    pub checkbox_basic: bool,
    pub checkbox_tri: CheckState,
    pub picker_color: Hsla,
    pub combo_color_open: bool,
    pub combo_color_selected: Option<usize>,
    pub combo_font_open: bool,
    pub combo_font_selected: Option<usize>,
    pub combo_edit_open: bool,
    pub combo_edit_selected: Option<usize>,
    pub combo_edit_input: Entity<TextInputState>,
    pub combo_edit_submitted: String,
    pub radio_single: usize,
    pub radio_group: usize,
    pub rating_val: f64,
    pub slider_basic: f32,
    pub slider_step: f32,
    pub slider_tick: f32,
    pub slider_vert: f32,
    pub slider_lo: f32,
    pub slider_hi: f32,
    pub switch_wifi: bool,
    pub switch_bt: bool,

    // Collections
    pub flip_idx: usize,
    pub grid_sel: Option<usize>,
    pub items_invoked: Option<usize>,
    pub listview_sel: Option<usize>,
    pub listview_multi_indices: Vec<usize>,
    pub listview_custom_sel: Option<usize>,
    pub listbox_sel: Option<usize>,
    pub listbox_custom_sel: Option<usize>,
    pub refresh_count: usize,
    pub refresh_busy: bool,
    pub table: fluent_gpui_components::TableViewHandle,
    pub details_sort_col: usize,
    pub details_sort_dir: SortDir,
    pub details_order: [usize; 4],
    pub details_widths: [f32; 4],
    pub details_file: usize,
    pub details_open: bool,
    pub details_overlay: bool,
    pub tree_nodes: Vec<TreeNode>,
    pub tree_sel: Option<Vec<usize>>,
    pub tree_invoke: Option<usize>,
    pub tree_multi_nodes: Vec<TreeNode>,

    // Date & time
    pub calendar_date: Option<CalendarDate>,
    pub calendar_multi: HashSet<CalendarDate>,
    pub date_picker_date: Option<CalendarDate>,
    pub time_picker_12: ClockTime,
    pub time_picker_24: ClockTime,
    pub looping_idx: usize,

    // Layout & scrolling (1:1 port of vendor/fluxent gallery_model.c)
    pub exp_open: bool,
    pub panel_narrow: bool,
    pub panel_clicks: usize,
    pub split_width: f32,
    pub preview_height: f32,
    pub split_view_open: bool,
    pub split_view_mode: SplitViewDisplayMode,
    pub split_view_mode_open: bool,
    pub split_view_placement: SplitViewPlacement,
    pub split_view_open_len: f32,
    pub split_view_compact_len: f32,
    pub split_view_nav: Option<usize>,
    pub pager_page: usize,
    pub document_scroll: fluent_gpui_components::ScrollPresenter,
    pub scroll_h: f64,
    pub scroll_v: f64,

    // Media & motion (1:1 port of vendor/fluxent gallery_decl pages/media + pages/shell/motion.c)
    pub pp_badge: i32,
    pub pp_group: bool,
    pub imp_mask: u32,
    pub imp_step: usize,
    pub theme_kind: ThemeTransitionKind,
    pub motion_items: Vec<i32>,
    pub motion_item_next: i32,
    pub frame_kind: NavTransitionKind,
    pub frame_page: usize,
    pub frame_back: bool,
    pub conn_kind: ConnectedKind,
    pub conn_detail: bool,
    pub reduced_override: ReducedMotionOverride,

    // Menus, dialogs & flyouts (1:1 port of vendor/fluxent gallery_model.c)
    pub cmd_last: Option<usize>,
    pub flyout_action: Option<&'static str>,
    pub flyout_expanded: bool,
    pub editor_menu: fluent_gpui_components::FlyoutHandle,
    pub cmd_open: bool,
    pub save_enabled: bool,
    pub save_count: usize,
    pub cmd_fav: bool,
    pub cmd_bold: bool,
    pub menu_choice: usize,
    pub menu_repeats: i32,
    pub dialog_open: bool,
    pub dialog_result: Option<DialogResult>,
    pub review_dialog: fluent_gpui_components::ContentDialogHandle,
    pub review_checked: bool,
    pub review_feedback: String,
    pub review_result: Option<DialogResult>,
    pub task_dlg_last_result: String,
    pub task_dlg_progress_handle: Option<TaskDialogHandle>,
    pub task_dlg_progress_val: f32,
    pub task_dlg_modal_open: bool,
    pub task_dlg_modal_icon: usize,
    pub task_dlg_modal_progress: usize,
    pub tip_open: bool,
    pub tip_actions: i32,
    pub tip_close_reason: i32,

    // Navigation (1:1 port of vendor/fluxent gallery_model.c)
    pub breadcrumb_click: Option<usize>,
    pub nav_demo_sel: usize,
    pub nav_demo_mode: usize,
    pub nav_demo_mode_open: bool,
    pub nav_demo_hide_settings: bool,
    pub nav_demo_hide_header: bool,
    pub nav_demo_search: Entity<TextInputState>,
    pub selector_idx: usize,
    pub pivot_idx: usize,
    pub sample_frame: std::cell::RefCell<fluent_gpui_components::Frame<&'static str, &'static str>>,
    pub directory_zoom: fluent_gpui_components::SemanticZoomHandle,
    pub map: fluent_gpui_components::MapControlHandle,
    pub map_place: Option<gpui::SharedString>,
    pub media: fluent_gpui_components::MediaPlayerHandle,
    pub ink: fluent_gpui_components::InkPresenter,
    pub palette_item: fluent_gpui_components::CurrentItem,
    pub palette_reversed: bool,
    pub palette_opacity: f64,
    pub directory_scroll: fluent_gpui_components::ScrollPresenter,
    pub tab_ids: Vec<usize>,
    pub tab_sel: usize,
    pub next_tab_id: usize,

    // Status & info (1:1 port of vendor/fluxent gallery_model.c)
    pub badge_value: i32,
    pub infobar_open: [bool; 4],
    pub progress_val: f32,
    pub progress_indet: bool,

    // Text (1:1 port of vendor/fluxent gallery_model.c)
    pub suggest_input: Entity<TextInputState>,
    pub token_input: Entity<TextInputState>,
    pub tags: Vec<gpui::SharedString>,
    pub suggest_query: Option<String>,
    pub quantity: f64,
    pub notes_input: Entity<TextInputState>,
    pub textbox_input: Entity<TextInputState>,
    pub proofing_input: Entity<TextInputState>,
    pub preview_candidates: bool,
    pub terms: fluent_gpui_components::TextDictionary,
    pub password_input: Entity<TextInputState>,

    // Windowing & system (1:1 port of vendor/fluxent gallery_model.c)
    pub tb_back_clicks: i32,
    pub tb_pane_clicks: i32,
    pub dd_hover: bool,
    pub dd_files: bool,
    pub dd_drop: Option<String>,
    pub dd_done: Option<DropOperation>,
    pub dd_exe: String,
}

/// Path to `%LOCALAPPDATA%\fluxent-gallery.ini` matching `settings_path` in `gallery_model.c:12-15`.
fn backdrop_settings_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    if base.is_empty() {
        return None;
    }
    let mut path = std::path::PathBuf::from(base);
    path.push("fluxent-gallery.ini");
    Some(path)
}

/// Loads the persisted backdrop choice (`gallery_backdrop_load` in `gallery_model.c:17-25`).
pub fn load_saved_backdrop() -> Backdrop {
    let Some(path) = backdrop_settings_path() else {
        return Backdrop::Mica;
    };
    let Ok(contents) = std::fs::read_to_string(path) else {
        return Backdrop::Mica;
    };
    for line in contents.lines() {
        if let Some(val) = line.trim().strip_prefix("backdrop=") {
            if let Ok(idx) = val.trim().parse::<usize>() {
                if idx <= 3 {
                    return Backdrop::from_index(idx);
                }
            }
        }
    }
    Backdrop::Mica
}

/// Persists the backdrop choice (`gallery_backdrop_apply` in `gallery_model.c:27-34`).
pub fn save_backdrop(backdrop: Backdrop) {
    if let Some(path) = backdrop_settings_path() {
        let _ = std::fs::write(path, format!("backdrop={}\n", backdrop.index()));
    }
}

impl GalleryApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut expanded_groups = HashSet::new();
        expanded_groups.insert(Page::CatBasic);

        let search_input = cx.new(|cx| TextInputState::new("", cx));
        let suggest_input = cx.new(|cx| TextInputState::new("", cx));
        let notes_input = cx.new(|cx| {
            TextInputState::new(
                "上海 · Fluent Design\nSelect a line or press Enter to add another.",
                cx,
            )
        });
        let textbox_input = cx.new(|cx| TextInputState::new("", cx));
        let proofing_input = cx.new(|cx| TextInputState::new("Hello wrold", cx));
        let terms = fluent_gpui_components::TextDictionary::new([
            "Hello", "world", "Fluent", "Design", "Gallery", "Windows", "Rust", "GPUI",
        ]);
        notes_input.update(cx, |s, cx| {
            s.select(5, 13, cx);
            s.format_selection(fluent_gpui_components::TextFormat::default().bold(), cx);
            s.clear_undo_redo_history();
            s.collapse_selection_to_cursor(cx);
        });
        let password_input = cx.new(|cx| TextInputState::new("", cx));
        let combo_edit_input = cx.new(|cx| TextInputState::new("", cx));
        let nav_demo_search = cx.new(|cx| TextInputState::new("", cx));

        let subscriptions = vec![
            cx.subscribe(
                &search_input,
                |this, input, event: &TextInputEvent, cx| match event {
                    TextInputEvent::Changed(_) => cx.notify(),
                    TextInputEvent::Submit(query) => {
                        if let Some(target) = crate::gallery_pages::find(query) {
                            input.update(cx, |s, cx| s.clear(cx));
                            this.navigate(target, cx);
                        }
                    }
                },
            ),
            cx.subscribe(&suggest_input, |this, _, event: &TextInputEvent, cx| {
                if let TextInputEvent::Submit(text) = event {
                    this.suggest_query = Some(text.clone());
                }
                cx.notify();
            }),
            cx.subscribe(&textbox_input, |_, _, _: &TextInputEvent, cx| cx.notify()),
            cx.subscribe(&password_input, |_, _, _: &TextInputEvent, cx| cx.notify()),
            cx.subscribe(&combo_edit_input, |_, _, _: &TextInputEvent, cx| {
                cx.notify()
            }),
            cx.subscribe(&nav_demo_search, |this, _, event: &TextInputEvent, cx| {
                if let TextInputEvent::Submit(text) = event {
                    if text.eq_ignore_ascii_case("Documents") {
                        this.nav_demo_sel = 2;
                    } else if text.eq_ignore_ascii_case("Favorites") {
                        this.nav_demo_sel = 3;
                    }
                }
                cx.notify();
            }),
        ];

        let tree_nodes = vec![
            TreeNode::new("Documents")
                .icon("Folder")
                .expanded(true)
                .children(vec![
                    TreeNode::new("Proposal.docx"),
                    TreeNode::new("Budget.xlsx"),
                ]),
            TreeNode::new("Pictures")
                .icon("Pictures")
                .expanded(false)
                .children(vec![
                    TreeNode::new("Vacation"),
                    TreeNode::new("Screenshots"),
                ]),
            TreeNode::new("Music").icon("MusicNote"),
        ];

        let tree_multi_nodes = vec![
            TreeNode::new("Work Documents")
                .icon("Folder")
                .expanded(true)
                .children(vec![
                    TreeNode::new("XYZ Functional Spec").checked(true),
                    TreeNode::new("Feature Schedule"),
                    TreeNode::new("Overall Project Plan"),
                ]),
            TreeNode::new("Personal Documents")
                .icon("Folder")
                .expanded(false)
                .children(vec![
                    TreeNode::new("Home Remodel").expanded(true).children(vec![
                        TreeNode::new("Contractor Contact Info"),
                        TreeNode::new("Paint Color Scheme"),
                        TreeNode::new("Flooring Woodgrain Type"),
                    ]),
                    TreeNode::new("Tax Returns"),
                ]),
        ];

        Self {
            page: Page::Home,
            prev_page: Page::Home,
            nav_is_back: false,
            history: Vec::new(),
            nav_mode: NavPaneMode::Auto,
            #[cfg(test)]
            nav_probe: Default::default(),
            #[cfg(test)]
            tip_probe: Default::default(),
            settings_theme_open: false,
            settings_backdrop_open: false,
            segmented: Default::default(),
            settings_demo: Default::default(),
            toolkit: crate::pages::toolkit::ToolkitDemo::new(cx),
            expanded_groups,
            search_input,
            _subscriptions: subscriptions,

            btn_clicks: 0,
            toggle_btn_checked: false,
            repeat_clicks: 0,
            dropdown_open: false,
            dropdown_choice: "Send".into(),
            split_swatch_idx: 0,
            split_flyout_open: false,
            split_clicks: 0,
            toggle_split_on: true,
            toggle_split_mode: 0,
            toggle_split_open: false,
            checkbox_basic: true,
            checkbox_tri: CheckState::Indeterminate,
            picker_color: rgb_bytes(0, 95, 184),
            combo_color_open: false,
            combo_color_selected: Some(0),
            combo_font_open: false,
            combo_font_selected: Some(0),
            combo_edit_open: false,
            combo_edit_selected: None,
            combo_edit_input,
            combo_edit_submitted: String::new(),
            radio_single: 0,
            radio_group: 1,
            rating_val: -1.0,
            slider_basic: 50.0,
            slider_step: 800.0,
            slider_tick: 40.0,
            slider_vert: 40.0,
            slider_lo: 30.0,
            slider_hi: 70.0,
            switch_wifi: true,
            switch_bt: false,

            flip_idx: 0,
            grid_sel: None,
            items_invoked: None,
            listview_sel: None,
            listview_multi_indices: Vec::new(),
            listview_custom_sel: Some(0),
            listbox_sel: Some(0),
            listbox_custom_sel: Some(1),
            refresh_count: 0,
            refresh_busy: false,
            table: Default::default(),
            details_sort_col: 0,
            details_file: 2,
            details_open: true,
            details_overlay: false,
            details_sort_dir: SortDir::Ascending,
            details_order: [0, 1, 2, 3],
            details_widths: [260.0, 200.0, 160.0, 120.0],
            tree_nodes,
            tree_sel: None,
            tree_invoke: None,
            tree_multi_nodes,

            calendar_date: Some(CalendarDate::new(2026, 10, 14)),
            calendar_multi: HashSet::new(),
            date_picker_date: Some(CalendarDate::new(2026, 10, 12)),
            time_picker_12: ClockTime::new(14, 30),
            time_picker_24: ClockTime::new(9, 0),
            looping_idx: 3,

            exp_open: false,
            panel_narrow: false,
            panel_clicks: 0,
            split_width: 164.,
            preview_height: 110.,
            split_view_open: true,
            split_view_mode: SplitViewDisplayMode::Inline,
            split_view_mode_open: false,
            split_view_placement: SplitViewPlacement::Left,
            split_view_open_len: 256.0,
            split_view_compact_len: 48.0,
            split_view_nav: None,
            pager_page: 0,
            document_scroll: Default::default(),
            scroll_h: 0.0,
            scroll_v: 200.0,

            pp_badge: 0,
            pp_group: false,
            imp_mask: prop_mask::ALL,
            imp_step: 0,
            theme_kind: ThemeTransitionKind::Entrance,
            motion_items: vec![1, 2, 3],
            motion_item_next: 4,
            frame_kind: NavTransitionKind::SlideRight,
            frame_page: 0,
            frame_back: false,
            conn_kind: ConnectedKind::Gravity,
            conn_detail: false,
            reduced_override: ReducedMotionOverride::System,

            cmd_last: None,
            flyout_action: None,
            flyout_expanded: false,
            editor_menu: Default::default(),
            cmd_open: false,
            save_enabled: true,
            save_count: 0,
            cmd_fav: false,
            cmd_bold: false,
            menu_choice: 0,
            menu_repeats: 0,
            dialog_open: false,
            dialog_result: None,
            review_dialog: Default::default(),
            review_checked: false,
            review_feedback: String::new(),
            review_result: None,
            task_dlg_last_result: "(none yet)".into(),
            task_dlg_progress_handle: None,
            task_dlg_progress_val: 0.35,
            task_dlg_modal_open: false,
            task_dlg_modal_icon: 1,
            task_dlg_modal_progress: 0,
            tip_open: false,
            tip_actions: 0,
            tip_close_reason: -1,

            breadcrumb_click: None,
            nav_demo_sel: 1,  // GALLERY_NAV_DEMO_HOME ("Home")
            nav_demo_mode: 0, // LeftCompact
            nav_demo_mode_open: false,
            nav_demo_hide_settings: false,
            nav_demo_hide_header: false,
            nav_demo_search,
            selector_idx: 0,
            pivot_idx: 0,
            sample_frame: std::cell::RefCell::new(fluent_gpui_components::Frame::new(
                "editor",
                "Release notes",
            )),
            directory_zoom: Default::default(),
            map: Default::default(),
            map_place: None,
            media: crate::pages::player::sample(),
            ink: crate::pages::ink::sample(),
            palette_item: fluent_gpui_components::CurrentItem::from_key("lake"),
            palette_reversed: false,
            palette_opacity: 90.,
            directory_scroll: Default::default(),
            tab_ids: vec![1, 2, 3],
            tab_sel: 0,
            next_tab_id: 4,

            badge_value: 5,
            infobar_open: [true; 4],
            progress_val: 60.0,
            progress_indet: false,

            suggest_input,
            token_input: cx.new(|cx| TextInputState::new("", cx)),
            tags: vec!["Account".into(), "Add friend".into()],
            suggest_query: None,
            quantity: 1.0,
            notes_input,
            textbox_input,
            proofing_input,
            preview_candidates: false,
            terms,
            password_input,

            tb_back_clicks: 0,
            tb_pane_clicks: 0,
            dd_hover: false,
            dd_files: false,
            dd_drop: None,
            dd_done: None,
            dd_exe: std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    pub fn navigate(&mut self, next: Page, cx: &mut Context<Self>) {
        if next != self.page {
            self.prev_page = self.page;
            self.nav_is_back = false;
            self.history.push(self.page);
            self.page = next;
            if let Some(cat) = crate::gallery_pages::ENTRIES[next as usize].category {
                self.expanded_groups.insert(cat);
            }
            cx.notify();
        }
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.history.pop() {
            self.prev_page = self.page;
            self.nav_is_back = true;
            self.page = prev;
            cx.notify();
        }
    }

    pub fn toggle_group(&mut self, group: Page, cx: &mut Context<Self>) {
        if !self.expanded_groups.remove(&group) {
            self.expanded_groups.insert(group);
        }
        self.navigate(group, cx);
    }
}
