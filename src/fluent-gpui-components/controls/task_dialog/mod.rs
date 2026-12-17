use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, BorderStyle, Bounds, Context, Corners, Edges,
    ElementId, Entity, FocusHandle, FontWeight, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, ParentElement, PathBuilder, Pixels,
    Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowOptions, anchored, canvas, deferred, div, point, px,
    quad, size,
};

use crate::controls::button::{Button, ButtonStyle};
use crate::controls::content_dialog::eval_dialog_entrance;
use crate::controls::image::store::FluentImageSource;
use crate::controls::image::{FluentImage, ImageStretch};
use crate::controls::interaction::focus_ring_overlay;
use crate::controls::primitives::{hairline_px, inner_border_stroke_layer};
use crate::controls::scroll_viewer::scroll_viewer;
use crate::icon::font_icon;
use crate::motion::{Easing, FluentAnimator, anim_key, cubic_bezier};
use crate::theme::{ActiveFluentTheme, Backdrop, FluentTheme, metrics, rgb_bytes, rgba_bytes};
use crate::typography::UI_FONT_FAMILY;

// Exact Fluent (WinUI 3 ContentDialog "solid") metrics matching
// `velopack/xdialog` (`src/backends/fluent/mod.rs` & `widgets.rs`).
pub const TD_PAD: f32 = 24.0;
pub const TD_MIN_W: f32 = 320.0;
pub const TD_MAX_W: f32 = 548.0;
pub const TD_MIN_H: f32 = 184.0;
pub const TD_MAX_H: f32 = 756.0;
pub const TD_TITLE_GAP: f32 = 12.0;
pub const TD_ICON_SIZE: f32 = 32.0;
pub const TD_ICON_GAP: f32 = 12.0;
pub const TD_CUSTOM_ICON_SIZE: f32 = 48.0;
pub const TD_CUSTOM_ICON_GAP: f32 = 16.0;
pub const TD_PROGRESS_GAP: f32 = 12.0;
pub const TD_PROGRESS_H: f32 = 4.0;
pub const TD_PROGRESS_MIN_W: f32 = 300.0;
pub const TD_BUTTON_H: f32 = 32.0;
pub const TD_BUTTON_GAP: f32 = 8.0;
pub const TD_TITLEBAR_H: f32 = 32.0;
pub const TD_CAPTION_CLOSE_W: f32 = 46.0;
const TD_CORNER: f32 = 8.0;
const TD_INDETERMINATE_LOOP_SECS: f64 = 2.0;
const TD_PROGRESS_VALUE_SECS: f64 = 0.25;

// Symbol geometry for the 32px InfoBar-style severity icon (`xdialog/src/backends/fluent/widgets.rs`).
const SEV_CENTER_X: f32 = 15.0;
const SEV_CENTER_Y: f32 = 17.0;
const SEV_RADIUS: f32 = 15.0;
const SEV_BAR_NEAR: f32 = 0.94;
const SEV_BAR_FAR: f32 = 5.94;
const SEV_DOT_Y: f32 = 5.5;
const SEV_DOT_R: f32 = 1.6;
const SEV_X_HALF: f32 = 4.95;

/// Icon displayed in a [`TaskDialog`], matching `xdialog::XDialogIcon`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TaskDialogIcon {
    /// No icon.
    #[default]
    None,
    /// Information severity circle (`i`).
    Information,
    /// Warning severity circle (`!`).
    Warning,
    /// Error severity circle (`×`).
    Error,
    /// Custom 48×48 image placed at the top-left of the content area.
    Custom(FluentImageSource),
}

/// Progress indicator mode for a [`TaskDialog`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaskDialogProgress {
    /// Determinate progress in `0.0..=1.0`.
    Determinate(f32),
    /// Indeterminate 2.0s dual-bar WinUI ProgressBar animation.
    Indeterminate,
}

/// Result returned when a [`TaskDialog`] closes, matching `xdialog::XDialogResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskDialogResult {
    /// Dialog closed via the title bar close button, Escape key, or programmatic `close()`.
    WindowClosed,
    /// A button was activated; payload is its original index in `TaskDialogOptions::buttons`.
    ButtonPressed(usize),
}

/// Clamp a progress value into `0.0..=1.0`; NaN and infinities map to `0.0` (matching `xdialog`).
pub fn clamp_task_progress(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Configuration for a Fluent [`TaskDialog`] (both top-level window and in-window modal).
#[derive(Clone, Debug)]
pub struct TaskDialogOptions {
    /// Window / dialog title (shown in the top-level title bar).
    pub title: SharedString,
    /// Main instruction / heading (20px SemiBold, up to 2 lines; hidden when empty).
    pub main_instruction: SharedString,
    /// Body text (14px Regular, wraps and scrolls when overflowing; hidden when empty).
    pub message: SharedString,
    /// Severity icon or custom 48px image.
    pub icon: TaskDialogIcon,
    /// Button labels in API order. When `reverse_buttons` is `true` (default, matching `xdialog`),
    /// the last button is the affirmative default and appears leftmost.
    pub buttons: Vec<SharedString>,
    /// Optional progress bar shown below the body.
    pub progress: Option<TaskDialogProgress>,
    /// Whether to display buttons in reversed API order (default `true`, matching `xdialog` Fluent).
    pub reverse_buttons: bool,
    /// Optional explicit width override (still clamped to `TD_MIN_W..=TD_MAX_W`).
    pub width: Option<f32>,
    /// Maximum height before the body viewport scrolls (default `756.0`).
    pub max_height: f32,
    /// Window backdrop material for standalone top-level TaskDialog windows.
    /// Defaults to `Some(Backdrop::None)` (WinUI 3 solid ContentDialog surface);
    /// set to `None` (via [`Self::follow_theme_backdrop`]) to follow `FluentTheme::backdrop`,
    /// or `Some(Backdrop::Mica | MicaAlt | Acrylic)` to opt into a specific material.
    pub backdrop: Option<Backdrop>,
}

impl Default for TaskDialogOptions {
    fn default() -> Self {
        Self {
            title: SharedString::default(),
            main_instruction: SharedString::default(),
            message: SharedString::default(),
            icon: TaskDialogIcon::None,
            buttons: Vec::new(),
            progress: None,
            reverse_buttons: true,
            width: None,
            max_height: TD_MAX_H,
            backdrop: Some(Backdrop::None),
        }
    }
}

impl TaskDialogOptions {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    pub fn main_instruction(mut self, text: impl Into<SharedString>) -> Self {
        self.main_instruction = text.into();
        self
    }

    pub fn message(mut self, text: impl Into<SharedString>) -> Self {
        self.message = text.into();
        self
    }

    pub fn icon(mut self, icon: TaskDialogIcon) -> Self {
        self.icon = icon;
        self
    }

    pub fn buttons<I, S>(mut self, buttons: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<SharedString>,
    {
        self.buttons = buttons.into_iter().map(Into::into).collect();
        self
    }

    pub fn progress(mut self, progress: TaskDialogProgress) -> Self {
        self.progress = Some(progress);
        self
    }

    pub fn progress_value(mut self, value: f32) -> Self {
        self.progress = Some(TaskDialogProgress::Determinate(clamp_task_progress(value)));
        self
    }

    pub fn indeterminate(mut self) -> Self {
        self.progress = Some(TaskDialogProgress::Indeterminate);
        self
    }

    pub fn reverse_buttons(mut self, reverse: bool) -> Self {
        self.reverse_buttons = reverse;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = max_height.max(TD_MIN_H);
        self
    }

    /// Override the window backdrop material (default is `Backdrop::None` solid surface).
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = Some(backdrop);
        self
    }

    /// Follow the active global `FluentTheme::backdrop` configuration.
    pub fn follow_theme_backdrop(mut self) -> Self {
        self.backdrop = None;
        self
    }

    /// Set an explicit backdrop (`Some(...)`) or follow `FluentTheme::backdrop` (`None`).
    pub fn backdrop_opt(mut self, backdrop: Option<Backdrop>) -> Self {
        self.backdrop = backdrop;
        self
    }
}

/// Visual order of button API indices from left to right.
pub(crate) fn visual_button_order(count: usize, reverse: bool) -> Vec<usize> {
    if reverse {
        (0..count).rev().collect()
    } else {
        (0..count).collect()
    }
}

/// Default button API index (affirmative button) for a dialog with `count` buttons.
pub(crate) fn default_button_index(count: usize, reverse: bool) -> Option<usize> {
    if count == 0 {
        None
    } else if reverse {
        Some(count - 1)
    } else {
        Some(0)
    }
}

/// Determine whether button `api_index` should render with `ButtonStyle::Accent`, matching
/// `xdialog/src/backends/fluent/mod.rs`:
/// - Progress dialogs never show an accent button.
/// - In message dialogs, the default button is accented unless focus moved to another button.
pub(crate) fn is_button_accent(
    api_index: usize,
    has_progress: bool,
    default_btn: Option<usize>,
    focused_btn: Option<usize>,
) -> bool {
    if has_progress {
        return false;
    }
    match default_btn {
        Some(def) => api_index == def && (focused_btn.is_none() || focused_btn == Some(def)),
        None => false,
    }
}

/// `(x_offset, width)` of visible indeterminate progress bars at loop time `t` in `0.0..2.0`
/// for a track of width `w`, matching `xdialog/src/backends/fluent/widgets.rs::indeterminate_bars`.
pub(crate) fn eval_indeterminate_bars(t: f32, w: f32) -> Vec<(f32, f32)> {
    // WinUI ProgressBar.xaml IndeterminateStoryboard easing: cubic-bezier(0.5, 0.0, 0.5, 1.0).
    let ease = |u: f32| cubic_bezier(u.clamp(0.0, 1.0), 0.5, 0.0, 0.5, 1.0);
    let mut out = Vec::with_capacity(2);
    // Bar 1: 0.4w, -0.4w -> 1.2w over 0..1.5s.
    if t < 1.5 {
        let x = -0.4 * w + 1.6 * w * ease(t / 1.5);
        out.push((x, 0.4 * w));
    }
    // Bar 2: 0.6w, -0.9w -> 0.996w over 0.75..2.0s.
    if t >= 0.75 {
        let x = -0.9 * w + 1.896 * w * ease((t - 0.75) / 1.25);
        out.push((x, 0.6 * w));
    }
    out
}

/// Estimate logical `(width, height)` for a top-level `TaskDialog` window before first layout.
pub fn estimate_task_dialog_size(
    options: &TaskDialogOptions,
    include_titlebar: bool,
) -> (f32, f32) {
    let is_custom = matches!(options.icon, TaskDialogIcon::Custom(_));
    let has_severity = matches!(
        options.icon,
        TaskDialogIcon::Information | TaskDialogIcon::Warning | TaskDialogIcon::Error
    );
    let lead = if is_custom {
        TD_CUSTOM_ICON_SIZE + TD_CUSTOM_ICON_GAP
    } else {
        0.0
    };
    let icon_col = if has_severity {
        TD_ICON_SIZE + TD_ICON_GAP
    } else {
        0.0
    };

    let heading_est_w = options.main_instruction.chars().count() as f32 * 10.5;
    let body_est_w = options
        .message
        .lines()
        .map(|l| l.chars().count() as f32 * 7.4)
        .fold(0.0_f32, f32::max);
    let body_row_w = if has_severity {
        TD_ICON_SIZE
            + if options.message.is_empty() {
                0.0
            } else {
                TD_ICON_GAP + body_est_w
            }
    } else {
        body_est_w
    };

    let mut need = heading_est_w.max(body_row_w);
    if options.progress.is_some() {
        need = need.max(TD_PROGRESS_MIN_W);
    }
    need += lead;

    let n = options.buttons.len();
    let slots = n.max(2);
    if n > 0 {
        let widest_btn = options
            .buttons
            .iter()
            .map(|b| b.chars().count() as f32 * 7.5 + 28.0)
            .fold(88.0_f32, f32::max);
        need = need.max(slots as f32 * widest_btn + TD_BUTTON_GAP * (slots - 1) as f32);
    }

    let win_w = options
        .width
        .unwrap_or((need + 2.0 * TD_PAD).ceil())
        .clamp(TD_MIN_W, TD_MAX_W);

    let ccol_w = (win_w - 2.0 * TD_PAD - lead).max(120.0);
    let title_lines = if options.main_instruction.is_empty() {
        0
    } else {
        let chars_per_line = (ccol_w / 10.5).floor().max(8.0) as usize;
        options
            .main_instruction
            .lines()
            .map(|l| (l.chars().count().max(1)).div_ceil(chars_per_line))
            .sum::<usize>()
            .clamp(1, 2)
    };
    let title_h = if title_lines > 0 {
        title_lines as f32 * 28.0
    } else {
        0.0
    };

    let body_col_w = (ccol_w - icon_col).max(80.0);
    let body_lines = if options.message.is_empty() {
        0
    } else {
        let chars_per_line = (body_col_w / 7.4).floor().max(8.0) as usize;
        options
            .message
            .lines()
            .map(|l| (l.chars().count().max(1)).div_ceil(chars_per_line))
            .sum::<usize>()
            .max(1)
    };
    let body_text_h = body_lines as f32 * 20.0;
    let has_row = has_severity || !options.message.is_empty();
    let row_h = if has_severity {
        body_text_h.max(TD_ICON_SIZE)
    } else {
        body_text_h
    };

    let title_gap = if title_h > 0.0 && (has_row || options.progress.is_some()) {
        TD_TITLE_GAP
    } else {
        0.0
    };
    let progress_gap = if options.progress.is_some() && (title_h > 0.0 || has_row) {
        TD_PROGRESS_GAP
    } else {
        0.0
    };
    let progress_h = if options.progress.is_some() {
        progress_gap + TD_PROGRESS_H
    } else {
        0.0
    };
    let bar_h = if n > 0 {
        2.0 * TD_PAD + TD_BUTTON_H + 1.0
    } else {
        0.0
    };

    let mut inner_h = title_h + title_gap + row_h + progress_h;
    if is_custom {
        inner_h = inner_h.max(TD_CUSTOM_ICON_SIZE);
    }
    let min_content_h = if n > 0 {
        (TD_MIN_H - bar_h).max(0.0)
    } else {
        0.0
    };
    let content_h = (inner_h + 2.0 * TD_PAD).max(min_content_h);
    let titlebar_h = if include_titlebar { TD_TITLEBAR_H } else { 0.0 };
    let total_h = (titlebar_h + content_h + bar_h).min(options.max_height);

    (win_w, total_h.ceil())
}

/// Blend foreground `fg` (possibly translucent) over opaque background `bg` in sRGB.
fn blend_over(bg: Hsla, fg: Hsla) -> Hsla {
    let b = bg.to_rgb();
    let f = fg.to_rgb();
    let a = f.a.clamp(0.0, 1.0);
    Hsla::from(gpui::Rgba {
        r: b.r * (1.0 - a) + f.r * a,
        g: b.g * (1.0 - a) + f.g * a,
        b: b.b * (1.0 - a) + f.b * a,
        a: 1.0,
    })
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

/// Render the 32×32 InfoBar-style severity icon matching `xdialog/src/backends/fluent/widgets.rs::icon`.
fn render_severity_icon(icon: &TaskDialogIcon, is_dark: bool, accent: Hsla) -> AnyElement {
    let circle_color = match icon {
        TaskDialogIcon::Information => accent,
        TaskDialogIcon::Warning => {
            if is_dark {
                rgb_bytes(0xFC, 0xE1, 0x00)
            } else {
                rgb_bytes(0x9D, 0x5D, 0x00)
            }
        }
        TaskDialogIcon::Error => {
            if is_dark {
                rgb_bytes(0xFF, 0x99, 0xA4)
            } else {
                rgb_bytes(0xC4, 0x2B, 0x1C)
            }
        }
        TaskDialogIcon::None | TaskDialogIcon::Custom(_) => return div().into_any_element(),
    };
    let glyph_raw = if is_dark {
        rgba_bytes(0x00, 0x00, 0x00, 0xE4)
    } else {
        rgb_bytes(0xFF, 0xFF, 0xFF)
    };
    let glyph_color = blend_over(circle_color, glyph_raw);
    let kind = match icon {
        TaskDialogIcon::Information => 0u8,
        TaskDialogIcon::Warning => 1u8,
        TaskDialogIcon::Error => 2u8,
        _ => return div().into_any_element(),
    };

    div()
        .w(px(TD_ICON_SIZE))
        .h(px(TD_ICON_SIZE))
        .flex_shrink_0()
        .child(
            canvas(
                |_bounds: Bounds<Pixels>, _w, _cx| (),
                move |bounds, _, window, _cx| {
                    let ox = f32::from(bounds.origin.x);
                    let oy = f32::from(bounds.origin.y);
                    let cx = ox + SEV_CENTER_X;
                    let cy = oy + SEV_CENTER_Y;
                    paint_disc(cx, cy, SEV_RADIUS, circle_color, window);
                    match kind {
                        0 => {
                            // Information `i`
                            paint_disc(cx, cy - SEV_DOT_Y, SEV_DOT_R, glyph_color, window);
                            let bar = Bounds::from_corners(
                                point(px(cx - 1.0), px(cy - SEV_BAR_NEAR)),
                                point(px(cx + 1.0), px(cy + SEV_BAR_FAR)),
                            );
                            window.paint_quad(quad(
                                bar,
                                Corners::all(px(0.0)),
                                glyph_color,
                                Edges::all(px(0.0)),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                        }
                        1 => {
                            // Warning `!`
                            let bar = Bounds::from_corners(
                                point(px(cx - 1.0), px(cy - SEV_BAR_FAR)),
                                point(px(cx + 1.0), px(cy + SEV_BAR_NEAR)),
                            );
                            window.paint_quad(quad(
                                bar,
                                Corners::all(px(0.0)),
                                glyph_color,
                                Edges::all(px(0.0)),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                            paint_disc(cx, cy + SEV_DOT_Y, SEV_DOT_R, glyph_color, window);
                        }
                        2 => {
                            // Error `×`
                            let mut p1 = PathBuilder::stroke(px(2.0));
                            p1.move_to(point(px(cx - SEV_X_HALF), px(cy - SEV_X_HALF)));
                            p1.line_to(point(px(cx + SEV_X_HALF), px(cy + SEV_X_HALF)));
                            if let Ok(path) = p1.build() {
                                window.paint_path(path, glyph_color);
                            }
                            let mut p2 = PathBuilder::stroke(px(2.0));
                            p2.move_to(point(px(cx + SEV_X_HALF), px(cy - SEV_X_HALF)));
                            p2.line_to(point(px(cx - SEV_X_HALF), px(cy + SEV_X_HALF)));
                            if let Ok(path) = p2.build() {
                                window.paint_path(path, glyph_color);
                            }
                        }
                        _ => {}
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Render the 4px Fluent ProgressBar matching `xdialog/src/backends/fluent/widgets.rs::progress`.
fn render_task_progress_bar(
    progress_key: u64,
    progress: TaskDialogProgress,
    indet_since: f64,
    track_color: Hsla,
    fill_color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let now = FluentAnimator::global(cx).now();
    let animated_val = match progress {
        TaskDialogProgress::Determinate(v) => FluentAnimator::step_scalar(
            progress_key,
            clamp_task_progress(v),
            TD_PROGRESS_VALUE_SECS,
            Easing::OutCubic,
            window,
            cx,
        ),
        TaskDialogProgress::Indeterminate => {
            // Reset determinate tween to 0 while indeterminate so a later determinate value grows from 0.
            let _ = FluentAnimator::step_scalar(progress_key, 0.0, 0.0, Easing::Linear, window, cx);
            FluentAnimator::schedule_frame(window, cx);
            0.0
        }
    };

    div()
        .w_full()
        .h(px(TD_PROGRESS_H))
        .child(
            canvas(
                |_bounds: Bounds<Pixels>, _w, _cx| (),
                move |bounds, _, window, _cx| {
                    let x0 = f32::from(bounds.origin.x);
                    let y0 = f32::from(bounds.origin.y);
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w <= 0.0 || h <= 0.0 {
                        return;
                    }
                    let radius = h * 0.5;
                    match progress {
                        TaskDialogProgress::Determinate(_) => {
                            let cy = y0 + h * 0.5;
                            let track = Bounds::from_corners(
                                point(px(x0), px(cy - 0.5)),
                                point(px(x0 + w), px(cy + 0.5)),
                            );
                            window.paint_quad(quad(
                                track,
                                Corners::all(px(0.5)),
                                track_color,
                                Edges::all(px(0.0)),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                            let fill_w = w * animated_val.clamp(0.0, 1.0);
                            if fill_w > 0.0 {
                                let pill = Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + fill_w), px(y0 + h)),
                                );
                                window.paint_quad(quad(
                                    pill,
                                    Corners::all(px(radius)),
                                    fill_color,
                                    Edges::all(px(0.0)),
                                    gpui::transparent_black(),
                                    BorderStyle::Solid,
                                ));
                            }
                        }
                        TaskDialogProgress::Indeterminate => {
                            let t =
                                (now - indet_since).rem_euclid(TD_INDETERMINATE_LOOP_SECS) as f32;
                            for (bx, bw) in eval_indeterminate_bars(t, w) {
                                let clamped_x0 = bx.max(0.0);
                                let clamped_x1 = (bx + bw).min(w);
                                if clamped_x1 > clamped_x0 {
                                    let pill = Bounds::from_corners(
                                        point(px(x0 + clamped_x0), px(y0)),
                                        point(px(x0 + clamped_x1), px(y0 + h)),
                                    );
                                    window.paint_quad(quad(
                                        pill,
                                        Corners::all(px(radius)),
                                        fill_color,
                                        Edges::all(px(0.0)),
                                        gpui::transparent_black(),
                                        BorderStyle::Solid,
                                    ));
                                }
                            }
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Shared keyboard-focus & indeterminate-phase state for `TaskDialog`.
#[derive(Default)]
struct TaskDialogUiState {
    was_open: bool,
    open_time: f64,
    focus_handle: Option<FocusHandle>,
    focused_btn: Option<usize>,
    keyboard_focus: bool,
    space_pressed_btn: Option<usize>,
    was_indeterminate: bool,
    indet_since: f64,
}

#[derive(Default)]
struct TaskDialogStore {
    dialogs: HashMap<u64, TaskDialogUiState>,
}

impl Global for TaskDialogStore {}

impl TaskDialogStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }
}

/// Shared body + button bar builder used by both top-level [`TaskDialogWindow`] and modal [`TaskDialog`].
#[allow(clippy::too_many_arguments)]
fn build_dialog_surface(
    id_prefix: &str,
    options: &TaskDialogOptions,
    progress_key: u64,
    indet_since: f64,
    focused_btn: Option<usize>,
    keyboard_focus: bool,
    scale: f32,
    corner_radius: f32,
    use_backdrop: bool,
    content_max_h: Option<f32>,
    on_button_click: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    on_pointer_interact: Rc<dyn Fn(&mut App)>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let theme = cx.fluent_theme().clone();
    let colors = &theme.colors;
    let is_dark = theme.is_dark();

    let pad = TD_PAD * scale;
    let title_gap = TD_TITLE_GAP * scale;
    let icon_gap = TD_ICON_GAP * scale;
    let custom_gap = TD_CUSTOM_ICON_GAP * scale;
    let progress_gap = TD_PROGRESS_GAP * scale;
    let btn_gap = TD_BUTTON_GAP * scale;
    let btn_h = TD_BUTTON_H * scale;

    let is_custom = matches!(options.icon, TaskDialogIcon::Custom(_));
    let has_severity = matches!(
        options.icon,
        TaskDialogIcon::Information | TaskDialogIcon::Warning | TaskDialogIcon::Error
    );
    let has_heading = !options.main_instruction.is_empty();
    let has_message = !options.message.is_empty();
    let has_row = has_severity || has_message;
    let n = options.buttons.len();

    let mut content_col = div().flex_1().min_w_0().flex().flex_col();

    if has_heading {
        content_col = content_col.child(
            div()
                .w_full()
                .text_size(px(20.0 * scale))
                .line_height(px(26.6 * scale))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(options.main_instruction.clone()),
        );
    }

    if has_row {
        if has_heading {
            content_col = content_col.child(div().h(px(title_gap)));
        }
        let mut row = div().w_full().flex().items_center().gap(px(icon_gap));
        if has_severity {
            row = row.child(render_severity_icon(
                &options.icon,
                is_dark,
                colors.accent_default,
            ));
        }
        if has_message {
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(14.0 * scale))
                    .line_height(px(19.0 * scale))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(colors.text_primary)
                    .child(options.message.clone()),
            );
        }

        let needs_scroll = content_max_h.is_some_and(|max_h| {
            let line_count = options
                .message
                .lines()
                .map(|l| l.chars().count().max(1).div_ceil(48))
                .sum::<usize>();
            (line_count as f32 * 20.0) > max_h
        });
        if needs_scroll {
            if let Some(max_h) = content_max_h {
                content_col = content_col.child(
                    scroll_viewer(ElementId::Name(format!("{id_prefix}-body-scroll").into()))
                        .max_h(max_h)
                        .child(row),
                );
            }
        } else {
            content_col = content_col.child(row);
        }
    }

    if let Some(progress) = options.progress {
        if has_heading || has_row {
            content_col = content_col.child(div().h(px(progress_gap)));
        }
        content_col = content_col.child(render_task_progress_bar(
            progress_key,
            progress,
            indet_since,
            colors.ctrl_strong_stroke_default,
            colors.accent_default,
            window,
            cx,
        ));
    }

    let content_bg = if use_backdrop {
        colors.layer_default
    } else {
        colors.layer_alt
    };
    let bar_bg = if use_backdrop {
        gpui::transparent_black()
    } else {
        colors.solid_background
    };

    let mut content_area = div()
        .w_full()
        .flex_1()
        .bg(content_bg)
        .p(px(pad))
        .flex()
        .items_start()
        .gap(px(custom_gap));

    if corner_radius > 0.0 {
        if n > 0 {
            content_area = content_area.rounded_t(px(corner_radius));
        } else {
            content_area = content_area.rounded(px(corner_radius));
        }
    }

    if let TaskDialogIcon::Custom(ref source) = options.icon {
        content_area = content_area.child(
            div()
                .w(px(TD_CUSTOM_ICON_SIZE * scale))
                .h(px(TD_CUSTOM_ICON_SIZE * scale))
                .flex_shrink_0()
                .child(
                    FluentImage::new(source.clone())
                        .width(TD_CUSTOM_ICON_SIZE * scale)
                        .height(TD_CUSTOM_ICON_SIZE * scale)
                        .stretch(ImageStretch::Uniform),
                ),
        );
    }

    if is_custom {
        content_area = content_area.min_h(px((TD_CUSTOM_ICON_SIZE + 2.0 * TD_PAD) * scale));
    }
    content_area = content_area.child(content_col);

    let mut surface = div().w_full().flex_1().bg(bar_bg).flex().flex_col();

    if corner_radius > 0.0 {
        surface = surface.rounded(px(corner_radius));
    }
    surface = surface.child(content_area);

    if n > 0 {
        surface = surface.child(div().w_full().h(px(1.0)).bg(colors.card_stroke_default));

        let order = visual_button_order(n, options.reverse_buttons);
        let default_btn = default_button_index(n, options.reverse_buttons);
        let has_progress = options.progress.is_some();
        let slots = n.max(2);

        let mut bar = div()
            .w_full()
            .bg(bar_bg)
            .p(px(pad))
            .flex()
            .items_center()
            .gap(px(btn_gap));

        if corner_radius > 0.0 {
            bar = bar.rounded_b(px(corner_radius));
        }

        // Single button sits in the right half (`slots = 2`, first cell is an empty spacer).
        if n == 1 && slots == 2 {
            bar = bar.child(div().flex_1());
        }

        for api_idx in order {
            let label = options.buttons[api_idx].clone();
            let accent = is_button_accent(api_idx, has_progress, default_btn, focused_btn);
            let style = if accent {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            let show_focus = keyboard_focus && focused_btn == Some(api_idx);
            let cb = on_button_click.clone();
            let ptr = on_pointer_interact.clone();

            let mut cell = div()
                .relative()
                .flex_1()
                .min_w_0()
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, _, cx| {
                    ptr(cx);
                })
                .child(
                    Button::new(
                        ElementId::Name(format!("{id_prefix}-btn-{api_idx}").into()),
                        label,
                    )
                    .style(style)
                    .full_width(true)
                    .height(btn_h)
                    .on_click(move |w, cx| cb(api_idx, w, cx)),
                );

            if show_focus {
                cell = cell.child(focus_ring_overlay(
                    metrics::CORNER_RADIUS,
                    0.0,
                    colors.focus_stroke_outer,
                    colors.focus_stroke_inner,
                ));
            }
            bar = bar.child(cell);
        }

        surface = surface.child(bar);
    }

    surface
}

// =================================================================================================
// Top-level standalone GPUI TaskDialog window (Velopack `xdialog` Fluent D2D equivalent)
// =================================================================================================

type ResultCallback = Rc<dyn Fn(TaskDialogResult, &mut Window, &mut App)>;
type ProgressButtonHandler = Rc<dyn Fn(usize, &TaskDialogHandle, &mut Window, &mut App) -> bool>;

struct TaskDialogHandleInner {
    pending_options: Option<TaskDialogOptions>,
    entity: Option<Entity<TaskDialogWindow>>,
    window: Option<AnyWindowHandle>,
    closed: bool,
}

/// Handle to a running top-level Fluent [`TaskDialog`] window, analogous to
/// `xdialog::ProgressDialogProxy` / `MessageDialogProxy`.
#[derive(Clone)]
pub struct TaskDialogHandle {
    inner: Rc<RefCell<TaskDialogHandleInner>>,
}

impl TaskDialogHandle {
    fn new_pending(options: TaskDialogOptions) -> Self {
        Self {
            inner: Rc::new(RefCell::new(TaskDialogHandleInner {
                pending_options: Some(options),
                entity: None,
                window: None,
                closed: false,
            })),
        }
    }

    /// Update the progress bar to a determinate value in `0.0..=1.0`.
    pub fn set_value(&self, value: f32, cx: &mut App) {
        let v = clamp_task_progress(value);
        let entity = {
            let mut inner = self.inner.borrow_mut();
            if inner.closed {
                return;
            }
            if let Some(ref mut opts) = inner.pending_options {
                opts.progress = Some(TaskDialogProgress::Determinate(v));
            }
            inner.entity.clone()
        };
        if let Some(entity) = entity {
            entity.update(cx, |dlg, cx| {
                dlg.options.progress = Some(TaskDialogProgress::Determinate(v));
                dlg.was_indeterminate = false;
                cx.notify();
            });
        }
    }

    /// Switch the progress bar to indeterminate mode.
    pub fn set_indeterminate(&self, cx: &mut App) {
        let entity = {
            let mut inner = self.inner.borrow_mut();
            if inner.closed {
                return;
            }
            if let Some(ref mut opts) = inner.pending_options {
                opts.progress = Some(TaskDialogProgress::Indeterminate);
            }
            inner.entity.clone()
        };
        if let Some(entity) = entity {
            let now = FluentAnimator::global(cx).now();
            entity.update(cx, |dlg, cx| {
                if !dlg.was_indeterminate {
                    dlg.indet_since = now;
                    dlg.was_indeterminate = true;
                }
                dlg.options.progress = Some(TaskDialogProgress::Indeterminate);
                cx.notify();
            });
        }
    }

    /// Update the body message text live.
    pub fn set_message(&self, text: impl Into<SharedString>, cx: &mut App) {
        let text = text.into();
        let entity = {
            let mut inner = self.inner.borrow_mut();
            if inner.closed {
                return;
            }
            if let Some(ref mut opts) = inner.pending_options {
                opts.message = text.clone();
            }
            inner.entity.clone()
        };
        if let Some(entity) = entity {
            entity.update(cx, |dlg, cx| {
                dlg.options.message = text;
                cx.notify();
            });
        }
    }

    /// Update the main instruction heading live.
    pub fn set_main_instruction(&self, text: impl Into<SharedString>, cx: &mut App) {
        let text = text.into();
        let entity = {
            let mut inner = self.inner.borrow_mut();
            if inner.closed {
                return;
            }
            if let Some(ref mut opts) = inner.pending_options {
                opts.main_instruction = text.clone();
            }
            inner.entity.clone()
        };
        if let Some(entity) = entity {
            entity.update(cx, |dlg, cx| {
                dlg.options.main_instruction = text;
                cx.notify();
            });
        }
    }

    /// Update the dialog icon live.
    pub fn set_icon(&self, icon: TaskDialogIcon, cx: &mut App) {
        let entity = {
            let mut inner = self.inner.borrow_mut();
            if inner.closed {
                return;
            }
            if let Some(ref mut opts) = inner.pending_options {
                opts.icon = icon.clone();
            }
            inner.entity.clone()
        };
        if let Some(entity) = entity {
            entity.update(cx, |dlg, cx| {
                dlg.options.icon = icon;
                cx.notify();
            });
        }
    }

    /// Close the top-level dialog window if it is still open.
    pub fn close(&self, cx: &mut App) {
        let (entity, window) = {
            let mut inner = self.inner.borrow_mut();
            if inner.closed {
                return;
            }
            inner.closed = true;
            (inner.entity.clone(), inner.window)
        };
        if let (Some(entity), Some(win_handle)) = (entity, window) {
            cx.defer(move |cx| {
                let _ = win_handle.update(cx, |_, window, cx| {
                    fire_window_result_once(&entity, TaskDialogResult::WindowClosed, window, cx);
                    window.remove_window();
                });
            });
        }
    }

    /// Returns `true` if the dialog window is still open (or scheduled to open).
    pub fn is_open(&self, cx: &App) -> bool {
        let inner = self.inner.borrow();
        if inner.closed {
            return false;
        }
        match inner.entity {
            Some(ref entity) => !entity.read(cx).closed.get(),
            None => true,
        }
    }
}

/// Root GPUI view hosted inside a standalone top-level TaskDialog window.
pub struct TaskDialogWindow {
    options: TaskDialogOptions,
    focus_handle: FocusHandle,
    needs_initial_focus: bool,
    focused_btn: Option<usize>,
    keyboard_focus: bool,
    space_pressed_btn: Option<usize>,
    was_indeterminate: bool,
    indet_since: f64,
    progress_key: u64,
    closed: Rc<Cell<bool>>,
    on_result: Option<ResultCallback>,
    on_progress_button: Option<ProgressButtonHandler>,
    self_handle: Option<TaskDialogHandle>,
    close_hovered: bool,
    applied_backdrop: Backdrop,
}

impl TaskDialogWindow {
    fn new(
        options: TaskDialogOptions,
        applied_backdrop: Backdrop,
        on_result: Option<ResultCallback>,
        on_progress_button: Option<ProgressButtonHandler>,
        cx: &mut Context<Self>,
    ) -> Self {
        let default_btn = default_button_index(options.buttons.len(), options.reverse_buttons);
        let is_indet = matches!(options.progress, Some(TaskDialogProgress::Indeterminate));
        let now = FluentAnimator::global(cx).now();
        let focus_handle = cx.focus_handle();
        let key = anim_key(&ElementId::Name(
            format!("task-dialog-win-{}", cx.entity_id().as_u64()).into(),
        ));
        Self {
            options,
            focus_handle,
            needs_initial_focus: true,
            focused_btn: default_btn,
            keyboard_focus: false,
            space_pressed_btn: None,
            was_indeterminate: is_indet,
            indet_since: now,
            progress_key: key,
            closed: Rc::new(Cell::new(false)),
            on_result,
            on_progress_button,
            self_handle: None,
            close_hovered: false,
            applied_backdrop,
        }
    }

    fn move_focus(&mut self, delta: isize, wrap: bool, cx: &mut Context<Self>) {
        let order = visual_button_order(self.options.buttons.len(), self.options.reverse_buttons);
        if order.is_empty() {
            return;
        }
        let cur_pos = self
            .focused_btn
            .and_then(|idx| order.iter().position(|&x| x == idx))
            .unwrap_or(0);
        let len = order.len() as isize;
        let next_pos = if wrap {
            (cur_pos as isize + delta).rem_euclid(len) as usize
        } else {
            (cur_pos as isize + delta).clamp(0, len - 1) as usize
        };
        self.focused_btn = Some(order[next_pos]);
        self.keyboard_focus = true;
        cx.notify();
    }
}

/// Fire `on_result` at most once, strictly *outside* any `Entity<TaskDialogWindow>::update` borrow.
fn fire_window_result_once(
    entity: &Entity<TaskDialogWindow>,
    result: TaskDialogResult,
    window: &mut Window,
    cx: &mut App,
) {
    let (cb, handle) = entity.update(cx, |dlg, _| {
        if dlg.closed.replace(true) {
            return (None, None);
        }
        (dlg.on_result.clone(), dlg.self_handle.clone())
    });
    if let Some(handle) = handle {
        handle.inner.borrow_mut().closed = true;
    }
    if let Some(cb) = cb {
        cb(result, window, cx);
    }
}

/// Defer `window.remove_window()` until the current Win32 / GPUI input dispatch finishes.
fn defer_remove_window(window: &mut Window, cx: &mut App) {
    window.defer(cx, |window, _cx| {
        window.remove_window();
    });
}

/// Activate a button strictly *outside* any `Entity<TaskDialogWindow>::update` borrow so progress
/// button callbacks can freely call `proxy.set_value` / `set_message` / `set_indeterminate` / `close`.
fn activate_window_button(
    entity: &Entity<TaskDialogWindow>,
    api_idx: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let (is_closed, prog_cb, handle) = entity.update(cx, |dlg, _| {
        (
            dlg.closed.get(),
            dlg.on_progress_button.clone(),
            dlg.self_handle.clone(),
        )
    });
    if is_closed {
        return;
    }
    if let (Some(cb), Some(handle)) = (prog_cb, handle) {
        let keep_open = cb(api_idx, &handle, window, cx);
        if keep_open {
            return;
        }
    }
    fire_window_result_once(entity, TaskDialogResult::ButtonPressed(api_idx), window, cx);
    defer_remove_window(window, cx);
}

impl Render for TaskDialogWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        FluentTheme::sync_window_appearance(window, cx);
        if self.needs_initial_focus {
            self.needs_initial_focus = false;
            window.focus(&self.focus_handle, cx);
        }

        let theme = cx.fluent_theme().clone();
        let colors = theme.colors.clone();
        let effective_backdrop = self
            .options
            .backdrop
            .unwrap_or(theme.backdrop)
            .clamp_supported();
        if effective_backdrop != self.applied_backdrop {
            effective_backdrop.apply(window);
            self.applied_backdrop = effective_backdrop;
        }
        let use_backdrop = effective_backdrop != Backdrop::None;
        let root_bg = if use_backdrop {
            gpui::transparent_black()
        } else {
            colors.solid_background
        };
        let titlebar_bg = if use_backdrop {
            colors.layer_default
        } else {
            colors.layer_alt
        };
        let active = window.is_window_active();
        let title_ink = if active {
            colors.text_primary
        } else {
            colors.text_secondary
        };

        let entity_btn = cx.entity().clone();
        let entity_ptr = cx.entity().clone();
        let entity_close = cx.entity().clone();
        let entity_hover = cx.entity().clone();
        let entity_key = cx.entity().clone();
        let entity_keyup = cx.entity().clone();

        let close_bg = if self.close_hovered {
            rgb_bytes(0xC4, 0x2B, 0x1C)
        } else {
            gpui::transparent_black()
        };
        let close_fg = if self.close_hovered {
            rgb_bytes(0xFF, 0xFF, 0xFF)
        } else {
            title_ink
        };

        // Compact 32px Fluent dialog title bar: title on left, drag region, single Close button.
        let titlebar = div()
            .w_full()
            .h(px(TD_TITLEBAR_H))
            .bg(titlebar_bg)
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .pl(px(12.0))
                    .pr(px(8.0))
                    .flex()
                    .items_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(title_ink)
                            .truncate()
                            .child(self.options.title.clone()),
                    ),
            )
            .child(
                div()
                    .id("td-win-close")
                    .w(px(TD_CAPTION_CLOSE_W))
                    .h(px(TD_TITLEBAR_H))
                    .bg(close_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Close)
                    .on_hover(move |hovered, _, cx| {
                        entity_hover.update(cx, |dlg, cx| {
                            dlg.close_hovered = *hovered;
                            cx.notify();
                        });
                    })
                    .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(move |_, window, cx| {
                        fire_window_result_once(
                            &entity_close,
                            TaskDialogResult::WindowClosed,
                            window,
                            cx,
                        );
                        defer_remove_window(window, cx);
                    })
                    .child(font_icon("ChromeClose").size(10.0).color(close_fg)),
            );

        let id_prefix = format!("td-win-{}", cx.entity_id().as_u64());
        let viewport_h = f32::from(window.viewport_size().height);
        let n = self.options.buttons.len();
        let bar_h = if n > 0 {
            2.0 * TD_PAD + TD_BUTTON_H + 1.0
        } else {
            0.0
        };
        let max_body_h = (viewport_h - TD_TITLEBAR_H - bar_h - 2.0 * TD_PAD - 44.0).max(60.0);

        let surface = build_dialog_surface(
            &id_prefix,
            &self.options,
            self.progress_key,
            self.indet_since,
            self.focused_btn,
            self.keyboard_focus,
            1.0,
            0.0,
            use_backdrop,
            Some(max_body_h),
            Rc::new(move |idx, window, cx| {
                activate_window_button(&entity_btn, idx, window, cx);
            }),
            Rc::new(move |cx| {
                entity_ptr.update(cx, |dlg, cx| {
                    if dlg.keyboard_focus {
                        dlg.keyboard_focus = false;
                        cx.notify();
                    }
                });
            }),
            window,
            cx,
        );

        div()
            .id("td-win-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(root_bg)
            .font_family(UI_FONT_FAMILY)
            .text_color(colors.text_primary)
            .flex()
            .flex_col()
            .on_key_down(
                move |ev: &KeyDownEvent, window, cx| match ev.keystroke.key.as_str() {
                    "escape" => {
                        fire_window_result_once(
                            &entity_key,
                            TaskDialogResult::WindowClosed,
                            window,
                            cx,
                        );
                        defer_remove_window(window, cx);
                        cx.stop_propagation();
                    }
                    "tab" => {
                        let delta = if ev.keystroke.modifiers.shift { -1 } else { 1 };
                        entity_key.update(cx, |dlg, cx| dlg.move_focus(delta, true, cx));
                        cx.stop_propagation();
                    }
                    "left" => {
                        entity_key.update(cx, |dlg, cx| dlg.move_focus(-1, false, cx));
                        cx.stop_propagation();
                    }
                    "right" => {
                        entity_key.update(cx, |dlg, cx| dlg.move_focus(1, false, cx));
                        cx.stop_propagation();
                    }
                    "enter" => {
                        let target = entity_key.update(cx, |dlg, _| {
                            dlg.focused_btn.or_else(|| {
                                default_button_index(
                                    dlg.options.buttons.len(),
                                    dlg.options.reverse_buttons,
                                )
                            })
                        });
                        if let Some(idx) = target {
                            activate_window_button(&entity_key, idx, window, cx);
                            cx.stop_propagation();
                        }
                    }
                    "space" => {
                        entity_key.update(cx, |dlg, _| {
                            if let Some(idx) = dlg.focused_btn {
                                dlg.space_pressed_btn = Some(idx);
                            }
                        });
                        cx.stop_propagation();
                    }
                    _ => {}
                },
            )
            .on_key_up(move |ev: &KeyUpEvent, window, cx| {
                if ev.keystroke.key.as_str() == "space" {
                    let pressed = entity_keyup.update(cx, |dlg, _| dlg.space_pressed_btn.take());
                    if let Some(idx) = pressed {
                        activate_window_button(&entity_keyup, idx, window, cx);
                        cx.stop_propagation();
                    }
                }
            })
            .child(titlebar)
            .child(surface)
    }
}

fn open_task_dialog_internal(
    options: TaskDialogOptions,
    on_result: Option<ResultCallback>,
    on_progress_button: Option<ProgressButtonHandler>,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let handle = TaskDialogHandle::new_pending(options);
    let handle_for_open = handle.clone();

    // Defer `open_window` outside any active event handler so Windows `CreateWindowEx` /
    // `ShowWindow` synchronous `WM_KILLFOCUS` / `WM_ACTIVATE` messages never re-enter a
    // currently borrowed GPUI `Window`.
    cx.defer(move |cx| {
        let options = {
            let mut inner = handle_for_open.inner.borrow_mut();
            if inner.closed {
                return;
            }
            match inner.pending_options.take() {
                Some(opts) => opts,
                None => return,
            }
        };

        let effective_backdrop = options
            .backdrop
            .unwrap_or_else(|| cx.fluent_theme().backdrop)
            .clamp_supported();
        let (win_w, win_h) = estimate_task_dialog_size(&options, true);
        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
        let win_title = options.title.clone();
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(win_title),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_background: effective_backdrop.to_gpui(),
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };

        let handle_in_window = handle_for_open.clone();
        let open_task = cx.open_window(window_options, move |window, cx| {
            FluentTheme::sync_window_appearance(window, cx);
            effective_backdrop.apply(window);
            let entity = cx.new(|cx| {
                TaskDialogWindow::new(
                    options,
                    effective_backdrop,
                    on_result,
                    on_progress_button,
                    cx,
                )
            });
            let any_win = window.window_handle();
            {
                let mut inner = handle_in_window.inner.borrow_mut();
                inner.entity = Some(entity.clone());
                inner.window = Some(any_win);
            }
            entity.update(cx, |dlg, _| {
                dlg.self_handle = Some(handle_in_window.clone());
            });

            let entity_obs = entity.clone();
            window
                .observe_window_appearance(move |window, cx| {
                    FluentTheme::sync_window_appearance(window, cx);
                    entity_obs.update(cx, |_, cx| cx.notify());
                })
                .detach();

            let entity_close = entity.clone();
            window.on_window_should_close(cx, move |window, cx| {
                fire_window_result_once(&entity_close, TaskDialogResult::WindowClosed, window, cx);
                true
            });

            entity
        });

        let handle_on_err = handle_for_open.clone();
        cx.spawn(async move |_| {
            if open_task.await.is_err() {
                handle_on_err.inner.borrow_mut().closed = true;
            }
        })
        .detach();
    });

    Some(handle)
}

/// Open a standalone top-level Fluent [`TaskDialog`] window (the GPUI counterpart of Velopack's
/// `xdialog` Direct2D Fluent dialog).
pub fn open_task_dialog(
    options: TaskDialogOptions,
    on_result: impl Fn(TaskDialogResult, &mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    open_task_dialog_internal(options, Some(Rc::new(on_result)), None, cx)
}

/// Open a standalone top-level Fluent progress [`TaskDialog`] window with a button callback
/// matching `xdialog::show_progress_with_callback`.
///
/// Return `true` from `on_button` to keep the dialog open (e.g. to show `"Cancelling..."`),
/// or `false` to close it immediately.
pub fn open_progress_task_dialog(
    options: TaskDialogOptions,
    on_button: impl Fn(usize, &TaskDialogHandle, &mut Window, &mut App) -> bool + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    open_task_dialog_internal(options, None, Some(Rc::new(on_button)), cx)
}

/// Shortcut matching `xdialog::show_message_info_ok`.
pub fn open_message_info_ok(
    title: impl Into<SharedString>,
    main_instruction: impl Into<SharedString>,
    message: impl Into<SharedString>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let opts = TaskDialogOptions::new(title)
        .main_instruction(main_instruction)
        .message(message)
        .icon(TaskDialogIcon::Information)
        .buttons(["OK"]);
    open_task_dialog(opts, move |_, w, cx| on_close(w, cx), cx)
}

/// Shortcut matching `xdialog::show_message_warn_ok`.
pub fn open_message_warn_ok(
    title: impl Into<SharedString>,
    main_instruction: impl Into<SharedString>,
    message: impl Into<SharedString>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let opts = TaskDialogOptions::new(title)
        .main_instruction(main_instruction)
        .message(message)
        .icon(TaskDialogIcon::Warning)
        .buttons(["OK"]);
    open_task_dialog(opts, move |_, w, cx| on_close(w, cx), cx)
}

/// Shortcut matching `xdialog::show_message_error_ok`.
pub fn open_message_error_ok(
    title: impl Into<SharedString>,
    main_instruction: impl Into<SharedString>,
    message: impl Into<SharedString>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let opts = TaskDialogOptions::new(title)
        .main_instruction(main_instruction)
        .message(message)
        .icon(TaskDialogIcon::Error)
        .buttons(["OK"]);
    open_task_dialog(opts, move |_, w, cx| on_close(w, cx), cx)
}

/// Shortcut matching `xdialog::show_message_ok_cancel` (`true` when OK is pressed).
pub fn open_message_ok_cancel(
    title: impl Into<SharedString>,
    main_instruction: impl Into<SharedString>,
    message: impl Into<SharedString>,
    icon: TaskDialogIcon,
    on_result: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let opts = TaskDialogOptions::new(title)
        .main_instruction(main_instruction)
        .message(message)
        .icon(icon)
        .buttons(["Cancel", "OK"]);
    open_task_dialog(
        opts,
        move |res, w, cx| on_result(res == TaskDialogResult::ButtonPressed(1), w, cx),
        cx,
    )
}

/// Shortcut matching `xdialog::show_message_yes_no` (`true` when Yes is pressed).
pub fn open_message_yes_no(
    title: impl Into<SharedString>,
    main_instruction: impl Into<SharedString>,
    message: impl Into<SharedString>,
    icon: TaskDialogIcon,
    on_result: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let opts = TaskDialogOptions::new(title)
        .main_instruction(main_instruction)
        .message(message)
        .icon(icon)
        .buttons(["No", "Yes"]);
    open_task_dialog(
        opts,
        move |res, w, cx| on_result(res == TaskDialogResult::ButtonPressed(1), w, cx),
        cx,
    )
}

/// Shortcut matching `xdialog::show_message_retry_cancel` (`true` when Retry is pressed).
pub fn open_message_retry_cancel(
    title: impl Into<SharedString>,
    main_instruction: impl Into<SharedString>,
    message: impl Into<SharedString>,
    icon: TaskDialogIcon,
    on_result: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Option<TaskDialogHandle> {
    let opts = TaskDialogOptions::new(title)
        .main_instruction(main_instruction)
        .message(message)
        .icon(icon)
        .buttons(["Cancel", "Retry"]);
    open_task_dialog(
        opts,
        move |res, w, cx| on_result(res == TaskDialogResult::ButtonPressed(1), w, cx),
        cx,
    )
}

// =================================================================================================
// In-window modal `TaskDialog` element (`IntoElement` / `RenderOnce`)
// =================================================================================================

/// In-window modal Fluent `TaskDialog` following the exact `velopack/xdialog` Fluent layout
/// (severity icons, 48px custom icon, 4px determinate/indeterminate ProgressBar, reversed
/// equal-width button bar, and keyboard-only focus rings).
#[derive(IntoElement)]
pub struct TaskDialog {
    id: ElementId,
    open: bool,
    options: TaskDialogOptions,
    on_result: Option<ResultCallback>,
}

impl TaskDialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            open: true,
            options: TaskDialogOptions::new(title),
            on_result: None,
        }
    }

    pub fn from_options(id: impl Into<ElementId>, options: TaskDialogOptions) -> Self {
        Self {
            id: id.into(),
            open: true,
            options,
            on_result: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn main_instruction(mut self, text: impl Into<SharedString>) -> Self {
        self.options.main_instruction = text.into();
        self
    }

    pub fn message(mut self, text: impl Into<SharedString>) -> Self {
        self.options.message = text.into();
        self
    }

    pub fn icon(mut self, icon: TaskDialogIcon) -> Self {
        self.options.icon = icon;
        self
    }

    pub fn buttons<I, S>(mut self, buttons: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<SharedString>,
    {
        self.options.buttons = buttons.into_iter().map(Into::into).collect();
        self
    }

    pub fn progress(mut self, progress: Option<TaskDialogProgress>) -> Self {
        self.options.progress = progress;
        self
    }

    pub fn reverse_buttons(mut self, reverse: bool) -> Self {
        self.options.reverse_buttons = reverse;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.options.width = Some(width);
        self
    }

    pub fn on_result(
        mut self,
        f: impl Fn(TaskDialogResult, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_result = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TaskDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        if !self.open {
            let store = TaskDialogStore::ensure(cx);
            if let Some(st) = store.dialogs.get_mut(&key) {
                st.was_open = false;
                st.keyboard_focus = false;
                st.space_pressed_btn = None;
            }
            return div().into_any_element();
        }

        let default_btn =
            default_button_index(self.options.buttons.len(), self.options.reverse_buttons);
        let is_indet = matches!(
            self.options.progress,
            Some(TaskDialogProgress::Indeterminate)
        );

        let (elapsed, just_opened, existing_fh, focused_btn, keyboard_focus, indet_since) = {
            let store = TaskDialogStore::ensure(cx);
            let st = store.dialogs.entry(key).or_default();
            let just = !st.was_open;
            if just {
                st.was_open = true;
                st.open_time = now;
                st.focused_btn = default_btn;
                st.keyboard_focus = false;
                st.space_pressed_btn = None;
            }
            if is_indet && !st.was_indeterminate {
                st.was_indeterminate = true;
                st.indet_since = now;
            } else if !is_indet {
                st.was_indeterminate = false;
            }
            (
                (now - st.open_time).max(0.0),
                just,
                st.focus_handle.clone(),
                st.focused_btn,
                st.keyboard_focus,
                st.indet_since,
            )
        };

        let focus_handle = match existing_fh {
            Some(fh) => fh,
            None => {
                let fh = cx.focus_handle();
                TaskDialogStore::ensure(cx)
                    .dialogs
                    .entry(key)
                    .or_default()
                    .focus_handle = Some(fh.clone());
                fh
            }
        };

        if just_opened || !focus_handle.is_focused(window) {
            window.focus(&focus_handle, cx);
        }

        let (scale, fade, active) = eval_dialog_entrance(elapsed, animate);
        if active {
            FluentAnimator::schedule_frame(window, cx);
        }

        let colors = cx.fluent_theme().colors.clone();
        let viewport = window.viewport_size();
        let hairline = hairline_px(window);
        let (est_w, _) = estimate_task_dialog_size(&self.options, false);
        let card_w = est_w * scale;
        let corner = TD_CORNER * scale;
        let inner_r = (corner - f32::from(hairline)).max(0.0);

        let on_result = self.on_result;
        let fire = Rc::new(move |res: TaskDialogResult, w: &mut Window, cx: &mut App| {
            if let Some(ref cb) = on_result {
                cb(res, w, cx);
            }
        });

        let id_str = self.id.to_string();
        let progress_key = anim_key(&ElementId::Name(format!("{id_str}-progress").into()));
        let fire_btn = fire.clone();
        let order = visual_button_order(self.options.buttons.len(), self.options.reverse_buttons);
        let max_body_h =
            (f32::from(viewport.height).min(self.options.max_height) - 220.0).max(80.0);

        let surface = build_dialog_surface(
            &id_str,
            &self.options,
            progress_key,
            indet_since,
            focused_btn,
            keyboard_focus,
            scale,
            inner_r,
            false,
            Some(max_body_h),
            Rc::new(move |idx, w, cx| fire_btn(TaskDialogResult::ButtonPressed(idx), w, cx)),
            Rc::new(move |cx| {
                let store = TaskDialogStore::ensure(cx);
                if let Some(st) = store.dialogs.get_mut(&key) {
                    st.keyboard_focus = false;
                }
            }),
            window,
            cx,
        );

        let card = div()
            .relative()
            .w(px(card_w))
            .max_h(px(self.options.max_height))
            .rounded(px(corner))
            .p(hairline)
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .w_full()
                    .rounded(px(inner_r))
                    .bg(colors.solid_background)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(surface),
            )
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(px(corner)),
                Edges::all(true),
            ));

        let fire_key = fire.clone();
        let fire_keyup = fire;
        let order_key = order;
        let overlay = div()
            .id(self.id)
            .track_focus(&focus_handle)
            .w(viewport.width)
            .h(viewport.height)
            .opacity(fade)
            .bg(rgba_bytes(0, 0, 0, 0x4d))
            .flex()
            .items_center()
            .justify_center()
            // Block hover, clicks, scrolling, and window chrome under the modal smoke backdrop.
            .occlude()
            .on_key_down(
                move |ev: &KeyDownEvent, w, cx| match ev.keystroke.key.as_str() {
                    "escape" => {
                        fire_key(TaskDialogResult::WindowClosed, w, cx);
                        cx.stop_propagation();
                    }
                    "tab" | "left" | "right" => {
                        if !order_key.is_empty() {
                            let (delta, wrap) = match ev.keystroke.key.as_str() {
                                "tab" => (if ev.keystroke.modifiers.shift { -1 } else { 1 }, true),
                                "left" => (-1, false),
                                _ => (1, false),
                            };
                            let store = TaskDialogStore::ensure(cx);
                            let st = store.dialogs.entry(key).or_default();
                            let cur = st
                                .focused_btn
                                .and_then(|idx| order_key.iter().position(|&x| x == idx))
                                .unwrap_or(0);
                            let len = order_key.len() as isize;
                            let next = if wrap {
                                (cur as isize + delta).rem_euclid(len) as usize
                            } else {
                                (cur as isize + delta).clamp(0, len - 1) as usize
                            };
                            st.focused_btn = Some(order_key[next]);
                            st.keyboard_focus = true;
                            w.refresh();
                            cx.stop_propagation();
                        }
                    }
                    "enter" => {
                        let target = TaskDialogStore::ensure(cx)
                            .dialogs
                            .get(&key)
                            .and_then(|st| st.focused_btn)
                            .or(default_btn);
                        if let Some(idx) = target {
                            fire_key(TaskDialogResult::ButtonPressed(idx), w, cx);
                            cx.stop_propagation();
                        }
                    }
                    "space" => {
                        let store = TaskDialogStore::ensure(cx);
                        if let Some(st) = store.dialogs.get_mut(&key) {
                            st.space_pressed_btn = st.focused_btn;
                            cx.stop_propagation();
                        }
                    }
                    _ => {}
                },
            )
            .on_key_up(move |ev: &KeyUpEvent, w, cx| {
                if ev.keystroke.key.as_str() == "space" {
                    let pressed = TaskDialogStore::ensure(cx)
                        .dialogs
                        .get_mut(&key)
                        .and_then(|st| st.space_pressed_btn.take());
                    if let Some(idx) = pressed {
                        fire_keyup(TaskDialogResult::ButtonPressed(idx), w, cx);
                        cx.stop_propagation();
                    }
                }
            })
            .child(card);

        deferred(anchored().position(point(px(0.0), px(0.0))).child(overlay))
            .with_priority(50)
            .into_any_element()
    }
}

/// Construct an in-window modal Fluent [`TaskDialog`].
pub fn task_dialog(id: impl Into<ElementId>, title: impl Into<SharedString>) -> TaskDialog {
    TaskDialog::new(id, title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_order_and_default_match_xdialog_fluent() {
        assert_eq!(visual_button_order(2, true), vec![1, 0]);
        assert_eq!(visual_button_order(3, true), vec![2, 1, 0]);
        assert_eq!(visual_button_order(2, false), vec![0, 1]);
        assert_eq!(default_button_index(2, true), Some(1));
        assert_eq!(default_button_index(2, false), Some(0));
        assert_eq!(default_button_index(0, true), None);
    }

    #[test]
    fn accent_follows_focus_and_disabled_in_progress_dialogs() {
        let def = Some(1);
        assert!(is_button_accent(1, false, def, None));
        assert!(is_button_accent(1, false, def, Some(1)));
        assert!(!is_button_accent(1, false, def, Some(0)));
        assert!(!is_button_accent(0, false, def, Some(0)));
        assert!(!is_button_accent(1, true, def, None));
        assert!(!is_button_accent(1, true, def, Some(1)));
    }

    #[test]
    fn progress_clamping_handles_non_finite() {
        assert_eq!(clamp_task_progress(f32::NAN), 0.0);
        assert_eq!(clamp_task_progress(f32::INFINITY), 0.0);
        assert_eq!(clamp_task_progress(f32::NEG_INFINITY), 0.0);
        assert_eq!(clamp_task_progress(-0.5), 0.0);
        assert_eq!(clamp_task_progress(1.5), 1.0);
        assert_eq!(clamp_task_progress(0.42), 0.42);
    }

    #[test]
    fn indeterminate_bars_match_xdialog_storyboard() {
        let w = 300.0;
        let b0 = eval_indeterminate_bars(0.0, w);
        assert_eq!(b0.len(), 1);
        assert!((b0[0].0 - (-120.0)).abs() < 1e-3);
        assert!((b0[0].1 - 120.0).abs() < 1e-3);

        assert_eq!(eval_indeterminate_bars(1.0, w).len(), 2);

        let bend = eval_indeterminate_bars(1.9999, w);
        assert_eq!(bend.len(), 1);
        assert!((bend[0].0 - 0.996 * w).abs() < 1.0);
    }

    #[test]
    fn window_size_respects_fluent_bounds() {
        let simple = TaskDialogOptions::new("App")
            .main_instruction("Hi")
            .message("Short.")
            .buttons(["OK"]);
        let (w, h) = estimate_task_dialog_size(&simple, false);
        assert!((TD_MIN_W..=TD_MAX_W).contains(&w));
        assert!(h >= TD_MIN_H);

        let prog = TaskDialogOptions::new("Updater")
            .main_instruction("Updating")
            .message("Downloading...")
            .indeterminate();
        let (pw, ph) = estimate_task_dialog_size(&prog, false);
        assert!(pw >= TD_PROGRESS_MIN_W + 2.0 * TD_PAD);
        assert!(ph < TD_MIN_H);
    }
}
