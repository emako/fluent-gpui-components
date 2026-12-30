mod flyout;
mod items;
use crate::controls::callbacks::UiEvent;
pub use flyout::{CommandBarFlyout, command_bar_flyout};
pub use items::*;
use std::rc::Rc;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Refineable, RenderOnce, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, px, size,
};

use crate::controls::animated_icon::action_icon;
use crate::controls::primitives::{
    anchor_bounds_tracker, control_chrome_layer, inner_border_surface_layer,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, cubic_bezier, lerp_color};
use crate::theme::{ActiveFluentTheme, FluentThemeColors};

// Exact WinUI 3 CommandBar metrics ported from `vendor/fluxent/src/controls/data/flux_cmdbar_data.h`.
const APPBAR_MIN_H: f32 = 64.0;
const APPBAR_COMPACT_H: f32 = 48.0;
const APPBAR_MINIMAL_H: f32 = 24.0;
const CMDBAR_PAD_LEFT: f32 = 4.0;
const CMDBAR_CORNER: f32 = 4.0;
const CMDBAR_MORE_W: f32 = 48.0;
const CMDBAR_MORE_MIN_W: f32 = 6.0;
const CMDBAR_MORE_GLYPH: f32 = 20.0;
const CMDBAR_OPEN_SECS: f64 = 0.250;
const CMDBAR_CLOSE_SECS: f64 = 0.167;

const ABB_W: f32 = 68.0;
const ABB_CORNER: f32 = 4.0;
const ABB_ICON: f32 = 16.0;
const ABB_ICON_TOP: f32 = 16.0;
const ABB_ICON_BOTTOM: f32 = 2.0;
const ABB_ICON_RIGHT_LEFT: f32 = 12.0;
const ABB_LABEL_SIZE: f32 = 12.0;
const ABB_LABEL_LINE: f32 = 16.0;
const ABB_LABEL_PAD_H: f32 = 2.0;
const ABB_RIGHT_LABEL_LEFT: f32 = 8.0;
const ABB_RIGHT_LABEL_RIGHT: f32 = 12.0;
const ABB_BORDER_H: f32 = 2.0;
const ABB_BORDER_V: f32 = 6.0;
const ABB_BORDER_COMPACT_BOT: f32 = 22.0;
const ABB_SEP_W: f32 = 1.0;
const ABB_SEP_PAD_H: f32 = 2.0;
const ABB_SEP_PAD_V: f32 = 8.0;

const OVF_MIN_W: f32 = 160.0;
const OVF_MAX_W: f32 = 480.0;
const OVF_PAD_V: f32 = 4.0;
const OVF_CORNER: f32 = 8.0;
const OVF_BORDER: f32 = 1.0;
const OVF_ITEM_MARGIN: f32 = 4.0;
const OVF_LABEL_SIZE: f32 = 14.0;
const OVF_LINE: f32 = 19.0;
const OVF_PAD_TOP: f32 = 5.0;
const OVF_PAD_BOT: f32 = 8.0;
const OVF_INDENT: f32 = 12.0;
const OVF_INDENT_ONE: f32 = 38.0;
const OVF_INDENT_TWO: f32 = 76.0;
const OVF_ACCEL_LEFT: f32 = 24.0;
const OVF_ACCEL_SIZE: f32 = 12.0;
const OVF_CHECK_LEFT: f32 = 12.0;
const OVF_CHECK_GLYPH: f32 = 16.0;
const OVF_SEP_PAD: f32 = 4.0;

type ItemCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Closed display mode matching `XtkAppBarMode` (`flux_cmdbar.c`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandBarClosedDisplayMode {
    #[default]
    Compact,
    Minimal,
    Hidden,
}

/// Default label placement matching `XtkLabelPosition` (`flux_cmdbar.c`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandBarLabelPosition {
    #[default]
    Bottom,
    Right,
    Collapsed,
}

/// Overflow (`...`) button visibility matching `XtkOverflowButtonVisibility`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandBarOverflowVisibility {
    #[default]
    Auto,
    Visible,
    Collapsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppBarView {
    Full,
    Compact,
    Right,
    Collapsed,
}

/// An individual item can opt out of the bar's default label placement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppBarButtonLabelPosition {
    #[default]
    Default,
    Collapsed,
}
/// Entry in a `CommandBar` (primary or secondary command, toggle, or separator).
#[derive(Clone, Debug)]
pub enum CommandBarItem {
    Button {
        label: SharedString,
        icon: SharedString,
        accel: Option<SharedString>,
        secondary: bool,
        enabled: bool,
        label_collapsed: bool,
        dynamic_order: i32,
        width: Option<f32>,
    },
    Toggle {
        label: SharedString,
        icon: SharedString,
        accel: Option<SharedString>,
        checked: bool,
        secondary: bool,
        enabled: bool,
        label_collapsed: bool,
        dynamic_order: i32,
        width: Option<f32>,
    },
    Separator {
        secondary: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AcceleratorTemplateSettings {
    pub keyboard_accelerator_text_min_width: f32,
}
impl AcceleratorTemplateSettings {
    pub(crate) fn measure(shortcut: Option<&str>, font_size: f32, w: &Window) -> Self {
        Self {
            keyboard_accelerator_text_min_width: shortcut.map_or(0., |s| {
                crate::controls::interaction::measure_text_w(
                    w,
                    s,
                    font_size,
                    gpui::FontWeight::NORMAL,
                )
                .ceil()
            }),
        }
    }
}
impl CommandBarItem {
    pub fn template_settings(&self, w: &Window) -> AcceleratorTemplateSettings {
        let value = match self {
            Self::Button { accel, .. } | Self::Toggle { accel, .. } => accel.as_deref(),
            Self::Separator { .. } => None,
        };
        AcceleratorTemplateSettings::measure(value, OVF_ACCEL_SIZE, w)
    }

    pub fn button(label: impl Into<SharedString>, icon: impl Into<SharedString>) -> Self {
        Self::Button {
            label: label.into(),
            icon: icon.into(),
            accel: None,
            secondary: false,
            enabled: true,
            label_collapsed: false,
            dynamic_order: 0,
            width: None,
        }
    }

    pub fn toggle(
        label: impl Into<SharedString>,
        icon: impl Into<SharedString>,
        checked: bool,
    ) -> Self {
        Self::Toggle {
            label: label.into(),
            icon: icon.into(),
            accel: None,
            checked,
            secondary: false,
            enabled: true,
            label_collapsed: false,
            dynamic_order: 0,
            width: None,
        }
    }

    pub fn separator() -> Self {
        Self::Separator { secondary: false }
    }

    pub fn secondary(mut self, secondary: bool) -> Self {
        match &mut self {
            Self::Button { secondary: s, .. }
            | Self::Toggle { secondary: s, .. }
            | Self::Separator { secondary: s } => *s = secondary,
        }
        self
    }

    pub fn accel(mut self, accel: impl Into<SharedString>) -> Self {
        match &mut self {
            Self::Button { accel: a, .. } | Self::Toggle { accel: a, .. } => {
                let s: SharedString = accel.into();
                *a = if s.is_empty() { None } else { Some(s) };
            }
            Self::Separator { .. } => {}
        }
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        match &mut self {
            Self::Button { enabled: e, .. } | Self::Toggle { enabled: e, .. } => *e = enabled,
            Self::Separator { .. } => {}
        }
        self
    }

    pub fn label_position(mut self, position: AppBarButtonLabelPosition) -> Self {
        match &mut self {
            Self::Button {
                label_collapsed, ..
            }
            | Self::Toggle {
                label_collapsed, ..
            } => {
                *label_collapsed = position == AppBarButtonLabelPosition::Collapsed;
            }
            Self::Separator { .. } => {}
        }
        self
    }
    pub fn dynamic_order(mut self, order: i32) -> Self {
        match &mut self {
            Self::Button {
                dynamic_order: o, ..
            }
            | Self::Toggle {
                dynamic_order: o, ..
            } => *o = order,
            Self::Separator { .. } => {}
        }
        self
    }

    fn is_secondary(&self) -> bool {
        match self {
            Self::Button { secondary, .. }
            | Self::Toggle { secondary, .. }
            | Self::Separator { secondary } => *secondary,
        }
    }

    fn is_separator(&self) -> bool {
        matches!(self, Self::Separator { .. })
    }

    fn is_toggle(&self) -> bool {
        matches!(self, Self::Toggle { .. })
    }

    fn order(&self) -> i32 {
        match self {
            Self::Button { dynamic_order, .. } | Self::Toggle { dynamic_order, .. } => {
                *dynamic_order
            }
            Self::Separator { .. } => 0,
        }
    }

    fn view_for(&self, label_pos: CommandBarLabelPosition, open: bool) -> AppBarView {
        if self.is_separator() {
            return if open {
                AppBarView::Full
            } else {
                AppBarView::Compact
            };
        }
        let collapsed = match self {
            Self::Button {
                label_collapsed, ..
            }
            | Self::Toggle {
                label_collapsed, ..
            } => *label_collapsed,
            Self::Separator { .. } => false,
        };
        let pos = if collapsed {
            CommandBarLabelPosition::Collapsed
        } else {
            label_pos
        };
        match pos {
            CommandBarLabelPosition::Right => AppBarView::Right,
            CommandBarLabelPosition::Collapsed => AppBarView::Collapsed,
            CommandBarLabelPosition::Bottom => {
                if open {
                    AppBarView::Full
                } else {
                    AppBarView::Compact
                }
            }
        }
    }

    fn width_for(&self, view: AppBarView) -> f32 {
        match self {
            Self::Separator { .. } => ABB_SEP_W + 2.0 * ABB_SEP_PAD_H,
            Self::Button { label, width, .. } | Self::Toggle { label, width, .. } => {
                if let Some(w) = width {
                    return *w;
                }
                if view == AppBarView::Right {
                    let tw = (label.chars().count() as f32 * 6.8).ceil();
                    ABB_ICON_RIGHT_LEFT
                        + ABB_ICON
                        + ABB_RIGHT_LABEL_LEFT
                        + tw
                        + ABB_RIGHT_LABEL_RIGHT
                } else {
                    ABB_W
                }
            }
        }
    }
}

#[derive(Default)]
struct CmdBarState {
    last_open: bool,
    reveal: f32,
    anim_from: f32,
    anim_target: f32,
    anim_start: f64,
    animating: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppBarTemplateSettings {
    pub clip_rect: Option<Bounds<Pixels>>,
    pub compact_vertical_delta: f32,
    pub minimal_vertical_delta: f32,
    pub hidden_vertical_delta: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommandBarTemplateSettings {
    pub content_height: f32,
    pub overflow_content_clip_rect: Option<Bounds<Pixels>>,
    pub overflow_content_min_width: f32,
    pub overflow_content_max_width: f32,
    pub overflow_content_max_height: f32,
    pub overflow_content_horizontal_offset: f32,
    pub overflow_content_height: f32,
    pub effective_overflow_button_visible: bool,
    pub app_bar: AppBarTemplateSettings,
}

#[derive(Default, Clone)]
pub struct CommandBarHandle {
    settings: crate::TemplateSettingsHandle<CommandBarTemplateSettings>,
    open: Rc<Cell<bool>>,
    indices: Rc<RefCell<Vec<usize>>>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    scroll: ScrollHandle,
}
impl CommandBarHandle {
    pub fn template_settings(&self) -> Option<CommandBarTemplateSettings> {
        self.settings.get()
    }
    pub fn app_bar_template_settings(&self) -> Option<AppBarTemplateSettings> {
        Some(self.settings.get()?.app_bar)
    }
    pub fn is_open(&self) -> bool {
        self.open.get()
    }
    /// Original command indices, excluding separators.
    pub fn overflow_indices(&self) -> Vec<usize> {
        self.indices.borrow().clone()
    }
    pub fn overflow_bounds(&self) -> Option<Bounds<Pixels>> {
        self.bounds.get()
    }
    pub fn overflow_scroll_offset(&self) -> Pixels {
        -self.scroll.offset().y
    }
    pub fn show(&self, w: &mut Window) {
        self.open.set(true);
        w.refresh()
    }
    pub fn hide(&self, w: &mut Window) {
        self.open.set(false);
        w.refresh()
    }
}
struct BarMount {
    anchor: Cell<Option<Bounds<Pixels>>>,
    local: CommandBarHandle,
    state: RefCell<CmdBarState>,
    more: FocusHandle,
    panel: FocusHandle,
    restore: RefCell<Option<FocusHandle>>,
}
impl CmdBarState {
    /// Step exact C `flux_cmdbar.c::anim_step` (`250ms` open, `167ms` close,
    /// `cubic_bezier(t, 0, 0, 0, 1)`). Returns `(reveal, animating)`.
    fn step_reveal(&mut self, open: bool, window: &Window, cx: &mut App) -> (f32, bool) {
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let (reveal, animating) = {
            let st = self;

            if st.last_open != open {
                st.last_open = open;
                let target = if open { 1.0 } else { 0.0 };
                if !animate {
                    st.reveal = target;
                    st.anim_from = target;
                    st.anim_target = target;
                    st.animating = false;
                } else {
                    st.anim_from = st.reveal;
                    st.anim_target = target;
                    st.anim_start = now;
                    st.animating = (st.anim_target - st.anim_from).abs() > 0.001;
                }
            }

            if st.animating {
                let dur = if st.anim_target > st.anim_from {
                    CMDBAR_OPEN_SECS
                } else {
                    CMDBAR_CLOSE_SECS
                };
                let t = ((now - st.anim_start) / dur).clamp(0.0, 1.0) as f32;
                let e = cubic_bezier(t, 0.0, 0.0, 0.0, 1.0);
                st.reveal = st.anim_from + (st.anim_target - st.anim_from) * e;
                if t >= 1.0 {
                    st.reveal = st.anim_target;
                    st.animating = false;
                }
            }

            (st.reveal, st.animating)
        };
        if animating {
            FluentAnimator::schedule_frame(window, cx);
        }
        (reveal, animating)
    }
}

/// Port of `flux_cmdbar.c` dynamic overflow selection (`move_by_order` + `move_from_end` +
/// adjacent separator cleanup). Returns the set of item indices moved into overflow.
fn compute_dynamic_moved(
    items: &[CommandBarItem],
    label_pos: CommandBarLabelPosition,
    open: bool,
    avail_width: f32,
) -> Vec<usize> {
    struct Entry {
        orig_idx: usize,
        width: f32,
        sep: bool,
        order: i32,
        flagged: bool,
    }

    let mut list: Vec<Entry> = Vec::new();
    let mut total = 0.0_f32;
    for (idx, it) in items.iter().enumerate() {
        if it.is_secondary() {
            continue;
        }
        let view = it.view_for(label_pos, open);
        let w = it.width_for(view);
        total += w;
        list.push(Entry {
            orig_idx: idx,
            width: w,
            sep: it.is_separator(),
            order: it.order(),
            flagged: false,
        });
    }

    if list.is_empty() || total <= avail_width {
        return Vec::new();
    }

    let mut pw = total;
    let flag = |l: &mut [Entry], i: usize, pw: &mut f32| {
        if !l[i].flagged {
            l[i].flagged = true;
            *pw -= l[i].width;
        }
    };

    let has_order = list.iter().any(|e| e.order > 0);
    if has_order {
        let mut prev = 0;
        loop {
            let next = list
                .iter()
                .filter(|e| e.order > prev)
                .map(|e| e.order)
                .min();
            let Some(order) = next else { break };
            prev = order;
            let mut fits = false;
            for i in 0..list.len() {
                if list[i].order != order {
                    continue;
                }
                flag(&mut list, i, &mut pw);
                if i > 0 && list[i - 1].sep {
                    let mut k = i - 1;
                    loop {
                        if !list[k].sep {
                            break;
                        }
                        flag(&mut list, k, &mut pw);
                        if k == 0 {
                            break;
                        }
                        k -= 1;
                    }
                }
                if i + 1 < list.len() && list[i + 1].sep {
                    let mut k = i + 1;
                    while k < list.len() && list[k].sep {
                        flag(&mut list, k, &mut pw);
                        k += 1;
                    }
                }
                if pw < avail_width {
                    fits = true;
                }
            }
            if fits {
                break;
            }
        }
        for i in (0..list.len()).rev() {
            if pw <= avail_width {
                break;
            }
            if list[i].order == 0 {
                flag(&mut list, i, &mut pw);
            }
        }
    } else {
        // `move_from_end` (`flux_cmdbar.c:246-254`)
        let mut start = list.len() - 1;
        for i in (1..list.len()).rev() {
            pw -= list[i].width;
            if pw < avail_width {
                break;
            }
            start -= 1;
        }
        for entry in list.iter_mut().skip(start) {
            entry.flagged = true;
        }
        // Clean up any trailing separator left at the end of remaining visible primary items.
        let mut k = start;
        while k > 0 && list[k - 1].sep {
            k -= 1;
            list[k].flagged = true;
        }
    }

    list.into_iter()
        .filter(|e| e.flagged)
        .map(|e| e.orig_idx)
        .collect()
}

/// WinUI 3 `CommandBar` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_cmdbar.c`,
/// `flux_cmdbar_overflow.c`, and `flux_cmdbar_record.c`.
#[derive(IntoElement)]
pub struct CommandBar {
    elements: HashMap<usize, AppBarElementContainer>,
    standalone: bool,
    tabbed: Option<(crate::CommandAlignment, crate::OverflowButtonAlignment)>,
    lifecycle: crate::controls::pane::PaneEvents,
    overflow_background: Option<gpui::Hsla>,
    overflow_style: Option<Box<gpui::StyleRefinement>>,
    handle: Option<CommandBarHandle>,
    overlay: bool,
    id: ElementId,
    items: Vec<CommandBarItem>,
    commands: HashMap<usize, crate::FluentCommand>,
    overflow_changed: Option<crate::controls::selection::SelectionHandler>,
    animated_icons: HashMap<usize, crate::AnimatedIconSource>,
    open: Option<bool>,
    sticky: bool,
    dynamic: bool,
    enabled: bool,
    mode: CommandBarClosedDisplayMode,
    labels: CommandBarLabelPosition,
    more_vis: CommandBarOverflowVisibility,
    content: Option<AnyElement>,
    on_invoke: Option<ItemCallback>,
    on_open: Option<BoolCallback>,
}

impl CommandBar {
    /// Add an arbitrary element that moves between primary and overflow
    /// surfaces without duplicating its event handlers or focus target.
    pub fn element(mut self, element: AppBarElementContainer) -> Self {
        let mut slot = CommandBarItem::button("", "")
            .secondary(element.secondary)
            .dynamic_order(element.order);
        if let CommandBarItem::Button { width, .. } = &mut slot {
            *width = Some(element.width)
        }
        self.elements.insert(self.items.len(), element);
        self.items.push(slot);
        self
    }
    pub(super) fn tabbed(
        mut self,
        alignment: crate::CommandAlignment,
        more: crate::OverflowButtonAlignment,
    ) -> Self {
        self.tabbed = Some((alignment, more));
        self.labels = CommandBarLabelPosition::Right;
        self.dynamic = true;
        self
    }
    pub fn new(id: impl Into<ElementId>, items: Vec<CommandBarItem>) -> Self {
        Self {
            tabbed: None,
            standalone: false,
            elements: HashMap::new(),
            id: id.into(),
            items,
            commands: Default::default(),
            overflow_changed: None,
            animated_icons: Default::default(),
            open: None,
            sticky: false,
            dynamic: false,
            lifecycle: Default::default(),
            overflow_background: None,
            overflow_style: None,
            handle: None,
            overlay: false,
            enabled: true,
            mode: CommandBarClosedDisplayMode::Compact,
            labels: CommandBarLabelPosition::Bottom,
            more_vis: CommandBarOverflowVisibility::Auto,
            content: None,
            on_invoke: None,
            on_open: None,
        }
    }

    /// Control open state externally (`None` = self-managed internal open state, matching C).
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn handle(mut self, handle: CommandBarHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    /// Apply GPUI styling to the overflow surface, including its viewport.
    pub fn overflow_presenter_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.overflow_style = Some(Box::new(style));
        self
    }
    /// Bind command eligibility, presentation and execution by original index.
    pub fn command(mut self, index: usize, command: crate::FluentCommand) -> Self {
        self.commands.insert(index, command);
        self
    }
    pub fn on_dynamic_overflow_items_changing(
        mut self,
        f: impl Fn(crate::SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.overflow_changed = Some(Rc::new(f));
        self
    }
    /// Set the animated icon. Overflow rows keep the item's still icon.
    pub fn animated_icon(mut self, index: usize, source: crate::AnimatedIconSource) -> Self {
        self.animated_icons.insert(index, source);
        self
    }

    pub fn on_opening(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.lifecycle.opening = Some(Rc::new(f));
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.lifecycle.opened = Some(Rc::new(f));
        self
    }
    pub fn on_closing(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.lifecycle.closing = Some(Rc::new(f));
        self
    }
    pub fn on_closed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.lifecycle.closed = Some(Rc::new(f));
        self
    }
    pub fn overflow_presenter_background(mut self, c: gpui::Hsla) -> Self {
        self.overflow_background = Some(c);
        self
    }
    pub fn light_dismiss_overlay(mut self, yes: bool) -> Self {
        self.overlay = yes;
        self
    }
    pub fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }

    pub fn dynamic_overflow(mut self, dynamic: bool) -> Self {
        self.dynamic = dynamic;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn closed_display_mode(mut self, mode: CommandBarClosedDisplayMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn label_position(mut self, labels: CommandBarLabelPosition) -> Self {
        self.labels = labels;
        self
    }

    pub fn overflow_button_visibility(mut self, vis: CommandBarOverflowVisibility) -> Self {
        self.more_vis = vis;
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Called with the index into `items` whenever a primary or secondary command/toggle is invoked.
    pub fn on_invoke(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_invoke = Some(Rc::new(f));
        self
    }

    pub fn on_open(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }
}

enum OvfRow {
    Item(usize),
    AutoSep,
}

fn render_primary_item(
    id_str: &str,
    tabbed: bool,
    idx: usize,
    item: &CommandBarItem,
    source: Option<crate::AnimatedIconSource>,
    view: AppBarView,
    content_h: f32,
    enabled_bar: bool,
    is_dark: bool,
    colors: &FluentThemeColors,
    on_activate: UiEvent<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let w = item.width_for(view);
    match item {
        CommandBarItem::Separator { .. } => {
            let sep_h = (content_h - 2.0 * ABB_SEP_PAD_V).max(0.0);
            div()
                .w(px(w))
                .h(px(content_h))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    div()
                        .w(px(ABB_SEP_W))
                        .h(px(sep_h))
                        .rounded(px(ABB_SEP_W * 0.5))
                        .bg(colors.divider_stroke_default),
                )
                .into_any_element()
        }
        CommandBarItem::Button {
            label,
            icon,
            enabled,
            ..
        }
        | CommandBarItem::Toggle {
            label,
            icon,
            enabled,
            ..
        } => {
            let checked = matches!(item, CommandBarItem::Toggle { checked: true, .. });
            let is_enabled = enabled_bar && *enabled;
            let btn_id = ElementId::Name(format!("{id_str}-abb-{idx}").into());
            let btn_key = anim_key(&btn_id);
            let pressed = is_enabled
                && FluentAnimator::global(cx)
                    .controls
                    .get(&btn_key)
                    .map(|c| c.pressed)
                    .unwrap_or(false);
            let st = FluentAnimator::step_control_states(
                btn_key, is_enabled, checked, false, window, cx,
            );

            let (fill, fg, use_elevation) = if checked {
                if !is_enabled {
                    (
                        colors.accent_disabled,
                        colors.text_on_accent_disabled,
                        false,
                    )
                } else {
                    let f = lerp_color(
                        lerp_color(colors.accent_default, colors.accent_secondary, st.hover),
                        colors.accent_tertiary,
                        st.press,
                    );
                    let tc = if pressed {
                        colors.text_on_accent_secondary
                    } else {
                        colors.text_on_accent_primary
                    };
                    (f, tc, !pressed)
                }
            } else if !is_enabled {
                (gpui::transparent_black(), colors.text_disabled, false)
            } else {
                let f = lerp_color(
                    lerp_color(
                        gpui::transparent_black(),
                        colors.subtle_fill_secondary,
                        st.hover,
                    ),
                    colors.subtle_fill_tertiary,
                    st.press,
                );
                let tc = if pressed {
                    colors.text_secondary
                } else {
                    colors.text_primary
                };
                (f, tc, false)
            };

            let inner_bot = if view == AppBarView::Compact {
                ABB_BORDER_COMPACT_BOT
            } else {
                ABB_BORDER_V
            };
            let item_h = match view {
                AppBarView::Full | AppBarView::Compact => APPBAR_MIN_H,
                AppBarView::Right | AppBarView::Collapsed => APPBAR_COMPACT_H,
            };
            let inner_h = (item_h - ABB_BORDER_V - inner_bot).max(0.0);

            let mut slot = div()
                .id(btn_id)
                .relative()
                .w(px(w))
                .h(px(item_h))
                .flex_shrink_0();

            // Inner hover/checked pill matching `abb_inner` (`flux_cmdbar_record.c:63-68`).
            let mut inner_box = div()
                .absolute()
                .left(px(ABB_BORDER_H))
                .top(px(ABB_BORDER_V))
                .w(px((w - 2.0 * ABB_BORDER_H).max(0.0)))
                .h(px(inner_h))
                .rounded(px(ABB_CORNER));
            if use_elevation {
                inner_box = inner_box.child(control_chrome_layer(
                    fill,
                    gpui::transparent_black(),
                    ABB_CORNER,
                    true,
                    true,
                    is_dark,
                    colors.clone(),
                ));
            } else {
                inner_box = inner_box.bg(fill);
            }
            slot = slot.child(inner_box);
            let icon_size = if tabbed && view == AppBarView::Right {
                20.
            } else {
                ABB_ICON
            };
            let (mut slot, glyph) = if let Some(source) = source {
                let mut animated = crate::animated_icon(btn_key, source)
                    .size(icon_size)
                    .color(fg)
                    .enabled(is_enabled);
                if item.is_toggle() {
                    animated = animated.checked(checked);
                }
                animated.bind(slot, window, cx)
            } else {
                action_icon(slot, icon.clone(), icon_size, fg, is_enabled, window, cx)
            };

            // Icon + label placement matching `abb_icon` & `abb_label` (`flux_cmdbar_record.c:70-97`).
            match view {
                AppBarView::Right => {
                    let label_x = ABB_ICON_RIGHT_LEFT + ABB_ICON + ABB_RIGHT_LABEL_LEFT;
                    slot = slot
                        .child(
                            div()
                                .absolute()
                                .left(px(ABB_ICON_RIGHT_LEFT))
                                .top(px((item_h - icon_size) * 0.5))
                                .size(px(icon_size))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(glyph),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(label_x))
                                .top(px(ABB_ICON_TOP))
                                .line_height(px(ABB_LABEL_LINE))
                                .h(px(ABB_LABEL_LINE))
                                .flex()
                                .items_center()
                                .text_size(px(ABB_LABEL_SIZE))
                                .text_color(fg)
                                .whitespace_nowrap()
                                .child(label.clone()),
                        );
                }
                AppBarView::Full => {
                    slot = slot
                        .child(
                            div()
                                .absolute()
                                .left(px((w - ABB_ICON) * 0.5))
                                .top(px(ABB_ICON_TOP))
                                .size(px(ABB_ICON))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(glyph),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(ABB_LABEL_PAD_H))
                                .top(px(ABB_ICON_TOP + ABB_ICON + ABB_ICON_BOTTOM))
                                .w(px((w - 2.0 * ABB_LABEL_PAD_H).max(0.0)))
                                .h(px(ABB_LABEL_LINE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(ABB_LABEL_SIZE))
                                .text_color(fg)
                                .whitespace_nowrap()
                                .child(label.clone()),
                        );
                }
                AppBarView::Compact | AppBarView::Collapsed => {
                    slot = slot.child(
                        div()
                            .absolute()
                            .left(px((w - ABB_ICON) * 0.5))
                            .top(px(ABB_ICON_TOP))
                            .size(px(ABB_ICON))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph),
                    );
                }
            }

            if is_enabled {
                slot = crate::controls::interaction::click_target(slot, btn_key, window, cx)
                    .aria_label(label.clone())
                    .role(gpui::Role::Button)
                    .on_click(move |_, w, cx| on_activate(idx, w, cx));
            }
            slot.child(anchor_bounds_tracker(btn_key))
                .into_any_element()
        }
    }
}

impl RenderOnce for CommandBar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.tabbed.is_some() {
            for item in &mut self.items {
                if let CommandBarItem::Button {
                    label,
                    width,
                    label_collapsed: false,
                    ..
                }
                | CommandBarItem::Toggle {
                    label,
                    width,
                    label_collapsed: false,
                    ..
                } = item
                {
                    width.get_or_insert_with(|| {
                        let text = crate::controls::interaction::measure_text_w(
                            window,
                            label,
                            ABB_LABEL_SIZE,
                            gpui::FontWeight::NORMAL,
                        );
                        (text * window.scale_factor()).ceil() / window.scale_factor() + 48.
                    });
                }
            }
        }
        for (&index, cmd) in &self.commands {
            if let Some(
                CommandBarItem::Button { enabled, accel, .. }
                | CommandBarItem::Toggle { enabled, accel, .. },
            ) = self.items.get_mut(index)
            {
                *enabled &= cmd.can_execute(cx);
                if accel.is_none() {
                    *accel = cmd
                        .accelerator
                        .as_ref()
                        .map(|k| k.display(gpui::OperatingSystem::Windows).to_string().into());
                }
            }
        }
        let commands = self.commands;
        let bar_key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();

        let mount = window
            .use_keyed_state(("appbar", bar_key), cx, |_, cx| {
                Rc::new(BarMount {
                    anchor: Cell::new(None),
                    local: CommandBarHandle::default(),
                    state: RefCell::default(),
                    more: cx.focus_handle().tab_stop(true),
                    panel: cx.focus_handle(),
                    restore: RefCell::default(),
                })
            })
            .read(cx)
            .clone();
        let controlled = self.open.is_some();
        let handle = self.handle.unwrap_or_else(|| mount.local.clone());
        let is_open = self.open.unwrap_or_else(|| handle.is_open());
        handle.open.set(is_open);
        let was_open = mount.state.borrow().last_open;
        let (reveal, animating) = mount.state.borrow_mut().step_reveal(is_open, window, cx);
        if is_open && !was_open {
            mount.restore.replace(window.focused(cx));
            handle.scroll.set_offset(Default::default());
        } else if !is_open
            && was_open
            && let Some(previous) = mount.restore.take()
            && (mount.panel.contains_focused(window, cx) || window.focused(cx).is_none())
        {
            window.focus(&previous, cx);
        }
        if !is_open {
            handle.bounds.set(None);
        }
        let lifted = is_open || animating;
        self.lifecycle
            .observe(bar_key, is_open, animating, window, cx);

        let on_open_cb = self.on_open;
        let visible = handle.open.clone();
        let set_open = Rc::new(move |next: bool, w: &mut Window, cx: &mut App| {
            if !controlled {
                visible.set(next);
            }
            if let Some(ref cb) = on_open_cb {
                cb(next, w, cx);
            }
            w.refresh();
        });

        let on_invoke_cb = self.on_invoke;
        let set_open_after_exec = set_open.clone();
        let on_activate = Rc::new(move |idx: usize, w: &mut Window, cx: &mut App| {
            if commands.get(&idx).is_some_and(|c| !c.execute(w, cx)) {
                return;
            }
            if let Some(ref cb) = on_invoke_cb {
                cb(idx, w, cx);
            }
            if is_open {
                set_open_after_exec(false, w, cx);
            }
        });

        // Measure actual available width from prior prepaint for dynamic overflow (`flux_cmdbar.c:297-320`).
        let bar_bounds = mount.anchor.get();
        if self.dynamic && bar_bounds.is_none() {
            FluentAnimator::schedule_frame(window, cx);
        }
        let bar_w = bar_bounds.map(|b| f32::from(b.size.width)).unwrap_or(0.0);

        let more_w_est = CMDBAR_MORE_W;
        let moved: Vec<usize> = if self.dynamic && bar_w > 0.0 {
            let avail = (bar_w - CMDBAR_PAD_LEFT - more_w_est).max(0.0);
            compute_dynamic_moved(&self.items, self.labels, is_open, avail)
        } else {
            Vec::new()
        };

        if let Some(cb) = self.overflow_changed {
            let prev = window.use_keyed_state(bar_key, cx, |_, _| {
                std::cell::RefCell::new(Vec::<usize>::new())
            });
            let previous = prev.read(cx).replace(moved.clone());
            if previous != moved {
                let delta = crate::SelectionChanged::between(previous, moved.clone());
                if delta.changed() {
                    window.defer(cx, move |w, cx| cb(delta, w, cx));
                }
            }
        }
        let in_overflow = |idx: usize, item: &CommandBarItem| -> bool {
            item.is_secondary() || moved.contains(&idx)
        };

        handle.indices.replace(
            self.items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| (in_overflow(i, item) && !item.is_separator()).then_some(i))
                .collect(),
        );
        let has_overflow_items = self
            .items
            .iter()
            .enumerate()
            .any(|(i, it)| in_overflow(i, it) && (it.is_secondary() || !it.is_separator()));

        let has_right_labels = self.items.iter().enumerate().any(|(i, it)| {
            !in_overflow(i, it)
                && !it.is_separator()
                && it.view_for(self.labels, is_open) == AppBarView::Right
        });
        let has_bottom_labels = self.items.iter().enumerate().any(|(i, it)| {
            !in_overflow(i, it)
                && !it.is_separator()
                && matches!(
                    it.view_for(self.labels, is_open),
                    AppBarView::Full | AppBarView::Compact
                )
        });

        let content_h = if self.standalone
            || self.items.iter().enumerate().any(|(i, it)| {
                !in_overflow(i, it)
                    && !it.is_separator()
                    && it.view_for(self.labels, true) == AppBarView::Full
            }) {
            APPBAR_MIN_H
        } else {
            APPBAR_COMPACT_H
        };
        let compact_h = if has_right_labels {
            content_h
        } else {
            APPBAR_COMPACT_H
        };
        let closed_h = match self.mode {
            CommandBarClosedDisplayMode::Compact => compact_h,
            CommandBarClosedDisplayMode::Minimal => APPBAR_MINIMAL_H,
            CommandBarClosedDisplayMode::Hidden => 0.0,
        };
        let visible_h = closed_h + (content_h - closed_h) * reveal;

        let more_shown = match self.more_vis {
            CommandBarOverflowVisibility::Visible => true,
            CommandBarOverflowVisibility::Collapsed => false,
            CommandBarOverflowVisibility::Auto => {
                has_overflow_items
                    || self.mode != CommandBarClosedDisplayMode::Compact
                    || (compact_h - content_h).abs() > 0.1
                    || has_bottom_labels
            }
        };

        let viewport = window.viewport_size();
        let mut settings = CommandBarTemplateSettings {
            content_height: content_h,
            effective_overflow_button_visible: more_shown,
            overflow_content_min_width: OVF_MIN_W,
            overflow_content_max_width: OVF_MAX_W,
            overflow_content_max_height: f32::from(viewport.height) * 0.5,
            overflow_content_height: 0.,
            overflow_content_horizontal_offset: 0.,
            overflow_content_clip_rect: None,
            app_bar: AppBarTemplateSettings {
                clip_rect: bar_bounds
                    .map(|b| Bounds::new(b.origin, size(b.size.width, px(visible_h)))),
                compact_vertical_delta: content_h - compact_h,
                minimal_vertical_delta: content_h - APPBAR_MINIMAL_H,
                hidden_vertical_delta: content_h,
            },
        };
        let publish = handle.settings.bind(bar_key, window);
        publish.set(settings);
        // Build primary items row (rendered either inline when closed, or inside lifted overlay when open/animating).
        let primary_opacity = if self.mode == CommandBarClosedDisplayMode::Minimal && !is_open {
            0.0
        } else {
            1.0
        };
        let mut primary_row = div()
            .h(px(content_h))
            .opacity(primary_opacity)
            .flex()
            .items_start()
            .flex_shrink_0();

        for (idx, item) in self.items.iter().enumerate() {
            if in_overflow(idx, item) {
                continue;
            }
            let view = item.view_for(self.labels, is_open);
            if let Some(el) = self.elements.remove(&idx) {
                primary_row = primary_row.child(el.is_compact(!is_open));
                continue;
            }
            primary_row = primary_row.child(render_primary_item(
                &id_str,
                self.tabbed.is_some(),
                idx,
                item,
                self.animated_icons.get(&idx).copied(),
                view,
                content_h,
                self.enabled
                    && (is_open || self.mode == CommandBarClosedDisplayMode::Compact)
                    && (is_open || !animating),
                is_dark,
                &colors,
                on_activate.clone(),
                window,
                cx,
            ));
        }

        // Build More (`...`) button (`flux_cmdmore_record`)
        let more_h = if lifted {
            content_h
        } else if self.mode == CommandBarClosedDisplayMode::Minimal {
            APPBAR_MINIMAL_H
        } else {
            APPBAR_COMPACT_H
        };
        let more_id = ElementId::Name(format!("{id_str}-more").into());
        let more_key = anim_key(&more_id);
        let more_pressed = self.enabled
            && FluentAnimator::global(cx)
                .controls
                .get(&more_key)
                .map(|c| c.pressed)
                .unwrap_or(false);
        let more_st =
            FluentAnimator::step_control_states(more_key, self.enabled, false, false, window, cx);
        let more_fill = if !self.enabled {
            gpui::transparent_black()
        } else {
            lerp_color(
                lerp_color(
                    gpui::transparent_black(),
                    colors.subtle_fill_secondary,
                    more_st.hover,
                ),
                colors.subtle_fill_tertiary,
                more_st.press,
            )
        };
        let more_fg = if !self.enabled {
            colors.text_disabled
        } else if more_pressed {
            colors.text_secondary
        } else {
            colors.text_primary
        };

        let set_more_click = set_open.clone();
        let more_el = if more_shown {
            let inner_v = if more_h <= APPBAR_MINIMAL_H + 1.0 {
                2.0
            } else {
                6.0
            };
            let mut m = div()
                .id(more_id)
                .relative()
                .w(px(CMDBAR_MORE_W))
                .h(px(more_h))
                .flex_shrink_0()
                .child(
                    div()
                        .absolute()
                        .left(px(2.0))
                        .top(px(inner_v))
                        .w(px(CMDBAR_MORE_W - 8.0))
                        .h(px((more_h - 2.0 * inner_v).max(0.0)))
                        .rounded(px(ABB_CORNER))
                        .bg(more_fill)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(if self.standalone {
                            div()
                                .flex()
                                .gap(px(4.))
                                .children(
                                    (0..3).map(|_| div().size(px(3.)).rounded_full().bg(more_fg)),
                                )
                                .into_any_element()
                        } else {
                            font_icon("More")
                                .size(if more_h <= APPBAR_MINIMAL_H + 1.0 {
                                    16.0
                                } else {
                                    CMDBAR_MORE_GLYPH
                                })
                                .color(more_fg)
                                .into_any_element()
                        }),
                );
            if self.enabled {
                m = crate::controls::interaction::click_target_with_focus(
                    m,
                    more_key,
                    Some(mount.more.clone()),
                    window,
                    cx,
                )
                .aria_label("More commands")
                .role(gpui::Role::Button)
                .on_click(move |_, w, cx| set_more_click(!is_open, w, cx));
            }
            m.into_any_element()
        } else {
            div()
                .w(px(CMDBAR_MORE_MIN_W))
                .h(px(more_h))
                .into_any_element()
        };

        let left_slot = div()
            .flex_1()
            .h(px(content_h))
            .pl(px(CMDBAR_PAD_LEFT))
            .opacity(primary_opacity)
            .flex()
            .items_center()
            .overflow_hidden()
            .children(self.content);

        let left_slot = if self.standalone {
            left_slot.pl(px(0.)).justify_center()
        } else {
            left_slot
        };
        let bar_inner = div()
            .w_full()
            .h(px(visible_h.max(0.0)))
            .overflow_hidden()
            .flex()
            .items_start();
        let bar_inner = if self.standalone {
            bar_inner.bg(gpui::rgb(if is_dark { 0x1f1f1f } else { 0xe6e6e6 }))
        } else {
            bar_inner
        };
        let bar_inner = if let Some((align, overflow)) = self.tabbed {
            use crate::{CommandAlignment as Align, OverflowButtonAlignment as More};
            let primary_row = primary_row.pl(px(CMDBAR_PAD_LEFT));
            let bar_inner = if align == Align::Center {
                bar_inner.child(div().flex_1())
            } else {
                bar_inner
            };
            match (align, overflow) {
                (Align::End, More::Start) => {
                    bar_inner.child(more_el).child(left_slot).child(primary_row)
                }
                (Align::End, _) => bar_inner.child(left_slot).child(primary_row).child(more_el),
                (_, More::Start) => bar_inner.child(more_el).child(primary_row).child(left_slot),
                (_, More::Inline) => bar_inner.child(primary_row).child(more_el).child(left_slot),
                _ => bar_inner.child(primary_row).child(left_slot).child(more_el),
            }
        } else {
            bar_inner.child(left_slot).child(primary_row).child(more_el)
        };

        // Layout footprint is always `closed_h` (`flux_cmdbar.c:416`).
        let measured = mount.clone();
        let mut root = div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(closed_h))
            .child(anchor_bounds_tracker(bar_key))
            .child(
                gpui::canvas(
                    move |bounds, w, cx| {
                        if measured.anchor.replace(Some(bounds)) != Some(bounds) {
                            w.defer(cx, |w, _| w.refresh());
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );

        if !lifted {
            // Closed: transparent background, rendered inline (`flux_cmdbar_record.c:145`).
            root = root.child(bar_inner);
            return root;
        }

        // Open or animating: lift bar surface over surrounding layout + slide overflow popup synchronously!
        let Some(anchor) = bar_bounds else {
            FluentAnimator::schedule_frame(window, cx);
            root = root.child(bar_inner);
            return root;
        };

        let ax = f32::from(anchor.origin.x);
        let ay = f32::from(anchor.origin.y);
        let aw = f32::from(anchor.size.width).max(CMDBAR_MORE_W);

        // Build overflow rows (`flux_cmdbar_overflow.c::build_rows`)
        let mut ovf_rows: Vec<OvfRow> = Vec::new();
        let mut with_icons = false;
        let mut with_toggles = false;
        let mut max_accel_w: f32 = 0.0;
        let mut moved_count = 0;

        for (idx, it) in self.items.iter().enumerate() {
            if !it.is_secondary() && !it.is_separator() && moved.contains(&idx) {
                ovf_rows.push(OvfRow::Item(idx));
                moved_count += 1;
                with_icons = true;
                with_toggles |= it.is_toggle();
                if let CommandBarItem::Button { accel: Some(a), .. }
                | CommandBarItem::Toggle { accel: Some(a), .. } = it
                {
                    max_accel_w = max_accel_w.max(
                        AcceleratorTemplateSettings::measure(Some(a), OVF_ACCEL_SIZE, window)
                            .keyboard_accelerator_text_min_width,
                    );
                }
            }
        }
        let has_sec = self.items.iter().any(|it| it.is_secondary());
        if moved_count > 0 && has_sec {
            ovf_rows.push(OvfRow::AutoSep);
        }
        for (idx, it) in self.items.iter().enumerate() {
            if !it.is_secondary() {
                continue;
            }
            ovf_rows.push(OvfRow::Item(idx));
            if !it.is_separator() {
                with_icons = true;
                with_toggles |= it.is_toggle();
                if let CommandBarItem::Button { accel: Some(a), .. }
                | CommandBarItem::Toggle { accel: Some(a), .. } = it
                {
                    max_accel_w = max_accel_w.max(
                        AcceleratorTemplateSettings::measure(Some(a), OVF_ACCEL_SIZE, window)
                            .keyboard_accelerator_text_min_width,
                    );
                }
            }
        }

        let label_indent = if with_toggles && with_icons {
            OVF_INDENT_TWO
        } else if with_toggles || with_icons {
            OVF_INDENT_ONE
        } else {
            OVF_INDENT
        };
        let icon_left = if with_toggles {
            OVF_INDENT_ONE
        } else {
            OVF_INDENT
        };
        let accel_part = if max_accel_w > 0.0 {
            OVF_ACCEL_LEFT + max_accel_w + OVF_INDENT
        } else {
            0.0
        };

        let mut content_w: f32 = 0.0;
        for row in &ovf_rows {
            if let OvfRow::Item(idx) = row {
                if let Some(el) = self.elements.get(idx) {
                    content_w = content_w.max(el.width + 2. * OVF_INDENT);
                    continue;
                }
                if let CommandBarItem::Button { label, .. } | CommandBarItem::Toggle { label, .. } =
                    &self.items[*idx]
                {
                    let lw =
                        label_indent + label.chars().count() as f32 * 7.8 + OVF_INDENT + accel_part;
                    content_w = content_w.max(lw);
                }
            }
        }
        let mut style = self.overflow_style.unwrap_or_default();
        let dim = |length: Option<gpui::Length>, base: Pixels| {
            let Some(gpui::Length::Definite(v)) = length else {
                return None;
            };
            let v = f32::from(v.to_pixels(base.into(), window.rem_size()));
            (v.is_finite() && v > 0.).then_some(v)
        };
        let ovf_w = dim(style.size.width.take(), viewport.width)
            .unwrap_or((content_w + 2.0 * OVF_BORDER).clamp(OVF_MIN_W, OVF_MAX_W))
            .max(dim(style.min_size.width.take(), viewport.width).unwrap_or(0.))
            .min(dim(style.max_size.width.take(), viewport.width).unwrap_or(f32::MAX))
            .min(f32::from(viewport.width).max(1.));
        let item_row_h = OVF_PAD_TOP + OVF_LINE + OVF_PAD_BOT;
        let sep_row_h = ABB_SEP_W + 2.0 * OVF_SEP_PAD;
        let rows_h: f32 = ovf_rows
            .iter()
            .map(|r| match r {
                OvfRow::AutoSep => sep_row_h,
                OvfRow::Item(idx) if self.items[*idx].is_separator() => sep_row_h,
                _ => item_row_h,
            })
            .sum();
        let ovf_h = if ovf_rows.is_empty() {
            0.0
        } else {
            rows_h + 2.0 * OVF_PAD_V + 2.0 * OVF_BORDER
        };
        let max_view_h = (f32::from(viewport.height) * 0.5).max(item_row_h + 10.0);
        let ovf_view = dim(style.size.height.take(), viewport.height)
            .unwrap_or(ovf_h)
            .max(dim(style.min_size.height.take(), viewport.height).unwrap_or(0.))
            .min(dim(style.max_size.height.take(), viewport.height).unwrap_or(f32::MAX))
            .min(max_view_h);
        // Include the menu, not just the bar, when deciding which side fits.
        let above = (ay + closed_h - visible_h).max(0.);
        let below = (f32::from(viewport.height) - ay - visible_h).max(0.);
        let open_up = below < ovf_view && above > below;
        let shift_y = if open_up {
            (closed_h - content_h) * reveal
        } else {
            0.
        };
        let ovf_view = ovf_view.min(if open_up { above } else { below });
        settings.overflow_content_height = ovf_h;
        settings.overflow_content_max_height = max_view_h.min(if open_up { above } else { below });
        settings.app_bar.clip_rect = Some(Bounds::new(
            point(px(ax), px(ay + shift_y)),
            size(px(aw), px(visible_h)),
        ));
        let mut choices: Vec<(usize, FocusHandle)> = vec![];

        let bar_shell = div()
            .occlude()
            .relative()
            .w(px(aw))
            .h(px(visible_h.max(0.0)))
            .rounded(px(CMDBAR_CORNER))
            .overflow_hidden()
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.card_stroke_solid,
                Corners::all(px(CMDBAR_CORNER)),
                Edges::all(true),
            ))
            .child(bar_inner);

        let set_dismiss = set_open.clone();
        let sticky = self.sticky;

        let mut lifted_container = div()
            .relative()
            .occlude()
            .w(px(aw))
            .track_focus(&mount.panel)
            .child(bar_shell);
        if self.overlay {
            root = root.child(
                deferred(
                    anchored().position(point(px(0.), px(0.))).child(
                        div()
                            .occlude()
                            .w(viewport.width)
                            .h(viewport.height)
                            .bg(crate::rgba_bytes(0, 0, 0, 68)),
                    ),
                )
                .with_priority(19),
            );
        }
        let mut ovf_bounds = None;

        // Overflow menu popup sliding smoothly out from under/above the CommandBar (`flux_snap_cmdovf`).
        if !ovf_rows.is_empty() && ovf_view > 0.0 {
            let slide_y = (1.0 - reveal) * ovf_view * if open_up { 1.0 } else { -1.0 };
            let hover_bg = colors.subtle_fill_secondary;
            let press_bg = colors.subtle_fill_tertiary;
            let text_primary = colors.text_primary;
            let text_secondary = colors.text_secondary;
            let text_disabled = colors.text_disabled;

            let mut ovf_body = CommandBarOverflowPresenter::surface(
                ElementId::Name(format!("{id_str}-overflow").into()),
                &colors,
                self.overflow_background,
            )
            .top(px(slide_y));
            ovf_body.style().refine(&style);
            ovf_body = ovf_body
                .w(px(ovf_w))
                .h(px(ovf_view))
                .overflow_x_hidden()
                .overflow_y_scroll()
                .track_scroll(&handle.scroll);
            for (ri, row) in ovf_rows.into_iter().enumerate() {
                match row {
                    OvfRow::AutoSep => {
                        ovf_body = ovf_body.child(
                            div().w_full().flex_shrink_0().py(px(OVF_SEP_PAD)).child(
                                div()
                                    .w_full()
                                    .h(px(ABB_SEP_W))
                                    .bg(colors.divider_stroke_default),
                            ),
                        );
                    }
                    OvfRow::Item(idx) if self.elements.contains_key(&idx) => {
                        let el = self.elements.remove(&idx).unwrap();
                        ovf_body = ovf_body.child(
                            div()
                                .w_full()
                                .h(px(item_row_h))
                                .flex_none()
                                .px(px(OVF_INDENT))
                                .flex()
                                .items_center()
                                .child(el.content),
                        );
                    }
                    OvfRow::Item(idx) => match &self.items[idx] {
                        CommandBarItem::Separator { .. } => {
                            ovf_body = ovf_body.child(
                                div().w_full().flex_shrink_0().py(px(OVF_SEP_PAD)).child(
                                    div()
                                        .w_full()
                                        .h(px(ABB_SEP_W))
                                        .bg(colors.divider_stroke_default),
                                ),
                            );
                        }
                        CommandBarItem::Button {
                            label,
                            icon,
                            accel,
                            enabled,
                            ..
                        }
                        | CommandBarItem::Toggle {
                            label,
                            icon,
                            accel,
                            enabled,
                            ..
                        } => {
                            let is_toggle = self.items[idx].is_toggle();
                            let checked = matches!(
                                self.items[idx],
                                CommandBarItem::Toggle { checked: true, .. }
                            );
                            let is_enabled = self.enabled && is_open && *enabled;
                            let row_id = ElementId::Name(format!("{id_str}-ovf-{idx}").into());
                            let row_key = anim_key(&row_id);
                            let pressed = is_enabled
                                && FluentAnimator::global(cx)
                                    .controls
                                    .get(&row_key)
                                    .map(|c| c.pressed)
                                    .unwrap_or(false);
                            let fg = if !is_enabled {
                                text_disabled
                            } else if pressed {
                                text_secondary
                            } else {
                                text_primary
                            };
                            let keys_fg = if !is_enabled {
                                text_disabled
                            } else {
                                text_secondary
                            };
                            let act = on_activate.clone();

                            let mut row_el = div()
                                .id(row_id)
                                .relative()
                                .w_full()
                                .h(px(item_row_h))
                                .flex_shrink_0();

                            let mut inner_hl = div()
                                .absolute()
                                .left(px(OVF_ITEM_MARGIN))
                                .top_0()
                                .right(px(OVF_ITEM_MARGIN))
                                .bottom_0()
                                .rounded(px(ABB_CORNER))
                                .bg(if pressed {
                                    press_bg
                                } else {
                                    gpui::transparent_black()
                                });
                            if is_enabled && !pressed {
                                inner_hl = inner_hl.hover(move |s| s.bg(hover_bg));
                            }
                            row_el = row_el.child(inner_hl);

                            // Checkmark for checked toggle items (`row_check`)
                            if is_toggle && checked {
                                row_el = row_el.child(
                                    div()
                                        .absolute()
                                        .left(px(OVF_CHECK_LEFT))
                                        .top_0()
                                        .h(px(item_row_h))
                                        .w(px(14.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            font_icon("CheckMark")
                                                .size(OVF_CHECK_GLYPH - 4.0)
                                                .color(fg),
                                        ),
                                );
                            }

                            // Icon (`row_icon`)
                            if with_icons && !icon.is_empty() {
                                row_el = row_el.child(
                                    div()
                                        .absolute()
                                        .left(px(icon_left))
                                        .top_0()
                                        .h(px(item_row_h))
                                        .w(px(ABB_ICON))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(font_icon(icon.clone()).size(ABB_ICON).color(fg)),
                                );
                            }

                            // Label (`draw_item`)
                            row_el = row_el.child(
                                div()
                                    .absolute()
                                    .left(px(label_indent))
                                    .top_0()
                                    .h(px(item_row_h))
                                    .flex()
                                    .items_center()
                                    .text_size(px(OVF_LABEL_SIZE))
                                    .text_color(fg)
                                    .whitespace_nowrap()
                                    .child(label.clone()),
                            );

                            // Right-aligned accelerator text (`keys`)
                            if let Some(acc) = accel {
                                row_el = row_el.child(
                                    div()
                                        .absolute()
                                        .right(px(OVF_INDENT))
                                        .top_0()
                                        .h(px(item_row_h))
                                        .flex()
                                        .items_center()
                                        .text_size(px(OVF_ACCEL_SIZE))
                                        .text_color(keys_fg)
                                        .whitespace_nowrap()
                                        .child(acc.clone()),
                                );
                            }

                            if is_enabled {
                                let focus = window
                                    .use_keyed_state(("command-focus", row_key), cx, |_, cx| {
                                        cx.focus_handle().tab_stop(true)
                                    })
                                    .read(cx)
                                    .clone();
                                choices.push((ri, focus.clone()));
                                row_el = crate::controls::interaction::click_target_with_focus(
                                    row_el,
                                    row_key,
                                    Some(focus),
                                    window,
                                    cx,
                                )
                                .role(gpui::Role::Button)
                                .on_click(move |_, w, cx| act(idx, w, cx));
                            }
                            ovf_body = ovf_body.child(row_el);
                        }
                    },
                }
            }

            let ovf_x = (aw - ovf_w).max(-ax);
            let ovf_y = if open_up { -ovf_view } else { visible_h };
            ovf_bounds = Some(Bounds::new(
                point(px(ax + ovf_x), px(ay + shift_y + ovf_y)),
                size(px(ovf_w), px(ovf_view)),
            ));

            lifted_container = lifted_container.child(
                div()
                    .occlude()
                    .absolute()
                    .left(px(ovf_x))
                    .top(px(ovf_y))
                    .w(px(ovf_w))
                    .h(px(ovf_view))
                    .overflow_hidden()
                    .child(ovf_body),
            );
        }

        settings.overflow_content_clip_rect = ovf_bounds;
        settings.overflow_content_horizontal_offset =
            ovf_bounds.map_or(0., |b| f32::from(b.left()) - ax);
        publish.set(settings);
        handle.bounds.set(ovf_bounds.filter(|_| is_open));
        if is_open && self.enabled {
            if !was_open && let Some((_, first)) = choices.first() {
                window.focus(first, cx);
            }
            let scroll = handle.scroll.clone();
            lifted_container = lifted_container.on_key_down(move |ev, w, cx| {
                let key = ev.keystroke.key.as_str();
                if key == "escape" {
                    set_open(false, w, cx);
                    cx.stop_propagation();
                    return;
                }
                if choices.is_empty() {
                    return;
                }
                let current = choices.iter().position(|(_, fh)| fh.is_focused(w));
                let count = choices.len();
                let next = match key {
                    "home" => 0,
                    "end" => count - 1,
                    "up" => current.map_or(count - 1, |i| (i + count - 1) % count),
                    "down" => current.map_or(0, |i| (i + 1) % count),
                    _ => return,
                };
                let (row, focus) = &choices[next];
                w.focus(focus, cx);
                scroll.scroll_to_item(*row);
                cx.stop_propagation();
                w.refresh();
            });
        }
        // The overflow menu hangs outside the container's layout box, so its presses
        // would otherwise count as outside clicks and close the bar before the item fires.
        if !sticky && is_open {
            lifted_container = lifted_container.on_mouse_down_out(move |ev, w, cx| {
                if ovf_bounds.is_some_and(|b| b.contains(&ev.position)) {
                    return;
                }
                set_dismiss(false, w, cx);
            });
        }

        root = root.child(
            deferred(
                anchored()
                    .position(point(px(ax), px(ay + shift_y)))
                    .child(lifted_container),
            )
            .with_priority(20),
        );

        root
    }
}

pub fn command_bar(id: impl Into<ElementId>, items: Vec<CommandBarItem>) -> CommandBar {
    CommandBar::new(id, items)
}

/// Standalone WinUI AppBar reuses the CommandBar lifecycle, focus, animation,
/// light-dismiss and template measurements. Its sole child occupies the
/// content area to the left of the 48 DIP expand button.
#[derive(IntoElement)]
pub struct AppBar(CommandBar);
pub fn app_bar(id: impl Into<ElementId>) -> AppBar {
    let mut bar = CommandBar::new(id, vec![])
        .overflow_button_visibility(CommandBarOverflowVisibility::Visible);
    bar.standalone = true;
    AppBar(bar)
}
impl AppBar {
    pub fn content(self, child: impl IntoElement) -> Self {
        Self(self.0.content(child))
    }
    pub fn handle(self, handle: CommandBarHandle) -> Self {
        Self(self.0.handle(handle))
    }
    pub fn is_open(self, v: bool) -> Self {
        Self(self.0.open(v))
    }
    pub fn is_sticky(self, v: bool) -> Self {
        Self(self.0.sticky(v))
    }
    pub fn enabled(self, v: bool) -> Self {
        Self(self.0.enabled(v))
    }
    pub fn closed_display_mode(self, v: CommandBarClosedDisplayMode) -> Self {
        Self(self.0.closed_display_mode(v))
    }
    pub fn light_dismiss_overlay(self, v: bool) -> Self {
        Self(self.0.light_dismiss_overlay(v))
    }
    pub fn on_open(self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        Self(self.0.on_open(f))
    }
    pub fn on_opening(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self(self.0.on_opening(f))
    }
    pub fn on_opened(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self(self.0.on_opened(f))
    }
    pub fn on_closing(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self(self.0.on_closing(f))
    }
    pub fn on_closed(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self(self.0.on_closed(f))
    }
}
impl RenderOnce for AppBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_overflow_moves_trailing_items_and_adjacent_separator() {
        let items = vec![
            CommandBarItem::button("Add", "Add"),
            CommandBarItem::button("Edit", "Edit"),
            CommandBarItem::separator(),
            CommandBarItem::button("Copy", "Copy"),
            CommandBarItem::button("Cut", "Cut"),
        ];
        // Wide enough for all: 0 moved
        assert!(
            compute_dynamic_moved(&items, CommandBarLabelPosition::Right, false, 600.0).is_empty()
        );
        // Narrow enough that Cut + Copy + trailing separator must move
        let moved = compute_dynamic_moved(&items, CommandBarLabelPosition::Right, false, 180.0);
        assert!(moved.contains(&4));
        assert!(moved.contains(&3));
        assert!(moved.contains(&2));
        assert!(!moved.contains(&0));
    }
}
