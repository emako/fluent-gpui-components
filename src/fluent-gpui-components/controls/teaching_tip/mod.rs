use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, ElementId, FocusHandle, FontWeight, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, PathBuilder, Pixels, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled, Window, anchored, canvas, deferred, div, point, px, quad,
};

use crate::controls::button::{Button, ButtonStyle};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, cubic_bezier, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes, rgba_bytes};

// Exact WinUI 3 TeachingTip metrics & timings ported from
// `vendor/fluxent/src/controls/behavior/flux_teaching_tip.c` and `draw/flux_teaching_tip.c`.
const TIP_CARD_W: f32 = 320.0;
const TIP_MIN_H: f32 = 40.0;
const TIP_MAX_H: f32 = 520.0;
const TIP_PAD: f32 = 12.0;
const TIP_TAIL_BAND: f32 = 8.0;
const TIP_CORNER: f32 = 8.0;
const TIP_BORDER: f32 = 1.0;
const TIP_TAIL_HALF: f32 = 10.0;
const TIP_TAIL_SHORT: f32 = 10.0;
const TIP_HIGHLIGHT_IN: f32 = 7.0;
const TIP_ICON_SIZE: f32 = 16.0;
const TIP_ICON_GAP: f32 = 12.0;
const TIP_X_SIZE: f32 = 40.0;
const TIP_X_RESERVE: f32 = 28.0;
const TIP_BTN_H: f32 = 32.0;
const TIP_BTN_GUTTER: f32 = 4.0;
const TIP_BTN_TOP: f32 = 12.0;
const TIP_EDGE_MARGIN: f32 = 24.0;
const TIP_TAIL_CENTER: f32 = 28.0;
const TIP_SCALE_CORNER: f32 = 19.0;
const TIP_EXPAND_SECS: f64 = 0.300;
const TIP_CONTRACT_SECS: f64 = 0.200;

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type CloseReasonCallback = Rc<dyn Fn(TeachingTipCloseReason, &mut Window, &mut App)>;

/// Placement modes matching `FluxTeachingTipPlacement` (`flux_teaching_tip_data.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeachingTipPlacement {
    #[default]
    Auto,
    Top,
    Bottom,
    Left,
    Right,
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
    LeftTop,
    LeftBottom,
    RightTop,
    RightBottom,
    Center,
}

/// Close reasons matching `FluxTeachingTipCloseReason` (`flux_teaching_tip_data.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TeachingTipCloseReason {
    CloseButton = 0,
    LightDismiss = 1,
    Programmatic = 2,
}

impl TeachingTipCloseReason {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// Tail visibility matching `FLUX_TIP_TAIL_*` (`flux_teaching_tip_data.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeachingTipTailVisibility {
    #[default]
    Auto,
    Visible,
    Collapsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TailEdge {
    None,
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TipAlign {
    Near,
    Middle,
    Far,
}

#[derive(Clone, Copy, Debug)]
struct TipPlacementSpec {
    x: TipAlign,
    y: TipAlign,
    tail_edge: TailEdge,
}

fn placement_spec(p: TeachingTipPlacement) -> TipPlacementSpec {
    use TeachingTipPlacement as P;
    match p {
        P::Top => TipPlacementSpec {
            x: TipAlign::Middle,
            y: TipAlign::Near,
            tail_edge: TailEdge::Bottom,
        },
        P::Bottom => TipPlacementSpec {
            x: TipAlign::Middle,
            y: TipAlign::Far,
            tail_edge: TailEdge::Top,
        },
        P::Left => TipPlacementSpec {
            x: TipAlign::Near,
            y: TipAlign::Middle,
            tail_edge: TailEdge::Right,
        },
        P::Right => TipPlacementSpec {
            x: TipAlign::Far,
            y: TipAlign::Middle,
            tail_edge: TailEdge::Left,
        },
        P::TopRight => TipPlacementSpec {
            x: TipAlign::Far,
            y: TipAlign::Near,
            tail_edge: TailEdge::Bottom,
        },
        P::TopLeft => TipPlacementSpec {
            x: TipAlign::Near,
            y: TipAlign::Near,
            tail_edge: TailEdge::Bottom,
        },
        P::BottomRight => TipPlacementSpec {
            x: TipAlign::Far,
            y: TipAlign::Far,
            tail_edge: TailEdge::Top,
        },
        P::BottomLeft => TipPlacementSpec {
            x: TipAlign::Near,
            y: TipAlign::Far,
            tail_edge: TailEdge::Top,
        },
        P::LeftTop => TipPlacementSpec {
            x: TipAlign::Near,
            y: TipAlign::Near,
            tail_edge: TailEdge::Right,
        },
        P::LeftBottom => TipPlacementSpec {
            x: TipAlign::Near,
            y: TipAlign::Far,
            tail_edge: TailEdge::Right,
        },
        P::RightTop => TipPlacementSpec {
            x: TipAlign::Far,
            y: TipAlign::Near,
            tail_edge: TailEdge::Left,
        },
        P::RightBottom => TipPlacementSpec {
            x: TipAlign::Far,
            y: TipAlign::Far,
            tail_edge: TailEdge::Left,
        },
        P::Center => TipPlacementSpec {
            x: TipAlign::Middle,
            y: TipAlign::Middle,
            tail_edge: TailEdge::Bottom,
        },
        P::Auto => TipPlacementSpec {
            x: TipAlign::Middle,
            y: TipAlign::Far,
            tail_edge: TailEdge::None,
        },
    }
}

fn tail_offset(extent: f32, align: TipAlign, inset: f32) -> f32 {
    match align {
        TipAlign::Near => extent - inset,
        TipAlign::Middle => extent * 0.5,
        TipAlign::Far => inset,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TipPhase {
    #[default]
    Closed,
    Expanding,
    Open,
    Contracting,
}

#[derive(Default)]
struct TipAnimEntry {
    last_open_prop: bool,
    phase: TipPhase,
    anim_start: f64,
    from_sx: f32,
    from_sy: f32,
    to_sx: f32,
    to_sy: f32,
    cur_sx: f32,
    cur_sy: f32,
    close_reason: Option<TeachingTipCloseReason>,
    focus_handle: Option<FocusHandle>,
    restore: Option<FocusHandle>,
    gate: crate::controls::closing::CloseGate,
}

impl TipAnimEntry {
    fn begin_contract(&mut self, reason: TeachingTipCloseReason, tip_w: f32, tip_h: f32, cx: &App) {
        let now = FluentAnimator::global(cx).now();
        let st = self;
        if matches!(st.phase, TipPhase::Closed | TipPhase::Contracting) {
            return;
        }
        st.phase = TipPhase::Contracting;
        st.anim_start = now;
        st.from_sx = if st.cur_sx > 0.0 { st.cur_sx } else { 1.0 };
        st.from_sy = if st.cur_sy > 0.0 { st.cur_sy } else { 1.0 };
        st.to_sx = 20.0 / tip_w.max(20.0);
        st.to_sy = 20.0 / tip_h.max(20.0);
        st.close_reason = Some(reason);
    }
}

/// Evaluate TeachingTip expand/contract bezier scale matching `flux_teaching_tip.c:591-603`.
pub(crate) fn eval_tip_scale(
    expand: bool,
    elapsed_secs: f64,
    from: (f32, f32),
    to: (f32, f32),
) -> (f32, f32, bool) {
    let dur = if expand {
        TIP_EXPAND_SECS
    } else {
        TIP_CONTRACT_SECS
    };
    let t = (elapsed_secs / dur).clamp(0.0, 1.0) as f32;
    let eased = if expand {
        cubic_bezier(t, 0.1, 0.9, 0.2, 1.0)
    } else {
        cubic_bezier(t, 0.7, 0.0, 1.0, 0.5)
    };
    let sx = from.0 + (to.0 - from.0) * eased;
    let sy = from.1 + (to.1 - from.1) * eased;
    (sx, sy, t < 1.0)
}

fn estimate_wrapped_text_h(text: &str, max_w: f32) -> f32 {
    if text.is_empty() || max_w <= 0.0 {
        return 0.0;
    }
    let chars_per_line = (max_w / 7.5).floor().max(1.0) as usize;
    let mut lines = 0usize;
    for para in text.split('\n') {
        let len = para.chars().count();
        lines += len.max(1).div_ceil(chars_per_line);
    }
    (lines as f32) * 20.0
}

fn paint_tip_surface(
    bounds: Bounds<Pixels>,
    bg: Hsla,
    is_dark: bool,
    tail_edge: TailEdge,
    tail_center: f32,
    window: &mut Window,
) {
    let x0 = f32::from(bounds.origin.x);
    let y0 = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 2.0 * TIP_TAIL_BAND || h <= 2.0 * TIP_TAIL_BAND {
        return;
    }

    let card_x = x0 + TIP_TAIL_BAND;
    let card_y = y0 + TIP_TAIL_BAND;
    let card_w = (w - 2.0 * TIP_TAIL_BAND).max(0.0);
    let card_h = (h - 2.0 * TIP_TAIL_BAND).max(0.0);
    let border_color = rgba_bytes(0x75, 0x75, 0x75, 0x66);
    let highlight_color = if is_dark {
        rgba_bytes(255, 255, 255, 0x0d)
    } else {
        rgba_bytes(255, 255, 255, 0x99)
    };

    let card_bounds = Bounds::from_corners(
        point(px(card_x), px(card_y)),
        point(px(card_x + card_w), px(card_y + card_h)),
    );
    // Soft elevation shadow behind the tip card (`popup_draw_shadow` in `flux_popup.c`).
    let shadow_alpha = if is_dark { 0x26 } else { 0x14 };
    for (expand, dy, alpha) in [
        (4.0_f32, 4.0_f32, shadow_alpha / 2),
        (2.0_f32, 2.0_f32, shadow_alpha),
    ] {
        let sb = Bounds::from_corners(
            point(px(card_x - expand), px(card_y + dy - expand * 0.5)),
            point(
                px(card_x + card_w + expand),
                px(card_y + card_h + dy + expand),
            ),
        );
        window.paint_quad(quad(
            sb,
            Corners::all(px(TIP_CORNER + expand * 0.5)),
            rgba_bytes(0, 0, 0, alpha),
            Edges::default(),
            gpui::transparent_black(),
            BorderStyle::Solid,
        ));
    }
    window.paint_quad(quad(
        card_bounds,
        Corners::all(px(TIP_CORNER)),
        bg,
        Edges::all(px(TIP_BORDER)),
        border_color,
        BorderStyle::Solid,
    ));

    // Optional tail triangle matching `tt_rec_tail` (`draw/flux_teaching_tip.c:52-87`).
    if tail_edge != TailEdge::None {
        let (apex, base_a, base_b) = match tail_edge {
            TailEdge::Top => (
                point(px(x0 + tail_center), px(y0)),
                point(
                    px(x0 + tail_center - TIP_TAIL_HALF),
                    px(y0 + TIP_TAIL_SHORT),
                ),
                point(
                    px(x0 + tail_center + TIP_TAIL_HALF),
                    px(y0 + TIP_TAIL_SHORT),
                ),
            ),
            TailEdge::Bottom => (
                point(px(x0 + tail_center), px(y0 + h)),
                point(
                    px(x0 + tail_center - TIP_TAIL_HALF),
                    px(y0 + h - TIP_TAIL_SHORT),
                ),
                point(
                    px(x0 + tail_center + TIP_TAIL_HALF),
                    px(y0 + h - TIP_TAIL_SHORT),
                ),
            ),
            TailEdge::Left => (
                point(px(x0), px(y0 + tail_center)),
                point(
                    px(x0 + TIP_TAIL_SHORT),
                    px(y0 + tail_center - TIP_TAIL_HALF),
                ),
                point(
                    px(x0 + TIP_TAIL_SHORT),
                    px(y0 + tail_center + TIP_TAIL_HALF),
                ),
            ),
            TailEdge::Right => (
                point(px(x0 + w), px(y0 + tail_center)),
                point(
                    px(x0 + w - TIP_TAIL_SHORT),
                    px(y0 + tail_center - TIP_TAIL_HALF),
                ),
                point(
                    px(x0 + w - TIP_TAIL_SHORT),
                    px(y0 + tail_center + TIP_TAIL_HALF),
                ),
            ),
            TailEdge::None => unreachable!(),
        };
        let mut fill_path = PathBuilder::fill();
        fill_path.move_to(base_a);
        fill_path.line_to(apex);
        fill_path.line_to(base_b);
        fill_path.close();
        if let Ok(path) = fill_path.build() {
            window.paint_path(path, bg);
        }
        let mut stroke_path = PathBuilder::stroke(px(TIP_BORDER));
        stroke_path.move_to(base_a);
        stroke_path.line_to(apex);
        stroke_path.line_to(base_b);
        if let Ok(path) = stroke_path.build() {
            window.paint_path(path, border_color);
        }
    }

    // Top 1px inner highlight (`tt_rec_highlight` in `draw/flux_teaching_tip.c:89-111`).
    let hx0 = card_x + TIP_HIGHLIGHT_IN;
    let hx1 = card_x + card_w - TIP_HIGHLIGHT_IN;
    let hy = card_y + TIP_BORDER;
    if hx1 > hx0 {
        let mut paint_hl = |a: f32, b: f32| {
            if b <= a {
                return;
            }
            window.paint_quad(quad(
                Bounds::from_corners(point(px(a), px(hy)), point(px(b), px(hy + 1.0))),
                Corners::default(),
                highlight_color,
                Edges::default(),
                gpui::transparent_black(),
                BorderStyle::Solid,
            ));
        };
        if tail_edge != TailEdge::Top {
            paint_hl(hx0, hx1);
        } else {
            let g0 = x0 + tail_center - TIP_HIGHLIGHT_IN;
            let g1 = x0 + tail_center + TIP_HIGHLIGHT_IN;
            paint_hl(hx0, g0.min(hx1));
            paint_hl(g1.max(hx0), hx1);
        }
    }
}

/// WinUI 3 `TeachingTip` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_teaching_tip.c`
/// and `vendor/fluxent/src/controls/draw/flux_teaching_tip.c`.
#[derive(IntoElement)]
pub struct TeachingTip {
    settings: Option<crate::TemplateSettingsHandle<TeachingTipTemplateSettings>>,
    id: ElementId,
    title: SharedString,
    subtitle: SharedString,
    open: bool,
    icon: Option<SharedString>,
    action_text: Option<SharedString>,
    action_content: Option<gpui::AnyElement>,
    close_content: Option<gpui::AnyElement>,
    action_style: Option<ButtonStyle>,
    close_click: Option<ClickCallback>,
    action_accent: bool,
    close_text: Option<SharedString>,
    preferred_placement: TeachingTipPlacement,
    tail_visibility: TeachingTipTailVisibility,
    light_dismiss: bool,
    untargeted: bool,
    target_key: Option<u64>,
    placement_margin: f32,
    on_action: Option<ClickCallback>,
    on_close: Option<ClickCallback>,
    on_close_reason: Option<CloseReasonCallback>,
    closing: Option<crate::controls::closing::Closing<TeachingTipCloseReason>>,
    on_opened: Option<ClickCallback>,
    action_command: Option<crate::FluentCommand>,
    close_command: Option<crate::FluentCommand>,
    constrain: bool,
    hero: Option<(gpui::AnyElement, f32)>,
    hero_bottom: bool,
    content: Option<(gpui::AnyElement, f32)>,
    close_style: ButtonStyle,
}

impl TeachingTip {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<TeachingTipTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        Self {
            settings: None,
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            open: false,
            closing: None,
            on_opened: None,
            action_command: None,
            close_command: None,
            constrain: true,
            hero: None,
            hero_bottom: false,
            content: None,
            close_style: ButtonStyle::Default,
            icon: None,
            action_text: None,
            action_content: None,
            close_content: None,
            action_style: None,
            close_click: None,
            action_accent: false,
            close_text: None,
            preferred_placement: TeachingTipPlacement::Auto,
            tail_visibility: TeachingTipTailVisibility::Auto,
            light_dismiss: false,
            untargeted: true,
            target_key: None,
            placement_margin: 0.0,
            on_action: None,
            on_close: None,
            on_close_reason: None,
        }
    }

    pub fn on_closing(
        mut self,
        f: impl Fn(&crate::CloseRequest<TeachingTipCloseReason>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.closing = Some(Rc::new(f));
        self
    }
    pub fn on_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_opened = Some(Rc::new(f));
        self
    }
    pub fn action_button_content(mut self, element: impl IntoElement) -> Self {
        self.action_content = Some(element.into_any_element());
        self
    }
    pub fn close_button_content(mut self, element: impl IntoElement) -> Self {
        self.close_content = Some(element.into_any_element());
        self
    }
    pub fn action_button_style(mut self, style: ButtonStyle) -> Self {
        self.action_style = Some(style);
        self
    }
    pub fn on_close_button_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close_click = Some(Rc::new(f));
        self
    }
    pub fn close_button_style(mut self, style: ButtonStyle) -> Self {
        self.close_style = style;
        self
    }
    pub fn action_command(mut self, c: crate::FluentCommand) -> Self {
        self.action_command = Some(c);
        self
    }
    pub fn close_command(mut self, c: crate::FluentCommand) -> Self {
        self.close_command = Some(c);
        self
    }
    pub fn constrain_to_root_bounds(mut self, enabled: bool) -> Self {
        self.constrain = enabled;
        self
    }
    pub fn hero_content(mut self, element: impl IntoElement, height: f32) -> Self {
        self.hero = Some((element.into_any_element(), height.clamp(0., TIP_MAX_H)));
        self
    }
    pub fn hero_at_bottom(mut self, yes: bool) -> Self {
        self.hero_bottom = yes;
        self
    }
    pub fn content(mut self, element: impl IntoElement, height: f32) -> Self {
        self.content = Some((element.into_any_element(), height.clamp(0., TIP_MAX_H)));
        self
    }
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        let s: SharedString = icon.into();
        self.icon = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn action_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.action_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn action_accent(mut self, accent: bool) -> Self {
        self.action_accent = accent;
        self
    }

    pub fn on_action(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action_text = Some(label.into());
        self.action_accent = true;
        self.on_action = Some(Rc::new(f));
        self
    }

    pub fn close_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.close_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn close(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.close_text = Some(label.into());
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn on_close_reason(
        mut self,
        f: impl Fn(TeachingTipCloseReason, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close_reason = Some(Rc::new(f));
        self
    }

    pub fn preferred_placement(mut self, placement: TeachingTipPlacement) -> Self {
        self.preferred_placement = placement;
        self
    }

    pub fn tail_visibility(mut self, visibility: TeachingTipTailVisibility) -> Self {
        self.tail_visibility = visibility;
        self
    }

    pub fn light_dismiss(mut self, light_dismiss: bool) -> Self {
        self.light_dismiss = light_dismiss;
        self
    }

    pub fn untargeted(mut self, untargeted: bool) -> Self {
        self.untargeted = untargeted;
        self
    }

    pub fn target(mut self, target_id: impl Into<ElementId>) -> Self {
        self.target_key = Some(anim_key(&target_id.into()));
        self.untargeted = false;
        self
    }

    pub fn placement_margin(mut self, margin: f32) -> Self {
        self.placement_margin = margin;
        self
    }
}

impl RenderOnce for TeachingTip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let has_icon = self.icon.is_some();
        let has_action = self.action_text.is_some() || self.action_content.is_some();
        let has_close_btn = self.close_text.is_some() || self.close_content.is_some();
        let shows_x = !has_close_btn && !self.light_dismiss;

        // Exact layout calculation (`tip_layout` in `flux_teaching_tip.c:168-201`).
        let inner_w = TIP_CARD_W - 2.0 * TIP_PAD;
        let text_w = inner_w
            - if has_icon {
                TIP_ICON_SIZE + TIP_ICON_GAP
            } else {
                0.0
            }
            - if shows_x { TIP_X_RESERVE } else { 0.0 };
        let title_h = estimate_wrapped_text_h(&self.title, text_w);
        let subtitle_h = estimate_wrapped_text_h(&self.subtitle, text_w);
        let body_h = (title_h + subtitle_h).max(if has_icon { TIP_ICON_SIZE } else { 0.0 });
        let body_h = body_h
            + self.hero.as_ref().map_or(0., |(_, h)| *h)
            + self.content.as_ref().map_or(0., |(_, h)| *h);
        let mut card_h = TIP_PAD + body_h + TIP_PAD;
        if has_action || has_close_btn {
            card_h = TIP_PAD + body_h + TIP_BTN_TOP + TIP_BTN_H + TIP_PAD;
        }
        card_h = card_h.clamp(TIP_MIN_H, TIP_MAX_H);
        let tip_w = TIP_CARD_W + 2.0 * TIP_TAIL_BAND;
        let tip_h = card_h + 2.0 * TIP_TAIL_BAND;

        // State machine sync (`tip_open` / `tip_close` / `tip_anim_step` / `tip_anim_finish`).
        let life = window.with_global_id(("tip-lifetime", key).into(), |id, w| {
            w.with_element_state(id, |old: Option<Rc<RefCell<TipAnimEntry>>>, _| {
                let s = old.unwrap_or_default();
                (s.clone(), s)
            })
        });
        let (phase, cur_sx, cur_sy, needs_frame, finished_close_reason, existing_fh) = {
            let mut state = life.borrow_mut();
            let st = &mut *state;

            if self.open && !st.last_open_prop {
                st.last_open_prop = true;
                // A new request to show supersedes a pending deferral.
                st.gate = Default::default();
                if st.phase == TipPhase::Closed {
                    st.restore = window.focused(cx);
                }
                st.close_reason = None;
                if animate {
                    st.phase = TipPhase::Expanding;
                    st.anim_start = now;
                    st.from_sx = (20.0 / tip_w).min(0.01);
                    st.from_sy = (20.0 / tip_h).min(0.01);
                    st.to_sx = 1.0;
                    st.to_sy = 1.0;
                    st.cur_sx = st.from_sx;
                    st.cur_sy = st.from_sy;
                } else {
                    st.phase = TipPhase::Open;
                    st.cur_sx = 1.0;
                    st.cur_sy = 1.0;
                }
            } else if !self.open && st.last_open_prop {
                st.last_open_prop = false;
                if matches!(st.phase, TipPhase::Expanding | TipPhase::Open) && !st.gate.pending() {
                    let gate = st.gate.clone();
                    let closing = self.closing.clone();
                    let tip = Rc::downgrade(&life);
                    window.defer(cx, move |w, cx| {
                        let reason = TeachingTipCloseReason::Programmatic;
                        if tip
                            .upgrade()
                            .is_none_or(|owner| owner.borrow().last_open_prop)
                        {
                            return;
                        }
                        gate.request(reason, &closing, w, cx, move |w, cx| {
                            let Some(owner) = tip.upgrade() else {
                                return false;
                            };
                            let mut st = owner.borrow_mut();
                            if st.last_open_prop {
                                return false;
                            }
                            st.begin_contract(reason, tip_w, tip_h, cx);
                            w.refresh();
                            true
                        })
                    });
                }
            }

            let mut completed_reason = None;
            let mut schedule = false;
            match st.phase {
                TipPhase::Closed => {
                    if let Some(reason) = st.close_reason.take() {
                        completed_reason = Some(reason);
                    }
                }
                TipPhase::Expanding => {
                    let (sx, sy, active) = if animate {
                        eval_tip_scale(
                            true,
                            (now - st.anim_start).max(0.0),
                            (st.from_sx, st.from_sy),
                            (st.to_sx, st.to_sy),
                        )
                    } else {
                        (1.0, 1.0, false)
                    };
                    st.cur_sx = sx;
                    st.cur_sy = sy;
                    if active {
                        schedule = true;
                    } else {
                        st.phase = TipPhase::Open;
                        st.cur_sx = 1.0;
                        st.cur_sy = 1.0;
                    }
                }
                TipPhase::Open => {
                    st.cur_sx = 1.0;
                    st.cur_sy = 1.0;
                }
                TipPhase::Contracting => {
                    let (sx, sy, active) = if animate {
                        eval_tip_scale(
                            false,
                            (now - st.anim_start).max(0.0),
                            (st.from_sx, st.from_sy),
                            (st.to_sx, st.to_sy),
                        )
                    } else {
                        (st.to_sx, st.to_sy, false)
                    };
                    st.cur_sx = sx;
                    st.cur_sy = sy;
                    if active {
                        schedule = true;
                    } else {
                        st.phase = TipPhase::Closed;
                        st.cur_sx = 1.0;
                        st.cur_sy = 1.0;
                        completed_reason = st.close_reason.take();
                    }
                }
            }

            (
                st.phase,
                st.cur_sx,
                st.cur_sy,
                schedule,
                completed_reason,
                st.focus_handle.clone(),
            )
        };
        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }
        let focus_handle = match existing_fh {
            Some(fh) => fh,
            None => {
                let fh = cx.focus_handle();
                life.borrow_mut().focus_handle = Some(fh.clone());
                fh
            }
        };

        let open_state = window.use_keyed_state(key, cx, |_, _| std::cell::Cell::new(false));
        let now_open = phase == TipPhase::Open;
        if now_open
            && !open_state.read(cx).replace(true)
            && let Some(cb) = self.on_opened
        {
            window.defer(cx, move |w, cx| cb(w, cx));
        }
        if !now_open {
            open_state.read(cx).set(false);
        }
        let on_close_cb = self.on_close;
        let on_close_reason_cb = self.on_close_reason;

        if let Some(reason) = finished_close_reason {
            if let Some(previous) = life.borrow_mut().restore.take()
                && focus_handle.contains_focused(window, cx)
            {
                window.focus(&previous, cx);
            }
            let oc = on_close_cb.clone();
            let ocr = on_close_reason_cb.clone();
            window.defer(cx, move |w, cx| {
                if reason == TeachingTipCloseReason::CloseButton
                    && let Some(ref cb) = oc
                {
                    cb(w, cx);
                }
                if let Some(ref cb) = ocr {
                    cb(reason, w, cx);
                }
            });
        }

        if phase == TipPhase::Closed {
            return div().into_any_element();
        }

        // Compute origin & tail (`tip_position` + `tip_set_tail` in `flux_teaching_tip.c:384-533`).
        let viewport = window.viewport_size();
        let win_w = f32::from(viewport.width);
        let win_h = f32::from(viewport.height);

        let target_bounds = if !self.untargeted {
            self.target_key
                .and_then(|tk| FluentAnimator::anchor_bounds(tk, cx))
        } else {
            None
        };
        let targeted = target_bounds.is_some();

        let eff_placement = if targeted {
            if self.preferred_placement == TeachingTipPlacement::Auto {
                TeachingTipPlacement::Top
            } else {
                self.preferred_placement
            }
        } else if self.preferred_placement == TeachingTipPlacement::Auto {
            TeachingTipPlacement::Bottom
        } else {
            self.preferred_placement
        };
        let spec = placement_spec(eff_placement);

        let (origin_x, origin_y) = if let Some(tgt) = target_bounds {
            let tx = f32::from(tgt.origin.x);
            let ty = f32::from(tgt.origin.y);
            let tw = f32::from(tgt.size.width);
            let th = f32::from(tgt.size.height);
            let cx_t = tx + tw * 0.5;
            let cy_t = ty + th * 0.5;
            let m = self.placement_margin;
            if matches!(spec.tail_edge, TailEdge::Left | TailEdge::Right) {
                let x = match spec.x {
                    TipAlign::Near => tx - tip_w - m,
                    TipAlign::Middle => cx_t - tip_w * 0.5,
                    TipAlign::Far => tx + tw + m,
                };
                let y = match spec.y {
                    TipAlign::Near => cy_t - tip_h + TIP_TAIL_CENTER,
                    TipAlign::Middle => cy_t - tip_h * 0.5,
                    TipAlign::Far => cy_t - TIP_TAIL_CENTER,
                };
                (x, y)
            } else {
                let x = match spec.x {
                    TipAlign::Near => cx_t - tip_w + TIP_TAIL_CENTER,
                    TipAlign::Middle => cx_t - tip_w * 0.5,
                    TipAlign::Far => cx_t - TIP_TAIL_CENTER,
                };
                let y = match spec.y {
                    TipAlign::Near => ty - tip_h - m,
                    TipAlign::Middle => cy_t - tip_h - m,
                    TipAlign::Far => ty + th + m,
                };
                (x, y)
            }
        } else {
            let e = TIP_EDGE_MARGIN + self.placement_margin;
            let x = match spec.x {
                TipAlign::Near => e,
                TipAlign::Middle => (win_w - tip_w) * 0.5,
                TipAlign::Far => win_w - tip_w - e,
            };
            let y = match spec.y {
                TipAlign::Near => e,
                TipAlign::Middle => (win_h - tip_h) * 0.5,
                TipAlign::Far => win_h - tip_h - e,
            };
            (x, y)
        };

        let (origin_x, origin_y) = if self.constrain {
            (
                origin_x.clamp(8.0, (win_w - tip_w - 8.).max(8.)),
                origin_y.clamp(8., (win_h - tip_h - 8.).max(8.)),
            )
        } else {
            (origin_x, origin_y)
        };

        let show_tail = match self.tail_visibility {
            TeachingTipTailVisibility::Visible => true,
            TeachingTipTailVisibility::Collapsed => false,
            TeachingTipTailVisibility::Auto => targeted,
        };
        let tail_edge = if show_tail {
            spec.tail_edge
        } else {
            TailEdge::None
        };
        let side = matches!(spec.tail_edge, TailEdge::Left | TailEdge::Right);
        let tail_center = if side {
            tail_offset(tip_h, spec.y, TIP_TAIL_CENTER)
        } else {
            tail_offset(tip_w, spec.x, TIP_TAIL_CENTER)
        };
        let (scale_cx, scale_cy) = if tail_edge == TailEdge::None {
            (tip_w * 0.5, tip_h * 0.5)
        } else if side {
            (
                if spec.tail_edge == TailEdge::Left {
                    TIP_TAIL_BAND
                } else {
                    tip_w - TIP_TAIL_BAND
                },
                tail_offset(tip_h, spec.y, TIP_SCALE_CORNER),
            )
        } else {
            (
                tail_offset(tip_w, spec.x, TIP_SCALE_CORNER),
                if spec.tail_edge == TailEdge::Top {
                    TIP_TAIL_BAND
                } else {
                    tip_h - TIP_TAIL_BAND
                },
            )
        };

        // Scaled bounding box around `(scale_cx, scale_cy)` matching `tip_apply_scale`.
        let draw_x = origin_x + scale_cx * (1.0 - cur_sx);
        let draw_y = origin_y + scale_cy * (1.0 - cur_sy);
        let draw_w = (tip_w * cur_sx).max(1.0);
        let draw_h = (tip_h * cur_sy).max(1.0);
        let scaled_tail_center = tail_center * if side { cur_sy } else { cur_sx };

        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let surface_bg = if self.light_dismiss && is_dark {
            rgb_bytes(0x2c, 0x2c, 0x2c)
        } else {
            colors.solid_background_tertiary
        };

        if let Some(settings) = self.settings {
            let width = (draw_w - 2. * TIP_TAIL_BAND).max(0.);
            let gap = if tail_edge == TailEdge::Top {
                scaled_tail_center - TIP_TAIL_BAND
            } else {
                width
            };
            let inset = TIP_HIGHLIGHT_IN;
            let left = gpui::Edges {
                left: px(inset),
                right: px((width - gap).max(0.) + inset),
                top: px(TIP_BORDER),
                bottom: px(0.),
            };
            let right = gpui::Edges {
                left: px(gap + inset),
                right: px(inset),
                top: px(TIP_BORDER),
                bottom: px(0.),
            };
            settings.publish(
                key,
                TeachingTipTemplateSettings {
                    bounds: Bounds::new(
                        point(px(draw_x), px(draw_y)),
                        gpui::size(px(draw_w), px(draw_h)),
                    ),
                    icon_element: self.icon.clone(),
                    top_left_highlight_margin: left,
                    top_right_highlight_margin: right,
                },
                window,
            );
        }
        let content_alpha = ((cur_sx.min(cur_sy) - 0.25) / 0.75).clamp(0.0, 1.0);

        // Close X button (`tip_button_part` + `teaching_tip_close_colors`, 40x40 with 4px inset).
        let gate = life.borrow().gate.clone();
        let owner = Rc::downgrade(&life);
        let close = Rc::new(
            move |reason: TeachingTipCloseReason, w: &mut Window, cx: &mut App| {
                if gate.pending() {
                    return;
                }
                let command = self.close_command.clone();
                if reason == TeachingTipCloseReason::CloseButton
                    && command.as_ref().is_some_and(|c| !c.can_execute(cx))
                {
                    return;
                }
                if reason == TeachingTipCloseReason::CloseButton
                    && let Some(cb) = &self.close_click
                {
                    cb(w, cx);
                }
                let weak = owner.clone();
                gate.request(reason, &self.closing, w, cx, move |w, cx| {
                    let Some(owner) = weak.upgrade() else {
                        return false;
                    };
                    if reason == TeachingTipCloseReason::CloseButton
                        && let Some(c) = command
                        && !c.execute(w, cx)
                    {
                        return false;
                    }
                    owner.borrow_mut().begin_contract(reason, tip_w, tip_h, cx);
                    FluentAnimator::schedule_frame(w, cx);
                    true
                })
            },
        );
        let x_close = close.clone();
        let button_close = close.clone();
        let outside_close = close.clone();
        let x_el = if shows_x {
            let x_id = ElementId::Name(format!("{id_str}-x").into());
            let x_key = anim_key(&x_id);
            let x_pressed = FluentAnimator::global(cx)
                .controls
                .get(&x_key)
                .map(|c| c.pressed)
                .unwrap_or(false);
            let x_st = FluentAnimator::step_control_states(x_key, true, false, false, window, cx);
            let x_bg = lerp_color(
                lerp_color(
                    gpui::transparent_black(),
                    colors.subtle_fill_secondary,
                    x_st.hover,
                ),
                colors.subtle_fill_tertiary,
                x_st.press,
            );
            let x_fg = if x_pressed {
                colors.text_secondary
            } else {
                colors.text_primary
            };
            Some(
                div()
                    .id(x_id)
                    .absolute()
                    .left(px(TIP_TAIL_BAND + TIP_CARD_W - TIP_X_SIZE))
                    .top(px(TIP_TAIL_BAND))
                    .size(px(TIP_X_SIZE))
                    .p(px(4.0))
                    .on_hover(move |h, w, cx| FluentAnimator::set_hovered(x_key, *h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(x_key, true, w, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(x_key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(x_key, false, w, cx);
                    })
                    .on_click(move |_, w, cx| {
                        x_close(TeachingTipCloseReason::CloseButton, w, cx);
                        w.refresh();
                    })
                    .child(
                        div()
                            .size_full()
                            .rounded(px(metrics::CORNER_RADIUS))
                            .bg(x_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(font_icon("Cancel").size(14.0).color(x_fg)),
                    ),
            )
        } else {
            None
        };

        // Action & Close buttons (`tip_layout_buttons` in `flux_teaching_tip.c:149-160`).
        let btn_row = if has_action || has_close_btn {
            let mut row = div()
                .w(px(inner_w))
                .pt(px(TIP_BTN_TOP))
                .flex()
                .items_center()
                .gap(px(2.0 * TIP_BTN_GUTTER));
            if has_action {
                let act_lbl = self.action_text.unwrap_or_default();
                let on_act = self.on_action;
                let mut b = Button::new(ElementId::Name(format!("{id_str}-act").into()), act_lbl)
                    .style(self.action_style.unwrap_or(if self.action_accent {
                        ButtonStyle::Accent
                    } else {
                        ButtonStyle::Default
                    }))
                    .full_width(true)
                    .height(TIP_BTN_H);
                if let Some(el) = self.action_content {
                    b = b.content(el);
                }
                if let Some(cmd) = self.action_command {
                    b = b.command(cmd);
                }
                if let Some(cb) = on_act {
                    b = b.on_click(move |w, cx| cb(w, cx));
                }
                row = row.child(div().flex_1().child(b));
            }
            if has_close_btn {
                let cls_lbl = self.close_text.unwrap_or_default();
                let mut b = Button::new(ElementId::Name(format!("{id_str}-cls").into()), cls_lbl)
                    .style(self.close_style)
                    .full_width(true)
                    .height(TIP_BTN_H)
                    .on_click(move |w, cx| {
                        button_close(TeachingTipCloseReason::CloseButton, w, cx);
                        w.refresh();
                    });
                if let Some(el) = self.close_content {
                    b = b.content(el);
                }
                row = row.child(div().flex_1().child(b));
            }
            Some(row)
        } else {
            None
        };

        let text_left = TIP_TAIL_BAND
            + TIP_PAD
            + if has_icon {
                TIP_ICON_SIZE + TIP_ICON_GAP
            } else {
                0.0
            };

        let mut content_layer = div().absolute().inset_0().opacity(content_alpha);

        if let Some(icon_name) = self.icon {
            content_layer = content_layer.child(
                div()
                    .absolute()
                    .left(px(TIP_TAIL_BAND + TIP_PAD))
                    .top(px(TIP_TAIL_BAND + TIP_PAD))
                    .size(px(TIP_ICON_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        font_icon(icon_name)
                            .size(TIP_ICON_SIZE)
                            .color(colors.text_primary),
                    ),
            );
        }

        let mut text_col = div()
            .absolute()
            .left(px(text_left))
            .top(px(TIP_TAIL_BAND + TIP_PAD))
            .w(px(text_w))
            .flex()
            .flex_col();

        let mut hero = self.hero;
        if !self.hero_bottom
            && let Some((element, height)) = hero.take()
        {
            text_col = text_col.child(div().h(px(height)).child(element));
        }
        if !self.title.is_empty() {
            text_col = text_col.child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(self.title),
            );
        }
        if !self.subtitle.is_empty() {
            text_col = text_col.child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .text_color(colors.text_primary)
                    .child(self.subtitle),
            );
        }
        for (el, height) in [self.content, hero].into_iter().flatten() {
            text_col = text_col.child(div().h(px(height)).child(el));
        }
        content_layer = content_layer.child(text_col);

        if let Some(btn_row) = btn_row {
            content_layer = content_layer.child(
                div()
                    .absolute()
                    .left(px(TIP_TAIL_BAND + TIP_PAD))
                    .top(px(TIP_TAIL_BAND + TIP_PAD + body_h))
                    .child(btn_row),
            );
        }
        if let Some(x_el) = x_el {
            content_layer = content_layer.child(x_el);
        }

        let mut shell = div()
            .id(self.id)
            .occlude()
            .relative()
            .w(px(draw_w))
            .h(px(draw_h))
            .overflow_hidden()
            .child(
                div().absolute().inset_0().child(
                    canvas(
                        move |_, _, _| {},
                        move |bounds, _, window, _| {
                            paint_tip_surface(
                                bounds,
                                surface_bg,
                                is_dark,
                                tail_edge,
                                scaled_tail_center,
                                window,
                            );
                        },
                    )
                    .size_full(),
                ),
            )
            .child(content_layer);

        if self.light_dismiss {
            if !focus_handle.contains_focused(window, cx) {
                window.focus(&focus_handle, cx);
            }
            shell = shell
                .track_focus(&focus_handle)
                .on_mouse_down_out(move |_, w, cx| {
                    outside_close(TeachingTipCloseReason::LightDismiss, w, cx);
                    w.refresh();
                })
                .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                    if ev.keystroke.key.as_str() == "escape" {
                        close(TeachingTipCloseReason::LightDismiss, w, cx);
                        w.refresh();
                        cx.stop_propagation();
                    }
                });
        }

        deferred(
            anchored()
                .position(point(px(draw_x), px(draw_y)))
                .child(shell),
        )
        .with_priority(40)
        .into_any_element()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeachingTipTemplateSettings {
    pub icon_element: Option<SharedString>,
    pub bounds: Bounds<Pixels>,
    pub top_left_highlight_margin: Edges<Pixels>,
    pub top_right_highlight_margin: Edges<Pixels>,
}
pub fn teaching_tip(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> TeachingTip {
    TeachingTip::new(id, title, subtitle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teaching_tip_expand_and_contract_curves_match_fluxent() {
        let (sx0, sy0, a0) = eval_tip_scale(true, 0.0, (0.01, 0.01), (1.0, 1.0));
        assert!(a0);
        assert!((sx0 - 0.01).abs() < 1e-4);
        assert!((sy0 - 0.01).abs() < 1e-4);

        let (sx_mid, _, a_mid) = eval_tip_scale(true, 0.150, (0.01, 0.01), (1.0, 1.0));
        assert!(a_mid);
        // Decelerate curve `(0.1, 0.9, 0.2, 1.0)` is well past 0.8 at t=0.5.
        assert!(sx_mid > 0.8);

        let (sx1, sy1, a1) = eval_tip_scale(true, 0.300, (0.01, 0.01), (1.0, 1.0));
        assert!(!a1);
        assert_eq!(sx1, 1.0);
        assert_eq!(sy1, 1.0);

        let (csx, _, ca) = eval_tip_scale(false, 0.100, (1.0, 1.0), (0.06, 0.15));
        assert!(ca);
        // Accelerate curve `(0.7, 0.0, 1.0, 0.5)` is still near 1.0 at t=0.5.
        assert!(csx > 0.7);
    }
}
