//! WinUI 3 `TreeView`: flattened virtualized hierarchical list, exact WinUI 3 row
//! geometry (fixed-left selection pill, 16px depth indent, 40px chevron zone),
//! 300ms decelerate entrance animation on expand, multi-select tri-state cascade,
//! and full keyboard navigation.
//!
//! Ported 1:1 from `vendor/fluxent`:
//! - `src/controls/behavior/flux_tree_internal.h`
//! - `src/controls/behavior/flux_tree_view.c`
//! - `src/controls/draw/flux_adv_record.c` (`flux_rec_treeitem`, `tree_rec_background`,
//!   `tree_rec_row_content`, `tree_rec_content`, `tree_rec_checkbox`, `list_item_fill`)

mod selection;
use crate::{
    SelectionChanged,
    controls::selection::{SelectionHandler, announce},
};
pub use selection::TreeSelection;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, RenderOnce, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, px,
};

use crate::controls::scroll_bar::scroll_bar;
use crate::controls::scroll_viewer::scroll_event_delta;
use crate::icon::{FLUENT_ICONS, ICON_FONT_FAMILY, icon_optical_size};
use crate::motion::{
    ANIM_FAST_SECS, ANIM_PRESS_SECS, Easing, FluentAnimator, SCROLL_EDGE_HOVER_PX, anim_key,
    cubic_bezier, lerp_color, lerpf,
};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

// Exact constants from `vendor/fluxent/src/controls/behavior/flux_tree_internal.h`
const TREE_ROW_H: f32 = 32.0;
const TREE_ROW_MARGIN_H: f32 = 4.0;
const TREE_ROW_MARGIN_V: f32 = 2.0;
const TREE_CONTENT_PAD_T: f32 = 3.0;
const TREE_CONTENT_PAD_B: f32 = 5.0;
const TREE_INDENT: f32 = 16.0;
const TREE_CHEVRON_PAD: f32 = 14.0;
const TREE_CHEVRON_BOX: f32 = 12.0;
const TREE_CHEVRON_ZONE: f32 = TREE_CHEVRON_PAD + TREE_CHEVRON_BOX + TREE_CHEVRON_PAD; // 40.0
// FluentSystemIcons-Regular (20px grid) at 10px matches Segoe Fluent Icons at 8px visually.

const TREE_CHECK_MARGIN_L: f32 = 10.0;
const TREE_CHECK_W: f32 = 32.0;
const TREE_CHECKBOX_SIZE: f32 = 20.0;
const TREE_MULTI_CHEVRON_X: f32 = TREE_CHECK_MARGIN_L + TREE_CHECK_W; // 42.0
const TREE_CHEVRON_ZONE_MULTI: f32 = TREE_CHEVRON_BOX + TREE_CHEVRON_PAD; // 26.0
const TREE_PILL_W: f32 = 3.0;
const TREE_PILL_H: f32 = 16.0;
const TREE_PILL_R: f32 = 1.5;
const TREE_FONT: f32 = 14.0;
const TREE_ICON_GLYPH: f32 = 16.0;
const TREE_ICON_ADVANCE: f32 = 24.0;
const TREE_ENTRANCE_SECS: f64 = 0.300;
const TREE_ENTRANCE_DY: f32 = 40.0;
const TREE_OVERSCAN: usize = 4;

type PathCallback = Rc<dyn Fn(Vec<usize>, &mut Window, &mut App)>;
type ExpandCallback = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
type SelectFlatCallback = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
type InvokeCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Selection mode matching `XtkTreeSelMode` (`flux_tree_view.c`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeSelectionMode {
    None,
    #[default]
    Single,
    Multiple,
}

/// Tri-state selection value for multi-select rows (`FLUX_TREE_SEL_*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TreeSelState {
    #[default]
    None,
    Selected,
    Partial,
}

/// Recursive `TreeNode` model matching `oxent::TreeNode` / `XtkTreeNodeDesc`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeNode {
    pub text: String,
    pub key: Option<String>,
    pub has_unrealized_children: bool,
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

    /// Unique across the entire tree, including collapsed branches.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn has_unrealized_children(mut self, value: bool) -> Self {
        self.has_unrealized_children = value;
        self
    }
    pub fn has_children(&self) -> bool {
        self.has_unrealized_children || !self.children.is_empty()
    }
    pub fn at_path<'a>(nodes: &'a [Self], path: &[usize]) -> Option<&'a Self> {
        let (&i, rest) = path.split_first()?;
        let node = nodes.get(i)?;
        if rest.is_empty() {
            Some(node)
        } else {
            Self::at_path(&node.children, rest)
        }
    }
    pub fn path_for_key(nodes: &[Self], key: &str) -> Option<Vec<usize>> {
        for (i, node) in nodes.iter().enumerate() {
            if node.key.as_deref() == Some(key) {
                return Some(vec![i]);
            }
            if let Some(mut path) = Self::path_for_key(&node.children, key) {
                path.insert(0, i);
                return Some(path);
            }
        }
        None
    }
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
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

    pub fn set_expanded_at_path(roots: &mut [TreeNode], path: &[usize], expanded: bool) {
        if let Some((&first, rest)) = path.split_first() {
            if let Some(node) = roots.get_mut(first) {
                if rest.is_empty() {
                    node.expanded = expanded;
                } else {
                    Self::set_expanded_at_path(&mut node.children, rest, expanded);
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct FlatTreeRow {
    path: Vec<usize>,
    parent_flat: Option<usize>,
    depth: usize,
    text: String,
    icon: Option<String>,
    has_children: bool,
    expanded: bool,
    disabled: bool,
    sel_state: TreeSelState,
}

#[cfg(test)]
fn derive_multi_states(
    nodes: &[TreeNode],
    prefix: &mut Vec<usize>,
    out: &mut HashMap<Vec<usize>, TreeSelState>,
) -> TreeSelState {
    let mut any_sel = false;
    let mut any_unsel = false;
    for (i, node) in nodes.iter().enumerate() {
        prefix.push(i);
        let state = if node.children.is_empty() {
            if node.checked {
                TreeSelState::Selected
            } else {
                TreeSelState::None
            }
        } else {
            derive_multi_states(&node.children, prefix, out)
        };
        out.insert(prefix.clone(), state);
        match state {
            TreeSelState::Partial => {
                any_sel = true;
                any_unsel = true;
            }
            TreeSelState::Selected => any_sel = true,
            TreeSelState::None => any_unsel = true,
        }
        prefix.pop();
    }
    if any_sel && any_unsel {
        TreeSelState::Partial
    } else if any_sel {
        TreeSelState::Selected
    } else {
        TreeSelState::None
    }
}

fn cascade_multi_state(
    nodes: &[TreeNode],
    target_path: &[usize],
    selected: bool,
    states: &mut HashMap<Vec<usize>, TreeSelState>,
) {
    fn set_subtree(
        node: &TreeNode,
        prefix: &mut Vec<usize>,
        val: TreeSelState,
        states: &mut HashMap<Vec<usize>, TreeSelState>,
    ) {
        if node.disabled {
            return;
        }
        states.insert(prefix.clone(), val);
        for (i, child) in node.children.iter().enumerate() {
            prefix.push(i);
            set_subtree(child, prefix, val, states);
            prefix.pop();
        }
    }

    fn find_and_set(
        nodes: &[TreeNode],
        rem: &[usize],
        prefix: &mut Vec<usize>,
        val: TreeSelState,
        states: &mut HashMap<Vec<usize>, TreeSelState>,
    ) -> bool {
        let Some((&idx, rest)) = rem.split_first() else {
            return false;
        };
        let Some(node) = nodes.get(idx) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        prefix.push(idx);
        let found = if rest.is_empty() {
            set_subtree(node, prefix, val, states);
            true
        } else {
            find_and_set(&node.children, rest, prefix, val, states)
        };
        if found && !rest.is_empty() {
            // Re-derive this ancestor from its immediate children (`tree_update_ancestors`)
            let mut any_sel = false;
            let mut any_unsel = false;
            let mut child_path = prefix.clone();
            for (i, child) in node.children.iter().enumerate() {
                if child.disabled {
                    continue;
                }
                child_path.push(i);
                match states
                    .get(&child_path)
                    .copied()
                    .unwrap_or(TreeSelState::None)
                {
                    TreeSelState::Partial => {
                        any_sel = true;
                        any_unsel = true;
                    }
                    TreeSelState::Selected => any_sel = true,
                    TreeSelState::None => any_unsel = true,
                }
                child_path.pop();
            }
            let derived = if any_sel && any_unsel {
                TreeSelState::Partial
            } else if any_sel {
                TreeSelState::Selected
            } else {
                TreeSelState::None
            };
            states.insert(prefix.clone(), derived);
        }
        prefix.pop();
        found
    }

    let val = if selected {
        TreeSelState::Selected
    } else {
        TreeSelState::None
    };
    let mut prefix = Vec::new();
    find_and_set(nodes, target_path, &mut prefix, val, states);
}

fn collect_expanded_map(
    nodes: &[TreeNode],
    prefix: &mut Vec<usize>,
    out: &mut HashMap<Vec<usize>, bool>,
) {
    for (i, node) in nodes.iter().enumerate() {
        prefix.push(i);
        if !node.children.is_empty() {
            out.insert(prefix.clone(), node.expanded);
            collect_expanded_map(&node.children, prefix, out);
        }
        prefix.pop();
    }
}

fn flatten_nodes(
    nodes: &[TreeNode],
    parent_flat: Option<usize>,
    prefix: &mut Vec<usize>,
    multi_states: Option<&HashMap<Vec<usize>, TreeSelState>>,
    out: &mut Vec<FlatTreeRow>,
) {
    for (i, node) in nodes.iter().enumerate() {
        prefix.push(i);
        let depth = prefix.len() - 1;
        let flat_idx = out.len();
        let sel_state = if let Some(ms) = multi_states {
            ms.get(prefix).copied().unwrap_or(if node.checked {
                TreeSelState::Selected
            } else {
                TreeSelState::None
            })
        } else {
            TreeSelState::None
        };
        out.push(FlatTreeRow {
            path: prefix.clone(),
            parent_flat,
            depth,
            text: node.text.clone(),
            icon: node.icon.clone(),
            has_children: node.has_children(),
            expanded: node.expanded,
            disabled: node.disabled,
            sel_state,
        });
        if node.expanded && !node.children.is_empty() {
            flatten_nodes(&node.children, Some(flat_idx), prefix, multi_states, out);
        }
        prefix.pop();
    }
}

/// Counts visible descendant rows immediately following `flat_index` (`tree_visible_descendants`).
fn visible_descendants(flat: &[FlatTreeRow], flat_index: usize) -> usize {
    let Some(row) = flat.get(flat_index) else {
        return 0;
    };
    let depth = row.depth;
    let mut n = 0;
    for r in &flat[flat_index + 1..] {
        if r.depth > depth {
            n += 1;
        } else {
            break;
        }
    }
    n
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TreeHitZone {
    Checkbox,
    Chevron,
    Row,
}

/// Hit-tests local x within a row (`tree_item_down` in `flux_tree_view.c:495-510`).
fn hit_test_row_x(local_x: f32, depth: usize, has_children: bool, multi: bool) -> TreeHitZone {
    let ix = TREE_ROW_MARGIN_H + TREE_INDENT * depth as f32;
    if multi {
        if local_x >= ix + TREE_CHECK_MARGIN_L && local_x < ix + TREE_MULTI_CHEVRON_X {
            return TreeHitZone::Checkbox;
        }
        if has_children
            && local_x >= ix + TREE_MULTI_CHEVRON_X
            && local_x < ix + TREE_MULTI_CHEVRON_X + TREE_CHEVRON_ZONE_MULTI
        {
            return TreeHitZone::Chevron;
        }
    } else if has_children && local_x >= ix && local_x < ix + TREE_CHEVRON_ZONE {
        return TreeHitZone::Chevron;
    }
    TreeHitZone::Row
}

struct TreeRuntime {
    scroll: ScrollHandle,
    focus: FocusHandle,
    hover_flat: Option<usize>,
    hover_local_x: f32,
    pressed_flat: Option<usize>,
    press_on_chevron: bool,
    press_on_checkbox: bool,
    focused_flat: i32,
    keyboard_focus: bool,
    anim_first: usize,
    anim_count: usize,
    anim_start: f64,
    prev_expanded: HashMap<Vec<usize>, bool>,
    has_rendered: bool,
    selection: TreeSelection,
    last_sel_mode: TreeSelectionMode,
}

struct TreeRuntimeSnap {
    scroll: ScrollHandle,
    focus: FocusHandle,
    hover_flat: Option<usize>,
    hover_local_x: f32,
    pressed_flat: Option<usize>,
    press_on_chevron: bool,
    focused_flat: i32,
    keyboard_focus: bool,
}

#[derive(Default)]
struct TreeStore {
    states: HashMap<u64, TreeRuntime>,
}

impl Global for TreeStore {}

impl TreeStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn runtime(key: u64, sel_mode: TreeSelectionMode, cx: &mut App) -> TreeRuntimeSnap {
        Self::ensure(cx);
        let exists = cx.global::<Self>().states.contains_key(&key);
        if !exists {
            let scroll = ScrollHandle::new();
            let focus = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                TreeRuntime {
                    scroll: scroll.clone(),
                    focus: focus.clone(),
                    hover_flat: None,
                    hover_local_x: -1.0,
                    pressed_flat: None,
                    press_on_chevron: false,
                    press_on_checkbox: false,
                    focused_flat: -1,
                    keyboard_focus: false,
                    anim_first: 0,
                    anim_count: 0,
                    anim_start: 0.0,
                    prev_expanded: HashMap::new(),
                    has_rendered: false,
                    selection: TreeSelection::default(),
                    last_sel_mode: sel_mode,
                },
            );
            return TreeRuntimeSnap {
                scroll,
                focus,
                hover_flat: None,
                hover_local_x: -1.0,
                pressed_flat: None,
                press_on_chevron: false,
                focused_flat: -1,
                keyboard_focus: false,
            };
        }
        let st = cx.global_mut::<Self>().states.get_mut(&key).unwrap();
        if st.last_sel_mode != sel_mode {
            st.last_sel_mode = sel_mode;
            st.selection = TreeSelection::default();
        }
        TreeRuntimeSnap {
            scroll: st.scroll.clone(),
            focus: st.focus.clone(),
            hover_flat: st.hover_flat,
            hover_local_x: st.hover_local_x,
            pressed_flat: st.pressed_flat,
            press_on_chevron: st.press_on_chevron,
            focused_flat: st.focused_flat,
            keyboard_focus: st.keyboard_focus,
        }
    }

    fn set_hover(key: u64, flat: Option<usize>, local_x: f32, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        let changed = st.hover_flat != flat || (st.hover_local_x - local_x).abs() > 0.5;
        st.hover_flat = flat;
        st.hover_local_x = local_x;
        changed
    }

    fn clear_hover(key: u64, cx: &mut App) -> bool {
        Self::set_hover(key, None, -1.0, cx)
    }

    fn set_pressed(
        key: u64,
        flat: Option<usize>,
        on_chevron: bool,
        on_checkbox: bool,
        cx: &mut App,
    ) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.pressed_flat = flat;
            st.press_on_chevron = on_chevron;
            st.press_on_checkbox = on_checkbox;
        }
    }

    fn take_pressed(key: u64, cx: &mut App) -> (Option<usize>, bool, bool) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            let f = st.pressed_flat.take();
            let c = st.press_on_chevron;
            let k = st.press_on_checkbox;
            st.press_on_chevron = false;
            st.press_on_checkbox = false;
            (f, c, k)
        } else {
            (None, false, false)
        }
    }

    fn set_focused_flat(key: u64, flat: i32, by_keyboard: bool, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.focused_flat = flat;
            st.keyboard_focus = by_keyboard;
        }
    }

    fn clear_keyboard_focus(key: u64, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.keyboard_focus = false;
        }
    }

    fn focused_flat(key: u64, cx: &App) -> i32 {
        cx.global::<Self>()
            .states
            .get(&key)
            .map(|s| s.focused_flat)
            .unwrap_or(-1)
    }
}

fn tree_read_scroll(handle: &ScrollHandle, extent: f32, viewport: f32) -> f32 {
    let raw = -f32::from(handle.offset().y);
    let max_scroll = (extent - viewport).max(0.0);
    if raw > max_scroll + 0.5 {
        handle.set_offset(point(px(0.0), px(-max_scroll)));
    }
    raw.clamp(0.0, max_scroll)
}

fn tree_scroll_to_flat(
    skey: u64,
    handle: &ScrollHandle,
    flat: usize,
    pitch: f32,
    first_row_y: f32,
    extent: f32,
    view_h: f32,
    cx: &mut App,
) {
    let cur = tree_read_scroll(handle, extent, view_h);
    let top = first_row_y + flat as f32 * pitch;
    let bot = top + pitch;
    let next = if top < cur {
        top
    } else if bot > cur + view_h {
        bot - view_h
    } else {
        return;
    };
    let max_scroll = (extent - view_h).max(0.0);
    if let Some(entry) = FluentAnimator::global_mut(cx).scrolls.get_mut(&skey) {
        entry.wheel_active = false;
    }
    handle.set_offset(point(px(0.0), px(-next.clamp(0.0, max_scroll))));
}

/// Exact `list_item_fill` from `vendor/fluxent/src/controls/draw/flux_adv_record.c:43-53`.
fn tree_row_fill(
    colors: &FluentThemeColors,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    selected: bool,
) -> Hsla {
    if enabled && pressed {
        return if selected {
            colors.subtle_fill_secondary
        } else {
            colors.subtle_fill_tertiary
        };
    }
    if selected && enabled && hovered {
        return colors.subtle_fill_tertiary;
    }
    if enabled && hovered {
        return colors.subtle_fill_secondary;
    }
    if selected {
        return colors.subtle_fill_secondary;
    }
    gpui::transparent_black()
}

/// Exact `tree_row_fg` from `vendor/fluxent/src/controls/draw/flux_adv_record.c:335-340`.
fn tree_row_fg(colors: &FluentThemeColors, enabled: bool, pressed: bool) -> Hsla {
    if !enabled {
        colors.text_disabled
    } else if pressed {
        colors.text_secondary
    } else {
        colors.text_primary
    }
}

/// Renders the animated WinUI 3 checkbox box inside a multi-select TreeViewItem
/// matching `tree_rec_checkbox` -> `flux_rec_checkbox_box` (`flux_toggle_record.c`).
#[allow(clippy::too_many_arguments)]
fn render_tree_checkbox(
    cb_key: u64,
    colors: &FluentThemeColors,
    state: TreeSelState,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let filled = state != TreeSelState::None;
    FluentAnimator::set_hovered(cb_key, hovered, window, cx);
    FluentAnimator::set_pressed(cb_key, pressed, window, cx);
    let st = FluentAnimator::step_control_states(cb_key, enabled, false, filled, window, cx);
    let (trim_from, trim_to) =
        FluentAnimator::step_check_trim(cb_key, state == TreeSelState::Selected, window, cx);

    let (box_bg, box_border, glyph_fg) = if !enabled {
        if filled {
            (
                colors.accent_disabled,
                colors.ctrl_strong_stroke_disabled,
                colors.text_on_accent_disabled,
            )
        } else {
            (
                colors.ctrl_alt_fill_disabled,
                colors.ctrl_strong_stroke_disabled,
                colors.text_on_accent_disabled,
            )
        }
    } else {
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
        let fill = lerp_color(off_bg, on_bg, st.check);
        let off_stroke = lerp_color(
            colors.ctrl_strong_stroke_default,
            colors.ctrl_strong_stroke_disabled,
            st.press,
        );
        let stroke = lerp_color(off_stroke, on_bg, st.check);
        let glyph = lerp_color(
            colors.text_on_accent_primary,
            colors.text_on_accent_secondary,
            st.press,
        );
        (fill, stroke, glyph)
    };

    let is_indet = state == TreeSelState::Partial;
    let check_canvas = canvas(
        |_bounds, _w, _cx| (),
        move |bounds, _, window, _cx| {
            let bx = f32::from(bounds.origin.x);
            let by = f32::from(bounds.origin.y);
            let sz = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let check_map = |v: f32, origin: f32| -> f32 {
                let c = (v * 0.7 + origin - 24.0) * 1.05 + 24.0;
                c * sz / 48.0
            };
            let stroke_w = 4.0 * 0.7 * 1.05 * sz / 48.0;

            if is_indet {
                let y = by + check_map(-0.125, 24.0);
                let mut pb = PathBuilder::stroke(px(stroke_w));
                pb.move_to(point(px(bx + check_map(-11.75, 24.0)), px(y)));
                pb.line_to(point(px(bx + check_map(11.875, 24.0)), px(y)));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, glyph_fg);
                }
                return;
            }

            if trim_to <= trim_from + 0.001 {
                return;
            }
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
    .size(px(TREE_CHECKBOX_SIZE));

    div()
        .size(px(TREE_CHECKBOX_SIZE))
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

#[derive(Clone, Default)]
pub struct TreeItemStyle {
    pub glyph_size: Option<f32>,
    pub glyph_brush: Option<Hsla>,
    pub glyph_opacity: Option<f32>,
    pub expanded_glyph: Option<String>,
    pub collapsed_glyph: Option<String>,
    pub foreground: Option<Hsla>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeItemInfo {
    pub has_children: bool,
    pub drag_items_count: usize,
    pub path: Vec<usize>,
    pub index: usize,
    pub depth: usize,
    pub key: Option<String>,
    pub selected: bool,
    pub partial: bool,
    pub expanded: bool,
    pub disabled: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeViewItemTemplateSettings {
    pub indentation: f32,
    pub expanded_glyph_visible: bool,
    pub collapsed_glyph_visible: bool,
    pub drag_items_count: usize,
}
impl TreeItemInfo {
    pub fn template_settings(&self) -> TreeViewItemTemplateSettings {
        TreeViewItemTemplateSettings {
            indentation: TREE_INDENT * self.depth as f32,
            expanded_glyph_visible: self.has_children && self.expanded,
            collapsed_glyph_visible: self.has_children && !self.expanded,
            drag_items_count: self.drag_items_count,
        }
    }
}
#[derive(Default, Clone)]
pub struct TreeViewHandle(
    Rc<std::cell::RefCell<Vec<TreeItemInfo>>>,
    Rc<std::cell::RefCell<Vec<Vec<usize>>>>,
);
impl TreeViewHandle {
    /// Includes checked descendants of collapsed parents.
    pub fn selected_nodes(&self) -> Vec<Vec<usize>> {
        self.1.borrow().clone()
    }
    pub fn selected_items<'a>(&self, nodes: &'a [TreeNode]) -> Vec<&'a TreeNode> {
        self.1
            .borrow()
            .iter()
            .filter_map(|path| TreeNode::at_path(nodes, path))
            .collect()
    }
    pub fn node_from_container(&self, index: usize) -> Option<TreeItemInfo> {
        self.0.borrow().get(index).cloned()
    }
    pub fn container_from_node(&self, path: &[usize]) -> Option<usize> {
        self.0.borrow().iter().position(|row| row.path == path)
    }
    pub fn container_from_item(&self, key: &str) -> Option<usize> {
        self.0
            .borrow()
            .iter()
            .position(|row| row.key.as_deref() == Some(key))
    }
    pub fn item_from_container(&self, index: usize) -> Option<String> {
        self.0.borrow().get(index)?.key.clone()
    }
    pub fn parent(&self, index: usize) -> Option<TreeItemInfo> {
        let mut path = self.node_from_container(index)?.path;
        path.pop();
        self.node_from_container(self.container_from_node(&path)?)
    }
}
type TreeTemplate = Rc<dyn Fn(&TreeNode, &TreeItemInfo) -> AnyElement>;
type TreeStyleSelector = Rc<dyn Fn(&TreeNode, &TreeItemInfo) -> TreeItemStyle>;

/// Renders one `TreeViewItem` row matching `flux_rec_treeitem` (`flux_adv_record.c:442-464`).
#[allow(clippy::too_many_arguments)]
fn render_tree_row(
    tree_id: &str,
    colors: &FluentThemeColors,
    row: &FlatTreeRow,
    style: TreeItemStyle,
    custom: Option<AnyElement>,
    row_h: f32,
    pitch: f32,
    multi: bool,
    selected: bool,
    hovered: bool,
    hover_local_x: f32,
    pressed: bool,
    chevron_pressed: bool,
    focused: bool,
    y_pos: f32,
    x_offset: f32,
    opacity: f32,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let enabled = !row.disabled;
    // The fill and pill extent use separate color and scalar channels on the same row.
    let row_key = anim_key(&ElementId::Name(
        format!("{tree_id}-pill-{:?}", row.path).into(),
    ));
    let target = tree_row_fill(colors, enabled, hovered, pressed, selected && !multi);
    let fill = if multi {
        target
    } else {
        let duration = if pressed {
            ANIM_PRESS_SECS
        } else {
            ANIM_FAST_SECS
        };
        FluentAnimator::step_color(row_key, target, duration, Easing::Linear, window, cx)
    };
    let fg = style
        .foreground
        .unwrap_or_else(|| tree_row_fg(colors, enabled, pressed));

    // Inner background rect `ib` inset by (4.0, 2.0) on each side (`flux_adv_record.c:451-453`)
    let mut ib = div()
        .absolute()
        .left(px(TREE_ROW_MARGIN_H))
        .right(px(TREE_ROW_MARGIN_H))
        .top(px(TREE_ROW_MARGIN_V))
        .h(px(row_h))
        .rounded(px(metrics::CORNER_RADIUS))
        .bg(fill);

    // Multi-select selected overlay fill (`flux_adv_record.c:400`)
    if multi && selected {
        ib = ib.child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(colors.subtle_fill_secondary),
        );
    }

    // Single-select indicator pill at `ib.x` (NEVER indented by depth!) (`flux_adv_record.c:401-403`)
    let pill = crate::controls::list_view::step_selection_pill(
        row_key,
        !multi && selected,
        pressed,
        TREE_PILL_H,
        TREE_PILL_H * 0.625,
        window,
        cx,
    );
    if pill.opacity > 0.001 {
        let pill_color = if enabled {
            colors.accent_default
        } else {
            colors.text_disabled
        };
        ib = ib.child(
            div()
                .absolute()
                .left(px(0.0))
                .top(px((row_h - pill.extent) * 0.5))
                .opacity(pill.opacity)
                .w(px(TREE_PILL_W))
                .h(px(pill.extent))
                .rounded(px(TREE_PILL_R))
                .bg(pill_color),
        );
    }

    // Indented row content (`tree_rec_row_content`: `flux_adv_record.c:426-440`)
    let ix = TREE_INDENT * row.depth as f32;
    let pt = if multi { 0.0 } else { TREE_CONTENT_PAD_T };
    let pb = if multi { 0.0 } else { TREE_CONTENT_PAD_B };
    let cr_y = pt;
    let cr_h = (row_h - pt - pb).max(0.0);
    let chevron_x = ix
        + if multi {
            TREE_MULTI_CHEVRON_X
        } else {
            TREE_CHEVRON_PAD
        };
    let mut text_x = if multi {
        chevron_x + TREE_CHEVRON_ZONE_MULTI
    } else {
        ix + TREE_CHEVRON_ZONE
    };

    // Multi-select checkbox (`tree_rec_checkbox`: `flux_adv_record.c:377-389`)
    if multi {
        let col_x = ix + TREE_CHECK_MARGIN_L;
        let ib_hx = hover_local_x - TREE_ROW_MARGIN_H;
        let over_cb = hover_local_x >= 0.0 && ib_hx >= col_x && ib_hx < col_x + TREE_CHECK_W;
        let cb_key = anim_key(&ElementId::Name(
            format!("{tree_id}-cb-{:?}", row.path).into(),
        ));
        ib = ib.child(
            div()
                .absolute()
                .left(px(col_x))
                .top(px((row_h - TREE_CHECKBOX_SIZE) * 0.5))
                .child(render_tree_checkbox(
                    cb_key,
                    colors,
                    row.sel_state,
                    enabled,
                    hovered && over_cb,
                    pressed && over_cb,
                    window,
                    cx,
                )),
        );
    }

    // A path stays stable when another branch inserts or removes visible rows.
    if row.has_children {
        let glyph = if row.expanded {
            style.expanded_glyph
        } else {
            style.collapsed_glyph
        };
        let arrow_size = style.glyph_size.unwrap_or(TREE_CHEVRON_BOX).max(1.);
        let arrow_color = style.glyph_brush.unwrap_or(fg);
        let arrow = if let Some(glyph) = glyph {
            crate::font_icon(glyph)
                .size(arrow_size)
                .color(arrow_color)
                .into_any_element()
        } else {
            crate::animated_icon(
                format!("{tree_id}-chevron-{:?}", row.path),
                crate::AnimatedIconSource::ChevronRightDown,
            )
            .checked(row.expanded)
            .pressed(chevron_pressed)
            .enabled(enabled)
            .size(arrow_size)
            .color(arrow_color)
            .into_any_element()
        };
        ib = ib.child(
            div()
                .absolute()
                .left(px(chevron_x))
                .top(px(cr_y))
                .w(px(TREE_CHEVRON_BOX))
                .h(px(cr_h))
                .flex()
                .items_center()
                .justify_center()
                .opacity(style.glyph_opacity.unwrap_or(1.).clamp(0., 1.))
                .child(arrow),
        );
    }

    // Optional node icon (`tree_rec_content`: `flux_adv_record.c:415-420`)
    if let Some(icon_name) = &row.icon {
        let icon_glyph = FLUENT_ICONS
            .binary_search_by_key(&icon_name.as_str(), |&(name, _)| name)
            .ok()
            .map(|idx| gpui::SharedString::from(FLUENT_ICONS[idx].1))
            .or_else(|| {
                let mut chars = icon_name.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if !c.is_ascii() => {
                        Some(gpui::SharedString::from(icon_name.clone()))
                    }
                    _ => None,
                }
            });
        if let Some(glyph) = icon_glyph {
            ib = ib.child(
                div()
                    .absolute()
                    .left(px(text_x))
                    .top(px(cr_y))
                    .w(px(TREE_ICON_GLYPH))
                    .h(px(cr_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(ICON_FONT_FAMILY)
                    .text_size(px(icon_optical_size(TREE_ICON_GLYPH)))
                    .line_height(px(icon_optical_size(TREE_ICON_GLYPH)))
                    .text_color(fg)
                    .child(glyph),
            );
            text_x += TREE_ICON_ADVANCE;
        }
    }

    // Node label (`tree_rec_content`: `flux_adv_record.c:421-423`)
    if custom.is_some() || !row.text.is_empty() {
        ib = ib.child(
            div()
                .absolute()
                .left(px(text_x))
                .right(px(4.0))
                .top(px(cr_y))
                .h(px(cr_h))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(TREE_FONT))
                .text_color(fg)
                .child(custom.unwrap_or_else(|| row.text.clone().into_any_element())),
        );
    }

    // Outer row wrapper at `y_pos` with height `pitch`
    let mut outer = div()
        .absolute()
        .left(px(x_offset))
        .right(px(-x_offset))
        .top(px(y_pos))
        .h(px(pitch))
        .opacity(opacity)
        .child(ib);

    // Keyboard focus rect (`flux_rec_focus_rect` expands outside `ib` so it never covers the pill).
    if focused && enabled {
        outer = outer.child(
            div()
                .absolute()
                .left(px((TREE_ROW_MARGIN_H - 3.0).max(0.0)))
                .right(px((TREE_ROW_MARGIN_H - 3.0).max(0.0)))
                .top(px(0.0))
                .h(px(pitch))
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

    outer
}

struct TreeActivation {
    key: u64,
    mode: TreeSelectionMode,
    nodes: Rc<Vec<TreeNode>>,
    previous: Option<Vec<usize>>,
    select: Option<PathCallback>,
    flat: Option<SelectFlatCallback>,
    changed: Option<SelectionHandler<Vec<usize>>>,
    invoke: Option<InvokeCallback>,
}
impl TreeActivation {
    fn activate(&self, row: &FlatTreeRow, index: usize, check: bool, w: &mut Window, cx: &mut App) {
        if row.disabled {
            return;
        }
        TreeStore::set_focused_flat(self.key, index as i32, false, cx);
        let multi = check && self.mode == TreeSelectionMode::Multiple;
        let selected = !multi || row.sel_state != TreeSelState::Selected;
        let event = if multi {
            let state = cx
                .global_mut::<TreeStore>()
                .states
                .get_mut(&self.key)
                .unwrap();
            Some(
                state
                    .selection
                    .set_selected(&self.nodes, &row.path, selected),
            )
        } else if self.mode == TreeSelectionMode::Single
            && self.previous.as_ref() != Some(&row.path)
        {
            Some(SelectionChanged::between(
                self.previous.clone(),
                [row.path.clone()],
            ))
        } else {
            None
        };
        if let Some(delta) = event {
            announce(&self.changed, delta, w, cx);
            if let Some(cb) = &self.select {
                cb(row.path.clone(), w, cx)
            }
            if let Some(cb) = &self.flat {
                cb(index, selected, w, cx)
            }
        }
        if !multi && let Some(cb) = &self.invoke {
            cb(index, w, cx)
        }
        w.refresh()
    }
}

/// WinUI 3 `TreeView` hierarchical list control.
#[derive(IntoElement)]
pub struct TreeView {
    header: Option<(f32, AnyElement)>,
    footer: Option<(f32, AnyElement)>,
    row_height_set: bool,
    accessible_name: Option<gpui::SharedString>,
    transition: Option<crate::ContentTransition>,
    handle: Option<TreeViewHandle>,
    template: Option<TreeTemplate>,
    style: TreeItemStyle,
    style_selector: Option<TreeStyleSelector>,
    drag: crate::controls::item_drag::ItemDrag<Vec<usize>>,
    id: ElementId,
    nodes: Vec<TreeNode>,
    height: Option<f32>,
    row_height: f32,
    selection_mode: TreeSelectionMode,
    selected_path: Option<Vec<usize>>,
    selected_flat: Option<usize>,
    on_toggle: Option<PathCallback>,
    on_expand: Option<ExpandCallback>,
    on_select: Option<PathCallback>,
    on_select_flat: Option<SelectFlatCallback>,
    on_invoke: Option<InvokeCallback>,
    enabled: bool,
    selected_paths: Option<Vec<Vec<usize>>>,
    on_selection_changed: Option<SelectionHandler<Vec<usize>>>,
}

impl TreeView {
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
        move_item: impl Fn(Vec<usize>, Vec<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drag.moved = Some(Rc::new(move_item));
        self.drag.reorder = true;
        self
    }
    pub fn on_drag_items_starting(
        mut self,
        f: impl Fn(&Vec<usize>, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.drag.starting = Some(Rc::new(f));
        self
    }
    pub fn on_drag_items_completed(
        mut self,
        f: impl Fn(crate::DragItemsCompleted<Vec<usize>>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drag.completed = Some(Rc::new(f));
        self
    }

    pub fn new(id: impl Into<ElementId>, nodes: Vec<TreeNode>) -> Self {
        Self {
            id: id.into(),
            accessible_name: None,
            drag: Default::default(),
            nodes,
            handle: None,
            template: None,
            style: Default::default(),
            style_selector: None,
            transition: None,
            height: None,
            row_height: TREE_ROW_H,
            header: None,
            footer: None,
            row_height_set: false,
            selection_mode: TreeSelectionMode::Single,
            selected_path: None,
            selected_flat: None,
            on_toggle: None,
            on_expand: None,
            on_select: None,
            on_select_flat: None,
            on_invoke: None,
            enabled: true,
            selected_paths: None,
            on_selection_changed: None,
        }
    }

    pub fn accessible_name(mut self, name: impl Into<gpui::SharedString>) -> Self {
        self.accessible_name = Some(name.into());
        self
    }
    pub fn handle(mut self, handle: TreeViewHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(&TreeNode, &TreeItemInfo) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |node, info| f(node, info).into_any_element()));
        self
    }
    pub fn item_container_transitions(mut self, transition: crate::ContentTransition) -> Self {
        self.transition = Some(transition);
        self
    }
    pub fn item_container_style(mut self, style: TreeItemStyle) -> Self {
        self.style = style;
        self
    }
    pub fn item_container_style_selector(
        mut self,
        f: impl Fn(&TreeNode, &TreeItemInfo) -> TreeItemStyle + 'static,
    ) -> Self {
        self.style_selector = Some(Rc::new(f));
        self
    }
    /// Sets a fixed viewport height, enabling scrolling and row virtualization.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(1.0));
        self
    }

    /// Sets the inner row height (default `32.0`, matching `FLUX_TREE_ROW_H`).
    pub fn row_height(mut self, row_height: f32) -> Self {
        self.row_height_set = true;
        self.row_height = row_height.max(16.0);
        self
    }

    pub(super) fn captions(
        mut self,
        header: (f32, AnyElement),
        footer: Option<(f32, AnyElement)>,
    ) -> Self {
        self.header = Some(header);
        self.footer = footer;
        self
    }
    pub(super) fn with_header_metrics(mut self) -> Self {
        // Toolkit uses a 32 DIP row pitch including both vertical gutters.
        if !self.row_height_set {
            self.row_height = 32. - 2. * TREE_ROW_MARGIN_V;
        }
        self
    }

    /// Sets the selection mode (`None`, `Single`, or `Multiple`).
    pub fn selection_mode(mut self, mode: TreeSelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    /// Selects a node by its hierarchical index path (Single mode).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn selected_key(mut self, key: &str) -> Self {
        self.selected_path = TreeNode::path_for_key(&self.nodes, key);
        self.selected_flat = None;
        self
    }
    pub fn selected_paths(mut self, paths: impl IntoIterator<Item = Vec<usize>>) -> Self {
        self.selected_paths = Some(paths.into_iter().collect());
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(SelectionChanged<Vec<usize>>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_selection_changed = Some(Rc::new(f));
        self
    }
    pub fn selected_path(mut self, path: Option<Vec<usize>>) -> Self {
        self.selected_path = path;
        self
    }

    /// Selects a node by its flattened visible row index (Single mode).
    pub fn selected_flat(mut self, flat: Option<usize>) -> Self {
        self.selected_flat = flat;
        self
    }

    /// Called when a node's chevron or Right/Left key toggles expand/collapse (path-based).
    pub fn on_toggle(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// Called when a node expands or collapses (`(flat_index, expanded)`).
    pub fn on_expand(mut self, f: impl Fn(usize, bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_expand = Some(Rc::new(f));
        self
    }

    /// Called when a row is selected (path-based).
    pub fn on_select(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Called when a row's selection changes (`(flat_index, selected)`).
    pub fn on_select_flat(
        mut self,
        f: impl Fn(usize, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select_flat = Some(Rc::new(f));
        self
    }

    /// Called when a row is invoked (click outside chevron/checkbox, or Enter/Space).
    pub fn on_invoke(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_invoke = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TreeView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let drag = self.drag.bind(key, window, cx);
        let drag_down = drag.clone();
        let drag_move = drag.clone();
        let drag_out = drag.clone();
        let scroll_id = ElementId::Name(format!("{id_str}-scroll").into());
        let skey = anim_key(&scroll_id);
        let row_h = self.row_height;
        let pitch = row_h + 2.0 * TREE_ROW_MARGIN_V;
        let sel_mode = self.selection_mode;
        let multi = sel_mode == TreeSelectionMode::Multiple;

        let rt = TreeStore::runtime(key, sel_mode, cx);
        let handle = rt.scroll.clone();
        let focus = rt.focus.clone();

        if multi {
            let selection = &mut cx
                .global_mut::<TreeStore>()
                .states
                .get_mut(&key)
                .unwrap()
                .selection;
            let rebinding = selection.is_bound();
            let delta = selection.reconcile(&self.nodes);
            if let Some(paths) = self.selected_paths {
                selection.deselect_all();
                for p in paths {
                    cascade_multi_state(&self.nodes, &p, true, &mut selection.states);
                }
            } else if rebinding
                && delta.changed()
                && let Some(cb) = self.on_selection_changed.clone()
            {
                window.defer(cx, move |w, cx| cb(delta, w, cx));
            }
        }
        // Flatten visible tree rows
        let mut flat = Vec::new();
        let mut prefix = Vec::new();
        {
            let ms = if multi {
                Some(&cx.global::<TreeStore>().states[&key].selection.states)
            } else {
                None
            };
            flatten_nodes(&self.nodes, None, &mut prefix, ms, &mut flat);
        }

        if !self.enabled {
            for row in &mut flat {
                row.disabled = true;
            }
        }
        let nodes_rc = Rc::new(self.nodes);
        let dragged = drag.active_source();
        let info = |i: usize, row: &FlatTreeRow| {
            let selected = match sel_mode {
                TreeSelectionMode::None => false,
                TreeSelectionMode::Single => {
                    self.selected_flat == Some(i) || self.selected_path.as_ref() == Some(&row.path)
                }
                TreeSelectionMode::Multiple => row.sel_state == TreeSelState::Selected,
            };
            TreeItemInfo {
                has_children: row.has_children,
                drag_items_count: usize::from(dragged.as_ref() == Some(&row.path)),
                index: i,
                path: row.path.clone(),
                depth: row.depth,
                key: TreeNode::at_path(&nodes_rc, &row.path).and_then(|n| n.key.clone()),
                expanded: row.expanded,
                selected,
                partial: row.sel_state == TreeSelState::Partial,
                disabled: row.disabled,
            }
        };
        if let Some(handle) = self.handle {
            handle.1.replace(match sel_mode {
                TreeSelectionMode::None => vec![],
                TreeSelectionMode::Multiple => cx.global::<TreeStore>().states[&key]
                    .selection
                    .selected_paths(),
                TreeSelectionMode::Single => self
                    .selected_path
                    .as_ref()
                    .filter(|p| TreeNode::at_path(&nodes_rc, p).is_some())
                    .cloned()
                    .or_else(|| {
                        self.selected_flat
                            .and_then(|i| flat.get(i))
                            .map(|r| r.path.clone())
                    })
                    .into_iter()
                    .collect(),
            });
            handle.0.replace(
                flat.iter()
                    .enumerate()
                    .map(|(i, row)| info(i, row))
                    .collect(),
            );
        }
        // Detect newly expanded / collapsed nodes to trigger C-exact 300ms entrance animation
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let mut cur_expanded = HashMap::new();
        prefix.clear();
        collect_expanded_map(&nodes_rc, &mut prefix, &mut cur_expanded);

        let (anim_first, anim_count, anim_progress) = {
            let st = cx.global_mut::<TreeStore>().states.get_mut(&key).unwrap();
            if st.has_rendered {
                let mut expanded_flat: Option<usize> = None;
                let mut collapsed_any = false;
                for (path, &was_exp) in &st.prev_expanded {
                    if let Some(&is_exp) = cur_expanded.get(path) {
                        if !was_exp && is_exp {
                            if let Some(idx) = flat.iter().position(|r| &r.path == path) {
                                expanded_flat = Some(idx);
                            }
                        } else if was_exp && !is_exp {
                            collapsed_any = true;
                        }
                    }
                }
                if let Some(idx) = expanded_flat {
                    let desc = visible_descendants(&flat, idx);
                    if desc > 0 && animate {
                        st.anim_first = idx + 1;
                        st.anim_count = desc;
                        st.anim_start = now;
                    } else {
                        st.anim_count = 0;
                    }
                } else if collapsed_any {
                    st.anim_count = 0;
                }
            }
            st.prev_expanded = cur_expanded;
            st.has_rendered = true;

            if st.focused_flat >= flat.len() as i32 {
                st.focused_flat = flat.len() as i32 - 1;
            }

            if st.anim_count > 0 {
                let t = ((now - st.anim_start) / TREE_ENTRANCE_SECS) as f32;
                if t < 1.0 {
                    let p = cubic_bezier(t.clamp(0.0, 1.0), 0.0, 0.0, 0.0, 1.0);
                    (st.anim_first, st.anim_count, Some(p))
                } else {
                    st.anim_count = 0;
                    (0, 0, None)
                }
            } else {
                (0, 0, None)
            }
        };

        if anim_progress.is_some() {
            FluentAnimator::schedule_frame(window, cx);
        }

        let first_row_y = self.header.as_ref().map_or(0., |c| c.0);
        let footer_height = self.footer.as_ref().map_or(0., |c| c.0);
        let content_end = first_row_y + flat.len() as f32 * pitch;
        let footer_y = content_end.max(self.height.unwrap_or(0.) - footer_height);
        let extent = if self.footer.is_some() {
            footer_y + footer_height
        } else {
            content_end
        };
        let scrollable = self.height.is_some();
        let view_h = self.height.unwrap_or_else(|| extent.max(pitch));

        if scrollable {
            FluentAnimator::bind_scroll_handle(skey, handle.clone(), cx);
            let _ = FluentAnimator::step_scroll(skey, window, cx);
        }

        let scroll_y = if scrollable {
            tree_read_scroll(&handle, extent, view_h)
        } else {
            0.0
        };

        // Visible window with overscan (`tree_window_range`: `flux_tree_view.c:175-191`)
        let (first, last) = if flat.is_empty() {
            (0, 0)
        } else if scrollable {
            let f = (((scroll_y - first_row_y) / pitch).floor() as isize - TREE_OVERSCAN as isize)
                .max(0) as usize;
            let l = (((scroll_y + view_h - first_row_y) / pitch).ceil() as isize - 1
                + TREE_OVERSCAN as isize)
                .clamp(0, flat.len() as isize - 1) as usize;
            (f, l)
        } else {
            (0, flat.len() - 1)
        };

        let is_focused = focus.is_focused(window) && rt.keyboard_focus;
        let focused_flat = rt.focused_flat;

        let single_old = self.selected_path.clone().or_else(|| {
            self.selected_flat
                .and_then(|i| flat.get(i).map(|r| r.path.clone()))
        });
        let activation = Rc::new(TreeActivation {
            key,
            mode: sel_mode,
            nodes: nodes_rc.clone(),
            previous: single_old.clone(),
            select: self.on_select.clone(),
            flat: self.on_select_flat.clone(),
            changed: self.on_selection_changed.clone(),
            invoke: self.on_invoke.clone(),
        });
        let mut canvas = div().relative().w_full().h(px(extent.max(1.0)));
        if let Some((h, header)) = self.header {
            canvas = canvas.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(h))
                    .child(header),
            );
        }
        if let Some((h, footer)) = self.footer {
            canvas = canvas.child(
                div()
                    .absolute()
                    .top(px(footer_y))
                    .left_0()
                    .w_full()
                    .h(px(h))
                    .child(footer),
            );
        }

        if !flat.is_empty() {
            for flat_idx in first..=last {
                let row = &flat[flat_idx];
                let details = info(flat_idx, row);
                let selected = details.selected;
                let node = TreeNode::at_path(&nodes_rc, &row.path).expect("flattened node exists");
                let custom = self.template.as_ref().map(|f| f(node, &details));
                let style = self
                    .style_selector
                    .as_ref()
                    .map_or_else(|| self.style.clone(), |f| f(node, &details));
                let hovered = rt.hover_flat == Some(flat_idx);
                let pressed = rt.pressed_flat == Some(flat_idx);
                let row_focused = is_focused && focused_flat == flat_idx as i32;

                let pose = self.transition.map(|t| {
                    let identity = node
                        .key
                        .clone()
                        .unwrap_or_else(|| format!("{:?}", row.path));
                    t.frame(
                        ElementId::Name(format!("{id_str}-row-entry-{identity}").into()),
                        window,
                        cx,
                    )
                });
                let (y_pos, opacity) = match anim_progress {
                    _ if pose.is_some() => {
                        let frame = pose.unwrap();
                        (flat_idx as f32 * pitch + frame.y, frame.opacity)
                    }
                    Some(p) if flat_idx >= anim_first && flat_idx < anim_first + anim_count => {
                        (flat_idx as f32 * pitch + (1.0 - p) * TREE_ENTRANCE_DY, p)
                    }
                    _ => (flat_idx as f32 * pitch, 1.0),
                };

                let element = render_tree_row(
                    &id_str,
                    &colors,
                    row,
                    style,
                    custom,
                    row_h,
                    pitch,
                    multi,
                    selected,
                    hovered,
                    rt.hover_local_x,
                    pressed,
                    pressed && rt.press_on_chevron,
                    row_focused,
                    y_pos + first_row_y,
                    pose.map_or(0., |p| p.x),
                    opacity,
                    window,
                    cx,
                );
                if !window.is_a11y_active() {
                    canvas = canvas.child(element);
                    continue;
                }
                let accessible = element
                    .id(("tree-node", flat_idx))
                    .role(gpui::Role::TreeItem)
                    .aria_level(row.depth + 1)
                    .aria_label(row.text.clone());
                let mut accessible = if sel_mode == TreeSelectionMode::None {
                    accessible
                } else {
                    accessible.aria_selected(selected)
                };
                if row.has_children {
                    accessible = accessible.aria_expanded(row.expanded);
                }
                if multi {
                    accessible = accessible.aria_toggled(if details.partial {
                        gpui::Toggled::Mixed
                    } else if selected {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    });
                }
                if let Some((&index, parent)) = row.path.split_last() {
                    let siblings = if parent.is_empty() {
                        nodes_rc.len()
                    } else {
                        TreeNode::at_path(&nodes_rc, parent).map_or(0, |n| n.children.len())
                    };
                    accessible = accessible
                        .aria_position_in_set(index)
                        .aria_size_of_set(siblings)
                }
                if row_focused {
                    accessible = accessible.aria_active_descendant()
                }
                if row.disabled {
                    accessible = accessible
                        .a11y_synthetic_children(|tree| tree.parent_node().set_disabled());
                } else {
                    let data = row.clone();
                    let select = activation.clone();
                    let scroll = handle.clone();
                    let fh = focus.clone();
                    accessible = accessible
                        .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| {
                            select.activate(&data, flat_idx, multi, w, cx)
                        })
                        .on_a11y_action(gpui::AccessibleAction::Focus, move |_, w, cx| {
                            TreeStore::set_focused_flat(key, flat_idx as i32, false, cx);
                            w.focus(&fh, cx);
                            w.refresh()
                        })
                        .on_a11y_action(gpui::AccessibleAction::ScrollIntoView, move |_, w, cx| {
                            if scrollable {
                                tree_scroll_to_flat(
                                    skey,
                                    &scroll,
                                    flat_idx,
                                    pitch,
                                    first_row_y,
                                    extent,
                                    view_h,
                                    cx,
                                );
                                w.refresh()
                            }
                        });
                    if row.has_children {
                        for (action, target) in [
                            (gpui::AccessibleAction::Expand, true),
                            (gpui::AccessibleAction::Collapse, false),
                        ] {
                            let expand = self.on_expand.clone();
                            let toggle = self.on_toggle.clone();
                            let path = row.path.clone();
                            let expanded = row.expanded;
                            accessible = accessible.on_a11y_action(action, move |_, w, cx| {
                                if target != expanded {
                                    if let Some(cb) = &toggle {
                                        cb(path.clone(), w, cx)
                                    }
                                    if let Some(cb) = &expand {
                                        cb(flat_idx, target, w, cx)
                                    }
                                    w.refresh()
                                }
                            });
                        }
                    }
                }
                canvas = canvas.child(accessible);
            }
        }

        let viewport = if scrollable {
            div()
                .id(scroll_id)
                .w_full()
                .h(px(view_h))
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
                )
        } else {
            div()
                .id(scroll_id)
                .w_full()
                .h(px(view_h))
                .overflow_hidden()
                .track_scroll(&handle)
                .child(canvas)
        };

        if !self.enabled {
            return crate::controls::interaction::disabled_scope(
                div().id(self.id).child(viewport),
                &focus,
                window,
                cx,
            );
        }
        let changed_key = self.on_selection_changed;
        // Shared snapshots for event handlers
        let flat_rc = Rc::new(flat);

        let handle_move = handle.clone();
        let handle_down = handle.clone();
        let handle_up = handle.clone();
        let handle_key = handle.clone();
        let focus_down = focus.clone();

        let flat_move = flat_rc.clone();
        let flat_down = flat_rc.clone();
        let flat_up = flat_rc.clone();
        let flat_key = flat_rc;

        let nodes_key = nodes_rc;

        let on_toggle_down = self.on_toggle.clone();
        let on_expand_down = self.on_expand.clone();

        let on_toggle_key = self.on_toggle;
        let on_expand_key = self.on_expand;
        let on_select_key = self.on_select;
        let on_select_flat_key = self.on_select_flat;
        let on_invoke_key = self.on_invoke;

        let selected_flat_key = self.selected_flat;
        let selected_path_key = self.selected_path;

        let mut root = div()
            .id(self.id)
            .role(gpui::Role::Tree)
            .aria_label(self.accessible_name.unwrap_or_default())
            .a11y_synthetic_children(move |tree| {
                if multi {
                    tree.parent_node().set_multiselectable()
                }
            })
            .relative()
            .w_full()
            .h(px(view_h))
            .overflow_hidden()
            .tab_index(0)
            .track_focus(&focus.clone().tab_stop(true))
            .capture_any_mouse_down(move |_, _, cx| TreeStore::clear_keyboard_focus(key, cx))
            .capture_any_mouse_up(move |_, _, cx| TreeStore::clear_keyboard_focus(key, cx))
            .on_hover(move |&hovered, window, cx| {
                if !hovered && TreeStore::clear_hover(key, cx) {
                    window.refresh();
                }
            })
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                drag_move.track(ev, window, cx);
                let b = handle_move.bounds();
                let bw = f32::from(b.size.width);
                if bw < 1.0 {
                    return;
                }
                if scrollable {
                    let dist = f32::from(b.right() - ev.position.x);
                    let edge = if dist >= 0.0 && dist < SCROLL_EDGE_HOVER_PX {
                        1.0 - dist / SCROLL_EDGE_HOVER_PX
                    } else {
                        0.0
                    };
                    FluentAnimator::scroll_set_edge_hover(skey, edge, window, cx);
                }

                let local_x = f32::from(ev.position.x - b.origin.x);
                let local_y = f32::from(ev.position.y - b.origin.y);
                let cur_scroll = if scrollable {
                    tree_read_scroll(&handle_move, extent, view_h)
                } else {
                    0.0
                };
                let content_y = local_y + cur_scroll - first_row_y;
                let hit = if local_y >= 0.0 && local_y < view_h && content_y >= 0.0 {
                    let idx = (content_y / pitch).floor() as usize;
                    if idx < flat_move.len() {
                        Some(idx)
                    } else {
                        None
                    }
                } else {
                    None
                };

                if TreeStore::set_hover(key, hit, local_x, cx) {
                    window.refresh();
                }
            })
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                drag_down.arm(None, ev.position);
                window.focus(&focus_down, cx);
                TreeStore::clear_keyboard_focus(key, cx);
                let b = handle_down.bounds();
                if f32::from(b.size.width) < 1.0 {
                    return;
                }
                let local_x = f32::from(ev.position.x - b.origin.x);
                let local_y = f32::from(ev.position.y - b.origin.y);
                let cur_scroll = if scrollable {
                    tree_read_scroll(&handle_down, extent, view_h)
                } else {
                    0.0
                };
                let content_y = local_y + cur_scroll - first_row_y;
                if local_y < 0.0 || local_y >= view_h || content_y < 0.0 {
                    return;
                }
                let flat_idx = (content_y / pitch).floor() as usize;
                let Some(row) = flat_down.get(flat_idx) else {
                    return;
                };
                if row.disabled {
                    return;
                }

                let zone = hit_test_row_x(local_x, row.depth, row.has_children, multi);
                match zone {
                    TreeHitZone::Chevron => {
                        // Exact C behavior (`tree_item_down`): toggle expand on pointer down!
                        TreeStore::set_pressed(key, Some(flat_idx), true, false, cx);
                        if let Some(cb) = &on_toggle_down {
                            cb(row.path.clone(), window, cx);
                        }
                        if let Some(cb) = &on_expand_down {
                            cb(flat_idx, !row.expanded, window, cx);
                        }
                    }
                    TreeHitZone::Checkbox => {
                        TreeStore::set_pressed(key, Some(flat_idx), false, true, cx);
                    }
                    TreeHitZone::Row => {
                        drag_down.arm(Some(row.path.clone()), ev.position);
                        TreeStore::set_pressed(key, Some(flat_idx), false, false, cx);
                    }
                }
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                let (pressed_flat, on_chevron, on_checkbox) = TreeStore::take_pressed(key, cx);
                let Some(pressed_idx) = pressed_flat else {
                    return;
                };
                let b = handle_up.bounds();
                if f32::from(b.size.width) < 1.0 {
                    window.refresh();
                    return;
                }
                let local_y = f32::from(ev.position.y - b.origin.y);
                let cur_scroll = if scrollable {
                    tree_read_scroll(&handle_up, extent, view_h)
                } else {
                    0.0
                };
                let content_y = local_y + cur_scroll - first_row_y;
                let hit_idx = if local_y >= 0.0 && local_y < view_h && content_y >= 0.0 {
                    Some((content_y / pitch).floor() as usize)
                } else {
                    None
                };

                let target = hit_idx
                    .and_then(|i| flat_up.get(i))
                    .filter(|row| !row.disabled)
                    .map(|row| row.path.clone())
                    .filter(|path| {
                        flat_up
                            .get(pressed_idx)
                            .is_none_or(|source| !path.starts_with(&source.path))
                    });
                if drag.finish(target, window, cx) {
                    return;
                }
                if hit_idx == Some(pressed_idx)
                    && !on_chevron
                    && let Some(row) = flat_up.get(pressed_idx)
                {
                    activation.activate(row, pressed_idx, on_checkbox, window, cx)
                }
                window.refresh();
            })
            .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                TreeStore::take_pressed(key, cx);
                drag_out.finish(None, w, cx);
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if flat_key.is_empty() {
                    return;
                }
                let k = ev.keystroke.key.as_str();
                let ctrl = ev.keystroke.modifiers.control;
                let shift = ev.keystroke.modifiers.shift;
                let alt = ev.keystroke.modifiers.alt;
                let plain = !ctrl && !shift && !alt;

                let cur_focus = {
                    let f = TreeStore::focused_flat(key, cx);
                    if f >= 0 && (f as usize) < flat_key.len() {
                        f as usize
                    } else if let Some(sf) = selected_flat_key {
                        sf.min(flat_key.len() - 1)
                    } else if let Some(sp) = &selected_path_key {
                        flat_key.iter().position(|r| &r.path == sp).unwrap_or(0)
                    } else {
                        0
                    }
                };

                let select_and_focus = |target: usize, window: &mut Window, cx: &mut App| {
                    let target = target.min(flat_key.len() - 1);
                    let target = if flat_key[target].disabled {
                        let candidate = match k {
                            "home" | "down" | "pagedown" => {
                                (target..flat_key.len()).find(|&i| !flat_key[i].disabled)
                            }
                            "end" | "up" | "pageup" => {
                                (0..=target).rev().find(|&i| !flat_key[i].disabled)
                            }
                            _ => None,
                        };
                        let Some(enabled) = candidate else { return };
                        enabled
                    } else {
                        target
                    };
                    TreeStore::set_focused_flat(key, target as i32, true, cx);
                    if scrollable {
                        tree_scroll_to_flat(
                            skey,
                            &handle_key,
                            target,
                            pitch,
                            first_row_y,
                            extent,
                            view_h,
                            cx,
                        );
                    }
                    if !ctrl && sel_mode == TreeSelectionMode::Single {
                        let row = &flat_key[target];
                        if !row.disabled {
                            let already = selected_flat_key == Some(target)
                                || selected_path_key.as_ref() == Some(&row.path);
                            if !already {
                                announce(
                                    &changed_key,
                                    SelectionChanged::between(
                                        single_old.clone(),
                                        [row.path.clone()],
                                    ),
                                    window,
                                    cx,
                                );
                                if let Some(cb) = &on_select_key {
                                    cb(row.path.clone(), window, cx);
                                }
                                if let Some(cb) = &on_select_flat_key {
                                    cb(target, true, window, cx);
                                }
                            }
                        }
                    }
                };

                let page_rows = ((view_h / pitch).floor() as usize).max(1);
                let handled = match k {
                    "a" if ctrl && multi => {
                        let event = cx
                            .global_mut::<TreeStore>()
                            .states
                            .get_mut(&key)
                            .unwrap()
                            .selection
                            .select_all(&nodes_key);
                        announce(&changed_key, event, window, cx);
                        true
                    }
                    "up" => {
                        select_and_focus(cur_focus.saturating_sub(1), window, cx);
                        true
                    }
                    "down" => {
                        select_and_focus((cur_focus + 1).min(flat_key.len() - 1), window, cx);
                        true
                    }
                    "home" => {
                        select_and_focus(0, window, cx);
                        true
                    }
                    "end" => {
                        select_and_focus(flat_key.len() - 1, window, cx);
                        true
                    }
                    "pageup" => {
                        select_and_focus(cur_focus.saturating_sub(page_rows), window, cx);
                        true
                    }
                    "pagedown" => {
                        select_and_focus(
                            (cur_focus + page_rows).min(flat_key.len() - 1),
                            window,
                            cx,
                        );
                        true
                    }
                    "right" if plain && !flat_key[cur_focus].disabled => {
                        let row = &flat_key[cur_focus];
                        if !row.has_children {
                            false
                        } else if !row.expanded {
                            if let Some(cb) = &on_toggle_key {
                                cb(row.path.clone(), window, cx);
                            }
                            if let Some(cb) = &on_expand_key {
                                cb(cur_focus, true, window, cx);
                            }
                            true
                        } else {
                            if let Some(child) = (cur_focus + 1..flat_key.len())
                                .take_while(|&i| flat_key[i].path.starts_with(&row.path))
                                .find(|&i| {
                                    flat_key[i].parent_flat == Some(cur_focus)
                                        && !flat_key[i].disabled
                                })
                            {
                                select_and_focus(child, window, cx);
                            }
                            true
                        }
                    }
                    "left" if plain && !flat_key[cur_focus].disabled => {
                        let row = &flat_key[cur_focus];
                        if row.expanded && row.has_children {
                            if let Some(cb) = &on_toggle_key {
                                cb(row.path.clone(), window, cx);
                            }
                            if let Some(cb) = &on_expand_key {
                                cb(cur_focus, false, window, cx);
                            }
                            true
                        } else if let Some(pf) = row.parent_flat {
                            select_and_focus(pf, window, cx);
                            true
                        } else {
                            false
                        }
                    }
                    "space" => {
                        let row = &flat_key[cur_focus];
                        if !row.disabled {
                            if multi {
                                let next_checked = row.sel_state != TreeSelState::Selected;
                                let event = cx
                                    .global_mut::<TreeStore>()
                                    .states
                                    .get_mut(&key)
                                    .unwrap()
                                    .selection
                                    .set_selected(&nodes_key, &row.path, next_checked);
                                announce(&changed_key, event, window, cx);
                                if let Some(cb) = &on_select_key {
                                    cb(row.path.clone(), window, cx);
                                }
                                if let Some(cb) = &on_select_flat_key {
                                    cb(cur_focus, next_checked, window, cx);
                                }
                            } else {
                                select_and_focus(cur_focus, window, cx);
                                if let Some(cb) = &on_invoke_key {
                                    cb(cur_focus, window, cx);
                                }
                            }
                        }
                        true
                    }
                    "enter" => {
                        let row = &flat_key[cur_focus];
                        if !row.disabled {
                            select_and_focus(cur_focus, window, cx);
                            if let Some(cb) = &on_invoke_key {
                                cb(cur_focus, window, cx);
                            }
                        }
                        true
                    }
                    _ => false,
                };

                if handled {
                    cx.stop_propagation();
                    window.refresh();
                }
            })
            .child(viewport);

        #[cfg(feature = "test-support")]
        {
            root = root.child(crate::anchor_bounds_tracker(key));
        }
        if scrollable {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-vbar").into()))
                    .horizontal(false)
                    .overlay(true)
                    .scroll_key(skey)
                    .scroll_handle(handle, extent, view_h),
            );
        }

        root
    }
}

pub fn tree_view(id: impl Into<ElementId>, nodes: Vec<TreeNode>) -> TreeView {
    TreeView::new(id, nodes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tree() -> Vec<TreeNode> {
        vec![
            TreeNode::new("Documents")
                .icon("Folder")
                .expanded(true)
                .children(vec![
                    TreeNode::new("Proposal.docx"),
                    TreeNode::new("Budget.xlsx"),
                ]),
            TreeNode::new("Pictures").expanded(false).children(vec![
                TreeNode::new("Vacation"),
                TreeNode::new("Screenshots"),
            ]),
            TreeNode::new("Music"),
        ]
    }

    #[test]
    fn flatten_and_visible_descendants_match_fluxent() {
        let roots = sample_tree();
        let mut flat = Vec::new();
        let mut prefix = Vec::new();
        flatten_nodes(&roots, None, &mut prefix, None, &mut flat);

        // Documents (0) -> Proposal.docx (1), Budget.xlsx (2), Pictures (3), Music (4)
        assert_eq!(flat.len(), 5);
        assert_eq!(flat[0].depth, 0);
        assert_eq!(flat[1].depth, 1);
        assert_eq!(flat[1].parent_flat, Some(0));
        assert_eq!(flat[2].parent_flat, Some(0));
        assert_eq!(flat[3].depth, 0);
        assert_eq!(visible_descendants(&flat, 0), 2);
        assert_eq!(visible_descendants(&flat, 3), 0);
    }

    #[test]
    fn hit_test_matches_fluxent_chevron_and_checkbox_zones() {
        // Depth 0 single: ix = 4, chevron = [4, 44)
        assert_eq!(hit_test_row_x(4.0, 0, true, false), TreeHitZone::Chevron);
        assert_eq!(hit_test_row_x(43.9, 0, true, false), TreeHitZone::Chevron);
        assert_eq!(hit_test_row_x(44.0, 0, true, false), TreeHitZone::Row);
        // Leaf has no chevron hit zone
        assert_eq!(hit_test_row_x(18.0, 0, false, false), TreeHitZone::Row);

        // Depth 1 single: ix = 20, chevron = [20, 60)
        assert_eq!(hit_test_row_x(19.9, 1, true, false), TreeHitZone::Row);
        assert_eq!(hit_test_row_x(20.0, 1, true, false), TreeHitZone::Chevron);
        assert_eq!(hit_test_row_x(59.9, 1, true, false), TreeHitZone::Chevron);

        // Depth 0 multi: ix = 4, checkbox = [14, 46), chevron = [46, 72)
        assert_eq!(hit_test_row_x(14.0, 0, true, true), TreeHitZone::Checkbox);
        assert_eq!(hit_test_row_x(45.9, 0, true, true), TreeHitZone::Checkbox);
        assert_eq!(hit_test_row_x(46.0, 0, true, true), TreeHitZone::Chevron);
        assert_eq!(hit_test_row_x(71.9, 0, true, true), TreeHitZone::Chevron);
        assert_eq!(hit_test_row_x(72.0, 0, true, true), TreeHitZone::Row);
    }

    #[test]
    fn multi_select_cascades_down_and_derives_partial_ancestors() {
        let roots = sample_tree();
        let mut states = HashMap::new();
        let mut prefix = Vec::new();
        derive_multi_states(&roots, &mut prefix, &mut states);

        // Selecting Documents selects all its children
        cascade_multi_state(&roots, &[0], true, &mut states);
        assert_eq!(states[&vec![0]], TreeSelState::Selected);
        assert_eq!(states[&vec![0, 0]], TreeSelState::Selected);
        assert_eq!(states[&vec![0, 1]], TreeSelState::Selected);

        // Unchecking one child turns Documents into Partial
        cascade_multi_state(&roots, &[0, 0], false, &mut states);
        assert_eq!(states[&vec![0]], TreeSelState::Partial);
        assert_eq!(states[&vec![0, 0]], TreeSelState::None);
        assert_eq!(states[&vec![0, 1]], TreeSelState::Selected);

        // Unchecking the second child turns Documents into None
        cascade_multi_state(&roots, &[0, 1], false, &mut states);
        assert_eq!(states[&vec![0]], TreeSelState::None);
    }
}
