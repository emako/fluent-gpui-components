use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, FocusHandle, FontWeight, Global, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, PathBuilder, Pixels, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled, Window, canvas, div, point, px, relative,
};

use crate::controls::interaction::{control_hover_press, focus_ring_overlay};
use crate::controls::primitives::inner_border_surface_layer;
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

/// InfoBar severity matching `FluxInfoBarSeverity` / `oxent::InfoBarSeverity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InfoBarSeverity {
    #[default]
    Informational,
    Success,
    Warning,
    Error,
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

// Exact WinUI 3 / `vendor/fluxent` InfoBar metrics
// (`flux_info_bar_record.c:6-17`, `flux_info_bar.c:19-24`).
const IB_MIN_HEIGHT: f32 = 48.0;
const IB_PAD_LEFT: f32 = 16.0;
const IB_PAD_RIGHT_CLOSE: f32 = 55.0;
const IB_ICON_TOP: f32 = 16.0;
const IB_ICON_SIZE: f32 = 16.0;
const IB_ICON_GAP: f32 = 14.0;
const IB_TEXT_TOP: f32 = 14.0;
const IB_MSG_GAP: f32 = 12.0;
const IB_MSG_VERTICAL_GAP: f32 = 4.0;
const IB_TEXT_FONT: f32 = 14.0;
const IB_LINE_HEIGHT: f32 = 20.0;
const IB_CLOSE_SIZE: f32 = 38.0;
const IB_CLOSE_MARGIN: f32 = 5.0;
const IB_CLOSE_FONT: f32 = 16.0;

struct InfoBarState {
    focus_handle: FocusHandle,
    was_focused: bool,
    keyboard_focus: bool,
}

impl InfoBarState {
    fn new(cx: &mut App) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            was_focused: false,
            keyboard_focus: false,
        }
    }
}

#[derive(Default)]
struct InfoBarStore {
    states: HashMap<u64, InfoBarState>,
}

impl Global for InfoBarStore {}

impl InfoBarStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut InfoBarState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = InfoBarState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let st = cx.global_mut::<Self>().states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Paint a filled disc centered at `(cx, cy)` with radius `r`.
fn paint_disc(cx: f32, cy: f32, r: f32, color: Hsla, window: &mut Window) {
    if r <= 0.0 || color.a <= 0.0 {
        return;
    }
    let steps = if r >= 4.0 { 36usize } else { 18usize };
    let mut pb = PathBuilder::fill();
    for i in 0..steps {
        let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
        if i == 0 {
            pb.move_to(pt);
        } else {
            pb.line_to(pt);
        }
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// Paint a round-capped line segment (capsule) from `(x0, y0)` to `(x1, y1)` with stroke `width`.
fn paint_capsule(x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Hsla, window: &mut Window) {
    let half = width * 0.5;
    if half <= 0.0 || color.a <= 0.0 {
        return;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = dx.hypot(dy);
    if len <= 1e-4 {
        paint_disc(x0, y0, half, color, window);
        return;
    }
    let base_angle = dy.atan2(dx);
    let cap_steps = 10usize;
    let mut pb = PathBuilder::fill();

    // Semicircle around `(x1, y1)` from `base_angle - PI/2` to `base_angle + PI/2`
    let mut first = true;
    for i in 0..=cap_steps {
        let a = base_angle - std::f32::consts::FRAC_PI_2
            + (i as f32 / cap_steps as f32) * std::f32::consts::PI;
        let pt = point(px(x1 + half * a.cos()), px(y1 + half * a.sin()));
        if first {
            pb.move_to(pt);
            first = false;
        } else {
            pb.line_to(pt);
        }
    }
    // Semicircle around `(x0, y0)` from `base_angle + PI/2` to `base_angle + 3*PI/2`
    for i in 0..=cap_steps {
        let a = base_angle
            + std::f32::consts::FRAC_PI_2
            + (i as f32 / cap_steps as f32) * std::f32::consts::PI;
        pb.line_to(point(px(x0 + half * a.cos()), px(y0 + half * a.sin())));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// Paint the exact WinUI 3 `StatusCircleInner` + `StatusCircle{Info,Checkmark,Exclamation,ErrorX}`
/// badge (`flux_info_bar_record.c:16, 27, 102-103`) at 16x16 logical pixels.
fn paint_severity_badge(
    bounds: Bounds<Pixels>,
    severity: InfoBarSeverity,
    icon_bg: Hsla,
    icon_fg: Hsla,
    window: &mut Window,
) {
    let x0 = f32::from(bounds.origin.x);
    let y0 = f32::from(bounds.origin.y);
    let s = f32::from(bounds.size.width)
        .min(f32::from(bounds.size.height))
        .max(0.0);
    if s < 2.0 {
        return;
    }
    let scale = s / 16.0;
    let cx = x0 + f32::from(bounds.size.width) * 0.5;
    let cy = y0 + f32::from(bounds.size.height) * 0.5;
    let ox = cx - 8.0 * scale;
    let oy = cy - 8.0 * scale;

    // Outer solid circle (`IB_ICON_BG_GLYPH = U+F136`)
    paint_disc(cx, cy, 8.0 * scale, icon_bg, window);

    // Inner glyph (`U+F13F`, `U+F13E`, `U+F13C`, `U+F13D`)
    match severity {
        InfoBarSeverity::Informational => {
            // Crisp `i`: top dot + vertical stem
            paint_disc(
                ox + 8.0 * scale,
                oy + 4.65 * scale,
                0.85 * scale,
                icon_fg,
                window,
            );
            paint_capsule(
                ox + 8.0 * scale,
                oy + 7.25 * scale,
                ox + 8.0 * scale,
                oy + 11.45 * scale,
                1.35 * scale,
                icon_fg,
                window,
            );
        }
        InfoBarSeverity::Success => {
            // Crisp checkmark `✓`
            let p0 = (ox + 4.6 * scale, oy + 8.2 * scale);
            let p1 = (ox + 6.95 * scale, oy + 10.55 * scale);
            let p2 = (ox + 11.5 * scale, oy + 5.65 * scale);
            paint_capsule(p0.0, p0.1, p1.0, p1.1, 1.35 * scale, icon_fg, window);
            paint_capsule(p1.0, p1.1, p2.0, p2.1, 1.35 * scale, icon_fg, window);
        }
        InfoBarSeverity::Warning => {
            // Crisp `!`: vertical stem + bottom dot
            paint_capsule(
                ox + 8.0 * scale,
                oy + 4.55 * scale,
                ox + 8.0 * scale,
                oy + 8.75 * scale,
                1.35 * scale,
                icon_fg,
                window,
            );
            paint_disc(
                ox + 8.0 * scale,
                oy + 11.35 * scale,
                0.85 * scale,
                icon_fg,
                window,
            );
        }
        InfoBarSeverity::Error => {
            // Crisp `✕`: two crossed diagonals
            let a = 5.45 * scale;
            let b = 10.55 * scale;
            paint_capsule(
                ox + a,
                oy + a,
                ox + b,
                oy + b,
                1.35 * scale,
                icon_fg,
                window,
            );
            paint_capsule(
                ox + b,
                oy + a,
                ox + a,
                oy + b,
                1.35 * scale,
                icon_fg,
                window,
            );
        }
    }
}

/// WinUI 3 `InfoBar` ported 1-to-1 from
/// `vendor/fluxent/src/controls/draw/flux_info_bar_record.c` and
/// `vendor/fluxent/src/controls/behavior/flux_info_bar.c`:
/// - Exact severity palettes (`Informational`, `Success`, `Warning`, `Error`) in Light & Dark modes.
/// - Exact metrics (`48px` min height, `16px` left pad, `55px` right pad when closable, `38×38` close button).
/// - WinUI 3 `StatusCircle*` severity icon (`16×16` solid disc + crisp inner vector glyph).
/// - WinUI 3 `InfoBarPanel` wrap rule: title and message share a line when they fit, otherwise the
///   message drops to the next line and wraps.
/// - Keyboard-only Tab focus ring around the `38×38` close button + `Enter`/`Space` close (`flux_info_bar.c:91-96`).
#[derive(IntoElement)]
pub struct InfoBar {
    id: ElementId,
    title: SharedString,
    message: SharedString,
    severity: InfoBarSeverity,
    open: bool,
    closable: bool,
    action: Option<AnyElement>,
    on_close: Option<CloseHandler>,
}

impl InfoBar {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            message: SharedString::default(),
            severity: InfoBarSeverity::Informational,
            open: true,
            closable: false,
            action: None,
            on_close: None,
        }
    }

    pub fn message(mut self, msg: impl Into<SharedString>) -> Self {
        self.message = msg.into();
        self
    }

    pub fn severity(mut self, severity: InfoBarSeverity) -> Self {
        self.severity = severity;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.closable = true;
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for InfoBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }

        let colors = cx.fluent_theme().colors.clone();
        let pal = match self.severity {
            InfoBarSeverity::Informational => colors.info_informational,
            InfoBarSeverity::Success => colors.info_success,
            InfoBarSeverity::Warning => colors.info_warning,
            InfoBarSeverity::Error => colors.info_error,
        };

        let key = anim_key(&self.id);
        let close_id = ElementId::Name(format!("{}-close", self.id).into());
        let close_key = anim_key(&close_id);
        let severity = self.severity;
        let on_close = self.on_close;

        let (focus_handle, show_close_focus) = if self.closable {
            InfoBarStore::with_state(key, cx, |st| {
                let is_focused = st.focus_handle.is_focused(window);
                if is_focused && !st.was_focused {
                    st.keyboard_focus = true;
                } else if !is_focused {
                    st.keyboard_focus = false;
                }
                st.was_focused = is_focused;
                let show = is_focused && st.keyboard_focus;
                (Some(st.focus_handle.clone()), show)
            })
        } else {
            (None, false)
        };

        let mut text_block = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_wrap()
            .items_start()
            .gap_x(px(IB_MSG_GAP))
            .gap_y(px(IB_MSG_VERTICAL_GAP))
            .text_size(px(IB_TEXT_FONT))
            .line_height(px(IB_LINE_HEIGHT))
            .text_color(colors.text_primary)
            .child(
                div()
                    .min_w(px(0.0))
                    .max_w(relative(1.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title),
            );
        if !self.message.is_empty() {
            text_block = text_block.child(
                div()
                    .min_w(px(0.0))
                    .max_w(relative(1.0))
                    .child(self.message),
            );
        }

        let icon_el = div()
            .mt(px(IB_ICON_TOP - IB_TEXT_TOP))
            .size(px(IB_ICON_SIZE))
            .flex_shrink_0()
            .child(
                canvas(
                    |_bounds, _window, _cx| (),
                    move |bounds, _, window, _cx| {
                        paint_severity_badge(bounds, severity, pal.icon_bg, pal.icon_fg, window);
                    },
                )
                .size_full(),
            );

        let mut row = div()
            .id(self.id)
            .relative()
            .w_full()
            .min_h(px(IB_MIN_HEIGHT))
            .pl(px(IB_PAD_LEFT))
            .pr(px(if self.closable {
                IB_PAD_RIGHT_CLOSE
            } else {
                IB_PAD_LEFT
            }))
            .py(px(IB_TEXT_TOP))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_start()
            .gap(px(IB_ICON_GAP))
            .child(inner_border_surface_layer(
                pal.bg,
                colors.card_stroke_default,
                Corners::all(px(metrics::CORNER_RADIUS)),
                Edges::all(true),
            ))
            .child(icon_el)
            .child(text_block);

        if let Some(action) = self.action {
            row = row.child(div().flex_shrink_0().child(action));
        }

        if self.closable {
            let (close_hovered, close_pressed) = control_hover_press(close_key, cx);
            let close_bg = if close_hovered && close_pressed {
                colors.ctrl_alt_fill_tertiary
            } else if close_hovered {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };

            let mut close_btn = div()
                .id(close_id)
                .absolute()
                .top(px(IB_CLOSE_MARGIN))
                .right(px(IB_CLOSE_MARGIN))
                .size(px(IB_CLOSE_SIZE))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(close_bg)
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |&h, window, cx| {
                    FluentAnimator::set_hovered(close_key, h, window, cx);
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                    FluentAnimator::set_pressed(close_key, true, window, cx);
                    InfoBarStore::with_state(key, cx, |st| {
                        st.keyboard_focus = false;
                        st.was_focused = true;
                    });
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    FluentAnimator::set_pressed(close_key, false, window, cx);
                    InfoBarStore::with_state(key, cx, |st| {
                        st.keyboard_focus = false;
                    });
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    FluentAnimator::set_pressed(close_key, false, window, cx);
                })
                .child(
                    font_icon("Close")
                        .size(IB_CLOSE_FONT)
                        .color(colors.text_primary),
                );

            if let Some(fh) = focus_handle {
                let on_close_kb = on_close.clone();
                close_btn = close_btn.track_focus(&fh).tab_stop(true).on_key_down(
                    move |ev: &KeyDownEvent, window, cx| {
                        if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            if let Some(ref handler) = on_close_kb {
                                handler(window, cx);
                            }
                        }
                    },
                );
            }

            if let Some(handler) = on_close {
                close_btn = close_btn.on_click(move |_, window, cx| handler(window, cx));
            }

            if show_close_focus {
                close_btn = close_btn.child(focus_ring_overlay(
                    metrics::CORNER_RADIUS,
                    0.0,
                    colors.focus_stroke_outer,
                    colors.focus_stroke_inner,
                ));
            }

            row = row.child(close_btn);
        }

        row.into_any_element()
    }
}

pub fn info_bar(id: impl Into<ElementId>, title: impl Into<SharedString>) -> InfoBar {
    InfoBar::new(id, title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::FluentThemeColors;

    #[test]
    fn infobar_metrics_match_fluxent() {
        assert_eq!(IB_MIN_HEIGHT, 48.0);
        assert_eq!(IB_PAD_LEFT, 16.0);
        assert_eq!(IB_ICON_TOP, 16.0);
        assert_eq!(IB_ICON_SIZE, 16.0);
        assert_eq!(IB_ICON_GAP, 14.0);
        assert_eq!(IB_TEXT_TOP, 14.0);
        assert_eq!(IB_MSG_GAP, 12.0);
        assert_eq!(IB_CLOSE_SIZE, 38.0);
        assert_eq!(IB_CLOSE_MARGIN, 5.0);
        assert_eq!(
            IB_CLOSE_MARGIN + IB_CLOSE_SIZE + IB_MSG_GAP,
            IB_PAD_RIGHT_CLOSE
        );
    }

    #[test]
    fn infobar_severity_palettes_distinct_across_themes() {
        let light = FluentThemeColors::light();
        let dark = FluentThemeColors::dark();
        assert_ne!(light.info_informational.bg, light.info_success.bg);
        assert_ne!(light.info_warning.bg, light.info_error.bg);
        assert_ne!(light.info_success.bg, dark.info_success.bg);
        assert_ne!(light.info_error.icon_bg, dark.info_error.icon_bg);
    }
}
