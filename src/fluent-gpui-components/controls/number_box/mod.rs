use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, ElementId, Entity, Focusable, Global, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, px,
};

use crate::controls::primitives::textbox_chrome_layer;
use crate::controls::text_box::{
    TB_FONT_SIZE, TB_HEIGHT, hit_test_input_x, paint_input_viewport, shape_input_line,
};
use crate::controls::text_input::{TextInputState, scroll_x_into_view};
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

// Exact WinUI 3 / `vendor/fluxent` NumberBox constants
// (`tb_metrics.h:8-19`, `tb_input.c:406-408`, `tb_factory.c:239-297`).
const NB_SPIN_BTN_W: f32 = 32.0;
const NB_UP_MARGIN: f32 = 4.0;
const NB_DN_MARGIN_L: f32 = 0.0;
const NB_DN_MARGIN_R: f32 = 4.0;
const NB_COL_UP_W: f32 = NB_SPIN_BTN_W + NB_UP_MARGIN * 2.0; // 40.0
const NB_COL_DN_W: f32 = NB_SPIN_BTN_W + NB_DN_MARGIN_L + NB_DN_MARGIN_R; // 36.0
const NB_SPIN_W: f32 = NB_COL_UP_W + NB_COL_DN_W; // 76.0
const NB_DELETE_BTN_W: f32 = 40.0;
const NB_MIN_WIDTH: f32 = 64.0 + NB_DELETE_BTN_W + NB_SPIN_W; // 180.0
const NB_REPEAT_DELAY_MS: u64 = 500;
const NB_REPEAT_INTERVAL_MS: u64 = 33;

/// Spin button placement matching `FluxNBSpinPlacement` (`flux_textbox_data.h:69-74`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberBoxSpinPlacement {
    Hidden = 0,
    Compact = 1,
    #[default]
    Inline = 2,
}

/// Validation mode matching `FluxNBValidation` (`flux_textbox_data.h:76-80`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberBoxValidation {
    #[default]
    Overwrite = 0,
    Disabled = 1,
}

type NumberCallback = Rc<dyn Fn(f64, &mut Window, &mut App)>;

struct NumberBoxEntry {
    input: Entity<TextInputState>,
    synced_value: Option<f64>,
    live_value: f64,
    was_focused: bool,
    text_hovered: bool,
    viewport: Option<Bounds<Pixels>>,
    spin_dir: i32,
    spin_inside: bool,
    spin_gen: u64,
}

#[derive(Default)]
struct NumberBoxStore {
    entries: HashMap<u64, NumberBoxEntry>,
}

impl Global for NumberBoxStore {}

impl NumberBoxStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn ensure_entry(
        key: u64,
        initial_text: String,
        value: f64,
        cx: &mut App,
    ) -> &mut NumberBoxEntry {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().entries.contains_key(&key) {
            let input = cx.new(|cx| TextInputState::new(initial_text, cx));
            cx.global_mut::<Self>().entries.insert(
                key,
                NumberBoxEntry {
                    input,
                    synced_value: Some(value),
                    live_value: value,
                    was_focused: false,
                    text_hovered: false,
                    viewport: None,
                    spin_dir: 0,
                    spin_inside: false,
                    spin_gen: 0,
                },
            );
        }
        cx.global_mut::<Self>().entries.get_mut(&key).unwrap()
    }
}

/// Exact port of `nb_spin_enabled` (`nb_validate.c:18-22`).
pub(crate) fn nb_spin_enabled(
    value: f64,
    min: f64,
    max: f64,
    wrap_enabled: bool,
    validation: NumberBoxValidation,
    up: bool,
) -> bool {
    if value.is_nan() {
        return false;
    }
    if wrap_enabled || validation != NumberBoxValidation::Overwrite {
        return true;
    }
    if up { value < max } else { value > min }
}

/// Format a `NumberBox` value cleanly matching `nb_format_value` (`nb_validate.c:105-134`):
/// - Uses explicit `precision` when requested;
/// - Otherwise formats whole numbers without `.0` (with thousands grouping omitted for clean editing
///   or plain decimal matching `nb_format_int`) and decimals cleanly with up to 6 significant digits.
pub(crate) fn nb_format_value(v: f64, precision: Option<usize>) -> String {
    if v.is_nan() {
        return String::new();
    }
    let clean = if v == 0.0 { 0.0 } else { v };
    if let Some(p) = precision {
        return format!("{clean:.p$}");
    }
    if (-1e15..=1e15).contains(&clean) && (clean - clean.trunc()).abs() < 1e-9 {
        format!("{}", clean.trunc() as i64)
    } else {
        // Round to 6 decimal places to eliminate IEEE-754 stepping dust (`0.1 + 0.2 = 0.30000000000000004`)
        let rounded = (clean * 1_000_000.0).round() / 1_000_000.0;
        let s = format!("{rounded:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Parse user-entered numeric string (trimming whitespace and thousands commas) matching `nb_parse`.
pub(crate) fn nb_parse_value(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cleaned: String = trimmed.chars().filter(|&c| c != ',').collect();
    let v = cleaned.parse::<f64>().ok()?;
    if v.is_finite() { Some(v) } else { None }
}

/// Coerce / wrap a stepped or validated value matching `nb_coerce_value` + `nb_wrap` (`nb_validate.c:140-263`).
pub(crate) fn nb_coerce_step(
    current: f64,
    delta: f64,
    min: f64,
    max: f64,
    wrap_enabled: bool,
    validation: NumberBoxValidation,
) -> f64 {
    if current.is_nan() {
        return current;
    }
    let mut v = current + delta;
    // Clean tiny binary float error when stepping by fractional increments like 0.25 or 0.1
    v = (v * 1_000_000_000.0).round() / 1_000_000_000.0;
    if wrap_enabled {
        if v > max {
            v = min;
        } else if v < min {
            v = max;
        }
    } else if validation == NumberBoxValidation::Overwrite {
        v = v.clamp(min, max);
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn apply_validated_text(
    key: u64,
    min: f64,
    max: f64,
    precision: Option<usize>,
    validation: NumberBoxValidation,
    on_change: Option<&NumberCallback>,
    window: &mut Window,
    cx: &mut App,
) -> f64 {
    let (input, cur_val) = {
        let store = NumberBoxStore::ensure(cx);
        let Some(entry) = store.entries.get(&key) else {
            return 0.0;
        };
        (entry.input.clone(), entry.live_value)
    };
    let text = input.read(cx).text().to_string();
    let next_val = match nb_parse_value(&text) {
        Some(parsed) => {
            let coerced = if validation == NumberBoxValidation::Overwrite {
                parsed.clamp(min, max)
            } else {
                parsed
            };
            coerced
        }
        None => {
            if validation == NumberBoxValidation::Overwrite {
                cur_val
            } else {
                f64::NAN
            }
        }
    };
    let formatted = nb_format_value(next_val, precision);
    input.update(cx, |s, cx| s.set_text_silent(formatted, cx));
    let changed = (next_val - cur_val).abs() > 1e-12 && !(next_val.is_nan() && cur_val.is_nan());
    if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
        entry.live_value = next_val;
        entry.synced_value = Some(next_val);
    }
    if changed {
        if let Some(cb) = on_change {
            cb(next_val, window, cx);
        }
    }
    next_val
}

#[allow(clippy::too_many_arguments)]
fn step_number_box(
    key: u64,
    delta: f64,
    min: f64,
    max: f64,
    precision: Option<usize>,
    wrap_enabled: bool,
    validation: NumberBoxValidation,
    on_change: Option<&NumberCallback>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    // First validate any pending user edit (`nb_step_value`, `nb_validate.c:248-263`).
    let base = apply_validated_text(key, min, max, precision, validation, on_change, window, cx);
    if base.is_nan() {
        return false;
    }
    let next = nb_coerce_step(base, delta, min, max, wrap_enabled, validation);
    let formatted = nb_format_value(next, precision);
    let (input, changed) = {
        let store = NumberBoxStore::ensure(cx);
        let Some(entry) = store.entries.get_mut(&key) else {
            return false;
        };
        let changed = (next - entry.live_value).abs() > 1e-12;
        entry.live_value = next;
        entry.synced_value = Some(next);
        (entry.input.clone(), changed)
    };
    input.update(cx, |s, cx| s.set_text_silent(formatted, cx));
    if changed {
        if let Some(cb) = on_change {
            cb(next, window, cx);
        }
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn spawn_spin_repeat(
    key: u64,
    token: u64,
    direction: i32,
    step: f64,
    min: f64,
    max: f64,
    precision: Option<usize>,
    wrap_enabled: bool,
    validation: NumberBoxValidation,
    on_change: Option<NumberCallback>,
    window: &mut Window,
    cx: &mut App,
) {
    window
        .spawn(cx, async move |async_cx| {
            async_cx
                .background_executor()
                .timer(Duration::from_millis(NB_REPEAT_DELAY_MS))
                .await;
            loop {
                let keep_going = async_cx
                    .update(|window, cx| {
                        let (should_step, cur_val) = {
                            let store = NumberBoxStore::ensure(cx);
                            let Some(entry) = store.entries.get(&key) else {
                                return false;
                            };
                            if entry.spin_gen != token || entry.spin_dir != direction {
                                return false;
                            }
                            (entry.spin_inside, entry.live_value)
                        };
                        if !should_step {
                            return true;
                        }
                        if !nb_spin_enabled(
                            cur_val,
                            min,
                            max,
                            wrap_enabled,
                            validation,
                            direction > 0,
                        ) {
                            if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                                entry.spin_dir = 0;
                            }
                            return false;
                        }
                        step_number_box(
                            key,
                            direction as f64 * step,
                            min,
                            max,
                            precision,
                            wrap_enabled,
                            validation,
                            on_change.as_ref(),
                            window,
                            cx,
                        );
                        window.refresh();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
                async_cx
                    .background_executor()
                    .timer(Duration::from_millis(NB_REPEAT_INTERVAL_MS))
                    .await;
            }
        })
        .detach();
}

/// WinUI 3 `NumberBox` ported 1-to-1 from
/// `vendor/fluxent/src/controls/draw/flux_textbox_record.c:633-780`,
/// `src/controls/textbox/{nb_validate,tb_input,tb_factory}.c`, and `src/input/flux_input_scroll.c:571-584`:
/// - Full editable numeric text input with validation on `Enter` / blur and revert on `Escape`.
/// - Keyboard stepping: `Up`/`Down` (`±step`), `PageUp`/`PageDown` (`±large_change`).
/// - Mouse wheel stepping when focused (`±step`).
/// - Inline Clear button (`40px` slot) when focused & non-empty.
/// - Inline Spin buttons in exact WinUI 3 order (**Up** `40px` col, then **Down** `36px` col) with
///   per-direction disabled state at `min`/`max`, independent hover chrome, and `500ms`/`33ms` hold-to-repeat.
#[derive(IntoElement)]
pub struct NumberBox {
    id: ElementId,
    header: Option<SharedString>,
    placeholder: SharedString,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    large_change: Option<f64>,
    precision: Option<usize>,
    wrap_enabled: bool,
    spin_placement: NumberBoxSpinPlacement,
    validation: NumberBoxValidation,
    enabled: bool,
    width: Option<f32>,
    on_change: Option<NumberCallback>,
}

impl NumberBox {
    pub fn new(id: impl Into<ElementId>, value: f64) -> Self {
        Self {
            id: id.into(),
            header: None,
            placeholder: SharedString::default(),
            value,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: 1.0,
            large_change: None,
            precision: None,
            wrap_enabled: false,
            spin_placement: NumberBoxSpinPlacement::Inline,
            validation: NumberBoxValidation::Overwrite,
            enabled: true,
            width: None,
            on_change: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub fn large_change(mut self, large_change: f64) -> Self {
        self.large_change = Some(large_change);
        self
    }

    pub fn precision(mut self, precision: usize) -> Self {
        self.precision = Some(precision);
        self
    }

    pub fn wrap_enabled(mut self, wrap: bool) -> Self {
        self.wrap_enabled = wrap;
        self
    }

    pub fn spin_placement(mut self, placement: NumberBoxSpinPlacement) -> Self {
        self.spin_placement = placement;
        self
    }

    pub fn validation(mut self, validation: NumberBoxValidation) -> Self {
        self.validation = validation;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for NumberBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let clear_id = ElementId::Name(format!("{id_str}-del").into());
        let clear_key = anim_key(&clear_id);
        let up_id = ElementId::Name(format!("{id_str}-up").into());
        let up_key = anim_key(&up_id);
        let dn_id = ElementId::Name(format!("{id_str}-dn").into());
        let dn_key = anim_key(&dn_id);

        let initial_fmt = nb_format_value(self.value, self.precision);
        let (input, prev_focused, text_hovered, spin_dir, vp_bounds) = {
            let entry = NumberBoxStore::ensure_entry(key, initial_fmt.clone(), self.value, cx);
            let input = entry.input.clone();
            let was_focused = entry.was_focused;
            let text_hovered = entry.text_hovered;
            let spin_dir = entry.spin_dir;
            let vp = entry.viewport;

            // Sync external prop changes when not actively typing or when external value moved.
            let external_changed = entry.synced_value.is_none_or(|sv| {
                (sv - self.value).abs() > 1e-12 && !(sv.is_nan() && self.value.is_nan())
            });
            if external_changed {
                entry.synced_value = Some(self.value);
                entry.live_value = self.value;
                let inp = input.clone();
                let fmt = initial_fmt;
                window.defer(cx, move |_, cx| {
                    inp.update(cx, |s, cx| s.set_text_silent(fmt, cx));
                });
            }
            (input, was_focused, text_hovered, spin_dir, vp)
        };

        let focus_handle = input.read(cx).focus_handle(cx);
        let is_focused =
            self.enabled && focus_handle.is_focused(window) && window.is_window_active();

        // Handle focus / blur transitions (`tb_on_blur:774-788`).
        if is_focused != prev_focused {
            NumberBoxStore::ensure(cx)
                .entries
                .get_mut(&key)
                .unwrap()
                .was_focused = is_focused;
            if !is_focused {
                let on_change_blur = self.on_change.clone();
                let min = self.min;
                let max = self.max;
                let prec = self.precision;
                let val_mode = self.validation;
                let inp = input.clone();
                window.defer(cx, move |w, cx| {
                    if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                        entry.spin_dir = 0;
                        entry.spin_gen = entry.spin_gen.wrapping_add(1);
                    }
                    inp.update(cx, |s, cx| s.on_blur(cx));
                    apply_validated_text(
                        key,
                        min,
                        max,
                        prec,
                        val_mode,
                        on_change_blur.as_ref(),
                        w,
                        cx,
                    );
                });
            }
        }

        let (raw_text, cursor, sel_s, sel_e, scroll_x) = {
            let s = input.read(cx);
            let (ss, se) = s.selection_raw();
            (
                s.text().to_string(),
                s.cursor(),
                ss,
                se,
                s.scroll_offset_x(),
            )
        };

        // Keep horizontal scroll synced to caret.
        let effective_scroll_x = if let Some(vp) = vp_bounds {
            let vis_w = f32::from(vp.size.width);
            if raw_text.is_empty() {
                0.0
            } else {
                let shaped = shape_input_line(window, &raw_text, TB_FONT_SIZE, gpui::black());
                let caret_x = f32::from(shaped.x_for_index(cursor.min(raw_text.len())));
                let next_scroll =
                    scroll_x_into_view(caret_x, f32::from(shaped.width()), vis_w, scroll_x);
                if (next_scroll - scroll_x).abs() > 0.5 {
                    let inp = input.clone();
                    window.defer(cx, move |_, cx| {
                        inp.update(cx, |s, _| s.set_scroll_offset_x(next_scroll));
                    });
                }
                next_scroll
            }
        } else {
            scroll_x
        };

        // Exact `flux_textbox_record.c:768`: only text-zone hover brightens NumberBox chrome!
        let target_bg = if !self.enabled {
            colors.ctrl_fill_disabled
        } else if is_focused {
            colors.ctrl_fill_input_active
        } else if text_hovered {
            colors.ctrl_fill_secondary
        } else {
            colors.ctrl_fill_default
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);

        let text_primary = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let placeholder_color = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let selection_color = colors.accent_default.opacity(0x66 as f32 / 255.0);
        let caret_visible =
            FluentAnimator::step_caret_blink(key, is_focused && sel_s == sel_e, cursor, window, cx);

        let spin_visible = self.spin_placement == NumberBoxSpinPlacement::Inline;
        let show_clear = self.enabled && !raw_text.is_empty() && is_focused;
        let cur_val = NumberBoxStore::ensure(cx)
            .entries
            .get(&key)
            .map(|e| e.live_value)
            .unwrap_or(self.value);
        let up_enabled = self.enabled
            && nb_spin_enabled(
                cur_val,
                self.min,
                self.max,
                self.wrap_enabled,
                self.validation,
                true,
            );
        let dn_enabled = self.enabled
            && nb_spin_enabled(
                cur_val,
                self.min,
                self.max,
                self.wrap_enabled,
                self.validation,
                false,
            );

        // Text viewport zone (`NB_ZONE_TEXT`, IBeam cursor)
        let text_paint = raw_text.clone();
        let placeholder_paint = self.placeholder.to_string();
        let text_down = raw_text.clone();
        let text_move = raw_text;
        let inp_down = input.clone();
        let inp_move = input.clone();
        let inp_up = input.clone();
        let inp_up_out = input.clone();
        let fh_vp = focus_handle.clone();

        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-vp").into()))
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .pl(px(metrics::TEXTBOX_PAD_L))
            .pr(px(metrics::TEXTBOX_PAD_R))
            .child(
                canvas(
                    move |bounds, _w, cx| {
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            entry.viewport = Some(bounds);
                        }
                    },
                    move |bounds, _, window, cx| {
                        let inner = Bounds::from_corners(
                            gpui::point(
                                bounds.origin.x + px(metrics::TEXTBOX_PAD_L),
                                bounds.origin.y,
                            ),
                            gpui::point(
                                (bounds.origin.x + bounds.size.width - px(metrics::TEXTBOX_PAD_R))
                                    .max(bounds.origin.x + px(metrics::TEXTBOX_PAD_L)),
                                bounds.origin.y + bounds.size.height,
                            ),
                        );
                        paint_input_viewport(
                            inner,
                            &text_paint,
                            &placeholder_paint,
                            cursor,
                            sel_s,
                            sel_e,
                            effective_scroll_x,
                            false,
                            is_focused,
                            false,
                            caret_visible,
                            text_primary,
                            placeholder_color,
                            selection_color,
                            colors.text_primary,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            );

        if self.enabled {
            viewport = viewport
                .cursor_text()
                .on_hover(move |&h, w, cx| {
                    if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                        if entry.text_hovered != h {
                            entry.text_hovered = h;
                            FluentAnimator::schedule_frame(w, cx);
                            w.refresh();
                        }
                    }
                })
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, w, cx| {
                    let was_foc = fh_vp.is_focused(w);
                    if !was_foc {
                        w.focus(&fh_vp, cx);
                        inp_down.update(cx, |s, cx| s.select_all(cx));
                        return;
                    }
                    let vp_x = NumberBoxStore::ensure(cx)
                        .entries
                        .get(&key)
                        .and_then(|e| e.viewport)
                        .map(|b| f32::from(b.origin.x) + metrics::TEXTBOX_PAD_L)
                        .unwrap_or(0.0);
                    let pos = hit_test_input_x(
                        w,
                        vp_x,
                        effective_scroll_x,
                        f32::from(ev.position.x),
                        &text_down,
                        false,
                    );
                    inp_down.update(cx, |s, cx| {
                        s.pointer_down(pos, ev.click_count, ev.modifiers.shift, cx);
                    });
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, w, cx| {
                    if !inp_move.read(cx).is_dragging() {
                        return;
                    }
                    let vp_x = NumberBoxStore::ensure(cx)
                        .entries
                        .get(&key)
                        .and_then(|e| e.viewport)
                        .map(|b| f32::from(b.origin.x) + metrics::TEXTBOX_PAD_L)
                        .unwrap_or(0.0);
                    let pos = hit_test_input_x(
                        w,
                        vp_x,
                        effective_scroll_x,
                        f32::from(ev.position.x),
                        &text_move,
                        false,
                    );
                    inp_move.update(cx, |s, cx| s.pointer_drag(pos, cx));
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _w, cx| {
                    inp_up.update(cx, |s, cx| s.pointer_finish(cx));
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _w, cx| {
                    inp_up_out.update(cx, |s, cx| s.pointer_finish(cx));
                });
        }

        let small_change = self.step;
        let large_change = self.large_change.unwrap_or(self.step * 10.0);
        let min = self.min;
        let max = self.max;
        let precision = self.precision;
        let wrap_enabled = self.wrap_enabled;
        let validation = self.validation;
        let on_change = self.on_change;

        let mut box_el = div()
            .id(self.id)
            .relative()
            .min_w(px(if spin_visible { NB_MIN_WIDTH } else { 64.0 }))
            .h(px(TB_HEIGHT))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .child(textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                is_focused,
                colors.clone(),
            ))
            .child(viewport);

        if let Some(w) = self.width {
            box_el = box_el.w(px(w));
        }

        // Inline Clear button (`nb_draw_delete`, `40px` slot, `NB_INNER_M = {0, 4, 4, 4}`)
        if show_clear {
            let (clr_hov, clr_prs) = FluentAnimator::global(cx)
                .controls
                .get(&clear_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let clr_bg = if clr_hov && clr_prs {
                colors.ctrl_alt_fill_tertiary
            } else if clr_hov {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let clr_fg = if clr_hov && clr_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let inp_clr = input.clone();
            let fh_clr = focus_handle.clone();
            box_el = box_el.child(
                div()
                    .w(px(NB_DELETE_BTN_W))
                    .h_full()
                    .pr(px(4.0))
                    .py(px(4.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id(clear_id)
                            .size_full()
                            .rounded(px(metrics::CORNER_RADIUS))
                            .bg(clr_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_hover(move |&h, w, cx| {
                                FluentAnimator::set_hovered(clear_key, h, w, cx);
                            })
                            .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                                FluentAnimator::set_pressed(clear_key, true, w, cx);
                                w.focus(&fh_clr, cx);
                                cx.stop_propagation();
                            })
                            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                                FluentAnimator::set_pressed(clear_key, false, w, cx);
                            })
                            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                                FluentAnimator::set_pressed(clear_key, false, w, cx);
                            })
                            .on_click(move |_, _w, cx| {
                                inp_clr.update(cx, |s, cx| s.clear(cx));
                            })
                            .child(font_icon("Close").size(12.0).color(clr_fg)),
                    ),
            );
        }

        // Exact C inline spin buttons: Up FIRST (`40px` col), Down SECOND (`36px` col)!
        if spin_visible {
            let (up_hov_raw, up_prs_raw) = FluentAnimator::global(cx)
                .controls
                .get(&up_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let up_hov = up_enabled && up_hov_raw;
            let up_prs = up_hov && (up_prs_raw || spin_dir > 0);
            let up_bg = if up_prs {
                colors.ctrl_alt_fill_tertiary
            } else if up_hov {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let up_fg = if !up_enabled {
                colors.text_disabled
            } else if up_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };

            let (dn_hov_raw, dn_prs_raw) = FluentAnimator::global(cx)
                .controls
                .get(&dn_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let dn_hov = dn_enabled && dn_hov_raw;
            let dn_prs = dn_hov && (dn_prs_raw || spin_dir < 0);
            let dn_bg = if dn_prs {
                colors.ctrl_alt_fill_tertiary
            } else if dn_hov {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let dn_fg = if !dn_enabled {
                colors.text_disabled
            } else if dn_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };

            let cb_up = on_change.clone();
            let cb_dn = on_change.clone();

            let mut up_btn = div()
                .id(up_id)
                .size_full()
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(up_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon("ChevronUp").size(TB_FONT_SIZE).color(up_fg));

            if up_enabled {
                up_btn = up_btn
                    .on_hover(move |&h, w, cx| {
                        FluentAnimator::set_hovered(up_key, h, w, cx);
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            if entry.spin_dir > 0 {
                                entry.spin_inside = h;
                            }
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(up_key, true, w, cx);
                        let token = {
                            let entry = NumberBoxStore::ensure(cx).entries.get_mut(&key).unwrap();
                            entry.spin_gen = entry.spin_gen.wrapping_add(1);
                            entry.spin_dir = 1;
                            entry.spin_inside = true;
                            entry.spin_gen
                        };
                        step_number_box(
                            key,
                            small_change,
                            min,
                            max,
                            precision,
                            wrap_enabled,
                            validation,
                            cb_up.as_ref(),
                            w,
                            cx,
                        );
                        spawn_spin_repeat(
                            key,
                            token,
                            1,
                            small_change,
                            min,
                            max,
                            precision,
                            wrap_enabled,
                            validation,
                            cb_up.clone(),
                            w,
                            cx,
                        );
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(up_key, false, w, cx);
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            entry.spin_dir = 0;
                            entry.spin_inside = false;
                            entry.spin_gen = entry.spin_gen.wrapping_add(1);
                        }
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(up_key, false, w, cx);
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            entry.spin_dir = 0;
                            entry.spin_inside = false;
                            entry.spin_gen = entry.spin_gen.wrapping_add(1);
                        }
                    });
            } else {
                up_btn = up_btn.on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                });
            }

            let mut dn_btn = div()
                .id(dn_id)
                .size_full()
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(dn_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon("ChevronDown").size(TB_FONT_SIZE).color(dn_fg));

            if dn_enabled {
                dn_btn = dn_btn
                    .on_hover(move |&h, w, cx| {
                        FluentAnimator::set_hovered(dn_key, h, w, cx);
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            if entry.spin_dir < 0 {
                                entry.spin_inside = h;
                            }
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(dn_key, true, w, cx);
                        let token = {
                            let entry = NumberBoxStore::ensure(cx).entries.get_mut(&key).unwrap();
                            entry.spin_gen = entry.spin_gen.wrapping_add(1);
                            entry.spin_dir = -1;
                            entry.spin_inside = true;
                            entry.spin_gen
                        };
                        step_number_box(
                            key,
                            -small_change,
                            min,
                            max,
                            precision,
                            wrap_enabled,
                            validation,
                            cb_dn.as_ref(),
                            w,
                            cx,
                        );
                        spawn_spin_repeat(
                            key,
                            token,
                            -1,
                            small_change,
                            min,
                            max,
                            precision,
                            wrap_enabled,
                            validation,
                            cb_dn.clone(),
                            w,
                            cx,
                        );
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(dn_key, false, w, cx);
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            entry.spin_dir = 0;
                            entry.spin_inside = false;
                            entry.spin_gen = entry.spin_gen.wrapping_add(1);
                        }
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(dn_key, false, w, cx);
                        if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
                            entry.spin_dir = 0;
                            entry.spin_inside = false;
                            entry.spin_gen = entry.spin_gen.wrapping_add(1);
                        }
                    });
            } else {
                dn_btn = dn_btn.on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                });
            }

            box_el = box_el
                .child(
                    div()
                        .w(px(NB_COL_UP_W))
                        .h_full()
                        .p(px(NB_UP_MARGIN))
                        .flex_shrink_0()
                        .child(up_btn),
                )
                .child(
                    div()
                        .w(px(NB_COL_DN_W))
                        .h_full()
                        .pl(px(NB_DN_MARGIN_L))
                        .pr(px(NB_DN_MARGIN_R))
                        .py(px(NB_UP_MARGIN))
                        .flex_shrink_0()
                        .child(dn_btn),
                );
        }

        if self.enabled {
            let inp_key = input.clone();
            let fh_blur = focus_handle.clone();
            let fh_wheel = focus_handle.clone();
            let cb_key = on_change.clone();
            let cb_wheel = on_change;

            box_el = box_el
                .track_focus(&focus_handle)
                .tab_stop(true)
                .on_mouse_down_out(move |_: &MouseDownEvent, w, cx| {
                    if fh_blur.is_focused(w) {
                        w.blur(cx);
                    }
                })
                .on_scroll(move |ev: &ScrollEvent, w, cx| {
                    // Exact `input_dispatch_number_box_wheel` (`flux_input_scroll.c:571-575`):
                    // only steps when focused!
                    if !fh_wheel.is_focused(w) {
                        return;
                    }
                    let dy = match ev.delta {
                        ScrollDelta::Lines(p) | ScrollDelta::Pages(p) => p.y,
                        ScrollDelta::Pixels(p) => f32::from(p.y),
                    };
                    if dy.abs() < 1e-4 {
                        return;
                    }
                    let delta = if dy > 0.0 {
                        small_change
                    } else {
                        -small_change
                    };
                    step_number_box(
                        key,
                        delta,
                        min,
                        max,
                        precision,
                        wrap_enabled,
                        validation,
                        cb_wheel.as_ref(),
                        w,
                        cx,
                    );
                    cx.stop_propagation();
                    w.refresh();
                })
                .on_key_down(
                    move |ev: &KeyDownEvent, w, cx| match ev.keystroke.key.as_str() {
                        "up" => {
                            step_number_box(
                                key,
                                small_change,
                                min,
                                max,
                                precision,
                                wrap_enabled,
                                validation,
                                cb_key.as_ref(),
                                w,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                        "down" => {
                            step_number_box(
                                key,
                                -small_change,
                                min,
                                max,
                                precision,
                                wrap_enabled,
                                validation,
                                cb_key.as_ref(),
                                w,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                        "pageup" => {
                            step_number_box(
                                key,
                                large_change,
                                min,
                                max,
                                precision,
                                wrap_enabled,
                                validation,
                                cb_key.as_ref(),
                                w,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                        "pagedown" => {
                            step_number_box(
                                key,
                                -large_change,
                                min,
                                max,
                                precision,
                                wrap_enabled,
                                validation,
                                cb_key.as_ref(),
                                w,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                        "enter" => {
                            apply_validated_text(
                                key,
                                min,
                                max,
                                precision,
                                validation,
                                cb_key.as_ref(),
                                w,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                        "escape" => {
                            let cur = NumberBoxStore::ensure(cx)
                                .entries
                                .get(&key)
                                .map(|e| e.live_value)
                                .unwrap_or(0.0);
                            let fmt = nb_format_value(cur, precision);
                            inp_key.update(cx, |s, cx| s.set_text_silent(fmt, cx));
                            cx.stop_propagation();
                        }
                        _ => {
                            inp_key.update(cx, |s, cx| s.handle_key_down(ev, w, cx));
                        }
                    },
                );
        }

        if let Some(header) = self.header {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_primary)
                        .child(header),
                )
                .child(box_el)
                .into_any_element()
        } else {
            box_el.into_any_element()
        }
    }
}

pub fn number_box(id: impl Into<ElementId>, value: f64) -> NumberBox {
    NumberBox::new(id, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_box_metrics_match_tb_metrics_h() {
        assert_eq!(NB_SPIN_BTN_W, 32.0);
        assert_eq!(NB_COL_UP_W, 40.0);
        assert_eq!(NB_COL_DN_W, 36.0);
        assert_eq!(NB_SPIN_W, 76.0);
        assert_eq!(NB_DELETE_BTN_W, 40.0);
        assert_eq!(NB_MIN_WIDTH, 180.0);
    }

    #[test]
    fn number_box_parse_format_and_spin_bounds_match_nb_validate_c() {
        assert_eq!(nb_format_value(1.0, None), "1");
        assert_eq!(nb_format_value(100.0, None), "100");
        assert_eq!(nb_format_value(1.5, None), "1.5");
        assert_eq!(nb_format_value(1.5, Some(2)), "1.50");
        assert_eq!(nb_format_value(f64::NAN, None), "");

        assert_eq!(nb_parse_value(" 1,234.5 "), Some(1234.5));
        assert_eq!(nb_parse_value("abc"), None);
        assert_eq!(nb_parse_value(""), None);

        assert!(!nb_spin_enabled(
            0.0,
            0.0,
            100.0,
            false,
            NumberBoxValidation::Overwrite,
            false
        ));
        assert!(nb_spin_enabled(
            0.0,
            0.0,
            100.0,
            false,
            NumberBoxValidation::Overwrite,
            true
        ));
        assert!(!nb_spin_enabled(
            100.0,
            0.0,
            100.0,
            false,
            NumberBoxValidation::Overwrite,
            true
        ));
        assert!(nb_spin_enabled(
            100.0,
            0.0,
            100.0,
            true,
            NumberBoxValidation::Overwrite,
            true
        ));

        assert_eq!(
            nb_coerce_step(
                100.0,
                1.0,
                0.0,
                100.0,
                false,
                NumberBoxValidation::Overwrite
            ),
            100.0
        );
        assert_eq!(
            nb_coerce_step(100.0, 1.0, 0.0, 100.0, true, NumberBoxValidation::Overwrite),
            0.0
        );
        assert_eq!(
            nb_coerce_step(0.0, -1.0, 0.0, 100.0, true, NumberBoxValidation::Overwrite),
            100.0
        );
    }
}
