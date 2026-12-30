//! WinUI 3 `ListView`: virtualized single/multi/extended selection list,
//! variable-height row measurement, sticky group headers, marquee box-select,
//! keyboard navigation & type-ahead, and WinUI 3 pill/checkbox/fill animations.
//!
//! Ported from `vendor/fluxent`:
//! - `src/controls/behavior/flux_list_view.c`
//! - `src/controls/behavior/flux_list_ranges.c`
//! - `src/controls/behavior/flux_list_band.c`
//! - `src/controls/behavior/flux_list_group.c`
//! - `src/controls/behavior/flux_list_flow.c`
//! - `src/controls/draw/flux_adv_record.c` (`list_rec_list_cell`, `list_rec_pill`, `list_rec_checkbox`)
//! - `src/controls/draw/flux_control_record.c` (`flux_list_record`, `flux_groupheader_record`)

mod item;
pub(super) mod loading;
pub use item::*;
pub(super) mod presenter;
use crate::controls::callbacks::UiEvent;
use loading::PageSource;
pub use loading::{IncrementalLoading, LoadMoreRequest, LoadingState};
pub use presenter::{
    ContainerContentChanging, CurrentItem, IncrementalLoadingTrigger, ListViewContainer,
    ListViewHandle, ListViewReorderMode, PreparedListAnimation,
};

use crate::{
    ItemsSourceView, SelectionChanged, controls::items_repeater::ItemKeys,
    controls::selection::SelectionHandler,
};
use std::{cell::RefCell, collections::HashMap, ops::Range};

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, RenderOnce, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, px,
};

use crate::controls::scroll_bar::scroll_bar;
use crate::controls::scroll_viewer::scroll_event_delta;
use crate::motion::{
    ANIM_FAST_SECS, ANIM_PRESS_SECS, Easing, FluentAnimator, SCROLL_EDGE_HOVER_PX, anim_key,
    lerp_color, lerpf,
};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

const LIST_DEFAULT_VIEW_H: f32 = 360.0;
const LIST_DEFAULT_ITEM_H: f32 = 40.0;
const LIST_DEFAULT_VAR_H: f32 = 72.0;
const LIST_GROUP_HEADER_H: f32 = 48.0;
const LIST_OVERSCAN: usize = 4;

const BAND_DELTA: f32 = 5.0;
const BAND_EDGE: f32 = 20.0;
const BAND_STEP: f32 = 24.0;
const TYPEAHEAD_WINDOW_SECS: f64 = 0.7;

type ListSelectCallback = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;
type ListItemCallback = Rc<dyn Fn(usize, ListItemState) -> AnyElement>;
type ListHeaderCallback = Rc<dyn Fn(usize) -> AnyElement>;

/// Per-row interaction state passed to custom item renderers in `ListView` and `ListBox`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ListItemState {
    pub selected: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    /// Vertical scale of the selection pill (`0.0` hidden, `1.0` resting selected).
    /// Grows in on selection and shortens on press. Stays at the selected scale
    /// while `pill_opacity` fades out, then snaps to `0.0` when that fade finishes.
    pub pill_progress: f32,
    /// Opacity of the selection pill. Fades in and out over 83ms, linearly.
    /// Deselected rows keep their height and disappear through this channel.
    pub pill_opacity: f32,
}

impl ListItemState {
    /// Animated selection-pill height in logical pixels for a bar whose resting
    /// selected height is `resting_height`. Pair the fill with `pill_opacity`:
    /// deselect fades the bar out instead of shrinking `pill_height` to zero.
    pub fn pill_height(&self, resting_height: f32) -> f32 {
        (resting_height.max(0.0) * self.pill_progress).max(0.0)
    }
}

/// Height and opacity of a WinUI 3 selection indicator
/// (`ListViewBaseItemPresenter::VisitAnimationCommand` for
/// `SelectionIndicatorVisibility`).
///
/// `extent` is in the same units as `rest_extent` (pixels, or a 0..1 scale).
#[derive(Clone, Copy, Debug)]
pub(crate) struct SelectionPillMotion {
    pub extent: f32,
    pub opacity: f32,
}

const PILL_OPACITY_KEY_SALT: u64 = 0x5049_4C4C_4F50_4143;

fn selection_pill_opacity_key(extent_key: u64) -> u64 {
    extent_key ^ PILL_OPACITY_KEY_SALT
}

fn selection_pill_extent_current(extent_key: u64, cx: &App) -> f32 {
    FluentAnimator::global(cx)
        .controls
        .get(&extent_key)
        .map(|entry| entry.scalar.current)
        .unwrap_or(0.0)
}

/// Step a selection indicator.
///
/// Selecting eases `extent` toward the resting size, or the shorter press size.
/// Deselecting holds that extent and fades opacity to 0 over 83ms (linear).
/// When the fade finishes, `extent` snaps to 0 so the next selection grows in again.
pub(crate) fn step_selection_pill(
    extent_key: u64,
    selected: bool,
    pressed: bool,
    rest_extent: f32,
    pressed_extent: f32,
    window: &mut Window,
    cx: &mut App,
) -> SelectionPillMotion {
    let opacity = FluentAnimator::step_scalar(
        selection_pill_opacity_key(extent_key),
        if selected { 1.0 } else { 0.0 },
        ANIM_FAST_SECS,
        Easing::Linear,
        window,
        cx,
    );
    let extent_dur = if pressed {
        ANIM_PRESS_SECS
    } else {
        ANIM_FAST_SECS
    };
    let extent = if selected {
        let target = if pressed { pressed_extent } else { rest_extent };
        FluentAnimator::step_scalar(extent_key, target, extent_dur, Easing::OutCubic, window, cx)
    } else if opacity <= 0.002 {
        FluentAnimator::step_scalar(extent_key, 0.0, 0.0, Easing::Linear, window, cx)
    } else {
        let frozen = selection_pill_extent_current(extent_key, cx);
        FluentAnimator::step_scalar(extent_key, frozen, extent_dur, Easing::OutCubic, window, cx)
    };
    SelectionPillMotion { extent, opacity }
}

pub(crate) fn step_selection_pill_progress(
    key: u64,
    selected: bool,
    pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> SelectionPillMotion {
    step_selection_pill(key, selected, pressed, 1.0, 0.625, window, cx)
}

/// Visual chrome applied around each row in `ListView` and `ListBox`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListItemStyle {
    /// Standard WinUI 3 item container chrome (inset hover/selection fill,
    /// selection indicator pill or multi-select checkbox, standard padding).
    #[default]
    Standard,
    /// Unstyled item container: no default fill, pill, checkbox, or inner padding.
    /// The item renderer receives `ListItemState` and draws the full row (e.g.
    /// custom cards with accent bars and status pills).
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ListHeight {
    Fixed(f32),
    Flex1,
    Fill,
    Max(f32),
}

/// Selection mode matching WinUI 3 `ListViewSelectionMode` / `XtkListSelMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListSelectionMode {
    None,
    #[default]
    Single,
    Multiple,
    Extended,
}

impl ListSelectionMode {
    pub fn is_multi(self) -> bool {
        matches!(self, Self::Multiple | Self::Extended)
    }
}

/// Sorted, merged, non-overlapping inclusive selection ranges `[first, last]`.
/// Direct port of `vendor/fluxent/src/controls/behavior/flux_list_ranges.c`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SelRanges {
    ranges: Vec<(usize, usize)>,
}

/// A compact index model. Public ranges use Rust's half-open convention.
/// Selection remains bounded even if a data source shrinks or becomes empty.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SelectionModel {
    count: usize,
    selected: SelRanges,
    anchor: Option<usize>,
}
impl SelectionModel {
    pub(crate) fn rebind(&mut self, mut value: Self) {
        value.anchor = value.anchor.or(self.anchor);
        *self = value;
    }
    pub fn anchor_index(&self) -> Option<usize> {
        self.anchor
    }
    pub(crate) fn bind_items(
        &mut self,
        count: usize,
        mode: ListSelectionMode,
        bound: Option<Self>,
    ) {
        if let Some(bound) = bound {
            self.rebind(bound);
        }
        self.set_item_count(count);
        match mode {
            ListSelectionMode::None => self.deselect_all(),
            ListSelectionMode::Single => self.keep_first(),
            _ => {}
        }
    }
    pub(crate) fn relocate(&mut self, previous: &ItemKeys, next: &ItemKeys, count: usize) {
        let anchor = self.anchor.and_then(|a| next.relocate(previous, a));
        *self = Self::from_indices(
            count,
            self.selected
                .indices()
                .filter_map(|i| next.relocate(previous, i)),
        );
        self.anchor = anchor;
    }
    pub(crate) fn keep_first(&mut self) {
        if let Some(index) = self.selected.first_selected() {
            self.selected.clear();
            self.selected.add(index, index)
        }
    }
    pub fn new(count: usize) -> Self {
        Self {
            count,
            ..Default::default()
        }
    }
    pub fn from_indices(count: usize, indices: impl IntoIterator<Item = usize>) -> Self {
        let mut model = Self::new(count);
        let mut indices = indices
            .into_iter()
            .filter(|&i| i < count)
            .collect::<Vec<_>>();
        indices.sort_unstable();
        for i in indices {
            match model.selected.ranges.last_mut() {
                Some((_, end)) if *end + 1 >= i => *end = i,
                _ => model.selected.ranges.push((i, i)),
            }
        }
        model
    }
    pub fn set_item_count(&mut self, count: usize) {
        if count < self.count {
            self.selected.cut(count, usize::MAX);
        }
        self.anchor = self.anchor.filter(|&a| a < count);
        self.count = count;
    }
    pub fn item_count(&self) -> usize {
        self.count
    }
    pub fn is_selected(&self, i: usize) -> bool {
        self.selected.contains(i)
    }
    pub fn selected_ranges(&self) -> Vec<Range<usize>> {
        self.selected
            .ranges
            .iter()
            .map(|&(a, b)| a..b + 1)
            .collect()
    }
    pub fn first_selected(&self) -> Option<usize> {
        self.selected.first_selected()
    }
    pub fn selected_indices(&self) -> Vec<usize> {
        self.selected.indices().collect()
    }
    pub fn select_range(&mut self, r: Range<usize>) {
        if r.start < r.end.min(self.count) {
            self.selected.add(r.start, r.end.min(self.count) - 1)
        }
    }
    pub fn deselect_range(&mut self, r: Range<usize>) {
        if r.start < r.end.min(self.count) {
            self.selected.cut(r.start, r.end.min(self.count) - 1)
        }
    }
    pub fn select_all(&mut self) {
        self.select_range(0..self.count);
    }
    pub fn deselect_all(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }
    pub fn select(&mut self, i: usize) {
        if i < self.count {
            self.selected.add(i, i);
            self.anchor = Some(i);
        }
    }
    pub fn deselect(&mut self, i: usize) {
        self.selected.remove(i);
    }
    pub fn invert_selection(&mut self) {
        if self.count != 0 {
            self.selected.xor(0, self.count - 1);
        }
    }
    pub fn activate(&mut self, mode: ListSelectionMode, index: usize, ctrl: bool, shift: bool) {
        if index >= self.count || mode == ListSelectionMode::None {
            return;
        }
        if mode.is_multi() && shift {
            let a = self
                .anchor
                .or_else(|| self.selected.first_selected())
                .unwrap_or(0);
            self.anchor = Some(a);
            let (lo, hi) = (a.min(index), a.max(index));
            if mode == ListSelectionMode::Extended && !ctrl {
                self.selected.clear()
            }
            if mode == ListSelectionMode::Multiple && !self.selected.contains(a) {
                self.selected.cut(lo, hi)
            } else {
                self.selected.add(lo, hi)
            }
            return;
        }
        let toggle = mode == ListSelectionMode::Multiple || ctrl;
        let remove = toggle && self.is_selected(index);
        if !toggle || !mode.is_multi() {
            self.selected.clear()
        }
        if remove {
            self.deselect(index)
        } else {
            self.select(index)
        }
        self.anchor = Some(index);
    }
}
impl SelRanges {
    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.ranges.iter().flat_map(|&(a, b)| a..=b)
    }

    fn clear(&mut self) {
        self.ranges.clear();
    }

    fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    fn contains(&self, index: usize) -> bool {
        self.ranges
            .binary_search_by(|&(a, b)| {
                if index < a {
                    std::cmp::Ordering::Greater
                } else if index > b {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }

    fn is_all(&self, count: usize) -> bool {
        count > 0 && self.ranges.len() == 1 && self.ranges[0] == (0, count - 1)
    }

    fn first_selected(&self) -> Option<usize> {
        self.ranges.first().map(|&(a, _)| a)
    }

    fn add(&mut self, first: usize, last: usize) {
        if first > last {
            return;
        }
        let mut lo = first;
        let mut hi = last;
        let mut out = Vec::with_capacity(self.ranges.len() + 1);
        let mut inserted = false;
        for &(a, b) in &self.ranges {
            if b.saturating_add(1) < lo {
                out.push((a, b));
            } else if hi.saturating_add(1) < a {
                if !inserted {
                    out.push((lo, hi));
                    inserted = true;
                }
                out.push((a, b));
            } else {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        if !inserted {
            out.push((lo, hi));
        }
        self.ranges = out;
    }

    fn cut(&mut self, lo: usize, hi: usize) {
        if lo > hi || self.ranges.is_empty() {
            return;
        }
        let mut out = Vec::with_capacity(self.ranges.len() + 1);
        for &(a, b) in &self.ranges {
            if b < lo || a > hi {
                out.push((a, b));
            } else {
                if a < lo {
                    out.push((a, lo - 1));
                }
                if b > hi {
                    out.push((hi + 1, b));
                }
            }
        }
        self.ranges = out;
    }

    fn remove(&mut self, index: usize) {
        self.cut(index, index);
    }

    fn xor(&mut self, lo: usize, hi: usize) {
        if lo > hi {
            return;
        }
        let mut cur = lo;
        let snapshot = self.ranges.clone();
        for &(a, b) in &snapshot {
            if b < cur {
                continue;
            }
            if a > hi {
                break;
            }
            if cur < a {
                self.add(cur, a - 1);
            }
            let cut_lo = cur.max(a);
            let cut_hi = hi.min(b);
            if cut_lo <= cut_hi {
                self.cut(cut_lo, cut_hi);
            }
            if b >= hi {
                return;
            }
            cur = b + 1;
        }
        if cur <= hi {
            self.add(cur, hi);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BandState {
    #[default]
    None,
    Starting,
    Active,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BandMode {
    #[default]
    Replace,
    Extend,
    Invert,
}

#[derive(Clone, Copy, Debug)]
struct BandRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct ListRuntime {
    scroll: ScrollHandle,
    focus: FocusHandle,
    width: f32,
    viewport_h: f32,
    hover_item: Option<usize>,
    pressed_item: Option<usize>,
    focused_row: i32,
    keyboard_focus: bool,
    // Multi / Extended control-retained selection
    ranges: SelRanges,
    count: usize,
    keys: Option<Rc<ItemKeys>>,
    anchor: Option<usize>,
    // Marquee / rubber-band selection
    band: BandState,
    band_mode: BandMode,
    band_start_x: f32,
    band_start_content_y: f32,
    band_cur_x: f32,
    band_cur_viewport_y: f32,
    band_prev: SelRanges,
    // Variable-height row measurements
    measured_width: f32,
    row_heights: HashMap<usize, f32>,
    measured_sum: f64,
    scroll_request: Option<usize>,
    loading_count: Option<usize>,
    // Type-ahead
    type_buf: String,
    type_time: f64,
}

#[derive(Default)]
struct ListViewStore {
    states: HashMap<u64, ListRuntime>,
}

impl Global for ListViewStore {}

#[derive(Clone)]
struct ListRuntimeSnapshot {
    focus: FocusHandle,
    width: f32,
    hover_item: Option<usize>,
    pressed_item: Option<usize>,
    focused_row: i32,
    keyboard_focus: bool,
    ranges: SelRanges,
    band_rect: Option<BandRect>,
}

impl ListViewStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn ensure_entry(key: u64, cx: &mut App) {
        Self::ensure(cx);
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus = cx.focus_handle();
            let scroll = ScrollHandle::new();
            cx.global_mut::<Self>().states.insert(
                key,
                ListRuntime {
                    scroll,
                    focus,
                    width: 0.0,
                    viewport_h: 0.0,
                    hover_item: None,
                    pressed_item: None,
                    focused_row: -1,
                    keyboard_focus: false,
                    ranges: SelRanges::default(),
                    count: 0,
                    keys: None,
                    anchor: None,
                    band: BandState::None,
                    band_mode: BandMode::Replace,
                    band_start_x: 0.0,
                    band_start_content_y: 0.0,
                    band_cur_x: 0.0,
                    band_cur_viewport_y: 0.0,
                    band_prev: SelRanges::default(),
                    measured_width: 0.0,
                    row_heights: HashMap::new(),
                    measured_sum: 0.0,
                    scroll_request: None,
                    loading_count: None,
                    type_buf: String::new(),
                    type_time: 0.0,
                },
            );
        }
    }

    fn snapshot(key: u64, scroll_y: f32, viewport_h: f32, cx: &mut App) -> ListRuntimeSnapshot {
        Self::ensure_entry(key, cx);
        let st = &cx.global::<Self>().states[&key];
        let band_rect = if st.band == BandState::Active && st.width > 1.0 {
            let oy = st.band_start_content_y - scroll_y;
            let x0 = st.band_start_x.min(st.band_cur_x).clamp(0.0, st.width);
            let x1 = st.band_start_x.max(st.band_cur_x).clamp(0.0, st.width);
            let y0 = oy.min(st.band_cur_viewport_y).clamp(0.0, viewport_h);
            let y1 = oy.max(st.band_cur_viewport_y).clamp(0.0, viewport_h);
            if x1 > x0 && y1 > y0 {
                Some(BandRect {
                    x: x0,
                    y: y0,
                    w: x1 - x0,
                    h: y1 - y0,
                })
            } else {
                None
            }
        } else {
            None
        };
        ListRuntimeSnapshot {
            focus: st.focus.clone(),
            width: st.width,
            hover_item: st.hover_item,
            pressed_item: st.pressed_item,
            focused_row: st.focused_row,
            keyboard_focus: st.keyboard_focus,
            ranges: st.ranges.clone(),
            band_rect,
        }
    }

    fn note_size(key: u64, width: f32, height: f32, variable_height: bool, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        let mut changed = false;
        if width > 1.0 && (st.width - width).abs() > 0.5 {
            let first_width = st.width <= 1.0;
            if variable_height && (st.measured_width - width).abs() > 1.0 {
                st.measured_width = width;
                st.row_heights.clear();
                st.measured_sum = 0.0;
                changed = true;
            }
            // Later 1px changes are scrollbar / pixel-snap feedback. Refreshing
            // on those re-enters layout and the list visibly shakes under the pointer.
            if first_width {
                changed = true;
            }
            st.width = width;
        }
        if height > 1.0 && (st.viewport_h - height).abs() > 0.5 {
            let first_height = st.viewport_h <= 1.0;
            if first_height {
                changed = true;
            }
            st.viewport_h = height;
        }
        changed
    }

    fn stored_height(key: u64, cx: &App) -> f32 {
        cx.global::<Self>()
            .states
            .get(&key)
            .map(|st| st.viewport_h)
            .unwrap_or(0.0)
    }

    fn record_row_heights(
        key: u64,
        heights: &[(usize, f32)],
        min_row_h: f32,
        cx: &mut App,
    ) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        let mut changed = false;
        for &(row, h) in heights {
            let h = h.max(min_row_h);
            if let Some(&prev) = st.row_heights.get(&row) {
                if (prev - h).abs() > 0.5 {
                    st.measured_sum += (h - prev) as f64;
                    st.row_heights.insert(row, h);
                    changed = true;
                }
            } else {
                st.measured_sum += h as f64;
                st.row_heights.insert(row, h);
                changed = true;
            }
        }
        changed
    }

    fn row_height_cached(key: u64, row: usize, fallback: f32, cx: &App) -> f32 {
        cx.global::<Self>()
            .states
            .get(&key)
            .and_then(|st| st.row_heights.get(&row).copied())
            .unwrap_or(fallback)
    }

    fn set_hover(key: u64, hover: Option<usize>, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.hover_item == hover {
            false
        } else {
            st.hover_item = hover;
            true
        }
    }

    fn set_pressed(key: u64, pressed: Option<usize>, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.pressed_item = pressed;
        }
    }

    fn take_pressed(key: u64, cx: &mut App) -> Option<usize> {
        cx.global_mut::<Self>()
            .states
            .get_mut(&key)
            .and_then(|st| st.pressed_item.take())
    }

    fn set_focused_row(key: u64, row: i32, by_keyboard: bool, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.focused_row = row;
            st.keyboard_focus = by_keyboard;
        }
    }

    fn clear_keyboard_focus(key: u64, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.keyboard_focus = false;
        }
    }

    fn focused_row(key: u64, cx: &App) -> i32 {
        cx.global::<Self>()
            .states
            .get(&key)
            .map(|st| st.focused_row)
            .unwrap_or(-1)
    }

    fn band_state(key: u64, cx: &App) -> BandState {
        cx.global::<Self>()
            .states
            .get(&key)
            .map(|st| st.band)
            .unwrap_or(BandState::None)
    }
}

/// Geometry helper covering fixed-height, grouped (sticky header), and variable-height lists.
#[derive(Clone)]
struct ListGeom {
    count: usize,
    item_h: Option<f32>,
    avg_h: f32,
    gap: f32,
    groups: Vec<usize>,
    group_row: Vec<usize>,
    group_item: Vec<usize>,
    total_rows: usize,
}

#[derive(Clone, Copy, Debug)]
struct StickyHeader {
    row: usize,
    group: usize,
    content_y: f32,
    bottom_y: f32,
}

impl ListGeom {
    fn build(
        count: usize,
        item_h: Option<f32>,
        avg_h: f32,
        min_row_h: f32,
        gap: f32,
        groups: &[i32],
    ) -> Self {
        let mut group_sizes = Vec::with_capacity(groups.len());
        let mut group_row = Vec::with_capacity(groups.len());
        let mut group_item = Vec::with_capacity(groups.len());
        let mut row = 0usize;
        let mut item = 0usize;
        for &g in groups {
            let sz = g.max(0) as usize;
            group_sizes.push(sz);
            group_row.push(row);
            group_item.push(item);
            row += 1 + sz;
            item += sz;
        }
        let eff_count = if !groups.is_empty() && count == 0 {
            item
        } else {
            count
        };
        let total_rows = if groups.is_empty() { eff_count } else { row };
        Self {
            count: eff_count,
            item_h,
            avg_h: avg_h.max(min_row_h.max(1.0)),
            gap: gap.max(0.0),
            groups: group_sizes,
            group_row,
            group_item,
            total_rows,
        }
    }

    fn is_grouped(&self) -> bool {
        !self.groups.is_empty()
    }

    fn is_variable(&self) -> bool {
        self.item_h.is_none() && !self.is_grouped()
    }

    fn fixed_item_h(&self) -> f32 {
        self.item_h.unwrap_or(LIST_DEFAULT_ITEM_H)
    }

    fn group_of_row(&self, row: usize) -> Option<usize> {
        if !self.is_grouped() || row >= self.total_rows {
            return None;
        }
        let idx = self.group_row.partition_point(|&r| r <= row);
        Some(idx.saturating_sub(1))
    }

    fn is_header_row(&self, row: usize) -> bool {
        self.group_of_row(row)
            .map(|g| self.group_row[g] == row)
            .unwrap_or(false)
    }

    fn item_of_row(&self, row: usize) -> Option<usize> {
        if row >= self.total_rows {
            return None;
        }
        if !self.is_grouped() {
            return Some(row);
        }
        let g = self.group_of_row(row)?;
        if row == self.group_row[g] {
            None
        } else {
            let idx = self.group_item[g] + (row - self.group_row[g] - 1);
            (idx < self.count).then_some(idx)
        }
    }

    fn row_of_item(&self, item: usize) -> usize {
        if !self.is_grouped() {
            return item.min(self.total_rows.saturating_sub(1));
        }
        let mut g = self
            .group_item
            .partition_point(|&it| it <= item)
            .saturating_sub(1);
        while g > 0 && self.groups[g] == 0 && self.group_item[g] == item {
            g -= 1;
        }
        while g + 1 < self.groups.len() && item >= self.group_item[g] + self.groups[g] {
            g += 1;
        }
        self.group_row[g] + 1 + item.saturating_sub(self.group_item[g])
    }

    fn row_h(&self, row: usize, key: u64, cx: &App) -> f32 {
        if self.is_grouped() {
            if self.is_header_row(row) {
                LIST_GROUP_HEADER_H
            } else {
                self.fixed_item_h()
            }
        } else if let Some(h) = self.item_h {
            h
        } else {
            ListViewStore::row_height_cached(key, row, self.avg_h, cx)
        }
    }

    fn fixed_row_y(&self, row: usize) -> f32 {
        row as f32 * (self.fixed_item_h() + self.gap)
    }

    fn fixed_extent(&self) -> f32 {
        if self.total_rows == 0 {
            return 0.0;
        }
        self.total_rows as f32 * self.fixed_item_h() + (self.total_rows - 1) as f32 * self.gap
    }

    fn fixed_row_at_y(&self, y: f32) -> Option<usize> {
        if self.total_rows == 0 || y < 0.0 {
            return None;
        }
        let h = self.fixed_item_h();
        let stride = h + self.gap;
        if stride <= 0.0 {
            return None;
        }
        let row = (y / stride).floor() as usize;
        if row >= self.total_rows {
            return None;
        }
        let local_y = y - row as f32 * stride;
        (local_y < h).then_some(row)
    }

    fn fixed_row_clamped_at_y(&self, y: f32) -> usize {
        if self.total_rows == 0 || y <= 0.0 {
            return 0;
        }
        let stride = (self.fixed_item_h() + self.gap).max(1.0);
        ((y / stride).floor() as usize).min(self.total_rows - 1)
    }

    /// Y offset of `row` in content coordinates.
    fn row_y(&self, row: usize, key: u64, cx: &App) -> f32 {
        let gap_before = row as f32 * self.gap;
        if !self.is_grouped() {
            if self.item_h.is_some() {
                return self.fixed_row_y(row);
            }
            // Variable-height: average estimate + delta for measured rows before `row`.
            let base = row as f32 * self.avg_h + gap_before;
            let Some(st) = cx.global::<ListViewStore>().states.get(&key) else {
                return base;
            };
            let mut delta = 0.0f64;
            for (&r, &h) in &st.row_heights {
                if r < row {
                    delta += (h - self.avg_h) as f64;
                }
            }
            return (base as f64 + delta).max(0.0) as f32;
        }
        let headers_before = self.group_row.partition_point(|&r| r < row);
        let items_before = row.saturating_sub(headers_before);
        headers_before as f32 * LIST_GROUP_HEADER_H
            + items_before as f32 * self.fixed_item_h()
            + gap_before
    }

    fn extent(&self, key: u64, cx: &App) -> f32 {
        if self.total_rows == 0 {
            return 0.0;
        }
        let total_gap = (self.total_rows - 1) as f32 * self.gap;
        if !self.is_grouped() {
            if self.item_h.is_some() {
                return self.fixed_extent();
            }
            let base = self.total_rows as f64 * self.avg_h as f64 + total_gap as f64;
            let Some(st) = cx.global::<ListViewStore>().states.get(&key) else {
                return base as f32;
            };
            let mut delta = 0.0f64;
            for (&r, &h) in &st.row_heights {
                if r < self.total_rows {
                    delta += (h - self.avg_h) as f64;
                }
            }
            return (base + delta).max(0.0) as f32;
        }
        let headers = self.groups.len();
        let items = self.total_rows.saturating_sub(headers);
        headers as f32 * LIST_GROUP_HEADER_H + items as f32 * self.fixed_item_h() + total_gap
    }

    /// Row under the pointer, treating the gap after a row as still that row.
    /// `row_at_y` returns `None` inside the gap; using that for hover makes the
    /// highlight drop out and, if layout shifts at all, the pointer falls back
    /// onto the row and the highlight returns — a visible shake.
    fn row_for_pointer(&self, y: f32, key: u64, cx: &App) -> Option<usize> {
        if self.total_rows == 0 || y < 0.0 {
            return None;
        }
        let last = self.total_rows - 1;
        let end = self.row_y(last, key, cx) + self.row_h(last, key, cx);
        if y >= end {
            return None;
        }
        Some(self.row_clamped_at_y(y, key, cx))
    }

    fn row_at_y(&self, y: f32, key: u64, cx: &App) -> Option<usize> {
        if self.total_rows == 0 || y < 0.0 {
            return None;
        }
        if !self.is_grouped() {
            if self.item_h.is_some() {
                return self.fixed_row_at_y(y);
            }
            // Binary search over row_y for variable-height rows
            let mut lo = 0usize;
            let mut hi = self.total_rows;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let ry = self.row_y(mid, key, cx);
                let rh = self.row_h(mid, key, cx);
                if y < ry {
                    hi = mid;
                } else if y >= ry + rh {
                    if y < ry + rh + self.gap {
                        return None;
                    }
                    lo = mid + 1;
                } else {
                    return Some(mid);
                }
            }
            return None;
        }
        // Grouped: binary search over rows
        let mut lo = 0usize;
        let mut hi = self.total_rows;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let ry = self.row_y(mid, key, cx);
            let rh = self.row_h(mid, key, cx);
            if y < ry {
                hi = mid;
            } else if y >= ry + rh {
                if y < ry + rh + self.gap {
                    return None;
                }
                lo = mid + 1;
            } else {
                return Some(mid);
            }
        }
        None
    }

    fn row_clamped_at_y(&self, y: f32, key: u64, cx: &App) -> usize {
        if self.total_rows == 0 || y <= 0.0 {
            return 0;
        }
        if !self.is_grouped() && self.item_h.is_some() {
            return self.fixed_row_clamped_at_y(y);
        }
        // Binary search for the last row with row_y(r) <= y (handles gaps accurately).
        let mut lo = 0usize;
        let mut hi = self.total_rows;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.row_y(mid, key, cx) <= y {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo.saturating_sub(1).min(self.total_rows - 1)
    }

    fn visible_range(&self, scroll_y: f32, viewport_h: f32, key: u64, cx: &App) -> (usize, usize) {
        if self.total_rows == 0 {
            return (0, 0);
        }
        let first = self
            .row_clamped_at_y(scroll_y, key, cx)
            .saturating_sub(LIST_OVERSCAN);
        let last = (self.row_clamped_at_y(scroll_y + viewport_h, key, cx) + LIST_OVERSCAN)
            .min(self.total_rows - 1);
        (first, last)
    }

    /// Compute the sticky group header for `scroll_y`, matching `flux_list_stick`.
    fn sticky_header(&self, scroll_y: f32, key: u64, cx: &App) -> Option<StickyHeader> {
        if !self.is_grouped() || scroll_y <= 0.5 {
            return None;
        }
        // Find the last group whose header logical_y <= scroll_y.
        let mut chosen = None;
        for g in 0..self.groups.len() {
            let hrow = self.group_row[g];
            let hy = self.row_y(hrow, key, cx);
            if hy <= scroll_y {
                chosen = Some((g, hrow, hy));
            } else {
                break;
            }
        }
        let (g, hrow, hy) = chosen?;
        let next_group_y = if g + 1 < self.groups.len() {
            self.row_y(self.group_row[g + 1], key, cx)
        } else {
            self.extent(key, cx)
        };
        let stuck_y = scroll_y.min(next_group_y - LIST_GROUP_HEADER_H).max(hy);
        Some(StickyHeader {
            row: hrow,
            group: g,
            content_y: stuck_y,
            bottom_y: stuck_y + LIST_GROUP_HEADER_H,
        })
    }
}

fn list_read_scroll(handle: &ScrollHandle, extent: f32, view_h: f32) -> f32 {
    let max_scroll = (extent - view_h).max(0.0);
    (-f32::from(handle.offset().y)).clamp(0.0, max_scroll)
}

fn list_scroll_to_row(
    skey: u64,
    handle: &ScrollHandle,
    geom: &ListGeom,
    row: usize,
    view_h: f32,
    key: u64,
    window: &mut Window,
    cx: &mut App,
) {
    let extent = geom.extent(key, cx);
    let cur = list_read_scroll(handle, extent, view_h);
    let y = geom.row_y(row, key, cx);
    let h = geom.row_h(row, key, cx);
    let mut target = cur;
    if y < cur {
        target = y;
    } else if y + h > cur + view_h {
        target = y + h - view_h;
    }
    let max_scroll = (extent - view_h).max(0.0);
    target = target.clamp(0.0, max_scroll);
    if (target - cur).abs() > 0.5 {
        FluentAnimator::scroll_set_immediate(skey, None, Some(target), window, cx);
    }
}

/// Apply WinUI 3 / `flux_list_view.c` selection gestures.
fn apply_selection(
    key: u64,
    mode: ListSelectionMode,
    count: usize,
    controlled_selected: Option<usize>,
    index: usize,
    ctrl: bool,
    shift: bool,
    on_select: &Option<ListSelectCallback>,
    window: &mut Window,
    cx: &mut App,
) {
    match mode {
        ListSelectionMode::None => {}
        ListSelectionMode::Single => {
            let next = if ctrl && controlled_selected == Some(index) {
                None
            } else {
                Some(index)
            };
            if let Some(cb) = on_select {
                cb(next, window, cx);
            }
        }
        ListSelectionMode::Multiple | ListSelectionMode::Extended => {
            let st = cx
                .global_mut::<ListViewStore>()
                .states
                .get_mut(&key)
                .unwrap();
            let mut model = SelectionModel {
                count,
                selected: std::mem::take(&mut st.ranges),
                anchor: st.anchor,
            };
            model.activate(mode, index, ctrl, shift);
            st.ranges = model.selected;
            st.anchor = model.anchor;
            if let Some(cb) = on_select {
                cb(Some(index), window, cx);
            }
        }
    }
}

fn select_all_toggle(
    key: u64,
    mode: ListSelectionMode,
    count: usize,
    on_select: &Option<ListSelectCallback>,
    window: &mut Window,
    cx: &mut App,
) {
    if !mode.is_multi() || count == 0 {
        return;
    }
    let lead = {
        let st = cx
            .global_mut::<ListViewStore>()
            .states
            .get_mut(&key)
            .unwrap();
        let all = st.ranges.is_all(count);
        st.ranges.clear();
        if all {
            None
        } else {
            st.ranges.add(0, count - 1);
            Some(count - 1)
        }
    };
    if let Some(cb) = on_select {
        cb(lead, window, cx);
    }
}

/// Exact WinUI 3 `list_item_fill` color logic from `flux_adv_record.c:43-53`.
fn list_item_fill_color(
    colors: &FluentThemeColors,
    selected: bool,
    hovered: bool,
    pressed: bool,
) -> Hsla {
    if pressed {
        return if selected {
            colors.subtle_fill_secondary
        } else {
            colors.subtle_fill_tertiary
        };
    }
    if selected && hovered {
        return colors.subtle_fill_tertiary;
    }
    if hovered || selected {
        return colors.subtle_fill_secondary;
    }
    gpui::transparent_black()
}

/// WinUI 3 animated multi-select checkbox matching `CheckBox` and `TreeView`:
/// 4-channel state color interpolation + 3-point vector checkmark stroke trim
/// animation (`19/60s` draw-on, `4/60s` erase-off via `FluentAnimator::step_check_trim`).
fn render_list_checkbox(
    cb_key: u64,
    colors: &FluentThemeColors,
    checked: bool,
    hovered: bool,
    pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    FluentAnimator::set_hovered(cb_key, hovered, window, cx);
    FluentAnimator::set_pressed(cb_key, pressed, window, cx);
    let st = FluentAnimator::step_control_states(cb_key, true, false, checked, window, cx);
    let (trim_from, trim_to) = FluentAnimator::step_check_trim(cb_key, checked, window, cx);

    let off_bg = lerp_color(
        lerp_color(
            colors.ctrl_alt_fill_secondary,
            colors.ctrl_alt_fill_tertiary,
            st.hover,
        ),
        colors.ctrl_alt_fill_quarternary,
        st.press,
    );
    let on_bg = lerp_color(
        lerp_color(colors.accent_default, colors.accent_secondary, st.hover),
        colors.accent_tertiary,
        st.press,
    );
    let box_bg = lerp_color(off_bg, on_bg, st.check);
    let off_stroke = lerp_color(
        colors.ctrl_strong_stroke_default,
        colors.ctrl_strong_stroke_disabled,
        st.press,
    );
    let box_border = lerp_color(off_stroke, on_bg, st.check);
    let glyph_fg = lerp_color(
        colors.text_on_accent_primary,
        colors.text_on_accent_secondary,
        st.press,
    );

    let check_canvas = canvas(
        |_bounds, _w, _cx| (),
        move |bounds, _, window, _cx| {
            if trim_to <= trim_from + 0.001 {
                return;
            }
            let bx = f32::from(bounds.origin.x);
            let by = f32::from(bounds.origin.y);
            let sz = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let check_map = |v: f32, origin: f32| -> f32 {
                let c = (v * 0.7 + origin - 24.0) * 1.05 + 24.0;
                c * sz / 48.0
            };
            let stroke_w = 4.0 * 0.7 * 1.05 * sz / 48.0;

            const PTS: [(f32, f32); 3] = [(-15.172, 0.016), (-5.0, 10.188), (15.337, -10.337)];
            let x = [
                bx + check_map(PTS[0].0, 24.0),
                bx + check_map(PTS[1].0, 24.0),
                bx + check_map(PTS[2].0, 24.0),
            ];
            let y = [
                by + check_map(PTS[0].1, 23.0) + 1.0,
                by + check_map(PTS[1].1, 23.0) + 1.0,
                by + check_map(PTS[2].1, 23.0) + 1.0,
            ];
            let l0 = (x[1] - x[0]).hypot(y[1] - y[0]);
            let l1 = (x[2] - x[1]).hypot(y[2] - y[1]);
            let total = l0 + l1;
            let s0 = trim_from * total;
            let s1 = trim_to * total;
            let starts = [0.0, l0];
            let lengths = [l0, l1];

            for seg in 0..2 {
                let base = starts[seg];
                let len = lengths[seg].max(1e-4);
                let a = ((s0 - base) / len).clamp(0.0, 1.0);
                let e = ((s1 - base) / len).clamp(0.0, 1.0);
                if e <= a {
                    continue;
                }
                let ax = lerpf(x[seg], x[seg + 1], a);
                let ay = lerpf(y[seg], y[seg + 1], a);
                let ex = lerpf(x[seg], x[seg + 1], e);
                let ey = lerpf(y[seg], y[seg + 1], e);
                let mut pb = PathBuilder::stroke(px(stroke_w));
                pb.move_to(point(px(ax), px(ay)));
                pb.line_to(point(px(ex), px(ey)));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, glyph_fg);
                }
            }
        },
    )
    .size(px(metrics::CHECKBOX_SIZE));

    div()
        .size(px(metrics::CHECKBOX_SIZE))
        .rounded(px(metrics::CHECKBOX_CORNER))
        .bg(box_bg)
        .border_1()
        .border_color(box_border)
        .flex()
        .items_center()
        .justify_center()
        .child(check_canvas)
        .into_any_element()
}

fn list_place(
    y: f32,
    w: f32,
    h: Option<f32>,
    min_h: Option<f32>,
    clip_top: f32,
    child: impl IntoElement,
) -> AnyElement {
    // Stretch to the canvas. A cached pixel width can be a frame ahead of the
    // scrollport and forces a horizontal scrollbar, which then changes the
    // vertical layout and shakes the rows.
    let _ = w;
    let mut wrap = div().absolute().left_0().right_0();
    if let Some(fixed_h) = h {
        if clip_top <= 0.5 {
            wrap = wrap.top(px(y)).h(px(fixed_h)).child(child);
        } else if clip_top >= fixed_h - 0.5 {
            return div().into_any_element();
        } else {
            wrap = wrap
                .top(px(y + clip_top))
                .h(px(fixed_h - clip_top))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(-clip_top))
                        .h(px(fixed_h))
                        .child(child),
                );
        }
    } else {
        wrap = wrap.top(px(y));
        if let Some(mh) = min_h {
            wrap = wrap.min_h(px(mh));
        }
        wrap = wrap.child(child);
    }
    wrap.into_any_element()
}

/// Render a WinUI 3 `ListViewHeaderItem` matching `flux_groupheader_init` & `flux_groupheader_record`.
fn render_group_header(
    colors: &FluentThemeColors,
    focused: bool,
    content: Option<AnyElement>,
) -> AnyElement {
    let mut header = div()
        .relative()
        .w_full()
        .h(px(LIST_GROUP_HEADER_H))
        .pl(px(12.0))
        .pr(px(12.0))
        .pt(px(8.0))
        .pb(px(13.0))
        .flex()
        .flex_col()
        .items_start()
        .justify_center()
        .text_size(px(20.0))
        .text_color(colors.text_primary);

    if let Some(el) = content {
        header = header.child(el);
    }

    // Bottom divider: {x+12, y+h-5, w-24, 1}, color base_low
    header = header.child(
        div()
            .absolute()
            .left(px(12.0))
            .right(px(12.0))
            .bottom(px(4.0))
            .h(px(1.0))
            .bg(colors.base_low),
    );

    if focused {
        header = header.child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(4.0))
                .border_1()
                .border_color(colors.focus_stroke_outer),
        );
    }

    header.into_any_element()
}

/// Render a WinUI 3 `ListViewItem` matching `list_rec_list_cell`, `list_rec_pill`,
/// and `list_rec_checkbox` in `flux_adv_record.c`, with per-frame Fluent animations.
#[allow(clippy::too_many_arguments)]
fn render_list_item(
    list_id: &str,
    item_idx: usize,
    row_h: f32,
    fixed_h: bool,
    selected: bool,
    multi: bool,
    show_pill: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
    colors: &FluentThemeColors,
    content: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let bg_key = anim_key(&ElementId::Name(format!("{list_id}-rbg-{item_idx}").into()));
    let target_bg = list_item_fill_color(colors, selected, hovered, pressed);
    let bg_dur = if pressed {
        ANIM_PRESS_SECS
    } else {
        ANIM_FAST_SECS
    };
    let anim_bg = FluentAnimator::step_color(bg_key, target_bg, bg_dur, Easing::Linear, window, cx);

    let pad_left = if multi { 44.0 } else { 16.0 };

    let mut cell = div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .justify_center()
        .pl(px(pad_left))
        .pr(px(12.0))
        .text_size(px(14.0))
        .text_color(colors.text_primary);

    if fixed_h {
        cell = cell.h(px(row_h));
    } else {
        cell = cell.min_h(px(LIST_DEFAULT_ITEM_H));
    }

    // Inset rounded fill: {x+4, y+2, w-8, h-4}, radius 4px
    if anim_bg.a > 0.002 {
        cell = cell.child(
            div()
                .absolute()
                .left(px(4.0))
                .right(px(4.0))
                .top(px(2.0))
                .bottom(px(2.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(anim_bg),
        );
    }

    // Single-select accent indicator: x+4, w=3, radius=1.5, h=max(16, row_h-40), -6 when pressed.
    // Deselect keeps that height and fades opacity (WinUI 3 selection indicator).
    if !multi {
        if show_pill {
            let base_pill_h = if row_h <= 16.0 {
                row_h
            } else {
                (row_h - 40.0).max(16.0)
            };
            let pill_key = anim_key(&ElementId::Name(
                format!("{list_id}-rpill-{item_idx}").into(),
            ));
            let pill = step_selection_pill(
                pill_key,
                selected,
                pressed,
                base_pill_h,
                (base_pill_h - 6.0).max(3.0),
                window,
                cx,
            );
            if pill.extent > 0.5 && pill.opacity > 0.002 {
                cell = cell.child(
                    div()
                        .absolute()
                        .left(px(4.0))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .w(px(3.0))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .w(px(3.0))
                                .h(px(pill.extent))
                                .rounded(px(1.5))
                                .bg(colors.accent_default.opacity(pill.opacity)),
                        ),
                );
            }
        }
    } else {
        // Multi-select checkbox: {x+14, centered vertically, 20x20} with WinUI 3 check trim motion
        let cb_key = anim_key(&ElementId::Name(format!("{list_id}-rcb-{item_idx}").into()));
        let box_el = render_list_checkbox(cb_key, colors, selected, hovered, pressed, window, cx);
        cell = cell.child(
            div()
                .absolute()
                .left(px(14.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(px(metrics::CHECKBOX_SIZE))
                .flex()
                .items_center()
                .child(box_el),
        );
    }

    // Keyboard focus visual (outset 3px around `ib` so it never covers the 3px selection pill)
    if focused {
        cell = cell.child(
            div()
                .absolute()
                .left(px(1.0))
                .right(px(1.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .rounded(px(metrics::CORNER_RADIUS + 2.0))
                .border_2()
                .border_color(colors.focus_stroke_outer)
                .child(
                    div()
                        .size_full()
                        .rounded(px(metrics::CORNER_RADIUS))
                        .border_1()
                        .border_color(colors.focus_stroke_inner),
                ),
        );
    }

    cell.child(content).into_any_element()
}

/// Render an unstyled custom `ListView` row with no default fill or inner padding.
/// When `pill` is `Some((height, opacity))` and both are visible, overlays the
/// WinUI 3 3px accent selection pill centered vertically on the leading edge.
fn render_custom_list_item(
    row_h: f32,
    fixed_h: bool,
    pill: Option<(f32, f32)>,
    accent: Hsla,
    content: AnyElement,
) -> AnyElement {
    let mut cell = div().relative().w_full().flex().flex_col();
    if fixed_h {
        cell = cell.h(px(row_h));
    }
    cell = cell.child(content);
    if let Some((ph, opacity)) = pill {
        if ph > 0.5 && opacity > 0.002 {
            cell = cell.child(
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
                            .h(px(ph))
                            .rounded(px(1.5))
                            .bg(accent.opacity(opacity)),
                    ),
            );
        }
    }
    cell.into_any_element()
}

#[derive(Clone)]
struct ListSpec {
    count: usize,
    item_h: Option<f32>,
    height_mode: ListHeight,
    item_style: ListItemStyle,
    selection_pill: Option<bool>,
    gap: f32,
    sel_mode: ListSelectionMode,
    rect_select: bool,
    groups: Vec<i32>,
    names: Rc<Vec<String>>,
}

impl ListSpec {
    fn min_row_h(&self) -> f32 {
        match self.item_style {
            ListItemStyle::Standard => LIST_DEFAULT_ITEM_H,
            ListItemStyle::Custom => 1.0,
        }
    }

    fn geom(&self, avg_h: f32) -> ListGeom {
        ListGeom::build(
            self.count,
            self.item_h,
            avg_h,
            self.min_row_h(),
            self.gap,
            &self.groups,
        )
    }

    fn resolve_view_h(&self, handle: &ScrollHandle, stored_h: f32, extent: f32) -> f32 {
        match self.height_mode {
            ListHeight::Fixed(h) => h.max(1.0),
            ListHeight::Flex1 | ListHeight::Fill => {
                let live = f32::from(handle.bounds().size.height);
                if live > 1.0 {
                    live
                } else if stored_h > 1.0 {
                    stored_h
                } else {
                    LIST_DEFAULT_VIEW_H
                }
            }
            ListHeight::Max(mh) => {
                let mh = mh.max(1.0);
                let live = f32::from(handle.bounds().size.height);
                if live > 1.0 {
                    live.min(mh)
                } else if stored_h > 1.0 {
                    stored_h.min(mh)
                } else {
                    extent.min(mh).max(1.0)
                }
            }
        }
    }
}

/// WinUI 3 `ListView`: virtualized single/multi/extended selection list,
/// variable-height rows, sticky group headers, marquee box-selection, and
/// Fluent micro-animations.
#[derive(IntoElement)]
pub struct ListView {
    presenter: presenter::Presenter,
    drag: crate::controls::item_drag::ItemDrag<usize>,
    id: ElementId,
    spec: ListSpec,
    selected: Option<usize>,
    on_select: Option<ListSelectCallback>,
    render_item: ListItemCallback,
    render_header: Option<ListHeaderCallback>,
    selection: Option<SelectionModel>,
    keys: Option<Rc<ItemKeys>>,
    key_changed: Option<SelectionHandler<gpui::SharedString>>,
    controlled: bool,
    changed: Option<SelectionHandler>,
    click: Option<UiEvent<usize>>,
    enabled: bool,
    show_checks: bool,
    follows_focus: bool,
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    scroll_request: Option<usize>,
    page_source: Option<PageSource>,
    incremental: Option<(usize, UiEvent<usize>)>,
}

impl ListView {
    /// Keep user selection, keyboard focus and the Shift anchor on the same
    /// objects after an insert, move or deletion. Bound indices take precedence.
    pub fn from_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<ItemsSourceView<T>>,
        template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        let index = source.index.clone();
        let mut list = Self::new(id, source.len(), move |i| template(source.get(i).unwrap()));
        list.keys = Some(index);
        list
    }
    pub fn on_selection_keys_changed(
        mut self,
        f: impl Fn(SelectionChanged<gpui::SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.key_changed = Some(Rc::new(f));
        self
    }
    pub fn can_drag_items(mut self, enabled: bool) -> Self {
        self.drag.enabled = enabled;
        self
    }
    pub fn can_reorder_items(mut self, enabled: bool) -> Self {
        self.drag.reorder = enabled;
        self
    }
    /// Reorder is a request: the host updates its data before the next render.
    pub fn on_move(
        mut self,
        move_item: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drag.moved = Some(Rc::new(move_item));
        self.drag.reorder = true;
        self
    }
    pub fn on_drag_items_starting(
        mut self,
        f: impl Fn(&usize, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.drag.starting = Some(Rc::new(f));
        self
    }
    pub fn on_drag_items_completed(
        mut self,
        f: impl Fn(crate::DragItemsCompleted<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drag.completed = Some(Rc::new(f));
        self
    }

    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            drag: Default::default(),
            presenter: Default::default(),
            spec: ListSpec {
                count,
                item_h: None,
                height_mode: ListHeight::Fixed(LIST_DEFAULT_VIEW_H),
                item_style: ListItemStyle::Standard,
                selection_pill: None,
                gap: 0.0,
                sel_mode: ListSelectionMode::Single,
                rect_select: false,
                groups: Vec::new(),
                names: Rc::new(Vec::new()),
            },
            selected: None,
            on_select: None,
            render_item: Rc::new(move |i, _| item(i).into_any_element()),
            render_header: None,
            selection: None,
            keys: None,
            key_changed: None,
            controlled: false,
            changed: None,
            click: None,
            enabled: true,
            show_checks: true,
            follows_focus: true,
            header: None,
            footer: None,
            scroll_request: None,
            page_source: None,
            incremental: None,
        }
    }

    /// Create a `ListView` with custom-styled rows (`ListItemStyle::Custom`).
    ///
    /// No default WinUI `ListViewItem` fill, selection pill, checkbox, or inner
    /// padding is applied. The `item` callback receives `(index, ListItemState)`
    /// (`pill_progress` / `pill_height(...)` for the bar size, `pill_opacity` for
    /// the 83ms fade) so custom card rows can render Fluent accent bars, status pills,
    /// and subtle surface fills while keeping full virtualization, smooth scrolling,
    /// and keyboard navigation.
    pub fn custom<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize, ListItemState) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            drag: Default::default(),
            presenter: Default::default(),
            spec: ListSpec {
                count,
                item_h: None,
                height_mode: ListHeight::Fixed(LIST_DEFAULT_VIEW_H),
                item_style: ListItemStyle::Custom,
                selection_pill: None,
                gap: 0.0,
                sel_mode: ListSelectionMode::Single,
                rect_select: false,
                groups: Vec::new(),
                names: Rc::new(Vec::new()),
            },
            selected: None,
            on_select: None,
            render_item: Rc::new(move |i, state| item(i, state).into_any_element()),
            render_header: None,
            selection: None,
            keys: None,
            key_changed: None,
            controlled: false,
            changed: None,
            click: None,
            enabled: true,
            show_checks: true,
            follows_focus: true,
            header: None,
            footer: None,
            scroll_request: None,
            page_source: None,
            incremental: None,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn header(mut self, el: impl IntoElement) -> Self {
        self.header = Some(el.into_any_element());
        self
    }
    pub fn footer(mut self, el: impl IntoElement) -> Self {
        self.footer = Some(el.into_any_element());
        self
    }
    pub fn multi_select_check_box_enabled(mut self, show: bool) -> Self {
        self.show_checks = show;
        self
    }
    pub fn single_selection_follows_focus(mut self, value: bool) -> Self {
        self.follows_focus = value;
        self
    }
    /// Select by the stable key of an ItemsSourceView rather than by its current position.
    pub fn selected_key(self, key: &str) -> Self {
        let index = self.keys.as_ref().and_then(|keys| keys.position(key));
        self.selected(index)
    }
    pub fn selected_keys(self, values: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let indices = values
            .into_iter()
            .filter_map(|k| self.keys.as_ref()?.position(k.as_ref()))
            .collect::<Vec<_>>();
        self.selected_indices(indices)
    }
    pub fn selected_indices(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        self.selection = Some(SelectionModel::from_indices(usize::MAX, indices));
        self
    }
    pub fn selection_model(mut self, selection: SelectionModel) -> Self {
        self.selection = Some(selection);
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn on_item_click(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
    /// Keep the request until the item exists. Clear it before requesting the same index again.
    pub fn scroll_into_view(mut self, index: usize) -> Self {
        self.scroll_request = Some(index);
        self
    }
    /// Fires once per item count when the remaining number of rows is below the threshold.
    /// Omit this builder for a frame to rearm a failed or exhausted request.
    pub fn on_load_more(
        mut self,
        threshold: usize,
        f: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.page_source = None;
        self.incremental = Some((threshold, Rc::new(f)));
        self
    }
    /// Fixed viewport height in logical pixels.
    /// Request a new page near the end of the viewport. A failed page is
    /// retried explicitly through the handle, and stale responses are rejected.
    pub fn incremental_loading(
        mut self,
        handle: IncrementalLoading,
        threshold: usize,
        f: impl Fn(LoadMoreRequest, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.page_source = Some(PageSource {
            handle,
            threshold,
            callback: Rc::new(f),
        });
        self.incremental = None;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.spec.height_mode = ListHeight::Fixed(height.max(1.0));
        self
    }

    /// Stretch inside a flex column (`flex_1().min_h_0().w_full()`), sizing the
    /// virtualized viewport to the available height dynamically (e.g. sidebars).
    pub fn flex_1(mut self) -> Self {
        self.spec.height_mode = ListHeight::Flex1;
        self
    }

    /// Fill a parent container with an explicit size (`size_full()`).
    pub fn fill(mut self) -> Self {
        self.spec.height_mode = ListHeight::Fill;
        self
    }

    /// Shrink to fit content up to `max_height`, then scroll.
    pub fn max_height(mut self, max_height: f32) -> Self {
        self.spec.height_mode = ListHeight::Max(max_height.max(1.0));
        self
    }

    /// Choose standard WinUI `ListViewItem` chrome or unstyled `Custom` rows.
    pub fn item_style(mut self, style: ListItemStyle) -> Self {
        self.spec.item_style = style;
        self
    }

    /// Show or hide the built-in animated 3px Fluent selection pill on the leading
    /// edge of single-select rows. Defaults to `true` for `Standard` and `false`
    /// for `Custom` (where rows can also draw their own pill via `pill_height` and `pill_opacity`).
    pub fn selection_pill(mut self, enabled: bool) -> Self {
        self.spec.selection_pill = Some(enabled);
        self
    }

    /// Vertical spacing in logical pixels between consecutive rows.
    pub fn gap(mut self, gap: f32) -> Self {
        self.spec.gap = gap.max(0.0);
        self
    }

    /// Fixed item height. Omit (or pass `<= 0.0`) for variable-height rows.
    pub fn item_height(mut self, height: f32) -> Self {
        self.spec.item_h = if height > 0.0 { Some(height) } else { None };
        self
    }

    /// Selection mode (`None`, `Single`, `Multiple`, `Extended`).
    pub fn selection_mode(mut self, mode: ListSelectionMode) -> Self {
        self.spec.sel_mode = mode;
        self
    }

    /// Enable rubber-band marquee selection when dragging from empty space
    /// (effective in `Multiple` and `Extended` modes).
    pub fn rect_select(mut self, enabled: bool) -> Self {
        self.spec.rect_select = enabled;
        self
    }

    /// Controlled selected item index for `Single` selection mode.
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.controlled = true;
        self.selected = selected;
        self
    }

    /// Called on selection change (`Some(lead)` or `None` when cleared).
    pub fn on_select(mut self, f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Group item counts and header renderer (enables WinUI 3 sticky headers).
    pub fn groups<E: IntoElement>(
        mut self,
        counts: impl IntoIterator<Item = i32>,
        header: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.spec.groups = counts.into_iter().map(|n| n.max(0)).collect();
        self.render_header = Some(Rc::new(move |g| header(g).into_any_element()));
        self
    }

    /// Display names for keyboard type-ahead prefix jumping.
    pub fn names(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.spec.names = Rc::new(names.into_iter().map(Into::into).collect());
        self
    }
}

pub fn list_view<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    item: impl Fn(usize) -> E + 'static,
) -> ListView {
    ListView::new(id, count, item)
}

pub fn list_view_custom<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    item: impl Fn(usize, ListItemState) -> E + 'static,
) -> ListView {
    ListView::custom(id, count, item)
}

impl RenderOnce for ListView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let drag = self.drag.bind(key, window, cx);
        let state = self.presenter.handle.take().unwrap_or_else(|| {
            window
                .use_keyed_state(("list-handle", key), cx, |_, _| ListViewHandle::default())
                .read(cx)
                .clone()
        });
        state.bind(key, window);

        let cursor = self.presenter.cursor.take();
        let trigger = self.presenter.trigger == IncrementalLoadingTrigger::Edge;
        let drag_down = drag.clone();
        let drag_move = drag.clone();
        let drag_out = drag.clone();
        let id_str = self.id.to_string();
        let scroll_id = ElementId::Name(format!("{id_str}-scroll").into());
        let skey = anim_key(&scroll_id);

        let is_var = self.spec.item_h.is_none() && self.spec.groups.is_empty();
        ListViewStore::ensure_entry(key, cx);
        let handle = cx.global::<ListViewStore>().states[&key].scroll.clone();
        let live_bounds = handle.bounds();
        let measured_w = f32::from(live_bounds.size.width);
        let measured_h = f32::from(live_bounds.size.height);
        ListViewStore::note_size(key, measured_w, measured_h, is_var, cx);

        FluentAnimator::bind_scroll_handle(skey, handle.clone(), cx);
        let _ = FluentAnimator::step_scroll(skey, window, cx);

        let avg_h = {
            let st = &cx.global::<ListViewStore>().states[&key];
            if st.row_heights.is_empty() {
                LIST_DEFAULT_VAR_H
            } else {
                (st.measured_sum / st.row_heights.len() as f64) as f32
            }
        };
        let geom = self.spec.geom(avg_h);
        let extent = geom.extent(key, cx);
        let stored_h = ListViewStore::stored_height(key, cx);
        let view_h = self.spec.resolve_view_h(&handle, stored_h, extent);
        let count = geom.count;
        let multi = self.spec.sel_mode.is_multi();
        let st = cx
            .global_mut::<ListViewStore>()
            .states
            .get_mut(&key)
            .unwrap();
        let mut model = SelectionModel {
            count: st.count,
            selected: std::mem::take(&mut st.ranges),
            anchor: st.anchor,
        };
        let prior = model.clone();
        let keys = self.keys;
        let source_changed = match (&st.keys, &keys) {
            (Some(old), Some(new)) if !old.same_order(new) => {
                model.relocate(old, new, count);
                st.focused_row = usize::try_from(st.focused_row)
                    .ok()
                    .and_then(|row| geom.item_of_row(row))
                    .and_then(|i| new.relocate(old, i))
                    .map_or(-1, |i| geom.row_of_item(i) as i32);
                st.row_heights.clear();
                st.measured_sum = 0.;
                true
            }
            _ => false,
        };
        let cursor_index = cursor
            .as_ref()
            .and_then(|cur| cur.key())
            .and_then(|k| keys.as_ref()?.position(&k));
        let pending = state.pending();
        let from_handle = pending.is_some();
        let bound = pending
            .or_else(|| self.selection.take())
            .or_else(|| {
                (cursor.is_some() && keys.is_some() && !multi)
                    .then(|| SelectionModel::from_indices(count, cursor_index))
            })
            .or_else(|| {
                (self.controlled && !multi)
                    .then(|| SelectionModel::from_indices(count, self.selected))
            });
        model.bind_items(count, self.spec.sel_mode, bound);
        let mut index_change = None;
        let mut key_change = None;
        if from_handle || source_changed || st.count > count || cursor.is_some() {
            if prior.selected != model.selected
                && let Some(cb) = self.changed.clone()
            {
                let event =
                    SelectionChanged::between(prior.selected.indices(), model.selected.indices());
                index_change = Some((cb, event));
            }
            if let (Some(old), Some(new), Some(cb)) = (&st.keys, &keys, self.key_changed.clone()) {
                let delta = SelectionChanged::between(
                    old.for_selection(prior.selected.indices()),
                    new.for_selection(model.selected.indices()),
                );
                if delta.changed() {
                    key_change = Some((cb, delta));
                }
            }
        }
        if from_handle && let (Some(c), Some(keys)) = (&cursor, &keys) {
            c.move_to(
                model.first_selected().and_then(|i| keys.get(i).cloned()),
                window,
            );
        }
        state.sync(&model, drag.active_source());
        let item_keys = keys.clone();
        st.keys = keys.clone();
        st.count = count;
        st.ranges = model.selected;
        st.anchor = model.anchor;
        self.selected = st.ranges.first_selected();
        let explicit_scroll = state.pending_scroll().filter(|&i| i < count);
        if explicit_scroll.is_some() {
            state.take_scroll();
        }
        let request = explicit_scroll
            .or(self.scroll_request)
            .filter(|&i| i < count);
        if explicit_scroll.is_some() || st.scroll_request != request {
            st.scroll_request = request;
            if let Some(i) = request {
                // GPUI only knows the current max_offset after layout.
                let handle = handle.clone();
                let geom = geom.clone();
                window.defer(cx, move |w, cx| {
                    if cx
                        .global::<ListViewStore>()
                        .states
                        .get(&key)
                        .is_some_and(|st| st.scroll_request == Some(i))
                    {
                        let h = f32::from(handle.bounds().size.height);
                        list_scroll_to_row(
                            skey,
                            &handle,
                            &geom,
                            geom.row_of_item(i),
                            if h > 0. { h } else { view_h },
                            key,
                            w,
                            cx,
                        );
                    }
                });
            }
        }
        if let Some((cb, event)) = index_change {
            window.defer(cx, move |w, cx| cb(event, w, cx));
        }
        if let Some((cb, event)) = key_change {
            window.defer(cx, move |w, cx| cb(event, w, cx));
        }
        let scroll_y = list_read_scroll(&handle, extent, view_h);
        let st = cx
            .global_mut::<ListViewStore>()
            .states
            .get_mut(&key)
            .unwrap();
        if trigger
            && let Some((threshold, cb)) = self.incremental
            && self.enabled
        {
            let near_end =
                extent - scroll_y - view_h <= threshold as f32 * (geom.fixed_item_h() + geom.gap);
            if near_end && st.loading_count != Some(count) {
                st.loading_count = Some(count);
                window.defer(cx, move |w, cx| cb(count, w, cx));
            }
        } else {
            st.loading_count = None;
        }
        if trigger
            && let Some(source) = self.page_source
            && self.enabled
            && extent - scroll_y - view_h
                <= source.threshold as f32 * (geom.fixed_item_h() + geom.gap)
        {
            let fetch = self.presenter.fetch.unwrap_or_else(|| {
                (view_h / (geom.fixed_item_h() + geom.gap).max(1.)).ceil() as usize
            });
            source.request(count, fetch, window, cx);
        }
        let st = &cx.global::<ListViewStore>().states[&key];
        {
            let changed = self.changed;
            let key_changed = self.key_changed;
            let previous = RefCell::new(if multi {
                st.ranges.clone()
            } else {
                SelectionModel::from_indices(count, self.selected).selected
            });
            let legacy = self.on_select.take();
            let mode = self.spec.sel_mode;
            self.on_select = Some(Rc::new(move |lead, w, cx| {
                let next = if multi {
                    cx.global::<ListViewStore>().states[&key].ranges.clone()
                } else if mode == ListSelectionMode::Single {
                    SelectionModel::from_indices(count, lead).selected
                } else {
                    SelRanges::default()
                };
                if !multi && let Some(st) = cx.global_mut::<ListViewStore>().states.get_mut(&key) {
                    st.ranges = next.clone();
                }
                if let (Some(current), Some(keys)) = (&cursor, &keys) {
                    current.move_to(lead.and_then(|i| keys.get(i).cloned()), w);
                }
                let old = previous.replace(next.clone());
                if old != next {
                    if let Some(cb) = &changed {
                        cb(
                            SelectionChanged::between(old.indices(), next.indices()),
                            w,
                            cx,
                        );
                    }
                    if let (Some(keys), Some(cb)) = (&keys, &key_changed) {
                        cb(
                            SelectionChanged::between(
                                keys.for_selection(old.indices()),
                                keys.for_selection(next.indices()),
                            ),
                            w,
                            cx,
                        );
                    }
                }
                if let Some(legacy) = &legacy {
                    legacy(lead, w, cx)
                }
            }));
        }

        let rt = ListViewStore::snapshot(key, scroll_y, view_h, cx);
        let colors = cx.fluent_theme().colors.clone();
        let focus = rt.focus.clone();
        let focused = focus.is_focused(window) && rt.keyboard_focus;

        let view_w = if rt.width > 1.0 { rt.width } else { 600.0 };
        let min_row_h = self.spec.min_row_h();
        let var_min_h = match self.spec.item_style {
            ListItemStyle::Standard => Some(LIST_DEFAULT_ITEM_H),
            ListItemStyle::Custom => None,
        };

        let sticky = geom.sticky_header(scroll_y, key, cx);

        let canvas_h = match self.spec.height_mode {
            ListHeight::Max(_) => extent.max(1.0),
            ListHeight::Fixed(_) | ListHeight::Flex1 | ListHeight::Fill => extent.max(view_h),
        };
        let mut canvas = div().relative().w_full().h(px(canvas_h)).overflow_hidden();

        let view_handle = state;
        let mut var_rows_rendered: Vec<usize> = Vec::new();
        let mut slot = 0;
        let mut batch = presenter::ContainerBatch::new(
            &self.presenter,
            &view_handle,
            &id_str,
            item_keys.as_deref(),
            self.enabled,
        );
        if geom.total_rows > 0 {
            let (first, last) = geom.visible_range(scroll_y, view_h, key, cx);
            for row in first..=last {
                if let Some(stuck) = sticky {
                    if stuck.row == row {
                        continue;
                    }
                }
                let y = geom.row_y(row, key, cx);
                let h = geom.row_h(row, key, cx);
                let child_slot = slot;
                slot += 1;
                let clip_top = sticky.map(|s| (s.bottom_y - y).max(0.0)).unwrap_or(0.0);

                if geom.is_header_row(row) {
                    let g = geom.group_of_row(row).unwrap_or(0);
                    let header_el = render_group_header(
                        &colors,
                        focused && rt.focused_row == row as i32,
                        self.render_header.as_ref().map(|f| f(g)),
                    );
                    canvas = canvas.child(list_place(
                        y,
                        view_w,
                        Some(LIST_GROUP_HEADER_H),
                        None,
                        clip_top,
                        header_el,
                    ));
                } else if let Some(item_idx) = geom.item_of_row(row) {
                    let is_sel = if multi {
                        rt.ranges.contains(item_idx)
                    } else if self.spec.sel_mode == ListSelectionMode::Single {
                        self.selected == Some(item_idx)
                    } else {
                        false
                    };
                    let is_hov = rt.hover_item == Some(item_idx);
                    let is_prs = rt.pressed_item == Some(item_idx);
                    let is_foc = focused && rt.focused_row == row as i32;
                    let pill = if self.spec.item_style == ListItemStyle::Custom {
                        let cpill_key = anim_key(&ElementId::Name(
                            format!("{id_str}-cpill-{item_idx}").into(),
                        ));
                        step_selection_pill_progress(cpill_key, is_sel, is_prs, window, cx)
                    } else if is_sel {
                        SelectionPillMotion {
                            extent: if is_prs { 0.625 } else { 1.0 },
                            opacity: 1.0,
                        }
                    } else {
                        SelectionPillMotion {
                            extent: 0.0,
                            opacity: 0.0,
                        }
                    };
                    let state = ListItemState {
                        selected: is_sel,
                        hovered: is_hov,
                        pressed: is_prs,
                        focused: is_foc,
                        pill_progress: pill.extent,
                        pill_opacity: pill.opacity,
                    };
                    let content = batch.build(
                        presenter::Placement {
                            slot: child_slot,
                            index: item_idx,
                            group: geom.group_of_row(row),
                            height: h,
                            state,
                        },
                        || (self.render_item)(item_idx, state),
                        window,
                        cx,
                    );
                    let fixed = !geom.is_variable();
                    let face = match self.spec.item_style {
                        ListItemStyle::Standard => render_list_item(
                            &id_str,
                            item_idx,
                            h,
                            fixed,
                            is_sel,
                            multi && self.show_checks,
                            self.spec.selection_pill != Some(false),
                            is_hov,
                            is_prs,
                            is_foc,
                            &colors,
                            content,
                            window,
                            cx,
                        ),
                        ListItemStyle::Custom => {
                            let overlay_pill = if !multi && self.spec.selection_pill == Some(true) {
                                let base_pill_h = if h <= 16.0 { h } else { (h - 40.0).max(16.0) };
                                Some((state.pill_height(base_pill_h), state.pill_opacity))
                            } else {
                                None
                            };
                            render_custom_list_item(
                                h,
                                fixed,
                                overlay_pill,
                                colors.accent_default,
                                content,
                            )
                        }
                    };
                    let face = if window.is_a11y_active() {
                        let name = self
                            .presenter
                            .item_name
                            .as_ref()
                            .map(|f| f(item_idx))
                            .or_else(|| self.spec.names.get(item_idx).map(|s| s.clone().into()))
                            .or_else(|| item_keys.as_ref()?.get(item_idx).cloned());
                        let mut option = super::accessibility::option(
                            div().id(("list-choice", item_idx)).w_full(),
                            name,
                            item_idx,
                            is_sel,
                            is_foc,
                            self.enabled,
                        );
                        if self.enabled {
                            let select = self.on_select.clone();
                            let invoke = self.click.clone();
                            let mode = self.spec.sel_mode;
                            let selected = self.selected;
                            let handle = view_handle.clone();
                            let fh = focus.clone();
                            option = option
                                .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| {
                                    if let Some(cb) = &invoke {
                                        cb(item_idx, w, cx)
                                    }
                                    apply_selection(
                                        key, mode, count, selected, item_idx, false, false,
                                        &select, w, cx,
                                    );
                                    w.refresh()
                                })
                                .on_a11y_action(
                                    gpui::AccessibleAction::ScrollIntoView,
                                    move |_, w, _| handle.scroll_into_view(item_idx, w),
                                )
                                .on_a11y_action(gpui::AccessibleAction::Focus, move |_, w, cx| {
                                    ListViewStore::set_focused_row(key, row as i32, false, cx);
                                    w.focus(&fh, cx);
                                    w.refresh()
                                });
                        }
                        option.child(face).into_any_element()
                    } else {
                        face
                    };
                    if geom.is_variable() {
                        var_rows_rendered.push(row);
                        canvas = canvas.child(list_place(y, view_w, None, var_min_h, 0.0, face));
                    } else {
                        canvas = canvas.child(list_place(y, view_w, Some(h), None, clip_top, face));
                    }
                }
            }

            if let Some(stuck) = sticky {
                let header_el = render_group_header(
                    &colors,
                    focused && rt.focused_row == stuck.row as i32,
                    self.render_header.as_ref().map(|f| f(stuck.group)),
                );
                canvas = canvas.child(list_place(
                    stuck.content_y,
                    view_w,
                    Some(LIST_GROUP_HEADER_H),
                    None,
                    0.0,
                    header_el,
                ));
            }
        }

        // Capture realized variable row heights on prepaint
        let measured = batch.finish();
        canvas = canvas.on_children_prepainted(move |bounds, window, cx| {
            let pairs = var_rows_rendered
                .iter()
                .zip(&bounds)
                .filter_map(|(&row, b)| {
                    let h = f32::from(b.size.height);
                    (h > 1.).then_some((row, h))
                })
                .collect::<Vec<_>>();
            if !pairs.is_empty() && ListViewStore::record_row_heights(key, &pairs, min_row_h, cx) {
                window.defer(cx, |w, _| w.refresh());
            }
            measured.publish(&bounds, window, cx);
        });

        let mut viewport = div()
            .id(scroll_id)
            .w_full()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .scrollbar_width(px(0.0))
            .track_scroll(&handle)
            .child(
                // Definite height. `min_h_full()` is a percentage of the scrollport
                // and fights the scrollbar, so the content box oscillates by a few pixels.
                div()
                    .w_full()
                    .h(px(canvas_h.max(1.0)))
                    .on_scroll(move |ev: &ScrollEvent, window, cx| {
                        let (dx, dy, smooth) = scroll_event_delta(ev, false, true);
                        if FluentAnimator::scroll_wheel(
                            skey, dx, dy, smooth, false, true, window, cx,
                        ) {
                            cx.stop_propagation();
                        }
                    })
                    .child(canvas),
            );

        viewport = match self.spec.height_mode {
            ListHeight::Fixed(h) => viewport.h(px(h)),
            ListHeight::Flex1 | ListHeight::Fill => viewport.flex_1().min_h_0(),
            ListHeight::Max(mh) => viewport.max_h(px(mh)),
        };

        if !self.enabled {
            let host = div()
                .id(self.id)
                .w_full()
                .h(px(view_h))
                .opacity(0.5)
                .child(viewport);
            return crate::controls::interaction::disabled_scope(host, &focus, window, cx)
                .into_any_element();
        }
        let click_up = self.click.clone();
        let click_key = self.click;
        let follow = self.follows_focus;
        // Event handler clones
        let spec_move = self.spec.clone();
        let spec_down = self.spec.clone();
        let spec_up = self.spec.clone();
        let spec_key = self.spec.clone();
        let handle_move = handle.clone();
        let handle_down = handle.clone();
        let handle_up = handle.clone();
        let handle_key = handle.clone();
        let focus_down = focus.clone();
        let on_select_move = self.on_select.clone();
        let on_select_down = self.on_select.clone();
        let on_select_up = self.on_select.clone();
        let on_select_key = self.on_select.clone();
        let controlled_sel_up = self.selected;
        let controlled_sel_key = self.selected;

        let mut root = div()
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(b) = bounds.first() else {
                    return;
                };
                let w = f32::from(b.size.width);
                let h = f32::from(b.size.height);
                if ListViewStore::note_size(key, w, h, is_var, cx) {
                    window.refresh();
                }
            })
            .id(self.id)
            .role(gpui::Role::ListBox)
            .aria_label(self.presenter.name.unwrap_or_default())
            .aria_size_of_set(count)
            .a11y_synthetic_children(move |tree| {
                if multi {
                    tree.parent_node().set_multiselectable()
                }
            })
            .relative()
            .overflow_hidden()
            .tab_index(0)
            .track_focus(&focus.clone().tab_stop(true))
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                drag_move.track(ev, window, cx);
                let b = handle_move.bounds();
                let bw = f32::from(b.size.width);
                if bw < 1.0 {
                    return;
                }
                // Update overlay scrollbar edge hover
                let dist = f32::from(b.right() - ev.position.x);
                let edge = if dist >= 0.0 && dist < SCROLL_EDGE_HOVER_PX {
                    1.0 - dist / SCROLL_EDGE_HOVER_PX
                } else {
                    0.0
                };
                FluentAnimator::scroll_set_edge_hover(skey, edge, window, cx);

                let local_x = f32::from(ev.position.x - b.origin.x);
                let local_y = f32::from(ev.position.y - b.origin.y);
                let avg_h = {
                    let st = &cx.global::<ListViewStore>().states[&key];
                    if st.row_heights.is_empty() {
                        LIST_DEFAULT_VAR_H
                    } else {
                        (st.measured_sum / st.row_heights.len() as f64) as f32
                    }
                };
                let geom = spec_move.geom(avg_h);
                let extent = geom.extent(key, cx);
                let cur_view_h = spec_move.resolve_view_h(
                    &handle_move,
                    ListViewStore::stored_height(key, cx),
                    extent,
                );
                let mut cur_scroll = list_read_scroll(&handle_move, extent, cur_view_h);

                // Marquee drag handling (flux_list_band.c:band_move)
                let band = ListViewStore::band_state(key, cx);
                if band != BandState::None {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        if let Some(st) = cx.global_mut::<ListViewStore>().states.get_mut(&key) {
                            st.band = BandState::None;
                            st.band_prev.clear();
                        }
                        window.refresh();
                        return;
                    }
                    let mut activate = band == BandState::Active;
                    {
                        let st = cx
                            .global_mut::<ListViewStore>()
                            .states
                            .get_mut(&key)
                            .unwrap();
                        st.band_cur_x = local_x;
                        st.band_cur_viewport_y = local_y;
                        if st.band == BandState::Starting
                            && ((local_x - st.band_start_x).abs() > BAND_DELTA
                                || (local_y + cur_scroll - st.band_start_content_y).abs()
                                    > BAND_DELTA)
                        {
                            st.band = BandState::Active;
                            activate = true;
                        }
                    }
                    if activate {
                        // Edge auto-scroll
                        let mut step = 0.0f32;
                        if local_y > cur_view_h - BAND_EDGE {
                            step = (local_y - (cur_view_h - BAND_EDGE)).min(BAND_STEP);
                        } else if local_y < BAND_EDGE {
                            step = -(BAND_EDGE - local_y).min(BAND_STEP);
                        }
                        if step != 0.0 {
                            let max_s = (extent - cur_view_h).max(0.0);
                            cur_scroll = (cur_scroll + step).clamp(0.0, max_s);
                            FluentAnimator::scroll_set_immediate(
                                skey,
                                None,
                                Some(cur_scroll),
                                window,
                                cx,
                            );
                        }

                        // Compute selected items intersecting marquee vertical span
                        let (start_cy, mode, prev) = {
                            let st = &cx.global::<ListViewStore>().states[&key];
                            (st.band_start_content_y, st.band_mode, st.band_prev.clone())
                        };
                        let cur_cy = local_y + cur_scroll;
                        let top = start_cy.min(cur_cy);
                        let bottom = start_cy.max(cur_cy);

                        let mut next_ranges = if mode == BandMode::Replace {
                            SelRanges::default()
                        } else {
                            prev
                        };
                        let mut lead: Option<usize> = None;
                        if top < extent && bottom > 0.0 && geom.total_rows > 0 {
                            let r0 = geom.row_clamped_at_y(top, key, cx);
                            let r1 = geom.row_clamped_at_y(bottom, key, cx);
                            let mut lo_item = None;
                            let mut hi_item = None;
                            for r in r0..=r1 {
                                if let Some(it) = geom.item_of_row(r) {
                                    if lo_item.is_none() {
                                        lo_item = Some(it);
                                    }
                                    hi_item = Some(it);
                                }
                            }
                            if let (Some(lo), Some(hi)) = (lo_item, hi_item) {
                                if mode == BandMode::Invert {
                                    next_ranges.xor(lo, hi);
                                } else {
                                    next_ranges.add(lo, hi);
                                }
                                lead = Some(hi);
                            }
                        }

                        let changed = {
                            let st = cx
                                .global_mut::<ListViewStore>()
                                .states
                                .get_mut(&key)
                                .unwrap();
                            if st.ranges != next_ranges {
                                st.ranges = next_ranges;
                                true
                            } else {
                                false
                            }
                        };
                        if changed {
                            if let Some(cb) = &on_select_move {
                                cb(lead, window, cx);
                            }
                        }
                        window.refresh();
                    }
                    return;
                }

                // Normal hover tracking
                let content_y = local_y + cur_scroll;
                let sticky = geom.sticky_header(cur_scroll, key, cx);
                let in_sticky = sticky
                    .map(|s| content_y >= s.content_y && content_y < s.bottom_y)
                    .unwrap_or(false);
                let hover = if in_sticky {
                    None
                } else {
                    geom.row_for_pointer(content_y, key, cx)
                        .and_then(|r| geom.item_of_row(r))
                };
                if ListViewStore::set_hover(key, hover, cx) {
                    window.refresh();
                }
            })
            .on_hover(move |hovered, window, cx| {
                if !hovered {
                    FluentAnimator::scroll_set_edge_hover(skey, 0.0, window, cx);
                    if ListViewStore::set_hover(key, None, cx) {
                        window.refresh();
                    }
                }
            })
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                drag_down.arm(None, ev.position);
                window.focus(&focus_down, cx);
                ListViewStore::clear_keyboard_focus(key, cx);
                let b = handle_down.bounds();
                if f32::from(b.size.width) < 1.0 {
                    return;
                }
                let local_x = f32::from(ev.position.x - b.origin.x);
                let local_y = f32::from(ev.position.y - b.origin.y);
                let avg_h = {
                    let st = &cx.global::<ListViewStore>().states[&key];
                    if st.row_heights.is_empty() {
                        LIST_DEFAULT_VAR_H
                    } else {
                        (st.measured_sum / st.row_heights.len() as f64) as f32
                    }
                };
                let geom = spec_down.geom(avg_h);
                let extent = geom.extent(key, cx);
                let cur_view_h = spec_down.resolve_view_h(
                    &handle_down,
                    ListViewStore::stored_height(key, cx),
                    extent,
                );
                let cur_scroll = list_read_scroll(&handle_down, extent, cur_view_h);
                let content_y = local_y + cur_scroll;

                let sticky = geom.sticky_header(cur_scroll, key, cx);
                if let Some(s) = sticky {
                    if content_y >= s.content_y && content_y < s.bottom_y {
                        ListViewStore::set_focused_row(key, s.row as i32, false, cx);
                        ListViewStore::set_pressed(key, None, cx);
                        window.refresh();
                        return;
                    }
                }

                if let Some(row) = geom.row_at_y(content_y, key, cx) {
                    ListViewStore::set_focused_row(key, row as i32, false, cx);
                    drag_down.arm(geom.item_of_row(row), ev.position);
                    ListViewStore::set_pressed(key, geom.item_of_row(row), cx);
                    window.refresh();
                } else if spec_down.rect_select && spec_down.sel_mode.is_multi() {
                    // Clicked in empty area below rows -> start marquee band (flux_list_band.c:band_down)
                    let mode = if ev.modifiers.control {
                        BandMode::Invert
                    } else if ev.modifiers.shift {
                        BandMode::Extend
                    } else {
                        BandMode::Replace
                    };
                    let cleared = {
                        let st = cx
                            .global_mut::<ListViewStore>()
                            .states
                            .get_mut(&key)
                            .unwrap();
                        st.band_prev = st.ranges.clone();
                        st.band_mode = mode;
                        st.band = BandState::Starting;
                        st.band_start_x = local_x;
                        st.band_cur_x = local_x;
                        st.band_start_content_y = content_y;
                        st.band_cur_viewport_y = local_y;
                        if mode == BandMode::Replace && !st.ranges.is_empty() {
                            st.ranges.clear();
                            true
                        } else {
                            false
                        }
                    };
                    if cleared {
                        if let Some(cb) = &on_select_down {
                            cb(None, window, cx);
                        }
                    }
                    window.refresh();
                } else {
                    window.refresh();
                }
            })
            .on_mouse_up(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                // End marquee if active
                if ListViewStore::band_state(key, cx) != BandState::None {
                    if let Some(st) = cx.global_mut::<ListViewStore>().states.get_mut(&key) {
                        st.band = BandState::None;
                        st.band_prev.clear();
                    }
                    window.refresh();
                    return;
                }

                let pressed_item = ListViewStore::take_pressed(key, cx);
                let Some(item_idx) = pressed_item else {
                    return;
                };
                let b = handle_up.bounds();
                if f32::from(b.size.width) < 1.0 {
                    window.refresh();
                    return;
                }
                let local_y = f32::from(ev.position.y - b.origin.y);
                let avg_h = {
                    let st = &cx.global::<ListViewStore>().states[&key];
                    if st.row_heights.is_empty() {
                        LIST_DEFAULT_VAR_H
                    } else {
                        (st.measured_sum / st.row_heights.len() as f64) as f32
                    }
                };
                let geom = spec_up.geom(avg_h);
                let extent = geom.extent(key, cx);
                let cur_view_h = spec_up.resolve_view_h(
                    &handle_up,
                    ListViewStore::stored_height(key, cx),
                    extent,
                );
                let cur_scroll = list_read_scroll(&handle_up, extent, cur_view_h);
                let content_y = local_y + cur_scroll;

                let target = geom
                    .row_at_y(content_y, key, cx)
                    .and_then(|row| geom.item_of_row(row));
                if drag.finish(target, window, cx) {
                    return;
                }
                if let Some(hit_row) = geom.row_at_y(content_y, key, cx) {
                    if geom.item_of_row(hit_row) == Some(item_idx) {
                        if let Some(cb) = &click_up {
                            cb(item_idx, window, cx);
                        }
                        apply_selection(
                            key,
                            spec_up.sel_mode,
                            geom.count,
                            controlled_sel_up,
                            item_idx,
                            ev.modifiers.control,
                            ev.modifiers.shift,
                            &on_select_up,
                            window,
                            cx,
                        );
                    }
                }
                window.refresh();
            })
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                drag_out.finish(None, window, cx);
                let mut changed = false;
                if let Some(st) = cx.global_mut::<ListViewStore>().states.get_mut(&key) {
                    if st.band != BandState::None {
                        st.band = BandState::None;
                        st.band_prev.clear();
                        changed = true;
                    }
                    if st.pressed_item.take().is_some() {
                        changed = true;
                    }
                }
                if changed {
                    window.refresh();
                }
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let k = ev.keystroke.key.as_str();
                let ctrl = ev.keystroke.modifiers.control;
                let shift = ev.keystroke.modifiers.shift;
                let avg_h = {
                    let st = &cx.global::<ListViewStore>().states[&key];
                    if st.row_heights.is_empty() {
                        LIST_DEFAULT_VAR_H
                    } else {
                        (st.measured_sum / st.row_heights.len() as f64) as f32
                    }
                };
                let geom = spec_key.geom(avg_h);
                if geom.total_rows == 0 {
                    return;
                }
                let extent = geom.extent(key, cx);
                let cur_view_h = spec_key.resolve_view_h(
                    &handle_key,
                    ListViewStore::stored_height(key, cx),
                    extent,
                );

                // Ctrl+A selects all / clears all in multi modes
                if ctrl && (k == "a" || k == "A") && spec_key.sel_mode.is_multi() {
                    select_all_toggle(
                        key,
                        spec_key.sel_mode,
                        geom.count,
                        &on_select_key,
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                    window.refresh();
                    return;
                }

                // Space / Enter activates focused row
                if k == "space" || k == "enter" {
                    let frow = ListViewStore::focused_row(key, cx);
                    if frow >= 0 {
                        if let Some(item_idx) = geom.item_of_row(frow as usize) {
                            if let Some(cb) = &click_key {
                                cb(item_idx, window, cx);
                            }
                            let use_ctrl = ctrl || k == "space";
                            apply_selection(
                                key,
                                spec_key.sel_mode,
                                geom.count,
                                controlled_sel_key,
                                item_idx,
                                use_ctrl,
                                shift,
                                &on_select_key,
                                window,
                                cx,
                            );
                        }
                    }
                    cx.stop_propagation();
                    window.refresh();
                    return;
                }

                let cur_row = {
                    let frow = ListViewStore::focused_row(key, cx);
                    if frow >= 0 && (frow as usize) < geom.total_rows {
                        frow as usize
                    } else if let Some(s) = controlled_sel_key {
                        geom.row_of_item(s)
                    } else {
                        0
                    }
                };
                let row_step = (geom.fixed_item_h() + geom.gap).max(1.0);
                let page_rows = (cur_view_h / row_step).floor().max(1.0) as usize;

                let next_row = match k {
                    "up" => Some(cur_row.saturating_sub(1)),
                    "down" => Some((cur_row + 1).min(geom.total_rows - 1)),
                    "pageup" => Some(cur_row.saturating_sub(page_rows)),
                    "pagedown" => Some((cur_row + page_rows).min(geom.total_rows - 1)),
                    "home" => Some(0),
                    "end" => Some(geom.total_rows - 1),
                    _ => None,
                };

                if let Some(nr) = next_row {
                    ListViewStore::set_focused_row(key, nr as i32, true, cx);
                    list_scroll_to_row(skey, &handle_key, &geom, nr, cur_view_h, key, window, cx);
                    if !ctrl
                        && (spec_key.sel_mode != ListSelectionMode::Single || follow)
                        && let Some(item_idx) = geom.item_of_row(nr)
                    {
                        apply_selection(
                            key,
                            spec_key.sel_mode,
                            geom.count,
                            controlled_sel_key,
                            item_idx,
                            false,
                            shift,
                            &on_select_key,
                            window,
                            cx,
                        );
                    }
                    cx.stop_propagation();
                    window.refresh();
                    return;
                }

                // Type-ahead prefix search against `names`
                if !ctrl && !ev.keystroke.modifiers.alt && !spec_key.names.is_empty() {
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        if ch.len() == 1 && !ch.chars().next().unwrap().is_control() {
                            let now = FluentAnimator::global(cx).now();
                            let query = {
                                let st = cx
                                    .global_mut::<ListViewStore>()
                                    .states
                                    .get_mut(&key)
                                    .unwrap();
                                if now - st.type_time > TYPEAHEAD_WINDOW_SECS {
                                    st.type_buf.clear();
                                }
                                st.type_buf.push_str(&ch.to_lowercase());
                                st.type_time = now;
                                st.type_buf.clone()
                            };
                            if let Some(found) = spec_key
                                .names
                                .iter()
                                .position(|n| n.to_lowercase().starts_with(&query))
                            {
                                let r = geom.row_of_item(found);
                                ListViewStore::set_focused_row(key, r as i32, true, cx);
                                list_scroll_to_row(
                                    skey,
                                    &handle_key,
                                    &geom,
                                    r,
                                    cur_view_h,
                                    key,
                                    window,
                                    cx,
                                );
                                apply_selection(
                                    key,
                                    spec_key.sel_mode,
                                    geom.count,
                                    controlled_sel_key,
                                    found,
                                    false,
                                    false,
                                    &on_select_key,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                                window.refresh();
                            }
                        }
                    }
                }
            })
            .child(viewport)
            .child(
                scroll_bar(ElementId::Name(format!("{id_str}-vbar").into()))
                    .horizontal(false)
                    .overlay(true)
                    .scroll_key(skey)
                    .scroll_handle(handle, extent, view_h),
            );

        root = match self.spec.height_mode {
            ListHeight::Fixed(h) => root.w_full().h(px(h)),
            ListHeight::Flex1 => root.flex().flex_col().flex_1().min_h_0().w_full(),
            ListHeight::Fill => root.flex().flex_col().size_full().min_h_0(),
            ListHeight::Max(mh) => root.flex().flex_col().w_full().max_h(px(mh)),
        };

        // Marquee selection rectangle overlay (flux_control_record.c:481-492)
        if let Some(br) = rt.band_rect {
            let mut fill = colors.system_accent;
            fill.a *= 0.5;
            let mut stroke = colors.system_accent_light1;
            stroke.a *= 0.5;
            root = root.child(
                div()
                    .absolute()
                    .left(px(br.x))
                    .top(px(br.y))
                    .w(px(br.w))
                    .h(px(br.h))
                    .bg(fill)
                    .border_1()
                    .border_color(stroke),
            );
        }

        if let Some(transition) = self.presenter.transitions[1]
            && let Some(header) = self.header.take()
        {
            self.header = Some(transition.wrap(("header-enter", key), header, window, cx));
        }
        if let Some(transition) = self.presenter.transitions[2]
            && let Some(footer) = self.footer.take()
        {
            self.footer = Some(transition.wrap(("footer-enter", key), footer, window, cx));
        }
        if self.header.is_some() || self.footer.is_some() {
            div()
                .flex()
                .flex_col()
                .w_full()
                .min_h_0()
                .children(self.header)
                .child(root)
                .children(self.footer)
                .into_any_element()
        } else {
            root.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sel_ranges_merge_cut_and_xor_match_fluxent() {
        let mut r = SelRanges::default();
        r.add(1, 3);
        r.add(5, 7);
        r.add(4, 4);
        assert_eq!(r.ranges, vec![(1, 7)]);
        assert!(r.contains(4));
        assert!(!r.contains(0));

        r.cut(3, 5);
        assert_eq!(r.ranges, vec![(1, 2), (6, 7)]);

        r.xor(2, 6);
        assert_eq!(r.ranges, vec![(1, 1), (3, 5), (7, 7)]);

        r.clear();
        r.add(0, 11);
        assert!(r.is_all(12));
    }

    #[test]
    fn grouped_geom_handles_empty_groups_and_item_mapping() {
        // Groups: A(2), B(0), C(3) => rows: 0:A, 1:it0, 2:it1, 3:B, 4:C, 5:it2, 6:it3, 7:it4
        let g = ListGeom::build(0, Some(40.0), 40.0, LIST_DEFAULT_ITEM_H, 0.0, &[2, 0, 3]);
        assert_eq!(g.count, 5);
        assert_eq!(g.total_rows, 8);
        assert!(g.is_header_row(0));
        assert!(g.is_header_row(3));
        assert!(g.is_header_row(4));
        assert_eq!(g.item_of_row(1), Some(0));
        assert_eq!(g.item_of_row(3), None);
        assert_eq!(g.item_of_row(5), Some(2));
        assert_eq!(g.row_of_item(0), 1);
        assert_eq!(g.row_of_item(2), 5);
    }

    #[test]
    fn fixed_geom_with_gap_positions_and_hit_testing() {
        // 3 rows of height 50 with 6px gap:
        // row 0: [0, 50), gap: [50, 56)
        // row 1: [56, 106), gap: [106, 112)
        // row 2: [112, 162), extent = 162
        let g = ListGeom::build(3, Some(50.0), 50.0, 1.0, 6.0, &[]);
        assert_eq!(g.fixed_row_y(0), 0.0);
        assert_eq!(g.fixed_row_y(1), 56.0);
        assert_eq!(g.fixed_row_y(2), 112.0);
        assert_eq!(g.fixed_extent(), 162.0);

        assert_eq!(g.fixed_row_at_y(0.0), Some(0));
        assert_eq!(g.fixed_row_at_y(49.9), Some(0));
        assert_eq!(g.fixed_row_at_y(52.0), None); // inside gap
        assert_eq!(g.fixed_row_at_y(56.0), Some(1));
        assert_eq!(g.fixed_row_at_y(108.0), None); // inside gap
        assert_eq!(g.fixed_row_at_y(161.9), Some(2));
        assert_eq!(g.fixed_row_at_y(162.0), None); // past extent

        // Clamped lookup inside a gap returns the preceding row, never jumping to the last row.
        assert_eq!(g.fixed_row_clamped_at_y(-5.0), 0);
        assert_eq!(g.fixed_row_clamped_at_y(52.0), 0);
        assert_eq!(g.fixed_row_clamped_at_y(108.0), 1);
        assert_eq!(g.fixed_row_clamped_at_y(500.0), 2);
    }
}
