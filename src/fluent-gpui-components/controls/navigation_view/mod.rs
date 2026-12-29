mod handle;
type NavTemplate = Rc<dyn Fn(&NavItem) -> AnyElement>;
use crate::controls::callbacks::{UiEvent, UiPair};
use gpui::Refineable;
pub use handle::{
    NavigationContainer, NavigationViewHandle, NavigationViewOverflowLabelMode, ShoulderNavigation,
};
type NavContainerStyle = Rc<dyn Fn(&NavItem) -> gpui::StyleRefinement>;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Div, Edges, ElementId, FocusHandle, FontWeight,
    Global, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    Pixels, RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    anchored, canvas, deferred, div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder, px, quad,
};

use crate::controls::animated_icon::AnimatedIconSource;
use crate::controls::interaction::{focus_ring_overlay, measure_text_w, up_down_chevron_canvas};
use crate::controls::primitives::{
    POPUP_FLYOUT_OFFSET_DIP, PopupAnimStyle, PopupPlacement, anchor_bounds_tracker,
    compute_popup_position, hairline_px, inner_border_surface_layer, step_popup_open_progress,
};
use crate::controls::scroll_viewer::scroll_viewer;
use crate::controls::split_view::{
    SplitViewDisplayMode, SplitViewGeometry, SplitViewPlacement, compute_split_geometry,
};
use crate::icon::font_icon;
use crate::motion::{
    ANIM_FAST_SECS, Easing, FluentAnimator, NavIndicatorAnchor, NavIndicatorFrame,
    NavIndicatorPlace, anim_key, cubic_bezier, lerp_color,
};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics, rgba_bytes};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// Reserved selection ID for the built-in Settings footer item (`FLUX_NAV_SETTINGS`).
pub const NAV_SETTINGS_ID: usize = usize::MAX;

// Exact WinUI 3 / `vendor/fluxent` NavigationView geometry & timing constants
// (`flux_control_draw.h:226-251`, `flux_adv_record.c:13-30`, `flux_nav_view.c:33-53`,
//  `flux_nav_chrome.c:18-23`, `flux_nav_top.c:16-26`).
const NAV_PANE_EXPANDED_W: f32 = 320.0;
const NAV_PANE_COMPACT_W: f32 = 48.0;
const NAV_PANE_SHADOW_W: f32 = 9.0;
const NAV_ITEM_H: f32 = 36.0;
const NAV_ITEM_GAP: f32 = 4.0;
const NAV_PANE_PAD_X: f32 = 4.0;
const NAV_GRID_MARGIN_Y: f32 = 4.0;
const NAV_SEP_H: f32 = 8.0;
const NAV_SEP_TOP_W: f32 = 8.0;
const NAV_SEP_TOP_LINE_H: f32 = 24.0;
const NAV_HEADER_H: f32 = 40.0;
const NAV_HEADER_PAD: f32 = 16.0;
const NAV_ICON_BOX: f32 = 40.0;
const NAV_ICON_GLYPH: f32 = 16.0;
const NAV_ICON_COLLAPSED: f32 = 8.0;
const NAV_LEFT_TEXT_LEAD: f32 = 4.0;
const NAV_CHILD_INDENT: f32 = 31.0;
const NAV_INDICATOR_W: f32 = 3.0;
const NAV_INDICATOR_H: f32 = 16.0;
const NAV_INDICATOR_R: f32 = 1.5;
const NAV_TOP_H: f32 = 48.0;
const NAV_TOP_IND_W: f32 = 16.0;
const NAV_TOP_IND_H: f32 = 3.0;
const NAV_TOP_MORE_W: f32 = 40.0;
const NAV_TOP_ICON_ONLY_W: f32 = 40.0;
const NAV_TOP_GRID_PAD: f32 = 4.0;
const NAV_TOP_SEARCH_MIN_W: f32 = 216.0;
const NAV_TOGGLE_W: f32 = 40.0;
const NAV_TOGGLE_H: f32 = 36.0;
const NAV_TOGGLE_ROW_H: f32 = 40.0;
const NAV_BACK_W: f32 = 40.0;
const NAV_BACK_H: f32 = 36.0;
const NAV_BACK_ROW_H: f32 = 40.0;
const NAV_BACK_MARGIN_TOP: f32 = 6.0;
const NAV_TOGGLE_TOP: f32 = 6.0;
const NAV_TOGGLE_PAD_X: f32 = 4.0;
const NAV_TITLE_X: f32 = 44.0;
const NAV_MIN_HEADER_X: f32 = -24.0;
const NAV_MIN_HEADER_Y: f32 = 44.0;
const NAV_LEFT_SEARCH_MARGIN: f32 = 12.0;
const NAV_LEFT_SEARCH_MIN_H: f32 = 40.0;
const NAV_OVF_ROW_H: f32 = 36.0;
const NAV_FLY_CORNER: f32 = 8.0;
const NAV_FLY_MIN_W: f32 = 140.0;
const NAV_FLY_MAX_W: f32 = 360.0;
const NAV_FLY_MAX_H: f32 = 420.0;

// SplitView's ClosedCompactLeft <-> OpenInlineLeft transitions use the same duration.
const NAV_PANE_ANIM_SECS: f64 = 0.200;
const NAV_OVERLAY_OPEN_SECS: f64 = 0.350;
const NAV_OVERLAY_CLOSE_SECS: f64 = 0.120;
const NAV_EXPAND_SECS: f64 = 0.200;
const NAV_HEADER_IN_SECS: f64 = 0.200;
const NAV_HEADER_OUT_SECS: f64 = 0.100;
const NAV_ADAPT_COMPACT_W: f32 = 641.0;
const NAV_ADAPT_EXPANDED_W: f32 = 1008.0;

/// Navigation item kind matching `oxent::NavKind` / `XtkNavItemKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavKind {
    #[default]
    Item,
    Child,
    Separator,
    Header,
    Footer,
    FooterHeader,
}

/// Navigation pane mode matching `oxent::NavPaneMode` / `FluxNavPaneDisplayMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavPaneMode {
    #[default]
    Auto,
    Left,
    Compact,
    Minimal,
    Top,
}

/// Resolved runtime display mode matching `FluxNavDisplayMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDisplayMode {
    Expanded,
    Compact,
    Minimal,
    Top,
}

impl NavDisplayMode {
    fn left_geometry(
        self,
        open: bool,
        progress: f32,
        pane_w: f32,
        compact_w: f32,
        root_w: f32,
    ) -> SplitViewGeometry {
        let mode = match self {
            Self::Expanded => SplitViewDisplayMode::CompactInline,
            Self::Compact => SplitViewDisplayMode::CompactOverlay,
            Self::Minimal => SplitViewDisplayMode::Overlay,
            Self::Top => unreachable!("top navigation has no left pane"),
        };
        let animating = if open { progress < 1.0 } else { progress > 0.0 };
        compute_split_geometry(
            mode,
            SplitViewPlacement::Left,
            open,
            animating,
            open,
            progress,
            pane_w,
            compact_w,
            if root_w > 0.0 { root_w } else { pane_w },
        )
    }

    #[inline]
    fn is_overlay(self) -> bool {
        matches!(self, NavDisplayMode::Compact | NavDisplayMode::Minimal)
    }

    #[inline]
    fn mode_tag(self) -> u8 {
        match self {
            NavDisplayMode::Expanded => 0,
            NavDisplayMode::Compact => 1,
            NavDisplayMode::Minimal => 2,
            NavDisplayMode::Top => 3,
        }
    }
}

/// Descriptor for one item in `NavigationView`.
#[derive(Clone, Debug)]
pub struct NavItem {
    pub id: usize,
    pub kind: NavKind,
    pub icon: Option<SharedString>,
    pub label: SharedString,
    pub expanded: bool,
    pub has_children: bool,
    pub visible: bool,
}

impl NavItem {
    pub fn item(id: usize, icon: Option<&str>, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Item,
            icon: icon.map(SharedString::from),
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn child(id: usize, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Child,
            icon: None,
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn separator(id: usize) -> Self {
        Self {
            id,
            kind: NavKind::Separator,
            icon: None,
            label: SharedString::default(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn header(id: usize, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Header,
            icon: None,
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn footer(id: usize, icon: Option<&str>, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Footer,
            icon: icon.map(SharedString::from),
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn footer_header(id: usize, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::FooterHeader,
            icon: None,
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }
}

/// Exact `nav_ease_lead` (`flux_nav_view.c:55-58`).
#[inline]
pub(crate) fn nav_ease_lead(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 / 3.0 {
        1.0
    } else {
        cubic_bezier(t * 3.0, 0.9, 0.1, 1.0, 0.2)
    }
}

#[inline]
fn nav_header_ease_in(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.5 {
        0.0
    } else {
        cubic_bezier((t - 0.5) * 2.0, 0.0, 0.35, 0.15, 1.0)
    }
}

#[inline]
fn nav_inline_ease(t: f32) -> f32 {
    cubic_bezier(t.clamp(0.0, 1.0), 0.0, 0.35, 0.15, 1.0)
}

#[inline]
fn nav_overlay_ease(t: f32) -> f32 {
    cubic_bezier(t.clamp(0.0, 1.0), 0.1, 0.9, 0.2, 1.0)
}

#[derive(Clone, Debug, Default)]
struct NavTween {
    current: f32,
    start: f32,
    target: f32,
    start_time: f64,
    duration: f64,
    active: bool,
}

impl NavTween {
    fn snap(&mut self, v: f32) {
        self.current = v;
        self.start = v;
        self.target = v;
        self.active = false;
    }

    fn to(&mut self, target: f32, duration: f64, now: f64, animate: bool) {
        if !animate || duration <= 0.0 {
            self.snap(target);
            return;
        }
        if (target - self.target).abs() < 0.005 {
            return;
        }
        self.start = self.current;
        self.target = target;
        self.start_time = now;
        self.duration = duration;
        self.active = (self.start - self.target).abs() > 0.005;
        if !self.active {
            self.current = target;
        }
    }

    fn tick(&mut self, now: f64, ease: fn(f32) -> f32) -> bool {
        if !self.active {
            return false;
        }
        let t = if self.duration > 0.0 {
            ((now - self.start_time) / self.duration) as f32
        } else {
            1.0
        };
        if t >= 1.0 {
            self.current = self.target;
            self.active = false;
            return false;
        }
        self.current = self.start + (self.target - self.start) * ease(t.max(0.0));
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavFlyoutOwner {
    None,
    Overflow,
    Group(usize),
}

struct NavViewState {
    allow_close: Option<std::rc::Weak<dyn Fn() -> bool>>,
    previous_open: Option<bool>,
    initialized: bool,
    requested_mode: NavPaneMode,
    display_mode: NavDisplayMode,
    root_w: f32,
    pane_open: bool,
    pane_force_closed: bool,
    pane_progress: NavTween,
    header_opacity: NavTween,
    labels_visible: bool,
    expand_tweens: HashMap<usize, NavTween>,
    local_expanded: HashMap<usize, bool>,
    flyout_owner: NavFlyoutOwner,
    top_promoted: Option<usize>,
    content_overlay_h: f32,
    focused_item: Option<usize>,
    keyboard_focus: bool,
    focus_handle: FocusHandle,
}

impl NavViewState {
    fn new(cx: &mut App) -> Self {
        Self {
            initialized: false,
            allow_close: None,
            previous_open: None,
            requested_mode: NavPaneMode::Left,
            display_mode: NavDisplayMode::Expanded,
            root_w: 0.0,
            pane_open: true,
            pane_force_closed: false,
            pane_progress: NavTween::default(),
            header_opacity: NavTween::default(),
            labels_visible: true,
            expand_tweens: HashMap::new(),
            local_expanded: HashMap::new(),
            flyout_owner: NavFlyoutOwner::None,
            top_promoted: None,
            content_overlay_h: 0.0,
            focused_item: None,
            keyboard_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }

    #[cfg(test)]
    fn resolve_mode(requested: NavPaneMode, width: f32) -> NavDisplayMode {
        Self::resolve(requested, width, NAV_ADAPT_COMPACT_W, NAV_ADAPT_EXPANDED_W)
    }
    fn resolve(requested: NavPaneMode, width: f32, compact: f32, expanded: f32) -> NavDisplayMode {
        match requested {
            NavPaneMode::Left => NavDisplayMode::Expanded,
            NavPaneMode::Compact => NavDisplayMode::Compact,
            NavPaneMode::Minimal => NavDisplayMode::Minimal,
            NavPaneMode::Top => NavDisplayMode::Top,
            NavPaneMode::Auto => {
                if width > 0.0 && width < compact {
                    NavDisplayMode::Minimal
                } else if width > 0.0 && width < expanded {
                    NavDisplayMode::Compact
                } else {
                    NavDisplayMode::Expanded
                }
            }
        }
    }

    fn set_pane_open(&mut self, open: bool, now: f64, animate: bool) {
        if !open
            && self.pane_open
            && self
                .allow_close
                .as_ref()
                .and_then(|f| f.upgrade())
                .is_some_and(|f| !f())
        {
            return;
        }
        if self.pane_open == open {
            return;
        }
        self.flyout_owner = NavFlyoutOwner::None;
        self.pane_open = open;
        let dur = if self.display_mode.is_overlay() {
            if open {
                NAV_OVERLAY_OPEN_SECS
            } else {
                NAV_OVERLAY_CLOSE_SECS
            }
        } else {
            NAV_PANE_ANIM_SECS
        };
        self.pane_progress
            .to(if open { 1.0 } else { 0.0 }, dur, now, animate);
        self.sync_labels_visible(now, animate);
    }

    fn closed_compact(&self) -> bool {
        !self.pane_open
            && matches!(
                self.display_mode,
                NavDisplayMode::Expanded | NavDisplayMode::Compact
            )
    }

    fn sync_labels_visible(&mut self, now: f64, animate: bool) {
        let next = if self.display_mode == NavDisplayMode::Top {
            true
        } else {
            !self.closed_compact()
        };
        if next != self.labels_visible {
            self.labels_visible = next;
            if self.pane_progress.active {
                self.header_opacity.to(
                    if next { 1.0 } else { 0.0 },
                    if next {
                        NAV_HEADER_IN_SECS
                    } else {
                        NAV_HEADER_OUT_SECS
                    },
                    now,
                    animate,
                );
            } else {
                self.header_opacity.snap(if next { 1.0 } else { 0.0 });
            }
        }
    }
}

#[derive(Default)]
struct NavViewStore {
    states: HashMap<u64, NavViewState>,
}

impl Global for NavViewStore {}

impl NavViewStore {
    fn toggle_pane(key: u64, window: &mut Window, cx: &mut App) {
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let focus = Self::with_state(key, cx, |st| {
            if !st.initialized || st.display_mode == NavDisplayMode::Top {
                return None;
            }
            st.keyboard_focus = false;
            st.set_pane_open(!st.pane_open, now, animate);
            st.pane_force_closed = !st.pane_open;
            Some(st.focus_handle.clone())
        });
        if let Some(focus) = focus {
            window.focus(&focus, cx);
            FluentAnimator::schedule_frame(window, cx);
        }
    }

    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut NavViewState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = NavViewState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

/// WinUI 3 `NavigationView` ported 1:1 from `vendor/fluxent`.
#[derive(IntoElement)]
pub struct NavigationView {
    template_observer: Option<crate::TemplateSettingsHandle<NavigationViewTemplateSettings>>,
    handle: Option<NavigationViewHandle>,
    settings: NavItem,
    toggle_style: Option<gpui::StyleRefinement>,
    item_style: Option<NavContainerStyle>,
    overflow_label: NavigationViewOverflowLabelMode,
    shoulder: ShoulderNavigation,
    events: crate::controls::pane::PaneEvents,
    pane_visible: bool,
    show_toggle: bool,
    pane_open: Option<bool>,
    compact_width: f32,
    thresholds: (f32, f32),
    pane_footer: Option<AnyElement>,
    pane_custom: Option<AnyElement>,
    selection_follows_focus: bool,
    nonselect: std::collections::HashSet<usize>,
    item_invoked: Option<IndexCallback>,
    selection_changed: Option<UiPair<usize, usize>>,
    display_changed: Option<UiEvent<NavDisplayMode>>,
    pane_changed: Option<UiEvent<bool>>,
    expanding: Option<IndexCallback>,
    collapsed: Option<IndexCallback>,
    badges: HashMap<usize, i32>,
    template: Option<NavTemplate>,
    id: ElementId,
    items: Vec<NavItem>,
    selected: usize,
    mode: NavPaneMode,
    pane_width: f32,
    pane_title: Option<SharedString>,
    window_title_bar: bool,
    title_bar_auto_padding: bool,
    show_settings: bool,
    show_back: bool,
    back_enabled: bool,
    always_show_header: bool,
    pane_header_slot: Option<AnyElement>,
    page_header_slot: Option<AnyElement>,
    content_overlay_slot: Option<AnyElement>,
    search_slot: Option<AnyElement>,
    content: Option<AnyElement>,
    on_select: Option<IndexCallback>,
    on_toggle_group: Option<IndexCallback>,
    on_back: Option<ClickCallback>,
    on_search_open: Option<ClickCallback>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavigationViewTemplateSettings {
    pub top_padding: f32,
    pub overflow_button_visible: bool,
    pub pane_toggle_button_visible: bool,
    pub back_button_visible: bool,
    pub top_pane_visible: bool,
    pub left_pane_visible: bool,
    pub single_selection_follows_focus: bool,
    pub pane_toggle_button_width: f32,
    pub smaller_pane_toggle_button_width: f32,
    pub open_pane_length: f32,
}
impl NavigationView {
    fn publish_template_settings(
        &self,
        mode: NavDisplayMode,
        back: bool,
        overflow: bool,
        w: &mut Window,
    ) {
        let Some(settings) = &self.template_observer else {
            return;
        };
        let left = self.pane_visible && mode != NavDisplayMode::Top;
        settings.publish(
            anim_key(&self.id),
            NavigationViewTemplateSettings {
                top_padding: if self.title_bar_auto_padding
                    && !self.window_title_bar
                    && self.pane_visible
                {
                    crate::system_caption_height(w)
                } else {
                    0.
                },
                overflow_button_visible: overflow,
                pane_toggle_button_visible: left && self.show_toggle,
                back_button_visible: back,
                top_pane_visible: self.pane_visible && mode == NavDisplayMode::Top,
                left_pane_visible: left,
                single_selection_follows_focus: self.selection_follows_focus,
                pane_toggle_button_width: NAV_TOGGLE_W,
                smaller_pane_toggle_button_width: self.compact_width.min(NAV_TOGGLE_W),
                open_pane_length: self.pane_width,
            },
            w,
        )
    }

    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<NavigationViewTemplateSettings>,
    ) -> Self {
        self.template_observer = Some(handle);
        self
    }

    pub fn new(id: impl Into<ElementId>, items: Vec<NavItem>, selected: usize) -> Self {
        Self {
            template_observer: None,
            id: id.into(),
            items,
            selected,
            mode: NavPaneMode::Auto,
            events: Default::default(),
            handle: None,
            settings: NavItem::footer(NAV_SETTINGS_ID, Some("Settings"), "Settings"),
            toggle_style: None,
            item_style: None,
            overflow_label: Default::default(),
            shoulder: Default::default(),
            pane_visible: true,
            show_toggle: true,
            pane_open: None,
            compact_width: NAV_PANE_COMPACT_W,
            thresholds: (NAV_ADAPT_COMPACT_W, NAV_ADAPT_EXPANDED_W),
            pane_footer: None,
            pane_custom: None,
            selection_follows_focus: false,
            nonselect: Default::default(),
            item_invoked: None,
            selection_changed: None,
            display_changed: None,
            pane_changed: None,
            expanding: None,
            collapsed: None,
            badges: HashMap::new(),
            template: None,
            pane_width: NAV_PANE_EXPANDED_W,
            pane_title: None,
            window_title_bar: false,
            title_bar_auto_padding: false,
            show_settings: true,
            show_back: false,
            back_enabled: false,
            always_show_header: true,
            pane_header_slot: None,
            page_header_slot: None,
            content_overlay_slot: None,
            search_slot: None,
            content: None,
            on_select: None,
            on_toggle_group: None,
            on_back: None,
            on_search_open: None,
        }
    }

    /// Return false to reject a user-initiated close.
    pub fn before_pane_closing(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.events.allow_close = Some(Rc::new(f));
        self
    }
    pub fn on_pane_opening(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.opening = Some(Rc::new(f));
        self
    }
    pub fn on_pane_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.opened = Some(Rc::new(f));
        self
    }
    pub fn on_pane_closing(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.closing = Some(Rc::new(f));
        self
    }
    pub fn on_pane_closed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.closed = Some(Rc::new(f));
        self
    }
    pub fn pane_open(mut self, value: bool) -> Self {
        self.pane_open = Some(value);
        self
    }
    pub fn handle(mut self, handle: NavigationViewHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn settings_item(mut self, mut item: NavItem) -> Self {
        item.id = NAV_SETTINGS_ID;
        item.kind = NavKind::Footer;
        self.settings = item;
        self
    }
    pub fn pane_toggle_button_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.toggle_style = Some(style);
        self
    }
    pub fn menu_item_container_style(self, style: gpui::StyleRefinement) -> Self {
        self.menu_item_container_style_selector(move |_| style.clone())
    }
    pub fn menu_item_container_style_selector(
        mut self,
        f: impl Fn(&NavItem) -> gpui::StyleRefinement + 'static,
    ) -> Self {
        self.item_style = Some(Rc::new(f));
        self
    }
    pub fn overflow_label_mode(mut self, mode: NavigationViewOverflowLabelMode) -> Self {
        self.overflow_label = mode;
        self
    }
    pub fn shoulder_navigation_enabled(mut self, mode: ShoulderNavigation) -> Self {
        self.shoulder = mode;
        self
    }
    pub fn pane_visible(mut self, value: bool) -> Self {
        self.pane_visible = value;
        self
    }
    pub fn pane_toggle_button_visible(mut self, value: bool) -> Self {
        self.show_toggle = value;
        self
    }
    pub fn compact_mode_threshold_width(mut self, v: f32) -> Self {
        self.thresholds.0 = v.max(0.);
        self
    }
    pub fn expanded_mode_threshold_width(mut self, v: f32) -> Self {
        self.thresholds.1 = v.max(0.);
        self
    }
    pub fn compact_pane_length(mut self, v: f32) -> Self {
        self.compact_width = v.max(0.);
        self
    }
    pub fn display_mode_at(&self, width: f32) -> NavDisplayMode {
        NavViewState::resolve(
            self.mode,
            width,
            self.thresholds.0,
            self.thresholds.1.max(self.thresholds.0),
        )
    }
    pub fn pane_footer(mut self, el: impl IntoElement) -> Self {
        self.pane_footer = Some(el.into_any_element());
        self
    }
    pub fn pane_custom_content(mut self, el: impl IntoElement) -> Self {
        self.pane_custom = Some(el.into_any_element());
        self
    }
    pub fn selection_follows_focus(mut self, enabled: bool) -> Self {
        self.selection_follows_focus = enabled;
        self
    }
    pub fn selects_on_invoked(mut self, id: usize, select: bool) -> Self {
        if select {
            self.nonselect.remove(&id);
        } else {
            self.nonselect.insert(id);
        }
        self
    }
    pub fn item_info_badge(mut self, id: usize, count: i32) -> Self {
        self.badges.insert(id, count);
        self
    }
    pub fn menu_item_template<E: IntoElement>(
        mut self,
        f: impl Fn(&NavItem) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |item| f(item).into_any_element()));
        self
    }
    pub fn on_item_invoked(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.item_invoked = Some(Rc::new(f));
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.selection_changed = Some(Rc::new(f));
        self
    }
    pub fn on_pane_open_changed(
        mut self,
        f: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.pane_changed = Some(Rc::new(f));
        self
    }
    pub fn on_display_mode_changed(
        mut self,
        f: impl Fn(NavDisplayMode, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.display_changed = Some(Rc::new(f));
        self
    }
    pub fn on_expanding(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.expanding = Some(Rc::new(f));
        self
    }
    pub fn on_collapsed(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.collapsed = Some(Rc::new(f));
        self
    }
    pub fn mode(mut self, mode: NavPaneMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn pane_width(mut self, width: f32) -> Self {
        self.pane_width = width;
        self
    }

    pub fn pane_title(mut self, title: impl Into<SharedString>) -> Self {
        self.pane_title = Some(title.into());
        self
    }

    pub fn title_bar_auto_padding_enabled(mut self, enabled: bool) -> Self {
        self.title_bar_auto_padding = enabled;
        self
    }
    pub fn window_title_bar(mut self, integrated: bool) -> Self {
        self.window_title_bar = integrated;
        self
    }

    /// Toggle the pane of a rendered navigation view from an external title bar.
    /// This preserves the configured display mode and does nothing in top navigation.
    pub fn toggle_pane(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) {
        NavViewStore::toggle_pane(anim_key(&id.into()), window, cx);
    }

    pub fn show_settings(mut self, show: bool) -> Self {
        self.show_settings = show;
        self
    }

    pub fn show_back(mut self, show: bool) -> Self {
        self.show_back = show;
        self
    }

    pub fn back_enabled(mut self, enabled: bool) -> Self {
        self.back_enabled = enabled;
        self
    }

    pub fn always_show_header(mut self, always: bool) -> Self {
        self.always_show_header = always;
        self
    }

    pub fn pane_header(mut self, el: impl IntoElement) -> Self {
        self.pane_header_slot = Some(el.into_any_element());
        self
    }

    pub fn page_header(mut self, el: impl IntoElement) -> Self {
        self.page_header_slot = Some(el.into_any_element());
        self
    }

    pub fn content_overlay(mut self, el: impl IntoElement) -> Self {
        self.content_overlay_slot = Some(el.into_any_element());
        self
    }

    pub fn search(mut self, slot: impl IntoElement) -> Self {
        self.search_slot = Some(slot.into_any_element());
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_toggle_group(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle_group = Some(Rc::new(f));
        self
    }

    pub fn on_back(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_back = Some(Rc::new(f));
        self
    }

    /// Called when the search icon opens the pane. Focus the search input here.
    pub fn on_search_open(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_search_open = Some(Rc::new(f));
        self
    }
}

fn nav_indicator_rect(row: Bounds<Pixels>, place: NavIndicatorPlace, depth: u8) -> Bounds<Pixels> {
    let rx = f32::from(row.origin.x);
    let ry = f32::from(row.origin.y);
    let rw = f32::from(row.size.width);
    let rh = f32::from(row.size.height);
    if place == NavIndicatorPlace::Top {
        let x = rx + (rw - NAV_TOP_IND_W) * 0.5;
        let y = ry + rh - 6.0 - NAV_TOP_IND_H;
        return Bounds::from_corners(
            point(px(x), px(y)),
            point(px(x + NAV_TOP_IND_W), px(y + NAV_TOP_IND_H)),
        );
    }
    let x = rx + depth as f32 * NAV_CHILD_INDENT;
    let y = ry + (rh - NAV_INDICATOR_H) * 0.5;
    Bounds::from_corners(
        point(px(x), px(y)),
        point(px(x + NAV_INDICATOR_W), px(y + NAV_INDICATOR_H)),
    )
}

fn paint_nav_indicator_pill(
    pill: Bounds<Pixels>,
    frame: NavIndicatorFrame,
    accent: Hsla,
    window: &mut Window,
) {
    if !frame.visible || frame.scale <= 0.0 || frame.opacity <= 0.001 {
        return;
    }
    let px0 = f32::from(pill.origin.x);
    let py0 = f32::from(pill.origin.y);
    let pw = f32::from(pill.size.width);
    let ph = f32::from(pill.size.height);
    let (x, y, w, h) = if frame.horizontal {
        (px0 + frame.offset, py0, pw * frame.scale, ph)
    } else {
        (px0, py0 + frame.offset, pw, ph * frame.scale)
    };
    if w <= 0.01 || h <= 0.01 {
        return;
    }
    // GPUI rounds each quad edge independently (`round_half_toward_zero`). A 3px pill is
    // 4.5 device px at 150%, so the child indent (31px = 46.5 device px) shifts the phase
    // and the same logical width paints as 4px on a parent and 5px on a child. Snap the
    // size on its own, then hang it off the snapped origin.
    let Some((x, y, w, h)) = snap_nav_pill_bounds(x, y, w, h, window.scale_factor()) else {
        return;
    };
    let radius = (w * 0.5).min(h * 0.5).min(NAV_INDICATOR_R);
    let fill = accent.opacity(frame.opacity);
    let mut transparent = fill;
    transparent.a = 0.0;
    window.paint_quad(quad(
        Bounds::from_corners(point(px(x), px(y)), point(px(x + w), px(y + h))),
        Corners::all(px(radius)),
        fill,
        Edges::default(),
        transparent,
        BorderStyle::Solid,
    ));
}

/// Match GPUI `round_half_toward_zero(logical * scale_factor)`.
#[inline]
fn round_half_toward_zero(value: f32) -> f32 {
    (value.abs() - 0.5).ceil().copysign(value)
}

/// Logical pill rect whose GPUI-snapped edges have a device-pixel size that depends only
/// on `w` and `h`, not on where the pill sits. Returns `None` when either axis rounds
/// away to nothing (the tail of the cross-level scale animation).
fn snap_nav_pill_bounds(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scale: f32,
) -> Option<(f32, f32, f32, f32)> {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let left = round_half_toward_zero(x * scale);
    let top = round_half_toward_zero(y * scale);
    let width = round_half_toward_zero(w * scale);
    let height = round_half_toward_zero(h * scale);
    if width < 1.0 || height < 1.0 {
        return None;
    }
    Some((left / scale, top / scale, width / scale, height / scale))
}

#[inline(never)]
fn nav_indicator_layer(
    key: u64,
    item_id: usize,
    place: NavIndicatorPlace,
    depth: u8,
    accent: Hsla,
) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |bounds: Bounds<Pixels>, _window, cx| {
                    let pill = nav_indicator_rect(bounds, place, depth);
                    if f32::from(bounds.size.width) > 0.0 && f32::from(bounds.size.height) > 0.0 {
                        FluentAnimator::record_nav_indicator_anchor(
                            key,
                            NavIndicatorAnchor {
                                item_id,
                                place,
                                x: f32::from(pill.origin.x),
                                y: f32::from(pill.origin.y),
                                extent: if place == NavIndicatorPlace::Top {
                                    f32::from(pill.size.width)
                                } else {
                                    f32::from(pill.size.height)
                                },
                            },
                            cx,
                        );
                    }
                    pill
                },
                move |_bounds, pill, window, cx| {
                    let frame =
                        FluentAnimator::sample_nav_indicator_frame(key, item_id, place, window, cx);
                    paint_nav_indicator_pill(pill, frame, accent, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn resolve_effective_selected(
    items: &[NavItem],
    selected: usize,
    show_settings: bool,
    display_mode: NavDisplayMode,
    pane_open: bool,
    flyout_owner: NavFlyoutOwner,
    overflow_ids: &[usize],
) -> Option<usize> {
    if display_mode == NavDisplayMode::Minimal && !pane_open {
        return None;
    }
    if selected == NAV_SETTINGS_ID {
        return show_settings.then_some(NAV_SETTINGS_ID);
    }

    let is_top = display_mode == NavDisplayMode::Top;
    let closed_compact = !pane_open
        && matches!(
            display_mode,
            NavDisplayMode::Expanded | NavDisplayMode::Compact
        );

    let mut owning_parent: Option<(usize, bool)> = None;
    for item in items {
        if item.kind == NavKind::Item {
            owning_parent = if item.has_children {
                Some((item.id, item.expanded))
            } else {
                None
            };
        } else if item.kind != NavKind::Child {
            owning_parent = None;
        }

        if item.id == selected {
            if item.kind == NavKind::Child {
                let in_open_flyout = matches!(
                    (owning_parent, flyout_owner),
                    (Some((pid, _)), NavFlyoutOwner::Group(fid)) if pid == fid
                );
                if in_open_flyout {
                    return Some(item.id);
                }
                if is_top || closed_compact {
                    return owning_parent
                        .map(|(pid, _)| pid)
                        .filter(|pid| !overflow_ids.contains(pid));
                }
                if let Some((pid, expanded)) = owning_parent {
                    return Some(if expanded { item.id } else { pid });
                }
                return Some(item.id);
            }
            if is_top && overflow_ids.contains(&item.id) {
                return None;
            }
            if matches!(item.kind, NavKind::Item | NavKind::Footer) {
                return Some(item.id);
            }
            return None;
        }
    }
    None
}

fn measure_top_item_w(window: &Window, item: &NavItem) -> f32 {
    if item.kind == NavKind::Separator {
        return NAV_SEP_TOP_W;
    }
    let has_icon = item.icon.is_some();
    if has_icon && item.label.is_empty() {
        return NAV_TOP_ICON_ONLY_W;
    }
    let is_header = matches!(item.kind, NavKind::Header | NavKind::FooterHeader);
    let pad = if is_header { 0.0 } else { 4.0 };
    let mut w = pad * 2.0;
    if has_icon {
        w += 12.0 + NAV_ICON_GLYPH + 8.0;
    } else {
        w += 12.0;
    }
    let weight = if is_header {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };
    w += measure_text_w(window, item.label.as_ref(), 14.0, weight).ceil() + 12.0;
    if item.has_children {
        w += 40.0 + if has_icon { -16.0 } else { -12.0 };
    }
    w.max(36.0)
}

pub(super) fn compute_top_overflow(
    primary_indices: &[usize],
    widths: &[f32],
    avail: f32,
    selected_primary: Option<usize>,
) -> (Vec<usize>, Vec<usize>) {
    let total: f32 = widths.iter().sum();
    if avail <= 0.0 || total <= avail + 0.5 {
        return (primary_indices.to_vec(), Vec::new());
    }
    let budget = (avail - NAV_TOP_MORE_W).max(0.0);
    let mut visible = Vec::new();
    let mut overflow = Vec::new();
    let mut used = 0.0f32;

    let sel_w = selected_primary
        .and_then(|sp| primary_indices.iter().position(|&idx| idx == sp))
        .map(|p| widths[p])
        .unwrap_or(0.0);
    let mut remaining_for_others = (budget - sel_w).max(0.0);

    for (pos, &idx) in primary_indices.iter().enumerate() {
        if Some(idx) == selected_primary {
            visible.push(idx);
            used += widths[pos];
            continue;
        }
        let w = widths[pos];
        if visible.is_empty() && selected_primary.is_none() {
            visible.push(idx);
            used += w;
            remaining_for_others = (budget - used).max(0.0);
        } else if w <= remaining_for_others + 0.5 {
            visible.push(idx);
            remaining_for_others -= w;
        } else {
            overflow.push(idx);
        }
    }
    (visible, overflow)
}

struct NavFrameSnapshot {
    item_style: Option<NavContainerStyle>,
    pane_moving: bool,
    badges: HashMap<usize, i32>,
    template: Option<NavTemplate>,
    activate: Option<IndexCallback>,
    toggle: Option<IndexCallback>,
    move_selection: Option<IndexCallback>,
    following: bool,
    display_mode: NavDisplayMode,
    root_w: f32,
    pane_open: bool,
    pane_progress: f32,
    header_opacity: f32,
    labels_visible: bool,
    expand_values: HashMap<usize, (bool, f32)>,
    flyout_owner: NavFlyoutOwner,
    content_overlay_h: f32,
    focus_handle: FocusHandle,
    focused_item: Option<usize>,
    show_focus: bool,
}

#[inline(never)]
fn build_size_observer(key: u64) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let w = f32::from(bounds.size.width);
                    if w > 0.5 {
                        let changed = NavViewStore::with_state(key, cx, |st| {
                            if (st.root_w - w).abs() > 0.5 {
                                st.root_w = w;
                                true
                            } else {
                                false
                            }
                        });
                        if changed {
                            FluentAnimator::schedule_frame(window, cx);
                        }
                    }
                },
                |_bounds, _, _w, _cx| {},
            )
            .size_full(),
        )
        .into_any_element()
}

#[inline(never)]
fn build_back_or_close_btn(
    id_str: &str,
    key: u64,
    is_close: bool,
    back_enabled: bool,
    colors: &FluentThemeColors,
    on_back: Option<ClickCallback>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let btn_id = ElementId::Name(
        format!("{id_str}-{}", if is_close { "close-pane" } else { "back" }).into(),
    );
    let enabled = is_close || back_enabled;
    let fg = if enabled {
        colors.text_primary
    } else {
        colors.text_disabled
    };
    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;
    let mut btn = div()
        .id(btn_id)
        .w(px(NAV_BACK_W))
        .h(px(NAV_BACK_H))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0();
    if enabled {
        btn = AnimatedIconSource::Back
            .button(btn, fg, window, cx)
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                if is_close {
                    let now = FluentAnimator::global(cx).now();
                    let anim_on = FluentAnimator::global(cx).animations_enabled();
                    NavViewStore::with_state(key, cx, |st| {
                        st.pane_force_closed = true;
                        st.set_pane_open(false, now, anim_on);
                    });
                    FluentAnimator::schedule_frame(window, cx);
                } else if let Some(cb) = &on_back {
                    cb(window, cx);
                }
            });
    } else {
        btn = btn.child(AnimatedIconSource::Back.disabled(fg));
    }
    btn.into_any_element()
}

#[inline(never)]
fn build_content_grid(
    show_page_header: bool,
    is_minimal: bool,
    min_header_left: f32,
    page_hdr: Option<AnyElement>,
    body: Option<AnyElement>,
) -> AnyElement {
    let mut col = div().size_full().flex().flex_col().overflow_hidden();
    if show_page_header {
        if let Some(hdr) = page_hdr {
            let mut hdr_wrap = div().w_full().min_h(px(NAV_TOGGLE_H)).flex_shrink_0();
            if is_minimal {
                hdr_wrap = hdr_wrap.pl(px(min_header_left)).pt(px(NAV_MIN_HEADER_Y));
            }
            col = col.child(hdr_wrap.child(hdr));
        }
    }
    col.child(
        div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_hidden()
            .children(body),
    )
    .into_any_element()
}

fn nav_item_icon(
    button: Stateful<Div>,
    icon: &SharedString,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, AnyElement) {
    match icon.as_ref() {
        "Settings" | "settings" => AnimatedIconSource::Settings.bind(button, color, window, cx),
        "GlobalNavButton" => AnimatedIconSource::Menu.bind(button, color, window, cx),
        _ => (
            button,
            font_icon(icon.clone())
                .size(NAV_ICON_GLYPH)
                .color(color)
                .into_any_element(),
        ),
    }
}

fn track_chevron(button: Stateful<Div>, key: u64) -> Stateful<Div> {
    button
        .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
            FluentAnimator::set_pressed(key, true, w, cx)
        })
        .on_mouse_up(MouseButton::Left, move |_, w, cx| {
            FluentAnimator::set_pressed(key, false, w, cx)
        })
        .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
            FluentAnimator::set_pressed(key, false, w, cx)
        })
}

#[inline(never)]
fn render_top_primary_item(
    id_str: &str,
    key: u64,
    item: &NavItem,
    snap: &NavFrameSnapshot,
    colors: &FluentThemeColors,
    on_select: Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if item.kind == NavKind::Separator {
        return div()
            .w(px(NAV_SEP_TOP_W))
            .h(px(NAV_TOP_H))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(
                div()
                    .w(px(1.0))
                    .h(px(NAV_SEP_TOP_LINE_H))
                    .bg(colors.divider_stroke_default),
            )
            .into_any_element();
    }
    if item.kind == NavKind::Header {
        return div()
            .h(px(NAV_TOP_H))
            .px(px(12.0))
            .flex()
            .items_center()
            .flex_shrink_0()
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_secondary)
            .whitespace_nowrap()
            .child(item.label.clone())
            .into_any_element();
    }

    let item_id = item.id;
    let has_kids = item.has_children;
    let anchor_key = anim_key(&ElementId::Name(
        format!("{id_str}-top-anc-{item_id}").into(),
    ));
    let chev_key = anim_key(&ElementId::Name(
        format!("{id_str}-top-chev-{item_id}").into(),
    ));
    let fly_is_open = snap.flyout_owner == NavFlyoutOwner::Group(item_id);
    let chev_frame = if has_kids {
        FluentAnimator::step_up_down_chevron(chev_key, true, fly_is_open, window, cx)
    } else {
        0.0
    };
    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;

    let mut btn_inner = div()
        .id(ElementId::Name(format!("{id_str}-top-in-{item_id}").into()))
        .h(px(NAV_TOP_H - 4.0))
        .px(px(12.0))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .gap(px(8.0))
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg));

    if let Some(style) = &snap.item_style {
        btn_inner.style().refine(&style(item));
    }
    if let Some(icon) = &item.icon {
        let (button, glyph) = nav_item_icon(btn_inner, icon, colors.text_primary, window, cx);
        btn_inner = button.child(glyph);
    }
    if let Some(template) = &snap.template {
        btn_inner = btn_inner.child(template(item));
    } else if !item.label.is_empty() {
        btn_inner = btn_inner.child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_primary)
                .whitespace_nowrap()
                .child(item.label.clone()),
        );
    }
    if has_kids {
        btn_inner = track_chevron(btn_inner, chev_key).child(up_down_chevron_canvas(
            chev_frame,
            colors.text_secondary,
            16.0,
            16.0,
        ));
    }

    let fh = snap.focus_handle.clone();
    let mut slot = div()
        .id(ElementId::Name(format!("{id_str}-top-{item_id}").into()))
        .relative()
        .h(px(NAV_TOP_H))
        .px(px(4.0))
        .py(px(2.0))
        .flex()
        .items_center()
        .flex_shrink_0()
        .child(anchor_bounds_tracker(anchor_key))
        .child(btn_inner)
        .child(nav_indicator_layer(
            key,
            item_id,
            NavIndicatorPlace::Top,
            0,
            colors.accent_default,
        ))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            NavViewStore::with_state(key, cx, |st| {
                st.keyboard_focus = false;
                st.focused_item = Some(item_id);
            });
            window.focus(&fh, cx);
        })
        .on_click(move |_, window, cx| {
            if has_kids {
                toggle_navigation_group(key, item_id, false, true, &None, window, cx);
            } else {
                NavViewStore::with_state(key, cx, |st| {
                    st.flyout_owner = NavFlyoutOwner::None;
                });
                if let Some(cb) = &on_select {
                    cb(item_id, window, cx);
                }
            }
        });
    if snap.show_focus && snap.focused_item == Some(item_id) {
        slot = slot.child(focus_ring_overlay(
            metrics::CORNER_RADIUS,
            0.0,
            colors.focus_stroke_outer,
            colors.focus_stroke_inner,
        ));
    }
    slot.into_any_element()
}

#[inline(never)]
fn render_top_footer_item(
    id_str: &str,
    key: u64,
    item: &NavItem,
    snap: &NavFrameSnapshot,
    on_select: Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let colors = &cx.fluent_theme().colors;
    let text = colors.text_primary;
    let accent = colors.accent_default;
    if item.kind == NavKind::FooterHeader {
        return div()
            .h(px(NAV_TOP_H))
            .px(px(12.0))
            .flex()
            .items_center()
            .flex_shrink_0()
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_secondary)
            .whitespace_nowrap()
            .child(item.label.clone())
            .into_any_element();
    }
    let item_id = item.id;
    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;
    let mut btn_inner = div()
        .id(ElementId::Name(
            format!("{id_str}-top-ftin-{item_id}").into(),
        ))
        .h(px(NAV_TOP_H - 4.0))
        .px(px(12.0))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .gap(px(8.0))
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg));
    if let Some(style) = &snap.item_style {
        btn_inner.style().refine(&style(item));
    }
    if let Some(icon) = &item.icon {
        let (button, glyph) = nav_item_icon(btn_inner, icon, text, window, cx);
        btn_inner = button.child(glyph);
    }
    if let Some(template) = &snap.template {
        btn_inner = btn_inner.child(template(item));
    } else if !item.label.is_empty() {
        btn_inner = btn_inner.child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::NORMAL)
                .text_color(text)
                .whitespace_nowrap()
                .child(item.label.clone()),
        );
    }
    div()
        .id(ElementId::Name(format!("{id_str}-top-ft-{item_id}").into()))
        .relative()
        .h(px(NAV_TOP_H))
        .px(px(4.0))
        .py(px(2.0))
        .flex()
        .items_center()
        .flex_shrink_0()
        .child(btn_inner)
        .child(nav_indicator_layer(
            key,
            item_id,
            NavIndicatorPlace::Top,
            0,
            accent,
        ))
        .on_click(move |_, window, cx| {
            if let Some(cb) = &on_select {
                cb(item_id, window, cx);
            }
        })
        .into_any_element()
}

#[inline(never)]
fn render_top_flyout(
    id_str: &str,
    key: u64,
    selected: usize,
    flyout_owner: NavFlyoutOwner,
    more_anchor_key: u64,
    ovf_items: &[NavItem],
    children_map: &HashMap<usize, Vec<NavItem>>,
    colors: &FluentThemeColors,
    on_select: Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let flyout_anim_key = anim_key(&ElementId::Name(format!("{id_str}-top-fly-anim").into()));
    let (eased, _) = step_popup_open_progress(
        flyout_anim_key,
        flyout_owner != NavFlyoutOwner::None,
        PopupAnimStyle::Flyout,
        window,
        cx,
    )?;

    let (fly_items, anchor_key, placement): (Vec<NavItem>, u64, PopupPlacement) = match flyout_owner
    {
        NavFlyoutOwner::Overflow => (
            ovf_items.to_vec(),
            more_anchor_key,
            PopupPlacement::BottomEdgeRight,
        ),
        NavFlyoutOwner::Group(gid) => (
            children_map.get(&gid).cloned().unwrap_or_default(),
            anim_key(&ElementId::Name(format!("{id_str}-top-anc-{gid}").into())),
            PopupPlacement::BottomEdgeLeft,
        ),
        NavFlyoutOwner::None => return None,
    };
    if fly_items.is_empty() {
        return None;
    }

    let mut max_w = NAV_FLY_MIN_W;
    for fi in &fly_items {
        let tw = measure_text_w(window, fi.label.as_ref(), 14.0, FontWeight::NORMAL);
        let icon_w = if fi.icon.is_some() { 44.0 } else { 16.0 };
        max_w = max_w.max((icon_w + tw + 34.0).ceil());
    }
    let popup_w = max_w.min(NAV_FLY_MAX_W);
    let popup_h = (fly_items.len() as f32 * NAV_OVF_ROW_H + 6.0).min(NAV_FLY_MAX_H);
    let anchor = FluentAnimator::anchor_bounds(anchor_key, cx).unwrap_or_else(|| {
        Bounds::from_corners(point(px(0.0), px(0.0)), point(px(40.0), px(NAV_TOP_H)))
    });
    let pos = compute_popup_position(anchor, popup_w, popup_h, placement, window.viewport_size());
    let slide_y = -POPUP_FLYOUT_OFFSET_DIP * (1.0 - eased);
    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;

    let mut fly_col = div().w_full().py(px(3.0)).flex().flex_col();
    for fi in fly_items {
        let fid = fi.id;
        let is_sel_f = selected == fid;
        let cb = on_select.clone();
        let mut frow = div()
            .id(ElementId::Name(format!("{id_str}-top-fly-it-{fid}").into()))
            .relative()
            .w_full()
            .h(px(NAV_OVF_ROW_H))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .bg(if is_sel_f {
                hover_bg
            } else {
                gpui::transparent_black()
            })
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                NavViewStore::with_state(key, cx, |st| {
                    st.flyout_owner = NavFlyoutOwner::None;
                    st.top_promoted = Some(fid);
                });
                if let Some(cb) = &cb {
                    cb(fid, window, cx);
                }
                window.refresh();
            });
        if is_sel_f {
            frow = frow.child(
                div()
                    .absolute()
                    .left(px(4.0))
                    .top(px((NAV_OVF_ROW_H - 24.0) * 0.5))
                    .w(px(2.0))
                    .h(px(24.0))
                    .bg(colors.accent_default),
            );
        }
        if let Some(icon) = fi.icon {
            frow = frow.child(
                font_icon(icon)
                    .size(NAV_ICON_GLYPH)
                    .color(colors.text_primary),
            );
        }
        frow = frow.child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_primary)
                .whitespace_nowrap()
                .child(fi.label),
        );
        fly_col = fly_col.child(frow);
    }

    let shell = div()
        .id(ElementId::Name(format!("{id_str}-top-fly-shell").into()))
        .occlude()
        .relative()
        .top(px(slide_y))
        .w(px(popup_w))
        .max_h(px(NAV_FLY_MAX_H))
        .rounded(px(NAV_FLY_CORNER))
        .overflow_hidden()
        .opacity(eased)
        .shadow_lg()
        .child(inner_border_surface_layer(
            colors.flyout_background,
            colors.flyout_border,
            Corners::all(px(NAV_FLY_CORNER)),
            Edges::all(true),
        ))
        .child(fly_col)
        .on_mouse_down_out(move |_, window, cx| {
            NavViewStore::with_state(key, cx, |st| {
                st.flyout_owner = NavFlyoutOwner::None;
            });
            window.refresh();
        });

    Some(
        deferred(
            anchored()
                .position(point(px(pos.x), px(pos.y)))
                .snap_to_window_with_margin(px(8.0))
                .child(shell),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

#[inline(never)]
fn render_top_mode(
    view: NavigationView,
    id_str: &str,
    key: u64,
    snap: &NavFrameSnapshot,
    children_map: &HashMap<usize, Vec<NavItem>>,
    colors: &FluentThemeColors,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let show_back = view.show_back && !view.window_title_bar;
    let top_back_w = if show_back { NAV_BACK_W } else { 0.0 };
    let primary_items: Vec<usize> = view
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| {
            it.visible
                && matches!(
                    it.kind,
                    NavKind::Item | NavKind::Separator | NavKind::Header
                )
        })
        .map(|(i, _)| i)
        .collect();
    let footer_items_idx: Vec<usize> = view
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.visible && matches!(it.kind, NavKind::Footer | NavKind::FooterHeader))
        .map(|(i, _)| i)
        .collect();

    let primary_widths: Vec<f32> = primary_items
        .iter()
        .map(|&i| measure_top_item_w(window, &view.items[i]))
        .collect();
    let footer_w: f32 = footer_items_idx
        .iter()
        .map(|&i| measure_top_item_w(window, &view.items[i]))
        .sum::<f32>()
        + if view.show_settings {
            NAV_TOP_ICON_ONLY_W
        } else {
            0.0
        };
    let pane_hdr_est_w = if view.pane_header_slot.is_some() {
        64.0
    } else {
        0.0
    };
    let search_est_w = if view.search_slot.is_some() {
        NAV_TOP_SEARCH_MIN_W + 8.0
    } else {
        0.0
    };
    let avail_primary = if snap.root_w > 0.0 {
        (snap.root_w
            - 2.0 * NAV_TOP_GRID_PAD
            - top_back_w
            - pane_hdr_est_w
            - search_est_w
            - footer_w)
            .max(60.0)
    } else {
        f32::INFINITY
    };

    let selected_primary = view
        .items
        .iter()
        .enumerate()
        .find(|(_, it)| it.id == view.selected && it.kind == NavKind::Item)
        .map(|(i, _)| i);
    let show_more = view.overflow_label == NavigationViewOverflowLabelMode::MoreLabel;
    let label_space = if show_more && primary_widths.iter().sum::<f32>() > avail_primary {
        46.
    } else {
        0.
    };
    let (vis_primary, ovf_primary) = compute_top_overflow(
        &primary_items,
        &primary_widths,
        (avail_primary - label_space).max(0.),
        selected_primary,
    );
    view.publish_template_settings(
        snap.display_mode,
        show_back,
        !ovf_primary.is_empty(),
        window,
    );
    let overflow_ids: Vec<usize> = ovf_primary.iter().map(|&i| view.items[i].id).collect();
    let ovf_items: Vec<NavItem> = ovf_primary.iter().map(|&i| view.items[i].clone()).collect();

    let effective_selected = resolve_effective_selected(
        &view.items,
        view.selected,
        view.show_settings,
        snap.display_mode,
        true,
        snap.flyout_owner,
        &overflow_ids,
    );
    FluentAnimator::begin_nav_indicator_frame(
        key,
        snap.display_mode.mode_tag(),
        effective_selected,
        true,
        cx,
    );

    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;

    let mut top_bar = div()
        .w_full()
        .h(px(NAV_TOP_H))
        .px(px(NAV_TOP_GRID_PAD))
        .flex()
        .items_center()
        .flex_shrink_0();

    if show_back {
        top_bar = top_bar.child(build_back_or_close_btn(
            id_str,
            key,
            false,
            view.back_enabled,
            colors,
            view.on_back.clone(),
            window,
            cx,
        ));
    }
    if let Some(hdr) = view.pane_header_slot {
        top_bar = top_bar.child(
            div()
                .h(px(NAV_TOP_H))
                .px(px(12.0))
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(hdr),
        );
    }

    for &idx in &vis_primary {
        top_bar = top_bar.child(render_top_primary_item(
            id_str,
            key,
            &view.items[idx],
            snap,
            colors,
            view.on_select.clone(),
            window,
            cx,
        ));
    }

    let more_anchor_key = anim_key(&ElementId::Name(format!("{id_str}-top-more-anc").into()));
    if !ovf_items.is_empty() {
        top_bar = top_bar.child(
            div()
                .id(ElementId::Name(format!("{id_str}-top-more").into()))
                .relative()
                .w(px(NAV_TOP_MORE_W + label_space))
                .h(px(NAV_TOP_MORE_W))
                .gap(px(6.))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .child(anchor_bounds_tracker(more_anchor_key))
                .children(show_more.then_some("More"))
                .child(
                    font_icon("More")
                        .size(NAV_ICON_GLYPH)
                        .color(colors.text_primary),
                )
                .on_click(move |_, window, cx| {
                    NavViewStore::with_state(key, cx, |st| {
                        st.flyout_owner = if st.flyout_owner == NavFlyoutOwner::Overflow {
                            NavFlyoutOwner::None
                        } else {
                            NavFlyoutOwner::Overflow
                        };
                    });
                    window.refresh();
                }),
        );
    }

    top_bar = top_bar.child(div().flex_1().min_w(px(16.0)));

    if let Some(search) = view.search_slot {
        top_bar = top_bar.child(
            div()
                .min_w(px(NAV_TOP_SEARCH_MIN_W))
                .px(px(4.0))
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(search),
        );
    }

    for &idx in &footer_items_idx {
        top_bar = top_bar.child(render_top_footer_item(
            id_str,
            key,
            &view.items[idx],
            snap,
            view.on_select.clone(),
            window,
            cx,
        ));
    }

    if view.show_settings {
        let cb = view.on_select.clone();
        top_bar = top_bar.child(
            div()
                .id(ElementId::Name(format!("{id_str}-top-settings").into()))
                .aria_label(view.settings.label.clone())
                .relative()
                .w(px(NAV_TOP_ICON_ONLY_W))
                .h(px(NAV_TOP_H))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    div()
                        .id(ElementId::Name(format!("{id_str}-top-set-box").into()))
                        .size(px(36.0))
                        .rounded(px(metrics::CORNER_RADIUS))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(move |s| s.bg(hover_bg))
                        .active(move |s| s.bg(active_bg))
                        .map(|b| {
                            let (button, icon) = nav_item_icon(
                                b,
                                view.settings
                                    .icon
                                    .as_ref()
                                    .unwrap_or(&SharedString::from("Settings")),
                                colors.text_primary,
                                window,
                                cx,
                            );
                            button.child(icon)
                        }),
                )
                .child(nav_indicator_layer(
                    key,
                    NAV_SETTINGS_ID,
                    NavIndicatorPlace::Top,
                    0,
                    colors.accent_default,
                ))
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &cb {
                        cb(NAV_SETTINGS_ID, window, cx);
                    }
                }),
        );
    }

    let flyout_el = render_top_flyout(
        id_str,
        key,
        view.selected,
        snap.flyout_owner,
        more_anchor_key,
        &ovf_items,
        children_map,
        colors,
        view.on_select.clone(),
        window,
        cx,
    );

    let show_page_header = view.page_header_slot.is_some() && view.always_show_header;
    let content_grid = build_content_grid(
        show_page_header,
        false,
        0.0,
        view.page_header_slot,
        view.content,
    );

    let mut root = div()
        .id(view.id)
        .pt(px(
            if view.title_bar_auto_padding && !view.window_title_bar {
                crate::system_caption_height(window)
            } else {
                0.
            },
        ))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .track_focus(&snap.focus_handle.clone().tab_stop(true))
        .on_key_down(nav_keys(
            key,
            &view.items,
            view.selected,
            view.show_settings,
            snap,
            Some(&overflow_ids),
        ))
        .child(build_size_observer(key))
        .child(top_bar);

    if let Some(overlay) = view.content_overlay_slot {
        root = root.child(div().w_full().flex_shrink_0().child(overlay));
    }

    root = root.child(
        div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .bg(colors.layer_default)
            .border_t_1()
            .border_color(colors.card_stroke_default)
            .overflow_hidden()
            .child(content_grid),
    );

    if let Some(fly) = flyout_el {
        root = root.child(fly);
    }
    root.into_any_element()
}

#[inline(never)]
fn render_left_item_row(
    id_str: &str,
    key: u64,
    item: &NavItem,
    depth: u8,
    place: NavIndicatorPlace,
    is_sel: bool,
    expanded: bool,
    closed_compact: bool,
    is_overlay: bool,
    snap: &NavFrameSnapshot,
    colors: &FluentThemeColors,
    on_select: Option<IndexCallback>,
    on_toggle_group: Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let item_id = item.id;
    let indent = depth as f32 * NAV_CHILD_INDENT;
    let has_children = item.has_children;
    let fh = snap.focus_handle.clone();
    let anchor_key = anim_key(&ElementId::Name(
        format!("{id_str}-left-anc-{item_id}").into(),
    ));
    let chev_key = anim_key(&ElementId::Name(
        format!("{id_str}-left-chev-{item_id}").into(),
    ));

    let chev_frame = if has_children {
        let effective_exp = if closed_compact {
            snap.flyout_owner == NavFlyoutOwner::Group(item_id)
        } else {
            expanded
        };
        FluentAnimator::step_up_down_chevron(chev_key, true, effective_exp, window, cx)
    } else {
        0.0
    };

    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;
    // Keep the selection fade visible under the pointer as well as during keyboard navigation.
    let selection = FluentAnimator::step_scalar(
        anchor_key,
        if is_sel { 1.0 } else { 0.0 },
        ANIM_FAST_SECS,
        Easing::Linear,
        window,
        cx,
    );
    let mut row = div()
        .id(ElementId::Name(format!("{id_str}-nav-{item_id}").into()))
        .relative()
        .w_full()
        .h(px(NAV_ITEM_H))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .bg(hover_bg.opacity(selection))
        .hover(move |s| s.bg(lerp_color(hover_bg, active_bg, selection)))
        .active(move |s| s.bg(active_bg))
        .child(anchor_bounds_tracker(anchor_key));

    if let Some(style) = &snap.item_style {
        row.style().refine(&style(item));
    }
    // Reveal a changed selection or keyboard destination once. Holding the
    // same selection must not pull the user back after a manual scroll.
    if place == NavIndicatorPlace::Left {
        let target = if snap.show_focus {
            snap.focused_item == Some(item_id)
        } else {
            is_sel
        };
        let settled = depth == 0
            || !snap
                .expand_values
                .values()
                .any(|(open, t)| *open && *t < 0.999);
        let last = window.use_keyed_state(("nav-reveal", anchor_key), cx, |_, _| {
            std::cell::Cell::new(false)
        });
        if !last.read(cx).replace(target && settled) && target && settled {
            let scroll_key = anim_key(&ElementId::Name(format!("{id_str}-scroll").into()));
            window.defer(cx, move |w, cx| {
                let Some(bounds) = FluentAnimator::anchor_bounds(anchor_key, cx) else {
                    return;
                };
                let scroll = FluentAnimator::scroll_handle(scroll_key, cx);
                let viewport = scroll.bounds();
                if viewport.size.height <= px(0.) {
                    return;
                }
                let above = bounds.top() - viewport.top() - px(3.);
                let below = bounds.bottom() - viewport.bottom() + px(3.);
                let delta = if above < px(0.) {
                    above
                } else {
                    below.max(px(0.))
                };
                if delta.abs() > px(0.5) {
                    FluentAnimator::scroll_set_immediate(
                        scroll_key,
                        None,
                        Some((delta - scroll.offset().y).into()),
                        w,
                        cx,
                    );
                }
            });
        }
    }
    let has_icon = item.icon.is_some();
    let mut left = div()
        .h_full()
        .flex_1()
        .min_w_0()
        .pl(px(indent))
        .flex()
        .items_center()
        .overflow_hidden();

    if let Some(icon) = &item.icon {
        let (button, glyph) = nav_item_icon(row, icon, colors.text_primary, window, cx);
        row = button;
        left = left.child(
            div()
                .w(px(NAV_ICON_BOX))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(glyph),
        );
    }

    let show_label = snap.labels_visible || depth > 0;
    if show_label && let Some(template) = &snap.template {
        left = left.child(template(item));
    } else if show_label {
        let text_lead = if has_icon {
            NAV_LEFT_TEXT_LEAD
        } else {
            NAV_ICON_COLLAPSED + NAV_LEFT_TEXT_LEAD
        };
        left = left.child(
            div()
                .ml(px(text_lead))
                .text_size(px(14.0))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_primary)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(item.label.clone()),
        );
    }
    row = row.child(left);
    if show_label && let Some(value) = snap.badges.get(&item.id) {
        row = row.child(div().mr(px(8.)).child(crate::info_badge().value(*value)));
    }
    if has_children && show_label {
        row = track_chevron(row, chev_key).child(
            div()
                .w(px(28.0))
                .h_full()
                .pr(px(12.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(up_down_chevron_canvas(
                    chev_frame,
                    colors.text_secondary,
                    16.0,
                    16.0,
                )),
        );
    }

    row = row.child(nav_indicator_layer(
        key,
        item_id,
        place,
        depth,
        colors.accent_default,
    ));

    if snap.show_focus && snap.focused_item == Some(item_id) {
        row = row.child(focus_ring_overlay(
            metrics::CORNER_RADIUS,
            0.0,
            colors.focus_stroke_outer,
            colors.focus_stroke_inner,
        ));
    }

    row.on_mouse_down(MouseButton::Left, move |_, window, cx| {
        NavViewStore::with_state(key, cx, |st| {
            st.keyboard_focus = false;
            st.focused_item = Some(item_id);
        });
        window.focus(&fh, cx);
    })
    .on_click(move |_, window, cx| {
        if has_children {
            toggle_navigation_group(
                key,
                item_id,
                expanded,
                closed_compact,
                &on_toggle_group,
                window,
                cx,
            );
        } else {
            if is_overlay {
                let now = FluentAnimator::global(cx).now();
                let anim_on = FluentAnimator::global(cx).animations_enabled();
                NavViewStore::with_state(key, cx, |st| {
                    st.set_pane_open(false, now, anim_on);
                });
                FluentAnimator::schedule_frame(window, cx);
            }
            if let Some(cb) = &on_select {
                cb(item_id, window, cx);
            }
        }
    })
    .into_any_element()
}

#[inline(never)]
fn render_left_flyout(
    id_str: &str,
    key: u64,
    selected: usize,
    flyout_owner: NavFlyoutOwner,
    children_map: &HashMap<usize, Vec<NavItem>>,
    colors: &FluentThemeColors,
    on_select: Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let left_fly_anim_key = anim_key(&ElementId::Name(format!("{id_str}-left-fly-anim").into()));
    let (eased, _) = step_popup_open_progress(
        left_fly_anim_key,
        matches!(flyout_owner, NavFlyoutOwner::Group(_)),
        PopupAnimStyle::Flyout,
        window,
        cx,
    )?;

    let NavFlyoutOwner::Group(gid) = flyout_owner else {
        return None;
    };
    let kids = children_map.get(&gid)?;
    if kids.is_empty() {
        return None;
    }

    let mut max_w = NAV_FLY_MIN_W;
    for k in kids {
        let tw = measure_text_w(window, k.label.as_ref(), 14.0, FontWeight::NORMAL);
        max_w = max_w.max((NAV_ICON_BOX + tw + 24.0).ceil());
    }
    let popup_w = max_w.min(NAV_FLY_MAX_W);
    let popup_h = (kids.len() as f32 * (NAV_ITEM_H + NAV_ITEM_GAP) + 8.0).min(NAV_FLY_MAX_H);
    let anchor_key = anim_key(&ElementId::Name(format!("{id_str}-left-anc-{gid}").into()));
    let anchor = FluentAnimator::anchor_bounds(anchor_key, cx).unwrap_or_else(|| {
        Bounds::from_corners(
            point(px(0.0), px(0.0)),
            point(px(NAV_PANE_COMPACT_W), px(NAV_ITEM_H)),
        )
    });
    let pos = compute_popup_position(
        anchor,
        popup_w,
        popup_h,
        PopupPlacement::RightEdgeTop,
        window.viewport_size(),
    );
    let slide_x = -POPUP_FLYOUT_OFFSET_DIP * (1.0 - eased);
    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;

    let mut fly_col = div()
        .w_full()
        .p(px(4.0))
        .flex()
        .flex_col()
        .gap(px(NAV_ITEM_GAP));
    for k in kids {
        let kid = k.id;
        let is_sel_k = selected == kid;
        let cb = on_select.clone();
        let mut krow = div()
            .id(ElementId::Name(
                format!("{id_str}-left-fly-it-{kid}").into(),
            ))
            .relative()
            .w_full()
            .h(px(NAV_ITEM_H))
            .px(px(12.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .bg(if is_sel_k {
                hover_bg
            } else {
                gpui::transparent_black()
            })
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                NavViewStore::with_state(key, cx, |st| {
                    st.flyout_owner = NavFlyoutOwner::None;
                });
                if let Some(cb) = &cb {
                    cb(kid, window, cx);
                }
                window.refresh();
            })
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(colors.text_primary)
                    .whitespace_nowrap()
                    .child(k.label.clone()),
            );
        if is_sel_k {
            let accent = colors.accent_default;
            krow = krow.child(
                div().absolute().inset_0().child(
                    canvas(
                        |bounds, _, _| nav_indicator_rect(bounds, NavIndicatorPlace::Left, 0),
                        move |_bounds, pill, window, _cx| {
                            paint_nav_indicator_pill(
                                pill,
                                NavIndicatorFrame {
                                    scale: 1.0,
                                    offset: 0.0,
                                    opacity: 1.0,
                                    horizontal: false,
                                    visible: true,
                                },
                                accent,
                                window,
                            );
                        },
                    )
                    .size_full(),
                ),
            );
        }
        fly_col = fly_col.child(krow);
    }

    let shell = div()
        .id(ElementId::Name(format!("{id_str}-left-fly-shell").into()))
        .occlude()
        .relative()
        .left(px(slide_x))
        .w(px(popup_w))
        .max_h(px(NAV_FLY_MAX_H))
        .rounded(px(NAV_FLY_CORNER))
        .overflow_hidden()
        .opacity(eased)
        .shadow_lg()
        .child(inner_border_surface_layer(
            colors.flyout_background,
            colors.flyout_border,
            Corners::all(px(NAV_FLY_CORNER)),
            Edges::all(true),
        ))
        .child(fly_col)
        .on_mouse_down_out(move |_, window, cx| {
            NavViewStore::with_state(key, cx, |st| {
                st.flyout_owner = NavFlyoutOwner::None;
            });
            window.refresh();
        });

    Some(
        deferred(
            anchored()
                .position(point(px(pos.x), px(pos.y)))
                .snap_to_window_with_margin(px(8.0))
                .child(shell),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

#[inline(never)]
fn render_left_content_layer(
    geom: &SplitViewGeometry,
    content_grid: AnyElement,
    colors: &FluentThemeColors,
    window: &Window,
) -> AnyElement {
    if geom.content_x < 0.5 {
        return div()
            .flex_1()
            .w_full()
            .bg(colors.layer_default)
            .border_t_1()
            .border_color(colors.card_stroke_default)
            .overflow_hidden()
            .child(content_grid)
            .into_any_element();
    }
    let hairline = hairline_px(window);
    let content_radius = px(metrics::CARD_CORNER_RADIUS);
    div()
        .relative()
        .flex_1()
        .h_full()
        .rounded_tl(content_radius)
        .overflow_hidden()
        .child(inner_border_surface_layer(
            colors.layer_default,
            colors.card_stroke_default,
            Corners {
                top_left: content_radius,
                top_right: px(0.0),
                bottom_right: px(0.0),
                bottom_left: px(0.0),
            },
            Edges {
                top: true,
                left: true,
                right: false,
                bottom: false,
            },
        ))
        // Keep the surface flush with the right edge while translating the page
        // at its final width, matching SplitView's ContentTransform.
        .child(
            div()
                .absolute()
                .top(hairline)
                .left(hairline)
                .right(px(-geom.content_tx))
                .bottom_0()
                .child(content_grid),
        )
        .into_any_element()
}

#[inline(never)]
fn render_left_toggle_row(
    id_str: &str,
    key: u64,
    toggle_x: f32,
    toggle_y: f32,
    style: Option<gpui::StyleRefinement>,
    show_pane_title: bool,
    pane_title: Option<SharedString>,
    header_opacity: f32,
    colors: &FluentThemeColors,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;
    let mut toggle_btn = div()
        .id(ElementId::Name(format!("{id_str}-toggle").into()))
        .w(px(NAV_TOGGLE_W))
        .h(px(NAV_TOGGLE_H))
        .rounded(px(metrics::CORNER_RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .map(|b| AnimatedIconSource::Menu.button(b, colors.text_primary, window, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            NavViewStore::toggle_pane(key, window, cx);
        });

    if let Some(style) = style {
        toggle_btn.style().refine(&style);
    }
    let mut toggle_row = div()
        .absolute()
        .left(px(toggle_x))
        .top(px(toggle_y))
        .h(px(NAV_TOGGLE_H))
        .flex()
        .items_center()
        .occlude()
        .child(toggle_btn);

    if show_pane_title {
        if let Some(title) = pane_title {
            toggle_row = toggle_row.child(
                div()
                    .ml(px((NAV_TITLE_X - NAV_TOGGLE_W).max(8.0)))
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary.opacity(header_opacity))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(title),
            );
        }
    }
    toggle_row.into_any_element()
}

#[inline(never)]
fn render_left_mode(
    view: NavigationView,
    id_str: &str,
    key: u64,
    snap: &NavFrameSnapshot,
    children_map: &HashMap<usize, Vec<NavItem>>,
    colors: &FluentThemeColors,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let is_minimal = snap.display_mode == NavDisplayMode::Minimal;
    let is_overlay = snap.display_mode.is_overlay();
    let closed_compact = !snap.pane_open
        && matches!(
            snap.display_mode,
            NavDisplayMode::Expanded | NavDisplayMode::Compact
        );

    let show_back = view.show_back && !view.window_title_bar;
    let back_visible = show_back && !(is_minimal && snap.pane_open);
    let close_visible = show_back && is_minimal && snap.pane_open;
    view.publish_template_settings(snap.display_mode, back_visible, false, window);
    let overlay_btn_w = if is_minimal && (back_visible || close_visible) {
        NAV_BACK_W
    } else {
        0.0
    };
    let back_row_h = if !is_minimal && back_visible {
        NAV_BACK_ROW_H
    } else {
        0.0
    };

    let effective_selected = resolve_effective_selected(
        &view.items,
        view.selected,
        view.show_settings,
        snap.display_mode,
        snap.pane_open,
        snap.flyout_owner,
        &[],
    );
    FluentAnimator::begin_nav_indicator_frame(
        key,
        snap.display_mode.mode_tag(),
        effective_selected,
        false,
        cx,
    );

    let geom = snap.display_mode.left_geometry(
        snap.pane_open,
        snap.pane_progress,
        view.pane_width,
        view.compact_width,
        snap.root_w,
    );

    let mut main_list = div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(NAV_ITEM_GAP))
        .px(px(NAV_PANE_PAD_X))
        .py(px(NAV_ITEM_GAP * 0.5));

    let mut footer_list = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(NAV_ITEM_GAP))
        .px(px(NAV_PANE_PAD_X))
        .py(px(NAV_ITEM_GAP * 0.5))
        .flex_shrink_0();
    let mut has_footer = false;

    for item in &view.items {
        if !item.visible || item.kind == NavKind::Child {
            continue;
        }
        if item.kind == NavKind::Separator {
            main_list = main_list.child(
                div()
                    .w_full()
                    .h(px(NAV_SEP_H))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .child(div().w_full().h(px(1.0)).bg(colors.divider_stroke_default)),
            );
            continue;
        }
        if matches!(item.kind, NavKind::Header | NavKind::FooterHeader) {
            if snap.labels_visible {
                let hdr = div()
                    .h(px(NAV_HEADER_H))
                    .px(px(NAV_HEADER_PAD - NAV_PANE_PAD_X))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_secondary.opacity(snap.header_opacity))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(item.label.clone());
                if item.kind == NavKind::FooterHeader {
                    has_footer = true;
                    footer_list = footer_list.child(hdr);
                } else {
                    main_list = main_list.child(hdr);
                }
            }
            continue;
        }

        let is_footer = item.kind == NavKind::Footer;
        let place = if is_footer {
            NavIndicatorPlace::Footer
        } else {
            NavIndicatorPlace::Left
        };
        let is_sel = effective_selected == Some(item.id);
        let exp_info = snap.expand_values.get(&item.id).copied();
        let row = render_left_item_row(
            id_str,
            key,
            item,
            0,
            place,
            is_sel,
            exp_info.map(|(w, _)| w).unwrap_or(item.expanded),
            closed_compact,
            is_overlay,
            snap,
            colors,
            view.on_select.clone(),
            view.on_toggle_group.clone(),
            window,
            cx,
        );

        if is_footer {
            has_footer = true;
            footer_list = footer_list.child(row);
        } else {
            main_list = main_list.child(row);
        }

        if item.has_children {
            if let Some(kids) = children_map.get(&item.id) {
                let exp_t = exp_info.map(|(_, t)| t).unwrap_or(0.0);
                let kids: Vec<_> = kids.iter().filter(|child| child.visible).collect();
                if exp_t > 0.001 && !closed_compact && !kids.is_empty() {
                    let full_h = kids.len() as f32 * NAV_ITEM_H
                        + (kids.len().saturating_sub(1)) as f32 * NAV_ITEM_GAP;
                    let mut child_col = div()
                        .w_full()
                        .h(px(full_h * exp_t))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(NAV_ITEM_GAP))
                        .flex_shrink_0();
                    for child in kids {
                        let c_sel = effective_selected == Some(child.id);
                        child_col = child_col.child(render_left_item_row(
                            id_str,
                            key,
                            child,
                            1,
                            NavIndicatorPlace::Left,
                            c_sel,
                            false,
                            closed_compact,
                            is_overlay,
                            snap,
                            colors,
                            view.on_select.clone(),
                            view.on_toggle_group.clone(),
                            window,
                            cx,
                        ));
                    }
                    main_list = main_list.child(child_col);
                }
            }
        }
    }

    if view.show_settings {
        has_footer = true;
        let settings_item = view.settings.clone();
        let s_sel = effective_selected == Some(NAV_SETTINGS_ID);
        footer_list = footer_list.child(render_left_item_row(
            id_str,
            key,
            &settings_item,
            0,
            NavIndicatorPlace::Footer,
            s_sel,
            false,
            closed_compact,
            is_overlay,
            snap,
            colors,
            view.on_select.clone(),
            view.on_toggle_group.clone(),
            window,
            cx,
        ));
    }

    let main_scroll = scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
        .flex_1()
        .child(main_list);

    // Lay out the search box and labels once at the target width and animate the clip.
    let pane_flow_w = if closed_compact {
        view.compact_width
    } else {
        geom.open_w
    };
    let pane_top_reserve = if !view.window_title_bar && view.show_toggle {
        back_row_h + NAV_TOGGLE_ROW_H
    } else {
        NAV_GRID_MARGIN_Y
    };

    let mut pane_inner = div()
        .w(px(pane_flow_w))
        .h_full()
        .pt(px(pane_top_reserve))
        .flex()
        .flex_col()
        .flex_shrink_0()
        .overflow_hidden();

    if snap.labels_visible {
        if let Some(hdr) = view.pane_header_slot {
            pane_inner = pane_inner.child(div().w_full().px(px(12.0)).flex_shrink_0().child(hdr));
        }
    }

    if let Some(search) = view.search_slot {
        if closed_compact {
            let hover_bg = colors.subtle_fill_secondary;
            let active_bg = colors.subtle_fill_tertiary;
            let on_search_open = view.on_search_open.clone();
            pane_inner = pane_inner.child(
                div()
                    .w_full()
                    .min_h(px(NAV_LEFT_SEARCH_MIN_H))
                    .mb(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id(ElementId::Name(format!("{id_str}-search-btn").into()))
                            .w(px(NAV_ICON_BOX))
                            .h(px(NAV_ITEM_H))
                            .rounded(px(metrics::CORNER_RADIUS))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(move |s| s.bg(hover_bg))
                            .active(move |s| s.bg(active_bg))
                            .map(|b| {
                                AnimatedIconSource::Find.button(b, colors.text_primary, window, cx)
                            })
                            .on_click(move |_, window, cx| {
                                let now = FluentAnimator::global(cx).now();
                                let anim_on = FluentAnimator::global(cx).animations_enabled();
                                NavViewStore::with_state(key, cx, |st| {
                                    st.pane_force_closed = false;
                                    st.set_pane_open(true, now, anim_on);
                                });
                                if let Some(cb) = &on_search_open {
                                    cb(window, cx);
                                }
                                FluentAnimator::schedule_frame(window, cx);
                            }),
                    ),
            );
        } else {
            pane_inner = pane_inner.child(
                div()
                    .w_full()
                    .min_h(px(NAV_LEFT_SEARCH_MIN_H))
                    .px(px(NAV_LEFT_SEARCH_MARGIN))
                    .mb(px(4.0))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .child(div().w_full().child(search)),
            );
        }
    }

    if snap.labels_visible
        && let Some(custom) = view.pane_custom
    {
        pane_inner = pane_inner.child(custom);
    }
    pane_inner = pane_inner.child(main_scroll);
    if snap.labels_visible
        && let Some(footer) = view.pane_footer
    {
        pane_inner = pane_inner.child(footer);
    }
    if has_footer {
        pane_inner = pane_inner
            .child(
                div()
                    .w_full()
                    .h(px(1.0))
                    .bg(colors.divider_stroke_default)
                    .flex_shrink_0(),
            )
            .child(footer_list);
    }

    let left_flyout_el = render_left_flyout(
        id_str,
        key,
        view.selected,
        snap.flyout_owner,
        children_map,
        colors,
        view.on_select.clone(),
        window,
        cx,
    );

    let show_page_header =
        view.page_header_slot.is_some() && (view.always_show_header || is_minimal);
    let min_header_left = (NAV_TOGGLE_W + overlay_btn_w + NAV_MIN_HEADER_X).max(0.0);
    let content_grid = build_content_grid(
        show_page_header,
        is_minimal,
        min_header_left,
        view.page_header_slot,
        view.content,
    );

    let content_top_pad = if is_minimal && !view.window_title_bar && !show_page_header {
        NAV_TOGGLE_H + NAV_GRID_MARGIN_Y
    } else {
        0.0
    };
    let content_layer = render_left_content_layer(&geom, content_grid, colors, window);

    let mut stage = div()
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top(px(content_top_pad))
                .left(px(geom.content_x + geom.content_tx))
                .right_0()
                .bottom_0()
                .flex()
                .flex_col()
                .child(content_layer),
        );

    if is_overlay {
        let pane_x = geom.pane_x + geom.pane_tx;
        let pane_clip_w = geom.pane_w;
        let pane_right = (pane_x + pane_clip_w).max(0.0);

        if snap.pane_open {
            stage = stage.child(
                div()
                    .id(ElementId::Name(format!("{id_str}-scrim").into()))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(pane_right))
                    .right_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        let now = FluentAnimator::global(cx).now();
                        let anim_on = FluentAnimator::global(cx).animations_enabled();
                        NavViewStore::with_state(key, cx, |st| {
                            st.set_pane_open(false, now, anim_on);
                        });
                        FluentAnimator::schedule_frame(window, cx);
                    }),
            );
        }

        let pane_solid = snap.pane_open || snap.pane_progress > 0.01;

        if pane_clip_w > 0.5 && (pane_x + pane_clip_w) > 0.5 {
            let mut pane_box = div()
                .id(ElementId::Name(format!("{id_str}-pane-box").into()))
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(pane_x))
                .w(px(pane_clip_w))
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(pane_inner);
            if pane_solid {
                pane_box = pane_box
                    // WinUI AcrylicInAppFillColorDefaultBrush fallback.
                    .bg(colors.flyout_background)
                    .border_r_1()
                    .border_color(colors.divider_stroke_default);
            }
            stage = stage.child(pane_box);

            if snap.pane_progress > 0.01 {
                let a = (0.22 * snap.pane_progress * 255.0).round() as u8;
                stage = stage.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(pane_x + pane_clip_w))
                        .w(px(NAV_PANE_SHADOW_W))
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(rgba_bytes(0, 0, 0, a), 0.0),
                            linear_color_stop(rgba_bytes(0, 0, 0, 0), 1.0),
                        )),
                );
            }
        }
    } else {
        stage = stage.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(geom.pane_w))
                .h_full()
                .overflow_hidden()
                .child(pane_inner),
        );
    }

    if !view.window_title_bar {
        if back_visible || close_visible {
            stage = stage.child(
                div()
                    .absolute()
                    .left(px(NAV_PANE_PAD_X))
                    .top(px(NAV_BACK_MARGIN_TOP))
                    .occlude()
                    .child(build_back_or_close_btn(
                        id_str,
                        key,
                        close_visible,
                        view.back_enabled,
                        colors,
                        view.on_back.clone(),
                        window,
                        cx,
                    )),
            );
        }
        let show_pane_title = snap.labels_visible
            && !(is_minimal && !snap.pane_open)
            && view.pane_title.as_ref().is_some_and(|t| !t.is_empty());
        if view.show_toggle {
            stage = stage.child(render_left_toggle_row(
                id_str,
                key,
                NAV_TOGGLE_PAD_X + overlay_btn_w,
                NAV_TOGGLE_TOP + back_row_h,
                view.toggle_style,
                show_pane_title,
                view.pane_title,
                snap.header_opacity,
                colors,
                window,
                cx,
            ));
        }
    }
    let mut root = div()
        .id(view.id)
        .pt(px(
            if view.title_bar_auto_padding && !view.window_title_bar {
                crate::system_caption_height(window)
            } else {
                0.
            },
        ))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .tab_stop(true)
        .track_focus(&snap.focus_handle.clone().tab_stop(true))
        .on_key_down(nav_keys(
            key,
            &view.items,
            view.selected,
            view.show_settings,
            snap,
            None,
        ))
        .on_key_down(move |ev: &KeyDownEvent, window, cx| {
            if ev.keystroke.key.as_str() == "escape" {
                let now = FluentAnimator::global(cx).now();
                let anim_on = FluentAnimator::global(cx).animations_enabled();
                let closed = NavViewStore::with_state(key, cx, |st| {
                    if st.flyout_owner != NavFlyoutOwner::None {
                        st.flyout_owner = NavFlyoutOwner::None;
                        return true;
                    }
                    if st.display_mode.is_overlay() && st.pane_open {
                        st.set_pane_open(false, now, anim_on);
                        return true;
                    }
                    false
                });
                if closed {
                    cx.stop_propagation();
                    FluentAnimator::schedule_frame(window, cx);
                }
            }
        })
        .child(build_size_observer(key));

    if let Some(overlay) = view.content_overlay_slot {
        root = root.child(
            div()
                .w_full()
                .flex_shrink_0()
                .relative()
                .child(overlay)
                .child(
                    div().absolute().inset_0().child(
                        canvas(
                            move |bounds: Bounds<Pixels>, _w, cx| {
                                let h = f32::from(bounds.size.height);
                                NavViewStore::with_state(key, cx, |st| {
                                    st.content_overlay_h = h;
                                });
                            },
                            |_bounds, _, _w, _cx| {},
                        )
                        .size_full(),
                    ),
                ),
        );
    } else if snap.content_overlay_h > 0.0 {
        NavViewStore::with_state(key, cx, |st| {
            st.content_overlay_h = 0.0;
        });
    }

    root = root.child(stage);
    if let Some(fly) = left_flyout_el {
        root = root.child(fly);
    }
    root.into_any_element()
}

fn toggle_navigation_group(
    key: u64,
    id: usize,
    expanded: bool,
    flyout: bool,
    toggle: &Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) {
    if flyout {
        NavViewStore::with_state(key, cx, |state| {
            state.flyout_owner = if state.flyout_owner == NavFlyoutOwner::Group(id) {
                NavFlyoutOwner::None
            } else {
                NavFlyoutOwner::Group(id)
            };
        });
    } else if let Some(cb) = toggle {
        cb(id, window, cx);
    } else {
        NavViewStore::with_state(key, cx, |state| {
            state.local_expanded.insert(id, !expanded);
        });
    }
    window.refresh();
}

fn nav_keys(
    key: u64,
    items: &[NavItem],
    selected: usize,
    settings: bool,
    snap: &NavFrameSnapshot,
    overflow: Option<&[usize]>,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + use<> {
    let activate = snap.activate.clone();
    let toggle = snap.toggle.clone();
    let top = overflow.is_some();
    let flyout = top || !snap.pane_open;
    let mut ids = Vec::new();
    let mut footer = Vec::new();
    let mut parents = HashMap::new();
    let mut groups = HashMap::new();
    let mut owner = None;
    for item in items {
        match item.kind {
            NavKind::Item => {
                owner = None;
                if !item.visible || overflow.is_some_and(|hidden| hidden.contains(&item.id)) {
                    continue;
                }
                ids.push(item.id);
                if item.has_children {
                    let expanded = if flyout {
                        snap.flyout_owner == NavFlyoutOwner::Group(item.id)
                    } else {
                        snap.expand_values
                            .get(&item.id)
                            .is_some_and(|(open, _)| *open)
                    };
                    groups.insert(item.id, expanded);
                    if expanded {
                        owner = Some(item.id);
                    }
                }
            }
            NavKind::Child => {
                if let Some(parent) = owner
                    && (item.visible || flyout)
                {
                    ids.push(item.id);
                    parents.insert(item.id, parent);
                }
            }
            NavKind::Footer if item.visible => {
                owner = None;
                footer.push(item.id);
            }
            _ => owner = None,
        }
    }
    ids.extend(footer);
    if settings {
        ids.push(NAV_SETTINGS_ID);
    }
    let overlay = snap.display_mode.is_overlay() && snap.pane_open;
    if !top && !snap.pane_open && snap.display_mode == NavDisplayMode::Minimal {
        ids.clear();
    }
    let focus = snap.focus_handle.clone();
    let follow = snap.following;
    let select = snap.move_selection.clone();
    move |ev, w, cx| {
        if ids.is_empty() || !focus.is_focused(w) {
            return;
        }
        let current = NavViewStore::with_state(key, cx, |st| st.focused_item).unwrap_or(selected);
        let i = ids.iter().position(|id| *id == current).unwrap_or(0);
        let id = ids[i];
        let key_name = ev.keystroke.key.as_str();
        if let Some(&expanded) = groups.get(&id)
            && (matches!(key_name, "enter" | "space")
                || (!top
                    && ((key_name == "right" && !expanded) || (key_name == "left" && expanded))))
        {
            NavViewStore::with_state(key, cx, |st| {
                st.keyboard_focus = true;
                st.focused_item = Some(id);
            });
            toggle_navigation_group(key, id, expanded, flyout, &toggle, w, cx);
            cx.stop_propagation();
            return;
        }
        let next = match key_name {
            "left" if !top && parents.contains_key(&id) => {
                ids.iter().position(|&v| v == parents[&id]).unwrap_or(i)
            }
            "right" if !top && ids.get(i + 1).and_then(|n| parents.get(n)) == Some(&id) => i + 1,
            "home" => 0,
            "end" => ids.len() - 1,
            "up" if !top => i.saturating_sub(1),
            "left" if top => i.saturating_sub(1),
            "down" if !top => (i + 1).min(ids.len() - 1),
            "right" if top => (i + 1).min(ids.len() - 1),
            "enter" | "space" => {
                let now = FluentAnimator::global(cx).now();
                let animate = FluentAnimator::global(cx).animations_enabled();
                NavViewStore::with_state(key, cx, |st| {
                    st.flyout_owner = NavFlyoutOwner::None;
                    if overlay {
                        st.set_pane_open(false, now, animate);
                    }
                });
                if let Some(cb) = &activate {
                    cb(ids[i], w, cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        NavViewStore::with_state(key, cx, |st| {
            st.focused_item = Some(ids[next]);
            st.keyboard_focus = true;
        });
        if follow
            && !groups.contains_key(&ids[next])
            && next != i
            && let Some(cb) = &select
        {
            cb(ids[next], w, cx)
        }
        cx.stop_propagation();
        w.refresh();
    }
}

impl RenderOnce for NavigationView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let mut children_map: HashMap<usize, Vec<NavItem>> = HashMap::new();
        {
            let mut cur_parent: Option<usize> = None;
            for item in &self.items {
                if item.kind == NavKind::Item {
                    cur_parent = if item.has_children {
                        Some(item.id)
                    } else {
                        None
                    };
                } else if item.kind == NavKind::Child {
                    if let Some(pid) = cur_parent {
                        children_map.entry(pid).or_default().push(item.clone());
                    }
                } else {
                    cur_parent = None;
                }
            }
        }

        let requested_mode = self.mode;
        let actions = Rc::new(std::mem::take(&mut self.nonselect));
        let select = self.on_select.take();
        let move_selection: IndexCallback = Rc::new(move |id, w, cx| {
            if !actions.contains(&id)
                && let Some(handler) = &select
            {
                handler(id, w, cx)
            }
        });
        let select = move_selection.clone();
        let invoked = self.item_invoked.take();
        self.on_select = Some(Rc::new(move |id, w, cx| {
            if let Some(invoked) = &invoked {
                invoked(id, w, cx);
            }
            select(id, w, cx);
        }));
        let handler = self.events.allow_close.clone();
        let owner =
            window.use_keyed_state(("nav-guard", key), cx, |_, _| std::cell::RefCell::new(None));
        owner.read(cx).replace(handler);
        let closing = self.events.allow_close.as_ref().map(Rc::downgrade);
        let has_external_toggle = self.on_toggle_group.is_some();

        let (snap, any_anim_active) = NavViewStore::with_state(key, cx, |st| {
            let new_display = self.display_mode_at(st.root_w);
            st.allow_close = closing;
            if !st.initialized {
                st.initialized = true;
                st.requested_mode = requested_mode;
                st.display_mode = new_display;
                st.pane_open = new_display == NavDisplayMode::Expanded;
                st.pane_progress.snap(if st.pane_open { 1.0 } else { 0.0 });
                st.labels_visible = new_display == NavDisplayMode::Top || !st.closed_compact();
                st.header_opacity
                    .snap(if st.labels_visible { 1.0 } else { 0.0 });
            } else {
                let requested_changed = st.requested_mode != requested_mode;
                if requested_changed {
                    st.requested_mode = requested_mode;
                    st.pane_force_closed = false;
                }
                if st.display_mode != new_display {
                    let keep_open = new_display == NavDisplayMode::Compact
                        && st.display_mode == NavDisplayMode::Minimal
                        && st.pane_open;
                    st.display_mode = new_display;
                    st.pane_open = keep_open
                        || (new_display == NavDisplayMode::Expanded && !st.pane_force_closed);
                    st.pane_progress.snap(if st.pane_open { 1.0 } else { 0.0 });
                    st.labels_visible = !st.closed_compact();
                    st.header_opacity
                        .snap(if st.labels_visible { 1.0 } else { 0.0 });
                    st.flyout_owner = NavFlyoutOwner::None;
                } else if requested_changed
                    && new_display == NavDisplayMode::Expanded
                    && !st.pane_open
                {
                    st.set_pane_open(true, now, animate);
                }
            }

            if let Some(open) = self.pane_open
                && st.previous_open != Some(open)
            {
                st.set_pane_open(open, now, animate);
            }
            st.previous_open = self.pane_open;
            let pane_ease = if st.display_mode.is_overlay() {
                nav_overlay_ease
            } else {
                nav_inline_ease
            };
            let mut active = st.pane_progress.tick(now, pane_ease);
            st.sync_labels_visible(now, animate);
            let hdr_ease = if st.header_opacity.target > 0.5 {
                nav_header_ease_in
            } else {
                nav_inline_ease
            };
            active |= st.header_opacity.tick(now, hdr_ease);

            let mut exp_vals = HashMap::new();
            for item in &self.items {
                if !item.has_children {
                    continue;
                }
                let want_open = if has_external_toggle {
                    item.expanded
                } else {
                    *st.local_expanded.entry(item.id).or_insert(item.expanded)
                };
                let inline_open =
                    want_open && !st.closed_compact() && st.display_mode != NavDisplayMode::Top;
                let target = if inline_open { 1.0 } else { 0.0 };
                let tw = st.expand_tweens.entry(item.id).or_insert_with(|| {
                    let mut t = NavTween::default();
                    t.snap(target);
                    t
                });
                tw.to(target, NAV_EXPAND_SECS, now, animate);
                active |= tw.tick(now, nav_ease_lead);
                exp_vals.insert(item.id, (want_open, tw.current));
            }

            let show_focus = st.focus_handle.is_focused(window) && st.keyboard_focus;
            (
                NavFrameSnapshot {
                    item_style: self.item_style.take(),
                    pane_moving: st.pane_progress.active,
                    badges: std::mem::take(&mut self.badges),
                    template: self.template.take(),
                    activate: self.on_select.clone(),
                    toggle: self.on_toggle_group.clone(),
                    move_selection: Some(move_selection),
                    following: self.selection_follows_focus,
                    display_mode: st.display_mode,
                    root_w: st.root_w,
                    pane_open: st.pane_open,
                    pane_progress: st.pane_progress.current,
                    header_opacity: st.header_opacity.current,
                    labels_visible: st.labels_visible,
                    expand_values: exp_vals,
                    flyout_owner: st.flyout_owner,
                    content_overlay_h: st.content_overlay_h,
                    focus_handle: st.focus_handle.clone(),
                    focused_item: st.focused_item,
                    show_focus,
                },
                active,
            )
        });

        if any_anim_active {
            FluentAnimator::schedule_frame(window, cx);
        }

        if let Some(handle) = &self.handle {
            handle.bind(key, &self, &snap, &children_map, window, cx);
        }
        let open = snap.pane_open;
        let display = snap.display_mode;
        let selected = self.selected;
        self.events.observe(key, open, snap.pane_moving, window, cx);
        let history = window.use_keyed_state(("nav-history", key), cx, |_, _| {
            std::cell::Cell::new((selected, display, open))
        });
        let (prev, old_mode, old_open) = history.read(cx).replace((selected, display, open));
        if prev != selected
            && let Some(cb) = self.selection_changed.take()
        {
            window.defer(cx, move |w, cx| cb(prev, selected, w, cx));
        }
        if old_mode != display
            && let Some(cb) = self.display_changed.take()
        {
            window.defer(cx, move |w, cx| cb(display, w, cx));
        }
        if old_open != open
            && let Some(cb) = self.pane_changed.take()
        {
            window.defer(cx, move |w, cx| cb(open, w, cx));
        }
        if self.expanding.is_some() || self.collapsed.is_some() {
            let store = window.use_keyed_state(("nav-expanded", key), cx, |_, _| {
                std::cell::RefCell::new(HashMap::<usize, bool>::new())
            });
            let updates: Vec<_> = snap
                .expand_values
                .iter()
                .filter_map(|(&id, &(expanded, _))| {
                    let old = store.read(cx).borrow_mut().insert(id, expanded)?;
                    (old != expanded).then_some((id, expanded))
                })
                .collect();
            for (id, expanded) in updates {
                if let Some(cb) = if expanded {
                    self.expanding.clone()
                } else {
                    self.collapsed.clone()
                } {
                    window.defer(cx, move |w, cx| cb(id, w, cx));
                }
            }
        }
        if !self.pane_visible {
            self.publish_template_settings(display, false, false, window);
        }
        if !self.pane_visible {
            return div()
                .size_full()
                .child(build_content_grid(
                    self.page_header_slot.is_some(),
                    false,
                    0.,
                    self.page_header_slot,
                    self.content,
                ))
                .into_any_element();
        }
        if snap.display_mode == NavDisplayMode::Top {
            render_top_mode(
                self,
                &id_str,
                key,
                &snap,
                &children_map,
                &colors,
                window,
                cx,
            )
        } else {
            render_left_mode(
                self,
                &id_str,
                key,
                &snap,
                &children_map,
                &colors,
                window,
                cx,
            )
        }
    }
}

pub fn navigation_view(
    id: impl Into<ElementId>,
    items: Vec<NavItem>,
    selected: usize,
) -> NavigationView {
    NavigationView::new(id, items, selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_pane_moves_the_page_without_reflowing_it_each_frame() {
        for open in [true, false] {
            for progress in [0.0, 0.5, 1.0] {
                let geom = NavDisplayMode::Expanded.left_geometry(
                    open,
                    progress,
                    276.0,
                    NAV_PANE_COMPACT_W,
                    1160.0,
                );
                assert_eq!(geom.pane_w, 48.0 + progress * 228.0);
                assert_eq!(geom.content_x + geom.content_tx, geom.pane_w);
                assert_eq!(geom.content_w, if open { 884.0 } else { 1112.0 });
            }
        }
    }

    #[test]
    fn overlay_panes_leave_the_page_stationary_during_open_and_close() {
        for open in [true, false] {
            for progress in [0.0, 0.5, 1.0] {
                let compact = NavDisplayMode::Compact.left_geometry(
                    open,
                    progress,
                    276.0,
                    NAV_PANE_COMPACT_W,
                    900.0,
                );
                assert_eq!(
                    (compact.content_x, compact.content_tx, compact.content_w),
                    (48.0, 0.0, 852.0)
                );
                assert_eq!(compact.pane_w, 48.0 + progress * 228.0);

                let minimal = NavDisplayMode::Minimal.left_geometry(
                    open,
                    progress,
                    276.0,
                    NAV_PANE_COMPACT_W,
                    500.0,
                );
                assert_eq!(
                    (minimal.content_x, minimal.content_tx, minimal.content_w),
                    (0.0, 0.0, 500.0)
                );
                assert_eq!(
                    minimal.pane_x + minimal.pane_tx + minimal.pane_w,
                    progress * 276.0
                );
            }
        }
    }

    #[test]
    fn adaptive_breakpoints_match_flux_nav_view_c() {
        assert_eq!(
            NavViewState::resolve_mode(NavPaneMode::Auto, 500.0),
            NavDisplayMode::Minimal
        );
        assert_eq!(
            NavViewState::resolve_mode(NavPaneMode::Auto, 641.0),
            NavDisplayMode::Compact
        );
        assert_eq!(
            NavViewState::resolve_mode(NavPaneMode::Auto, 1007.0),
            NavDisplayMode::Compact
        );
        assert_eq!(
            NavViewState::resolve_mode(NavPaneMode::Auto, 1008.0),
            NavDisplayMode::Expanded
        );
    }

    #[test]
    fn top_overflow_keeps_selected_item_visible() {
        let items = [0, 1, 2, 3];
        let widths = [100.0, 100.0, 100.0, 100.0];
        let (vis, ovf) = compute_top_overflow(&items, &widths, 250.0, Some(3));
        assert!(vis.contains(&3));
        assert!(vis.contains(&0));
        assert_eq!(ovf, vec![1, 2]);
    }

    #[test]
    fn nav_ease_lead_reaches_one_at_one_third() {
        assert_eq!(nav_ease_lead(0.0), 0.0);
        assert_eq!(nav_ease_lead(1.0 / 3.0), 1.0);
        assert_eq!(nav_ease_lead(0.8), 1.0);
    }

    fn gpui_device_edge(logical: f32, scale: f32) -> f32 {
        round_half_toward_zero(logical * scale)
    }

    #[test]
    fn nav_pill_device_size_ignores_position_at_fractional_scales() {
        let scales = [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0];
        let origins = [0.0_f32, 0.4, 4.0, 10.25, 48.0, 100.5, 320.0, 4096.0];
        for scale in scales {
            let expected_w = round_half_toward_zero(NAV_INDICATOR_W * scale);
            let expected_h = round_half_toward_zero(NAV_INDICATOR_H * scale);
            let expected_top_t = round_half_toward_zero(NAV_TOP_IND_H * scale);
            for origin in origins {
                let (x0, y0, w0, h0) = snap_nav_pill_bounds(
                    origin,
                    origin + 8.0,
                    NAV_INDICATOR_W,
                    NAV_INDICATOR_H,
                    scale,
                )
                .unwrap();
                let (x1, y1, w1, h1) = snap_nav_pill_bounds(
                    origin + NAV_CHILD_INDENT,
                    origin + 48.0,
                    NAV_INDICATOR_W,
                    NAV_INDICATOR_H,
                    scale,
                )
                .unwrap();
                let dw0 = gpui_device_edge(x0 + w0, scale) - gpui_device_edge(x0, scale);
                let dw1 = gpui_device_edge(x1 + w1, scale) - gpui_device_edge(x1, scale);
                let dh0 = gpui_device_edge(y0 + h0, scale) - gpui_device_edge(y0, scale);
                let dh1 = gpui_device_edge(y1 + h1, scale) - gpui_device_edge(y1, scale);
                assert_eq!(dw0, expected_w, "width scale {scale} origin {origin}");
                assert_eq!(dw1, expected_w, "child width scale {scale} origin {origin}");
                assert_eq!(dh0, expected_h, "height scale {scale} origin {origin}");
                assert_eq!(
                    dh1, expected_h,
                    "child height scale {scale} origin {origin}"
                );

                let (_, ty0, _, th0) =
                    snap_nav_pill_bounds(origin, origin, NAV_TOP_IND_W, NAV_TOP_IND_H, scale)
                        .unwrap();
                let (_, ty1, _, th1) = snap_nav_pill_bounds(
                    origin + 13.0,
                    origin + NAV_CHILD_INDENT,
                    NAV_TOP_IND_W,
                    NAV_TOP_IND_H,
                    scale,
                )
                .unwrap();
                let dt0 = gpui_device_edge(ty0 + th0, scale) - gpui_device_edge(ty0, scale);
                let dt1 = gpui_device_edge(ty1 + th1, scale) - gpui_device_edge(ty1, scale);
                assert_eq!(dt0, expected_top_t, "top thickness scale {scale}");
                assert_eq!(dt1, expected_top_t, "top thickness shifted scale {scale}");
            }
        }
        assert_eq!(round_half_toward_zero(NAV_INDICATOR_W * 1.5), 4.0);
    }
}
