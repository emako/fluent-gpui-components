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

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    RenderOnce, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::layout::{scroll_bar, scroll_event_delta};
use crate::icon::{ICON_FONT_FAMILY, icon_optical_size, resolve_icon_glyph};
use crate::motion::{
    ANIM_FAST_SECS, ANIM_PRESS_SECS, Easing, FluentAnimator, SCROLL_EDGE_HOVER_PX, anim_key,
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
type ListItemCallback = Rc<dyn Fn(usize) -> AnyElement>;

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
    fn is_multi(self) -> bool {
        matches!(self, Self::Multiple | Self::Extended)
    }
}

/// Sorted, merged, non-overlapping inclusive selection ranges `[first, last]`.
/// Direct port of `vendor/fluxent/src/controls/behavior/flux_list_ranges.c`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SelRanges {
    ranges: Vec<(usize, usize)>,
}

impl SelRanges {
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
    hover_item: Option<usize>,
    pressed_item: Option<usize>,
    focused_row: i32,
    keyboard_focus: bool,
    // Multi / Extended control-retained selection
    ranges: SelRanges,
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
                    hover_item: None,
                    pressed_item: None,
                    focused_row: -1,
                    keyboard_focus: false,
                    ranges: SelRanges::default(),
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

    fn note_width(key: u64, width: f32, variable_height: bool, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if width > 1.0 && (st.width - width).abs() > 0.5 {
            st.width = width;
            if variable_height && (st.measured_width - width).abs() > 1.0 {
                st.measured_width = width;
                st.row_heights.clear();
                st.measured_sum = 0.0;
            }
            true
        } else {
            false
        }
    }

    fn record_row_heights(key: u64, heights: &[(usize, f32)], cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        let mut changed = false;
        for &(row, h) in heights {
            let h = h.max(LIST_DEFAULT_ITEM_H);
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
    fn build(count: usize, item_h: Option<f32>, avg_h: f32, groups: &[i32]) -> Self {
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
            avg_h: avg_h.max(LIST_DEFAULT_ITEM_H),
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

    /// Y offset of `row` in content coordinates.
    fn row_y(&self, row: usize, key: u64, cx: &App) -> f32 {
        if !self.is_grouped() {
            if let Some(h) = self.item_h {
                return row as f32 * h;
            }
            // Variable-height: average estimate + delta for measured rows before `row`.
            let base = row as f32 * self.avg_h;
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
        headers_before as f32 * LIST_GROUP_HEADER_H + items_before as f32 * self.fixed_item_h()
    }

    fn extent(&self, key: u64, cx: &App) -> f32 {
        if self.total_rows == 0 {
            return 0.0;
        }
        if !self.is_grouped() {
            if let Some(h) = self.item_h {
                return self.total_rows as f32 * h;
            }
            let base = self.total_rows as f64 * self.avg_h as f64;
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
        headers as f32 * LIST_GROUP_HEADER_H + items as f32 * self.fixed_item_h()
    }

    fn row_at_y(&self, y: f32, key: u64, cx: &App) -> Option<usize> {
        if self.total_rows == 0 || y < 0.0 {
            return None;
        }
        if !self.is_grouped() {
            if let Some(h) = self.item_h {
                let row = (y / h).floor() as usize;
                return (row < self.total_rows).then_some(row);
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
                lo = mid + 1;
            } else {
                return Some(mid);
            }
        }
        None
    }

    fn row_clamped_at_y(&self, y: f32, key: u64, cx: &App) -> usize {
        if self.total_rows == 0 {
            return 0;
        }
        if y <= 0.0 {
            return 0;
        }
        self.row_at_y(y, key, cx).unwrap_or(self.total_rows - 1)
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
        ListSelectionMode::None => {
            if let Some(cb) = on_select {
                cb(Some(index), window, cx);
            }
        }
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
        ListSelectionMode::Multiple => {
            let lead = {
                let st = cx
                    .global_mut::<ListViewStore>()
                    .states
                    .get_mut(&key)
                    .unwrap();
                if shift {
                    let anchor = st
                        .anchor
                        .or_else(|| st.ranges.first_selected())
                        .unwrap_or(0);
                    st.anchor = Some(anchor);
                    let lo = anchor.min(index);
                    let hi = anchor.max(index);
                    if !st.ranges.contains(anchor) {
                        st.ranges.cut(lo, hi);
                    } else {
                        st.ranges.add(lo, hi);
                    }
                } else {
                    if st.ranges.contains(index) {
                        st.ranges.remove(index);
                    } else {
                        st.ranges.add(index, index);
                    }
                    st.anchor = Some(index);
                }
                let _ = count;
                Some(index)
            };
            if let Some(cb) = on_select {
                cb(lead, window, cx);
            }
        }
        ListSelectionMode::Extended => {
            let lead = {
                let st = cx
                    .global_mut::<ListViewStore>()
                    .states
                    .get_mut(&key)
                    .unwrap();
                if shift {
                    let anchor = st
                        .anchor
                        .or_else(|| st.ranges.first_selected())
                        .unwrap_or(0);
                    st.anchor = Some(anchor);
                    let lo = anchor.min(index);
                    let hi = anchor.max(index);
                    if !ctrl {
                        st.ranges.clear();
                    }
                    st.ranges.add(lo, hi);
                } else if ctrl {
                    if st.ranges.contains(index) {
                        st.ranges.remove(index);
                    } else {
                        st.ranges.add(index, index);
                    }
                    st.anchor = Some(index);
                } else {
                    st.ranges.clear();
                    st.ranges.add(index, index);
                    st.anchor = Some(index);
                }
                Some(index)
            };
            if let Some(cb) = on_select {
                cb(lead, window, cx);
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

/// Exact WinUI 3 `list_checkbox_fill` from `flux_adv_record.c:71-80`.
fn list_checkbox_colors(
    colors: &FluentThemeColors,
    checked: bool,
    hovered: bool,
    pressed: bool,
) -> (Hsla, Hsla, Hsla) {
    if checked {
        let fill = if pressed {
            colors.accent_tertiary
        } else if hovered {
            colors.accent_secondary
        } else {
            colors.accent_default
        };
        let glyph = if pressed {
            colors.text_on_accent_secondary
        } else {
            colors.text_on_accent_primary
        };
        (fill, gpui::transparent_black(), glyph)
    } else {
        (
            colors.ctrl_alt_fill_secondary,
            colors.ctrl_strong_stroke_default,
            gpui::transparent_black(),
        )
    }
}

fn list_place(
    y: f32,
    w: f32,
    h: Option<f32>,
    clip_top: f32,
    child: impl IntoElement,
) -> AnyElement {
    let mut wrap = div().absolute().left(px(0.0)).w(px(w));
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
                        .left(px(0.0))
                        .top(px(-clip_top))
                        .w(px(w))
                        .h(px(fixed_h))
                        .child(child),
                );
        }
    } else {
        wrap = wrap.top(px(y)).min_h(px(LIST_DEFAULT_ITEM_H)).child(child);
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

    // Single-select accent indicator pill: x+4, w=3, radius=1.5, h=max(16, row_h-40), -6 when pressed
    if !multi {
        let base_pill_h = if row_h <= 16.0 {
            row_h
        } else {
            (row_h - 40.0).max(16.0)
        };
        let target_pill_h = if selected {
            (if pressed {
                base_pill_h - 6.0
            } else {
                base_pill_h
            })
            .max(3.0)
        } else {
            0.0
        };
        let pill_key = anim_key(&ElementId::Name(
            format!("{list_id}-rpill-{item_idx}").into(),
        ));
        let pill_dur = if pressed {
            ANIM_PRESS_SECS
        } else {
            ANIM_FAST_SECS
        };
        let pill_h = FluentAnimator::step_scalar(
            pill_key,
            target_pill_h,
            pill_dur,
            Easing::OutCubic,
            window,
            cx,
        );
        if pill_h > 0.5 {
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
                            .h(px(pill_h))
                            .rounded(px(1.5))
                            .bg(colors.accent_default),
                    ),
            );
        }
    } else {
        // Multi-select checkbox: {x+14, centered vertically, 20x20, radius 3}
        let (target_cb_fill, target_cb_stroke, target_cb_glyph) =
            list_checkbox_colors(colors, selected, hovered, pressed);
        let cb_fill_key = anim_key(&ElementId::Name(
            format!("{list_id}-rcbf-{item_idx}").into(),
        ));
        let cb_fill = FluentAnimator::step_color(
            cb_fill_key,
            target_cb_fill,
            ANIM_PRESS_SECS,
            Easing::Linear,
            window,
            cx,
        );
        let mut box_el = div()
            .w(px(20.0))
            .h(px(20.0))
            .rounded(px(3.0))
            .bg(cb_fill)
            .flex()
            .items_center()
            .justify_center();
        if !selected {
            box_el = box_el.border_1().border_color(target_cb_stroke);
        } else {
            box_el = box_el.child(
                div()
                    .font_family(ICON_FONT_FAMILY)
                    .text_size(px(icon_optical_size(12.0)))
                    .line_height(px(icon_optical_size(12.0)))
                    .text_color(target_cb_glyph)
                    .child(resolve_icon_glyph("CheckMark")),
            );
        }
        cell = cell.child(
            div()
                .absolute()
                .left(px(14.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(px(20.0))
                .flex()
                .items_center()
                .child(box_el),
        );
    }

    // Keyboard focus visual
    if focused {
        cell = cell.child(
            div()
                .absolute()
                .left(px(4.0))
                .right(px(4.0))
                .top(px(2.0))
                .bottom(px(2.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .border_1()
                .border_color(colors.focus_stroke_outer),
        );
    }

    cell.child(content).into_any_element()
}

#[derive(Clone)]
struct ListSpec {
    count: usize,
    item_h: Option<f32>,
    height: f32,
    sel_mode: ListSelectionMode,
    rect_select: bool,
    groups: Vec<i32>,
    names: Rc<Vec<String>>,
}

impl ListSpec {
    fn geom(&self, avg_h: f32) -> ListGeom {
        ListGeom::build(self.count, self.item_h, avg_h, &self.groups)
    }
}

/// WinUI 3 `ListView`: virtualized single/multi/extended selection list,
/// variable-height rows, sticky group headers, marquee box-selection, and
/// Fluent micro-animations.
#[derive(IntoElement)]
pub struct ListView {
    id: ElementId,
    spec: ListSpec,
    selected: Option<usize>,
    on_select: Option<ListSelectCallback>,
    render_item: ListItemCallback,
    render_header: Option<ListItemCallback>,
}

impl ListView {
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            spec: ListSpec {
                count,
                item_h: None,
                height: LIST_DEFAULT_VIEW_H,
                sel_mode: ListSelectionMode::Single,
                rect_select: false,
                groups: Vec::new(),
                names: Rc::new(Vec::new()),
            },
            selected: None,
            on_select: None,
            render_item: Rc::new(move |i| item(i).into_any_element()),
            render_header: None,
        }
    }

    /// Viewport height in logical pixels.
    pub fn height(mut self, height: f32) -> Self {
        self.spec.height = height.max(1.0);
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

impl RenderOnce for ListView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let scroll_id = ElementId::Name(format!("{id_str}-scroll").into());
        let skey = anim_key(&scroll_id);

        let is_var = self.spec.item_h.is_none() && self.spec.groups.is_empty();
        ListViewStore::ensure_entry(key, cx);
        let handle = cx.global::<ListViewStore>().states[&key].scroll.clone();
        let measured_w = f32::from(handle.bounds().size.width);
        ListViewStore::note_width(key, measured_w, is_var, cx);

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
        let scroll_y = list_read_scroll(&handle, extent, self.spec.height);

        let rt = ListViewStore::snapshot(key, scroll_y, self.spec.height, cx);
        let colors = cx.fluent_theme().colors.clone();
        let focus = rt.focus.clone();
        let focused = focus.is_focused(window) && rt.keyboard_focus;
        let multi = self.spec.sel_mode.is_multi();
        let view_w = if rt.width > 1.0 { rt.width } else { 600.0 };

        let sticky = geom.sticky_header(scroll_y, key, cx);

        let mut canvas = div()
            .relative()
            .w_full()
            .h(px(extent.max(self.spec.height)));

        let mut var_rows_rendered: Vec<usize> = Vec::new();
        if geom.total_rows > 0 {
            let (first, last) = geom.visible_range(scroll_y, self.spec.height, key, cx);
            for row in first..=last {
                if let Some(stuck) = sticky {
                    if stuck.row == row {
                        continue;
                    }
                }
                let y = geom.row_y(row, key, cx);
                let h = geom.row_h(row, key, cx);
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
                    let content = (self.render_item)(item_idx);
                    let fixed = !geom.is_variable();
                    let face = render_list_item(
                        &id_str, item_idx, h, fixed, is_sel, multi, is_hov, is_prs, is_foc,
                        &colors, content, window, cx,
                    );
                    if geom.is_variable() {
                        var_rows_rendered.push(row);
                        canvas = canvas.child(list_place(y, view_w, None, 0.0, face));
                    } else {
                        canvas = canvas.child(list_place(y, view_w, Some(h), clip_top, face));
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
                    0.0,
                    header_el,
                ));
            }
        }

        // Capture realized variable row heights on prepaint
        if geom.is_variable() && !var_rows_rendered.is_empty() {
            let rows_for_measure = var_rows_rendered;
            canvas = canvas.on_children_prepainted(move |bounds, window, cx| {
                let mut pairs = Vec::with_capacity(rows_for_measure.len());
                for (i, &row) in rows_for_measure.iter().enumerate() {
                    if let Some(b) = bounds.get(i) {
                        let h = f32::from(b.size.height);
                        if h > 1.0 {
                            pairs.push((row, h));
                        }
                    }
                }
                if ListViewStore::record_row_heights(key, &pairs, cx) {
                    window.refresh();
                }
            });
        }

        let viewport = div()
            .id(scroll_id)
            .w_full()
            .h(px(self.spec.height))
            .overflow_y_scroll()
            .track_scroll(&handle)
            .child(
                div()
                    .w_full()
                    .min_h_full()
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
                if ListViewStore::note_width(key, w, is_var, cx) {
                    window.refresh();
                }
            })
            .id(self.id)
            .relative()
            .w_full()
            .h(px(self.spec.height))
            .overflow_hidden()
            .tab_index(0)
            .track_focus(&focus)
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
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
                let mut cur_scroll = list_read_scroll(&handle_move, extent, spec_move.height);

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
                        if local_y > spec_move.height - BAND_EDGE {
                            step = (local_y - (spec_move.height - BAND_EDGE)).min(BAND_STEP);
                        } else if local_y < BAND_EDGE {
                            step = -(BAND_EDGE - local_y).min(BAND_STEP);
                        }
                        if step != 0.0 {
                            let max_s = (extent - spec_move.height).max(0.0);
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
                    geom.row_at_y(content_y, key, cx)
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
                window.focus(&focus_down, cx);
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
                let cur_scroll = list_read_scroll(&handle_down, extent, spec_down.height);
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
                let cur_scroll = list_read_scroll(&handle_up, extent, spec_up.height);
                let content_y = local_y + cur_scroll;

                if let Some(hit_row) = geom.row_at_y(content_y, key, cx) {
                    if geom.item_of_row(hit_row) == Some(item_idx) {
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
                let page_rows = (spec_key.height / geom.fixed_item_h()).floor().max(1.0) as usize;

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
                    list_scroll_to_row(
                        skey,
                        &handle_key,
                        &geom,
                        nr,
                        spec_key.height,
                        key,
                        window,
                        cx,
                    );
                    if !ctrl {
                        if let Some(item_idx) = geom.item_of_row(nr) {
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
                                    spec_key.height,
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
                    .scroll_handle(handle, extent, self.spec.height),
            );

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

        root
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
        let g = ListGeom::build(0, Some(40.0), 40.0, &[2, 0, 3]);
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
}
