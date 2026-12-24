use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    anchored, canvas, deferred, div, point, px,
};

use crate::controls::interaction::{control_hover_press, focus_ring_overlay, measure_text_w};
use crate::controls::primitives::{
    POPUP_FLYOUT_OFFSET_DIP, PopupAnimStyle, PopupPlacement, anchor_bounds_tracker,
    compute_popup_position, inner_border_surface_layer, step_popup_open_progress,
};
use crate::controls::scroll_viewer::scroll_viewer;
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, FluentThemeColors, metrics};

type CrumbTemplate = Rc<dyn Fn(usize, &SharedString) -> AnyElement>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

// Exact WinUI 3 / `vendor/fluxent` BreadcrumbBar metrics
// (`flux_breadcrumb_internal.h:16-25`, `flux_breadcrumb.c:47-120`, `flux_adv_record.c:770-817`,
//  `flux_menu_internal.h:10-13`, `flux_menu_flyout_layout.c:131-140`, `flux_menu_flyout_render.c:313-328`).
const BC_ITEM_H: f32 = 26.0;
const BC_FONT: f32 = 14.0;
const BC_PAD_H: f32 = 1.0;
const BC_CHEVRON_FONT: f32 = 10.0;
const BC_CHEVRON_CELL_W: f32 = 16.0;
const BC_ELLIPSIS_FONT: f32 = 16.0;
const BC_ELLIPSIS_W: f32 = 20.0;

// Exact Breadcrumb Flyout metrics (`flux_menu_internal.h:10-13`, `flux_menu_flyout_layout.c:131-140`).
const BC_FLYOUT_MARGIN_H: f32 = 5.0;
const BC_FLYOUT_MARGIN_V: f32 = 3.0;
const BC_FLYOUT_PAD_TOP: f32 = 7.0;
const BC_FLYOUT_PAD_BOT: f32 = 9.0;
const BC_FLYOUT_ITEM_PAD_X: f32 = 11.0;
const BC_FLYOUT_PRESENTER_PAD_V: f32 = 2.0;
const BC_FLYOUT_BORDER: f32 = 1.0;
const BC_FLYOUT_LINE_H: f32 = 19.0;
const BC_FLYOUT_ROW_H: f32 = BC_FLYOUT_LINE_H + BC_FLYOUT_PAD_TOP + BC_FLYOUT_PAD_BOT; // 35.0
const BC_FLYOUT_SLOT_H: f32 = BC_FLYOUT_ROW_H + 2.0 * BC_FLYOUT_MARGIN_V; // 41.0
const BC_FLYOUT_MAX_W: f32 = 456.0;
const BC_FLYOUT_CORNER: f32 = 8.0;

struct BreadcrumbState {
    avail_w: f32,
    flyout_open: bool,
    focused_elem: Option<usize>,
    keyboard_focus: bool,
    flyout_kb_idx: Option<usize>,
    focus_handle: FocusHandle,
    flyout_focus: FocusHandle,
}

impl BreadcrumbState {
    fn new(cx: &mut App) -> Self {
        Self {
            avail_w: 0.0,
            flyout_open: false,
            focused_elem: None,
            keyboard_focus: false,
            flyout_kb_idx: None,
            focus_handle: cx.focus_handle(),
            flyout_focus: cx.focus_handle(),
        }
    }
}

#[derive(Default)]
struct BreadcrumbStore {
    states: HashMap<u64, BreadcrumbState>,
}

impl Global for BreadcrumbStore {}

impl BreadcrumbStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut BreadcrumbState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = BreadcrumbState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Exact port of `bc_first_to_render` (`vendor/fluxent/src/controls/behavior/flux_breadcrumb.c:79-88`).
///
/// `widths` has length `count + 1`, where `widths[0]` is the ellipsis element width
/// and `widths[1..=count]` are the segment widths. Returns `(ellipsis_rendered, first_rendered)`
/// where `first_rendered` is 1-based (`1..=count`), matching C `flux_breadcrumb.c`.
pub(crate) fn compute_breadcrumb_layout(widths: &[f32], avail: f32) -> (bool, usize) {
    if widths.len() <= 1 {
        return (false, 1);
    }
    let n = widths.len() - 1;
    let accumulated: f32 = widths[1..=n].iter().sum();
    if avail <= 0.0 || accumulated <= avail {
        return (false, 1);
    }
    let mut accum = widths[n] + widths[0];
    let mut first = 1usize;
    for i in (0..n).rev() {
        let next = accum + widths[i];
        if next > avail {
            first = (i + 1).max(1);
            return (true, first);
        }
        accum = next;
    }
    (true, first)
}

/// Exact port of `bc_key_left_target` (`vendor/fluxent/src/controls/behavior/flux_breadcrumb.c:216-220`).
fn key_left_target(ellipsis_rendered: bool, first_rendered: usize, elem: usize) -> Option<usize> {
    if elem == 0 {
        return None;
    }
    if ellipsis_rendered && elem == first_rendered {
        return Some(0);
    }
    if elem > 1 { Some(elem - 1) } else { None }
}

fn key_right_target(first_rendered: usize, count: usize, elem: usize) -> Option<usize> {
    let next = if elem == 0 { first_rendered } else { elem + 1 };
    if next <= count { Some(next) } else { None }
}

/// WinUI 3 `BreadcrumbBar` ported 1:1 from `vendor/fluxent/src/controls/behavior/flux_breadcrumb.c`
/// and `flux_adv_record.c:770-817`:
/// - `26px` item height, `14px` regular font, `12px` chevron separator (non-clickable zone)
/// - Pure foreground state color feedback (`text_primary` -> `text_secondary` hover -> `text_tertiary` press; last item static `text_primary`)
/// - Automatic overflow collapsing into a leading `...` ellipsis button with a scrollable `167ms` Flyout menu
///   listing hidden ancestor segments in reverse order (`first_rendered - 2` down to `0`)
/// - Keyboard navigation (`Left` / `Right` / `Enter` / `Space` / `Escape`) with keyboard-only focus ring
#[derive(IntoElement)]
pub struct BreadcrumbBar {
    template: Option<CrumbTemplate>,
    id: ElementId,
    items: Vec<SharedString>,
    width: Option<f32>,
    disabled: bool,
    on_select: Option<IndexCallback>,
    item_event: Option<IndexCallback>,
}

impl BreadcrumbBar {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().map(Into::into).collect(),
            width: None,
            template: None,
            disabled: false,
            on_select: None,
            item_event: None,
        }
    }

    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, item| f(i, item).into_any_element()));
        self
    }
    pub fn on_item_clicked(
        mut self,
        f: impl Fn(usize, SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        let items = self.items.clone();
        self.item_event = Some(Rc::new(move |i, w, cx| {
            if let Some(item) = items.get(i) {
                f(i, item.clone(), w, cx)
            }
        }));
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for BreadcrumbBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let ellipsis_anchor_key = anim_key(&ElementId::Name(format!("{id_str}-ellipsis").into()));
        let flyout_anim_key = anim_key(&ElementId::Name(format!("{id_str}-flyout-anim").into()));
        let count = self.items.len();
        let disabled = self.disabled;

        // Exact `bc_measure` (`flux_breadcrumb.c:47-65`):
        let chevron_cell_w = BC_CHEVRON_CELL_W;
        let ellipsis_content_w = BC_ELLIPSIS_W;
        let mut widths = Vec::with_capacity(count + 1);
        let mut content_widths = Vec::with_capacity(count + 1);
        widths.push(ellipsis_content_w + chevron_cell_w);
        content_widths.push(ellipsis_content_w);

        for (i, label) in self.items.iter().enumerate() {
            let cw = 2.0 * BC_PAD_H
                + measure_text_w(window, label.as_ref(), BC_FONT, FontWeight::NORMAL).ceil();
            let total_w = if i + 1 < count {
                cw + chevron_cell_w
            } else {
                cw
            };
            content_widths.push(cw);
            widths.push(total_w);
        }
        let natural_w: f32 = widths.iter().skip(1).sum();

        let (measured_avail, flyout_open, focused_elem, keyboard_focus, focus_handle, flyout_focus) =
            BreadcrumbStore::with_state(key, cx, |st| {
                if disabled && st.flyout_open {
                    st.flyout_open = false;
                }
                (
                    st.avail_w,
                    st.flyout_open,
                    st.focused_elem,
                    st.keyboard_focus,
                    st.focus_handle.clone(),
                    st.flyout_focus.clone(),
                )
            });

        let avail = self.width.unwrap_or_else(|| {
            if measured_avail > 0.0 {
                measured_avail
            } else {
                natural_w
            }
        });

        let (ellipsis_rendered, first_rendered) = compute_breadcrumb_layout(&widths, avail);
        let effective_flyout_open = flyout_open && ellipsis_rendered && !disabled;

        let is_bar_focused = focus_handle.is_focused(window);
        let show_focus_ring = is_bar_focused && keyboard_focus && !disabled;

        let active_elem = focused_elem
            .filter(|&e| (e == 0 && ellipsis_rendered) || (e >= first_rendered && e <= count));
        let default_elem = if ellipsis_rendered {
            0
        } else if count > 0 {
            first_rendered
        } else {
            0
        };

        let on_select =
            crate::controls::callbacks::combine_indices(self.on_select, self.item_event);
        let mut row = div()
            .id(self.id)
            .relative()
            .h(px(BC_ITEM_H))
            .flex()
            .items_center()
            .overflow_hidden()
            .track_focus(&focus_handle.clone().tab_stop(!disabled));

        // Always fill the available container width (or explicit `.width(w)`) so measuring the
        // bar's bounds reflects the parent's available width without shrink-to-fit feedback.
        if let Some(w) = self.width {
            row = row.w(px(w));
        } else {
            row = row.w_full();
        }

        // Capture available layout width on paint when no explicit `.width(...)` is given.
        if self.width.is_none() {
            row = row.child(
                div().absolute().inset_0().child(
                    canvas(
                        move |bounds: Bounds<Pixels>, window, cx| {
                            let w = f32::from(bounds.size.width);
                            if w > 0.5 {
                                let changed = BreadcrumbStore::with_state(key, cx, |st| {
                                    if (st.avail_w - w).abs() > 0.5 {
                                        st.avail_w = w;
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
                ),
            );
        }

        // Keyboard navigation on the BreadcrumbBar (`flux_breadcrumb.c:222-241`).
        {
            let on_sel_kb = on_select.clone();
            let fly_focus_kb = flyout_focus.clone();
            row = row.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if disabled || count == 0 {
                    return;
                }
                let cur = BreadcrumbStore::with_state(key, cx, |st| {
                    st.focused_elem.unwrap_or(default_elem)
                });
                match ev.keystroke.key.as_str() {
                    "left" => {
                        if let Some(prev) = key_left_target(ellipsis_rendered, first_rendered, cur)
                        {
                            BreadcrumbStore::with_state(key, cx, |st| {
                                st.focused_elem = Some(prev);
                                st.keyboard_focus = true;
                            });
                            cx.stop_propagation();
                            window.refresh();
                        }
                    }
                    "right" => {
                        if let Some(next) = key_right_target(first_rendered, count, cur) {
                            BreadcrumbStore::with_state(key, cx, |st| {
                                st.focused_elem = Some(next);
                                st.keyboard_focus = true;
                            });
                            cx.stop_propagation();
                            window.refresh();
                        }
                    }
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if cur == 0 && ellipsis_rendered {
                            BreadcrumbStore::with_state(key, cx, |st| {
                                st.flyout_open = !st.flyout_open;
                                st.flyout_kb_idx = if st.flyout_open { Some(0) } else { None };
                                st.keyboard_focus = true;
                            });
                            window.focus(&fly_focus_kb, cx);
                            window.refresh();
                        } else if cur >= 1 && cur <= count {
                            if let Some(cb) = &on_sel_kb {
                                cb(cur - 1, window, cx);
                            }
                        }
                    }
                    "escape" => {
                        let was_open = BreadcrumbStore::with_state(key, cx, |st| {
                            let o = st.flyout_open;
                            st.flyout_open = false;
                            o
                        });
                        if was_open {
                            cx.stop_propagation();
                            window.refresh();
                        }
                    }
                    _ => {}
                }
            });
        }

        // Helper to render one breadcrumb element (elem == 0 is ellipsis, 1..=count are items).
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let text_tertiary = colors.text_tertiary;
        let text_disabled = colors.text_disabled;
        let focus_outer = colors.focus_stroke_outer;
        let focus_inner = colors.focus_stroke_inner;

        let mut visible_elems: Vec<usize> = Vec::new();
        if ellipsis_rendered {
            visible_elems.push(0);
        }
        for e in first_rendered..=count {
            visible_elems.push(e);
        }

        for elem in visible_elems {
            let is_ellipsis = elem == 0;
            let is_last = !is_ellipsis && elem == count;
            let cw = content_widths[elem];
            let show_chevron = !is_last;

            let content_id = ElementId::Name(format!("{id_str}-bc-item-{elem}").into());
            let content_key = anim_key(&content_id);
            let (hovered, pressed) = control_hover_press(content_key, cx);

            // Exact `breadcrumb_fg` (`flux_adv_record.c:777-783`):
            let fg = if disabled {
                text_disabled
            } else if !is_last && pressed {
                text_tertiary
            } else if !is_last && hovered {
                text_secondary
            } else {
                text_primary
            };

            let elem_focused = show_focus_ring && active_elem.unwrap_or(default_elem) == elem;

            let mut content_el = div()
                .id(content_id)
                .relative()
                .w(px(cw))
                .h(px(BC_ITEM_H))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0();

            if is_ellipsis {
                content_el = content_el
                    .child(anchor_bounds_tracker(ellipsis_anchor_key))
                    .child(font_icon("More").size(BC_ELLIPSIS_FONT).color(fg));
            } else {
                content_el = content_el
                    .px(px(BC_PAD_H))
                    .text_size(px(BC_FONT))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(fg)
                    .whitespace_nowrap()
                    .child(if let Some(f) = &self.template {
                        f(elem - 1, &self.items[elem - 1])
                    } else {
                        self.items[elem - 1].clone().into_any_element()
                    });
            }

            if elem_focused {
                content_el = content_el.child(focus_ring_overlay(
                    metrics::CORNER_RADIUS,
                    0.0,
                    focus_outer,
                    focus_inner,
                ));
            }

            if !disabled {
                let fh = focus_handle.clone();
                let fly_fh = flyout_focus.clone();
                let cb = on_select.clone();
                content_el = content_el
                    .on_hover(move |&h, window, cx| {
                        FluentAnimator::set_hovered(content_key, h, window, cx);
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                        FluentAnimator::set_pressed(content_key, true, window, cx);
                        BreadcrumbStore::with_state(key, cx, |st| {
                            st.keyboard_focus = false;
                            st.focused_elem = Some(elem);
                        });
                        window.focus(&fh, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                        FluentAnimator::set_pressed(content_key, false, window, cx);
                        BreadcrumbStore::with_state(key, cx, |st| {
                            st.keyboard_focus = false;
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if is_ellipsis {
                            let opened = BreadcrumbStore::with_state(key, cx, |st| {
                                st.flyout_open = !st.flyout_open;
                                st.flyout_kb_idx = None;
                                st.keyboard_focus = false;
                                st.flyout_open
                            });
                            if opened {
                                window.focus(&fly_fh, cx);
                            }
                            window.refresh();
                        } else {
                            BreadcrumbStore::with_state(key, cx, |st| {
                                st.flyout_open = false;
                            });
                            if let Some(cb) = &cb {
                                cb(elem - 1, window, cx);
                            }
                        }
                    });
            }

            let mut cell = div()
                .h(px(BC_ITEM_H))
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(content_el);

            if show_chevron {
                // Chevron cell is strictly non-clickable (`flux_breadcrumb.c:212`).
                cell = cell.child(
                    div()
                        .w(px(chevron_cell_w))
                        .h(px(BC_ITEM_H))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(font_icon("ChevronRight").size(BC_CHEVRON_FONT).color(
                            if disabled {
                                text_disabled
                            } else {
                                text_primary
                            },
                        )),
                );
            }

            row = row.child(cell);
        }

        // Scrollable overflow flyout (`flux_breadcrumb.c:169-198`):
        if let Some(flyout_el) = render_breadcrumb_flyout(
            &id_str,
            key,
            ellipsis_anchor_key,
            flyout_anim_key,
            effective_flyout_open,
            first_rendered,
            &self.items,
            &self.template,
            keyboard_focus,
            focus_handle,
            flyout_focus,
            &colors,
            on_select,
            window,
            cx,
        ) {
            row = row.child(flyout_el);
        }

        row
    }
}

#[inline(never)]
fn render_breadcrumb_flyout(
    id_str: &str,
    key: u64,
    ellipsis_anchor_key: u64,
    flyout_anim_key: u64,
    effective_flyout_open: bool,
    first_rendered: usize,
    items: &[SharedString],
    template: &Option<CrumbTemplate>,
    keyboard_focus: bool,
    bar_fh: FocusHandle,
    flyout_focus: FocusHandle,
    colors: &FluentThemeColors,
    on_select: Option<IndexCallback>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let (eased, _closing) = step_popup_open_progress(
        flyout_anim_key,
        effective_flyout_open,
        PopupAnimStyle::Flyout,
        window,
        cx,
    )?;

    let hidden_count = first_rendered.saturating_sub(1);
    if hidden_count == 0 {
        return None;
    }

    let hidden_indices: Vec<usize> = (0..hidden_count).rev().collect();
    let mut max_label_w: f32 = 0.0;
    for &idx in &hidden_indices {
        let w = measure_text_w(window, items[idx].as_ref(), BC_FONT, FontWeight::NORMAL);
        max_label_w = max_label_w.max(w);
    }
    // Exact `breadcrumb_flyout_measure` (`flux_menu_flyout_layout.c:131-140`):
    let chrome_pad_x = 2.0 * (BC_FLYOUT_ITEM_PAD_X + BC_FLYOUT_MARGIN_H + BC_FLYOUT_BORDER);
    let popup_w = (max_label_w + chrome_pad_x).ceil().min(BC_FLYOUT_MAX_W);
    let rows_h = hidden_indices.len() as f32 * BC_FLYOUT_SLOT_H;
    let content_h = (rows_h + 2.0 * (BC_FLYOUT_PRESENTER_PAD_V + BC_FLYOUT_BORDER)).max(40.0);
    let anchor = FluentAnimator::anchor_bounds(ellipsis_anchor_key, cx).unwrap_or_else(|| {
        Bounds::from_corners(
            point(px(0.0), px(0.0)),
            point(px(BC_ELLIPSIS_W), px(BC_ITEM_H)),
        )
    });
    let viewport = window.viewport_size();
    let viewport_h = f32::from(viewport.height);
    let anchor_top = f32::from(anchor.origin.y);
    let anchor_bottom = anchor_top + f32::from(anchor.size.height);
    let space_below = (viewport_h - anchor_bottom - 12.0).max(0.0);
    let space_above = (anchor_top - 12.0).max(0.0);
    let fit_h = space_below
        .max(space_above)
        .max((viewport_h - 32.0).min(240.0));
    let popup_h = content_h.min(fit_h).min((viewport_h - 16.0).max(96.0));
    let needs_scroll = content_h > popup_h + 0.5;
    // Give scrollbar breathing room when scrollable so it never overlaps labels.
    let popup_w = if needs_scroll {
        (popup_w + 14.0).min(BC_FLYOUT_MAX_W)
    } else {
        popup_w
    };

    let pos = compute_popup_position(anchor, popup_w, popup_h, PopupPlacement::Bottom, viewport);

    let slide_dir = if pos.final_placement.is_top() {
        1.0
    } else {
        -1.0
    };
    let slide_y = slide_dir * POPUP_FLYOUT_OFFSET_DIP * (1.0 - eased);

    let hover_bg = colors.subtle_fill_secondary;
    let active_bg = colors.subtle_fill_tertiary;
    let fly_kb = BreadcrumbStore::with_state(key, cx, |st| st.flyout_kb_idx);

    let mut list = div()
        .w_full()
        .py(px(BC_FLYOUT_PRESENTER_PAD_V + BC_FLYOUT_BORDER))
        .px(px(BC_FLYOUT_MARGIN_H + BC_FLYOUT_BORDER))
        .flex()
        .flex_col();

    for (row_i, &orig_idx) in hidden_indices.iter().enumerate() {
        let cb = on_select.clone();
        let is_kb_row = fly_kb == Some(row_i) && keyboard_focus;
        let mut item_row = div()
            .id(ElementId::Name(
                format!("{id_str}-fly-row-{orig_idx}").into(),
            ))
            .relative()
            .w_full()
            .my(px(BC_FLYOUT_MARGIN_V))
            .h(px(BC_FLYOUT_ROW_H))
            .pl(px(BC_FLYOUT_ITEM_PAD_X))
            .pr(px(BC_FLYOUT_ITEM_PAD_X))
            .pt(px(BC_FLYOUT_PAD_TOP))
            .pb(px(BC_FLYOUT_PAD_BOT))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .text_size(px(BC_FONT))
            .font_weight(FontWeight::NORMAL)
            .text_color(colors.text_primary)
            .whitespace_nowrap()
            .overflow_hidden()
            .bg(if is_kb_row {
                hover_bg
            } else {
                gpui::transparent_black()
            })
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .child(if let Some(f) = template {
                f(orig_idx, &items[orig_idx])
            } else {
                items[orig_idx].clone().into_any_element()
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                BreadcrumbStore::with_state(key, cx, |st| {
                    st.flyout_open = false;
                    st.flyout_kb_idx = None;
                });
                if let Some(cb) = &cb {
                    cb(orig_idx, window, cx);
                }
                window.refresh();
            });
        if is_kb_row {
            item_row = item_row.child(focus_ring_overlay(
                metrics::CORNER_RADIUS,
                0.0,
                colors.focus_stroke_outer,
                colors.focus_stroke_inner,
            ));
        }
        list = list.child(item_row);
    }

    let inner_body = if needs_scroll {
        div()
            .w_full()
            .h(px(popup_h))
            .flex()
            .flex_col()
            .child(
                scroll_viewer(ElementId::Name(format!("{id_str}-fly-scroll").into()))
                    .flex_1()
                    .child(list),
            )
            .into_any_element()
    } else {
        list.into_any_element()
    };

    let hidden_len = hidden_indices.len();
    let hidden_for_key = hidden_indices;

    let flyout_shell = div()
        .id(ElementId::Name(format!("{id_str}-flyout-shell").into()))
        .occlude()
        .relative()
        .top(px(slide_y))
        .w(px(popup_w))
        .h(px(popup_h))
        .rounded(px(BC_FLYOUT_CORNER))
        .overflow_hidden()
        .opacity(eased)
        .shadow_lg()
        .track_focus(&flyout_focus)
        .child(inner_border_surface_layer(
            colors.flyout_background,
            colors.flyout_border,
            Corners::all(px(BC_FLYOUT_CORNER)),
            Edges::all(true),
        ))
        .child(inner_body)
        .on_mouse_down_out(move |_, window, cx| {
            BreadcrumbStore::with_state(key, cx, |st| {
                st.flyout_open = false;
                st.flyout_kb_idx = None;
            });
            window.refresh();
        })
        .on_key_down(
            move |ev: &KeyDownEvent, window, cx| match ev.keystroke.key.as_str() {
                "escape" => {
                    cx.stop_propagation();
                    BreadcrumbStore::with_state(key, cx, |st| {
                        st.flyout_open = false;
                        st.flyout_kb_idx = None;
                        st.keyboard_focus = true;
                    });
                    window.focus(&bar_fh, cx);
                    window.refresh();
                }
                "down" => {
                    cx.stop_propagation();
                    BreadcrumbStore::with_state(key, cx, |st| {
                        let next = st.flyout_kb_idx.map(|i| (i + 1) % hidden_len).unwrap_or(0);
                        st.flyout_kb_idx = Some(next);
                        st.keyboard_focus = true;
                    });
                    window.refresh();
                }
                "up" => {
                    cx.stop_propagation();
                    BreadcrumbStore::with_state(key, cx, |st| {
                        let prev = st
                            .flyout_kb_idx
                            .map(|i| if i == 0 { hidden_len - 1 } else { i - 1 })
                            .unwrap_or(hidden_len.saturating_sub(1));
                        st.flyout_kb_idx = Some(prev);
                        st.keyboard_focus = true;
                    });
                    window.refresh();
                }
                "enter" | "space" => {
                    cx.stop_propagation();
                    let row_i = BreadcrumbStore::with_state(key, cx, |st| {
                        let idx = st.flyout_kb_idx.unwrap_or(0);
                        st.flyout_open = false;
                        st.flyout_kb_idx = None;
                        idx
                    });
                    if let Some(&orig_idx) = hidden_for_key.get(row_i) {
                        if let Some(cb) = &on_select {
                            cb(orig_idx, window, cx);
                        }
                    }
                    window.focus(&bar_fh, cx);
                    window.refresh();
                }
                _ => {}
            },
        );

    Some(
        deferred(
            anchored()
                .position(point(px(pos.x), px(pos.y)))
                .snap_to_window_with_margin(px(8.0))
                .child(flyout_shell),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

pub fn breadcrumb_bar(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> BreadcrumbBar {
    BreadcrumbBar::new(id, items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumb_overflow_matches_flux_breadcrumb_c() {
        // widths[0] = ellipsis (40), widths[1..=4] = [60, 80, 80, 70] => total 290
        let widths = [40.0, 60.0, 80.0, 80.0, 70.0];
        // Fits completely
        assert_eq!(compute_breadcrumb_layout(&widths, 300.0), (false, 1));
        assert_eq!(compute_breadcrumb_layout(&widths, 290.0), (false, 1));
        // Avail 200: ellipsis(40) + last(70) = 110; + item3(80) = 190 <= 200; + item2(80) = 270 > 200
        // => first_rendered = 3 (items 3, 4 visible; items 1, 2 hidden in flyout)
        assert_eq!(compute_breadcrumb_layout(&widths, 200.0), (true, 3));
        // Avail 100: even ellipsis + last exceeds -> shows ellipsis + last (first_rendered = 4)
        assert_eq!(compute_breadcrumb_layout(&widths, 100.0), (true, 4));
    }

    #[test]
    fn breadcrumb_keyboard_left_right_skips_hidden_items() {
        assert_eq!(key_left_target(true, 4, 4), Some(0));
        assert_eq!(key_left_target(true, 4, 0), None);
        assert_eq!(key_right_target(4, 5, 0), Some(4));
        assert_eq!(key_right_target(4, 5, 4), Some(5));
        assert_eq!(key_right_target(4, 5, 5), None);
    }
}
