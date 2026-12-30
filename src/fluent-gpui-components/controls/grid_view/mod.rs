mod base;
use super::list_view::{
    loading::PageSource,
    presenter::{ContainerBatch, Placement, Presenter},
};
use crate::controls::callbacks::UiEvent;
use crate::{
    ListSelectionMode, SelectionChanged, SelectionModel,
    controls::selection::{ChoiceBinding, ChoiceConfig, SelectionHandler},
};
pub use base::GridViewHandle;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    RenderOnce, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, point, px,
};

use crate::controls::scroll_viewer::scroll_viewer;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics, rgba_bytes};

type GridSelectCallback = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;
type GridItemCallback = Rc<dyn Fn(usize) -> AnyElement>;

const GRID_HEADER_H: f32 = 48.0;
const GRID_CELL_GAP: f32 = 4.0;
const GRID_DEFAULT_ITEM_W: f32 = 152.0;
const GRID_DEFAULT_ITEM_H: f32 = 104.0;
const GRID_DEFAULT_VIEW_H: f32 = 420.0;
const GRID_OVERSCAN_LINES: i32 = 4;

#[derive(Clone, Copy)]
enum GridNav {
    Cell,
    Line,
    Page,
    Edge,
}

/// Flat row geometry for a uniform or grouped grid.
///
/// Row indices match `flux_list_group.c`: ungrouped rows are item indices; grouped
/// rows interleave one header slot in front of each group's items. Lines are the
/// wrapped horizontal bands (a header always occupies a line of its own).
struct GridGeom {
    cols: i32,
    item_h: f32,
    header_h: f32,
    count: i32,
    groups: Vec<i32>,
    group_row: Vec<i32>,
    group_item: Vec<i32>,
    group_line: Vec<i32>,
}

struct GridSticky {
    group: usize,
    row: i32,
    /// Content Y where the stuck header is drawn (`flux_list_stick`).
    content_y: f32,
    content_bottom: f32,
}

fn grid_autocolumns(cross: f32, item_w: f32, explicit: Option<usize>) -> usize {
    if let Some(n) = explicit {
        if n > 0 {
            return n;
        }
    }
    if item_w <= 0.0 || cross <= 0.0 {
        return 1;
    }
    ((cross / item_w).floor() as usize).max(1)
}

fn grid_group_search(starts: &[i32], value: i32) -> usize {
    let mut lo = 0usize;
    let mut hi = starts.len() - 1;
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if starts[mid] <= value {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

fn grid_group_lower(starts: &[i32], value: i32) -> usize {
    let mut lo = 0usize;
    let mut hi = starts.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        if starts[mid] < value {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

impl GridGeom {
    fn build(count: usize, cols: usize, groups: &[i32], item_h: f32) -> Self {
        let mut geom = Self {
            cols: (cols.max(1)) as i32,
            item_h,
            header_h: GRID_HEADER_H,
            count: count as i32,
            groups: Vec::new(),
            group_row: Vec::new(),
            group_item: Vec::new(),
            group_line: Vec::new(),
        };
        if !groups.is_empty() {
            geom.set_groups(groups);
        }
        geom
    }

    fn set_groups(&mut self, sizes: &[i32]) {
        let n = sizes.len();
        self.groups.clear();
        self.groups.reserve(n);
        self.group_row = vec![0; n];
        self.group_item = vec![0; n];
        self.group_line = vec![0; n];
        let mut row = 0i32;
        let mut item = 0i32;
        for (i, &size) in sizes.iter().enumerate() {
            let size = size.max(0);
            self.groups.push(size);
            self.group_row[i] = row;
            self.group_item[i] = item;
            row += 1 + size;
            item += size;
        }
        self.count = item;
        self.relines();
    }

    fn group_span(&self, g: usize) -> i32 {
        1 + (self.groups[g] + self.cols - 1) / self.cols
    }

    fn relines(&mut self) {
        let mut line = 0i32;
        for g in 0..self.groups.len() {
            self.group_line[g] = line;
            line += self.group_span(g);
        }
    }

    fn grouped(&self) -> bool {
        !self.groups.is_empty()
    }

    fn line_count(&self) -> i32 {
        if !self.grouped() {
            if self.count <= 0 {
                return 0;
            }
            return (self.count + self.cols - 1) / self.cols;
        }
        let last = self.groups.len() - 1;
        self.group_line[last] + self.group_span(last)
    }

    fn headers_before(&self, line: i32) -> i32 {
        if !self.grouped() || line <= 0 {
            return 0;
        }
        grid_group_lower(&self.group_line, line) as i32
    }

    fn line_y(&self, line: i32) -> f32 {
        if !self.grouped() {
            return line as f32 * self.item_h;
        }
        let headers = self.headers_before(line);
        let cells = line - headers;
        headers as f32 * self.header_h + cells as f32 * self.item_h
    }

    fn extent(&self) -> f32 {
        self.line_y(self.line_count())
    }

    fn line_at(&self, y: f32) -> i32 {
        let n = self.line_count();
        if n <= 0 {
            return 0;
        }
        let mut lo = 0i32;
        let mut hi = n - 1;
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if self.line_y(mid) <= y {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }

    fn group_of_line(&self, line: i32) -> usize {
        grid_group_search(&self.group_line, line)
    }

    fn group_of_row(&self, row: i32) -> usize {
        grid_group_search(&self.group_row, row)
    }

    fn is_header_line(&self, line: i32) -> bool {
        self.grouped() && self.group_line[self.group_of_line(line)] == line
    }

    fn line_h(&self, line: i32) -> f32 {
        if self.is_header_line(line) {
            self.header_h
        } else {
            self.item_h
        }
    }

    fn line_of_row(&self, row: i32) -> i32 {
        if !self.grouped() {
            return if self.cols > 0 { row / self.cols } else { row };
        }
        let g = self.group_of_row(row);
        if row == self.group_row[g] {
            self.group_line[g]
        } else {
            self.group_line[g] + 1 + (row - self.group_row[g] - 1) / self.cols
        }
    }

    fn col_of_row(&self, row: i32) -> i32 {
        if !self.grouped() {
            return if self.cols > 0 { row % self.cols } else { 0 };
        }
        let g = self.group_of_row(row);
        if row == self.group_row[g] {
            0
        } else {
            (row - self.group_row[g] - 1) % self.cols
        }
    }

    fn line_first(&self, line: i32) -> i32 {
        if !self.grouped() {
            return line * self.cols;
        }
        let g = self.group_of_line(line);
        if line == self.group_line[g] {
            self.group_row[g]
        } else {
            self.group_row[g] + 1 + (line - self.group_line[g] - 1) * self.cols
        }
    }

    fn line_last(&self, line: i32) -> i32 {
        let first = self.line_first(line);
        let last = first + self.cols - 1;
        if !self.grouped() {
            let end = self.count - 1;
            return if last < end { last } else { end };
        }
        let g = self.group_of_line(line);
        if line == self.group_line[g] {
            return first;
        }
        let end = self.group_row[g] + self.groups[g];
        if last < end { last } else { end }
    }

    fn item_of_row(&self, row: i32) -> i32 {
        if !self.grouped() {
            return row;
        }
        let g = self.group_of_row(row);
        if row == self.group_row[g] {
            -1
        } else {
            self.group_item[g] + row - self.group_row[g] - 1
        }
    }

    fn row_of_item(&self, item: i32) -> i32 {
        if !self.grouped() {
            return item;
        }
        if self.groups.is_empty() {
            return item;
        }
        let mut g = grid_group_search(&self.group_item, item);
        while g > 0 && self.groups[g] == 0 && self.group_item[g] == item {
            g -= 1;
        }
        while g + 1 < self.groups.len() && item >= self.group_item[g] + self.groups[g] {
            g += 1;
        }
        self.group_row[g] + 1 + item - self.group_item[g]
    }

    fn last_row(&self) -> i32 {
        if self.grouped() {
            self.count + self.groups.len() as i32 - 1
        } else {
            self.count - 1
        }
    }

    fn nav_line(&self, from: i32, delta: i32) -> i32 {
        let lines = self.line_count();
        if lines <= 0 {
            return from;
        }
        let line = (self.line_of_row(from) + delta).clamp(0, lines - 1);
        let first = self.line_first(line);
        let last = self.line_last(line);
        let at = first + self.col_of_row(from);
        if at < last { at } else { last }
    }

    fn nav_target(&self, from: i32, unit: GridNav, dir: i32, page_rows: i32) -> i32 {
        let last = self.last_row();
        if last < 0 {
            return from;
        }
        let target = match unit {
            GridNav::Cell => {
                if self.cols > 1 {
                    from + dir
                } else {
                    from
                }
            }
            GridNav::Line => self.nav_line(from, dir),
            GridNav::Page => self.nav_line(from, dir * page_rows),
            GridNav::Edge => self.row_of_item(if dir < 0 { 0 } else { self.count - 1 }),
        };
        target.clamp(0, last)
    }

    fn sticky(&self, scroll_y: f32) -> Option<GridSticky> {
        if !self.grouped() || self.line_count() <= 0 {
            return None;
        }
        let line = self.line_at(scroll_y.max(0.0));
        let g = self.group_of_line(line);
        let logical_y = self.line_y(self.group_line[g]);
        if logical_y > scroll_y {
            return None;
        }
        let bottom = if g + 1 < self.groups.len() {
            self.line_y(self.group_line[g + 1])
        } else {
            self.extent()
        };
        let mut y = scroll_y.min(bottom - self.header_h);
        if y < logical_y {
            y = logical_y;
        }
        Some(GridSticky {
            group: g,
            row: self.group_row[g],
            content_y: y,
            content_bottom: y + self.header_h,
        })
    }

    /// Hit-test content coordinates. `Some((row, item))`; `item == -1` is a header.
    fn hit(&self, x: f32, y: f32, item_w: f32) -> Option<(i32, i32)> {
        if self.line_count() <= 0 || x < 0.0 || y < 0.0 || y >= self.extent() {
            return None;
        }
        let line = self.line_at(y);
        let top = self.line_y(line);
        let h = self.line_h(line);
        if y < top || y >= top + h {
            return None;
        }
        let row0 = self.line_first(line);
        if self.is_header_line(line) {
            return Some((row0, -1));
        }
        if item_w <= 0.0 {
            return None;
        }
        let col = (x / item_w).floor() as i32;
        if col < 0 || col >= self.cols {
            return None;
        }
        let row = row0 + col;
        if row > self.line_last(line) {
            return None;
        }
        Some((row, self.item_of_row(row)))
    }
}

fn grid_hit_pointer(
    geom: &GridGeom,
    scroll_y: f32,
    local_x: f32,
    local_y: f32,
    item_w: f32,
) -> Option<(i32, i32)> {
    if local_x < 0.0 || local_y < 0.0 {
        return None;
    }
    if let Some(stuck) = geom.sticky(scroll_y) {
        let screen_y = stuck.content_y - scroll_y;
        if local_y >= screen_y && local_y < screen_y + geom.header_h {
            return Some((stuck.row, -1));
        }
    }
    geom.hit(local_x, local_y + scroll_y, item_w)
}

fn grid_read_scroll(handle: &ScrollHandle, extent: f32, viewport: f32) -> f32 {
    let raw = -f32::from(handle.offset().y);
    let max_scroll = (extent - viewport).max(0.0);
    if raw > max_scroll + 0.5 {
        handle.set_offset(point(px(0.0), px(-max_scroll)));
    }
    raw.clamp(0.0, max_scroll)
}

fn grid_scroll_to(skey: u64, handle: &ScrollHandle, y: f32, cx: &mut App) {
    if let Some(entry) = FluentAnimator::global_mut(cx).scrolls.get_mut(&skey) {
        entry.wheel_active = false;
    }
    handle.set_offset(point(px(0.0), px(-y.max(0.0))));
}

struct GridRuntime {
    scroll: ScrollHandle,
    focus: FocusHandle,
    width: f32,
    hover: Option<usize>,
    pressed: Option<usize>,
    focused_row: i32,
    keyboard_focus: bool,
}

struct GridRuntimeView {
    scroll: ScrollHandle,
    focus: FocusHandle,
    width: f32,
    hover: Option<usize>,
    pressed: Option<usize>,
    focused_row: i32,
    keyboard_focus: bool,
}

#[derive(Default)]
struct GridStore {
    states: HashMap<u64, GridRuntime>,
}

impl Global for GridStore {}

impl GridStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn runtime(key: u64, cx: &mut App) -> GridRuntimeView {
        Self::ensure(cx);
        let exists = cx.global::<Self>().states.contains_key(&key);
        if !exists {
            let focus = cx.focus_handle();
            let scroll = ScrollHandle::new();
            cx.global_mut::<Self>().states.insert(
                key,
                GridRuntime {
                    scroll: scroll.clone(),
                    focus: focus.clone(),
                    width: 0.0,
                    hover: None,
                    pressed: None,
                    focused_row: -1,
                    keyboard_focus: false,
                },
            );
            return GridRuntimeView {
                scroll,
                focus,
                width: 0.0,
                hover: None,
                pressed: None,
                focused_row: -1,
                keyboard_focus: false,
            };
        }
        let st = &cx.global::<Self>().states[&key];
        GridRuntimeView {
            scroll: st.scroll.clone(),
            focus: st.focus.clone(),
            width: st.width,
            hover: st.hover,
            pressed: st.pressed,
            focused_row: st.focused_row,
            keyboard_focus: st.keyboard_focus,
        }
    }

    fn note_width(key: u64, width: f32, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if width > 1.0 && (st.width - width).abs() > 0.5 {
            st.width = width;
            true
        } else {
            false
        }
    }

    fn set_hover(key: u64, hover: Option<usize>, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.hover == hover {
            return false;
        }
        st.hover = hover;
        true
    }

    fn set_pressed(key: u64, pressed: Option<usize>, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.pressed = pressed;
        }
    }

    fn take_pressed(key: u64, cx: &mut App) -> Option<usize> {
        cx.global_mut::<Self>()
            .states
            .get_mut(&key)
            .and_then(|st| st.pressed.take())
    }

    fn set_focused_row(key: u64, row: i32, keyboard: bool, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.focused_row = row;
            st.keyboard_focus = keyboard;
        }
    }
}

#[derive(Clone)]
struct GridSpec {
    count: usize,
    item_w: f32,
    item_h: f32,
    height: f32,
    columns: Option<usize>,
    groups: Vec<i32>,
}

impl GridSpec {
    fn geom(&self, width: f32) -> GridGeom {
        let cols = grid_autocolumns(width, self.item_w, self.columns);
        GridGeom::build(self.count, cols, &self.groups, self.item_h)
    }
}

fn grid_place(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    clip_top: f32,
    child: impl IntoElement,
) -> AnyElement {
    if clip_top <= 0.5 {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .child(child)
            .into_any_element()
    } else if clip_top >= h - 0.5 {
        div().into_any_element()
    } else {
        div()
            .absolute()
            .left(px(x))
            .top(px(y + clip_top))
            .w(px(w))
            .h(px(h - clip_top))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(-clip_top))
                    .w(px(w))
                    .h(px(h))
                    .child(child),
            )
            .into_any_element()
    }
}

fn grid_stroke_overlay(thickness: f32, color: Hsla, radius: f32) -> AnyElement {
    let mut frame = div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .rounded(px(radius))
        .border_color(color);
    frame = if thickness >= 1.5 {
        frame.border_2()
    } else {
        frame.border_1()
    };
    frame.into_any_element()
}

/// WinUI 3 `GridView`: virtualized uniform cells, auto-fit columns, 2D arrow
/// navigation, accent selection ring, and sticky group headers.
///
/// Ported from `vendor/fluxent` `flux_list_view.c`, `flux_list_group.c`, and
/// `list_rec_grid_cell` in `flux_adv_record.c`. The gallery page is the
/// 10,000-cell host plus the grouped sticky-header sample.
#[derive(IntoElement)]
pub struct GridView {
    presenter: Presenter,
    page_source: Option<PageSource>,
    incremental: Option<(usize, UiEvent<usize>)>,
    check_boxes: bool,
    key_changed: Option<SelectionHandler<gpui::SharedString>>,
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    scroll_request: Option<usize>,
    controlled: bool,
    keys: Option<Rc<crate::controls::items_repeater::ItemKeys>>,
    drag: crate::controls::item_drag::ItemDrag<usize>,
    mode: ListSelectionMode,
    enabled: bool,
    follows_focus: bool,
    model: Option<SelectionModel>,
    changed: Option<SelectionHandler>,
    on_click: Option<UiEvent<usize>>,
    id: ElementId,
    spec: GridSpec,
    selected: Option<usize>,
    on_select: Option<GridSelectCallback>,
    render_item: GridItemCallback,
    render_header: Option<GridItemCallback>,
}

impl GridView {
    pub fn from_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<crate::ItemsSourceView<T>>,
        template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        let index = source.index.clone();
        let mut grid = Self::new(id, source.len(), move |i| template(source.get(i).unwrap()));
        grid.keys = Some(index);
        grid
    }
    pub fn header(mut self, el: impl IntoElement) -> Self {
        self.header = Some(el.into_any_element());
        self
    }
    pub fn footer(mut self, el: impl IntoElement) -> Self {
        self.footer = Some(el.into_any_element());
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
            presenter: Default::default(),
            page_source: None,
            incremental: None,
            check_boxes: true,
            key_changed: None,
            header: None,
            footer: None,
            drag: Default::default(),
            spec: GridSpec {
                count,
                item_w: GRID_DEFAULT_ITEM_W,
                item_h: GRID_DEFAULT_ITEM_H,
                height: GRID_DEFAULT_VIEW_H,
                columns: None,
                groups: Vec::new(),
            },
            selected: None,
            scroll_request: None,
            controlled: false,
            keys: None,
            on_select: None,
            mode: ListSelectionMode::Single,
            enabled: true,
            follows_focus: true,
            model: None,
            changed: None,
            on_click: None,
            render_item: Rc::new(move |i| item(i).into_any_element()),
            render_header: None,
        }
    }

    /// Uniform cell slot size. The painted cell is 4px inset on the right and
    /// bottom, matching `list_item_apply_chrome` for grid items.
    pub fn item_size(mut self, width: f32, height: f32) -> Self {
        self.spec.item_w = width.max(1.0);
        self.spec.item_h = height.max(1.0);
        self
    }

    /// Viewport height. Content taller than this scrolls.
    pub fn height(mut self, height: f32) -> Self {
        self.spec.height = height.max(1.0);
        self
    }

    /// Lock the column count. `0` keeps auto-fit (`floor(width / item_width)`).
    pub fn columns(mut self, columns: usize) -> Self {
        self.spec.columns = if columns > 0 { Some(columns) } else { None };
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn selection_mode(mut self, mode: ListSelectionMode) -> Self {
        self.mode = mode;
        self
    }
    pub fn scroll_into_view(mut self, index: usize) -> Self {
        self.scroll_request = Some(index);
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
        self.model = Some(SelectionModel::from_indices(usize::MAX, indices));
        self
    }
    pub fn selection_model(mut self, model: SelectionModel) -> Self {
        self.model = Some(model);
        self
    }
    pub fn single_selection_follows_focus(mut self, enabled: bool) -> Self {
        self.follows_focus = enabled;
        self
    }
    pub fn on_selection_keys_changed(
        mut self,
        f: impl Fn(SelectionChanged<gpui::SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.key_changed = Some(Rc::new(f));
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
        self.on_click = Some(Rc::new(f));
        self
    }
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.controlled = true;
        self.selected = selected;
        self
    }

    /// `None` clears the selection (Ctrl+click toggle on the current item).
    pub fn on_select(mut self, f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Group item counts. Each group starts a new row under a sticky header.
    pub fn groups<E: IntoElement>(
        mut self,
        counts: impl IntoIterator<Item = i32>,
        header: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.spec.groups = counts.into_iter().map(|n| n.max(0)).collect();
        self.render_header = Some(Rc::new(move |g| header(g).into_any_element()));
        self
    }
}

pub fn grid_view<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    item: impl Fn(usize) -> E + 'static,
) -> GridView {
    GridView::new(id, count, item)
}

impl RenderOnce for GridView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let state = self.presenter.handle.take().unwrap_or_else(|| {
            window
                .use_keyed_state(("grid-containers", key), cx, |_, _| {
                    GridViewHandle::default()
                })
                .read(cx)
                .clone()
        });
        state.bind(key, window);
        if self.mode == ListSelectionMode::None {
            self.on_select = None
        }
        let drag = self.drag.bind(key, window, cx);
        let drag_down = drag.clone();
        let drag_move = drag.clone();
        let drag_out = drag.clone();
        let id_str = self.id.to_string();
        let scroll_id = ElementId::Name(format!("{id_str}-scroll").into());
        let skey = anim_key(&scroll_id);

        let mut rt = GridStore::runtime(key, cx);
        let measured = f32::from(rt.scroll.bounds().size.width);
        if GridStore::note_width(key, measured, cx) {
            rt.width = measured;
        }
        FluentAnimator::bind_scroll_handle(skey, rt.scroll.clone(), cx);
        let _ = FluentAnimator::step_scroll(skey, window, cx);

        let colors = cx.fluent_theme().colors.clone();
        let spec = self.spec.clone();
        // Width is only known after the first layout. Until then keep the canvas
        // at the viewport so a 1-column fallback doesn't flash a million-pixel scroll range.
        let ready = rt.width > 1.0 || spec.columns.is_some();
        let geom = spec.geom(rt.width);
        let extent = if ready { geom.extent() } else { spec.height };
        let mut scroll_y = if ready {
            grid_read_scroll(&rt.scroll, extent, spec.height)
        } else {
            0.0
        };
        let focused = self.enabled && rt.keyboard_focus && rt.focus.is_focused(window);
        let selected = self.selected;
        let count = geom.count.max(0) as usize;
        let last =
            window.use_keyed_state(("grid-scroll", key), cx, |_, _| std::cell::Cell::new(None));
        let requested = self.scroll_request.filter(|&i| i < count);
        let explicit = state.pending_scroll().filter(|&i| i < count);
        if ready
            && (last.read(cx).replace(requested) != requested || explicit.is_some())
            && let Some(index) = explicit.or(requested)
        {
            if explicit.is_some() {
                state.take_scroll();
            }
            let line = geom.line_of_row(geom.row_of_item(index as i32));
            let y = geom.line_y(line);
            let cover = if geom.grouped() { geom.header_h } else { 0. };
            let min_scroll = (y + geom.line_h(line) - spec.height).max(0.).min(y);
            let max_scroll = (y - cover).max(min_scroll);
            scroll_y = scroll_y.clamp(min_scroll, max_scroll);
            grid_scroll_to(skey, &rt.scroll, scroll_y, cx);
        }
        if let Some(transition) = self.presenter.transitions[1]
            && let Some(header) = self.header.take()
        {
            self.header = Some(transition.wrap(("grid-header-enter", key), header, window, cx));
        }
        if let Some(transition) = self.presenter.transitions[2]
            && let Some(footer) = self.footer.take()
        {
            self.footer = Some(transition.wrap(("grid-footer-enter", key), footer, window, cx));
        }
        let trigger = ready
            && self.enabled
            && self.presenter.trigger == crate::IncrementalLoadingTrigger::Edge;
        let near_end =
            |threshold: usize| extent - scroll_y - spec.height <= threshold as f32 * spec.item_h;
        let requested =
            window.use_keyed_state(("grid-loading", key), cx, |_, _| std::cell::Cell::new(None));
        if trigger && let Some((threshold, cb)) = self.incremental {
            if near_end(threshold) && requested.read(cx).replace(Some(count)) != Some(count) {
                window.defer(cx, move |w, cx| cb(count, w, cx));
            }
        } else {
            requested.read(cx).set(None)
        }
        if trigger
            && let Some(page) = self.page_source
            && near_end(page.threshold)
        {
            let fetch = self.presenter.fetch.unwrap_or_else(|| {
                (spec.height / spec.item_h).ceil() as usize * geom.cols as usize
            });
            page.request(count, fetch, window, cx);
        }
        let surround = |el: AnyElement| {
            if self.header.is_none() && self.footer.is_none() {
                el
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .children(self.header)
                    .child(el)
                    .children(self.footer)
                    .into_any_element()
            }
        };
        let pending = state.pending();
        let keys = self.keys.clone();
        let current = self.presenter.cursor.take();
        let bound = pending.or(self.model).or_else(|| {
            (current.is_none() && self.controlled && self.mode == ListSelectionMode::Single)
                .then(|| SelectionModel::from_indices(count, selected))
        });
        let choices = ChoiceBinding::bind(
            key,
            ChoiceConfig {
                count,
                mode: self.mode,
                selected: bound,
                source: self.keys,
                changed: self.changed,
            }
            .synchronized(current),
            window,
            cx,
        );
        let snapshot = choices.snapshot(cx);
        state.sync(&snapshot, drag.active_source());
        if self.key_changed.is_some() {
            super::selection::observe_keys(
                key,
                snapshot.selected_indices(),
                keys.as_deref(),
                self.key_changed,
                window,
                cx,
            );
        }
        let selected = choices.first_selected(cx);
        let follows = self.follows_focus || self.mode != ListSelectionMode::Single;
        let invoke = self.on_click;
        let hover = rt.hover;
        let pressed = rt.pressed;
        let focused_row = rt.focused_row;
        let handle = rt.scroll.clone();
        let focus = rt.focus.clone();

        let mut canvas = div().relative().w_full().h(px(extent.max(1.0)));

        let mut batch = ContainerBatch::new(
            &self.presenter,
            &state,
            &id_str,
            keys.as_deref(),
            self.enabled,
        );
        let mut slot = 0;
        if ready && geom.line_count() > 0 {
            let sticky = geom.sticky(scroll_y);
            let first = (geom.line_at(scroll_y) - GRID_OVERSCAN_LINES).max(0);
            let last_line = geom.line_count() - 1;
            let last = (geom.line_at(scroll_y + spec.height) + GRID_OVERSCAN_LINES).min(last_line);
            let render_item = self.render_item.clone();
            let render_header = self.render_header.clone();

            for line in first..=last {
                if sticky.as_ref().is_some_and(|s| {
                    geom.is_header_line(line) && geom.group_of_line(line) == s.group
                }) {
                    continue;
                }
                let y = geom.line_y(line);
                if geom.is_header_line(line) {
                    slot += 1;
                    let g = geom.group_of_line(line);
                    let row = geom.line_first(line);
                    let header_focus = focused && focused_row == row;
                    canvas = canvas.child(grid_place(
                        0.0,
                        y,
                        rt.width,
                        geom.header_h,
                        0.0,
                        grid_header_face(
                            header_focus,
                            colors.focus_stroke_outer,
                            render_header.as_ref().map(|f| f(g)),
                        ),
                    ));
                    continue;
                }
                let row0 = geom.line_first(line);
                let row1 = geom.line_last(line);
                let mut row = row0;
                while row <= row1 {
                    let item = geom.item_of_row(row);
                    if item >= 0 {
                        let col = geom.col_of_row(row);
                        let index = item as usize;
                        let clip = sticky
                            .as_ref()
                            .map(|s| (s.content_bottom - y).max(0.0))
                            .unwrap_or(0.0);
                        let visual_w = (spec.item_w - GRID_CELL_GAP).max(1.0);
                        let visual_h = (spec.item_h - GRID_CELL_GAP).max(1.0);
                        let appearance = crate::ListItemState {
                            selected: choices.contains(index, cx),
                            hovered: hover == Some(index),
                            pressed: pressed == Some(index),
                            focused: focused && focused_row == row,
                            ..Default::default()
                        };
                        let content = batch.build(
                            Placement {
                                slot,
                                index,
                                group: geom.grouped().then(|| geom.group_of_row(row)),
                                height: visual_h,
                                state: appearance,
                            },
                            || render_item(index),
                            window,
                            cx,
                        );
                        let mut face = grid_cell_face(
                            &colors,
                            index,
                            appearance,
                            self.check_boxes && self.mode.is_multi(),
                            content,
                        );
                        if window.is_a11y_active() {
                            let name = self
                                .presenter
                                .item_name
                                .as_ref()
                                .map(|f| f(index))
                                .or_else(|| keys.as_ref()?.get(index).cloned());
                            face = super::accessibility::option(
                                face,
                                name,
                                index,
                                appearance.selected,
                                appearance.focused,
                                self.enabled,
                            );
                            if self.enabled {
                                let item = choices.clone();
                                let request = self.on_select.clone();
                                let invoke = invoke.clone();
                                let handle = state.clone();
                                let fh = focus.clone();
                                face = face
                                    .on_a11y_action(
                                        gpui::AccessibleAction::Click,
                                        move |_, w, cx| {
                                            item.activate(index, gpui::Modifiers::default(), w, cx);
                                            if let Some(cb) = &request {
                                                cb(Some(index), w, cx)
                                            }
                                            if let Some(cb) = &invoke {
                                                cb(index, w, cx)
                                            }
                                        },
                                    )
                                    .on_a11y_action(
                                        gpui::AccessibleAction::Focus,
                                        move |_, w, cx| {
                                            GridStore::set_focused_row(key, row, false, cx);
                                            w.focus(&fh, cx);
                                            w.refresh()
                                        },
                                    )
                                    .on_a11y_action(
                                        gpui::AccessibleAction::ScrollIntoView,
                                        move |_, w, _| handle.scroll_into_view(index, w),
                                    );
                            }
                        }
                        slot += 1;
                        canvas = canvas.child(grid_place(
                            col as f32 * spec.item_w,
                            y,
                            visual_w,
                            visual_h,
                            clip,
                            face,
                        ));
                    }
                    row += 1;
                }
            }

            if let Some(stuck) = sticky {
                let header_focus = focused && focused_row == stuck.row;
                let g = stuck.group;
                canvas = canvas.child(grid_place(
                    0.0,
                    stuck.content_y,
                    rt.width,
                    geom.header_h,
                    0.0,
                    grid_header_face(
                        header_focus,
                        colors.focus_stroke_outer,
                        render_header.as_ref().map(|f| f(g)),
                    ),
                ));
            }
        }

        let measured = batch.finish();
        let canvas = canvas
            .on_children_prepainted(move |b, w, cx| measured.publish(&b, w, cx))
            .id(ElementId::Name(format!("{id_str}-canvas").into()));
        if !self.enabled {
            let host = div()
                .on_children_prepainted(move |bounds, window, cx| {
                    if let Some(b) = bounds.first()
                        && GridStore::note_width(key, f32::from(b.size.width), cx)
                    {
                        window.defer(cx, |w, _| w.refresh());
                    }
                })
                .id(self.id)
                .w_full()
                .h(px(spec.height))
                .opacity(0.5)
                .overflow_hidden()
                .child(canvas);
            return surround(
                crate::controls::interaction::disabled_scope(host, &focus, window, cx)
                    .into_any_element(),
            );
        }
        let select_up = choices.clone();
        let click_up = invoke.clone();
        let view_h = spec.height;
        let spec_key = spec.clone();
        let spec_move = spec.clone();
        let spec_up = spec.clone();
        let on_select_key = self.on_select.clone();
        let on_select_up = self.on_select.clone();
        let selected_key = selected;
        let selected_up = selected;
        let handle_move = handle.clone();
        let handle_down = handle.clone();
        let handle_up = handle.clone();
        let focus_down = focus.clone();

        surround(
            div()
                .on_children_prepainted(move |bounds, window, cx| {
                    let Some(b) = bounds.first() else {
                        return;
                    };
                    let w = f32::from(b.size.width);
                    if GridStore::note_width(key, w, cx) {
                        window.defer(cx, |w, _| w.refresh());
                    }
                })
                .id(self.id)
                .relative()
                .w_full()
                .h(px(view_h))
                .overflow_hidden()
                .text_color(colors.text_primary)
                .role(gpui::Role::ListBox)
                .aria_label(self.presenter.name.unwrap_or_default())
                .aria_size_of_set(count)
                .a11y_synthetic_children(move |s| {
                    if self.mode.is_multi() {
                        s.parent_node().set_multiselectable()
                    }
                })
                .tab_index(0)
                .track_focus(&focus.clone().tab_stop(true))
                .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                    drag_move.track(ev, window, cx);
                    let b = handle_move.bounds();
                    if f32::from(b.size.width) < 1.0 {
                        return;
                    }
                    let width = f32::from(b.size.width);
                    let local_x = f32::from(ev.position.x - b.origin.x);
                    let local_y = f32::from(ev.position.y - b.origin.y);
                    let geom = spec_move.geom(width);
                    let scroll_y = grid_read_scroll(&handle_move, geom.extent(), spec_move.height);
                    let hit = grid_hit_pointer(&geom, scroll_y, local_x, local_y, spec_move.item_w);
                    let hover = hit.and_then(|(_, item)| (item >= 0).then_some(item as usize));
                    if GridStore::set_hover(key, hover, cx) {
                        window.refresh();
                    }
                })
                .on_hover(move |hovered, window, cx| {
                    if !hovered && GridStore::set_hover(key, None, cx) {
                        window.refresh();
                    }
                })
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                    drag_down.arm(None, ev.position);
                    window.focus(&focus_down, cx);
                    GridStore::set_focused_row(key, -1, false, cx);
                    let b = handle_down.bounds();
                    if f32::from(b.size.width) < 1.0 {
                        return;
                    }
                    let width = f32::from(b.size.width);
                    let local_x = f32::from(ev.position.x - b.origin.x);
                    let local_y = f32::from(ev.position.y - b.origin.y);
                    let geom = spec_key.geom(width);
                    let scroll_y = grid_read_scroll(&handle_down, geom.extent(), spec_key.height);
                    if let Some((row, item)) =
                        grid_hit_pointer(&geom, scroll_y, local_x, local_y, spec_key.item_w)
                    {
                        GridStore::set_focused_row(key, row, false, cx);
                        drag_down.arm((item >= 0).then_some(item as usize), ev.position);
                        GridStore::set_pressed(key, (item >= 0).then_some(item as usize), cx);
                    }
                    window.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                    let pressed_item = GridStore::take_pressed(key, cx);
                    let Some(item) = pressed_item else {
                        return;
                    };
                    let b = handle_up.bounds();
                    if f32::from(b.size.width) < 1.0 {
                        window.refresh();
                        return;
                    }
                    let width = f32::from(b.size.width);
                    let local_x = f32::from(ev.position.x - b.origin.x);
                    let local_y = f32::from(ev.position.y - b.origin.y);
                    let geom = spec_up.geom(width);
                    let scroll_y = grid_read_scroll(&handle_up, geom.extent(), spec_up.height);
                    let hit = grid_hit_pointer(&geom, scroll_y, local_x, local_y, spec_up.item_w);
                    if drag.finish(hit.and_then(|(_, i)| usize::try_from(i).ok()), window, cx) {
                        return;
                    }
                    if let Some((row, hit_item)) = hit
                        && hit_item == item as i32
                    {
                        GridStore::set_focused_row(key, row, false, cx);
                        select_up.activate(item, ev.modifiers, window, cx);
                        if let Some(cb) = &click_up {
                            cb(item, window, cx)
                        }
                        if let Some(cb) = on_select_up.clone() {
                            let next = if ev.modifiers.control && selected_up == Some(item) {
                                None
                            } else {
                                Some(item)
                            };
                            cb(next, window, cx);
                        }
                    }
                    window.refresh();
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    drag_out.finish(None, window, cx);
                    GridStore::take_pressed(key, cx);
                    window.refresh();
                })
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    if ev.keystroke.modifiers.alt || ev.keystroke.modifiers.platform {
                        return;
                    }
                    if ev.keystroke.key == "a"
                        && ev.keystroke.modifiers.control
                        && choices.select_all(window, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    let nav = match ev.keystroke.key.as_str() {
                        "left" => Some((GridNav::Cell, -1)),
                        "right" => Some((GridNav::Cell, 1)),
                        "up" => Some((GridNav::Line, -1)),
                        "down" => Some((GridNav::Line, 1)),
                        "pageup" => Some((GridNav::Page, -1)),
                        "pagedown" => Some((GridNav::Page, 1)),
                        "home" => Some((GridNav::Edge, -1)),
                        "end" => Some((GridNav::Edge, 1)),
                        "space" | "enter" => None,
                        _ => return,
                    };
                    let rt = GridStore::runtime(key, cx);
                    let width = f32::from(rt.scroll.bounds().size.width).max(rt.width);
                    if width < 1.0 {
                        return;
                    }
                    let geom = spec.geom(width);
                    if geom.count <= 0 {
                        return;
                    }
                    let ctrl = ev.keystroke.modifiers.control;
                    let page_rows = ((spec.height / spec.item_h.max(1.0)) as i32).max(1);
                    let from = rt.focused_row;
                    let target = if let Some((unit, dir)) = nav {
                        if from < 0 && !matches!(unit, GridNav::Edge) {
                            geom.row_of_item(selected_key.unwrap_or(0) as i32)
                        } else {
                            let origin = if from < 0 { 0 } else { from };
                            geom.nav_target(origin, unit, dir, page_rows)
                        }
                    } else if from < 0 {
                        geom.row_of_item(selected_key.unwrap_or(0) as i32)
                    } else {
                        from
                    };
                    let item = geom.item_of_row(target);
                    GridStore::set_focused_row(key, target, true, cx);
                    let key_name = ev.keystroke.key.as_str();
                    // Space+Ctrl toggles. Arrows follow focus unless Ctrl is held.
                    // Enter always selects. Matches `list_nav_select` / `list_item_activate`.
                    if item >= 0 && (follows || nav.is_none()) {
                        if nav.is_none()
                            && let Some(cb) = &invoke
                        {
                            cb(item as usize, window, cx)
                        }
                        if !ctrl || nav.is_none() {
                            choices.activate(item as usize, ev.keystroke.modifiers, window, cx);
                        }
                        if key_name == "space" && ctrl {
                            if let Some(cb) = on_select_key.clone() {
                                let next = if selected_key == Some(item as usize) {
                                    None
                                } else {
                                    Some(item as usize)
                                };
                                cb(next, window, cx);
                            }
                        } else if ((!ctrl && (nav.is_some() || key_name == "space"))
                            || key_name == "enter")
                            && let Some(cb) = on_select_key.clone()
                        {
                            cb(Some(item as usize), window, cx);
                        }
                    }
                    let line = geom.line_of_row(target);
                    let cover = if geom.grouped() && !geom.is_header_line(line) {
                        geom.header_h
                    } else {
                        0.0
                    };
                    let y = geom.line_y(line);
                    let h = geom.line_h(line);
                    let current = grid_read_scroll(&rt.scroll, geom.extent(), spec.height);
                    let max_scroll = (geom.extent() - spec.height).max(0.0);
                    let mut next_y = current;
                    if y < current + cover {
                        next_y = y - cover;
                    } else if y + h > current + spec.height {
                        next_y = y + h - spec.height;
                    }
                    grid_scroll_to(skey, &rt.scroll, next_y.clamp(0.0, max_scroll), cx);
                    window.refresh();
                    cx.stop_propagation();
                })
                .child(
                    scroll_viewer(scroll_id)
                        .h(view_h)
                        .scroll_handle(handle)
                        .child(canvas),
                )
                .into_any_element(),
        )
    }
}

/// Render the existing GridView item chrome for a host-owned item state.
#[derive(IntoElement)]
pub struct GridViewItemPresenter {
    index: usize,
    state: crate::ListItemState,
    checkbox: bool,
    content: AnyElement,
}
pub fn grid_view_item_presenter(
    index: usize,
    state: crate::ListItemState,
    content: impl IntoElement,
) -> GridViewItemPresenter {
    GridViewItemPresenter {
        index,
        state,
        checkbox: false,
        content: content.into_any_element(),
    }
}
impl GridViewItemPresenter {
    pub fn selection_check_mark_visual_enabled(mut self, v: bool) -> Self {
        self.checkbox = v;
        self
    }
}
impl RenderOnce for GridViewItemPresenter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        grid_cell_face(
            &cx.fluent_theme().colors,
            self.index,
            self.state,
            self.checkbox,
            self.content,
        )
    }
}
fn grid_cell_face(
    colors: &crate::theme::FluentThemeColors,
    index: usize,
    state: crate::ListItemState,
    checkbox: bool,
    content: AnyElement,
) -> gpui::Stateful<gpui::Div> {
    let crate::ListItemState {
        selected,
        hovered,
        pressed,
        focused,
        ..
    } = state;
    let fill = if selected {
        if pressed {
            colors.subtle_fill_secondary
        } else {
            colors.subtle_fill_tertiary
        }
    } else if pressed {
        colors.subtle_fill_tertiary
    } else if hovered {
        colors.subtle_fill_secondary
    } else {
        gpui::transparent_black()
    };
    let mut face = div()
        .id(("grid-cell", index))
        .size_full()
        .relative()
        .rounded(px(metrics::CORNER_RADIUS))
        .bg(fill)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(content);

    if selected {
        let ring = if pressed {
            colors.accent_tertiary
        } else if hovered {
            colors.accent_secondary
        } else {
            colors.accent_default
        };
        face = face
            .child(grid_stroke_overlay(2.0, ring, metrics::CORNER_RADIUS))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(2.0))
                    .right(px(2.0))
                    .bottom(px(2.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(colors.ctrl_solid_fill_default),
            );
    } else if hovered {
        face = face.child(grid_stroke_overlay(
            1.0,
            rgba_bytes(0, 0, 0, 0x37),
            metrics::CORNER_RADIUS,
        ));
    }
    if checkbox {
        let mut mark = div()
            .absolute()
            .top(px(6.))
            .right(px(6.))
            .size(px(18.))
            .rounded(px(4.))
            .border_1()
            .flex()
            .items_center()
            .justify_center();
        if selected {
            mark = mark
                .bg(colors.accent_default)
                .border_color(colors.accent_default)
                .child(
                    crate::font_icon("Accept")
                        .size(13.)
                        .color(colors.text_on_accent_primary),
                );
        } else {
            mark = mark
                .bg(colors.ctrl_solid_fill_default)
                .border_color(colors.text_secondary);
        }
        face = face.child(mark)
    }
    if focused {
        face = face.child(crate::controls::interaction::focus_ring_overlay(
            metrics::CORNER_RADIUS,
            0.0,
            colors.focus_stroke_outer,
            colors.focus_stroke_inner,
        ));
    }
    face
}

fn grid_header_face(focused: bool, focus: Hsla, content: Option<AnyElement>) -> impl IntoElement {
    let mut header = div()
        .size_full()
        .relative()
        .px(px(12.0))
        .pt(px(8.0))
        .pb(px(13.0))
        .flex()
        .items_start();
    if let Some(content) = content {
        header = header.child(content);
    }
    if focused {
        header = header.child(grid_stroke_overlay(2.0, focus, 0.0));
    }
    header
}

#[cfg(test)]
mod grid_geom_tests {
    use super::{GridGeom, GridNav, grid_autocolumns};

    #[test]
    fn columns_follow_width() {
        assert_eq!(grid_autocolumns(700.0, 152.0, None), 4);
        assert_eq!(grid_autocolumns(152.0, 152.0, None), 1);
        assert_eq!(grid_autocolumns(100.0, 152.0, None), 1);
        assert_eq!(grid_autocolumns(0.0, 152.0, None), 1);
        assert_eq!(grid_autocolumns(900.0, 152.0, Some(3)), 3);
    }

    #[test]
    fn ungrouped_wraps_and_navigates_in_2d() {
        let g = GridGeom::build(10, 4, &[], 104.0);
        assert_eq!(g.line_count(), 3);
        assert_eq!(g.line_of_row(0), 0);
        assert_eq!(g.line_of_row(4), 1);
        assert_eq!(g.col_of_row(5), 1);
        assert_eq!(g.line_last(1), 7);
        assert_eq!(g.line_last(2), 9);
        assert!((g.extent() - 3.0 * 104.0).abs() < 0.1);
        // Right wraps onto the next line; up keeps the column.
        assert_eq!(g.nav_target(3, GridNav::Cell, 1, 1), 4);
        assert_eq!(g.nav_target(4, GridNav::Cell, -1, 1), 3);
        assert_eq!(g.nav_target(5, GridNav::Line, -1, 1), 1);
        assert_eq!(g.nav_target(0, GridNav::Line, 1, 1), 4);
        assert_eq!(g.nav_target(6, GridNav::Edge, 1, 1), 9);
        assert_eq!(g.nav_target(6, GridNav::Edge, -1, 1), 0);
        assert_eq!(g.hit(10.0, 10.0, 152.0), Some((0, 0)));
        assert_eq!(g.hit(160.0, 10.0, 152.0), Some((1, 1)));
        assert_eq!(g.hit(10.0, 110.0, 152.0), Some((4, 4)));
        assert_eq!(g.hit(700.0, 10.0, 152.0), None);
    }

    #[test]
    fn grouped_rows_start_a_new_line_and_headers_stick() {
        let groups = [7, 12];
        let g = GridGeom::build(0, 4, &groups, 104.0);
        assert_eq!(g.count, 19);
        assert_eq!(g.line_count(), 7);
        assert_eq!(g.item_of_row(0), -1);
        assert_eq!(g.item_of_row(1), 0);
        assert_eq!(g.item_of_row(7), 6);
        assert_eq!(g.row_of_item(0), 1);
        assert_eq!(g.row_of_item(7), 9);
        assert_eq!(g.line_of_row(5), 2);
        assert_eq!(g.col_of_row(5), 0);
        assert_eq!(g.line_last(2), 7);
        for item in 0..g.count {
            assert_eq!(g.item_of_row(g.row_of_item(item)), item);
        }
        // Group 0 occupies 48 + 2*104 = 256. At scroll 0 the first header sticks.
        let top = g.sticky(0.0).unwrap();
        assert_eq!(top.group, 0);
        assert!((top.content_y - 0.0).abs() < 0.1);
        assert!((top.content_bottom - 48.0).abs() < 0.1);
        // Scrolled into the group, the header stays at the viewport top.
        let mid = g.sticky(100.0).unwrap();
        assert_eq!(mid.group, 0);
        assert!((mid.content_y - 100.0).abs() < 0.1);
        // The next header pushes this one up: group bottom is 256, so y clamps to 208.
        let push = g.sticky(220.0).unwrap();
        assert_eq!(push.group, 0);
        assert!((push.content_y - 208.0).abs() < 0.1);
        assert!((push.content_bottom - 256.0).abs() < 0.1);
        // Down from the header lands on the first cell; right steps into the items.
        assert_eq!(g.nav_target(0, GridNav::Line, 1, 1), 1);
        assert_eq!(g.nav_target(0, GridNav::Cell, 1, 1), 1);
    }
}
