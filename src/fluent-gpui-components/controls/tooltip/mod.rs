type TooltipEvent = Box<dyn FnOnce(&mut Window, &mut App)>;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, Font, FontFeatures, FontStyle, FontWeight,
    Global, InteractiveElement, IntoElement, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels,
    Point, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Subscription, TextRun,
    Window, anchored, canvas, deferred, div, point, px, size,
};

use crate::controls::primitives::{
    PopupPlacement, compute_popup_position, inner_border_surface_layer,
};
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, FluentThemeColors};
use crate::typography::UI_FONT_FAMILY;

// Exact WinUI 3 / `vendor/fluxent` ToolTip constants
// (`flux_tooltip.h:12-21`, `flux_tooltip.c:17`, `flux_app.c:45`).
pub const TOOLTIP_DELAY_MS: u64 = 800;
pub const TOOLTIP_RESHOW_WINDOW_SECS: f64 = 0.500;
pub const TOOLTIP_MAX_WIDTH: f32 = 320.0;
pub const TOOLTIP_FONT_SIZE: f32 = 12.0;
pub const TOOLTIP_LINE_HEIGHT: f32 = 16.0;
pub const TOOLTIP_PAD_LEFT: f32 = 9.0;
pub const TOOLTIP_PAD_TOP: f32 = 6.0;
pub const TOOLTIP_PAD_RIGHT: f32 = 9.0;
pub const TOOLTIP_PAD_BOTTOM: f32 = 8.0;
pub const TOOLTIP_CORNER_RADIUS: f32 = 4.0;
pub const TOOLTIP_CURSOR_ANCHOR_H: f32 = 20.0;
const TOOLTIP_FADE_SECS: f64 = 0.083;

/// Global ToolTip coordinator ported 1-to-1 from `struct FluxTooltip`
/// (`vendor/fluxent/src/popup/flux_tooltip.c` + `src/app/flux_app.c`):
/// - `800ms` initial hover delay (`FLUX_TOOLTIP_DELAY_MS`)
/// - `500ms` quick-reshow window (`TOOLTIP_RESHOW_WINDOW_MS`) & instant switch while visible
/// - Pointer position updates anchor while waiting, freezes once visible
/// - Dismisses on pointer leave, any mouse down, or any keystroke
pub struct TooltipManager {
    hovered_key: Option<u64>,
    text: Option<SharedString>,
    anchor_cursor: Point<Pixels>,
    is_visible: bool,
    open_time: f64,
    last_dismiss_time: Option<f64>,
    timer_gen: u64,
    _key_sub: Option<Subscription>,
}

impl Global for TooltipManager {}

impl Default for TooltipManager {
    fn default() -> Self {
        Self {
            hovered_key: None,
            text: None,
            anchor_cursor: point(px(0.0), px(0.0)),
            is_visible: false,
            open_time: 0.0,
            last_dismiss_time: None,
            timer_gen: 0,
            _key_sub: None,
        }
    }
}

impl TooltipManager {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            // Exact `app_key` (`flux_app.c:713`): any keystroke dismisses an active/pending tooltip.
            let sub = cx.intercept_keystrokes(|_ev, window, cx| {
                if Self::dismiss_active(cx) {
                    window.refresh();
                }
            });
            let mut mgr = Self::default();
            mgr._key_sub = Some(sub);
            cx.set_global(mgr);
        }
        cx.global_mut::<Self>()
    }

    /// Dismiss any visible or pending tooltip (`flux_tooltip_dismiss`, `flux_tooltip.c:153-157`).
    /// Keeps `hovered_key` intact so minor pointer movement after a click does not re-open the
    /// tooltip until the pointer leaves and re-enters the target.
    pub fn dismiss(window: &mut Window, cx: &mut App) {
        if Self::dismiss_active(cx) {
            window.refresh();
        }
    }

    fn dismiss_active(cx: &mut App) -> bool {
        if !cx.has_global::<Self>() {
            return false;
        }
        let now = FluentAnimator::global(cx).now();
        let mgr = cx.global_mut::<Self>();
        mgr.timer_gen = mgr.timer_gen.wrapping_add(1);
        if mgr.is_visible {
            mgr.is_visible = false;
            mgr.last_dismiss_time = Some(now);
            return true;
        }
        false
    }

    fn should_reshow(&self, now: f64) -> bool {
        self.is_visible
            || self
                .last_dismiss_time
                .is_some_and(|t| (now - t) < TOOLTIP_RESHOW_WINDOW_SECS)
    }

    /// Handle hover enter (`flux_tooltip_hover`, `flux_tooltip.c:130-151`).
    fn hover_enter(
        key: u64,
        text: SharedString,
        cursor: Point<Pixels>,
        delay_ms: u64,
        window: &mut Window,
        cx: &mut App,
    ) {
        if text.is_empty() {
            Self::hover_leave(key, window, cx);
            return;
        }
        let now = FluentAnimator::global(cx).now();
        let (show_now, token) = {
            let mgr = Self::ensure(cx);
            if mgr.hovered_key == Some(key) && mgr.text.as_ref().is_some_and(|t| t == &text) {
                if !mgr.is_visible {
                    mgr.anchor_cursor = cursor;
                }
                return;
            }

            let quick = mgr.should_reshow(now);
            mgr.hovered_key = Some(key);
            mgr.text = Some(text);
            mgr.anchor_cursor = cursor;
            mgr.timer_gen = mgr.timer_gen.wrapping_add(1);
            let token = mgr.timer_gen;

            if quick || delay_ms == 0 {
                mgr.is_visible = true;
                mgr.open_time = now;
                (true, token)
            } else {
                mgr.is_visible = false;
                (false, token)
            }
        };

        if show_now {
            FluentAnimator::schedule_frame(window, cx);
            window.refresh();
            return;
        }

        window
            .spawn(cx, async move |async_cx| {
                async_cx
                    .background_executor()
                    .timer(Duration::from_millis(delay_ms))
                    .await;
                let _ = async_cx.update(|window, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let show = {
                        let mgr = TooltipManager::ensure(cx);
                        if mgr.timer_gen == token && mgr.hovered_key == Some(key) && !mgr.is_visible
                        {
                            mgr.is_visible = true;
                            mgr.open_time = now;
                            true
                        } else {
                            false
                        }
                    };
                    if show {
                        FluentAnimator::schedule_frame(window, cx);
                        window.refresh();
                    }
                });
            })
            .detach();
    }

    fn hover_move(key: u64, cursor: Point<Pixels>, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let mgr = cx.global_mut::<Self>();
        if mgr.hovered_key == Some(key) && !mgr.is_visible {
            mgr.anchor_cursor = cursor;
        }
    }

    fn hover_leave(key: u64, window: &mut Window, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let now = FluentAnimator::global(cx).now();
        let changed = {
            let mgr = cx.global_mut::<Self>();
            if mgr.hovered_key != Some(key) {
                return;
            }
            mgr.timer_gen = mgr.timer_gen.wrapping_add(1);
            let was_visible = mgr.is_visible;
            if was_visible {
                mgr.is_visible = false;
                mgr.last_dismiss_time = Some(now);
            }
            mgr.hovered_key = None;
            mgr.text = None;
            was_visible
        };
        if changed {
            window.refresh();
        }
    }
}

/// Measure wrapped tooltip box size and whether it fits on a single line,
/// matching `tooltip_measure_content` (`flux_tooltip.c:161-183`).
fn measure_tooltip_box(window: &Window, text: &str) -> (f32, f32, bool) {
    let max_text_w = TOOLTIP_MAX_WIDTH - TOOLTIP_PAD_LEFT - TOOLTIP_PAD_RIGHT;
    if text.is_empty() {
        return (
            TOOLTIP_PAD_LEFT + TOOLTIP_PAD_RIGHT,
            TOOLTIP_PAD_TOP + TOOLTIP_PAD_BOTTOM,
            true,
        );
    }

    let font = Font {
        family: SharedString::from(UI_FONT_FAMILY),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };

    let measure_run = |s: &str| -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let run = TextRun {
            len: s.len(),
            font: font.clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window.text_system().shape_line(
            SharedString::from(s.to_string()),
            px(TOOLTIP_FONT_SIZE),
            &[run],
            None,
        );
        f32::from(shaped.width())
    };

    let space_w = measure_run(" ");
    let mut max_line_w: f32 = 0.0;
    let mut lines: usize = 0;

    for para in text.split('\n') {
        if para.is_empty() {
            lines += 1;
            continue;
        }
        let full_w = measure_run(para);
        if full_w <= max_text_w {
            max_line_w = max_line_w.max(full_w);
            lines += 1;
            continue;
        }
        let mut cur_w: f32 = 0.0;
        let mut has_word = false;
        for word in para.split_whitespace() {
            let ww = measure_run(word);
            if !has_word {
                cur_w = ww;
                has_word = true;
            } else if cur_w + space_w + ww <= max_text_w {
                cur_w += space_w + ww;
            } else {
                max_line_w = max_line_w.max(cur_w.min(max_text_w));
                lines += 1;
                cur_w = ww;
            }
        }
        if has_word {
            max_line_w = max_line_w.max(cur_w.min(max_text_w));
            lines += 1;
        } else {
            lines += 1;
        }
    }

    let line_count = lines.max(1);
    let w = (max_line_w.ceil() + TOOLTIP_PAD_LEFT + TOOLTIP_PAD_RIGHT).min(TOOLTIP_MAX_WIDTH);
    let h = (line_count as f32) * TOOLTIP_LINE_HEIGHT + TOOLTIP_PAD_TOP + TOOLTIP_PAD_BOTTOM;
    (w, h, line_count == 1)
}

fn build_tooltip_surface(
    text: SharedString,
    alpha: f32,
    single_line: bool,
    colors: &FluentThemeColors,
) -> AnyElement {
    let mut el = div()
        .occlude()
        .relative()
        .opacity(alpha)
        .max_w(px(TOOLTIP_MAX_WIDTH))
        .pl(px(TOOLTIP_PAD_LEFT))
        .pt(px(TOOLTIP_PAD_TOP))
        .pr(px(TOOLTIP_PAD_RIGHT))
        .pb(px(TOOLTIP_PAD_BOTTOM))
        .rounded(px(TOOLTIP_CORNER_RADIUS))
        .shadow_sm()
        .text_size(px(TOOLTIP_FONT_SIZE))
        .line_height(px(TOOLTIP_LINE_HEIGHT))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.text_primary)
        .child(inner_border_surface_layer(
            colors.flyout_background,
            colors.flyout_border,
            Corners::all(px(TOOLTIP_CORNER_RADIUS)),
            Edges::all(true),
        ));
    if single_line {
        el = el.whitespace_nowrap();
    }
    el.child(text).into_any_element()
}

/// Hover-triggered WinUI 3 `ToolTip` wrapper ported 1-to-1 from
/// `vendor/fluxent/src/popup/flux_tooltip.c` + `vendor/fluxent/src/app/flux_app.c`.
///
/// Wraps any element (`with_tooltip(id, child, text)`), showing a floating Fluent tooltip
/// after `800ms` of hover (or immediately within the `500ms` quick-reshow window), anchored
/// `4px` below the `20px` cursor box with automatic viewport flipping and clamping.
#[derive(IntoElement)]
pub struct ToolTipHost {
    settings: Option<crate::TemplateSettingsHandle<ToolTipTemplateSettings>>,
    id: ElementId,
    child: AnyElement,
    text: SharedString,
    placement: PopupPlacement,
    anchor_to_element: bool,
    placement_rect: Option<Bounds<Pixels>>,
    open: Option<bool>,
    offset: Point<Pixels>,
    opened: Option<TooltipEvent>,
    closed: Option<TooltipEvent>,
    delay_ms: u64,
    enabled: bool,
}

impl ToolTipHost {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<ToolTipTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(
        id: impl Into<ElementId>,
        child: impl IntoElement,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            settings: None,
            id: id.into(),
            child: child.into_any_element(),
            text: text.into(),
            placement: PopupPlacement::Bottom,
            anchor_to_element: false,
            placement_rect: None,
            open: None,
            offset: Default::default(),
            opened: None,
            closed: None,
            delay_ms: TOOLTIP_DELAY_MS,
            enabled: true,
        }
    }

    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn anchor_to_element(mut self, anchor_to_element: bool) -> Self {
        self.anchor_to_element = anchor_to_element;
        self
    }

    pub fn placement_rect(mut self, rect: Bounds<Pixels>) -> Self {
        self.placement_rect = Some(rect);
        self
    }
    pub fn open(mut self, yes: bool) -> Self {
        self.open = Some(yes);
        self
    }
    pub fn horizontal_offset(mut self, x: f32) -> Self {
        self.offset.x = px(x);
        self
    }
    pub fn vertical_offset(mut self, y: f32) -> Self {
        self.offset.y = px(y);
        self
    }
    pub fn on_opened(mut self, callback: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.opened = Some(Box::new(callback));
        self
    }
    pub fn on_closed(mut self, callback: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.closed = Some(Box::new(callback));
        self
    }
    pub fn delay_ms(mut self, delay_ms: u64) -> Self {
        self.delay_ms = delay_ms;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl RenderOnce for ToolTipHost {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let anchor_key = anim_key(&self.id);
        // Ownership is scoped to this mount, not the public ID. A pending
        // timer cannot leak across windows or reopen a replacement target.
        let state = window.use_keyed_state(("tooltip", anchor_key), cx, |_, cx| {
            let owner = anim_key(&("tooltip-owner", cx.entity_id()).into());
            cx.on_release(move |_, cx| {
                if cx.has_global::<TooltipManager>() {
                    let manager = cx.global_mut::<TooltipManager>();
                    if manager.hovered_key == Some(owner) {
                        manager.timer_gen = manager.timer_gen.wrapping_add(1);
                        manager.hovered_key = None;
                        manager.text = None;
                        manager.is_visible = false;
                    }
                }
            })
            .detach();
            (owner, std::cell::Cell::new(false))
        });
        let key = state.read(cx).0;
        if !self.enabled || self.text.is_empty() {
            if state.read(cx).1.replace(false)
                && let Some(cb) = self.closed
            {
                window.defer(cx, cb);
            }
            if cx
                .try_global::<TooltipManager>()
                .is_some_and(|m| m.hovered_key == Some(key))
            {
                window.defer(cx, move |w, cx| {
                    if cx
                        .try_global::<TooltipManager>()
                        .is_some_and(|m| m.hovered_key == Some(key))
                    {
                        TooltipManager::hover_leave(key, w, cx);
                    }
                });
            }
            return self.child;
        }
        let text = self.text;
        let delay_ms = self.delay_ms;
        let colors = cx.fluent_theme().colors.clone();
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let visible_info = cx.try_global::<TooltipManager>().and_then(|mgr| {
            if mgr.is_visible && mgr.hovered_key == Some(key) {
                Some((
                    mgr.text.clone().unwrap_or_else(|| text.clone()),
                    mgr.anchor_cursor,
                    mgr.open_time,
                ))
            } else {
                None
            }
        });

        let visible_info = match self.open {
            Some(true) => Some((
                text.clone(),
                window.mouse_position(),
                now - TOOLTIP_FADE_SECS,
            )),
            Some(false) => None,
            None => visible_info,
        };
        let visible = visible_info.is_some();
        if state.read(cx).1.replace(visible) != visible
            && let Some(cb) = if visible { self.opened } else { self.closed }
        {
            window.defer(cx, cb);
        }
        let text_for_hover = text.clone();
        let mut host = div()
            .id(self.id)
            .relative()
            .on_hover(move |&hovered, window, cx| {
                if hovered && !window.last_input_was_touch() {
                    let cursor = window.mouse_position();
                    TooltipManager::hover_enter(
                        key,
                        text_for_hover.clone(),
                        cursor,
                        delay_ms,
                        window,
                        cx,
                    );
                } else {
                    TooltipManager::hover_leave(key, window, cx);
                }
            })
            .on_mouse_move(move |ev: &MouseMoveEvent, _window, cx| {
                TooltipManager::hover_move(key, ev.position, cx);
            })
            .capture_any_mouse_down(move |_: &MouseDownEvent, window, cx| {
                TooltipManager::dismiss(window, cx);
            })
            .on_mouse_down_out(move |_: &MouseDownEvent, window, cx| {
                let is_mine = cx
                    .try_global::<TooltipManager>()
                    .is_some_and(|m| m.hovered_key == Some(key));
                if is_mine {
                    TooltipManager::dismiss(window, cx);
                }
            })
            .child(self.child);

        if self.anchor_to_element {
            host = host.child(
                div().absolute().inset_0().child(
                    canvas(
                        move |bounds, _, cx| {
                            FluentAnimator::set_anchor_bounds(anchor_key, bounds, cx);
                        },
                        |_, _, _, _| {},
                    )
                    .size_full(),
                ),
            );
        }

        if let Some((tip_text, cursor_pos, open_time)) = visible_info {
            let alpha = if !animate {
                1.0
            } else {
                let elapsed = (now - open_time).max(0.0);
                if elapsed < TOOLTIP_FADE_SECS {
                    FluentAnimator::schedule_frame(window, cx);
                    (elapsed / TOOLTIP_FADE_SECS).clamp(0.0, 1.0) as f32
                } else {
                    1.0
                }
            };

            let (tip_w, tip_h, single_line) = measure_tooltip_box(window, tip_text.as_ref());
            let anchor = if self.anchor_to_element {
                FluentAnimator::anchor_bounds(anchor_key, cx).unwrap_or(Bounds {
                    origin: cursor_pos,
                    size: size(px(0.0), px(TOOLTIP_CURSOR_ANCHOR_H)),
                })
            } else {
                Bounds {
                    origin: cursor_pos,
                    size: size(px(0.0), px(TOOLTIP_CURSOR_ANCHOR_H)),
                }
            };
            let pos = compute_popup_position(
                self.placement_rect.unwrap_or(anchor),
                tip_w,
                tip_h,
                self.placement,
                window.viewport_size(),
            );
            let placement = self.settings.map(|h| h.bind(anchor_key, window));
            let surface = build_tooltip_surface(tip_text, alpha, single_line, &colors);
            let offset = self.offset;
            let surface = div()
                .child(surface)
                .on_children_prepainted(move |children, _, _| {
                    if let (Some(writer), Some(bounds)) = (&placement, children.first()) {
                        writer.set(ToolTipTemplateSettings {
                            bounds: *bounds,
                            from_horizontal_offset: offset.x.into(),
                            from_vertical_offset: offset.y.into(),
                        });
                    }
                });
            host = host.child(
                deferred(
                    anchored()
                        .position(point(px(pos.x), px(pos.y)) + self.offset)
                        .snap_to_window()
                        .child(surface),
                )
                .with_priority(100),
            );
        }

        host.into_any_element()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolTipTemplateSettings {
    pub from_horizontal_offset: f32,
    pub from_vertical_offset: f32,
    pub bounds: Bounds<gpui::Pixels>,
}

/// Attach a hover-triggered WinUI 3 `ToolTip` to any GPUI element (matching `xtk_tooltip`).
pub fn with_tooltip(
    id: impl Into<ElementId>,
    child: impl IntoElement,
    text: impl Into<SharedString>,
) -> ToolTipHost {
    ToolTipHost::new(id, child, text)
}

/// Standalone WinUI 3 `ToolTip` surface element matching `flux_tooltip.h` / `flux_tooltip.c`.
#[derive(IntoElement)]
pub struct ToolTip {
    text: SharedString,
}

impl ToolTip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for ToolTip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (_, _, single_line) = measure_tooltip_box(window, self.text.as_ref());
        let colors = &cx.fluent_theme().colors;
        build_tooltip_surface(self.text, 1.0, single_line, colors)
    }
}

pub fn tooltip(text: impl Into<SharedString>) -> ToolTip {
    ToolTip::new(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_constants_match_flux_tooltip_h() {
        assert_eq!(TOOLTIP_DELAY_MS, 800);
        assert!((TOOLTIP_RESHOW_WINDOW_SECS - 0.5).abs() < 1e-9);
        assert_eq!(TOOLTIP_MAX_WIDTH, 320.0);
        assert_eq!(TOOLTIP_FONT_SIZE, 12.0);
        assert_eq!(TOOLTIP_PAD_LEFT, 9.0);
        assert_eq!(TOOLTIP_PAD_TOP, 6.0);
        assert_eq!(TOOLTIP_PAD_RIGHT, 9.0);
        assert_eq!(TOOLTIP_PAD_BOTTOM, 8.0);
        assert_eq!(TOOLTIP_CORNER_RADIUS, 4.0);
        assert_eq!(TOOLTIP_CURSOR_ANCHOR_H, 20.0);
    }

    #[test]
    fn tooltip_reshow_window_matches_flux_tooltip_c() {
        let mut mgr = TooltipManager::default();
        assert!(!mgr.should_reshow(10.0));

        mgr.is_visible = true;
        assert!(mgr.should_reshow(10.0));

        mgr.is_visible = false;
        mgr.last_dismiss_time = Some(10.0);
        assert!(mgr.should_reshow(10.2));
        assert!(mgr.should_reshow(10.499));
        assert!(!mgr.should_reshow(10.5));
        assert!(!mgr.should_reshow(11.0));
    }

    #[test]
    fn cursor_anchored_tooltip_positions_below_cursor_and_flips_near_bottom() {
        let viewport = size(px(1000.0), px(600.0));
        let cursor_anchor = Bounds {
            origin: point(px(300.0), px(200.0)),
            size: size(px(0.0), px(TOOLTIP_CURSOR_ANCHOR_H)),
        };
        let pos =
            compute_popup_position(cursor_anchor, 180.0, 30.0, PopupPlacement::Bottom, viewport);
        assert_eq!(pos.final_placement, PopupPlacement::Bottom);
        assert_eq!(pos.x, 300.0 - 90.0);
        assert_eq!(pos.y, 200.0 + 20.0 + 4.0);

        let bottom_cursor = Bounds {
            origin: point(px(300.0), px(560.0)),
            size: size(px(0.0), px(TOOLTIP_CURSOR_ANCHOR_H)),
        };
        let flipped =
            compute_popup_position(bottom_cursor, 180.0, 30.0, PopupPlacement::Bottom, viewport);
        assert_eq!(flipped.final_placement, PopupPlacement::Top);
        assert_eq!(flipped.x, 300.0 - 90.0);
        assert_eq!(flipped.y, 560.0 - 30.0 - 4.0);
    }
}
