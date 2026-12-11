use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, FocusHandle, FontWeight, Global, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, Pixels, RenderOnce, ScrollDelta, ScrollEvent,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
    relative,
};

use crate::controls::layout::scroll_viewer;
use crate::controls::list_view::{ListItemState, ListItemStyle, step_selection_pill_progress};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, ease_out_cubic};
use crate::theme::{ActiveFluentTheme, metrics, rgba_bytes};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type ListBoxCustomCallback = Rc<dyn Fn(usize, ListItemState) -> AnyElement>;

struct ListBoxRuntime {
    focus: FocusHandle,
    hover_item: Option<usize>,
    pressed_item: Option<usize>,
    focused_row: Option<usize>,
    keyboard_focus: bool,
}

#[derive(Default)]
struct ListBoxStore {
    states: HashMap<u64, ListBoxRuntime>,
}

impl Global for ListBoxStore {}

impl ListBoxStore {
    fn ensure_entry(key: u64, cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                ListBoxRuntime {
                    focus,
                    hover_item: None,
                    pressed_item: None,
                    focused_row: None,
                    keyboard_focus: false,
                },
            );
        }
    }

    fn snapshot(
        key: u64,
        cx: &mut App,
    ) -> (
        FocusHandle,
        Option<usize>,
        Option<usize>,
        Option<usize>,
        bool,
    ) {
        Self::ensure_entry(key, cx);
        let st = &cx.global::<Self>().states[&key];
        (
            st.focus.clone(),
            st.hover_item,
            st.pressed_item,
            st.focused_row,
            st.keyboard_focus,
        )
    }

    fn set_hover(key: u64, item: Option<usize>, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.hover_item == item {
            false
        } else {
            st.hover_item = item;
            true
        }
    }

    fn clear_hover_if(key: u64, item: usize, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.hover_item == Some(item) {
            st.hover_item = None;
            true
        } else {
            false
        }
    }

    fn set_pressed(key: u64, item: Option<usize>, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.pressed_item == item {
            false
        } else {
            st.pressed_item = item;
            true
        }
    }

    fn set_focused(key: u64, row: Option<usize>, by_keyboard: bool, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.focused_row = row;
            st.keyboard_focus = by_keyboard;
        }
    }

    fn focused_row(key: u64, cx: &App) -> Option<usize> {
        cx.global::<Self>()
            .states
            .get(&key)
            .and_then(|st| st.focused_row)
    }
}

enum ListBoxItems {
    Strings(Vec<SharedString>),
    Elements(Vec<AnyElement>),
    Custom {
        count: usize,
        render: ListBoxCustomCallback,
    },
}

impl ListBoxItems {
    fn len(&self) -> usize {
        match self {
            Self::Strings(v) => v.len(),
            Self::Elements(v) => v.len(),
            Self::Custom { count, .. } => *count,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum ListBoxHeight {
    #[default]
    Auto,
    Fixed(f32),
    Max(f32),
    Flex1,
    Fill,
}

/// WinUI 3 `ListBox` inline list control ported from `vendor/fluxent`
/// (`flux_listbox_record`, `listbox_item_fill`, `list_item_apply_chrome`).
///
/// Unlike `ListView`, `ListBox` has no selection indicator pill: in standard
/// mode rows are flush full-width rectangles inside a rounded `list_box_bg`
/// surface, and selection fills the row with `accent_default` at WinUI's
/// 0.6 / 0.8 / 0.9 opacities (`0x99` / `0xcc` / `0xe6`).
///
/// Supports plain text items (`ListBox::new` / `list_box`), arbitrary custom
/// row elements (`ListBox::with_items` / `list_box_items`), and fully
/// custom-styled state-aware rows (`ListBox::custom` / `list_box_custom`).
#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    items: ListBoxItems,
    selected: Option<usize>,
    bordered: bool,
    transparent: bool,
    height_mode: ListBoxHeight,
    item_height: Option<f32>,
    item_style: ListItemStyle,
    gap: f32,
    pad_x: f32,
    pad_y: f32,
    on_select: Option<IndexCallback>,
}

impl ListBox {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Strings(items.into_iter().map(Into::into).collect()),
            selected: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: Some(40.0),
            item_style: ListItemStyle::Standard,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
        }
    }

    /// Create a `ListBox` with arbitrary custom row elements (e.g. multi-line
    /// title/subtitle rows with status pills).
    ///
    /// Uses standard WinUI `ListBox` selection/hover chrome and auto-sizes row
    /// heights to fit content unless `.item_height(...)` is specified.
    pub fn with_items<E: IntoElement>(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = E>,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Elements(
                items
                    .into_iter()
                    .map(IntoElement::into_any_element)
                    .collect(),
            ),
            selected: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: None,
            item_style: ListItemStyle::Standard,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
        }
    }

    /// Create a `ListBox` with a state-aware custom row renderer (`ListItemStyle::Custom`).
    ///
    /// No default row background, selection fill, or inner padding is applied;
    /// `item` receives `(index, ListItemState)` to draw custom cards, accent bars,
    /// and status pills directly while keeping selection, scrolling, and keyboard
    /// navigation.
    pub fn custom<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize, ListItemState) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Custom {
                count,
                render: Rc::new(move |i, state| item(i, state).into_any_element()),
            },
            selected: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: None,
            item_style: ListItemStyle::Custom,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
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

    /// Use a transparent surface background (useful when hosting custom cards inside a sidebar).
    pub fn transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height_mode = ListBoxHeight::Fixed(h.max(1.0));
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.height_mode = ListBoxHeight::Max(h.max(1.0));
        self
    }

    /// Stretch inside a flex column (`flex_1().min_h_0().w_full()`) with a smooth `ScrollViewer`.
    pub fn flex_1(mut self) -> Self {
        self.height_mode = ListBoxHeight::Flex1;
        self
    }

    /// Fill a parent container with an explicit size (`size_full()`) with a smooth `ScrollViewer`.
    pub fn fill(mut self) -> Self {
        self.height_mode = ListBoxHeight::Fill;
        self
    }

    /// Fixed item height in logical pixels. Pass `<= 0.0` for auto-sized rows.
    pub fn item_height(mut self, h: f32) -> Self {
        self.item_height = if h > 0.0 { Some(h) } else { None };
        self
    }

    /// Size each row automatically to its content height.
    pub fn auto_item_height(mut self) -> Self {
        self.item_height = None;
        self
    }

    /// Choose standard WinUI `ListBoxItem` chrome or unstyled `Custom` rows.
    pub fn item_style(mut self, style: ListItemStyle) -> Self {
        self.item_style = style;
        self
    }

    /// Vertical spacing in logical pixels between consecutive rows.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// Uniform inner padding around the list content.
    pub fn p(mut self, pad: f32) -> Self {
        let p = pad.max(0.0);
        self.pad_x = p;
        self.pad_y = p;
        self
    }

    /// Horizontal inner padding around the list content.
    pub fn px(mut self, pad_x: f32) -> Self {
        self.pad_x = pad_x.max(0.0);
        self
    }

    /// Vertical inner padding around the list content.
    pub fn py(mut self, pad_y: f32) -> Self {
        self.pad_y = pad_y.max(0.0);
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let (focus, hover_item, pressed_item, focused_row, keyboard_focus) =
            ListBoxStore::snapshot(key, cx);
        let is_kb_focused = focus.is_focused(window) && keyboard_focus;

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let sel_rest_bg = list_accent_alpha(colors.accent_default, 0x99);
        let sel_hover_bg = list_accent_alpha(colors.accent_default, 0xcc);
        let sel_press_bg = list_accent_alpha(colors.accent_default, 0xe6);
        let text_primary = colors.text_primary;
        let focus_outer = colors.focus_stroke_outer;
        let focus_inner = colors.focus_stroke_inner;
        let selected = self.selected;
        let item_height = self.item_height;
        let item_style = self.item_style;
        let on_select = self.on_select;
        let count = self.items.len();

        let mut rows = div().w_full().flex().flex_col();
        if self.gap > 0.0 {
            rows = rows.gap(px(self.gap));
        }
        if self.pad_x > 0.0 {
            rows = rows.px(px(self.pad_x));
        }
        if self.pad_y > 0.0 {
            rows = rows.py(px(self.pad_y));
        }

        let tracks_state = matches!(self.items, ListBoxItems::Custom { .. });
        let is_strings = matches!(self.items, ListBoxItems::Strings(_));

        let built_items: Vec<AnyElement> = match self.items {
            ListBoxItems::Strings(strings) => strings
                .into_iter()
                .map(|item| {
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .child(item)
                        .into_any_element()
                })
                .collect(),
            ListBoxItems::Elements(elements) => elements,
            ListBoxItems::Custom { count, render } => (0..count)
                .map(|i| {
                    let is_sel = selected == Some(i);
                    let is_prs = pressed_item == Some(i);
                    let cpill_key =
                        anim_key(&ElementId::Name(format!("{id_str}-cpill-{i}").into()));
                    let pill_progress =
                        step_selection_pill_progress(cpill_key, is_sel, is_prs, window, cx);
                    let state = ListItemState {
                        selected: is_sel,
                        hovered: hover_item == Some(i),
                        pressed: is_prs,
                        focused: is_kb_focused && focused_row == Some(i),
                        pill_progress,
                    };
                    render(i, state)
                })
                .collect(),
        };

        for (i, content) in built_items.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let is_foc = is_kb_focused && focused_row == Some(i);
            let cb = on_select.clone();
            let focus_click = focus.clone();

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-li-{i}").into()))
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .justify_center();

            if let Some(h) = item_height {
                row = row.h(px(h));
            }

            if item_style == ListItemStyle::Standard {
                let (rest, hov, press) = if is_sel {
                    (sel_rest_bg, sel_hover_bg, sel_press_bg)
                } else {
                    (gpui::transparent_black(), hover_bg, press_bg)
                };
                if is_strings && item_height.is_some() {
                    row = row.pl(px(12.0)).pt(px(9.0)).pr(px(12.0)).pb(px(12.0));
                } else {
                    row = row.min_h(px(36.0)).px(px(12.0)).py(px(8.0));
                }
                row = row
                    .bg(rest)
                    .hover(move |s| s.bg(hov))
                    .active(move |s| s.bg(press));
                if is_foc {
                    row = row.child(
                        div()
                            .absolute()
                            .inset_0()
                            .border_2()
                            .border_color(focus_outer)
                            .child(div().size_full().border_1().border_color(focus_inner)),
                    );
                }
            }

            if tracks_state {
                let focus_down = focus.clone();
                row = row
                    .on_hover(move |hovered, window, cx| {
                        let changed = if *hovered {
                            ListBoxStore::set_hover(key, Some(i), cx)
                        } else {
                            ListBoxStore::clear_hover_if(key, i, cx)
                        };
                        if changed {
                            window.refresh();
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus_down, cx);
                        ListBoxStore::set_focused(key, Some(i), false, cx);
                        if ListBoxStore::set_pressed(key, Some(i), cx) {
                            window.refresh();
                        }
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        if ListBoxStore::set_pressed(key, None, cx) {
                            window.refresh();
                        }
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        if ListBoxStore::set_pressed(key, None, cx) {
                            window.refresh();
                        }
                    });
            }

            row = row.child(content).on_click(move |_, w, cx| {
                w.focus(&focus_click, cx);
                ListBoxStore::set_focused(key, Some(i), false, cx);
                ListBoxStore::set_pressed(key, None, cx);
                if let Some(cb) = &cb {
                    cb(i, w, cx);
                }
            });

            rows = rows.child(row);
        }

        let bg = if self.transparent {
            gpui::transparent_black()
        } else if self.bordered {
            colors.list_box_bg
        } else {
            colors.layer_default
        };
        let radius = px(metrics::CORNER_RADIUS);
        let on_select_key = on_select.clone();
        let shell = div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .bg(bg)
            .overflow_hidden()
            .tab_index(0)
            .track_focus(&focus)
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if count == 0 {
                    return;
                }
                let k = ev.keystroke.key.as_str();
                let cur = ListBoxStore::focused_row(key, cx)
                    .or(selected)
                    .unwrap_or(0)
                    .min(count - 1);
                let next = match k {
                    "up" => Some(cur.saturating_sub(1)),
                    "down" => Some((cur + 1).min(count - 1)),
                    "home" => Some(0),
                    "end" => Some(count - 1),
                    "enter" | "space" => Some(cur),
                    _ => None,
                };
                if let Some(idx) = next {
                    ListBoxStore::set_focused(key, Some(idx), true, cx);
                    if let Some(cb) = &on_select_key {
                        cb(idx, window, cx);
                    }
                    cx.stop_propagation();
                    window.refresh();
                }
            });

        match self.height_mode {
            ListBoxHeight::Fixed(h) => shell.h(px(h)).child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .h(h)
                    .child(rows),
            ),
            ListBoxHeight::Max(h) => shell.child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .max_h(h)
                    .child(rows),
            ),
            ListBoxHeight::Flex1 => shell.flex().flex_col().flex_1().min_h_0().child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .flex_1()
                    .child(rows),
            ),
            ListBoxHeight::Fill => shell.size_full().child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into())).child(rows),
            ),
            ListBoxHeight::Auto => shell.child(rows),
        }
    }
}

pub fn list_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ListBox {
    ListBox::new(id, items).bordered(true)
}

pub fn list_box_items<E: IntoElement>(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = E>,
) -> ListBox {
    ListBox::with_items(id, items).bordered(true)
}

pub fn list_box_custom<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    item: impl Fn(usize, ListItemState) -> E + 'static,
) -> ListBox {
    ListBox::custom(id, count, item).bordered(true)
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
        let window_start = cur
            .saturating_sub(visible / 2)
            .min(n.saturating_sub(visible));
        let vertical = self.vertical;
        let nav_vis = self.nav_visibility;
        let on_select = self.on_select;

        PipsPagerStore::ensure(cx);
        let (container_hovered, hover_pip, pressed_pip, hover_nav, pressed_nav) = {
            let st = cx.global::<PipsPagerStore>().states.get(&key);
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
        let show_nav =
            nav_reserved && n > 1 && (nav_vis == PipsNavVisibility::Visible || container_hovered);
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
        self.pages = pages
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect();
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
                    let ok = sign != st.wheel_sign || (now - st.last_wheel) >= FLIP_WHEEL_GATE_SECS;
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

/// Pull axis matching `FluxPullDirection` (`flux_refresh_internal.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PullDirection {
    #[default]
    TopToBottom,
    LeftToRight,
    RightToLeft,
    BottomToTop,
}

const REFRESH_PULL: f32 = 100.0;
const REFRESH_EXECUTION: f32 = 0.8;
const REFRESH_MIN_OPACITY: f32 = 0.4;
const REFRESH_PARALLAX: f32 = 0.5;
const REFRESH_EDGE: f32 = 1.0;
const REFRESH_PAN_THRESHOLD: f32 = 10.0;
const REFRESH_SPIN_SECS: f64 = 0.5;
const REFRESH_POP_SECS: f64 = 0.3;
const REFRESH_SETTLE_SECS: f64 = 0.1;
const REFRESH_PIXEL: f32 = 0.5;
const REFRESH_SCROLLBAR_ZONE: f32 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RefreshState {
    #[default]
    Idle,
    Peeking,
    Interacting,
    Pending,
    Refreshing,
}

#[derive(Clone, Copy)]
struct RefreshCfg {
    size: f32,
    thr: f32,
    dir: PullDirection,
}

#[derive(Clone, Copy)]
struct RefreshGlyph {
    direction: PullDirection,
    revealed: f32,
    angle: f32,
    scale: f32,
    color: Hsla,
}

struct RefreshPointer {
    start_x: f32,
    start_y: f32,
    origin_sx: f32,
    origin_sy: f32,
    active: bool,
}

struct RefreshRt {
    state: RefreshState,
    interaction_ratio: f32,
    interacting_for_refresh: bool,
    was_at_zero: bool,
    pull_tracking: bool,
    content_offset: f32,
    pointer: Option<RefreshPointer>,
    spin_start: f64,
    pop_start: f64,
    offset_from: f32,
    offset_to: f32,
    offset_start: f64,
    offset_animating: bool,
    applied: Option<bool>,
}

impl Default for RefreshRt {
    fn default() -> Self {
        Self {
            state: RefreshState::Idle,
            interaction_ratio: 0.0,
            interacting_for_refresh: false,
            was_at_zero: true,
            pull_tracking: false,
            content_offset: 0.0,
            pointer: None,
            spin_start: 0.0,
            pop_start: 0.0,
            offset_from: 0.0,
            offset_to: 0.0,
            offset_start: 0.0,
            offset_animating: false,
            applied: None,
        }
    }
}

struct RefreshStore {
    entries: HashMap<u64, RefreshRt>,
}

impl Default for RefreshStore {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl Global for RefreshStore {}

fn refresh_store(cx: &mut App) -> &mut RefreshStore {
    if !cx.has_global::<RefreshStore>() {
        cx.set_global(RefreshStore::default());
    }
    cx.global_mut::<RefreshStore>()
}

fn refresh_offset_sign(dir: PullDirection) -> f32 {
    match dir {
        PullDirection::BottomToTop | PullDirection::RightToLeft => -1.0,
        PullDirection::TopToBottom | PullDirection::LeftToRight => 1.0,
    }
}

fn refresh_start_angle(dir: PullDirection) -> f32 {
    match dir {
        PullDirection::LeftToRight => -std::f32::consts::FRAC_PI_2,
        PullDirection::RightToLeft => std::f32::consts::FRAC_PI_2,
        PullDirection::TopToBottom | PullDirection::BottomToTop => 0.0,
    }
}

fn refresh_armed_next(state: RefreshState, r: f32, zero: bool, thr: f32) -> RefreshState {
    match state {
        RefreshState::Idle => {
            if zero && r > thr {
                RefreshState::Pending
            } else if zero && r > 0.0 {
                RefreshState::Interacting
            } else if r > 0.0 {
                RefreshState::Peeking
            } else {
                state
            }
        }
        RefreshState::Interacting => {
            if r <= 0.0 {
                RefreshState::Idle
            } else if r > thr {
                RefreshState::Pending
            } else {
                state
            }
        }
        RefreshState::Pending => {
            if r <= 0.0 {
                RefreshState::Idle
            } else if r <= thr {
                RefreshState::Interacting
            } else {
                state
            }
        }
        RefreshState::Peeking | RefreshState::Refreshing => state,
    }
}

fn refresh_enter(rt: &mut RefreshRt, state: RefreshState, now: f64) {
    if rt.state == state {
        return;
    }
    rt.state = state;
    if state == RefreshState::Pending {
        rt.pop_start = now;
    } else if state == RefreshState::Refreshing {
        rt.spin_start = now;
    }
}

fn refresh_animate_offset(rt: &mut RefreshRt, target: f32, now: f64, animate: bool) {
    rt.offset_from = rt.content_offset;
    rt.offset_to = target;
    rt.offset_start = now;
    rt.offset_animating = animate && (rt.offset_from - target).abs() > 0.01;
    if !rt.offset_animating {
        rt.content_offset = target;
    }
}

fn refresh_begin(rt: &mut RefreshRt, now: f64, cfg: RefreshCfg, animate: bool) {
    rt.interacting_for_refresh = false;
    rt.pull_tracking = false;
    rt.pointer = None;
    refresh_enter(rt, RefreshState::Refreshing, now);
    refresh_animate_offset(
        rt,
        refresh_offset_sign(cfg.dir) * cfg.size * cfg.thr,
        now,
        animate,
    );
}

fn refresh_complete(rt: &mut RefreshRt, now: f64, animate: bool) {
    rt.interaction_ratio = 0.0;
    rt.was_at_zero = true;
    rt.interacting_for_refresh = false;
    rt.pull_tracking = false;
    rt.pointer = None;
    refresh_enter(rt, RefreshState::Idle, now);
    refresh_animate_offset(rt, 0.0, now, animate);
}

fn refresh_on_ratio(rt: &mut RefreshRt, r: f32, cfg: RefreshCfg, now: f64) {
    let r = r.clamp(0.0, 1.0);
    if rt.interacting_for_refresh {
        let next = refresh_armed_next(rt.state, r, rt.was_at_zero, cfg.thr);
        refresh_enter(rt, next, now);
    } else if rt.state != RefreshState::Refreshing {
        let next = if r > 0.0 {
            RefreshState::Peeking
        } else {
            RefreshState::Idle
        };
        refresh_enter(rt, next, now);
    }
    rt.interaction_ratio = r;
    rt.was_at_zero = r == 0.0;
    rt.offset_animating = false;
    rt.content_offset = refresh_offset_sign(cfg.dir) * cfg.size * r;
}

fn refresh_on_lift(rt: &mut RefreshRt, now: f64, cfg: RefreshCfg, animate: bool) -> bool {
    let state = rt.state;
    rt.interacting_for_refresh = false;
    rt.pull_tracking = false;
    if state == RefreshState::Pending {
        refresh_begin(rt, now, cfg, animate);
        true
    } else if state != RefreshState::Refreshing {
        refresh_complete(rt, now, animate);
        false
    } else {
        false
    }
}

fn refresh_sync(rt: &mut RefreshRt, refreshing: bool, now: f64, cfg: RefreshCfg, animate: bool) {
    if rt.applied == Some(refreshing) {
        return;
    }
    let prev = rt.applied;
    rt.applied = Some(refreshing);
    if prev.is_none() && !refreshing {
        return;
    }
    if refreshing {
        if rt.state != RefreshState::Refreshing {
            refresh_begin(rt, now, cfg, animate);
        }
    } else if rt.state == RefreshState::Refreshing {
        refresh_complete(rt, now, animate);
    }
}

fn refresh_step(rt: &mut RefreshRt, now: f64, animate: bool) -> bool {
    if rt.offset_animating {
        let t = if animate {
            ((now - rt.offset_start) / REFRESH_SETTLE_SECS).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        rt.content_offset = rt.offset_from + (rt.offset_to - rt.offset_from) * t;
        rt.offset_animating = t < 1.0;
    }
    let spinning = rt.state == RefreshState::Refreshing && animate;
    let popping =
        rt.state == RefreshState::Pending && animate && (now - rt.pop_start) < REFRESH_POP_SECS;
    rt.offset_animating || spinning || popping
}

fn refresh_pop_scale(t: f32) -> f32 {
    if t < 0.5 {
        1.0 + 0.5 * (t / 0.5)
    } else {
        1.5 - 0.5 * ((t - 0.5) / 0.5)
    }
}

fn refresh_glyph_angle(
    state: RefreshState,
    ratio: f32,
    thr: f32,
    start: f32,
    spin_elapsed: f64,
) -> f32 {
    if state == RefreshState::Refreshing {
        let frac = (spin_elapsed.max(0.0) % REFRESH_SPIN_SECS) / REFRESH_SPIN_SECS;
        start + frac as f32 * std::f32::consts::TAU
    } else {
        let denom = if thr > 0.0 { thr } else { REFRESH_EXECUTION };
        start + std::f32::consts::TAU * (ratio.clamp(0.0, denom) / denom)
    }
}

fn refresh_reveal(state: RefreshState, ratio: f32, thr: f32) -> f32 {
    if state == RefreshState::Refreshing {
        thr
    } else {
        ratio.clamp(0.0, 1.0)
    }
}

fn refresh_glyph_opacity(state: RefreshState) -> f32 {
    match state {
        RefreshState::Peeking | RefreshState::Pending | RefreshState::Refreshing => 1.0,
        RefreshState::Idle | RefreshState::Interacting => REFRESH_MIN_OPACITY,
    }
}

fn refresh_visual(
    rt: &RefreshRt,
    now: f64,
    cfg: RefreshCfg,
    animate: bool,
    color: Hsla,
) -> RefreshGlyph {
    let revealed = refresh_reveal(rt.state, rt.interaction_ratio, cfg.thr) * cfg.size;
    let spin_elapsed = if rt.state == RefreshState::Refreshing && animate {
        now - rt.spin_start
    } else {
        0.0
    };
    let scale = if rt.state == RefreshState::Pending && animate {
        let t = ((now - rt.pop_start) / REFRESH_POP_SECS) as f32;
        if (0.0..1.0).contains(&t) {
            refresh_pop_scale(t)
        } else {
            1.0
        }
    } else {
        1.0
    };
    let mut color = color;
    color.a *= refresh_glyph_opacity(rt.state);
    RefreshGlyph {
        direction: cfg.dir,
        revealed,
        angle: refresh_glyph_angle(
            rt.state,
            rt.interaction_ratio,
            cfg.thr,
            refresh_start_angle(cfg.dir),
            spin_elapsed,
        ),
        scale,
        color,
    }
}

fn refresh_translation(dir: PullDirection, offset: f32) -> (f32, f32) {
    match dir {
        PullDirection::LeftToRight | PullDirection::RightToLeft => (offset, 0.0),
        PullDirection::TopToBottom | PullDirection::BottomToTop => (0.0, offset),
    }
}

fn refresh_glyph_center(
    dir: PullDirection,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    revealed: f32,
) -> (f32, f32) {
    let mid_x = x + w * 0.5;
    let mid_y = y + h * 0.5;
    let travel = revealed * REFRESH_PARALLAX;
    match dir {
        PullDirection::TopToBottom => (mid_x, y + travel),
        PullDirection::BottomToTop => (mid_x, y + h - travel),
        PullDirection::LeftToRight => (x + travel, mid_y),
        PullDirection::RightToLeft => (x + w - travel, mid_y),
    }
}

fn refresh_overpull(dir: PullDirection, new_sx: f32, new_sy: f32, max_x: f32, max_y: f32) -> f32 {
    match dir {
        PullDirection::TopToBottom => {
            if new_sy < 0.0 {
                -new_sy
            } else {
                0.0
            }
        }
        PullDirection::BottomToTop => {
            if new_sy > max_y {
                new_sy - max_y
            } else {
                0.0
            }
        }
        PullDirection::LeftToRight => {
            if new_sx < 0.0 {
                -new_sx
            } else {
                0.0
            }
        }
        PullDirection::RightToLeft => {
            if new_sx > max_x {
                new_sx - max_x
            } else {
                0.0
            }
        }
    }
}

fn refresh_at_edge(dir: PullDirection, sx: f32, sy: f32, max_x: f32, max_y: f32) -> bool {
    match dir {
        PullDirection::TopToBottom => sy < REFRESH_EDGE,
        PullDirection::BottomToTop => sy > max_y - REFRESH_EDGE,
        PullDirection::LeftToRight => sx < REFRESH_EDGE,
        PullDirection::RightToLeft => sx > max_x - REFRESH_EDGE,
    }
}

fn refresh_on_scrollbar(
    dir: PullDirection,
    bounds: Bounds<Pixels>,
    pos_x: f32,
    pos_y: f32,
) -> bool {
    let left = f32::from(bounds.origin.x);
    let top = f32::from(bounds.origin.y);
    let right = f32::from(bounds.right());
    let bottom = f32::from(bounds.bottom());
    match dir {
        PullDirection::LeftToRight | PullDirection::RightToLeft => {
            pos_y >= top && bottom - pos_y < REFRESH_SCROLLBAR_ZONE
        }
        PullDirection::TopToBottom | PullDirection::BottomToTop => {
            pos_x >= left && right - pos_x < REFRESH_SCROLLBAR_ZONE
        }
    }
}

/// `(scroll_x, scroll_y, max_x, max_y)` for a `ListView` viewport id `{list}-scroll`.
fn refresh_scroll_extents(key: Option<u64>, cx: &App) -> Option<(f32, f32, f32, f32)> {
    let key = key?;
    let entry = FluentAnimator::global(cx).scrolls.get(&key)?;
    let off = entry.handle.offset();
    let max = entry.handle.max_offset();
    Some((
        (-f32::from(off.x)).max(0.0),
        (-f32::from(off.y)).max(0.0),
        f32::from(max.x).max(0.0),
        f32::from(max.y).max(0.0),
    ))
}

fn refresh_list_scroll_key(list_id: &ElementId) -> u64 {
    anim_key(&ElementId::Name(format!("{list_id}-scroll").into()))
}

fn paint_refresh_glyph(window: &mut Window, bounds: Bounds<Pixels>, glyph: RefreshGlyph) {
    if glyph.revealed <= REFRESH_PIXEL || glyph.color.a <= 0.001 {
        return;
    }
    let x = f32::from(bounds.origin.x);
    let y = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let (cx, cy) = refresh_glyph_center(glyph.direction, x, y, w, h, glyph.revealed);
    let angle = glyph.angle;
    let scale = glyph.scale;
    let map = |lx: f32, ly: f32| {
        let c = scale * angle.cos();
        let s = scale * angle.sin();
        point(px(cx + c * lx - s * ly), px(cy + s * lx + c * ly))
    };

    // Upright Segoe Fluent "Refresh" (`E72C`): ring opening at the top, arrow pointing right.
    let end = -std::f32::consts::FRAC_PI_2;
    let start = end - (std::f32::consts::TAU - 1.15);
    let ring_end = end - 0.08;
    let r_out = 7.5;
    let r_in = 5.05;
    let n = 26i32;
    let mut pb = PathBuilder::fill();
    for i in 0..n {
        let t0 = i as f32 / n as f32;
        let t1 = (i + 1) as f32 / n as f32;
        let a0 = start + (ring_end - start) * t0;
        let a1 = start + (ring_end - start) * t1;
        pb.move_to(map(a0.cos() * r_out, a0.sin() * r_out));
        pb.line_to(map(a1.cos() * r_out, a1.sin() * r_out));
        pb.line_to(map(a1.cos() * r_in, a1.sin() * r_in));
        pb.line_to(map(a0.cos() * r_in, a0.sin() * r_in));
        pb.close();
    }
    let mid = (r_out + r_in) * 0.5;
    let tx = -end.sin();
    let ty = end.cos();
    let nx = end.cos();
    let ny = end.sin();
    let tip = 5.4;
    let flare = (r_out - r_in) * 0.5 + 2.6;
    let back = 0.4;
    pb.move_to(map(nx * mid + tx * tip, ny * mid + ty * tip));
    pb.line_to(map(
        nx * (mid + flare) - tx * back,
        ny * (mid + flare) - ty * back,
    ));
    pb.line_to(map(
        nx * (mid - flare) - tx * back,
        ny * (mid - flare) - ty * back,
    ));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, glyph.color);
    }
}

/// WinUI 3 `RefreshContainer` / `PullToRefresh`.
///
/// Ported from `vendor/fluxent`:
/// - `src/controls/behavior/flux_refresh.c` (idle / peeking / interacting / pending / refreshing,
///   100ms linear settle, 300ms threshold pop, 500ms spin)
/// - `src/controls/draw/flux_container_record.c` (`flux_rec_refresh_overlay`: parallax 0.5,
///   indicator travels with the pull, opacity 0.4 until peeking / pending / refreshing)
/// - `src/input/flux_input_scroll.c` (mouse pull only once the linked scroll is already on the
///   pull edge, after a 10px drag)
#[derive(IntoElement)]
pub struct RefreshContainer {
    id: ElementId,
    height: f32,
    refreshing: bool,
    direction: PullDirection,
    visualizer_size: f32,
    threshold_ratio: f32,
    scroll_list: Option<ElementId>,
    content: Option<AnyElement>,
    on_refresh: Option<ClickCallback>,
}

impl RefreshContainer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            height: 360.0,
            refreshing: false,
            direction: PullDirection::TopToBottom,
            visualizer_size: REFRESH_PULL,
            threshold_ratio: REFRESH_EXECUTION,
            scroll_list: None,
            content: None,
            on_refresh: None,
        }
    }

    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }

    /// Viewport height. The child (typically a `ListView` of the same height) is translated
    /// inside this clip when the user pulls.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.0);
        self
    }

    pub fn direction(mut self, direction: PullDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn visualizer_size(mut self, size: f32) -> Self {
        if size > 0.0 {
            self.visualizer_size = size;
        }
        self
    }

    pub fn threshold_ratio(mut self, ratio: f32) -> Self {
        if ratio > 0.0 {
            self.threshold_ratio = ratio;
        }
        self
    }

    /// Bind pull detection to a `ListView` whose id is `list_id`.
    /// The list's scroll viewport is `{list_id}-scroll`. Pull starts only when that
    /// scroll is already on the pull edge.
    pub fn scroll_list(mut self, list_id: impl Into<ElementId>) -> Self {
        self.scroll_list = Some(list_id.into());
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
        let key = anim_key(&self.id);
        let cfg = RefreshCfg {
            size: self.visualizer_size,
            thr: self.threshold_ratio,
            dir: self.direction,
        };
        let scroll_key = self.scroll_list.as_ref().map(refresh_list_scroll_key);
        let refreshing = self.refreshing;
        let height = self.height;
        let on_refresh = self.on_refresh;
        let color = cx.fluent_theme().colors.text_primary;
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let (ox, oy, glyph, schedule) = {
            let rt = refresh_store(cx).entries.entry(key).or_default();
            refresh_sync(rt, refreshing, now, cfg, animate);
            let schedule = refresh_step(rt, now, animate);
            let glyph = refresh_visual(rt, now, cfg, animate, color);
            let (ox, oy) = refresh_translation(cfg.dir, rt.content_offset);
            (ox, oy, glyph, schedule)
        };
        if schedule {
            FluentAnimator::schedule_frame(window, cx);
        }

        let mut shifted = match cfg.dir {
            PullDirection::LeftToRight | PullDirection::RightToLeft => {
                div().absolute().top_0().bottom_0().left(px(ox)).w_full()
            }
            PullDirection::TopToBottom | PullDirection::BottomToTop => div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(oy))
                .h(px(height)),
        };
        if let Some(content) = self.content {
            shifted = shifted.child(content);
        }

        let overlay = canvas(
            |_bounds, _window, _cx| (),
            move |bounds, _, window, _cx| {
                paint_refresh_glyph(window, bounds, glyph);
                let bounds_down = bounds;
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, _window, cx| {
                    if phase != DispatchPhase::Bubble
                        || ev.button != MouseButton::Left
                        || !bounds_down.contains(&ev.position)
                    {
                        return;
                    }
                    let px_x = f32::from(ev.position.x);
                    let px_y = f32::from(ev.position.y);
                    if refresh_on_scrollbar(cfg.dir, bounds_down, px_x, px_y) {
                        return;
                    }
                    let (sx, sy, max_x, max_y) =
                        refresh_scroll_extents(scroll_key, cx).unwrap_or((0.0, 0.0, 0.0, 0.0));
                    if scroll_key.is_some() && !refresh_at_edge(cfg.dir, sx, sy, max_x, max_y) {
                        return;
                    }
                    let rt = refresh_store(cx).entries.entry(key).or_default();
                    if rt.state == RefreshState::Refreshing {
                        return;
                    }
                    rt.pointer = Some(RefreshPointer {
                        start_x: px_x,
                        start_y: px_y,
                        origin_sx: sx,
                        origin_sy: sy,
                        active: false,
                    });
                });

                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || !ev.dragging() {
                        return;
                    }
                    let px_x = f32::from(ev.position.x);
                    let px_y = f32::from(ev.position.y);
                    let now = FluentAnimator::global(cx).now();
                    let animate = FluentAnimator::global(cx).animations_enabled();
                    let extents = refresh_scroll_extents(scroll_key, cx);
                    let (max_x, max_y) =
                        extents.map(|(_, _, mx, my)| (mx, my)).unwrap_or((0.0, 0.0));
                    let apply_scroll = {
                        let rt = refresh_store(cx).entries.entry(key).or_default();
                        if rt.state == RefreshState::Refreshing || rt.pointer.is_none() {
                            return;
                        }
                        let (start_x, start_y, origin_sx, origin_sy, was_active) = {
                            let pointer = rt.pointer.as_ref().unwrap();
                            (
                                pointer.start_x,
                                pointer.start_y,
                                pointer.origin_sx,
                                pointer.origin_sy,
                                pointer.active,
                            )
                        };
                        let dx = px_x - start_x;
                        let dy = px_y - start_y;
                        if !was_active
                            && dx * dx + dy * dy < REFRESH_PAN_THRESHOLD * REFRESH_PAN_THRESHOLD
                        {
                            return;
                        }
                        let new_sx = origin_sx - dx;
                        let new_sy = origin_sy - dy;
                        let over = refresh_overpull(cfg.dir, new_sx, new_sy, max_x, max_y);
                        if over > 0.0 {
                            if !rt.pull_tracking {
                                rt.interacting_for_refresh = true;
                                rt.was_at_zero = true;
                            }
                            rt.pull_tracking = true;
                            if let Some(pointer) = rt.pointer.as_mut() {
                                pointer.active = true;
                            }
                            refresh_on_ratio(rt, over / cfg.size, cfg, now);
                        } else if rt.pull_tracking {
                            refresh_on_ratio(rt, 0.0, cfg, now);
                        } else {
                            return;
                        }
                        let active = rt.pointer.as_ref().is_some_and(|p| p.active);
                        if !active {
                            return;
                        }
                        Some((new_sx.clamp(0.0, max_x), new_sy.clamp(0.0, max_y)))
                    };
                    if extents.is_some() {
                        if let Some(skey) = scroll_key {
                            if let Some((sx, sy)) = apply_scroll {
                                FluentAnimator::scroll_set_immediate(
                                    skey,
                                    Some(sx),
                                    Some(sy),
                                    window,
                                    cx,
                                );
                            }
                        }
                    }
                    if animate {
                        FluentAnimator::schedule_frame(window, cx);
                    }
                    window.refresh();
                });

                let on_refresh = on_refresh.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                        return;
                    }
                    let now = FluentAnimator::global(cx).now();
                    let animate = FluentAnimator::global(cx).animations_enabled();
                    let (report, active) = {
                        let rt = refresh_store(cx).entries.entry(key).or_default();
                        let active = rt.pointer.as_ref().is_some_and(|p| p.active);
                        if !rt.pointer.is_some() {
                            return;
                        }
                        rt.pointer = None;
                        let report = if active {
                            refresh_on_lift(rt, now, cfg, animate)
                        } else {
                            false
                        };
                        (report, active)
                    };
                    if !active {
                        return;
                    }
                    if report {
                        if let Some(cb) = &on_refresh {
                            cb(window, cx);
                        }
                    }
                    if animate {
                        FluentAnimator::schedule_frame(window, cx);
                    }
                    window.refresh();
                });
            },
        )
        .absolute()
        .inset_0();

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .child(shifted)
            .child(overlay)
    }
}

pub fn refresh_container(id: impl Into<ElementId>) -> RefreshContainer {
    RefreshContainer::new(id)
}

#[cfg(test)]
mod refresh_tests {
    use super::{
        PullDirection, RefreshCfg, RefreshRt, RefreshState, refresh_armed_next, refresh_begin,
        refresh_glyph_angle, refresh_glyph_center, refresh_offset_sign, refresh_on_ratio,
        refresh_overpull, refresh_pop_scale, refresh_reveal, refresh_step,
    };

    fn cfg() -> RefreshCfg {
        RefreshCfg {
            size: 100.0,
            thr: 0.8,
            dir: PullDirection::TopToBottom,
        }
    }

    #[test]
    fn armed_transitions_match_flux_refresh() {
        let thr = 0.8;
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.0, true, thr),
            RefreshState::Idle
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.5, true, thr),
            RefreshState::Interacting
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.9, true, thr),
            RefreshState::Pending
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Idle, 0.5, false, thr),
            RefreshState::Peeking
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Interacting, 0.0, false, thr),
            RefreshState::Idle
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Interacting, 0.9, false, thr),
            RefreshState::Pending
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Pending, 0.5, false, thr),
            RefreshState::Interacting
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Pending, 0.0, true, thr),
            RefreshState::Idle
        );
        assert_eq!(
            refresh_armed_next(RefreshState::Refreshing, 0.2, true, thr),
            RefreshState::Refreshing
        );
    }

    #[test]
    fn pull_offset_threshold_and_overpull_match_flux_refresh() {
        assert_eq!(refresh_offset_sign(PullDirection::TopToBottom), 1.0);
        assert_eq!(refresh_offset_sign(PullDirection::BottomToTop), -1.0);
        assert_eq!(
            refresh_overpull(PullDirection::TopToBottom, 0.0, -80.0, 0.0, 400.0),
            80.0
        );
        assert_eq!(
            refresh_overpull(PullDirection::TopToBottom, 0.0, 12.0, 0.0, 400.0),
            0.0
        );
        assert_eq!(
            refresh_overpull(PullDirection::BottomToTop, 0.0, 430.0, 0.0, 400.0),
            30.0
        );

        let mut rt = RefreshRt::default();
        rt.interacting_for_refresh = true;
        refresh_on_ratio(&mut rt, 0.8, cfg(), 1.0);
        assert_eq!(rt.state, RefreshState::Interacting);
        refresh_on_ratio(&mut rt, 0.9, cfg(), 1.0);
        assert_eq!(rt.state, RefreshState::Pending);
        assert!((rt.content_offset - 90.0).abs() < 0.01);
        refresh_on_ratio(&mut rt, 1.2, cfg(), 1.0);
        assert!((rt.interaction_ratio - 1.0).abs() < 0.01);
        assert!((rt.content_offset - 100.0).abs() < 0.01);

        refresh_begin(&mut rt, 2.0, cfg(), true);
        assert_eq!(rt.state, RefreshState::Refreshing);
        assert!((rt.offset_to - 80.0).abs() < 0.01);
        assert!(refresh_step(&mut rt, 2.05, true));
        // 100ms linear settle, halfway from 100px back to the 80px threshold hold.
        assert!((rt.content_offset - 90.0).abs() < 0.5);
    }

    #[test]
    fn glyph_motion_matches_flux_snap_refresh() {
        assert!((refresh_pop_scale(0.0) - 1.0).abs() < 0.001);
        assert!((refresh_pop_scale(0.5) - 1.5).abs() < 0.001);
        assert!((refresh_pop_scale(1.0) - 1.0).abs() < 0.001);
        let tau = std::f32::consts::TAU;
        let angle = refresh_glyph_angle(RefreshState::Interacting, 0.4, 0.8, 0.0, 0.0);
        assert!((angle - tau * 0.5).abs() < 0.001);
        let spun = refresh_glyph_angle(RefreshState::Refreshing, 1.0, 0.8, 0.0, 0.25);
        assert!((spun - tau * 0.5).abs() < 0.001);
        assert!((refresh_reveal(RefreshState::Refreshing, 1.0, 0.8) - 0.8).abs() < 0.001);
        let (cx, cy) =
            refresh_glyph_center(PullDirection::TopToBottom, 0.0, 10.0, 200.0, 360.0, 80.0);
        assert!((cx - 100.0).abs() < 0.01);
        assert!((cy - 50.0).abs() < 0.01);
    }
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
