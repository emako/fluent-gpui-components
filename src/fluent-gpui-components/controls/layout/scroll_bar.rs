use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, DispatchPhase, Edges, ElementId, Global,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, ScrollDelta, ScrollEvent, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px, quad,
};

use crate::icon::font_icon;
use crate::motion::{
    FluentAnimator, SCROLL_EDGE_HOVER_PX, SCROLLBAR_SMALL_CHANGE, anim_key, lerpf,
};
use crate::theme::ActiveFluentTheme;

// Exact constants from `vendor/fluxent/src/render/flux_scroll_geom.h`,
// `vendor/fluxent/src/controls/draw/flux_scroll.c`, and
// `vendor/fluxent/src/controls/behavior/flux_scroll_bar.c`.
const BAR_SIZE: f32 = 12.0; // FLUX_SCROLLBAR_FULL_SIZE
const MINI_SIZE: f32 = 2.0; // FLUX_SCROLLBAR_MINI_SIZE
const OVERLAY_THUMB_MAX: f32 = 8.0; // flux_scroll.c:156
const THUMB_THIN: f32 = 8.0; // FLUX_SCROLLBAR_THUMB_THIN
const THUMB_OFFSET: f32 = 2.0; // FLUX_SCROLLBAR_THUMB_OFFSET
const THUMB_STROKE: f32 = 6.0; // FLUX_SCROLLBAR_THUMB_STROKE
const THUMB_CORNER: f32 = 3.0; // FLUX_SCROLLBAR_CORNER
const BTN_SIZE: f32 = 12.0; // FLUX_SCROLLBAR_BUTTON_SIZE
const MIN_THUMB: f32 = 30.0; // FLUX_SCROLLBAR_MIN_THUMB
const TOUCH_WIDTH: f32 = 2.0; // FLUX_SCROLLBAR_TOUCH_WIDTH
const TOUCH_MIN: f32 = 32.0; // FLUX_SCROLLBAR_TOUCH_MIN
const TOUCH_MARGIN: f32 = 2.0; // FLUX_SCROLLBAR_TOUCH_MARGIN
const SB_REPEAT_DELAY_MS: u64 = 400; // flux_scroll_bar.c:12
const SB_REPEAT_INTERVAL_MS: u64 = 50; // flux_scroll_bar.c:13

/// WinUI 3 `ScrollBar` indicator mode matching `FluxScrollBarIndicator`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBarIndicatorMode {
    None,
    Touch,
    #[default]
    Mouse,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollBarParts {
    pub dec_start: f32,
    pub dec_len: f32,
    pub inc_start: f32,
    pub inc_len: f32,
    #[allow(dead_code)]
    pub track_start: f32,
    pub track_len: f32,
    pub thumb_start: f32,
    pub thumb_len: f32,
    pub large_dec_start: f32,
    pub large_dec_len: f32,
    pub large_inc_start: f32,
    pub large_inc_len: f32,
    pub thumb_visible: bool,
}

/// Exact port of `flux_scroll_bar_parts` (`vendor/fluxent/src/render/flux_scroll_geom.h:71-122`).
pub(crate) fn compute_scroll_bar_parts(
    bar_len: f32,
    minimum: f64,
    maximum: f64,
    value: f64,
    viewport_size: f64,
    expanded_for_layout: f32,
) -> ScrollBarParts {
    let btn_len = BTN_SIZE * expanded_for_layout.clamp(0.0, 1.0);
    let track_len = (bar_len - 2.0 * btn_len).max(0.0);
    let range = (maximum - minimum).max(0.0) as f32;
    let vp = viewport_size.max(0.0) as f32;

    let divisor = (vp + range).max(1.0);
    let thumb_len = (track_len * vp / divisor).clamp(MIN_THUMB.min(track_len), track_len);
    let pct = if range > 0.0 {
        (((value - minimum) as f32) / range).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb_off = (track_len - thumb_len) * pct;
    let track_beg = btn_len;
    let thumb_beg = track_beg + thumb_off;

    ScrollBarParts {
        dec_start: 0.0,
        dec_len: btn_len,
        inc_start: (bar_len - btn_len).max(0.0),
        inc_len: btn_len,
        track_start: track_beg,
        track_len,
        thumb_start: thumb_beg,
        thumb_len,
        large_dec_start: track_beg,
        large_dec_len: thumb_off,
        large_inc_start: thumb_beg + thumb_len,
        large_inc_len: (track_len - thumb_off - thumb_len).max(0.0),
        thumb_visible: range > 0.0 && track_len > MIN_THUMB,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RepeatAction {
    SmallDec,
    SmallInc,
    LargeDec,
    LargeInc,
}

#[derive(Default)]
struct StandaloneScrollState {
    hovered: bool,
    hover_along: Option<f32>,
    dragging: bool,
    drag_origin: f32,
    drag_value: f64,
    dec_pressed: bool,
    inc_pressed: bool,
    large_dec_pressed: bool,
    large_inc_pressed: bool,
    repeat_gen: u64,
    live_value: f64,
    min: f64,
    max: f64,
    small_change: f64,
    large_change: f64,
    enabled: bool,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl StandaloneScrollState {
    fn is_repeating_or_pressed(&self) -> bool {
        self.dec_pressed || self.inc_pressed || self.large_dec_pressed || self.large_inc_pressed
    }

    fn release(&mut self) -> bool {
        let changed = self.dragging || self.is_repeating_or_pressed();
        self.repeat_gen = self.repeat_gen.wrapping_add(1);
        self.dragging = false;
        self.dec_pressed = false;
        self.inc_pressed = false;
        self.large_dec_pressed = false;
        self.large_inc_pressed = false;
        changed
    }

    fn step_value(
        &mut self,
        action: RepeatAction,
    ) -> Option<(f64, Rc<dyn Fn(f64, &mut Window, &mut App)>)> {
        if !self.enabled {
            return None;
        }
        let target = match action {
            RepeatAction::SmallDec => {
                (self.live_value - self.small_change).clamp(self.min, self.max)
            }
            RepeatAction::SmallInc => {
                (self.live_value + self.small_change).clamp(self.min, self.max)
            }
            RepeatAction::LargeDec => {
                (self.live_value - self.large_change).clamp(self.min, self.max)
            }
            RepeatAction::LargeInc => {
                (self.live_value + self.large_change).clamp(self.min, self.max)
            }
        };
        if (target - self.live_value).abs() < f64::EPSILON {
            return None;
        }
        self.live_value = target;
        self.on_change.clone().map(|cb| (target, cb))
    }
}

#[derive(Default)]
struct ScrollBarStore {
    states: HashMap<u64, StandaloneScrollState>,
}

impl Global for ScrollBarStore {}

impl ScrollBarStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut StandaloneScrollState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.entry(key).or_default();
        f(st)
    }
}

fn spawn_sb_repeat_timer(
    key: u64,
    token: u64,
    action: RepeatAction,
    window: &mut Window,
    cx: &mut App,
) {
    let executor = cx.background_executor().clone();
    window
        .spawn(cx, async move |cx| {
            executor
                .timer(Duration::from_millis(SB_REPEAT_DELAY_MS))
                .await;
            loop {
                let keep_going = cx
                    .update(|window, cx| {
                        let (still_active, fire) = ScrollBarStore::with_state(key, cx, |st| {
                            if st.repeat_gen != token
                                || !st.enabled
                                || !st.is_repeating_or_pressed()
                            {
                                return (false, None);
                            }
                            (true, st.step_value(action))
                        });
                        if let Some((val, cb)) = fire {
                            cb(val, window, cx);
                            window.refresh();
                        }
                        still_active
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
                executor
                    .timer(Duration::from_millis(SB_REPEAT_INTERVAL_MS))
                    .await;
            }
        })
        .detach();
}

/// WinUI 3 `ScrollBar` ported 1:1 from `vendor/fluxent`:
/// - **Standalone mode** (`flux_scroll_bar.c` + `flux_scroll.c:238-415` + `flux_scroll_geom.h`):
///   - Real `minimum..=maximum` range, `viewport_size` in range units, `small_change`, `large_change`
///   - `Mouse`, `Touch`, and `None` indicator modes; disabled state never expands on hover
///   - Exponential hover expansion (`1 - exp(-dt * 16.0)`) animating thumb cross-thickness (`2px -> 6px`),
///     track fill, and arrow opacity without shifting thumb position along the axis
///   - Exact relative-offset pointer drag (window-captured) + `400ms`/`50ms` hold-to-repeat on arrows & track
/// - **Overlay / `ScrollHandle` mode** (used by `ScrollViewer`, `ListView`, `TreeView`, `ComboBox`):
///   - Slim indicator on first show; opens to standard bar on edge-hover or drag
#[derive(IntoElement)]
pub struct ScrollBar {
    id: ElementId,
    horizontal: bool,
    overlay: bool,
    minimum: f64,
    maximum: f64,
    value: f64,
    viewport_size: Option<f64>,
    viewport_ratio: f32,
    small_change: f64,
    large_change: f64,
    indicator_mode: ScrollBarIndicatorMode,
    enabled: bool,
    length: f32,
    scroll_key: Option<u64>,
    scroll_handle: Option<ScrollHandle>,
    content_len: f32,
    viewport_len: f32,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl ScrollBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            horizontal: false,
            overlay: false,
            minimum: 0.0,
            maximum: 100.0,
            value: 0.0,
            viewport_size: None,
            viewport_ratio: 0.3,
            small_change: 1.0,
            large_change: 10.0,
            indicator_mode: ScrollBarIndicatorMode::Mouse,
            enabled: true,
            length: 200.0,
            scroll_key: None,
            scroll_handle: None,
            content_len: 0.0,
            viewport_len: 0.0,
            on_change: None,
        }
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    pub fn overlay(mut self, overlay: bool) -> Self {
        self.overlay = overlay;
        self
    }

    pub fn min(mut self, minimum: impl Into<f64>) -> Self {
        self.minimum = minimum.into();
        if self.maximum < self.minimum {
            self.maximum = self.minimum;
        }
        self
    }

    pub fn max(mut self, maximum: impl Into<f64>) -> Self {
        let m = maximum.into();
        self.maximum = if m > self.minimum { m } else { self.minimum };
        self
    }

    pub fn range(mut self, min: impl Into<f64>, max: impl Into<f64>) -> Self {
        let lo = min.into();
        let hi = max.into();
        self.minimum = lo;
        self.maximum = if hi > lo { hi } else { lo };
        self
    }

    pub fn value(mut self, value: impl Into<f64>) -> Self {
        self.value = value.into();
        self
    }

    pub fn viewport_size(mut self, viewport: impl Into<f64>) -> Self {
        self.viewport_size = Some(viewport.into().max(0.0));
        self
    }

    pub fn viewport_ratio(mut self, ratio: f32) -> Self {
        self.viewport_ratio = ratio.clamp(0.1, 0.9);
        self
    }

    pub fn small_change(mut self, change: impl Into<f64>) -> Self {
        self.small_change = change.into().max(0.0);
        self
    }

    pub fn large_change(mut self, change: impl Into<f64>) -> Self {
        self.large_change = change.into().max(0.0);
        self
    }

    pub fn indicator_mode(mut self, mode: ScrollBarIndicatorMode) -> Self {
        self.indicator_mode = mode;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Share a `SmoothScrollState` key with an owning `ScrollViewer` or popup container so
    /// wheel activity, edge-hover expansion, and smooth stepping stay synchronized.
    pub fn scroll_key(mut self, key: u64) -> Self {
        self.scroll_key = Some(key);
        self
    }

    /// Bind this `ScrollBar` directly to a GPUI `ScrollHandle` for real-time smooth wheel sync,
    /// smooth arrow/page stepping, and relative-offset pointer drag scrolling.
    pub fn scroll_handle(
        mut self,
        handle: ScrollHandle,
        content_len: f32,
        viewport_len: f32,
    ) -> Self {
        self.scroll_handle = Some(handle);
        self.content_len = content_len;
        self.viewport_len = viewport_len;
        self
    }

    pub fn length(mut self, length: f32) -> Self {
        self.length = length.max(1.0);
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ScrollBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const SMALL_CHANGE_PX: f32 = SCROLLBAR_SMALL_CHANGE; // 48.0

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let horizontal = self.horizontal;

        let (dec_glyph, inc_glyph) = if horizontal {
            ("CaretSolidLeft", "CaretSolidRight")
        } else {
            ("CaretSolidUp", "CaretSolidDown")
        };

        // 1. Overlay / ScrollHandle-bound mode (ScrollViewer, ListView, TreeView, ComboBox).
        if let Some(scroll_handle) = self.scroll_handle {
            let skey = self.scroll_key.unwrap_or(key);
            if self.scroll_key.is_none() {
                FluentAnimator::bind_scroll_handle(skey, scroll_handle.clone(), cx);
            }
            let expanded = FluentAnimator::step_scroll(skey, window, cx);
            let (is_dragging, _, _) =
                FluentAnimator::scroll_drag_state(skey, cx).unwrap_or((false, 0.0, 0.0));
            let is_hovered = FluentAnimator::global(cx)
                .scrolls
                .get(&skey)
                .map(|s| s.bar_hovered)
                .unwrap_or(false);

            let track_alpha = if self.overlay {
                if expanded > 0.05 {
                    expanded * 0.35
                } else {
                    0.0
                }
            } else if expanded > 0.005 {
                expanded
            } else {
                0.0
            };
            let track_bg = if track_alpha > 0.0 {
                colors.subtle_fill_secondary.opacity(track_alpha)
            } else {
                gpui::transparent_black()
            };

            let arrow_color = colors.text_secondary.opacity(expanded);
            let arrow_hover_bg = colors.subtle_fill_secondary.opacity(expanded);
            let thumb_w = lerpf(MINI_SIZE, OVERLAY_THUMB_MAX, expanded);
            let activity = FluentAnimator::scroll_activity(skey, cx);
            let thumb_alpha = if is_dragging || is_hovered {
                1.0
            } else {
                0.45 + 0.55 * activity.max(expanded)
            };
            let btn_along = BTN_SIZE * expanded.clamp(0.0, 1.0);
            let (btn_w, btn_h) = if horizontal {
                (btn_along, BTN_SIZE)
            } else {
                (BTN_SIZE, btn_along)
            };
            let thumb_color = if is_dragging {
                colors.text_tertiary
            } else if is_hovered && expanded > 0.5 {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default.opacity(thumb_alpha)
            };

            let hint_content = self.content_len;
            let hint_viewport = self.viewport_len;
            let sh_paint = scroll_handle.clone();
            let sh_down = scroll_handle.clone();
            let sh_move = scroll_handle.clone();

            let resolve_metrics = move |sh: &ScrollHandle| -> (f32, f32, f32) {
                let b = sh.bounds();
                let raw_max = if horizontal {
                    f32::from(sh.max_offset().x)
                } else {
                    f32::from(sh.max_offset().y)
                }
                .max(0.0);
                let live_vp = if horizontal {
                    f32::from(b.size.width)
                } else {
                    f32::from(b.size.height)
                };
                let vp = if live_vp > 1.0 {
                    live_vp
                } else {
                    hint_viewport.max(1.0)
                };
                let max_off = if raw_max > 0.5 {
                    raw_max
                } else {
                    (hint_content - vp).max(0.0)
                };
                let content = vp + max_off;
                (max_off, vp, content)
            };

            let (live_max, _, _) = resolve_metrics(&scroll_handle);
            let has_overflow = live_max > 0.5;

            let mut dec = div()
                .id(ElementId::Name(format!("{id_str}-dec").into()))
                .w(px(btn_w))
                .h(px(btn_h))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .hover(move |s| s.bg(arrow_hover_bg))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    cx.stop_propagation();
                    FluentAnimator::scroll_set_button_pressed(skey, true, false, w, cx);
                    if horizontal {
                        FluentAnimator::scroll_wheel(
                            skey,
                            -SMALL_CHANGE_PX,
                            0.0,
                            true,
                            true,
                            false,
                            w,
                            cx,
                        );
                    } else {
                        FluentAnimator::scroll_wheel(
                            skey,
                            0.0,
                            -SMALL_CHANGE_PX,
                            true,
                            false,
                            true,
                            w,
                            cx,
                        );
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                });
            if btn_along >= 1.0 {
                dec = dec.child(font_icon(dec_glyph).size(8.0).color(arrow_color));
            }

            let mut inc = div()
                .id(ElementId::Name(format!("{id_str}-inc").into()))
                .w(px(btn_w))
                .h(px(btn_h))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .hover(move |s| s.bg(arrow_hover_bg))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    cx.stop_propagation();
                    FluentAnimator::scroll_set_button_pressed(skey, false, true, w, cx);
                    if horizontal {
                        FluentAnimator::scroll_wheel(
                            skey,
                            SMALL_CHANGE_PX,
                            0.0,
                            true,
                            true,
                            false,
                            w,
                            cx,
                        );
                    } else {
                        FluentAnimator::scroll_wheel(
                            skey,
                            0.0,
                            SMALL_CHANGE_PX,
                            true,
                            false,
                            true,
                            w,
                            cx,
                        );
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                });
            if btn_along >= 1.0 {
                inc = inc.child(font_icon(inc_glyph).size(8.0).color(arrow_color));
            }

            let track_key = anim_key(&ElementId::Name(format!("{id_str}-track").into()));
            let track = div()
                .id(ElementId::Name(format!("{id_str}-track").into()))
                .relative()
                .flex_1()
                .size_full()
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    let (max_off, vp, content) = resolve_metrics(&sh_down);
                    if max_off <= 0.5 {
                        return;
                    }
                    if let Some(b) = FluentAnimator::anchor_bounds(track_key, cx) {
                        let (local, track_len) = if horizontal {
                            (
                                f32::from(ev.position.x - b.origin.x),
                                f32::from(b.size.width),
                            )
                        } else {
                            (
                                f32::from(ev.position.y - b.origin.y),
                                f32::from(b.size.height),
                            )
                        };
                        let track_len = track_len.max(1.0);
                        let thumb_len = (track_len * (vp / content)).clamp(MIN_THUMB, track_len);
                        let travel = (track_len - thumb_len).max(0.5);
                        let cur = if horizontal {
                            (-f32::from(sh_down.offset().x)).clamp(0.0, max_off)
                        } else {
                            (-f32::from(sh_down.offset().y)).clamp(0.0, max_off)
                        };
                        let thumb_start = (cur / max_off) * travel;
                        let thumb_end = thumb_start + thumb_len;

                        if local >= thumb_start && local <= thumb_end {
                            FluentAnimator::scroll_set_dragging(skey, true, local, cur, w, cx);
                        } else {
                            let delta = if local < thumb_start { -vp } else { vp };
                            if horizontal {
                                FluentAnimator::scroll_wheel(
                                    skey, delta, 0.0, true, true, false, w, cx,
                                );
                            } else {
                                FluentAnimator::scroll_wheel(
                                    skey, 0.0, delta, true, false, true, w, cx,
                                );
                            }
                        }
                    }
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, w, cx| {
                    let (dragging, origin, start_scroll) =
                        FluentAnimator::scroll_drag_state(skey, cx).unwrap_or((false, 0.0, 0.0));
                    if dragging && ev.pressed_button == Some(MouseButton::Left) {
                        let (max_off, vp, content) = resolve_metrics(&sh_move);
                        if max_off <= 0.5 {
                            return;
                        }
                        if let Some(b) = FluentAnimator::anchor_bounds(track_key, cx) {
                            let (local, track_len) = if horizontal {
                                (
                                    f32::from(ev.position.x - b.origin.x),
                                    f32::from(b.size.width),
                                )
                            } else {
                                (
                                    f32::from(ev.position.y - b.origin.y),
                                    f32::from(b.size.height),
                                )
                            };
                            let track_len = track_len.max(1.0);
                            let thumb_len =
                                (track_len * (vp / content)).clamp(MIN_THUMB, track_len);
                            let travel = (track_len - thumb_len).max(0.5);
                            let target = (start_scroll + ((local - origin) / travel) * max_off)
                                .clamp(0.0, max_off);
                            if horizontal {
                                FluentAnimator::scroll_set_immediate(
                                    skey,
                                    Some(target),
                                    None,
                                    w,
                                    cx,
                                );
                            } else {
                                FluentAnimator::scroll_set_immediate(
                                    skey,
                                    None,
                                    Some(target),
                                    w,
                                    cx,
                                );
                            }
                        }
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::scroll_set_dragging(skey, false, 0.0, 0.0, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::scroll_set_dragging(skey, false, 0.0, 0.0, w, cx);
                })
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            FluentAnimator::set_anchor_bounds(track_key, bounds, cx);
                        },
                        move |bounds, _, window, _| {
                            let (max_off, vp, content) = resolve_metrics(&sh_paint);
                            if max_off <= 0.5 {
                                return;
                            }
                            let cur = if horizontal {
                                (-f32::from(sh_paint.offset().x)).clamp(0.0, max_off)
                            } else {
                                (-f32::from(sh_paint.offset().y)).clamp(0.0, max_off)
                            };
                            let ratio = (cur / max_off).clamp(0.0, 1.0);
                            let mut transparent_border = thumb_color;
                            transparent_border.a = 0.0;

                            let mini_pad = 4.0 * (1.0 - expanded);

                            let thumb_bounds = if horizontal {
                                let track_w = f32::from(bounds.size.width);
                                if track_w <= 1.0 {
                                    return;
                                }
                                let base_len = (track_w * (vp / content)).clamp(MIN_THUMB, track_w);
                                let base_x =
                                    f32::from(bounds.origin.x) + ratio * (track_w - base_len);
                                let x0 = base_x + mini_pad;
                                let w = (base_len - 2.0 * mini_pad).max(4.0);
                                let bottom_y =
                                    f32::from(bounds.origin.y + bounds.size.height) - thumb_w - 1.0;
                                let center_y = f32::from(bounds.origin.y)
                                    + (f32::from(bounds.size.height) - thumb_w) * 0.5;
                                let y0 = lerpf(bottom_y, center_y, expanded);
                                Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + w), px(y0 + thumb_w)),
                                )
                            } else {
                                let track_h = f32::from(bounds.size.height);
                                if track_h <= 1.0 {
                                    return;
                                }
                                let base_len = (track_h * (vp / content)).clamp(MIN_THUMB, track_h);
                                let base_y =
                                    f32::from(bounds.origin.y) + ratio * (track_h - base_len);
                                let y0 = base_y + mini_pad;
                                let h = (base_len - 2.0 * mini_pad).max(4.0);
                                let right_x =
                                    f32::from(bounds.origin.x + bounds.size.width) - thumb_w - 1.0;
                                let center_x = f32::from(bounds.origin.x)
                                    + (f32::from(bounds.size.width) - thumb_w) * 0.5;
                                let x0 = lerpf(right_x, center_x, expanded);
                                Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + thumb_w), px(y0 + h)),
                                )
                            };

                            window.paint_quad(quad(
                                thumb_bounds,
                                Corners::all(px(thumb_w * 0.5)),
                                thumb_color,
                                Edges::default(),
                                transparent_border,
                                BorderStyle::Solid,
                            ));
                        },
                    )
                    .size_full(),
                );

            let mut bar = div()
                .id(self.id)
                .rounded(px(6.0))
                .bg(if has_overflow {
                    track_bg
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .on_hover(move |h, w, cx| FluentAnimator::scroll_set_bar_hovered(skey, *h, w, cx));

            if horizontal {
                bar = bar.h(px(BAR_SIZE));
                if self.overlay {
                    bar = bar.absolute().left_0().right_0().bottom_0();
                } else {
                    bar = bar.w(px(self.length));
                }
            } else {
                bar = bar.w(px(BAR_SIZE)).flex_col();
                if self.overlay {
                    bar = bar.absolute().top_0().bottom_0().right_0();
                } else {
                    bar = bar.h(px(self.length));
                }
            }

            if !has_overflow {
                return bar;
            }
            return bar.child(dec).child(track).child(inc);
        }

        // 2. Standalone ScrollBar — 1:1 port of `flux_scroll_bar.c` & `flux_scroll.c:238-415`.
        let minimum = self.minimum;
        let maximum = self.maximum.max(minimum);
        let range = (maximum - minimum).max(0.0);
        let clamped_value = self.value.clamp(minimum, maximum);
        let viewport_size = self.viewport_size.unwrap_or_else(|| {
            if range > 0.0 {
                let r = self.viewport_ratio as f64;
                range * r / (1.0 - r).max(0.05)
            } else {
                0.0
            }
        });
        let enabled = self.enabled;
        let small_change = self.small_change;
        let large_change = self.large_change;
        let indicator_mode = self.indicator_mode;
        let length = self.length;
        let on_change = self.on_change;

        let (is_hovered, hover_along, is_active, dec_pressed, inc_pressed) =
            ScrollBarStore::with_state(key, cx, |st| {
                st.min = minimum;
                st.max = maximum;
                st.small_change = small_change;
                st.large_change = large_change;
                st.enabled = enabled;
                st.on_change = on_change.clone();
                if !enabled {
                    st.release();
                    st.hovered = false;
                    st.hover_along = None;
                }
                if !st.dragging && !st.is_repeating_or_pressed() {
                    st.live_value = clamped_value;
                }
                (
                    st.hovered,
                    st.hover_along,
                    st.dragging || st.is_repeating_or_pressed(),
                    st.dec_pressed,
                    st.inc_pressed,
                )
            });

        let target_exp = if enabled && (is_hovered || is_active) {
            1.0
        } else {
            0.0
        };
        let expanded = FluentAnimator::step_exp_expansion(key, target_exp, window, cx);

        let is_touch = indicator_mode == ScrollBarIndicatorMode::Touch;
        let parts = compute_scroll_bar_parts(
            length,
            minimum,
            maximum,
            clamped_value,
            viewport_size,
            if is_touch { 0.0 } else { 1.0 },
        );

        // Exact `scroll_bar_palette` (`flux_scroll.c:248-259`)
        let (thumb_color, arrow_color_base, arrow_active_base, track_color_base) = if enabled {
            (
                colors.ctrl_strong_fill_default,
                colors.ctrl_strong_fill_default,
                colors.text_secondary,
                colors.subtle_fill_secondary,
            )
        } else {
            (
                colors.ctrl_strong_fill_disabled,
                colors.ctrl_strong_fill_disabled,
                colors.ctrl_strong_fill_disabled,
                colors.subtle_fill_secondary,
            )
        };

        let dec_hovered = enabled
            && hover_along
                .is_some_and(|a| a >= parts.dec_start && a < parts.dec_start + parts.dec_len);
        let inc_hovered = enabled
            && hover_along
                .is_some_and(|a| a >= parts.inc_start && a < parts.inc_start + parts.inc_len);

        let dec_arrow_color = if dec_pressed || dec_hovered {
            arrow_active_base
        } else {
            arrow_color_base
        }
        .opacity(expanded);
        let inc_arrow_color = if inc_pressed || inc_hovered {
            arrow_active_base
        } else {
            arrow_color_base
        }
        .opacity(expanded);

        let (bar_w, bar_h) = if horizontal {
            (length, BAR_SIZE)
        } else {
            (BAR_SIZE, length)
        };

        if indicator_mode == ScrollBarIndicatorMode::None {
            return div().id(self.id).w(px(bar_w)).h(px(bar_h)).flex_shrink_0();
        }

        let interactive_canvas = canvas(
            move |bounds: Bounds<Pixels>, window, _cx| {
                let hitbox = window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal);
                (bounds, hitbox)
            },
            move |bounds, (_, hitbox), window, _cx| {
                let bx = f32::from(bounds.origin.x);
                let by = f32::from(bounds.origin.y);
                let bw = f32::from(bounds.size.width);
                let bh = f32::from(bounds.size.height);
                let cur_len = if horizontal { bw } else { bh };
                let p = compute_scroll_bar_parts(
                    cur_len,
                    minimum,
                    maximum,
                    clamped_value,
                    viewport_size,
                    if is_touch { 0.0 } else { 1.0 },
                );

                // Paint track & thumb (`flux_scroll.c:297-361`)
                let mut transparent = thumb_color;
                transparent.a = 0.0;

                if is_touch {
                    if p.thumb_visible {
                        let len = p.thumb_len.max(TOUCH_MIN);
                        let rect = if horizontal {
                            let y0 = by + bh - TOUCH_WIDTH - TOUCH_MARGIN;
                            Bounds::from_corners(
                                point(px(bx + p.thumb_start), px(y0)),
                                point(px(bx + p.thumb_start + len), px(y0 + TOUCH_WIDTH)),
                            )
                        } else {
                            let x0 = bx + bw - TOUCH_WIDTH - TOUCH_MARGIN;
                            Bounds::from_corners(
                                point(px(x0), px(by + p.thumb_start)),
                                point(px(x0 + TOUCH_WIDTH), px(by + p.thumb_start + len)),
                            )
                        };
                        window.paint_quad(quad(
                            rect,
                            Corners::all(px(TOUCH_WIDTH * 0.5)),
                            thumb_color,
                            Edges::default(),
                            transparent,
                            BorderStyle::Solid,
                        ));
                    }
                } else {
                    if expanded > 0.005 {
                        let track_fill = track_color_base.opacity(expanded);
                        let mut tb = track_fill;
                        tb.a = 0.0;
                        window.paint_quad(quad(
                            bounds,
                            Corners::default(),
                            track_fill,
                            Edges::default(),
                            tb,
                            BorderStyle::Solid,
                        ));
                    }

                    if p.thumb_visible {
                        // Exact `scroll_bar_thumb_box` + `scroll_bar_inset` (`flux_scroll.c:277-295, 341-348`)
                        let across = if horizontal { bh } else { bw };
                        let box_size = THUMB_THIN + (across - THUMB_THIN) * expanded;
                        let box_offset =
                            (across - box_size) * 0.5 + THUMB_OFFSET * (1.0 - expanded);
                        let inset = THUMB_STROKE * 0.5;
                        let visual_cross = (box_size - THUMB_STROKE).max(0.0);
                        let visual_along = (p.thumb_len - THUMB_STROKE).max(0.0);
                        if visual_cross > 0.0 && visual_along > 0.0 {
                            let rect = if horizontal {
                                let x0 = bx + p.thumb_start + inset;
                                let y0 = by + box_offset + inset;
                                Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + visual_along), px(y0 + visual_cross)),
                                )
                            } else {
                                let x0 = bx + box_offset + inset;
                                let y0 = by + p.thumb_start + inset;
                                Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + visual_cross), px(y0 + visual_along)),
                                )
                            };
                            window.paint_quad(quad(
                                rect,
                                Corners::all(px((visual_cross * 0.5).min(THUMB_CORNER))),
                                thumb_color,
                                Edges::default(),
                                transparent,
                                BorderStyle::Solid,
                            ));
                        }
                    }
                }

                // Register window-level pointer handlers for drag & repeat (`flux_scroll_bar.c:144-189`)
                if enabled {
                    let origin_along = if horizontal { bx } else { by };
                    let free_travel = (p.track_len - p.thumb_len).max(0.0);

                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        let on_change = on_change.clone();
                        move |ev: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble
                                || ev.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            cx.stop_propagation();
                            let local = if horizontal {
                                f32::from(ev.position.x) - origin_along
                            } else {
                                f32::from(ev.position.y) - origin_along
                            };

                            if p.dec_len > 0.0
                                && local >= p.dec_start
                                && local < p.dec_start + p.dec_len
                            {
                                let (token, fire) = ScrollBarStore::with_state(key, cx, |st| {
                                    st.live_value = clamped_value;
                                    st.dec_pressed = true;
                                    st.repeat_gen = st.repeat_gen.wrapping_add(1);
                                    let tok = st.repeat_gen;
                                    (tok, st.step_value(RepeatAction::SmallDec))
                                });
                                if let Some((v, cb)) = fire {
                                    cb(v, window, cx);
                                }
                                spawn_sb_repeat_timer(
                                    key,
                                    token,
                                    RepeatAction::SmallDec,
                                    window,
                                    cx,
                                );
                                window.refresh();
                                return;
                            }
                            if p.inc_len > 0.0
                                && local >= p.inc_start
                                && local < p.inc_start + p.inc_len
                            {
                                let (token, fire) = ScrollBarStore::with_state(key, cx, |st| {
                                    st.live_value = clamped_value;
                                    st.inc_pressed = true;
                                    st.repeat_gen = st.repeat_gen.wrapping_add(1);
                                    let tok = st.repeat_gen;
                                    (tok, st.step_value(RepeatAction::SmallInc))
                                });
                                if let Some((v, cb)) = fire {
                                    cb(v, window, cx);
                                }
                                spawn_sb_repeat_timer(
                                    key,
                                    token,
                                    RepeatAction::SmallInc,
                                    window,
                                    cx,
                                );
                                window.refresh();
                                return;
                            }
                            if p.thumb_visible
                                && local >= p.thumb_start
                                && local < p.thumb_start + p.thumb_len
                            {
                                ScrollBarStore::with_state(key, cx, |st| {
                                    st.dragging = true;
                                    st.drag_origin = local;
                                    st.drag_value = clamped_value;
                                    st.live_value = clamped_value;
                                    st.on_change = on_change.clone();
                                });
                                window.refresh();
                                return;
                            }
                            if local >= p.large_dec_start
                                && local < p.large_dec_start + p.large_dec_len
                            {
                                let (token, fire) = ScrollBarStore::with_state(key, cx, |st| {
                                    st.live_value = clamped_value;
                                    st.large_dec_pressed = true;
                                    st.repeat_gen = st.repeat_gen.wrapping_add(1);
                                    let tok = st.repeat_gen;
                                    (tok, st.step_value(RepeatAction::LargeDec))
                                });
                                if let Some((v, cb)) = fire {
                                    cb(v, window, cx);
                                }
                                spawn_sb_repeat_timer(
                                    key,
                                    token,
                                    RepeatAction::LargeDec,
                                    window,
                                    cx,
                                );
                                window.refresh();
                                return;
                            }
                            if local >= p.large_inc_start
                                && local < p.large_inc_start + p.large_inc_len
                            {
                                let (token, fire) = ScrollBarStore::with_state(key, cx, |st| {
                                    st.live_value = clamped_value;
                                    st.large_inc_pressed = true;
                                    st.repeat_gen = st.repeat_gen.wrapping_add(1);
                                    let tok = st.repeat_gen;
                                    (tok, st.step_value(RepeatAction::LargeInc))
                                });
                                if let Some((v, cb)) = fire {
                                    cb(v, window, cx);
                                }
                                spawn_sb_repeat_timer(
                                    key,
                                    token,
                                    RepeatAction::LargeInc,
                                    window,
                                    cx,
                                );
                                window.refresh();
                            }
                        }
                    });

                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let over = hitbox.is_hovered(window);
                            let local = if horizontal {
                                f32::from(ev.position.x) - origin_along
                            } else {
                                f32::from(ev.position.y) - origin_along
                            };

                            let (need_refresh, drag_fire) =
                                ScrollBarStore::with_state(key, cx, |st| {
                                    let prev_h = st.hovered;
                                    let prev_local = st.hover_along;
                                    st.hovered = over;
                                    st.hover_along = if over { Some(local) } else { None };
                                    let mut refresh =
                                        prev_h != over || (over && prev_local != st.hover_along);

                                    let mut fire = None;
                                    if st.dragging {
                                        if !ev.dragging() {
                                            st.release();
                                            refresh = true;
                                        } else if free_travel > 0.0 && range > 0.0 {
                                            let offset = ((local - st.drag_origin) as f64
                                                / free_travel as f64)
                                                * range;
                                            if offset.is_finite() {
                                                let target = (st.drag_value + offset)
                                                    .clamp(minimum, maximum);
                                                if (target - st.live_value).abs() >= f64::EPSILON {
                                                    st.live_value = target;
                                                    fire =
                                                        st.on_change.clone().map(|cb| (target, cb));
                                                }
                                            }
                                        }
                                    }
                                    (refresh, fire)
                                });

                            if let Some((v, cb)) = drag_fire {
                                cb(v, window, cx);
                                window.refresh();
                            } else if need_refresh {
                                window.refresh();
                            }
                        }
                    });

                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                            let released = ScrollBarStore::with_state(key, cx, |st| st.release());
                            if released {
                                window.refresh();
                            }
                        }
                    });
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        let mut bar = div()
            .id(self.id)
            .relative()
            .w(px(bar_w))
            .h(px(bar_h))
            .flex_shrink_0()
            .child(interactive_canvas);

        // Paint arrow glyphs in Mouse mode when expanded > 0.005 (`flux_scroll.c:334-360`).
        if !is_touch && expanded > 0.005 {
            let dec_el = div()
                .absolute()
                .left(px(if horizontal { parts.dec_start } else { 0.0 }))
                .top(px(if horizontal { 0.0 } else { parts.dec_start }))
                .w(px(if horizontal { parts.dec_len } else { BAR_SIZE }))
                .h(px(if horizontal { BAR_SIZE } else { parts.dec_len }))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon(dec_glyph).size(8.0).color(dec_arrow_color));

            let inc_el = div()
                .absolute()
                .left(px(if horizontal { parts.inc_start } else { 0.0 }))
                .top(px(if horizontal { 0.0 } else { parts.inc_start }))
                .w(px(if horizontal { parts.inc_len } else { BAR_SIZE }))
                .h(px(if horizontal { BAR_SIZE } else { parts.inc_len }))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon(inc_glyph).size(8.0).color(inc_arrow_color));

            bar = bar.child(dec_el).child(inc_el);
        }

        bar
    }
}

pub fn scroll_bar(id: impl Into<ElementId>) -> ScrollBar {
    ScrollBar::new(id)
}

/// WinUI 3 `ScrollViewer` ported 1:1 from `vendor/fluxent`:
/// - `160ms` cubic ease-out (`1 - (1 - t)^3`) smooth wheel scrolling with mid-flight retargeting
///   (`flux_scroll_viewer.c:35-58`, `flux_input_scroll.c:615-652`)
/// - Immediate 1:1 tracking for precision touchpad pixel deltas (`ScrollDelta::Pixels`)
/// - Nested scroll chaining when a child reaches its scroll bounds
/// - Auto-hiding Fluent overlay scrollbars: first show is the slim indicator; the standard
///   bar opens on edge-hover (`24px`) or drag. Scroll activity holds the slim thumb for `0.6s`
///   then fades it over `0.4s` (`flux_scroll.c:18-25`) without widening it. Width eases with
///   `1 - exp(-dt * 16.0)`.
#[derive(IntoElement)]
pub struct ScrollViewer {
    id: ElementId,
    vertical: bool,
    horizontal: bool,
    fill: bool,
    flex_1: bool,
    height: Option<f32>,
    max_height: Option<f32>,
    pad_x: f32,
    pad_y: f32,
    scroll_handle: Option<ScrollHandle>,
    child: Option<AnyElement>,
}

impl ScrollViewer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            vertical: true,
            horizontal: false,
            fill: true,
            flex_1: false,
            height: None,
            max_height: None,
            pad_x: 0.0,
            pad_y: 0.0,
            scroll_handle: None,
            child: None,
        }
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Stretch inside a flex column (`flex_1().min_h_0().w_full()`).
    pub fn flex_1(mut self) -> Self {
        self.flex_1 = true;
        self.fill = false;
        self
    }

    pub fn h(mut self, height: f32) -> Self {
        self.height = Some(height);
        self.fill = false;
        self
    }

    pub fn max_h(mut self, max_height: f32) -> Self {
        self.max_height = Some(max_height);
        self.fill = false;
        self
    }

    pub fn p(mut self, pad: f32) -> Self {
        self.pad_x = pad;
        self.pad_y = pad;
        self
    }

    pub fn px(mut self, pad_x: f32) -> Self {
        self.pad_x = pad_x;
        self
    }

    pub fn py(mut self, pad_y: f32) -> Self {
        self.pad_y = pad_y;
        self
    }

    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Self {
        self.scroll_handle = Some(handle);
        self
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.child = Some(el.into_any_element());
        self
    }
}

/// Convert a GPUI `ScrollEvent` into `(dx, dy, smooth)` matching `flux_input.c:982-984`.
pub fn scroll_event_delta(ev: &ScrollEvent, allow_x: bool, allow_y: bool) -> (f32, f32, bool) {
    match ev.delta {
        ScrollDelta::Lines(pt) => {
            // Windows wheel typically reports 3.0 lines/detent -> 3 * 16 = 48px == FLUX_SCROLLBAR_SMALL_CHANGE
            let px_per_line = SCROLLBAR_SMALL_CHANGE / 3.0;
            let mut dx = -pt.x * px_per_line;
            let mut dy = -pt.y * px_per_line;
            if allow_x && !allow_y && dx == 0.0 {
                dx = dy;
                dy = 0.0;
            }
            (dx, dy, true)
        }
        ScrollDelta::Pixels(pt) => {
            let mut dx = -f32::from(pt.x);
            let mut dy = -f32::from(pt.y);
            if allow_x && !allow_y && dx == 0.0 {
                dx = dy;
                dy = 0.0;
            }
            (dx, dy, false)
        }
    }
}

impl RenderOnce for ScrollViewer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id_str = self.id.to_string();
        let skey = anim_key(&self.id);
        let handle = if let Some(h) = self.scroll_handle {
            FluentAnimator::bind_scroll_handle(skey, h.clone(), cx);
            h
        } else {
            FluentAnimator::scroll_handle(skey, cx)
        };

        let _ = FluentAnimator::step_scroll(skey, window, cx);

        let allow_x = self.horizontal;
        let allow_y = self.vertical;

        let mut content_wrap =
            div()
                .w_full()
                .min_h_full()
                .on_scroll(move |ev: &ScrollEvent, window, cx| {
                    let (dx, dy, smooth) = scroll_event_delta(ev, allow_x, allow_y);
                    if FluentAnimator::scroll_wheel(
                        skey, dx, dy, smooth, allow_x, allow_y, window, cx,
                    ) {
                        cx.stop_propagation();
                    }
                });

        if self.pad_x > 0.0 {
            content_wrap = content_wrap.px(px(self.pad_x));
        }
        if self.pad_y > 0.0 {
            content_wrap = content_wrap.py(px(self.pad_y));
        }
        if let Some(child) = self.child {
            content_wrap = content_wrap.child(child);
        }

        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-vp").into()))
            .track_scroll(&handle)
            .child(content_wrap);

        if allow_x && allow_y {
            viewport = viewport.overflow_scroll();
        } else if allow_y {
            viewport = viewport.overflow_y_scroll();
        } else if allow_x {
            viewport = viewport.overflow_x_scroll();
        }

        if let Some(h) = self.height {
            viewport = viewport.w_full().h(px(h));
        } else if let Some(mh) = self.max_height {
            viewport = viewport.w_full().max_h(px(mh));
        } else {
            viewport = viewport.size_full();
        }

        let sh_edge = handle.clone();
        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                let b = sh_edge.bounds();
                let mut edge = 0.0f32;
                if allow_y && f32::from(b.size.width) > 1.0 {
                    let dist = f32::from(b.right() - ev.position.x);
                    if dist >= 0.0 && dist < SCROLL_EDGE_HOVER_PX {
                        edge = edge.max(1.0 - dist / SCROLL_EDGE_HOVER_PX);
                    }
                }
                if allow_x && f32::from(b.size.height) > 1.0 {
                    let dist = f32::from(b.bottom() - ev.position.y);
                    if dist >= 0.0 && dist < SCROLL_EDGE_HOVER_PX {
                        edge = edge.max(1.0 - dist / SCROLL_EDGE_HOVER_PX);
                    }
                }
                FluentAnimator::scroll_set_edge_hover(skey, edge, window, cx);
            })
            .on_hover(move |hovered, window, cx| {
                if !hovered {
                    FluentAnimator::scroll_set_edge_hover(skey, 0.0, window, cx);
                }
            })
            .child(viewport);

        if self.flex_1 {
            root = root.flex_1().min_h_0().w_full();
        } else if let Some(h) = self.height {
            root = root.w_full().h(px(h));
        } else if let Some(mh) = self.max_height {
            root = root.w_full().max_h(px(mh));
        } else if self.fill {
            root = root.size_full();
        } else {
            root = root.w_full();
        }

        if allow_y {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-vbar").into()))
                    .horizontal(false)
                    .overlay(true)
                    .scroll_key(skey)
                    .scroll_handle(handle.clone(), 0.0, 0.0),
            );
        }
        if allow_x {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-hbar").into()))
                    .horizontal(true)
                    .overlay(true)
                    .scroll_key(skey)
                    .scroll_handle(handle, 0.0, 0.0),
            );
        }

        root
    }
}

pub fn scroll_viewer(id: impl Into<ElementId>) -> ScrollViewer {
    ScrollViewer::new(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_bar_parts_match_flux_scroll_geom_h() {
        // Vertical bar height 200, range 0..1000, viewport 200, value 200, mouse mode (expanded=1.0)
        // track_len = 200 - 24 = 176
        // thumb_len = max(30, 176 * 200 / (200 + 1000)) = max(30, 29.333) = 30.0
        // pct = 200 / 1000 = 0.2 -> thumb_off = (176 - 30) * 0.2 = 29.2
        let p = compute_scroll_bar_parts(200.0, 0.0, 1000.0, 200.0, 200.0, 1.0);
        assert!(p.thumb_visible);
        assert_eq!(p.dec_start, 0.0);
        assert_eq!(p.dec_len, 12.0);
        assert_eq!(p.inc_start, 188.0);
        assert_eq!(p.inc_len, 12.0);
        assert_eq!(p.track_start, 12.0);
        assert_eq!(p.track_len, 176.0);
        assert!((p.thumb_len - 30.0).abs() < 0.01);
        assert!((p.thumb_start - (12.0 + 29.2)).abs() < 0.01);
        assert!((p.large_dec_len - 29.2).abs() < 0.01);

        // Horizontal bar width 300, range 0..500, viewport 100, value 0
        // track_len = 300 - 24 = 276
        // thumb_len = 276 * 100 / 600 = 46.0
        let ph = compute_scroll_bar_parts(300.0, 0.0, 500.0, 0.0, 100.0, 1.0);
        assert!(ph.thumb_visible);
        assert!((ph.thumb_len - 46.0).abs() < 0.01);
        assert_eq!(ph.thumb_start, 12.0);
    }
}
