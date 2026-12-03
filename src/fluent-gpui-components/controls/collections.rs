use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FocusHandle, FontWeight, Global, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, RenderOnce, ScrollDelta, ScrollEvent, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, px, relative,
};

use crate::controls::basic_input::Button;
use crate::controls::layout::scroll_viewer;
use crate::controls::primitives::{
    hairline_px, inner_border_stroke_layer, inner_border_surface_layer,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, ease_out_cubic};
use crate::theme::{ActiveFluentTheme, metrics, rgba_bytes};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type PathCallback = Rc<dyn Fn(Vec<usize>, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 `ListBox` inline list control ported from `vendor/fluxent`
/// (`flux_listbox_record`, `listbox_item_fill`, `list_item_apply_chrome`).
///
/// Unlike `ListView`, `ListBox` has no selection indicator pill: rows are
/// flush full-width rectangles inside a rounded `list_box_bg` surface, and
/// selection fills the row with `accent_default` at WinUI's 0.6 / 0.8 / 0.9
/// opacities (`0x99` / `0xcc` / `0xe6`).
#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    items: Vec<SharedString>,
    selected: Option<usize>,
    bordered: bool,
    height: Option<f32>,
    max_height: Option<f32>,
    item_height: f32,
    on_select: Option<IndexCallback>,
}

impl ListBox {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            bordered: true,
            height: None,
            max_height: None,
            item_height: 40.0,
            on_select: None,
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h.max(1.0));
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_height = Some(h.max(1.0));
        self
    }

    pub fn item_height(mut self, h: f32) -> Self {
        self.item_height = h.max(1.0);
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

fn list_accent_alpha(accent: Hsla, alpha: u8) -> Hsla {
    Hsla {
        a: alpha as f32 / 255.0,
        ..accent
    }
}

impl RenderOnce for ListBox {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let sel_rest_bg = list_accent_alpha(colors.accent_default, 0x99);
        let sel_hover_bg = list_accent_alpha(colors.accent_default, 0xcc);
        let sel_press_bg = list_accent_alpha(colors.accent_default, 0xe6);
        let text_primary = colors.text_primary;
        let selected = self.selected;
        let item_height = self.item_height;
        let on_select = self.on_select;

        let mut rows = div().w_full().flex().flex_col();

        for (i, item) in self.items.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let cb = on_select.clone();
            let (rest, hov, press) = if is_sel {
                (sel_rest_bg, sel_hover_bg, sel_press_bg)
            } else {
                (gpui::transparent_black(), hover_bg, press_bg)
            };
            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-li-{i}").into()))
                .w_full()
                .h(px(item_height))
                .pl(px(12.0))
                .pt(px(9.0))
                .pr(px(12.0))
                .pb(px(12.0))
                .flex()
                .flex_col()
                .justify_center()
                .cursor_pointer()
                .bg(rest)
                .hover(move |s| s.bg(hov))
                .active(move |s| s.bg(press))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .child(item),
                );
            if let Some(cb) = cb {
                row = row.on_click(move |_, w, cx| cb(i, w, cx));
            }
            rows = rows.child(row);
        }

        let bg = if self.bordered {
            colors.list_box_bg
        } else {
            colors.layer_default
        };
        let radius = px(metrics::CORNER_RADIUS);
        let shell = div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .bg(bg)
            .overflow_hidden();

        if let Some(h) = self.height {
            shell.h(px(h)).child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .h(h)
                    .child(rows),
            )
        } else if let Some(h) = self.max_height {
            shell.child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .max_h(h)
                    .child(rows),
            )
        } else {
            shell.child(rows)
        }
    }
}

pub fn list_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ListBox {
    ListBox::new(id, items).bordered(true)
}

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
}

struct GridRuntimeView {
    scroll: ScrollHandle,
    focus: FocusHandle,
    width: f32,
    hover: Option<usize>,
    pressed: Option<usize>,
    focused_row: i32,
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
                },
            );
            return GridRuntimeView {
                scroll,
                focus,
                width: 0.0,
                hover: None,
                pressed: None,
                focused_row: -1,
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

    fn set_focused_row(key: u64, row: i32, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.focused_row = row;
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
    id: ElementId,
    spec: GridSpec,
    selected: Option<usize>,
    on_select: Option<GridSelectCallback>,
    render_item: GridItemCallback,
    render_header: Option<GridItemCallback>,
}

impl GridView {
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            spec: GridSpec {
                count,
                item_w: GRID_DEFAULT_ITEM_W,
                item_h: GRID_DEFAULT_ITEM_H,
                height: GRID_DEFAULT_VIEW_H,
                columns: None,
                groups: Vec::new(),
            },
            selected: None,
            on_select: None,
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

    pub fn selected(mut self, selected: Option<usize>) -> Self {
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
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
        let ready = rt.width > 1.0;
        let geom = spec.geom(rt.width);
        let extent = if ready { geom.extent() } else { spec.height };
        let scroll_y = if ready {
            grid_read_scroll(&rt.scroll, extent, spec.height)
        } else {
            0.0
        };
        let focused = rt.focus.is_focused(window);
        let selected = self.selected;
        let hover = rt.hover;
        let pressed = rt.pressed;
        let focused_row = rt.focused_row;
        let handle = rt.scroll.clone();
        let focus = rt.focus.clone();

        let mut canvas = div()
            .id(ElementId::Name(format!("{id_str}-canvas").into()))
            .relative()
            .w_full()
            .h(px(extent.max(1.0)));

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
                        let face = grid_cell_face(
                            &colors,
                            selected == Some(index),
                            hover == Some(index),
                            pressed == Some(index),
                            focused && focused_row == row && selected != Some(index),
                            render_item(index),
                        );
                        let visual_w = (spec.item_w - GRID_CELL_GAP).max(1.0);
                        let visual_h = (spec.item_h - GRID_CELL_GAP).max(1.0);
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

        div()
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(b) = bounds.first() else {
                    return;
                };
                let w = f32::from(b.size.width);
                if GridStore::note_width(key, w, cx) {
                    window.refresh();
                }
            })
            .id(self.id)
            .relative()
            .w_full()
            .h(px(view_h))
            .overflow_hidden()
            .text_color(colors.text_primary)
            .tab_index(0)
            .track_focus(&focus)
            .cursor_pointer()
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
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
                window.focus(&focus_down, cx);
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
                    GridStore::set_focused_row(key, row, cx);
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
                if let Some((row, hit_item)) =
                    grid_hit_pointer(&geom, scroll_y, local_x, local_y, spec_up.item_w)
                {
                    if hit_item == item as i32 {
                        GridStore::set_focused_row(key, row, cx);
                        if let Some(cb) = on_select_up.clone() {
                            let next = if ev.modifiers.control && selected_up == Some(item) {
                                None
                            } else {
                                Some(item)
                            };
                            cb(next, window, cx);
                        }
                    }
                }
                window.refresh();
            })
            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                GridStore::take_pressed(key, cx);
                window.refresh();
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.modifiers.alt || ev.keystroke.modifiers.platform {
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
                GridStore::set_focused_row(key, target, cx);
                let key_name = ev.keystroke.key.as_str();
                // Space+Ctrl toggles. Arrows follow focus unless Ctrl is held.
                // Enter always selects. Matches `list_nav_select` / `list_item_activate`.
                if item >= 0 {
                    if key_name == "space" && ctrl {
                        if let Some(cb) = on_select_key.clone() {
                            let next = if selected_key == Some(item as usize) {
                                None
                            } else {
                                Some(item as usize)
                            };
                            cb(next, window, cx);
                        }
                    } else if (!ctrl && (nav.is_some() || key_name == "space"))
                        || key_name == "enter"
                    {
                        if let Some(cb) = on_select_key.clone() {
                            cb(Some(item as usize), window, cx);
                        }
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
    }
}

fn grid_cell_face(
    colors: &crate::theme::FluentThemeColors,
    selected: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
    content: AnyElement,
) -> impl IntoElement {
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
    } else if focused {
        face = face
            .child(grid_stroke_overlay(
                2.0,
                colors.focus_stroke_outer,
                metrics::CORNER_RADIUS,
            ))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(2.0))
                    .right(px(2.0))
                    .bottom(px(2.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(colors.focus_stroke_inner),
            );
    } else if hovered {
        face = face.child(grid_stroke_overlay(
            1.0,
            rgba_bytes(0, 0, 0, 0x37),
            metrics::CORNER_RADIUS,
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

/// Navigation button visibility for `PipsPager`, ported from `XtkPipsNavVis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PipsNavVisibility {
    Collapsed,
    Visible,
    #[default]
    OnHover,
}

const PIP_MAIN: f32 = 24.0;
const PIP_CROSS: f32 = 12.0;
const PIP_NAV: f32 = 24.0;

#[derive(Default)]
struct PipsRuntimeState {
    hovered: bool,
    hover_pip: Option<usize>,
    pressed_pip: Option<usize>,
    hover_nav: u8,   // 0=none, 1=prev, 2=next
    pressed_nav: u8, // 0=none, 1=prev, 2=next
}

#[derive(Default)]
struct PipsPagerStore {
    states: HashMap<u64, PipsRuntimeState>,
}

impl Global for PipsPagerStore {}

impl PipsPagerStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn entry(key: u64, cx: &mut App) -> &mut PipsRuntimeState {
        Self::ensure(cx);
        cx.global_mut::<Self>().states.entry(key).or_default()
    }
}

/// WinUI 3 `PipsPager` dot indicator strip ported from
/// `vendor/fluxent/src/controls/behavior/flux_pips_pager.c` and
/// `vendor/fluxent/src/controls/draw/flux_pager_record.c`.
#[derive(IntoElement)]
pub struct PipsPager {
    id: ElementId,
    count: usize,
    selected: usize,
    max_visible: Option<usize>,
    vertical: bool,
    nav_visibility: PipsNavVisibility,
    on_select: Option<IndexCallback>,
}

impl PipsPager {
    pub fn new(id: impl Into<ElementId>, count: usize, selected: usize) -> Self {
        let n = count.max(1);
        Self {
            id: id.into(),
            count: n,
            selected: selected.min(n - 1),
            max_visible: None,
            vertical: false,
            nav_visibility: PipsNavVisibility::OnHover,
            on_select: None,
        }
    }

    pub fn max_visible(mut self, max_visible: usize) -> Self {
        self.max_visible = Some(max_visible.max(1));
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn nav_visibility(mut self, vis: PipsNavVisibility) -> Self {
        self.nav_visibility = vis;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PipsPager {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let cur = self.selected;
        let n = self.count;
        let visible = self.max_visible.unwrap_or(n).min(n).max(1);
        let window_start = cur.saturating_sub(visible / 2).min(n.saturating_sub(visible));
        let vertical = self.vertical;
        let nav_vis = self.nav_visibility;
        let on_select = self.on_select;

        PipsPagerStore::ensure(cx);
        let (container_hovered, hover_pip, pressed_pip, hover_nav, pressed_nav) = {
            let st = cx
                .global::<PipsPagerStore>()
                .states
                .get(&key);
            st.map(|s| {
                (
                    s.hovered,
                    s.hover_pip,
                    s.pressed_pip,
                    s.hover_nav,
                    s.pressed_nav,
                )
            })
            .unwrap_or((false, None, None, 0, 0))
        };

        let nav_reserved = nav_vis != PipsNavVisibility::Collapsed;
        let show_nav = nav_reserved
            && n > 1
            && (nav_vis == PipsNavVisibility::Visible || container_hovered);
        let prev_enabled = cur > 0;
        let next_enabled = cur + 1 < n;

        let make_nav_btn = |is_next: bool| {
            let nav_id: u8 = if is_next { 2 } else { 1 };
            let enabled = if is_next { next_enabled } else { prev_enabled };
            let visible_glyph = show_nav && (enabled || nav_vis == PipsNavVisibility::Visible);
            let hovered = hover_nav == nav_id;
            let pressed = hovered && pressed_nav == nav_id;
            let glyph = match (vertical, is_next) {
                (false, false) => "CaretSolidLeft",
                (false, true) => "CaretSolidRight",
                (true, false) => "CaretSolidUp",
                (true, true) => "CaretSolidDown",
            };
            let fg = if !enabled {
                colors.ctrl_strong_fill_disabled
            } else if hovered || pressed {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };
            let size = if enabled && pressed { 7.0 } else { 8.0 };

            let mut btn = div()
                .id(ElementId::Name(
                    format!("{id_str}-{}", if is_next { "next" } else { "prev" }).into(),
                ))
                .size(px(PIP_NAV))
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |h, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if *h {
                        st.hover_nav = nav_id;
                    } else if st.hover_nav == nav_id {
                        st.hover_nav = 0;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    PipsPagerStore::entry(key, cx).pressed_nav = nav_id;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_nav == nav_id {
                        st.pressed_nav = 0;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_nav == nav_id {
                        st.pressed_nav = 0;
                        w.refresh();
                    }
                });

            if visible_glyph {
                if enabled {
                    btn = btn.cursor_pointer();
                    if let Some(ref cb) = on_select {
                        let cb = cb.clone();
                        let target = if is_next { cur + 1 } else { cur - 1 };
                        btn = btn.on_click(move |_, w, cx| cb(target, w, cx));
                    }
                }
                btn = btn.child(font_icon(glyph).size(size).color(fg));
            }
            btn
        };

        let mut root = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .on_hover(move |h, w, cx| {
                let st = PipsPagerStore::entry(key, cx);
                st.hovered = *h;
                if !*h {
                    st.hover_pip = None;
                    st.hover_nav = 0;
                }
                w.refresh();
            });
        root = if vertical {
            root.flex_col().w(px(PIP_MAIN))
        } else {
            root.flex_row().h(px(PIP_MAIN))
        };

        if nav_reserved {
            root = root.child(make_nav_btn(false));
        }

        for offset in 0..visible {
            let idx = window_start + offset;
            let is_sel = idx == cur;
            let is_hov = hover_pip == Some(idx);
            let is_press = is_hov && pressed_pip == Some(idx);
            let dot_size = if !is_press && (is_sel || is_hov) {
                6.0
            } else {
                4.0
            };
            let dot_color = if is_hov || is_press {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };

            let mut slot = div()
                .id(ElementId::Name(format!("{id_str}-pip-{idx}").into()))
                .w(px(if vertical { PIP_MAIN } else { PIP_CROSS }))
                .h(px(if vertical { PIP_CROSS } else { PIP_MAIN }))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_hover(move |h, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if *h {
                        st.hover_pip = Some(idx);
                    } else if st.hover_pip == Some(idx) {
                        st.hover_pip = None;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    PipsPagerStore::entry(key, cx).pressed_pip = Some(idx);
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_pip == Some(idx) {
                        st.pressed_pip = None;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_pip == Some(idx) {
                        st.pressed_pip = None;
                        w.refresh();
                    }
                })
                .child(div().size(px(dot_size)).rounded_full().bg(dot_color));

            if let Some(ref cb) = on_select {
                let cb = cb.clone();
                slot = slot.on_click(move |_, w, cx| cb(idx, w, cx));
            }
            root = root.child(slot);
        }

        if nav_reserved {
            root = root.child(make_nav_btn(true));
        }

        root
    }
}

pub fn pips_pager(id: impl Into<ElementId>, count: usize, selected: usize) -> PipsPager {
    PipsPager::new(id, count, selected)
}

const FLIP_ANIM_SECS: f64 = 0.350;
const FLIP_WHEEL_GATE_SECS: f64 = 0.200;
const FLIP_BUTTONS_ALIVE_SECS: f64 = 3.0;
const FLIP_BTN_W: f32 = 16.0;
const FLIP_BTN_H: f32 = 38.0;
const FLIP_BTN_MARGIN: f32 = 1.0;

struct FlipViewRuntimeState {
    selected: usize,
    offset_pages: f32,
    anim_from: f32,
    anim_to: f32,
    anim_start: f64,
    anim: bool,
    pointer_activity: f64,
    hovered: bool,
    hover_btn: u8,   // 0=none, 1=prev, 2=next
    pressed_btn: u8, // 0=none, 1=prev, 2=next
    last_wheel: f64,
    wheel_sign: i32,
    focus_handle: FocusHandle,
}

#[derive(Default)]
struct FlipViewStore {
    states: HashMap<u64, FlipViewRuntimeState>,
}

impl Global for FlipViewStore {}

impl FlipViewStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn get_or_init(key: u64, selected: usize, cx: &mut App) -> &mut FlipViewRuntimeState {
        Self::ensure(cx);
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus_handle = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                FlipViewRuntimeState {
                    selected,
                    offset_pages: selected as f32,
                    anim_from: selected as f32,
                    anim_to: selected as f32,
                    anim_start: 0.0,
                    anim: false,
                    pointer_activity: -1000.0,
                    hovered: false,
                    hover_btn: 0,
                    pressed_btn: 0,
                    last_wheel: -1000.0,
                    wheel_sign: 0,
                    focus_handle,
                },
            );
        }
        cx.global_mut::<Self>().states.get_mut(&key).unwrap()
    }

    fn schedule_hide_check(window: &mut Window, cx: &mut App) {
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(3050))
                    .await;
                let _ = cx.update(|window, _cx| {
                    window.refresh();
                });
            })
            .detach();
    }
}

/// WinUI 3 `FlipView` carousel ported 1:1 from
/// `vendor/fluxent/src/controls/behavior/flux_flip_view.c` and
/// `vendor/fluxent/src/controls/draw/flux_flip_view.c`:
/// - 350ms cubic ease-out (`1 - (1 - t)^3`) sliding transition for adjacent pages,
///   instant jump for non-adjacent pages (matching `flip_go`).
/// - Hover / 3s-activity overlay navigation arrows (`16x38px`, `1px` edge margin,
///   `CaretSolid` `8px`/`7px` pressed glyph, no border, hidden at boundary).
/// - 200ms direction-gated mouse wheel flipping and keyboard arrow/Home/End navigation.
#[derive(IntoElement)]
pub struct FlipView {
    id: ElementId,
    slide_count: usize,
    selected: usize,
    width: Option<f32>,
    height: f32,
    vertical: bool,
    pages: Vec<AnyElement>,
    content: Option<AnyElement>,
    on_change: Option<IndexCallback>,
}

impl FlipView {
    pub fn new(id: impl Into<ElementId>, slide_count: usize, selected: usize) -> Self {
        let n = slide_count.max(1);
        Self {
            id: id.into(),
            slide_count: n,
            selected: selected.min(n - 1),
            width: None,
            height: 300.0,
            vertical: false,
            pages: Vec::new(),
            content: None,
            on_change: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn page(mut self, page: impl IntoElement) -> Self {
        self.pages.push(page.into_any_element());
        self.slide_count = self.pages.len().max(1);
        self.selected = self.selected.min(self.slide_count - 1);
        self
    }

    pub fn pages(mut self, pages: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.pages = pages.into_iter().map(IntoElement::into_any_element).collect();
        self.slide_count = self.pages.len().max(1);
        self.selected = self.selected.min(self.slide_count - 1);
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for FlipView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let n = if !self.pages.is_empty() {
            self.pages.len()
        } else {
            self.slide_count.max(1)
        };
        let cur = self.selected.min(n - 1);
        let vertical = self.vertical;
        let height = self.height;
        let on_change = self.on_change;

        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let (offset_pages, show_nav, hover_btn, pressed_btn, focus_handle, need_frame) = {
            let st = FlipViewStore::get_or_init(key, cur, cx);

            // Sample ongoing animation before handling selection change so retargeting
            // begins seamlessly from the current visual position.
            if st.anim {
                let t = ((now - st.anim_start) / FLIP_ANIM_SECS) as f32;
                if t >= 1.0 {
                    st.offset_pages = st.anim_to;
                    st.anim = false;
                } else {
                    let e = ease_out_cubic(t);
                    st.offset_pages = st.anim_from + (st.anim_to - st.anim_from) * e;
                }
            }

            if st.selected != cur {
                let adjacent = cur.abs_diff(st.selected) == 1;
                st.selected = cur;
                let target = cur as f32;
                if adjacent && animate {
                    st.anim_from = st.offset_pages;
                    st.anim_to = target;
                    st.anim_start = now;
                    st.anim = true;
                } else {
                    st.offset_pages = target;
                    st.anim = false;
                }
            }

            let buttons_alive = (now - st.pointer_activity) < FLIP_BUTTONS_ALIVE_SECS;
            (
                st.offset_pages,
                st.hovered || buttons_alive,
                st.hover_btn,
                st.pressed_btn,
                st.focus_handle.clone(),
                st.anim,
            )
        };

        if need_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        let prev_enabled = cur > 0 && n > 1;
        let next_enabled = cur + 1 < n && n > 1;

        let make_overlay_nav = |is_next: bool| {
            let btn_id: u8 = if is_next { 2 } else { 1 };
            let is_hov = hover_btn == btn_id;
            let is_press = is_hov && pressed_btn == btn_id;
            let fg = if is_hov || is_press {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };
            let glyph = match (vertical, is_next) {
                (false, false) => "CaretSolidLeft",
                (false, true) => "CaretSolidRight",
                (true, false) => "CaretSolidUp",
                (true, true) => "CaretSolidDown",
            };
            let glyph_size = if is_press { 7.0 } else { 8.0 };

            let mut btn = div()
                .id(ElementId::Name(
                    format!("{id_str}-{}", if is_next { "next" } else { "prev" }).into(),
                ))
                .absolute()
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(colors.flip_nav_bg_default)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_hover(move |h, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if *h {
                        st.hover_btn = btn_id;
                        st.pointer_activity = now;
                    } else if st.hover_btn == btn_id {
                        st.hover_btn = 0;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    st.pressed_btn = btn_id;
                    st.pointer_activity = now;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if st.pressed_btn == btn_id {
                        st.pressed_btn = 0;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if st.pressed_btn == btn_id {
                        st.pressed_btn = 0;
                        w.refresh();
                    }
                })
                .child(font_icon(glyph).size(glyph_size).color(fg));

            btn = if !vertical {
                let top_y = ((height - FLIP_BTN_H) * 0.5).max(0.0);
                let b = btn.w(px(FLIP_BTN_W)).h(px(FLIP_BTN_H)).top(px(top_y));
                if is_next {
                    b.right(px(FLIP_BTN_MARGIN))
                } else {
                    b.left(px(FLIP_BTN_MARGIN))
                }
            } else {
                let b = btn
                    .w(px(FLIP_BTN_H))
                    .h(px(FLIP_BTN_W))
                    .left(relative(0.5))
                    .ml(px(-FLIP_BTN_H * 0.5));
                if is_next {
                    b.bottom(px(FLIP_BTN_MARGIN))
                } else {
                    b.top(px(FLIP_BTN_MARGIN))
                }
            };

            if let Some(ref cb) = on_change {
                let cb = cb.clone();
                let target = if is_next { cur + 1 } else { cur - 1 };
                btn = btn.on_click(move |_, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    st.pressed_btn = 0;
                    st.pointer_activity = now;
                    cb(target, w, cx);
                });
            }
            btn
        };

        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .bg(colors.flip_view_bg)
            .h(px(height))
            .track_focus(&focus_handle)
            .on_hover(move |h, w, cx| {
                let now = FluentAnimator::global(cx).now();
                let st = FlipViewStore::get_or_init(key, cur, cx);
                st.hovered = *h;
                if *h {
                    st.pointer_activity = now;
                } else {
                    st.hover_btn = 0;
                    st.pressed_btn = 0;
                    FlipViewStore::schedule_hide_check(w, cx);
                }
                w.refresh();
            })
            .on_mouse_move(move |_: &MouseMoveEvent, w, cx| {
                let now = FluentAnimator::global(cx).now();
                let st = FlipViewStore::get_or_init(key, cur, cx);
                let was_alive = (now - st.pointer_activity) < FLIP_BUTTONS_ALIVE_SECS;
                st.pointer_activity = now;
                if !was_alive {
                    w.refresh();
                }
            });

        root = if let Some(w) = self.width {
            root.w(px(w))
        } else {
            root.w_full()
        };

        // Click to focus for keyboard arrow navigation.
        {
            let fh = focus_handle.clone();
            root = root.on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                w.focus(&fh, cx);
            });
        }

        // Mouse wheel flipping with 200ms same-direction gate (flux_flip_handle_wheel).
        if let Some(ref cb) = on_change {
            let cb_wheel = cb.clone();
            root = root.on_scroll(move |ev: &ScrollEvent, w, cx| {
                let wheel_y = match ev.delta {
                    ScrollDelta::Lines(pt) => pt.y,
                    ScrollDelta::Pixels(pt) => f32::from(pt.y),
                };
                if wheel_y == 0.0 {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let sign = if wheel_y < 0.0 { -1 } else { 1 };
                let can_flip = {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    let ok = sign != st.wheel_sign
                        || (now - st.last_wheel) >= FLIP_WHEEL_GATE_SECS;
                    st.wheel_sign = sign;
                    st.last_wheel = now;
                    ok
                };
                if !can_flip {
                    cx.stop_propagation();
                    return;
                }
                let target = if wheel_y < 0.0 {
                    cur.checked_add(1).filter(|&i| i < n)
                } else {
                    cur.checked_sub(1)
                };
                if let Some(target) = target {
                    cb_wheel(target, w, cx);
                    cx.stop_propagation();
                }
            });

            // Keyboard arrow / Home / End navigation (flip_key).
            let cb_key = cb.clone();
            root = root.on_key_down(move |ev: &KeyDownEvent, w, cx| {
                let prev_key = if vertical { "up" } else { "left" };
                let next_key = if vertical { "down" } else { "right" };
                let target = match ev.keystroke.key.as_str() {
                    k if k == prev_key => cur.checked_sub(1),
                    k if k == next_key => cur.checked_add(1).filter(|&i| i < n),
                    "home" => Some(0).filter(|&i| i != cur),
                    "end" => Some(n - 1).filter(|&i| i != cur),
                    _ => return,
                };
                let now = FluentAnimator::global(cx).now();
                FlipViewStore::get_or_init(key, cur, cx).pointer_activity = now;
                FlipViewStore::schedule_hide_check(w, cx);
                if let Some(target) = target {
                    cb_key(target, w, cx);
                } else {
                    w.refresh();
                }
                cx.stop_propagation();
            });
        }

        // Sliding page strip
        if !self.pages.is_empty() {
            for (i, page) in self.pages.into_iter().enumerate() {
                let rel_offset = i as f32 - offset_pages;
                let slide = if vertical {
                    div()
                        .absolute()
                        .left_0()
                        .top(relative(rel_offset))
                        .w_full()
                        .h_full()
                        .child(page)
                } else {
                    div()
                        .absolute()
                        .top_0()
                        .left(relative(rel_offset))
                        .w_full()
                        .h_full()
                        .child(page)
                };
                root = root.child(slide);
            }
        } else if let Some(content) = self.content {
            root = root.child(
                div()
                    .w_full()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            );
        }

        // Hover / activity overlay navigation arrows
        if show_nav {
            if prev_enabled {
                root = root.child(make_overlay_nav(false));
            }
            if next_enabled {
                root = root.child(make_overlay_nav(true));
            }
        }

        root
    }
}

pub fn flip_view(id: impl Into<ElementId>, slide_count: usize, selected: usize) -> FlipView {
    FlipView::new(id, slide_count, selected)
}

/// Recursive `TreeNode` model matching `oxent::TreeNode`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeNode {
    pub text: String,
    pub icon: Option<String>,
    pub expanded: bool,
    pub disabled: bool,
    pub checked: bool,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Default::default()
        }
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }

    pub fn toggle_at_path(roots: &mut [TreeNode], path: &[usize]) {
        if let Some((&first, rest)) = path.split_first() {
            if let Some(node) = roots.get_mut(first) {
                if rest.is_empty() {
                    node.expanded = !node.expanded;
                } else {
                    Self::toggle_at_path(&mut node.children, rest);
                }
            }
        }
    }
}

/// WinUI 3 `TreeView` recursive hierarchical control.
#[derive(IntoElement)]
pub struct TreeView {
    id: ElementId,
    nodes: Vec<TreeNode>,
    selected_path: Option<Vec<usize>>,
    on_toggle: Option<PathCallback>,
    on_select: Option<PathCallback>,
}

impl TreeView {
    pub fn new(id: impl Into<ElementId>, nodes: Vec<TreeNode>) -> Self {
        Self {
            id: id.into(),
            nodes,
            selected_path: None,
            on_toggle: None,
            on_select: None,
        }
    }

    pub fn selected_path(mut self, path: Option<Vec<usize>>) -> Self {
        self.selected_path = path;
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TreeView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;

        fn flatten(
            nodes: &[TreeNode],
            prefix: &mut Vec<usize>,
            out: &mut Vec<(Vec<usize>, usize, TreeNode)>,
        ) {
            for (i, node) in nodes.iter().enumerate() {
                prefix.push(i);
                let depth = prefix.len() - 1;
                out.push((prefix.clone(), depth, node.clone()));
                if node.expanded && !node.children.is_empty() {
                    flatten(&node.children, prefix, out);
                }
                prefix.pop();
            }
        }

        let mut flat = Vec::new();
        let mut prefix = Vec::new();
        flatten(&self.nodes, &mut prefix, &mut flat);

        let mut tree = div()
            .id(self.id)
            .relative()
            .w_full()
            .p(px(6.0))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(inner_border_surface_layer(
                colors.layer_default,
                colors.card_stroke_default,
                Corners::all(px(metrics::CARD_CORNER_RADIUS)),
                Edges::all(true),
            ));

        for (idx, (path, depth, node)) in flat.into_iter().enumerate() {
            let is_sel = self.selected_path.as_ref() == Some(&path);
            let has_kids = !node.children.is_empty();
            let p_tog = path.clone();
            let p_sel = path;
            let on_tog = self.on_toggle.clone();
            let on_sel = self.on_select.clone();

            let mut chev = div()
                .id(ElementId::Name(format!("{id_str}-chev-{idx}").into()))
                .size(px(22.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center();

            if has_kids {
                chev = chev.cursor_pointer().hover(move |s| s.bg(hover_bg)).child(
                    font_icon(if node.expanded {
                        "ChevronDown"
                    } else {
                        "ChevronRight"
                    })
                    .size(10.0)
                    .color(text_secondary),
                );
                if let Some(cb) = on_tog {
                    chev = chev.on_click(move |_, w, cx| {
                        cx.stop_propagation();
                        cb(p_tog.clone(), w, cx);
                    });
                }
            }

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-tn-{idx}").into()))
                .h(px(32.0))
                .pl(px(8.0 + depth as f32 * 20.0))
                .pr(px(10.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .bg(if is_sel {
                    hover_bg
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .child(div().w(px(3.0)).h(px(14.0)).rounded_full().bg(if is_sel {
                    accent
                } else {
                    gpui::transparent_black()
                }))
                .child(chev);

            if let Some(icon) = node.icon {
                row = row.child(font_icon(icon).size(14.0).color(text_primary));
            }
            row = row.child(
                div()
                    .text_size(px(13.0))
                    .text_color(text_primary)
                    .child(node.text),
            );
            if let Some(cb) = on_sel {
                row = row.on_click(move |_, w, cx| cb(p_sel.clone(), w, cx));
            }
            tree = tree.child(row);
        }

        tree
    }
}

pub fn tree_view(id: impl Into<ElementId>, nodes: Vec<TreeNode>) -> TreeView {
    TreeView::new(id, nodes)
}

/// Sort direction for `DetailsHeader`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDir {
    #[default]
    Ascending,
    Descending,
}

/// Column definition for `DetailsHeader`.
#[derive(Clone, Debug)]
pub struct DetailsColumn {
    pub label: SharedString,
    pub width: f32,
}

impl DetailsColumn {
    pub fn new(label: impl Into<SharedString>, width: f32) -> Self {
        Self {
            label: label.into(),
            width,
        }
    }
}

/// WinUI 3 / Explorer-style sortable `DetailsHeader` + rows.
#[derive(IntoElement)]
pub struct DetailsHeader {
    id: ElementId,
    columns: Vec<DetailsColumn>,
    rows: Vec<Vec<SharedString>>,
    sort_col: usize,
    sort_dir: SortDir,
    on_sort: Option<IndexCallback>,
}

impl DetailsHeader {
    pub fn new(
        id: impl Into<ElementId>,
        columns: Vec<DetailsColumn>,
        rows: Vec<Vec<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            columns,
            rows,
            sort_col: 0,
            sort_dir: SortDir::Ascending,
            on_sort: None,
        }
    }

    pub fn sort(mut self, col: usize, dir: SortDir) -> Self {
        self.sort_col = col;
        self.sort_dir = dir;
        self
    }

    pub fn on_sort(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_sort = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for DetailsHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let border = colors.divider_stroke_default;
        let sort_col = self.sort_col;
        let sort_dir = self.sort_dir;
        let on_sort = self.on_sort;

        let mut header_row = div()
            .w_full()
            .h(px(36.0))
            .px(px(12.0))
            .bg(colors.layer_alt)
            .border_b_1()
            .border_color(border)
            .flex()
            .items_center()
            .gap(px(12.0));

        for (ci, col) in self.columns.iter().enumerate() {
            let is_sorted = ci == sort_col;
            let cb = on_sort.clone();
            let mut cell = div()
                .id(ElementId::Name(format!("{id_str}-col-{ci}").into()))
                .w(px(col.width))
                .h(px(28.0))
                .px(px(6.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_sorted {
                            text_primary
                        } else {
                            text_secondary
                        })
                        .child(col.label.clone()),
                );
            if is_sorted {
                cell = cell.child(
                    font_icon(if sort_dir == SortDir::Ascending {
                        "ChevronUp"
                    } else {
                        "ChevronDown"
                    })
                    .size(9.0)
                    .color(colors.accent_default),
                );
            }
            if let Some(cb) = cb {
                cell = cell.on_click(move |_, w, cx| cb(ci, w, cx));
            }
            header_row = header_row.child(cell);
        }

        let radius = px(metrics::CARD_CORNER_RADIUS);
        let mut table = div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(inner_border_surface_layer(
                colors.layer_default,
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ))
            .child(header_row);

        for (ri, row_vals) in self.rows.into_iter().enumerate() {
            let mut r = div()
                .id(ElementId::Name(format!("{id_str}-row-{ri}").into()))
                .w_full()
                .h(px(34.0))
                .px(px(12.0))
                .border_b_1()
                .border_color(border)
                .hover(move |s| s.bg(hover_bg))
                .flex()
                .items_center()
                .gap(px(12.0));
            for (ci, col) in self.columns.iter().enumerate() {
                let text = row_vals.get(ci).cloned().unwrap_or_default();
                r = r.child(
                    div()
                        .w(px(col.width))
                        .px(px(6.0))
                        .text_size(px(13.0))
                        .text_color(if ci == 0 {
                            text_primary
                        } else {
                            text_secondary
                        })
                        .child(text),
                );
            }
            table = table.child(r);
        }

        table
    }
}

pub fn details_header(
    id: impl Into<ElementId>,
    columns: Vec<DetailsColumn>,
    rows: Vec<Vec<SharedString>>,
) -> DetailsHeader {
    DetailsHeader::new(id, columns, rows)
}

/// WinUI 3 `RefreshContainer` (pull-to-refresh interactive header + body).
#[derive(IntoElement)]
pub struct RefreshContainer {
    id: ElementId,
    refreshing: bool,
    status_text: SharedString,
    content: Option<AnyElement>,
    on_refresh: Option<ClickCallback>,
}

impl RefreshContainer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            refreshing: false,
            status_text: SharedString::from("Ready"),
            content: None,
            on_refresh: None,
        }
    }

    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }

    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status_text = status.into();
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_refresh(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_refresh = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RefreshContainer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let mut btn = Button::new(
            ElementId::Name(format!("{id_str}-btn").into()),
            if self.refreshing {
                "Refreshing..."
            } else {
                "Pull / Refresh"
            },
        )
        .icon("Refresh");
        if let Some(cb) = self.on_refresh {
            btn = btn.on_click(move |w, cx| cb(w, cx));
        }

        let hairline = hairline_px(window);
        let radius = px(metrics::CARD_CORNER_RADIUS);
        let inner_radius = px((metrics::CARD_CORNER_RADIUS - f32::from(hairline)).max(0.0));

        div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .p(hairline)
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .rounded(inner_radius)
                    .bg(colors.layer_default)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .px(px(14.0))
                            .py(px(10.0))
                            .bg(colors.layer_alt)
                            .border_b_1()
                            .border_color(colors.divider_stroke_default)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(btn)
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(colors.text_secondary)
                                    .child(self.status_text),
                            ),
                    )
                    .child(div().p(px(14.0)).children(self.content)),
            )
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ))
    }
}

pub fn refresh_container(id: impl Into<ElementId>) -> RefreshContainer {
    RefreshContainer::new(id)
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
