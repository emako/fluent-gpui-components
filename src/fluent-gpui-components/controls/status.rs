use std::rc::Rc;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, point, px, relative,
};

use crate::controls::primitives::{
    PopupAnimStyle, inner_border_surface_layer, step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{Easing, FluentAnimator, anim_key, clamp01, cubic_bezier};
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes};

/// InfoBadge display mode matching `oxent::BadgeMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeMode {
    #[default]
    Dot,
    Number,
    Icon,
}

/// InfoBadge semantic tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeSeverity {
    #[default]
    Attention,
    Informational,
    Success,
    Caution,
    Critical,
}

/// WinUI 3 `InfoBadge` control.
#[derive(IntoElement)]
pub struct InfoBadge {
    mode: BadgeMode,
    severity: BadgeSeverity,
    value: i32,
    icon: Option<SharedString>,
}

impl InfoBadge {
    pub fn new() -> Self {
        Self {
            mode: BadgeMode::Dot,
            severity: BadgeSeverity::Attention,
            value: 0,
            icon: None,
        }
    }

    pub fn mode(mut self, mode: BadgeMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn severity(mut self, severity: BadgeSeverity) -> Self {
        self.severity = severity;
        self
    }

    pub fn value(mut self, value: i32) -> Self {
        self.mode = BadgeMode::Number;
        self.value = value;
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.mode = BadgeMode::Icon;
        self.icon = Some(icon.into());
        self
    }
}

impl Default for InfoBadge {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for InfoBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let bg: Hsla = match self.severity {
            BadgeSeverity::Attention => colors.accent_default,
            BadgeSeverity::Informational => colors.text_secondary,
            BadgeSeverity::Success => colors.info_success.icon_bg,
            BadgeSeverity::Caution => colors.info_warning.icon_bg,
            BadgeSeverity::Critical => colors.info_error.icon_bg,
        };
        let fg = colors.text_on_accent_primary;

        match self.mode {
            BadgeMode::Dot => div().size(px(10.0)).rounded_full().bg(bg).flex_shrink_0(),
            BadgeMode::Number => {
                let text = if self.value > 99 {
                    "99+".to_string()
                } else {
                    self.value.to_string()
                };
                div()
                    .h(px(18.0))
                    .min_w(px(18.0))
                    .px(px(5.0))
                    .rounded_full()
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(text)
            }
            BadgeMode::Icon => {
                let glyph = self.icon.unwrap_or_else(|| SharedString::from("Accept"));
                div()
                    .size(px(18.0))
                    .rounded_full()
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(font_icon(glyph).size(10.0).color(fg))
            }
        }
    }
}

pub fn info_badge() -> InfoBadge {
    InfoBadge::new()
}

/// InfoBar severity matching `oxent::InfoBarSeverity` / `FLUX_INFOBAR_*`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InfoBarSeverity {
    #[default]
    Informational,
    Success,
    Warning,
    Error,
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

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

/// WinUI 3 `InfoBar` ported from `vendor/fluxent/src/controls/draw/flux_info_bar_record.c`.
#[derive(IntoElement)]
pub struct InfoBar {
    id: ElementId,
    title: SharedString,
    message: SharedString,
    severity: InfoBarSeverity,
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let (pal, glyph) = match self.severity {
            InfoBarSeverity::Informational => (colors.info_informational, "Info"),
            InfoBarSeverity::Success => (colors.info_success, "Accept"),
            InfoBarSeverity::Warning => (colors.info_warning, "Warning"),
            InfoBarSeverity::Error => (colors.info_error, "Cancel"),
        };

        let close_id = ElementId::Name(format!("{}-close", self.id).into());
        let hover_bg = colors.ctrl_alt_fill_secondary;
        let active_bg = colors.ctrl_alt_fill_tertiary;
        let text_primary = colors.text_primary;
        let on_close = self.on_close;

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
            .child(
                div()
                    .mt(px(IB_ICON_TOP - IB_TEXT_TOP))
                    .size(px(IB_ICON_SIZE))
                    .rounded_full()
                    .bg(pal.icon_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(font_icon(glyph).size(10.0).color(pal.icon_fg)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(px(IB_MSG_GAP))
                    .gap_y(px(IB_MSG_VERTICAL_GAP))
                    .text_size(px(IB_TEXT_FONT))
                    .line_height(px(IB_LINE_HEIGHT))
                    .text_color(text_primary)
                    .child(
                        div()
                            .min_w(px(0.0))
                            .max_w(relative(1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title),
                    )
                    .when(!self.message.is_empty(), |d| {
                        d.child(
                            div()
                                .min_w(px(0.0))
                                .max_w(relative(1.0))
                                .child(self.message),
                        )
                    }),
            );

        if let Some(action) = self.action {
            row = row.child(div().flex_shrink_0().child(action));
        }

        if self.closable {
            let mut close_btn = div()
                .id(close_id)
                .absolute()
                .top(px(IB_CLOSE_MARGIN))
                .right(px(IB_CLOSE_MARGIN))
                .size(px(IB_CLOSE_SIZE))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .child(font_icon("Close").size(12.0).color(text_primary));
            if let Some(handler) = on_close {
                close_btn = close_btn.on_click(move |_, window, cx| handler(window, cx));
            }
            row = row.child(close_btn);
        }

        row
    }
}

pub fn info_bar(id: impl Into<ElementId>, title: impl Into<SharedString>) -> InfoBar {
    InfoBar::new(id, title)
}

/// Progress bar visual state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressState {
    #[default]
    Normal,
    Paused,
    Error,
}

/// WinUI 3 `ProgressBar` with exact C animation fidelity from `vendor/fluxent/src/controls/draw/flux_progress_record.c`:
/// - Dual-bar 2.0s indeterminate wave (`bezier(0.4, 0, 0.6, 1)`)
/// - Smooth determinate reposition (`0.367s` `(0.1, 0.9, 0.2, 1.0)`)
/// - Linear-sRGB state tint crossfade (`0.167s`)
/// - Indeterminate Pause/Error hold sweep (`0.75s`)
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    value: f32,
    indeterminate: bool,
    state: ProgressState,
    width: Option<f32>,
}

impl ProgressBar {
    pub fn new(value: f32) -> Self {
        Self {
            id: ElementId::Name("fluent-progress-bar".into()),
            value: value.clamp(0.0, 1.0),
            indeterminate: false,
            state: ProgressState::Normal,
            width: None,
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn state(mut self, state: ProgressState) -> Self {
        self.state = state;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let target_fill = match self.state {
            ProgressState::Normal => colors.accent_default,
            ProgressState::Paused => colors.info_warning.icon_bg,
            ProgressState::Error => colors.info_error.icon_bg,
        };
        let track_color = colors.ctrl_strong_stroke_default;

        // Visual state index matching PB_* enum in flux_progress_record.c
        let state_code: u32 = (if self.indeterminate { 3 } else { 0 })
            + match self.state {
                ProgressState::Normal => 0,
                ProgressState::Paused => 1,
                ProgressState::Error => 2,
            };
        let (prev_state, age) = FluentAnimator::step_visual_state(key, state_code, cx);
        let fill = FluentAnimator::step_color(key, target_fill, 0.167, Easing::Linear, window, cx);
        let anim_enabled = FluentAnimator::global(cx).animations_enabled();

        let mut bar = div()
            .id(self.id)
            .h(px(3.0))
            .rounded_full()
            .overflow_hidden()
            .relative();
        bar = if let Some(w) = self.width {
            bar.w(px(w))
        } else {
            bar.w_full()
        };

        if self.indeterminate && self.state == ProgressState::Normal {
            // Exact dual-bar 2.0s indeterminate wave from `progress_indeterminate` + `progress_loop`
            if anim_enabled {
                FluentAnimator::schedule_frame(window, cx);
            }
            let from_hold = prev_state == 4 || prev_state == 5;
            if from_hold && age < 0.5 && anim_enabled {
                let u = cubic_bezier(clamp01((age / 0.333) as f32), 1.0, 0.0, 1.0, 1.0);
                let left_pct = (1.2 * u).clamp(-0.6, 1.0);
                bar.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(gpui::relative(left_pct))
                        .w(gpui::relative(0.60))
                        .rounded_full()
                        .bg(fill),
                )
            } else {
                let since = if anim_enabled {
                    (age - if from_hold { 0.5 } else { 0.0 }).max(0.0)
                } else {
                    0.75
                };
                let phase = since % 2.0;
                let t1 = cubic_bezier(clamp01((phase / 1.5) as f32), 0.4, 0.0, 0.6, 1.0);
                let t2 = cubic_bezier(clamp01(((phase - 0.75) / 1.25) as f32), 0.4, 0.0, 0.6, 1.0);
                let x1 = 0.4 * (-1.0 + 4.0 * t1);
                let x2 = 0.6 * (-1.5 + 3.16 * t2);
                bar.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(gpui::relative(x1))
                        .w(gpui::relative(0.40))
                        .rounded_full()
                        .bg(fill),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(gpui::relative(x2))
                        .w(gpui::relative(0.60))
                        .rounded_full()
                        .bg(fill),
                )
            }
        } else if self.indeterminate {
            // Exact `progress_hold` sweep on Paused / Error
            let hold_offset = if !anim_enabled || age >= 0.75 {
                0.0
            } else {
                FluentAnimator::schedule_frame(window, cx);
                if age < 0.167 {
                    0.996 * cubic_bezier((age / 0.167) as f32, 1.0, 1.0, 0.0, 1.0)
                } else {
                    let u = ((age - 0.167) / (0.75 - 0.167)) as f32;
                    -0.9 * (1.0 - cubic_bezier(u, 0.0, 0.0, 0.0, 1.0))
                }
            };
            bar.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(gpui::relative(hold_offset))
                    .w(gpui::relative(1.0))
                    .rounded_full()
                    .bg(fill),
            )
        } else {
            // Determinate: smooth 0.367s reposition (0.1, 0.9, 0.2, 1.0) + track fade-in from indeterminate
            let shown_val = FluentAnimator::step_progress_value(
                key,
                self.value,
                0.367,
                Easing::Bezier(0.1, 0.9, 0.2, 1.0),
                window,
                cx,
            );
            let track_opacity = if prev_state == 3 && age < 0.167 && anim_enabled {
                FluentAnimator::schedule_frame(window, cx);
                clamp01((age / 0.167) as f32)
            } else {
                1.0
            };
            bar.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(1.0))
                    .h(px(1.0))
                    .rounded_full()
                    .bg(track_color.opacity(track_opacity)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(gpui::relative(clamp01(shown_val)))
                    .rounded_full()
                    .bg(fill),
            )
        }
    }
}

pub fn progress_bar(value: f32) -> ProgressBar {
    ProgressBar::new(value)
}

fn ring_ease(t: f32) -> f32 {
    cubic_bezier(clamp01(t), 0.167, 0.167, 0.833, 1.0 - 0.167)
}

fn ring_determinate_trim(p: f32) -> f32 {
    const KEYS: [(f32, f32); 6] = [
        (0.0083333, 0.0001),
        (0.25, 0.25),
        (0.50, 0.50),
        (0.75, 0.75),
        (0.9833333, 0.9666667),
        (0.9916667, 1.0),
    ];
    if p < KEYS[0].0 {
        return 0.0001;
    }
    for i in 1..KEYS.len() {
        if p < KEYS[i].0 {
            let u = (p - KEYS[i - 1].0) / (KEYS[i].0 - KEYS[i - 1].0);
            return KEYS[i - 1].1 + (KEYS[i].1 - KEYS[i - 1].1) * ring_ease(u);
        }
    }
    1.0
}

/// WinUI 3 `ProgressRing` with exact 1:1 animation ported from `flux_progress_record.c`:
/// - Indeterminate: 2.0s dual-phase breathing arc rotating 900° per cycle (`ring_indeterminate`)
/// - Determinate: smooth `|delta| * 2.0s` tween with 6-keyframe trim curve (`ring_determinate`)
#[derive(IntoElement)]
pub struct ProgressRing {
    id: ElementId,
    value: f32,
    indeterminate: bool,
    size: f32,
    stroke_width: Option<f32>,
    color: Option<Hsla>,
}

impl ProgressRing {
    pub fn new() -> Self {
        Self {
            id: ElementId::Name("fluent-progress-ring".into()),
            value: 0.0,
            indeterminate: true,
            size: 32.0,
            stroke_width: None,
            color: None,
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value.clamp(0.0, 1.0);
        self.indeterminate = false;
        self
    }

    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn stroke_width(mut self, width: f32) -> Self {
        self.stroke_width = Some(width);
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl Default for ProgressRing {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for ProgressRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let colors = &cx.fluent_theme().colors;
        let stroke_color = self.color.unwrap_or(colors.accent_default);
        let track_color = colors.ctrl_stroke_default;
        let size = self.size;
        let anim_enabled = FluentAnimator::global(cx).animations_enabled();

        let state_code = if self.indeterminate { 2 } else { 1 };
        let (_, age) = FluentAnimator::step_visual_state(key, state_code, cx);

        let (arc_from, arc_to, rot_deg, radius, sw) = if self.indeterminate {
            if anim_enabled {
                FluentAnimator::schedule_frame(window, cx);
            }
            let phase = if anim_enabled { age } else { 0.65 };
            let t = ((phase % 2.0) / 2.0) as f32;
            let late = t >= 0.5;
            let e = ring_ease((if late { t - 0.5 } else { t }) / 0.5);
            let from = if late { 0.5 * e } else { 0.0 };
            let to = if late { 0.5 } else { 0.5 * e };
            let rot = (if late { 450.0 } else { 0.0 }) + 450.0 * e;
            (
                from,
                to,
                rot,
                35.0 * size / 80.0,
                self.stroke_width.unwrap_or(7.5 * size / 80.0),
            )
        } else {
            // Exact `ring_determinate` proportional duration (`|delta| * 2.0s`)
            let prev = FluentAnimator::global(cx)
                .controls
                .get(&key)
                .map(|c| c.progress.current)
                .unwrap_or(self.value);
            let dur = ((self.value - prev).abs() as f64 * 2.0).clamp(0.08, 1.2);
            let shown = FluentAnimator::step_progress_value(
                key,
                self.value,
                dur,
                Easing::Linear,
                window,
                cx,
            );
            (
                0.0,
                ring_determinate_trim(shown),
                0.0,
                14.16 * size / 32.0,
                self.stroke_width.unwrap_or(2.655 * size / 32.0),
            )
        };

        canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _, window, _cx| {
                let cx_pt = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                let cy_pt = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                let r = radius.min(
                    (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) - sw) * 0.5,
                );
                if r <= 1.0 {
                    return;
                }

                // Subtle background ring track
                let mut track = PathBuilder::stroke(px(sw));
                let segments = 48usize;
                for i in 0..=segments {
                    let a = (i as f32 / segments as f32) * std::f32::consts::TAU;
                    let pt = point(px(cx_pt + r * a.cos()), px(cy_pt + r * a.sin()));
                    if i == 0 {
                        track.move_to(pt);
                    } else {
                        track.line_to(pt);
                    }
                }
                if let Ok(path) = track.build() {
                    window.paint_path(path, track_color);
                }

                let sweep_deg = (arc_to - arc_from) * 360.0;
                if sweep_deg <= 0.1 {
                    return;
                }
                let start_rad = (arc_from * 360.0 + rot_deg - 90.0).to_radians();
                let sweep_rad = sweep_deg.to_radians();
                let arc_steps = ((sweep_deg / 360.0) * 60.0).ceil().max(6.0) as usize;
                let mut arc = PathBuilder::stroke(px(sw));
                for i in 0..=arc_steps {
                    let a = start_rad + (i as f32 / arc_steps as f32) * sweep_rad;
                    let pt = point(px(cx_pt + r * a.cos()), px(cy_pt + r * a.sin()));
                    if i == 0 {
                        arc.move_to(pt);
                    } else {
                        arc.line_to(pt);
                    }
                }
                if let Ok(path) = arc.build() {
                    window.paint_path(path, stroke_color);
                }
            },
        )
        .size(px(size))
        .flex_shrink_0()
    }
}

pub fn progress_ring() -> ProgressRing {
    ProgressRing::new()
}

/// WinUI 3 floating `ToolTip` surface element with pop-in fade.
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
        let key = anim_key(&ElementId::Name(format!("tooltip-{}", self.text).into()));
        let alpha = step_popup_open_progress(key, true, PopupAnimStyle::Tooltip, window, cx)
            .map(|(e, _)| e)
            .unwrap_or(1.0);
        let colors = &cx.fluent_theme().colors;
        div()
            .relative()
            .opacity(alpha)
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .shadow_md()
            .text_size(px(12.0))
            .text_color(colors.text_primary)
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.flyout_border,
                Corners::all(px(metrics::CORNER_RADIUS)),
                Edges::all(true),
            ))
            .child(self.text)
    }
}

pub fn tooltip(text: impl Into<SharedString>) -> ToolTip {
    ToolTip::new(text)
}

pub(crate) trait WhenExt: Sized {
    fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}

#[allow(dead_code)]
pub fn accent_fallback() -> Hsla {
    rgb_bytes(0, 95, 184)
}
