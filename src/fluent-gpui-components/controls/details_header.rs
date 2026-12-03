//! File Explorer column header, ported from
//! `vendor/fluxent/src/controls/behavior/flux_colheader.c`,
//! `vendor/fluxent/src/controls/data/flux_colheader_data.h`, and
//! `vendor/fluxent/src/controls/draw/flux_colheader_record.c`.
//!
//! Press tilt's 3D `rotate_x` / `rotate_y` are drawn as foreshortening
//! (`cos` of the angle) plus the original uniform `render_scale`. GPUI has no
//! 3D transform; scale and timing match `flux_tilt.c`.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, FocusHandle, FontWeight, Global, Hitbox,
    HitboxBehavior, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, RenderOnce,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
};

use crate::motion::{
    ANIM_FAST_SECS, ANIM_PRESS_SECS, Easing, FluentAnimator, anim_key, cubic_bezier,
};
use crate::theme::{ActiveFluentTheme, metrics};
use crate::typography::UI_FONT_FAMILY;

const HEADER_H: f32 = 40.0;
const SPLITTER_W: f32 = 12.0;
const CELL_OVERLAP: f32 = 4.0;
const PAD_LEFT: f32 = 12.0;
const PAD_TOP: f32 = 12.0;
const TEXT_SIZE: f32 = 12.0;
const SORT_SIZE: f32 = 8.0;
const SORT_SECONDS: f64 = 0.2;
const REORDER_SECS: f64 = 0.150;
const DRAG_MOUSE: f32 = 6.0;
const SCROLL_MARGIN: f32 = 32.0;
const SCROLL_STEP: f32 = 16.0;
const GHOST_OPACITY: f32 = 0.85;
const SPLIT_OPACITY: f32 = 0.8;
const ROW_H: f32 = 36.0;
const CELL_PAD: f32 = 8.0;
/// List-item and header-row padding from `list_item_apply_chrome` / the details page (`pl=16`, `pr=12`).
const INSET_L: f32 = 16.0;
const INSET_R: f32 = 12.0;
const WIDTH_FLOOR: f32 = SPLITTER_W * 2.0 + 1.0;
const TILT_MAX_DEPRESSION: f32 = 0.03;
const TILT_HOLD_SECS: f64 = 0.150;
const TILT_RETURN_SECS: f64 = 0.200;
const PART_NONE: u8 = 0;
const PART_BUTTON: u8 = 1;
const PART_SPLITTER: u8 = 2;

type IndexCb = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ResizeCb = Rc<dyn Fn(usize, f32, &mut Window, &mut App)>;
type ReorderCb = Rc<dyn Fn(usize, i32, &mut Window, &mut App)>;

/// Sort direction for one `DetailsHeader` column.
///
/// `None` draws no chevron. Ascending is `CaretSolidUp` at 0°. Descending
/// rotates that glyph to -180° over 200ms, matching `col_sort_angle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDir {
    #[default]
    Ascending,
    Descending,
    None,
}

/// Horizontal alignment of a column label (`XtkTextAlign`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailsAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// One column in a `DetailsHeader`.
///
/// `key` is the stable identity used by sort, resize, fit, and reorder.
/// When every column has a distinct key, callbacks receive that key and each
/// row is indexed by it (`row[key]`). When keys collide, identity falls back
/// to the visual index and rows line up with `columns` by position.
#[derive(Clone, Debug)]
pub struct DetailsColumn {
    pub label: SharedString,
    pub width: f32,
    pub min_width: f32,
    pub max_width: f32,
    pub align: DetailsAlign,
    pub sort: SortDir,
    pub sortable: bool,
    pub resizable: bool,
    pub key: usize,
}

impl DetailsColumn {
    pub fn new(label: impl Into<SharedString>, width: f32) -> Self {
        Self {
            label: label.into(),
            width,
            min_width: 50.0,
            max_width: 800.0,
            align: DetailsAlign::Left,
            sort: SortDir::None,
            sortable: true,
            resizable: true,
            key: 0,
        }
    }

    pub fn key(mut self, key: usize) -> Self {
        self.key = key;
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = width;
        self
    }

    pub fn align(mut self, align: DetailsAlign) -> Self {
        self.align = align;
        self
    }

    pub fn sort_dir(mut self, sort: SortDir) -> Self {
        self.sort = sort;
        self
    }

    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }
}

/// Move `key` to visual slot `to`, matching `msg_det_reorder`.
pub fn reorder_column_slots(order: &mut [usize], key: usize, to: i32) {
    if to < 0 {
        return;
    }
    let to = to as usize;
    let Some(from) = order.iter().position(|slot| *slot == key) else {
        return;
    };
    if to >= order.len() {
        return;
    }
    let step: isize = if to > from { 1 } else { -1 };
    let mut i = from as isize;
    let dest = to as isize;
    while i != dest {
        let next = (i + step) as usize;
        order[i as usize] = order[next];
        i += step;
    }
    order[to] = key;
}

/// Explorer column header (`flux_colheader` + `flux_colitem`) and the list
/// rows that sit under it.
///
/// The parent owns column order, widths, and which column is sorted. Dragging
/// a splitter reports `on_resize`, double-clicking it reports `on_fit`,
/// clicking the label reports `on_sort`, and dropping a dragged header reports
/// `on_reorder(key, slot)`.
#[derive(IntoElement)]
pub struct DetailsHeader {
    id: ElementId,
    columns: Vec<DetailsColumn>,
    rows: Vec<Vec<SharedString>>,
    sort_key: Option<usize>,
    sort_dir: SortDir,
    list_height: Option<f32>,
    on_sort: Option<IndexCb>,
    on_resize: Option<ResizeCb>,
    on_fit: Option<IndexCb>,
    on_reorder: Option<ReorderCb>,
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
            sort_key: None,
            sort_dir: SortDir::Ascending,
            list_height: None,
            on_sort: None,
            on_resize: None,
            on_fit: None,
            on_reorder: None,
        }
    }

    /// Mark the column with this key (or visual index, when keys collide) as sorted.
    pub fn sort(mut self, key: usize, dir: SortDir) -> Self {
        self.sort_key = Some(key);
        self.sort_dir = dir;
        self
    }

    /// Fix the list viewport height, including the 40px header. The gallery uses 420.
    pub fn height(mut self, height: f32) -> Self {
        self.list_height = Some(height.max(HEADER_H));
        self
    }

    pub fn on_sort(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_sort = Some(Rc::new(f));
        self
    }

    pub fn on_resize(mut self, f: impl Fn(usize, f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_resize = Some(Rc::new(f));
        self
    }

    pub fn on_fit(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_fit = Some(Rc::new(f));
        self
    }

    pub fn on_reorder(mut self, f: impl Fn(usize, i32, &mut Window, &mut App) + 'static) -> Self {
        self.on_reorder = Some(Rc::new(f));
        self
    }
}

pub fn details_header(
    id: impl Into<ElementId>,
    columns: Vec<DetailsColumn>,
    rows: Vec<Vec<SharedString>>,
) -> DetailsHeader {
    DetailsHeader::new(id, columns, rows)
}

#[derive(Clone, Copy, Default)]
struct ColOffset {
    current: f32,
    from: f32,
    to: f32,
    start: f64,
    anim: bool,
}

#[derive(Clone, Copy, Default)]
struct SortSpin {
    current: f32,
    from: f32,
    since: f64,
    sort: u8,
    init: bool,
}

struct TiltState {
    key: usize,
    scale: f32,
    rotate_x: f32,
    rotate_y: f32,
    released_at: Option<f64>,
    active: bool,
}

struct PressState {
    index: usize,
    id: usize,
    part: u8,
    header_x: f32,
    width: f32,
    sortable: bool,
}

struct DetailsRuntime {
    focus: FocusHandle,
    scroll: ScrollHandle,
    press: Option<PressState>,
    hover_index: Option<usize>,
    hover_part: u8,
    focus_index: Option<usize>,
    focus_part: u8,
    reordering: bool,
    drag_index: Option<usize>,
    ghost_left: f32,
    ghost_x: f32,
    ghost_w: f32,
    target: i32,
    offsets: Vec<ColOffset>,
    spins: HashMap<usize, SortSpin>,
    tilt: Option<TiltState>,
    last_resize: Option<f32>,
    selected_row: Option<usize>,
    hover_row: Option<usize>,
    press_row: Option<usize>,
}

struct DetailsStore {
    states: HashMap<u64, DetailsRuntime>,
}

impl Global for DetailsStore {}

impl DetailsStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                states: HashMap::new(),
            });
        }
    }

    fn runtime(key: u64, cx: &mut App) -> &mut DetailsRuntime {
        Self::ensure(cx);
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                DetailsRuntime {
                    focus,
                    scroll: ScrollHandle::new(),
                    press: None,
                    hover_index: None,
                    hover_part: PART_NONE,
                    focus_index: None,
                    focus_part: PART_NONE,
                    reordering: false,
                    drag_index: None,
                    ghost_left: 0.0,
                    ghost_x: 0.0,
                    ghost_w: 0.0,
                    target: -1,
                    offsets: Vec::new(),
                    spins: HashMap::new(),
                    tilt: None,
                    last_resize: None,
                    selected_row: None,
                    hover_row: None,
                    press_row: None,
                },
            );
        }
        cx.global_mut::<Self>().states.get_mut(&key).unwrap()
    }
}

#[derive(Clone)]
struct ColGeom {
    id: usize,
    label: SharedString,
    width: f32,
    min_width: f32,
    max_width: f32,
    align: DetailsAlign,
    sort: SortDir,
    sortable: bool,
    resizable: bool,
}

struct HeaderView {
    offsets: Vec<f32>,
    angles: Vec<f32>,
    hover_index: Option<usize>,
    hover_part: u8,
    press_index: Option<usize>,
    press_part: u8,
    reordering: bool,
    drag_index: Option<usize>,
    ghost_x: f32,
    ghost_w: f32,
    focus_index: Option<usize>,
    focus_part: u8,
    focused: bool,
    tilt_key: Option<usize>,
    tilt_k: f32,
    tilt_scale: f32,
    tilt_rx: f32,
    tilt_ry: f32,
    resize_cursor: bool,
    selected_row: Option<usize>,
    hover_row: Option<usize>,
    press_row: Option<usize>,
}

struct Chrome {
    text: Hsla,
    row_text: Hsla,
    hover: Hsla,
    pressed: Hsla,
    disabled: Hsla,
    stroke: Hsla,
    divider: Hsla,
    ghost_bg: Hsla,
    focus_outer: Hsla,
    focus_inner: Hsla,
    row_hover: Hsla,
    row_press: Hsla,
    accent: Hsla,
}

fn clamp_width(min_width: f32, max_width: f32, width: f32) -> f32 {
    let mut width = width;
    if width < min_width {
        width = min_width;
    }
    if width > max_width {
        width = max_width;
    }
    width.max(WIDTH_FLOOR)
}

fn column_ids(columns: &[DetailsColumn]) -> Vec<usize> {
    let unique = columns.iter().enumerate().all(|(i, col)| {
        columns
            .iter()
            .enumerate()
            .all(|(j, other)| i == j || other.key != col.key)
    });
    if unique {
        columns.iter().map(|col| col.key).collect()
    } else {
        (0..columns.len()).collect()
    }
}

fn layout_left(widths: &[f32], index: usize) -> f32 {
    widths.iter().take(index).sum()
}

fn hit_test(geom: &[ColGeom], x: f32) -> Option<(usize, u8, f32)> {
    let mut left = 0.0;
    for (index, col) in geom.iter().enumerate() {
        let right = left + col.width;
        if x >= left && x < right {
            let local = x - left;
            let split = if col.resizable {
                col.width - SPLITTER_W
            } else {
                col.width
            };
            let part = if local >= split {
                PART_SPLITTER
            } else {
                PART_BUTTON
            };
            return Some((index, part, local));
        }
        left = right;
    }
    None
}

fn reorder_offsets(widths: &[f32], dragged: usize, pointer_x: f32) -> (Vec<f32>, i32) {
    let Some(dw) = widths.get(dragged).copied() else {
        return (vec![0.0; widths.len()], -1);
    };
    let mut offsets = vec![0.0; widths.len()];
    let mut target = -1;
    let mut found = false;
    let mut left = 0.0;
    for (i, width) in widths.iter().copied().enumerate() {
        if i != dragged {
            let center = left + width * 0.5;
            if i > dragged && pointer_x > center {
                offsets[i] = -dw;
                target = i as i32;
            } else if i < dragged && pointer_x < center {
                offsets[i] = dw;
                if !found {
                    target = i as i32;
                }
                found = true;
            }
        }
        left += width;
    }
    (offsets, target)
}

fn ghost_x(ghost_left: f32, press_x: f32, pointer_x: f32, ghost_w: f32, last_right: f32) -> f32 {
    let max = (last_right - ghost_w).max(0.0);
    (ghost_left + pointer_x - press_x).clamp(0.0, max)
}

fn tilt_max_angle(size: f32) -> f32 {
    if size > 925.0 {
        return 0.0;
    }
    -0.00000007 * size * size * size + 0.00015904 * size * size - 0.12506463 * size + 35.27311191
}

fn step_sort_angle(spin: &mut SortSpin, sort: SortDir, now: f64, animate: bool) -> (f32, bool) {
    let sort_u = match sort {
        SortDir::None => 0,
        SortDir::Ascending => 1,
        SortDir::Descending => 2,
    };
    let target = if sort == SortDir::Descending {
        -180.0
    } else {
        0.0
    };
    if !spin.init {
        spin.init = true;
        spin.sort = sort_u;
        spin.current = if sort_u == 0 { 0.0 } else { target };
        spin.from = spin.current;
        spin.since = now;
        return (target, false);
    }
    if spin.sort != sort_u {
        spin.from = spin.current;
        spin.sort = sort_u;
        spin.since = now;
    }
    if !animate {
        if sort_u != 0 {
            spin.current = target;
        }
        return (target, false);
    }
    let p = (now - spin.since) / SORT_SECONDS;
    if p >= 1.0 || sort_u == 0 {
        if sort_u != 0 {
            spin.current = target;
        }
        return (target, false);
    }
    spin.current = spin.from + (target - spin.from) * p as f32;
    (spin.current, true)
}

fn set_col_offset(off: &mut ColOffset, offset: f32, animate: bool, now: f64) {
    if off.to == offset && (animate || !off.anim) {
        return;
    }
    off.from = off.current;
    off.to = offset;
    off.start = now;
    off.anim = animate;
    if !animate {
        off.current = offset;
    }
}

fn step_col_offset(off: &mut ColOffset, now: f64, animate: bool) -> bool {
    if !off.anim {
        return false;
    }
    let t = ((now - off.start) / REORDER_SECS) as f32;
    if !animate || t >= 1.0 {
        off.current = off.to;
        off.anim = false;
        return false;
    }
    let e = cubic_bezier(t, 0.8, 0.0, 0.2, 1.0);
    off.current = off.from + (off.to - off.from) * e;
    true
}

fn tilt_amount(tilt: &TiltState, now: f64, animate: bool) -> Option<(f32, bool)> {
    if !tilt.active {
        return None;
    }
    let Some(released) = tilt.released_at else {
        return Some((1.0, false));
    };
    if !animate {
        return None;
    }
    let elapsed = now - released - TILT_HOLD_SECS;
    if elapsed < 0.0 {
        return Some((1.0, true));
    }
    let p = (elapsed / TILT_RETURN_SECS) as f32;
    if p >= 1.0 {
        return None;
    }
    let k = 1.0 - cubic_bezier(p.clamp(0.0, 1.0), 0.1, 0.25, 0.75, 0.9);
    Some((k, true))
}

fn end_reorder(rt: &mut DetailsRuntime, committed: bool, now: f64) {
    if rt.drag_index.is_some() && rt.reordering {
        for off in &mut rt.offsets {
            set_col_offset(off, 0.0, !committed, now);
        }
    }
    rt.drag_index = None;
    rt.reordering = false;
    rt.target = -1;
}

fn apply_reflow(rt: &mut DetailsRuntime, widths: &[f32], dragged: usize, pointer_x: f32, now: f64) {
    let (offsets, target) = reorder_offsets(widths, dragged, pointer_x);
    rt.target = target;
    for (off, next) in rt.offsets.iter_mut().zip(offsets) {
        set_col_offset(off, next, true, now);
    }
}

fn autoscroll(scroll: &ScrollHandle, window_x: f32) {
    let bounds = scroll.bounds();
    let view_w = f32::from(bounds.size.width);
    if view_w < 1.0 {
        return;
    }
    let at = window_x - f32::from(bounds.origin.x);
    let dx = if at < SCROLL_MARGIN {
        -SCROLL_STEP
    } else if at > view_w - SCROLL_MARGIN {
        SCROLL_STEP
    } else {
        0.0
    };
    if dx == 0.0 {
        return;
    }
    let off = scroll.offset();
    let max = scroll.max_offset();
    let next = (f32::from(off.x) - dx).clamp(f32::from(max.x).min(0.0), 0.0);
    scroll.set_offset(point(px(next), off.y));
}

fn row_fill(selected: bool, hovered: bool, pressed: bool, chrome: &Chrome) -> Hsla {
    if pressed {
        return if selected {
            chrome.row_hover
        } else {
            chrome.row_press
        };
    }
    if selected && hovered {
        return chrome.row_press;
    }
    if hovered || selected {
        return chrome.row_hover;
    }
    gpui::transparent_black()
}

fn button_fill(sortable: bool, pressed: bool, hover: bool, chrome: &Chrome) -> Option<Hsla> {
    if !sortable {
        return Some(chrome.disabled);
    }
    if pressed {
        return Some(chrome.pressed);
    }
    if hover {
        return Some(chrome.hover);
    }
    None
}

fn button_box(
    cell_w: f32,
    tilt_k: f32,
    tilt_scale: f32,
    tilt_rx: f32,
    tilt_ry: f32,
) -> (f32, f32, f32, f32) {
    let button_w = (cell_w - SPLITTER_W + 2.0 * CELL_OVERLAP).max(1.0);
    if tilt_k <= 0.001 {
        return (-CELL_OVERLAP, 0.0, button_w, HEADER_H);
    }
    let uniform = 1.0 - (1.0 - tilt_scale) * tilt_k;
    let sx = uniform * (tilt_ry * tilt_k).to_radians().cos().abs();
    let sy = uniform * (tilt_rx * tilt_k).to_radians().cos().abs();
    let w = (button_w * sx).max(1.0);
    let h = (HEADER_H * sy).max(1.0);
    (
        -CELL_OVERLAP + (button_w - w) * 0.5,
        (HEADER_H - h) * 0.5,
        w,
        h,
    )
}

/// `ic_fluent_caret_up_20_regular` outline from the bundled Fluent System Icons font.
/// Coordinates are Y-up. At 8px the ink is `x=1.916 y=-5.200 w=4.168 h=2.768`.
const SORT_CARET_INK_L: f32 = 1.916;
const SORT_CARET_INK_T: f32 = -5.200;
const SORT_CARET_INK_W: f32 = 4.168;
const SORT_CARET_INK_H: f32 = 2.768;

fn emit_caret_cmd(
    cmd: u8,
    args: &[f32],
    path: &mut PathBuilder,
    map: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
) {
    match cmd {
        b'M' | b'L' if args.len() == 2 => {
            let p = map(args[0], args[1]);
            if cmd == b'M' {
                path.move_to(p);
            } else {
                path.line_to(p);
            }
        }
        b'C' if args.len() == 6 => path.cubic_bezier_to(
            map(args[4], args[5]),
            map(args[0], args[1]),
            map(args[2], args[3]),
        ),
        _ => {}
    }
}

fn paint_sort_caret(bounds: Bounds<Pixels>, angle_deg: f32, color: Hsla, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let rad = angle_deg * PI / 180.0;
    let (cs, sn) = (rad.cos(), rad.sin());
    let fit = 7.0 / SORT_CARET_INK_W.max(SORT_CARET_INK_H);
    let map = |x: f32, y: f32| {
        let sx = (SORT_SIZE - SORT_CARET_INK_W * fit) * 0.5 + (x - SORT_CARET_INK_L) * fit;
        let sy = (SORT_SIZE - SORT_CARET_INK_H * fit) * 0.5 + (y - SORT_CARET_INK_T) * fit;
        let dx = sx - SORT_SIZE * 0.5;
        let dy = sy - SORT_SIZE * 0.5;
        point(
            px(ox + SORT_SIZE * 0.5 + cs * dx - sn * dy),
            px(oy + SORT_SIZE * 0.5 + sn * dx + cs * dy),
        )
    };

    let data = include_str!("../fonts/caret_up_20_regular.path").trim_start_matches('\u{feff}');
    let bytes = data.as_bytes();
    let mut path = PathBuilder::fill();
    let mut i = 0;
    let mut cmd = b'M';
    let mut args = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() {
            if !args.is_empty() {
                emit_caret_cmd(cmd, &args, &mut path, &map);
                args.clear();
            }
            cmd = b.to_ascii_uppercase();
            i += 1;
            if cmd == b'Z' {
                path.close();
            }
            continue;
        }
        let start = i;
        if bytes[i] == b'+' || bytes[i] == b'-' {
            i += 1;
        }
        let mut saw = false;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            saw = true;
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            saw = true;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        if !saw {
            i = start + 1;
            continue;
        }
        if let Ok(n) = std::str::from_utf8(&bytes[start..i])
            .unwrap_or("")
            .parse::<f32>()
        {
            args.push(n);
            let need = if cmd == b'C' { 6 } else { 2 };
            if args.len() == need {
                emit_caret_cmd(cmd, &args, &mut path, &map);
                if cmd == b'M' {
                    cmd = b'L';
                }
                args.clear();
            }
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn focus_ring(x: f32, y: f32, w: f32, h: f32, chrome: &Chrome) -> AnyElement {
    div()
        .absolute()
        .left(px(x - 2.0))
        .top(px(y - 2.0))
        .w(px(w + 4.0))
        .h(px(h + 4.0))
        .rounded(px(1.0))
        .border_2()
        .border_color(chrome.focus_outer)
        .child(
            div()
                .absolute()
                .left(px(1.0))
                .top(px(1.0))
                .right(px(1.0))
                .bottom(px(1.0))
                .rounded(px(1.0))
                .border_1()
                .border_color(chrome.focus_inner),
        )
        .into_any_element()
}

fn column_face(
    col: &ColGeom,
    angle: f32,
    fill: Option<Hsla>,
    focus: u8,
    tilt_k: f32,
    tilt_scale: f32,
    tilt_rx: f32,
    tilt_ry: f32,
    chrome: &Chrome,
) -> AnyElement {
    let (bx, by, bw, bh) = button_box(col.width, tilt_k, tilt_scale, tilt_rx, tilt_ry);
    let mut button = div()
        .absolute()
        .left(px(bx))
        .top(px(by))
        .w(px(bw))
        .h(px(bh))
        .pt(px(PAD_TOP))
        .pl(px(PAD_LEFT))
        .pr(px(PAD_LEFT))
        .flex()
        .items_center()
        .overflow_hidden();
    if let Some(fill) = fill {
        button = button.bg(fill);
    }
    let mut label = div()
        .min_w(px(0.0))
        .flex_1()
        .font_family(UI_FONT_FAMILY)
        .text_size(px(TEXT_SIZE))
        .line_height(px(TEXT_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(chrome.text)
        .truncate()
        .child(col.label.clone());
    label = match col.align {
        DetailsAlign::Center => label.text_center(),
        DetailsAlign::Right => label.text_right(),
        DetailsAlign::Left => label.text_left(),
    };
    button = button.child(label);
    if col.sort != SortDir::None {
        let color = chrome.text;
        button = button.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| paint_sort_caret(bounds, angle, color, window),
            )
            .w(px(SORT_SIZE))
            .h(px(SORT_SIZE))
            .flex_shrink_0(),
        );
    }

    let mut face = div()
        .relative()
        .w(px(col.width))
        .h(px(HEADER_H))
        .child(button);
    if col.resizable {
        face = face.child(
            div()
                .absolute()
                .left(px(col.width - SPLITTER_W * 0.5 - 0.5))
                .top(px(0.0))
                .w(px(1.0))
                .h(px(HEADER_H))
                .bg(chrome.stroke.opacity(SPLIT_OPACITY)),
        );
    }
    if focus == PART_BUTTON {
        let button_w = (col.width - SPLITTER_W + 2.0 * CELL_OVERLAP).max(1.0);
        face = face.child(focus_ring(-CELL_OVERLAP, 0.0, button_w, HEADER_H, chrome));
    } else if focus == PART_SPLITTER && col.resizable {
        face = face.child(focus_ring(
            col.width - SPLITTER_W,
            0.0,
            SPLITTER_W,
            HEADER_H,
            chrome,
        ));
    }
    face.into_any_element()
}

enum Gesture {
    None,
    Sort(usize),
    Resize(usize, f32),
    Fit(usize),
    Reorder(usize, i32),
}

fn finish_press(key: u64, window: &mut Window, cx: &mut App) -> Gesture {
    let now = FluentAnimator::global(cx).now();
    let gesture = {
        let rt = DetailsStore::runtime(key, cx);
        let Some(press) = rt.press.take() else {
            return Gesture::None;
        };
        if let Some(tilt) = rt.tilt.as_mut()
            && tilt.active
        {
            tilt.released_at = Some(now);
        }
        if press.part == PART_SPLITTER {
            Gesture::None
        } else if !(rt.reordering && rt.drag_index == Some(press.index)) {
            rt.drag_index = None;
            if press.part == PART_BUTTON && press.sortable {
                Gesture::Sort(press.id)
            } else {
                Gesture::None
            }
        } else {
            let target = rt.target;
            end_reorder(rt, target >= 0, now);
            if target >= 0 {
                Gesture::Reorder(press.id, target)
            } else {
                Gesture::None
            }
        }
    };
    window.refresh();
    gesture
}

fn dispatch_gesture(
    gesture: Gesture,
    on_sort: &Option<IndexCb>,
    on_resize: &Option<ResizeCb>,
    on_fit: &Option<IndexCb>,
    on_reorder: &Option<ReorderCb>,
    window: &mut Window,
    cx: &mut App,
) {
    match gesture {
        Gesture::None => {}
        Gesture::Sort(id) => {
            if let Some(cb) = on_sort {
                cb(id, window, cx);
            }
        }
        Gesture::Resize(id, width) => {
            if let Some(cb) = on_resize {
                cb(id, width, window, cx);
            }
        }
        Gesture::Fit(id) => {
            if let Some(cb) = on_fit {
                cb(id, window, cx);
            }
        }
        Gesture::Reorder(id, slot) => {
            if let Some(cb) = on_reorder {
                cb(id, slot, window, cx);
            }
        }
    }
}

fn bind_pointer(
    window: &mut Window,
    hitbox: Hitbox,
    key: u64,
    origin_x: f32,
    origin_y: f32,
    geom: Vec<ColGeom>,
    focus: FocusHandle,
    on_sort: Option<IndexCb>,
    on_resize: Option<ResizeCb>,
    on_fit: Option<IndexCb>,
    on_reorder: Option<ReorderCb>,
) {
    window.on_mouse_event({
        let geom = geom.clone();
        let focus = focus.clone();
        let on_fit = on_fit.clone();
        let hitbox = hitbox.clone();
        move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !hitbox.is_hovered(window)
            {
                return;
            }
            cx.stop_propagation();
            let x = f32::from(event.position.x) - origin_x - INSET_L;
            let y = (f32::from(event.position.y) - origin_y).clamp(0.0, HEADER_H);
            let Some((index, part, local_x)) = hit_test(&geom, x) else {
                return;
            };
            let col = &geom[index];
            window.focus(&focus, cx);
            let now = FluentAnimator::global(cx).now();
            let fit = part == PART_SPLITTER && event.click_count >= 2;
            {
                let rt = DetailsStore::runtime(key, cx);
                if rt.offsets.len() != geom.len() {
                    rt.offsets.resize(geom.len(), ColOffset::default());
                }
                end_reorder(rt, false, now);
                rt.focus_index = Some(index);
                rt.focus_part = part;
                rt.last_resize = None;
                rt.press = Some(PressState {
                    index,
                    id: col.id,
                    part,
                    header_x: x,
                    width: col.width,
                    sortable: col.sortable,
                });
                rt.drag_index = if part == PART_BUTTON {
                    Some(index)
                } else {
                    None
                };
                if part == PART_BUTTON {
                    let button_w = (col.width - SPLITTER_W + 2.0 * CELL_OVERLAP).max(1.0);
                    let nx = ((local_x + CELL_OVERLAP) / button_w).clamp(0.0, 1.0);
                    let ny = (y / HEADER_H).clamp(0.0, 1.0);
                    let scale =
                        1.0 - TILT_MAX_DEPRESSION * (1.0 - (nx - 0.5).abs() - (ny - 0.5).abs());
                    rt.tilt = Some(TiltState {
                        key: col.id,
                        scale,
                        rotate_x: tilt_max_angle(HEADER_H) * (ny - 0.5),
                        rotate_y: -tilt_max_angle(button_w) * (nx - 0.5),
                        released_at: None,
                        active: true,
                    });
                }
            }
            if fit {
                dispatch_gesture(
                    Gesture::Fit(col.id),
                    &None,
                    &None,
                    &on_fit,
                    &None,
                    window,
                    cx,
                );
            }
            window.refresh();
        }
    });

    window.on_mouse_event({
        let geom = geom.clone();
        let on_resize = on_resize.clone();
        let hitbox = hitbox.clone();
        move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let x = f32::from(event.position.x) - origin_x - INSET_L;
            let window_x = f32::from(event.position.x);
            if !event.dragging() {
                let hover = if hitbox.is_hovered(window) {
                    hit_test(&geom, x).map(|(index, part, _)| (index, part))
                } else {
                    None
                };
                let changed = {
                    let rt = DetailsStore::runtime(key, cx);
                    let next_index = hover.map(|(index, _)| index);
                    let next_part = hover.map(|(_, part)| part).unwrap_or(PART_NONE);
                    let changed = rt.hover_index != next_index || rt.hover_part != next_part;
                    rt.hover_index = next_index;
                    rt.hover_part = next_part;
                    changed
                };
                if changed {
                    window.refresh();
                }
                return;
            }

            let press = {
                let rt = DetailsStore::runtime(key, cx);
                rt.press.as_ref().map(|press| {
                    (
                        press.part,
                        press.index,
                        press.header_x,
                        press.width,
                        press.id,
                    )
                })
            };
            let Some((part, index, header_x, press_width, press_id)) = press else {
                return;
            };
            let now = FluentAnimator::global(cx).now();
            let resize = if part == PART_SPLITTER {
                let Some(col) = geom.get(index) else {
                    return;
                };
                let next = clamp_width(col.min_width, col.max_width, press_width + x - header_x);
                let send = {
                    let rt = DetailsStore::runtime(key, cx);
                    if rt.last_resize == Some(next) {
                        false
                    } else {
                        rt.last_resize = Some(next);
                        true
                    }
                };
                if send { Some((press_id, next)) } else { None }
            } else if part == PART_BUTTON {
                let widths: Vec<f32> = geom.iter().map(|col| col.width).collect();
                let rt = DetailsStore::runtime(key, cx);
                if rt.offsets.len() != geom.len() {
                    rt.offsets.resize(geom.len(), ColOffset::default());
                }
                if !rt.reordering && (x - header_x).abs() >= DRAG_MOUSE {
                    rt.reordering = true;
                    rt.ghost_left = layout_left(&widths, index);
                    rt.ghost_w = widths.get(index).copied().unwrap_or(0.0);
                    rt.drag_index = Some(index);
                }
                if rt.reordering {
                    let last = layout_left(&widths, widths.len());
                    rt.ghost_x = ghost_x(rt.ghost_left, header_x, x, rt.ghost_w, last);
                    let scroll = rt.scroll.clone();
                    autoscroll(&scroll, window_x);
                    apply_reflow(rt, &widths, index, x, now);
                }
                None
            } else {
                None
            };
            cx.stop_propagation();
            if let Some((id, width)) = resize {
                dispatch_gesture(
                    Gesture::Resize(id, width),
                    &None,
                    &on_resize,
                    &None,
                    &None,
                    window,
                    cx,
                );
            }
            window.refresh();
        }
    });

    window.on_mouse_event({
        let on_sort = on_sort.clone();
        let on_reorder = on_reorder.clone();
        move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            let gesture = finish_press(key, window, cx);
            dispatch_gesture(gesture, &on_sort, &None, &None, &on_reorder, window, cx);
        }
    });
}

fn prepare_view(
    rt: &mut DetailsRuntime,
    geom: &[ColGeom],
    now: f64,
    animate: bool,
    focused: bool,
) -> (HeaderView, bool) {
    if rt.offsets.len() != geom.len() {
        rt.offsets.resize(geom.len(), ColOffset::default());
        rt.reordering = false;
        rt.drag_index = None;
    }
    let mut needs_frame = false;
    for off in &mut rt.offsets {
        needs_frame |= step_col_offset(off, now, animate);
    }
    if focused && rt.focus_part == PART_NONE && !geom.is_empty() {
        rt.focus_index = Some(0);
        rt.focus_part = PART_BUTTON;
    }
    if !focused {
        rt.focus_index = None;
        rt.focus_part = PART_NONE;
    }
    let mut angles = Vec::with_capacity(geom.len());
    for col in geom {
        let spin = rt.spins.entry(col.id).or_default();
        let (angle, active) = step_sort_angle(spin, col.sort, now, animate);
        needs_frame |= active;
        angles.push(angle);
    }
    let tilt = if let Some(tilt) = rt.tilt.as_mut() {
        match tilt_amount(tilt, now, animate) {
            Some((k, framing)) => {
                needs_frame |= framing;
                Some((tilt.key, k, tilt.scale, tilt.rotate_x, tilt.rotate_y))
            }
            None => {
                tilt.active = false;
                None
            }
        }
    } else {
        None
    };
    let press_index = rt.press.as_ref().map(|press| press.index);
    let press_part = rt
        .press
        .as_ref()
        .map(|press| press.part)
        .unwrap_or(PART_NONE);
    let resize_cursor =
        press_part == PART_SPLITTER || (rt.hover_part == PART_SPLITTER && rt.hover_index.is_some());
    let view = HeaderView {
        offsets: rt.offsets.iter().map(|off| off.current).collect(),
        angles,
        hover_index: rt.hover_index,
        hover_part: rt.hover_part,
        press_index,
        press_part,
        reordering: rt.reordering,
        drag_index: rt.drag_index,
        ghost_x: rt.ghost_x,
        ghost_w: rt.ghost_w,
        focus_index: rt.focus_index,
        focus_part: rt.focus_part,
        focused,
        tilt_key: tilt.map(|t| t.0),
        tilt_k: tilt.map(|t| t.1).unwrap_or(0.0),
        tilt_scale: tilt.map(|t| t.2).unwrap_or(1.0),
        tilt_rx: tilt.map(|t| t.3).unwrap_or(0.0),
        tilt_ry: tilt.map(|t| t.4).unwrap_or(0.0),
        resize_cursor,
        selected_row: rt.selected_row,
        hover_row: rt.hover_row,
        press_row: rt.press_row,
    };
    (view, needs_frame)
}

impl RenderOnce for DetailsHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let _ = DetailsStore::runtime(key, cx);
        let ids = column_ids(&self.columns);
        let geom: Vec<ColGeom> = self
            .columns
            .iter()
            .zip(ids.iter().copied())
            .map(|(col, id)| {
                let sort = if let Some(sort_key) = self.sort_key {
                    if id == sort_key {
                        self.sort_dir
                    } else {
                        SortDir::None
                    }
                } else {
                    col.sort
                };
                ColGeom {
                    id,
                    label: col.label.clone(),
                    width: clamp_width(col.min_width, col.max_width, col.width),
                    min_width: col.min_width,
                    max_width: col.max_width,
                    align: col.align,
                    sort,
                    sortable: col.sortable,
                    resizable: col.resizable,
                }
            })
            .collect();
        let columns_w = geom.iter().map(|col| col.width).sum::<f32>();
        let content_w = (INSET_L + columns_w + INSET_R).max(1.0);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let focused = DetailsStore::runtime(key, cx).focus.is_focused(window);
        let (view, needs_frame) = {
            let rt = DetailsStore::runtime(key, cx);
            prepare_view(rt, &geom, now, animate, focused)
        };
        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }
        let focus = DetailsStore::runtime(key, cx).focus.clone();
        let scroll = DetailsStore::runtime(key, cx).scroll.clone();

        let colors = &cx.fluent_theme().colors;
        let chrome = Chrome {
            text: colors.text_tertiary,
            row_text: colors.text_primary,
            hover: colors.ctrl_alt_fill_tertiary,
            pressed: colors.ctrl_fill_tertiary,
            disabled: colors.ctrl_fill_disabled,
            stroke: colors.ctrl_stroke_default,
            divider: colors.divider_stroke_default,
            ghost_bg: colors.solid_background_secondary,
            focus_outer: colors.focus_stroke_outer,
            focus_inner: colors.focus_stroke_inner,
            row_hover: colors.subtle_fill_secondary,
            row_press: colors.subtle_fill_tertiary,
            accent: colors.accent_default,
        };
        let keyboard_focus = view.focused && window.last_input_was_keyboard();

        let mut columns = div().relative().w_full().h(px(HEADER_H));
        for (index, col) in geom.iter().enumerate() {
            let left = INSET_L
                + layout_left(&geom.iter().map(|c| c.width).collect::<Vec<_>>(), index)
                + view.offsets.get(index).copied().unwrap_or(0.0);
            let hidden = view.reordering && view.drag_index == Some(index);
            let hover = view.hover_index == Some(index) && view.hover_part == PART_BUTTON;
            let pressed = view.press_index == Some(index) && view.press_part == PART_BUTTON;
            let focus = if keyboard_focus && view.focus_index == Some(index) {
                view.focus_part
            } else {
                PART_NONE
            };
            let (tilt_k, tilt_scale, tilt_rx, tilt_ry) = if view.tilt_key == Some(col.id) {
                (view.tilt_k, view.tilt_scale, view.tilt_rx, view.tilt_ry)
            } else {
                (0.0, 1.0, 0.0, 0.0)
            };
            let mut cell = div()
                .absolute()
                .left(px(left))
                .top(px(0.0))
                .child(column_face(
                    col,
                    view.angles.get(index).copied().unwrap_or(0.0),
                    button_fill(col.sortable, pressed, hover, &chrome),
                    focus,
                    tilt_k,
                    tilt_scale,
                    tilt_rx,
                    tilt_ry,
                    &chrome,
                ));
            if hidden {
                cell = cell.opacity(0.0);
            }
            columns = columns.child(cell);
        }
        columns = columns.child(
            div()
                .absolute()
                .left(px(INSET_L))
                .bottom(px(0.0))
                .w(px(columns_w))
                .h(px(1.0))
                .bg(chrome.divider),
        );
        if view.reordering {
            if let Some(index) = view.drag_index {
                if let Some(col) = geom.get(index) {
                    let angle = if col.sort == SortDir::Descending {
                        -180.0
                    } else {
                        0.0
                    };
                    let (tilt_k, tilt_scale, tilt_rx, tilt_ry) = if view.tilt_key == Some(col.id) {
                        (view.tilt_k, view.tilt_scale, view.tilt_rx, view.tilt_ry)
                    } else {
                        (0.0, 1.0, 0.0, 0.0)
                    };
                    columns = columns.child(
                        div()
                            .absolute()
                            .left(px(INSET_L + view.ghost_x))
                            .top(px(0.0))
                            .w(px(view.ghost_w))
                            .h(px(HEADER_H))
                            .opacity(GHOST_OPACITY)
                            .bg(chrome.ghost_bg)
                            .child(column_face(
                                col,
                                angle,
                                button_fill(col.sortable, true, false, &chrome),
                                PART_NONE,
                                tilt_k,
                                tilt_scale,
                                tilt_rx,
                                tilt_ry,
                                &chrome,
                            )),
                    );
                }
            }
        }

        let pointer = {
            let geom_for_pointer = geom.clone();
            let on_sort = self.on_sort.clone();
            let on_resize = self.on_resize.clone();
            let on_fit = self.on_fit.clone();
            let on_reorder = self.on_reorder.clone();
            let focus_for_pointer = focus.clone();
            let mut layer = canvas(
                |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _cx| {
                    bind_pointer(
                        window,
                        hitbox,
                        key,
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y),
                        geom_for_pointer,
                        focus_for_pointer,
                        on_sort,
                        on_resize,
                        on_fit,
                        on_reorder,
                    );
                },
            )
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w(px(content_w))
            .h(px(HEADER_H));
            if view.resize_cursor {
                layer = layer.cursor_ew_resize();
            }
            layer
        };
        columns = columns.child(pointer);

        let mut rows = div().w_full().flex().flex_col();
        for (ri, row) in self.rows.iter().enumerate() {
            let selected = view.selected_row == Some(ri);
            let hovered = view.hover_row == Some(ri);
            let pressed = view.press_row == Some(ri);
            let bg_dur = if pressed {
                ANIM_PRESS_SECS
            } else {
                ANIM_FAST_SECS
            };
            let anim_bg = FluentAnimator::step_color(
                anim_key(&ElementId::Name(format!("{id_str}-rbg-{ri}").into())),
                row_fill(selected, hovered, pressed, &chrome),
                bg_dur,
                Easing::Linear,
                window,
                cx,
            );
            let base_pill = if ROW_H <= 16.0 {
                ROW_H
            } else {
                (ROW_H - 40.0).max(16.0)
            };
            let target_pill = if selected {
                (if pressed { base_pill - 6.0 } else { base_pill }).max(3.0)
            } else {
                0.0
            };
            let pill_h = FluentAnimator::step_scalar(
                anim_key(&ElementId::Name(format!("{id_str}-rpill-{ri}").into())),
                target_pill,
                bg_dur,
                Easing::OutCubic,
                window,
                cx,
            );
            let mut line = div()
                .id(ElementId::Name(format!("{id_str}-row-{ri}").into()))
                .relative()
                .w_full()
                .h(px(ROW_H))
                .on_hover(move |over, w, cx| {
                    let rt = DetailsStore::runtime(key, cx);
                    let next = if *over {
                        Some(ri)
                    } else if rt.hover_row == Some(ri) {
                        None
                    } else {
                        rt.hover_row
                    };
                    if rt.hover_row != next {
                        rt.hover_row = next;
                        w.refresh();
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    DetailsStore::runtime(key, cx).press_row = Some(ri);
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    let rt = DetailsStore::runtime(key, cx);
                    if rt.press_row == Some(ri) {
                        rt.selected_row = Some(ri);
                        rt.press_row = None;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    let rt = DetailsStore::runtime(key, cx);
                    if rt.press_row == Some(ri) {
                        rt.press_row = None;
                        w.refresh();
                    }
                });
            if anim_bg.a > 0.002 {
                line = line.child(
                    div()
                        .absolute()
                        .left(px(4.0))
                        .top(px(2.0))
                        .right(px(4.0))
                        .bottom(px(2.0))
                        .rounded(px(metrics::CORNER_RADIUS))
                        .bg(anim_bg),
                );
            }
            if pill_h > 0.5 {
                let accent = chrome.accent;
                line = line.child(
                    div()
                        .absolute()
                        .left(px(4.0))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .w(px(3.0))
                        .flex()
                        .items_center()
                        .child(div().w(px(3.0)).h(px(pill_h)).rounded(px(1.5)).bg(accent)),
                );
            }
            let mut cells = div()
                .flex()
                .items_center()
                .h(px(ROW_H))
                .w_full()
                .pl(px(INSET_L))
                .pr(px(INSET_R));
            for col in &geom {
                let text = row.get(col.id).cloned().unwrap_or_default();
                let size = if col.id == 0 { 14.0 } else { 12.0 };
                cells = cells.child(
                    div()
                        .w(px(col.width))
                        .h(px(ROW_H))
                        .pl(px(CELL_PAD))
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .child(
                            div()
                                .w(px((col.width - CELL_PAD).max(0.0)))
                                .font_family(UI_FONT_FAMILY)
                                .text_size(px(size))
                                .line_height(px(size))
                                .text_color(chrome.row_text)
                                .truncate()
                                .child(text),
                        ),
                );
            }
            line = line.child(cells);
            rows = rows.child(line);
        }

        let mut body = div()
            .w_full()
            .min_w(px(content_w))
            .flex()
            .flex_col()
            .child(columns);
        if self.list_height.is_some() {
            body = body.h_full().child(
                div()
                    .id(ElementId::Name(format!("{id_str}-y").into()))
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .child(rows),
            );
        } else {
            body = body.child(rows);
        }

        let mut shell = div()
            .id(self.id)
            .w_full()
            .min_w(px(0.0))
            .track_focus(&focus)
            .tab_index(0)
            .on_key_down({
                let geom = geom.clone();
                let on_sort = self.on_sort.clone();
                let on_resize = self.on_resize.clone();
                move |event: &KeyDownEvent, window, cx| {
                    let name = event.keystroke.key.as_str();
                    let now = FluentAnimator::global(cx).now();
                    let gesture = {
                        let rt = DetailsStore::runtime(key, cx);
                        if name == "escape" && rt.reordering {
                            end_reorder(rt, false, now);
                            rt.press = None;
                            if let Some(tilt) = rt.tilt.as_mut()
                                && tilt.active
                                && tilt.released_at.is_none()
                            {
                                tilt.released_at = Some(now);
                            }
                            Gesture::None
                        } else if rt.focus_part == PART_SPLITTER
                            && (name == "left" || name == "right")
                        {
                            let Some(index) = rt.focus_index else {
                                return;
                            };
                            let Some(col) = geom.get(index) else {
                                return;
                            };
                            if !col.resizable {
                                return;
                            }
                            let step = if event.keystroke.modifiers.control {
                                5.0
                            } else {
                                1.0
                            };
                            let sign = if name == "left" { -1.0 } else { 1.0 };
                            let next =
                                clamp_width(col.min_width, col.max_width, col.width + sign * step);
                            Gesture::Resize(col.id, next)
                        } else if rt.focus_part == PART_BUTTON
                            && (name == "enter" || name == "space")
                        {
                            let Some(index) = rt.focus_index else {
                                return;
                            };
                            let Some(col) = geom.get(index) else {
                                return;
                            };
                            if col.sortable {
                                Gesture::Sort(col.id)
                            } else {
                                Gesture::None
                            }
                        } else {
                            return;
                        }
                    };
                    cx.stop_propagation();
                    if matches!(name, "escape") {
                        window.refresh();
                    }
                    dispatch_gesture(gesture, &on_sort, &on_resize, &None, &None, window, cx);
                    window.refresh();
                }
            });
        if let Some(height) = self.list_height {
            shell = shell.h(px(height)).child(
                div()
                    .id(ElementId::Name(format!("{id_str}-x").into()))
                    .w_full()
                    .h_full()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .child(body),
            );
        } else {
            shell = shell.child(
                div()
                    .id(ElementId::Name(format!("{id_str}-x").into()))
                    .w_full()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .child(body),
            );
        }
        shell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_honors_min_then_max_then_splitter_floor() {
        assert_eq!(clamp_width(50.0, 800.0, 10.0), 50.0);
        assert_eq!(clamp_width(50.0, 800.0, 900.0), 800.0);
        assert_eq!(clamp_width(10.0, 800.0, 12.0), WIDTH_FLOOR);
        assert_eq!(clamp_width(50.0, 800.0, 180.0), 180.0);
    }

    #[test]
    fn reorder_offsets_match_center_crossings() {
        let widths = [100.0, 100.0, 100.0];
        let (offsets, target) = reorder_offsets(&widths, 0, 160.0);
        assert_eq!(target, 1);
        assert_eq!(offsets, vec![0.0, -100.0, 0.0]);

        let (offsets, target) = reorder_offsets(&widths, 2, 40.0);
        assert_eq!(target, 0);
        assert_eq!(offsets, vec![100.0, 100.0, 0.0]);

        let (offsets, target) = reorder_offsets(&widths, 1, 150.0);
        assert_eq!(target, -1);
        assert_eq!(offsets, vec![0.0, 0.0, 0.0]);
    }

    #[test]
    fn reorder_slots_follow_the_c_rotation() {
        let mut order = [0, 1, 2, 3];
        reorder_column_slots(&mut order, 0, 2);
        assert_eq!(order, [1, 2, 0, 3]);
        reorder_column_slots(&mut order, 0, 0);
        assert_eq!(order, [0, 1, 2, 3]);
        reorder_column_slots(&mut order, 3, 0);
        assert_eq!(order, [3, 0, 1, 2]);
        reorder_column_slots(&mut order, 9, 1);
        assert_eq!(order, [3, 0, 1, 2]);
    }

    #[test]
    fn ghost_stays_inside_the_header() {
        assert_eq!(ghost_x(0.0, 20.0, 400.0, 100.0, 300.0), 200.0);
        assert_eq!(ghost_x(40.0, 50.0, 0.0, 80.0, 300.0), 0.0);
    }

    #[test]
    fn sort_chevron_turns_linearly_over_200ms() {
        let mut spin = SortSpin::default();
        let (angle, live) = step_sort_angle(&mut spin, SortDir::Ascending, 0.0, true);
        assert_eq!(angle, 0.0);
        assert!(!live);
        let (angle, live) = step_sort_angle(&mut spin, SortDir::Descending, 1.0, true);
        assert!(live);
        assert!(angle.abs() < 0.01);
        let (angle, live) = step_sort_angle(&mut spin, SortDir::Descending, 1.1, true);
        assert!(live);
        assert!((angle + 90.0).abs() < 0.01);
        let (angle, live) = step_sort_angle(&mut spin, SortDir::Descending, 1.25, true);
        assert!(!live);
        assert!((angle + 180.0).abs() < 0.01);
    }

    #[test]
    fn tilt_angle_matches_the_cubic_fit() {
        let angle = tilt_max_angle(40.0);
        assert!((angle - 30.52).abs() < 0.05);
        assert_eq!(tilt_max_angle(1000.0), 0.0);
    }
}
