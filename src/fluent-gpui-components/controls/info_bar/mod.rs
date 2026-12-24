use crate::controls::callbacks::{UiEvent, UiGuard};
use gpui::Refineable;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, PathBuilder, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px, relative,
};

use crate::controls::interaction::{click_target, control_hover_press};
use crate::controls::primitives::inner_border_surface_layer;
use crate::icon::font_icon;
use crate::motion::anim_key;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoBarCloseReason {
    CloseButton,
    Programmatic,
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

#[derive(Default)]
struct InfoBarState {
    requested: Cell<bool>,
    visible: Cell<bool>,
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
    close_click: Option<CloseHandler>,
    icon: Option<AnyElement>,
    icon_visible: bool,
    content: Option<AnyElement>,
    on_closing: Option<UiGuard<InfoBarCloseReason>>,
    on_closed: Option<UiEvent<InfoBarCloseReason>>,
    on_opened: Option<CloseHandler>,
    close_style: Option<gpui::StyleRefinement>,
    close_command: Option<crate::FluentCommand>,
}

impl InfoBar {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            message: SharedString::default(),
            severity: InfoBarSeverity::Informational,
            open: false,
            closable: true,
            icon: None,
            icon_visible: true,
            content: None,
            on_opened: None,
            on_closing: None,
            on_closed: None,
            close_style: None,
            close_command: None,
            action: None,
            on_close: None,
            close_click: None,
        }
    }

    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }
    pub fn template_settings(&self) -> InfoBarTemplateSettings {
        InfoBarTemplateSettings {
            severity: self.severity,
            icon_visible: self.icon_visible,
            custom_icon: self.icon_visible && self.icon.is_some(),
        }
    }
    pub fn icon_visible(mut self, show: bool) -> Self {
        self.icon_visible = show;
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_opened = Some(Rc::new(f));
        self
    }
    /// Return false to cancel a close-button request.
    pub fn on_closing(
        mut self,
        f: impl Fn(InfoBarCloseReason, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.on_closing = Some(Rc::new(f));
        self
    }
    pub fn on_closed(
        mut self,
        f: impl Fn(InfoBarCloseReason, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_closed = Some(Rc::new(f));
        self
    }
    pub fn close_button_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.close_style = Some(style);
        self
    }
    pub fn close_button_command(mut self, c: crate::FluentCommand) -> Self {
        self.close_command = Some(c);
        self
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

    /// Fired before the close request, including a request that is vetoed.
    pub fn on_close_button_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close_click = Some(Rc::new(f));
        self
    }
    /// Called after a close-button request has been accepted.
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for InfoBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let life = window
            .use_keyed_state(("infobar", anim_key(&self.id)), cx, |_, _| {
                Rc::new(InfoBarState::default())
            })
            .read(cx)
            .clone();
        if life.requested.replace(self.open) != self.open {
            if self.open {
                if !life.visible.replace(true)
                    && let Some(cb) = self.on_opened
                {
                    window.defer(cx, move |w, cx| cb(w, cx));
                }
            } else if life.visible.get() {
                // A callback can update the view model, so ask outside render.
                let state = Rc::downgrade(&life);
                let guard = self.on_closing.clone();
                let closed = self.on_closed.clone();
                window.defer(cx, move |w, cx| {
                    let Some(life) = state.upgrade() else { return };
                    let reason = InfoBarCloseReason::Programmatic;
                    if life.requested.get()
                        || !life.visible.get()
                        || guard.is_some_and(|f| !f(reason, w, cx))
                    {
                        return;
                    }
                    life.visible.set(false);
                    if let Some(f) = closed {
                        f(reason, w, cx)
                    }
                    w.refresh();
                });
            }
        }
        if !life.visible.get() {
            return div().into_any_element();
        }
        let colors = cx.fluent_theme().colors.clone();
        let pal = match self.severity {
            InfoBarSeverity::Informational => colors.info_informational,
            InfoBarSeverity::Success => colors.info_success,
            InfoBarSeverity::Warning => colors.info_warning,
            InfoBarSeverity::Error => colors.info_error,
        };

        let close_id = ElementId::Name(format!("{}-close", self.id).into());
        let close_key = anim_key(&close_id);
        let severity = self.severity;
        let can_close = self
            .close_command
            .as_ref()
            .is_none_or(|c| c.can_execute(cx));
        let on_close = move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
            if !life.visible.get()
                || self
                    .close_command
                    .as_ref()
                    .is_some_and(|c| !c.can_execute(cx))
            {
                return;
            }
            let reason = InfoBarCloseReason::CloseButton;
            if let Some(cb) = &self.close_click {
                cb(w, cx)
            }
            if self
                .on_closing
                .as_ref()
                .is_some_and(|cb| !cb(reason, w, cx))
            {
                return;
            }
            if self
                .close_command
                .as_ref()
                .is_some_and(|cmd| !cmd.execute(w, cx))
            {
                return;
            }
            life.visible.set(false);
            if let Some(cb) = &self.on_close {
                cb(w, cx)
            }
            if let Some(cb) = self.on_closed.clone() {
                w.defer(cx, move |w, cx| cb(reason, w, cx))
            }
            w.refresh();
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

        if let Some(content) = self.content {
            text_block = text_block.child(content);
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
            .children(
                self.icon_visible
                    .then(|| self.icon.unwrap_or_else(|| icon_el.into_any_element())),
            )
            .child(text_block);

        if let Some(action) = self.action {
            row = row.child(div().flex_shrink_0().child(action));
        }

        if self.closable {
            let (close_hovered, close_pressed) = control_hover_press(close_key, cx);
            let close_bg = if !can_close {
                gpui::transparent_black()
            } else if close_hovered && close_pressed {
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
                .role(gpui::Role::Button)
                .aria_label("Close")
                .child(font_icon("Close").size(IB_CLOSE_FONT).color(if can_close {
                    colors.text_primary
                } else {
                    colors.text_disabled
                }));
            if can_close {
                close_btn = click_target(close_btn, close_key, window, cx)
                    .absolute()
                    .on_click(on_close);
            }
            if let Some(style) = self.close_style {
                close_btn.style().refine(&style);
            }
            row = row.child(close_btn);
        }

        row.into_any_element()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InfoBarTemplateSettings {
    pub severity: InfoBarSeverity,
    pub icon_visible: bool,
    pub custom_icon: bool,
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
