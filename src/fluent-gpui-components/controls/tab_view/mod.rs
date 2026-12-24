mod transfer;
use crate::controls::callbacks::{ItemTemplate, RefGuard, UiEvent};
use std::collections::HashMap;
use std::rc::Rc;
pub use transfer::TabViewHandle;
use transfer::{DropPolicy, WindowRequest};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Corners, Edges, ElementId, FocusHandle,
    FontWeight, Global, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, RenderOnce,
    ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
    quad,
};

use crate::controls::interaction::{control_hover_press, focus_ring_overlay, measure_text_w};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, ease_out_cubic};
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
#[derive(Clone, Debug)]
pub struct TabRequest {
    pub index: usize,
    pub item: TabItem,
}
#[derive(Clone, Debug)]
pub struct TabDragEvent {
    pub source: TabRequest,
    pub destination: Option<usize>,
    pub position: gpui::Point<Pixels>,
    pub new_window_id: Option<gpui::WindowId>,
}
type TabDragCallback = Rc<dyn Fn(TabDragEvent, &mut Window, &mut App)>;
type MoveCallback = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;

// Exact WinUI 3 / `vendor/fluxent` TabView constants
// (`flux_control_draw.h:253-283`, `flux_tab_view.c:25-31`).
const TAB_STRIP_TOP_PAD: f32 = 8.0;
const TAB_MIN_H: f32 = 32.0;
const TAB_STRIP_H: f32 = TAB_STRIP_TOP_PAD + TAB_MIN_H; // 40.0
const TAB_MIN_W: f32 = 100.0;
const TAB_MAX_W: f32 = 240.0;
const TAB_CORNER: f32 = 8.0;
const TAB_FLARE: f32 = 4.0;
const TAB_PAD_L: f32 = 8.0;
const TAB_PAD_R: f32 = 4.0;
const TAB_PAD_R_NOCLOSE: f32 = 8.0;
const TAB_ICON: f32 = 16.0;
const TAB_ICON_GAP: f32 = 10.0;
const TAB_FONT: f32 = 12.0;
const TAB_CLOSE_W: f32 = 32.0;
const TAB_CLOSE_H: f32 = 24.0;
const TAB_CLOSE_MARGIN_L: f32 = 4.0;
const TAB_CLOSE_FONT: f32 = 12.0;
const TAB_ADD_W: f32 = 32.0;
const TAB_ADD_H: f32 = 24.0;
const TAB_ADD_PAD_L: f32 = 3.0;
const TAB_ADD_PAD_B: f32 = 3.0;
const TAB_SCROLL_W: f32 = 32.0;
const TAB_SCROLL_H: f32 = 24.0;
const TAB_SCROLL_FONT: f32 = 8.0;
const TAB_SCROLL_PAD_OUT: f32 = 8.0;
const TAB_SCROLL_PAD_IN: f32 = 3.0;
const TAB_SCROLL_PAD_B: f32 = 3.0;
const TAB_SCROLL_AMOUNT: f32 = 50.0;
const TAB_SEP_MARGIN_V: f32 = 8.0;
const TAB_COMPACT_W: f32 = TAB_PAD_L + TAB_ICON + TAB_PAD_R_NOCLOSE; // 32.0
const TAB_SCROLL_RESERVE: f32 = 2.0 * (TAB_SCROLL_W + TAB_SCROLL_PAD_OUT + TAB_SCROLL_PAD_IN);

const TAB_CLOSE_SECS: f64 = 0.166;
const TAB_WIDTH_ANIM_SECS: f64 = 0.250;
const TAB_SLIDE_SECS: f64 = 0.250;
const TAB_SCROLL_ANIM_SECS: f64 = 0.250;
const TAB_REPEAT_DELAY_SECS: f64 = 0.400;
const TAB_REPEAT_INTERVAL_SECS: f64 = 0.100;
const TAB_DRAG_THRESHOLD: f32 = 4.0;

/// Tab width mode matching `FluxTabWidthMode` (`flux_tab_view_data.h:33-38`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabWidthMode {
    #[default]
    Equal,
    SizeToContent,
    Compact,
}

/// Close button overlay visibility mode matching `FluxTabCloseOverlayMode` (`flux_tab_view_data.h:26-31`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabCloseOverlayMode {
    #[default]
    Auto,
    OnHover,
    Always,
}

/// Tab descriptor for `TabView`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabItem {
    pub key: Option<SharedString>,
    pub title: SharedString,
    pub icon: Option<SharedString>,
    pub closable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabViewItemTemplateSettings {
    pub icon_element: Option<SharedString>,
    pub show_close_button: bool,
}
impl TabItem {
    pub fn template_settings(&self) -> TabViewItemTemplateSettings {
        TabViewItemTemplateSettings {
            icon_element: self.icon.clone(),
            show_close_button: self.closable,
        }
    }
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            key: None,
            title: title.into(),
            icon: None,
            closable: true,
        }
    }

    /// Use a unique key for tabs that can move or have duplicate titles.
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }
}

#[derive(Clone, Debug)]
struct TabSlotAnim {
    key: Option<SharedString>,
    closable: bool,
    title: SharedString,
    icon: Option<SharedString>,
    measured_w: f32,
    cur_w: f32,
    disp_w: f32,
    w_from: f32,
    w_start: f64,
    w_anim: bool,
    closing: bool,
    close_dispatched: bool,
    close_w0: f32,
    close_start: f64,
    defer_width_update: bool,
    slide_x0: f32,
    slide_start: f64,
    sliding: bool,
}

impl TabSlotAnim {
    fn matches(&self, item: &TabItem) -> bool {
        self.key == item.key
            && self.closable == item.closable
            && self.title == item.title
            && self.icon == item.icon
    }
}

struct TabViewState {
    slots: Vec<TabSlotAnim>,
    strip_w: f32,
    layout_w: f32,
    pointer_in_strip: bool,
    width_update_pending: bool,
    width_update_deferred: bool,
    selected_last: Option<usize>,

    // Drag reorder state (`flux_tab_view.c:484-552`)
    drag_orig_idx: Option<usize>,
    drag_order: Vec<usize>,
    drag_active: bool,
    drag_press_x: f32,
    drag_press_y: f32,
    drag_dx: f32,

    // Overflow horizontal scroll state (`flux_tab_view.c:435-470, 687-711`)
    scroll_visible: bool,
    scroll_x: f32,
    scroll_from: f32,
    scroll_target: f32,
    scroll_start: f64,
    scroll_anim: bool,
    scroll_held: i32, // -1 dec, +1 inc, 0 none
    scroll_next: f64,

    // Keyboard focus state
    focused_idx: Option<usize>,
    keyboard_focus: bool,
    focus_handle: FocusHandle,
}

impl TabViewState {
    fn new(cx: &mut App) -> Self {
        Self {
            slots: Vec::new(),
            strip_w: 0.0,
            layout_w: -1.0,
            pointer_in_strip: false,
            width_update_pending: false,
            width_update_deferred: false,
            selected_last: None,
            drag_orig_idx: None,
            drag_order: Vec::new(),
            drag_active: false,
            drag_press_x: 0.0,
            drag_press_y: 0.,
            drag_dx: 0.0,
            scroll_visible: false,
            scroll_x: 0.0,
            scroll_from: 0.0,
            scroll_target: 0.0,
            scroll_start: 0.0,
            scroll_anim: false,
            scroll_held: 0,
            scroll_next: 0.0,
            focused_idx: None,
            keyboard_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }

    fn sync_slots(
        &mut self,
        tabs: &[TabItem],
        measured: &[f32],
        width_mode: TabWidthMode,
        selected: Option<usize>,
        add_visible: bool,
        now: f64,
        animate: bool,
    ) {
        let same = self.slots.len() == tabs.len()
            && self.slots.iter().zip(tabs).all(|(s, t)| s.matches(t));

        if same {
            for (s, &mw) in self.slots.iter_mut().zip(measured.iter()) {
                s.measured_w = mw;
            }
            if width_mode == TabWidthMode::Compact && self.selected_last != selected {
                self.recompute_widths(width_mode, selected, add_visible, now, animate);
            }
            self.selected_last = selected;
            return;
        }

        // Prefix match => single new tab appended (`tv_items_prefix` in `flux_tab_view.c:1155-1182`).
        let is_append = self.slots.len() + 1 == tabs.len()
            && self.slots.iter().zip(tabs).all(|(s, t)| s.matches(t));

        if is_append {
            let last_idx = tabs.len() - 1;
            let mw = measured[last_idx];
            self.slots.push(TabSlotAnim {
                key: tabs[last_idx].key.clone(),
                closable: tabs[last_idx].closable,
                title: tabs[last_idx].title.clone(),
                icon: tabs[last_idx].icon.clone(),
                measured_w: mw,
                cur_w: mw,
                disp_w: if animate && self.strip_w > 0.0 {
                    0.0
                } else {
                    mw
                },
                w_from: 0.0,
                w_start: now,
                w_anim: false,
                closing: false,
                close_dispatched: false,
                close_w0: 0.0,
                close_start: 0.0,
                defer_width_update: false,
                slide_x0: 0.0,
                slide_start: 0.0,
                sliding: false,
            });
            self.selected_last = selected;
            self.recompute_widths(width_mode, selected, add_visible, now, animate);
            self.scroll_into_view(last_idx, add_visible, now, animate);
            return;
        }

        // Single tab removed (typically right after our 166ms close animation finalized).
        let is_single_remove = self.slots.len() == tabs.len() + 1;
        if is_single_remove {
            if let Some(removed_pos) = self.slots.iter().position(|s| s.closing) {
                let mut matches = true;
                let mut j = 0;
                for (i, s) in self.slots.iter().enumerate() {
                    if i == removed_pos {
                        continue;
                    }
                    if !s.matches(&tabs[j]) {
                        matches = false;
                        break;
                    }
                    j += 1;
                }
                if matches {
                    let defer = self.slots[removed_pos].defer_width_update;
                    self.slots.remove(removed_pos);
                    for (s, &mw) in self.slots.iter_mut().zip(measured.iter()) {
                        s.measured_w = mw;
                    }
                    self.selected_last = selected;
                    if defer && self.pointer_in_strip {
                        self.width_update_pending = true;
                        self.width_update_deferred = true;
                    } else {
                        self.recompute_widths(width_mode, selected, add_visible, now, animate);
                    }
                    return;
                }
            }
        }

        // Reordering, insertion and renaming must not erase a close in flight.
        let focused = self
            .focused_idx
            .and_then(|i| self.slots.get(i))
            .and_then(|s| s.key.clone());
        self.focused_idx = match focused {
            Some(k) => tabs.iter().position(|t| t.key.as_ref() == Some(&k)),
            None => self.focused_idx.filter(|&i| i < tabs.len()),
        };
        let mut keyed = std::mem::take(&mut self.slots)
            .into_iter()
            .filter_map(|slot| Some((slot.key.clone()?, slot)))
            .collect::<HashMap<_, _>>();
        for (t, &mw) in tabs.iter().zip(measured.iter()) {
            if let Some(mut slot) = t.key.as_ref().and_then(|key| keyed.remove(key)) {
                slot.title = t.title.clone();
                slot.icon = t.icon.clone();
                slot.closable = t.closable;
                slot.measured_w = mw;
                self.slots.push(slot);
                continue;
            }
            self.slots.push(TabSlotAnim {
                key: t.key.clone(),
                closable: t.closable,
                title: t.title.clone(),
                icon: t.icon.clone(),
                measured_w: mw,
                cur_w: mw,
                disp_w: mw,
                w_from: mw,
                w_start: now,
                w_anim: false,
                closing: false,
                close_dispatched: false,
                close_w0: 0.0,
                close_start: 0.0,
                defer_width_update: false,
                slide_x0: 0.0,
                slide_start: 0.0,
                sliding: false,
            });
        }
        self.drag_orig_idx = None;
        self.drag_active = false;
        self.drag_order.clear();
        self.selected_last = selected;
        self.recompute_widths(width_mode, selected, add_visible, now, false);
    }

    fn avail_base(&self, add_visible: bool) -> f32 {
        if self.strip_w <= 0.0 {
            return -1.0;
        }
        let mut base = self.strip_w;
        if add_visible {
            base -= TAB_ADD_PAD_L + TAB_ADD_W;
        }
        base.max(0.0)
    }

    fn mode_width(
        width_mode: TabWidthMode,
        measured_w: f32,
        equal_w: f32,
        is_selected: bool,
    ) -> f32 {
        match width_mode {
            TabWidthMode::Equal => equal_w,
            TabWidthMode::Compact if !is_selected => TAB_COMPACT_W,
            _ => measured_w,
        }
    }

    fn recompute_widths(
        &mut self,
        width_mode: TabWidthMode,
        selected: Option<usize>,
        add_visible: bool,
        now: f64,
        animate: bool,
    ) {
        let n = self.slots.len();
        if n == 0 {
            self.scroll_visible = false;
            self.scroll_x = 0.0;
            return;
        }
        let base = self.avail_base(add_visible);
        if base <= 0.0 {
            return;
        }
        self.layout_w = base;
        let equal_base = (base / n as f32).clamp(TAB_MIN_W, TAB_MAX_W);
        let total_base: f32 = self
            .slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                Self::mode_width(width_mode, s.measured_w, equal_base, selected == Some(i))
            })
            .sum();
        let overflow = total_base > base + 0.5;
        let avail = (base - if overflow { TAB_SCROLL_RESERVE } else { 0.0 }).max(0.0);
        let equal_w = (avail / n as f32).clamp(TAB_MIN_W, TAB_MAX_W);

        let mut total = 0.0;
        for (i, s) in self.slots.iter_mut().enumerate() {
            if !s.closing {
                s.cur_w = Self::mode_width(width_mode, s.measured_w, equal_w, selected == Some(i));
                if !animate || (s.cur_w - s.disp_w).abs() < 0.5 {
                    s.disp_w = s.cur_w;
                    s.w_anim = false;
                } else {
                    s.w_from = s.disp_w;
                    s.w_start = now;
                    s.w_anim = true;
                }
            }
            total += s.cur_w;
        }

        self.scroll_visible = overflow;
        let max_x = (total - avail).max(0.0);
        self.scroll_x = self.scroll_x.clamp(0.0, max_x);
        if self.scroll_anim {
            self.scroll_target = self.scroll_target.clamp(0.0, max_x);
        }
    }

    fn scroll_to(&mut self, target: f32, add_visible: bool, now: f64, animate: bool) {
        let base = self.avail_base(add_visible);
        if base <= 0.0 {
            return;
        }
        let avail = (base
            - if self.scroll_visible {
                TAB_SCROLL_RESERVE
            } else {
                0.0
            })
        .max(0.0);
        let total: f32 = self.slots.iter().map(|s| s.cur_w).sum();
        let clamped = target.clamp(0.0, (total - avail).max(0.0));
        if !animate {
            self.scroll_x = clamped;
            self.scroll_target = clamped;
            self.scroll_anim = false;
            return;
        }
        self.scroll_from = self.scroll_x;
        self.scroll_target = clamped;
        self.scroll_start = now;
        self.scroll_anim = (self.scroll_target - self.scroll_from).abs() > 0.5;
        if !self.scroll_anim {
            self.scroll_x = clamped;
        }
    }

    fn scroll_into_view(&mut self, idx: usize, add_visible: bool, now: f64, animate: bool) {
        if !self.scroll_visible || idx >= self.slots.len() {
            return;
        }
        let base = self.avail_base(add_visible);
        if base <= 0.0 {
            return;
        }
        let avail = (base - TAB_SCROLL_RESERVE).max(0.0);
        let x0: f32 = self.slots[..idx].iter().map(|s| s.cur_w).sum();
        let x1 = x0 + self.slots[idx].cur_w;
        if x0 < self.scroll_x {
            self.scroll_to(x0, add_visible, now, animate);
        } else if x1 > self.scroll_x + avail {
            self.scroll_to(x1 - avail, add_visible, now, animate);
        }
    }

    fn tick(
        &mut self,
        now: f64,
        width_mode: TabWidthMode,
        selected: Option<usize>,
        add_visible: bool,
        animate: bool,
    ) -> (bool, Vec<usize>) {
        let mut active = false;
        let mut finalized_closes = Vec::new();

        // 1. Close width-collapse animations (`TAB_CLOSE_MS = 166ms`, `ease_out_cubic`)
        for (i, s) in self.slots.iter_mut().enumerate() {
            if !s.closing {
                continue;
            }
            let t = if animate && TAB_CLOSE_SECS > 0.0 {
                ((now - s.close_start) / TAB_CLOSE_SECS) as f32
            } else {
                1.0
            };
            if t >= 1.0 {
                s.disp_w = 0.0;
                s.cur_w = 0.0;
                if !s.close_dispatched {
                    s.close_dispatched = true;
                    finalized_closes.push(i);
                }
            } else {
                s.disp_w = s.close_w0 * (1.0 - ease_out_cubic(t));
                s.cur_w = s.disp_w;
                active = true;
            }
        }

        // 2. Pending / deferred width update (`tv_tick_pending_widths`)
        if self.strip_w > 0.0 {
            let base = self.avail_base(add_visible);
            if (base - self.layout_w).abs() > 0.5 {
                self.recompute_widths(width_mode, selected, add_visible, now, false);
            }
        }
        if self.width_update_pending {
            if self.width_update_deferred && self.pointer_in_strip {
                // Keep waiting until pointer leaves strip
            } else {
                self.recompute_widths(width_mode, selected, add_visible, now, animate);
                self.width_update_pending = false;
                self.width_update_deferred = false;
            }
        }

        // 3. Width transition animations (`TAB_WIDTH_ANIM_MS = 250ms`, `ease_out_cubic`)
        for s in &mut self.slots {
            if s.closing || !s.w_anim {
                continue;
            }
            let t = ((now - s.w_start) / TAB_WIDTH_ANIM_SECS) as f32;
            if t >= 1.0 {
                s.disp_w = s.cur_w;
                s.w_anim = false;
            } else {
                s.disp_w = s.w_from + (s.cur_w - s.w_from) * ease_out_cubic(t);
                active = true;
            }
        }

        // 4. Neighbor reorder slide animations (`TAB_SLIDE_MS = 250ms`, `ease_out_cubic`)
        for (i, s) in self.slots.iter_mut().enumerate() {
            if !s.sliding {
                continue;
            }
            let t = ((now - s.slide_start) / TAB_SLIDE_SECS) as f32;
            if t >= 1.0 || self.drag_orig_idx == Some(i) {
                s.sliding = false;
            } else {
                active = true;
            }
        }

        // 5. Smooth horizontal scroll animation (`TAB_SCROLL_ANIM_MS = 250ms`, `ease_out_cubic`)
        if self.scroll_anim {
            let t = ((now - self.scroll_start) / TAB_SCROLL_ANIM_SECS) as f32;
            if t >= 1.0 {
                self.scroll_x = self.scroll_target;
                self.scroll_anim = false;
            } else {
                self.scroll_x =
                    self.scroll_from + (self.scroll_target - self.scroll_from) * ease_out_cubic(t);
                active = true;
            }
        }

        // 6. Held scroll button repeat (`400ms` delay + `100ms` interval)
        if self.scroll_held != 0 {
            if now >= self.scroll_next {
                let target = (if self.scroll_anim {
                    self.scroll_target
                } else {
                    self.scroll_x
                }) + self.scroll_held as f32 * TAB_SCROLL_AMOUNT;
                self.scroll_to(target, add_visible, now, animate);
                self.scroll_next = now + TAB_REPEAT_INTERVAL_SECS;
            }
            active = true;
        }

        (active, finalized_closes)
    }

    fn begin_close(&mut self, idx: usize, pointer_close: bool, now: f64, animate: bool) -> bool {
        if idx >= self.slots.len() || !self.slots[idx].closable || self.slots[idx].closing {
            return false;
        }
        let is_last = idx + 1 == self.slots.len();
        let s = &mut self.slots[idx];
        s.w_anim = false;
        s.close_w0 = s.disp_w.max(1.0);
        s.close_start = now;
        s.closing = true;
        s.close_dispatched = false;
        s.defer_width_update = pointer_close && !is_last && self.pointer_in_strip;
        if !animate {
            s.disp_w = 0.0;
        }
        true
    }
}

#[derive(Default)]
struct TabViewStore {
    states: HashMap<u64, TabViewState>,
}

impl Global for TabViewStore {}

impl TabViewStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut TabViewState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = TabViewState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Exact port of `xtk_tab_selected_path` (`vendor/fluxent/src/render/flux_dl_replay.c:513-554`):
/// Draws the WinUI 3 selected tab silhouette with `8px` top corners and `4px` bottom outward flares
/// (`solid_background_tertiary` fill + clipped `1px` `card_stroke_default` top/side outline).
fn paint_selected_tab_chrome(
    bounds: Bounds<Pixels>,
    fill: Hsla,
    stroke: Hsla,
    window: &mut Window,
) {
    let x0 = f32::from(bounds.origin.x);
    let y0 = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let x1 = x0 + w;
    let y1 = y0 + h;
    if w < 2.0 * TAB_CORNER || h < TAB_CORNER + TAB_FLARE {
        return;
    }

    const K: f32 = 0.552_284_8;
    let f = TAB_FLARE;
    let c = TAB_CORNER;

    let mut pb = PathBuilder::fill();
    pb.move_to(point(px(x0 - f), px(y1)));
    // Bottom-left outward flare (counter-clockwise arc from (x0 - f, y1) to (x0, y1 - f))
    pb.cubic_bezier_to(
        point(px(x0), px(y1 - f)),
        point(px(x0 - f + K * f), px(y1)),
        point(px(x0), px(y1 - f + K * f)),
    );
    pb.line_to(point(px(x0), px(y0 + c)));
    // Top-left corner
    pb.cubic_bezier_to(
        point(px(x0 + c), px(y0)),
        point(px(x0), px(y0 + c - K * c)),
        point(px(x0 + c - K * c), px(y0)),
    );
    pb.line_to(point(px(x1 - c), px(y0)));
    // Top-right corner
    pb.cubic_bezier_to(
        point(px(x1), px(y0 + c)),
        point(px(x1 - c + K * c), px(y0)),
        point(px(x1), px(y0 + c - K * c)),
    );
    pb.line_to(point(px(x1), px(y1 - f)));
    // Bottom-right outward flare (counter-clockwise arc from (x1, y1 - f) to (x1 + f, y1))
    pb.cubic_bezier_to(
        point(px(x1 + f), px(y1)),
        point(px(x1), px(y1 - f + K * f)),
        point(px(x1 + f - K * f), px(y1)),
    );
    pb.close();

    if let Ok(path) = pb.build() {
        window.paint_path(path, fill);
    }

    // Clipped top/left/right 1px outline matching `tab_rec_selected_outline`
    // (`flux_tab_view_record.c:86-92`).
    let clip = Bounds::from_corners(
        point(px(x0 - 1.0), px(y0)),
        point(px(x1 + 1.0), px(y1 - TAB_FLARE)),
    );
    window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
        let r = TAB_CORNER - 0.5;
        let sx0 = x0 - 0.5;
        let sx1 = x1 + 0.5;
        let sy0 = y0 + 0.5;
        let sy1 = y1 - TAB_FLARE + 1.0;
        let mut spb = PathBuilder::stroke(px(1.0));
        spb.move_to(point(px(sx0), px(sy1)));
        spb.line_to(point(px(sx0), px(sy0 + r)));
        spb.cubic_bezier_to(
            point(px(sx0 + r), px(sy0)),
            point(px(sx0), px(sy0 + r - K * r)),
            point(px(sx0 + r - K * r), px(sy0)),
        );
        spb.line_to(point(px(sx1 - r), px(sy0)));
        spb.cubic_bezier_to(
            point(px(sx1), px(sy0 + r)),
            point(px(sx1 - r + K * r), px(sy0)),
            point(px(sx1), px(sy0 + r - K * r)),
        );
        spb.line_to(point(px(sx1), px(sy1)));
        if let Ok(path) = spb.build() {
            window.paint_path(path, stroke);
        }
    });
}

/// WinUI 3 `TabView` ported 1:1 from `vendor/fluxent/src/controls/behavior/flux_tab_view.c`,
/// `flux_tab_view_record.c`, and `flux_dl_replay.c`:
/// - `40px` transparent tab strip + `32px` tabs + `solid_background_tertiary` content area with `1px` seam
/// - Exact WinUI 3 selected tab silhouette with `8px` top corners and `4px` outward bottom flares
/// - `166ms` OutCubic close collapse animation with `defer_width_update` while pointer remains in strip
/// - `250ms` OutCubic width transitions on tab add / remove / compact select
/// - Native drag-to-reorder with `250ms` OutCubic neighbor slide animation (`on_move`)
/// - Automatic overflow scroll buttons (`<` / `>`) with `400ms` repeat delay + `100ms` interval + `250ms` smooth scroll
/// - Middle-click close, `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+F4`, `Left` / `Right` / `Home` / `End`
#[derive(IntoElement)]
pub struct TabView {
    handle: Option<TabViewHandle>,
    drop_policy: DropPolicy,
    window_request: Option<WindowRequest>,
    enabled: bool,
    close_request: Option<crate::controls::closing::Closing<TabRequest>>,
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    template: Option<ItemTemplate<TabItem>>,
    add_command: Option<crate::FluentCommand>,
    changed: Option<crate::controls::selection::SelectionHandler>,
    items_changed: Option<UiEvent<Vec<TabItem>>>,
    can_drag: bool,
    can_tear_out: bool,
    drag_start: Option<RefGuard<TabRequest>>,
    drag_completed: Option<TabDragCallback>,
    outside: Option<TabDragCallback>,
    tear_out: Option<TabDragCallback>,
    id: ElementId,
    tabs: Vec<TabItem>,
    selected: usize,
    can_add: bool,
    reorderable: bool,
    width_mode: TabWidthMode,
    close_overlay: TabCloseOverlayMode,
    height: Option<f32>,
    content: Option<AnyElement>,
    on_select: Option<IndexCallback>,
    on_close: Option<IndexCallback>,
    on_add: Option<ClickCallback>,
    on_move: Option<MoveCallback>,
}

impl TabView {
    pub fn new(id: impl Into<ElementId>, tabs: Vec<TabItem>, selected: usize) -> Self {
        Self {
            id: id.into(),
            enabled: true,
            handle: None,
            drop_policy: DropPolicy {
                allow: true,
                ..Default::default()
            },
            window_request: None,
            tabs,
            selected,
            close_request: None,
            header: None,
            footer: None,
            template: None,
            add_command: None,
            changed: None,
            items_changed: None,
            can_drag: false,
            can_tear_out: false,
            drag_start: None,
            drag_completed: None,
            outside: None,
            tear_out: None,
            can_add: true,
            reorderable: true,
            width_mode: TabWidthMode::Equal,
            close_overlay: TabCloseOverlayMode::Auto,
            height: None,
            content: None,
            on_select: None,
            on_close: None,
            on_add: None,
            on_move: None,
        }
    }

    pub fn handle(mut self, handle: TabViewHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn allow_drop_tabs(mut self, allow: bool) -> Self {
        self.drop_policy.allow = allow;
        self
    }
    pub fn on_tab_tear_out_window_requested(
        mut self,
        f: impl Fn(&TabDragEvent, &mut Window, &mut App) -> Option<gpui::WindowId> + 'static,
    ) -> Self {
        self.window_request = Some(Rc::new(f));
        self
    }
    pub fn on_tab_strip_drag_over(
        mut self,
        f: impl Fn(&TabDragEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.drop_policy.drag_over = Some(Rc::new(f));
        self
    }
    pub fn on_tab_strip_drop(
        mut self,
        f: impl Fn(TabDragEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drop_policy.strip_drop = Some(Rc::new(f));
        self
    }
    pub fn on_external_torn_out_tabs_dropping(
        mut self,
        f: impl Fn(&TabDragEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.drop_policy.dropping = Some(Rc::new(f));
        self
    }
    pub fn on_external_torn_out_tabs_dropped(
        mut self,
        f: impl Fn(TabDragEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drop_policy.dropped = Some(Rc::new(f));
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn on_tab_close_requested(
        mut self,
        f: impl Fn(&crate::CloseRequest<TabRequest>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.close_request = Some(Rc::new(f));
        self
    }
    pub fn tab_strip_header(mut self, el: impl IntoElement) -> Self {
        self.header = Some(el.into_any_element());
        self
    }
    pub fn tab_strip_footer(mut self, el: impl IntoElement) -> Self {
        self.footer = Some(el.into_any_element());
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &TabItem) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, t| f(i, t).into_any_element()));
        self
    }
    pub fn selected_key(mut self, key: &str) -> Self {
        self.selected = self
            .tabs
            .iter()
            .position(|t| t.key.as_deref() == Some(key))
            .unwrap_or(usize::MAX);
        self
    }
    pub fn add_tab_button_command(mut self, c: crate::FluentCommand) -> Self {
        self.add_command = Some(c);
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn on_tab_items_changed(
        mut self,
        f: impl Fn(Vec<TabItem>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.items_changed = Some(Rc::new(f));
        self
    }
    pub fn can_drag_tabs(mut self, v: bool) -> Self {
        self.can_drag = v;
        self
    }
    pub fn can_tear_out_tabs(mut self, v: bool) -> Self {
        self.can_tear_out = v;
        self
    }
    /// Return false to cancel before any reordering occurs.
    pub fn on_tab_drag_starting(
        mut self,
        f: impl Fn(&TabRequest, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.drag_start = Some(Rc::new(f));
        self
    }
    pub fn on_tab_drag_completed(
        mut self,
        f: impl Fn(TabDragEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drag_completed = Some(Rc::new(f));
        self
    }
    pub fn on_tab_dropped_outside(
        mut self,
        f: impl Fn(TabDragEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.outside = Some(Rc::new(f));
        self
    }
    /// The host owns its windows and decides whether to transfer the tab.
    pub fn on_tear_out_requested(
        mut self,
        f: impl Fn(TabDragEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.tear_out = Some(Rc::new(f));
        self
    }
    pub fn can_add(mut self, can_add: bool) -> Self {
        self.can_add = can_add;
        self
    }

    pub fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
        self
    }

    pub fn width_mode(mut self, mode: TabWidthMode) -> Self {
        self.width_mode = mode;
        self
    }

    pub fn close_overlay(mut self, mode: TabCloseOverlayMode) -> Self {
        self.close_overlay = mode;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.content = Some(el.into_any_element());
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_close(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn on_add(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_add = Some(Rc::new(f));
        self
    }

    pub fn on_move(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.reorderable = true;
        self.on_move = Some(Rc::new(f));
        self
    }
}

/// Exact port of `tv_measure_width` (`flux_tab_view.c:181-192`).
fn measure_tab_width(window: &Window, tab: &TabItem) -> f32 {
    let mut w = TAB_PAD_L
        + if tab.closable {
            TAB_CLOSE_MARGIN_L + TAB_CLOSE_W + TAB_PAD_R
        } else {
            TAB_PAD_R_NOCLOSE
        };
    if tab.icon.is_some() {
        w += TAB_ICON + TAB_ICON_GAP;
    }
    if !tab.title.is_empty() {
        w += measure_text_w(window, tab.title.as_ref(), TAB_FONT, FontWeight::SEMIBOLD);
    }
    w.clamp(TAB_MIN_W, TAB_MAX_W)
}

impl RenderOnce for TabView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = format!(
            "{}-{}",
            window.window_handle().window_id().as_u64(),
            self.id
        );
        let key = anim_key(&ElementId::Name(id_str.clone().into()));
        window.use_keyed_state(("tab-mount", key), cx, |_, cx| {
            cx.on_release(move |_, cx| {
                if cx.has_global::<TabViewStore>() {
                    cx.global_mut::<TabViewStore>().states.remove(&key);
                }
            })
            .detach();
        });
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let tab_count = self.tabs.len();
        let selected = if tab_count > 0 && self.selected < tab_count {
            Some(self.selected)
        } else {
            None
        };
        let prior = window.use_keyed_state(("tab-props", key), cx, |_, _| {
            std::cell::RefCell::new((selected, self.tabs.clone()))
        });
        let (old_index, old_tabs) = prior.read(cx).replace((selected, self.tabs.clone()));
        if old_index != selected
            && let Some(cb) = self.changed
        {
            let event = crate::SelectionChanged::between(old_index, selected);
            window.defer(cx, move |w, cx| cb(event, w, cx));
        }
        if old_tabs != self.tabs
            && let Some(cb) = self.items_changed
        {
            let items = self.tabs.clone();
            window.defer(cx, move |w, cx| cb(items, w, cx));
        }
        let items = Rc::new(self.tabs.clone());
        let tab_items = items.clone();
        let target = self.handle.unwrap_or_default();
        let mut policy = self.drop_policy;
        policy.allow &= self.enabled;
        target.mount(key, items.clone(), selected, policy.clone(), window);
        let gates: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let id = if let Some(k) = &t.key {
                    format!("{id_str}-close-key-{k}")
                } else {
                    format!("{id_str}-close-{i}-{}", t.title)
                };
                window
                    .use_keyed_state(ElementId::Name(id.into()), cx, |_, _| {
                        crate::controls::closing::CloseGate::default()
                    })
                    .read(cx)
                    .clone()
            })
            .collect();
        let request = Rc::new(
            move |index: usize, pointer: bool, w: &mut Window, cx: &mut App| {
                let Some(item) = tab_items.get(index).filter(|t| t.closable).cloned() else {
                    return;
                };
                let expected = item.clone();
                gates[index].request(
                    TabRequest { index, item },
                    &self.close_request,
                    w,
                    cx,
                    move |w, cx| {
                        let now = FluentAnimator::global(cx).now();
                        let animate = FluentAnimator::global(cx).animations_enabled();
                        let started = TabViewStore::with_state(key, cx, |st| {
                            let current = if let Some(k) = &expected.key {
                                st.slots.iter().position(|s| s.key.as_ref() == Some(k))
                            } else {
                                st.slots
                                    .get(index)
                                    .filter(|s| {
                                        s.title == expected.title && s.icon == expected.icon
                                    })
                                    .map(|_| index)
                            };
                            current.is_some_and(|i| st.begin_close(i, pointer, now, animate))
                        });
                        if started {
                            FluentAnimator::schedule_frame(w, cx);
                            w.refresh();
                        }
                        started
                    },
                );
            },
        );
        let add_visible = self.can_add;
        let width_mode = self.width_mode;
        let close_overlay = self.close_overlay;
        let reorderable = self.reorderable;

        let measured: Vec<f32> = self
            .tabs
            .iter()
            .map(|t| measure_tab_width(window, t))
            .collect();

        let (
            anim_active,
            finalized_closes,
            visual_order,
            disp_widths,
            slide_offsets,
            closing_flags,
            drag_orig,
            drag_active,
            _drag_dx,
            scroll_visible,
            scroll_x,
            can_scroll_dec,
            can_scroll_inc,
            focused_idx,
            keyboard_focus,
            focus_handle,
        ) = TabViewStore::with_state(key, cx, |st| {
            st.sync_slots(
                &self.tabs,
                &measured,
                width_mode,
                selected,
                add_visible,
                now,
                animate,
            );
            if !self.enabled {
                st.keyboard_focus = false;
                st.drag_active = false;
                st.drag_orig_idx = None;
                st.drag_order.clear();
                st.scroll_held = 0;
            }
            let (active, closes) = st.tick(now, width_mode, selected, add_visible, animate);

            let order: Vec<usize> = if st.drag_active && st.drag_order.len() == st.slots.len() {
                st.drag_order.clone()
            } else {
                (0..st.slots.len()).collect()
            };
            let widths: Vec<f32> = st.slots.iter().map(|s| s.disp_w).collect();
            let slides: Vec<f32> = st
                .slots
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    if st.drag_orig_idx == Some(i) && st.drag_active {
                        st.drag_dx
                    } else if s.sliding {
                        let t = ((now - s.slide_start) / TAB_SLIDE_SECS).clamp(0.0, 1.0) as f32;
                        s.slide_x0 * (1.0 - ease_out_cubic(t))
                    } else {
                        0.0
                    }
                })
                .collect();
            let closings: Vec<bool> = st.slots.iter().map(|s| s.closing).collect();

            let base = st.avail_base(add_visible).max(0.0);
            let avail = (base
                - if st.scroll_visible {
                    TAB_SCROLL_RESERVE
                } else {
                    0.0
                })
            .max(0.0);
            let total: f32 = st.slots.iter().map(|s| s.cur_w).sum();
            let max_x = (total - avail).max(0.0);
            let at = if st.scroll_anim {
                st.scroll_target
            } else {
                st.scroll_x
            };

            (
                active,
                closes,
                order,
                widths,
                slides,
                closings,
                st.drag_orig_idx,
                st.drag_active,
                st.drag_dx,
                st.scroll_visible,
                st.scroll_x,
                at > 0.1,
                at < max_x - 0.1,
                st.focused_idx,
                st.keyboard_focus,
                st.focus_handle.clone(),
            )
        });

        // Dispatch any close callbacks whose 166ms collapse animation just finished.
        if !finalized_closes.is_empty() {
            if let Some(cb) = self.on_close.clone() {
                // Close in descending index order so indices remain valid if multiple finish same frame.
                let mut indices = finalized_closes;
                indices.sort_unstable_by(|a, b| b.cmp(a));
                window.defer(cx, move |window, cx| {
                    for idx in indices {
                        cb(idx, window, cx);
                    }
                });
            }
        }

        if anim_active {
            FluentAnimator::schedule_frame(window, cx);
        }

        let is_focused = focus_handle.is_focused(window);
        let show_focus = self.enabled && is_focused && keyboard_focus;

        let content_bg = colors.solid_background_tertiary;
        let seam_color = colors.card_stroke_default;
        let divider_color = colors.divider_stroke_default;
        let hover_tab_bg = colors.layer_on_mica_alt_secondary;
        let press_tab_bg = colors.layer_on_mica_alt_default;
        let subtle_hover = colors.subtle_fill_secondary;
        let subtle_press = colors.subtle_fill_tertiary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let text_tertiary = colors.text_tertiary;
        let text_disabled = colors.text_disabled;
        let focus_outer = colors.focus_stroke_outer;
        let focus_inner = colors.focus_stroke_inner;

        // Precompute hovered/pressed flags for every tab so separators know neighbor hot state.
        let mut tab_hovered = vec![false; tab_count];
        let mut tab_pressed = vec![false; tab_count];
        for i in 0..tab_count {
            let tid = ElementId::Name(format!("{id_str}-tab-{i}").into());
            let tkey = anim_key(&tid);
            let cid = ElementId::Name(format!("{id_str}-cls-{i}").into());
            let ckey = anim_key(&cid);
            let (th, tp) = control_hover_press(tkey, cx);
            let (ch, _) = control_hover_press(ckey, cx);
            tab_hovered[i] = th || ch;
            tab_pressed[i] = tp;
        }

        // Compute visual x positions for each tab in `visual_order`.
        let mut tab_x_positions = vec![0.0f32; visual_order.len()];
        let mut accum_x = 0.0f32;
        for (pos, &orig_idx) in visual_order.iter().enumerate() {
            tab_x_positions[pos] = accum_x;
            accum_x += disp_widths.get(orig_idx).copied().unwrap_or(0.0);
        }
        let total_disp_w = accum_x;

        // Build tab elements in z-order: unselected normal first, then selected, then dragged on top.
        let mut tab_elements: Vec<(u8, AnyElement)> = Vec::with_capacity(visual_order.len());

        for (pos, &orig_idx) in visual_order.iter().enumerate() {
            let tab = &self.tabs[orig_idx];
            let is_sel = selected == Some(orig_idx);
            let is_closing = closing_flags.get(orig_idx).copied().unwrap_or(false);
            let is_dragged = drag_active && drag_orig == Some(orig_idx);
            let w = disp_widths.get(orig_idx).copied().unwrap_or(0.0);
            if w <= 0.5 {
                continue;
            }
            let x = tab_x_positions[pos] - scroll_x + slide_offsets[orig_idx];
            let hovered = tab_hovered[orig_idx];
            let pressed = tab_pressed[orig_idx];

            // Separator shown between two adjacent inactive, non-hovered, non-dragged tabs.
            let next_orig = visual_order.get(pos + 1).copied();
            let next_hot = next_orig
                .map(|ni| {
                    selected == Some(ni)
                        || tab_hovered[ni]
                        || tab_pressed[ni]
                        || (drag_active && drag_orig == Some(ni))
                })
                .unwrap_or(false);
            let show_sep =
                !is_sel && !hovered && !pressed && !is_dragged && !next_hot && !is_closing;

            // Exact `tab_item_fg` (`flux_tab_view_record.c:160-166`)
            let fg = if pressed && !is_sel {
                text_tertiary
            } else if !is_sel && !hovered && !pressed {
                text_secondary
            } else {
                text_primary
            };

            let show_close = tab.closable
                && !is_closing
                && match close_overlay {
                    TabCloseOverlayMode::OnHover => is_sel || hovered || pressed,
                    TabCloseOverlayMode::Auto | TabCloseOverlayMode::Always => true,
                };

            let tab_id = ElementId::Name(format!("{id_str}-tab-{orig_idx}").into());
            let tab_key = anim_key(&tab_id);
            let close_id = ElementId::Name(format!("{id_str}-cls-{orig_idx}").into());
            let close_key = anim_key(&close_id);

            let mut item = div()
                .id(tab_id)
                .absolute()
                .left(px(x))
                .bottom_0()
                .w(px(w))
                .h(px(TAB_MIN_H))
                .flex()
                .items_center();

            // Background chrome: selected draws exact outward-flared path; unselected draws rounded-top hover/press.
            if is_sel {
                item = item.child(
                    div().absolute().inset_0().child(
                        canvas(
                            |_bounds: Bounds<Pixels>, _w, _cx| (),
                            move |bounds, _, window, _cx| {
                                paint_selected_tab_chrome(bounds, content_bg, seam_color, window);
                            },
                        )
                        .size_full(),
                    ),
                );
            } else if pressed {
                item = item.rounded_t(px(TAB_CORNER)).bg(press_tab_bg);
            } else if hovered {
                item = item.rounded_t(px(TAB_CORNER)).bg(hover_tab_bg);
            }

            // Icon + label clipped strictly to available inner text region (`tab_rec_icon_label`).
            let right_reserve = if tab.closable {
                TAB_CLOSE_MARGIN_L + TAB_CLOSE_W + TAB_PAD_R
            } else {
                TAB_PAD_R_NOCLOSE
            };
            let mut body = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(TAB_PAD_L))
                .pr(px(right_reserve))
                .flex()
                .items_center()
                .overflow_hidden();

            if let Some(icon) = &tab.icon {
                body = body.child(
                    div()
                        .mr(px(TAB_ICON_GAP))
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .child(font_icon(icon.clone()).size(TAB_ICON).color(fg)),
                );
            }
            if let Some(template) = &self.template {
                body = body.child(template(orig_idx, tab));
            } else if !tab.title.is_empty() && w > TAB_COMPACT_W + 4.0 {
                body = body.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(TAB_FONT))
                        .font_weight(if is_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(fg)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(tab.title.clone()),
                );
            }
            item = item.child(body);

            // Right-side 16px separator (`tab_item_separator`).
            if show_sep {
                item = item.child(
                    div()
                        .absolute()
                        .right_0()
                        .top(px(TAB_SEP_MARGIN_V))
                        .bottom(px(TAB_SEP_MARGIN_V))
                        .w(px(1.0))
                        .bg(divider_color),
                );
            }

            // Close button (`32x24`, `pad_r = 4`, `Close` 12px).
            if show_close {
                let (c_hovered, c_pressed) = control_hover_press(close_key, cx);
                let c_bg = if c_pressed {
                    subtle_press
                } else if c_hovered {
                    subtle_hover
                } else {
                    gpui::transparent_black()
                };
                let c_fg = if c_pressed {
                    text_secondary
                } else {
                    text_primary
                };

                let request_close = request.clone();
                let close_btn = div()
                    .id(close_id)
                    .absolute()
                    .right(px(TAB_PAD_R))
                    .top(px((TAB_MIN_H - TAB_CLOSE_H) * 0.5))
                    .w(px(TAB_CLOSE_W))
                    .h(px(TAB_CLOSE_H))
                    .rounded(px(metrics::CORNER_RADIUS))
                    .bg(c_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(font_icon("Close").size(TAB_CLOSE_FONT).color(c_fg))
                    .on_hover(move |&h, window, cx| {
                        FluentAnimator::set_hovered(close_key, h, window, cx);
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        FluentAnimator::set_pressed(close_key, true, window, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                        FluentAnimator::set_pressed(close_key, false, window, cx);
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        request_close(orig_idx, true, window, cx);
                    });
                item = item.child(close_btn);
            }

            // Keyboard focus ring on active focused tab.
            if show_focus && focused_idx.or(selected) == Some(orig_idx) {
                item = item.child(focus_ring_overlay(
                    TAB_CORNER,
                    0.0,
                    focus_outer,
                    focus_inner,
                ));
            }

            // Tab pointer interactions: hover, left-down (drag start), middle-click close, left-click select.
            let fh = focus_handle.clone();
            let on_sel = self.on_select.clone();
            let closable = tab.closable;
            let middle = request.clone();
            item = item
                .on_hover(move |&h, window, cx| {
                    FluentAnimator::set_hovered(tab_key, h, window, cx);
                })
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                    FluentAnimator::set_pressed(tab_key, true, window, cx);
                    let x_pos = f32::from(ev.position.x);
                    TabViewStore::with_state(key, cx, |st| {
                        st.keyboard_focus = false;
                        st.focused_idx = Some(orig_idx);
                        if (reorderable || self.can_drag || self.can_tear_out)
                            && !st.slots.get(orig_idx).is_some_and(|s| s.closing)
                        {
                            st.drag_orig_idx = Some(orig_idx);
                            st.drag_order = (0..st.slots.len()).collect();
                            st.drag_active = false;
                            st.drag_press_x = x_pos;
                            st.drag_press_y = f32::from(ev.position.y);
                            st.drag_dx = 0.0;
                        }
                    });
                    window.focus(&fh, cx);
                })
                .on_mouse_down(
                    MouseButton::Middle,
                    move |_: &MouseDownEvent, window, cx| {
                        if !closable {
                            return;
                        }
                        cx.stop_propagation();
                        middle(orig_idx, true, window, cx);
                    },
                )
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    FluentAnimator::set_pressed(tab_key, false, window, cx);
                })
                .on_click(move |_, window, cx| {
                    let was_dragged = TabViewStore::with_state(key, cx, |st| st.drag_active);
                    if !was_dragged && !is_closing {
                        if let Some(cb) = &on_sel {
                            cb(orig_idx, window, cx);
                        }
                    }
                });

            let z_rank = if is_dragged {
                2
            } else if is_sel {
                1
            } else {
                0
            };
            tab_elements.push((z_rank, item.into_any_element()));
        }

        tab_elements.sort_by_key(|(z, _)| *z);

        // Tabs host viewport (`tabs_host`): clips overflowing tabs and lets non-overflowing selected flares show.
        let mut tabs_host = div()
            .id(ElementId::Name(format!("{id_str}-tabs-host").into()))
            .relative()
            .h(px(TAB_MIN_H))
            .flex_shrink_0();

        if scroll_visible {
            tabs_host = tabs_host.flex_1().min_w_0().overflow_hidden().on_scroll(
                move |ev: &ScrollEvent, window, cx| {
                    let delta = ev.delta.pixel_delta(px(20.0));
                    let raw = if f32::from(delta.x).abs() > 0.1 {
                        -f32::from(delta.x)
                    } else {
                        -f32::from(delta.y)
                    };
                    let now = FluentAnimator::global(cx).now();
                    let anim_on = FluentAnimator::global(cx).animations_enabled();
                    TabViewStore::with_state(key, cx, |st| {
                        let base_x = if st.scroll_anim {
                            st.scroll_target
                        } else {
                            st.scroll_x
                        };
                        st.scroll_to(base_x + raw, add_visible, now, anim_on);
                    });
                    FluentAnimator::schedule_frame(window, cx);
                },
            );
        } else {
            tabs_host = tabs_host.w(px(total_disp_w));
        }

        for (_, el) in tab_elements {
            tabs_host = tabs_host.child(el);
        }

        // Scroll dec / inc buttons (`32x24`, `CaretSolidLeft` / `CaretSolidRight` 8px)
        let make_scroll_btn = |dir: i32, enabled: bool, pad_l: f32, pad_r: f32| {
            let btn_id = ElementId::Name(
                format!("{id_str}-scroll-{}", if dir < 0 { "dec" } else { "inc" }).into(),
            );
            let btn_key = anim_key(&btn_id);
            let (h, p) = control_hover_press(btn_key, cx);
            let bg = if !enabled {
                gpui::transparent_black()
            } else if p {
                subtle_press
            } else if h {
                subtle_hover
            } else {
                gpui::transparent_black()
            };
            let fg = if !enabled {
                text_disabled
            } else {
                text_secondary
            };
            let glyph = if dir < 0 {
                "CaretSolidLeft"
            } else {
                "CaretSolidRight"
            };

            let mut btn = div()
                .id(btn_id)
                .ml(px(pad_l))
                .mr(px(pad_r))
                .mb(px(TAB_SCROLL_PAD_B))
                .w(px(TAB_SCROLL_W))
                .h(px(TAB_SCROLL_H))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(bg)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(font_icon(glyph).size(TAB_SCROLL_FONT).color(fg));

            if enabled {
                btn = btn
                    .on_hover(move |&hov, window, cx| {
                        FluentAnimator::set_hovered(btn_key, hov, window, cx);
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                        FluentAnimator::set_pressed(btn_key, true, window, cx);
                        let now = FluentAnimator::global(cx).now();
                        let anim_on = FluentAnimator::global(cx).animations_enabled();
                        TabViewStore::with_state(key, cx, |st| {
                            let base_x = if st.scroll_anim {
                                st.scroll_target
                            } else {
                                st.scroll_x
                            };
                            st.scroll_to(
                                base_x + dir as f32 * TAB_SCROLL_AMOUNT,
                                add_visible,
                                now,
                                anim_on,
                            );
                            st.scroll_held = dir;
                            st.scroll_next = now + TAB_REPEAT_DELAY_SECS;
                        });
                        FluentAnimator::schedule_frame(window, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                        FluentAnimator::set_pressed(btn_key, false, window, cx);
                        TabViewStore::with_state(key, cx, |st| {
                            st.scroll_held = 0;
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                        FluentAnimator::set_pressed(btn_key, false, window, cx);
                        TabViewStore::with_state(key, cx, |st| {
                            st.scroll_held = 0;
                        });
                    });
            }
            btn
        };

        // Tab strip (`40px` tall, `pt(8)`, transparent background, `1px` seam line at bottom).
        let mut strip = div()
            .id(ElementId::Name(format!("{id_str}-strip").into()))
            .relative()
            .w_full()
            .h(px(TAB_STRIP_H))
            .pt(px(TAB_STRIP_TOP_PAD))
            .flex()
            .items_end()
            .flex_shrink_0()
            .on_hover(move |&inside, window, cx| {
                let trigger = TabViewStore::with_state(key, cx, |st| {
                    st.pointer_in_strip = inside;
                    !inside && st.width_update_pending && st.width_update_deferred
                });
                if trigger {
                    FluentAnimator::schedule_frame(window, cx);
                }
            })
            // Measure strip width + paint bottom seam line behind tabs (`flux_rec_tabs`).
            .child(
                div().absolute().inset_0().child(
                    canvas(
                        move |bounds: Bounds<Pixels>, window, cx| {
                            let w = f32::from(bounds.size.width);
                            if w > 0.5 {
                                let changed = TabViewStore::with_state(key, cx, |st| {
                                    if (st.strip_w - w).abs() > 0.5 {
                                        st.strip_w = w;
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
                        move |bounds, _, window, _cx| {
                            let y =
                                f32::from(bounds.origin.y) + f32::from(bounds.size.height) - 1.0;
                            let mut transparent = seam_color;
                            transparent.a = 0.0;
                            window.paint_quad(quad(
                                Bounds::from_corners(
                                    point(bounds.origin.x, px(y)),
                                    point(bounds.origin.x + bounds.size.width, px(y + 1.0)),
                                ),
                                Corners::default(),
                                seam_color,
                                Edges::default(),
                                transparent,
                                BorderStyle::Solid,
                            ));
                        },
                    )
                    .size_full(),
                ),
            );

        if scroll_visible {
            strip = strip.child(make_scroll_btn(
                -1,
                can_scroll_dec,
                TAB_SCROLL_PAD_OUT,
                TAB_SCROLL_PAD_IN,
            ));
        }

        strip = strip.child(tabs_host);

        if scroll_visible {
            strip = strip.child(make_scroll_btn(
                1,
                can_scroll_inc,
                TAB_SCROLL_PAD_IN,
                TAB_SCROLL_PAD_OUT,
            ));
        }

        if add_visible {
            let add_id = ElementId::Name(format!("{id_str}-add").into());
            let add_key = anim_key(&add_id);
            let (h, p) = control_hover_press(add_key, cx);
            let bg = if p {
                subtle_press
            } else if h {
                subtle_hover
            } else {
                gpui::transparent_black()
            };
            let fg = if p { text_secondary } else { text_primary };

            let mut add_btn = div()
                .id(add_id)
                .ml(px(TAB_ADD_PAD_L))
                .mb(px(TAB_ADD_PAD_B))
                .w(px(TAB_ADD_W))
                .h(px(TAB_ADD_H))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(bg)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(font_icon("Add").size(TAB_CLOSE_FONT).color(fg))
                .on_hover(move |&hov, window, cx| {
                    FluentAnimator::set_hovered(add_key, hov, window, cx);
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                    FluentAnimator::set_pressed(add_key, true, window, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    FluentAnimator::set_pressed(add_key, false, window, cx);
                });
            if self.enabled && self.add_command.as_ref().is_none_or(|c| c.can_execute(cx)) {
                add_btn =
                    crate::controls::interaction::focus_target(add_btn, add_key, None, window, cx)
                        .role(gpui::Role::Button)
                        .on_click(move |_, w, cx| {
                            if self.add_command.as_ref().is_none_or(|c| c.execute(w, cx))
                                && let Some(cb) = &self.on_add
                            {
                                cb(w, cx)
                            }
                        });
            } else {
                add_btn = add_btn.opacity(0.5);
            }
            strip = strip.child(add_btn);
        }

        // Root container handles drag-move, drag-end, and keyboard shortcuts (`Ctrl+Tab`, `Ctrl+F4`, arrows).
        // A GPUI drag carrying TabRequest can also originate in another presenter.
        let strip_key = anim_key(&ElementId::Name(format!("{id_str}-drop").into()));
        if policy.allow && (policy.strip_drop.is_some() || policy.dropped.is_some()) {
            strip = strip
                .child(crate::anchor_bounds_tracker(strip_key))
                .on_drop(move |request: &TabRequest, w, cx| {
                    let pos = w.mouse_position();
                    let left = FluentAnimator::anchor_bounds(strip_key, cx)
                        .map_or(0., |b| f32::from(b.origin.x));
                    let x = f32::from(pos.x) - left + scroll_x
                        - TAB_PAD_L
                        - if scroll_visible {
                            TAB_SCROLL_RESERVE / 2.
                        } else {
                            0.
                        };
                    let index = tab_x_positions
                        .iter()
                        .zip(&disp_widths)
                        .position(|(left, width)| x < left + width * 0.5)
                        .unwrap_or(tab_count);
                    if target.try_drop_external(request.clone(), index, pos, w, cx) {
                        cx.stop_propagation();
                    }
                });
        }
        let on_move_up = self.on_move.clone();
        let on_move_out = self.on_move;
        let on_sel_kb = self.on_select;
        let drag_items = items.clone();
        let finish_drag = Rc::new(
            move |key: u64,
                  outside: bool,
                  position: gpui::Point<Pixels>,
                  on_mv: &Option<MoveCallback>,
                  window: &mut Window,
                  cx: &mut App| {
                let moved = TabViewStore::with_state(key, cx, |st| {
                    let res = if let Some(orig) = st.drag_orig_idx {
                        if st.drag_active {
                            let to = st.drag_order.iter().position(|&idx| idx == orig);
                            to.map(|t| (orig, t))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    st.drag_orig_idx = None;
                    st.drag_active = false;
                    st.drag_dx = 0.0;
                    st.drag_order.clear();
                    res
                });
                if let Some((from, to)) = moved
                    && let Some(item) = items.get(from)
                {
                    let mut event = TabDragEvent {
                        source: TabRequest {
                            index: from,
                            item: item.clone(),
                        },
                        destination: (!outside).then_some(to),
                        new_window_id: None,
                        position,
                    };
                    if outside {
                        if let Some(cb) = &self.outside {
                            cb(event.clone(), window, cx);
                        }
                        if self.can_tear_out {
                            event.new_window_id = self
                                .window_request
                                .as_ref()
                                .and_then(|f| f(&event, window, cx));
                            if (self.window_request.is_none() || event.new_window_id.is_some())
                                && let Some(cb) = &self.tear_out
                            {
                                cb(event.clone(), window, cx);
                            }
                        }
                    } else if policy.accept(&event, false, window, cx) {
                        policy.notify(&event, false, window, cx);
                        if from != to
                            && reorderable
                            && let Some(cb) = on_mv
                        {
                            cb(from, to, window, cx);
                        }
                    } else {
                        event.destination = None;
                    }
                    if let Some(cb) = &self.drag_completed {
                        cb(event, window, cx);
                    }
                }
                window.refresh();
            },
        );
        let finish_out = finish_drag.clone();
        let strip_frame = div()
            .w_full()
            .flex()
            .items_center()
            .children(self.header)
            .child(div().min_w_0().flex_1().child(strip))
            .children(self.footer);

        let mut root = div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_col()
            .track_focus(&focus_handle.clone().tab_stop(self.enabled && tab_count > 0))
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                let x = f32::from(ev.position.x);
                let now = FluentAnimator::global(cx).now();
                let start = TabViewStore::with_state(key, cx, |st| {
                    let distance = (x - st.drag_press_x)
                        .abs()
                        .max((f32::from(ev.position.y) - st.drag_press_y).abs());
                    st.drag_orig_idx.filter(|_| {
                        ev.dragging() && !st.drag_active && distance >= TAB_DRAG_THRESHOLD
                    })
                });
                if let Some(index) = start
                    && let Some(cb) = &self.drag_start
                    && let Some(item) = drag_items.get(index)
                    && !cb(
                        &TabRequest {
                            index,
                            item: item.clone(),
                        },
                        window,
                        cx,
                    )
                {
                    TabViewStore::with_state(key, cx, |st| {
                        st.drag_orig_idx = None;
                        st.drag_order.clear()
                    });
                    return;
                }
                let updated = TabViewStore::with_state(key, cx, |st| {
                    let Some(orig) = st.drag_orig_idx else {
                        return false;
                    };
                    if !ev.dragging() {
                        st.drag_orig_idx = None;
                        st.drag_active = false;
                        st.drag_dx = 0.0;
                        return true;
                    }
                    let mut dx = x - st.drag_press_x;
                    if !st.drag_active {
                        if start.is_none() {
                            return false;
                        }
                        st.drag_active = true;
                        if st.drag_order.len() != st.slots.len() {
                            st.drag_order = (0..st.slots.len()).collect();
                        }
                    }
                    if !reorderable {
                        return true;
                    }
                    // Exact `tv_drag_reorder_step` (`flux_tab_view.c:491-507`)
                    loop {
                        let Some(pos) = st.drag_order.iter().position(|&i| i == orig) else {
                            break;
                        };
                        let neighbor_pos = if dx > 0.0 {
                            pos.checked_add(1).filter(|&p| p < st.drag_order.len())
                        } else {
                            pos.checked_sub(1)
                        };
                        let Some(npos) = neighbor_pos else {
                            break;
                        };
                        let nb_orig = st.drag_order[npos];
                        let nw = st.slots[nb_orig].cur_w;
                        if dx.abs() <= nw * 0.5 {
                            break;
                        }
                        let my_disp_w = st.slots[orig].disp_w;
                        st.drag_order.swap(pos, npos);
                        let nb = &mut st.slots[nb_orig];
                        nb.slide_x0 = if dx > 0.0 { my_disp_w } else { -my_disp_w };
                        nb.slide_start = now;
                        nb.sliding = true;
                        let step = if dx > 0.0 { nw } else { -nw };
                        st.drag_press_x += step;
                        dx -= step;
                    }
                    st.drag_dx = dx;
                    true
                });
                if updated {
                    FluentAnimator::schedule_frame(window, cx);
                }
            })
            .on_mouse_up(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                let outside = TabViewStore::with_state(key, cx, |st| !st.pointer_in_strip);
                finish_drag(key, outside, ev.position, &on_move_up, window, cx);
            })
            .on_mouse_up_out(MouseButton::Left, move |ev: &MouseUpEvent, window, cx| {
                finish_out(key, true, ev.position, &on_move_out, window, cx);
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if !self.enabled || tab_count == 0 {
                    return;
                }
                let ctrl = ev.keystroke.modifiers.control;
                let shift = ev.keystroke.modifiers.shift;
                let cur = TabViewStore::with_state(key, cx, |st| {
                    st.focused_idx.or(selected).unwrap_or(0).min(tab_count - 1)
                });
                match ev.keystroke.key.as_str() {
                    "left" => {
                        if cur > 0 {
                            cx.stop_propagation();
                            TabViewStore::with_state(key, cx, |st| {
                                st.focused_idx = Some(cur - 1);
                                st.keyboard_focus = true;
                            });
                            window.refresh();
                        }
                    }
                    "right" => {
                        if cur + 1 < tab_count {
                            cx.stop_propagation();
                            TabViewStore::with_state(key, cx, |st| {
                                st.focused_idx = Some(cur + 1);
                                st.keyboard_focus = true;
                            });
                            window.refresh();
                        }
                    }
                    "home" => {
                        cx.stop_propagation();
                        TabViewStore::with_state(key, cx, |st| {
                            st.focused_idx = Some(0);
                            st.keyboard_focus = true;
                        });
                        window.refresh();
                    }
                    "end" => {
                        cx.stop_propagation();
                        TabViewStore::with_state(key, cx, |st| {
                            st.focused_idx = Some(tab_count - 1);
                            st.keyboard_focus = true;
                        });
                        window.refresh();
                    }
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if let Some(cb) = &on_sel_kb {
                            cb(cur, window, cx);
                        }
                    }
                    "tab" if ctrl => {
                        cx.stop_propagation();
                        let base = selected.unwrap_or(0);
                        let next = if shift {
                            if base == 0 { tab_count - 1 } else { base - 1 }
                        } else {
                            (base + 1) % tab_count
                        };
                        if let Some(cb) = &on_sel_kb {
                            cb(next, window, cx);
                        }
                    }
                    "f4" if ctrl => {
                        if let Some(sel_idx) = selected {
                            cx.stop_propagation();
                            request(sel_idx, false, window, cx);
                        }
                    }
                    _ => {}
                }
            })
            .child(strip_frame)
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h(px(0.0))
                    .bg(content_bg)
                    .overflow_hidden()
                    .children(self.content),
            );

        if let Some(h) = self.height {
            root = root.h(px(h));
        }

        if !self.enabled {
            return crate::controls::interaction::disabled_scope(
                root.opacity(0.5),
                &focus_handle,
                window,
                cx,
            );
        }
        root
    }
}

pub fn tab_view(id: impl Into<ElementId>, tabs: Vec<TabItem>, selected: usize) -> TabView {
    TabView::new(id, tabs, selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_mode_width_matches_flux_tab_view_c() {
        assert!(
            (TabViewState::mode_width(TabWidthMode::Equal, 140.0, 200.0, false) - 200.0).abs()
                < 0.01
        );
        assert!(
            (TabViewState::mode_width(TabWidthMode::SizeToContent, 140.0, 200.0, false) - 140.0)
                .abs()
                < 0.01
        );
        assert!(
            (TabViewState::mode_width(TabWidthMode::Compact, 140.0, 200.0, false) - TAB_COMPACT_W)
                .abs()
                < 0.01
        );
        assert!(
            (TabViewState::mode_width(TabWidthMode::Compact, 140.0, 200.0, true) - 140.0).abs()
                < 0.01
        );
    }

    #[test]
    fn closing_animation_follows_the_key_during_rename_and_reorder() {
        let app = gpui::TestAppContext::single();
        app.update(|cx| {
            let mut st = TabViewState::new(cx);
            st.strip_w = 660.;
            let mut tabs = [TabItem::new("file").key("a"), TabItem::new("file").key("b")];
            let sync = |st: &mut TabViewState, tabs: &[TabItem], t| {
                st.sync_slots(
                    tabs,
                    &[150., 170.],
                    TabWidthMode::Equal,
                    Some(0),
                    true,
                    t,
                    true,
                )
            };
            sync(&mut st, &tabs, 0.);
            assert!(st.begin_close(0, false, 1., true));
            assert!(
                st.tick(1.05, TabWidthMode::Equal, Some(0), true, true)
                    .1
                    .is_empty()
            );
            let shrinking = st.slots[0].disp_w;
            tabs.swap(0, 1);
            tabs[1].title = "renamed".into();
            sync(&mut st, &tabs, 1.06);
            assert!(st.slots[1].closing);
            assert_eq!(st.slots[1].disp_w, shrinking);
            assert_eq!(
                st.tick(1.25, TabWidthMode::Equal, Some(0), true, true).1,
                [1]
            );
            assert!(
                st.tick(1.5, TabWidthMode::Equal, Some(0), true, true)
                    .1
                    .is_empty()
            );
        });
    }
}
