mod format;
use crate::controls::callbacks::UiEvent;
pub use format::{NumberBoxEdit, NumberFormatter};
use format::{NumberFormat, coerce, same};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, ElementId, Entity, Focusable, Global, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    RenderOnce, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, px,
};

use crate::controls::primitives::textbox_chrome_layer;
use crate::controls::text_box::{TB_FONT_SIZE, TB_HEIGHT};
use crate::controls::text_input::{TextInputState, layout::InputLayout};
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
    #[default]
    Hidden = 0,
    Compact = 1,
    Inline = 2,
}

/// Validation mode matching `FluxNBValidation` (`flux_textbox_data.h:76-80`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberBoxValidation {
    #[default]
    Overwrite = 0,
    Disabled = 1,
}

type NumberCallback = Rc<dyn Fn(f64, f64, &mut Window, &mut App)>;

struct NumberBoxEntry {
    input: Entity<TextInputState>,
    synced_value: Option<f64>,
    formatted: String,
    live_value: f64,
    format: NumberFormat,
    external_text: Option<String>,
    was_focused: bool,
    text_hovered: bool,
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
            let input = cx.new(|cx| TextInputState::new(initial_text.clone(), cx));
            cx.global_mut::<Self>().entries.insert(
                key,
                NumberBoxEntry {
                    input,
                    formatted: initial_text,
                    synced_value: Some(value),
                    live_value: value,
                    format: NumberFormat::default(),
                    external_text: None,
                    was_focused: false,
                    text_hovered: false,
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
    if trimmed.contains(',') {
        let unsigned = trimmed.trim_start_matches(['+', '-']);
        let integer = unsigned.split(['.', 'e', 'E']).next()?;
        if unsigned[integer.len()..].contains(',') {
            return None;
        }
        for (i, part) in integer.split(',').enumerate() {
            if !part.bytes().all(|b| b.is_ascii_digit())
                || (i == 0 && !(1..=3).contains(&part.len()))
                || (i > 0 && part.len() != 3)
            {
                return None;
            }
        }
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
        v = coerce(v, min, max, validation);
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
    let (input, cur_val, format) = {
        let store = NumberBoxStore::ensure(cx);
        let Some(entry) = store.entries.get(&key) else {
            return 0.0;
        };
        (entry.input.clone(), entry.live_value, entry.format.clone())
    };
    let text = input.read(cx).text().to_string();
    let edit = format.validate(&text, cur_val, min, max, precision, validation);
    let next_val = edit.value;
    let changed = edit.changed;
    if text != edit.text {
        input.update(cx, |s, cx| s.set_text_silent(edit.text, cx));
    }
    if let Some(entry) = NumberBoxStore::ensure(cx).entries.get_mut(&key) {
        entry.live_value = next_val;
        entry.synced_value = Some(next_val);
    }
    if changed {
        if let Some(cb) = on_change {
            cb(cur_val, next_val, window, cx);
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
    store_number(key, next, precision, on_change, window, cx)
}

fn store_number(
    key: u64,
    next: f64,
    precision: Option<usize>,
    on_change: Option<&NumberCallback>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(entry) = NumberBoxStore::ensure(cx).entries.get(&key) else {
        return false;
    };
    let base = entry.live_value;
    let formatted = entry.format.print(next, precision);
    let (input, changed) = {
        let store = NumberBoxStore::ensure(cx);
        let Some(entry) = store.entries.get_mut(&key) else {
            return false;
        };
        let changed = !same(next, entry.live_value);
        entry.live_value = next;
        entry.synced_value = Some(next);
        (entry.input.clone(), changed)
    };
    input.update(cx, |s, cx| s.set_text_silent(formatted, cx));
    if changed {
        if let Some(cb) = on_change {
            cb(base, next, window, cx);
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
/// - Inline Clear button (`40px` slot) for focused, non-empty editors wider than 5em.
/// - Inline Spin buttons in exact WinUI 3 order (**Up** `40px` col, then **Down** `36px` col) with
///   per-direction disabled state at `min`/`max`, independent hover chrome, and `500ms`/`33ms` hold-to-repeat.
#[derive(IntoElement)]
pub struct NumberBox {
    accessible_name: Option<SharedString>,
    id: ElementId,
    header: Option<SharedString>,
    header_element: Option<gpui::AnyElement>,
    draft: Option<UiEvent<String>>,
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
    value_changed: Option<NumberCallback>,
    format: NumberFormat,
    external_text: Option<String>,
    description: Option<gpui::AnyElement>,
    selection_color: Option<gpui::Hsla>,
    align: gpui::TextAlign,
    order: crate::TextReadingOrder,
    scope: crate::InputScope,
    prevent_keyboard: bool,
    selection_menu: Option<crate::TextCommandBarFlyout>,
}

impl NumberBox {
    pub fn new(id: impl Into<ElementId>, value: f64) -> Self {
        Self {
            id: id.into(),
            accessible_name: None,
            header: None,
            header_element: None,
            draft: None,
            placeholder: SharedString::default(),
            value,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: 1.0,
            large_change: None,
            precision: None,
            wrap_enabled: false,
            spin_placement: NumberBoxSpinPlacement::Hidden,
            validation: NumberBoxValidation::Overwrite,
            enabled: true,
            width: None,
            on_change: None,
            value_changed: None,
            format: NumberFormat::default(),
            external_text: None,
            description: None,
            selection_color: None,
            align: gpui::TextAlign::Left,
            order: Default::default(),
            scope: crate::InputScope::Number,
            prevent_keyboard: false,
            selection_menu: None,
        }
    }

    /// Access the live editor (uncommitted text and UTF-16 selection) after mounting.
    pub fn input_state(id: impl Into<ElementId>, cx: &App) -> Option<Entity<TextInputState>> {
        cx.try_global::<NumberBoxStore>()?
            .entries
            .get(&anim_key(&id.into()))
            .map(|e| e.input.clone())
    }
    pub fn on_text_changed(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.draft = Some(Rc::new(f));
        self
    }
    pub fn accessible_name(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_name = Some(label.into());
        self
    }
    pub fn header_element(mut self, el: impl IntoElement) -> Self {
        self.header_element = Some(el.into_any_element());
        self
    }
    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn range(self, min: f64, max: f64) -> Self {
        self.min(min).max(max)
    }
    pub fn min(mut self, min: f64) -> Self {
        self.min = if min.is_nan() { f64::NEG_INFINITY } else { min };
        self.max = self.max.max(self.min);
        self
    }
    pub fn max(mut self, max: f64) -> Self {
        self.max = if max.is_nan() { f64::INFINITY } else { max };
        self.min = self.min.min(self.max);
        self
    }
    pub fn accepts_expression(mut self, enable: bool) -> Self {
        self.format.expression = enable;
        self
    }
    pub fn number_formatter(mut self, formatter: impl NumberFormatter) -> Self {
        self.format.formatter = Some(Rc::new(formatter));
        self
    }
    pub fn validate_text(&self, text: &str) -> NumberBoxEdit {
        self.format.validate(
            text,
            self.value,
            self.min,
            self.max,
            self.precision,
            self.validation,
        )
    }
    /// Supply an initial draft or replace it when the supplied string changes.
    /// Rebuilding with the same draft preserves committed edits and spin steps.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.external_text = Some(text.into());
        self
    }
    pub fn description(mut self, element: impl IntoElement) -> Self {
        self.description = Some(element.into_any_element());
        self
    }
    pub fn selection_flyout(mut self, flyout: crate::TextCommandBarFlyout) -> Self {
        self.selection_menu = Some(flyout);
        self
    }
    pub fn text_reading_order(mut self, value: crate::TextReadingOrder) -> Self {
        self.order = value;
        self
    }
    pub fn text_alignment(mut self, value: gpui::TextAlign) -> Self {
        self.align = value;
        self
    }
    pub fn prevent_keyboard_display_on_programmatic_focus(mut self, prevent: bool) -> Self {
        self.prevent_keyboard = prevent;
        self
    }
    pub fn input_scope(mut self, value: impl Into<crate::InputScope>) -> Self {
        self.scope = value.into();
        self
    }
    pub fn selection_highlight_color(mut self, c: gpui::Hsla) -> Self {
        self.selection_color = Some(c);
        self
    }
    /// Observe all value changes, including externally supplied and coerced values.
    pub fn on_value_changed(
        mut self,
        f: impl Fn(f64, f64, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.value_changed = Some(Rc::new(f));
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
        self.precision = Some(precision.min(100));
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

    /// Request a new value in response to user input only.
    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |_, next, w, cx| f(next, w, cx)));
        self
    }
}

impl RenderOnce for NumberBox {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let clear_id = ElementId::Name(format!("{id_str}-del").into());
        let clear_key = anim_key(&clear_id);
        let up_id = ElementId::Name(format!("{id_str}-up").into());
        let up_key = anim_key(&up_id);
        let dn_id = ElementId::Name(format!("{id_str}-dn").into());
        let dn_key = anim_key(&dn_id);

        if let Some(observer) = self.value_changed.clone() {
            let request = self.on_change.take();
            self.on_change = Some(Rc::new(move |old, new, w, cx| {
                if let Some(request) = &request {
                    request(old, new, w, cx);
                }
                observer(old, new, w, cx);
            }));
        }
        self.value = coerce(self.value, self.min, self.max, self.validation);
        window.use_keyed_state(("number-mount", key), cx, |_, cx| {
            cx.on_release(move |_, cx| {
                if cx.has_global::<NumberBoxStore>() {
                    cx.global_mut::<NumberBoxStore>().entries.remove(&key);
                }
            })
            .detach();
        });
        let initial_fmt = self.format.print(self.value, self.precision);
        let (input, prev_focused, text_hovered, spin_dir) = {
            let entry = NumberBoxStore::ensure_entry(key, initial_fmt.clone(), self.value, cx);
            let input = entry.input.clone();
            let was_focused = entry.was_focused;
            let text_hovered = entry.text_hovered;
            let spin_dir = entry.spin_dir;

            // Sync external prop changes when not actively typing or when external value moved.
            entry.format = self.format.clone();
            let external_changed = entry.synced_value.is_none_or(|sv| !same(sv, self.value));
            let new_text = self.external_text != entry.external_text;
            entry.external_text = self.external_text.clone();
            let format_changed = entry.formatted != initial_fmt;
            entry.formatted.clone_from(&initial_fmt);
            if external_changed || new_text || format_changed {
                let previous = entry.live_value;
                let next = self.value;
                let callback = self.value_changed.clone();
                entry.synced_value = Some(next);
                entry.live_value = next;
                let inp = input.clone();
                let fmt = self
                    .external_text
                    .filter(|_| new_text)
                    .unwrap_or(initial_fmt);
                window.defer(cx, move |w, cx| {
                    if inp.read(cx).text() != fmt {
                        inp.update(cx, |s, cx| s.set_text_silent(fmt, cx));
                    }
                    if !same(previous, next)
                        && let Some(cb) = callback
                    {
                        cb(previous, next, w, cx);
                    }
                    w.refresh();
                });
            }
            (input, was_focused, text_hovered, spin_dir)
        };

        let focus_handle = input.read(cx).focus_handle(cx);
        let menu = crate::controls::text_input::EditMenu::new(key, self.enabled, window, cx);
        let menu_open = menu.is_open();
        let is_focused = self.enabled
            && (focus_handle.is_focused(window) || menu_open)
            && window.is_window_active();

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
        let selection_color = self
            .selection_color
            .unwrap_or_else(|| colors.accent_default.opacity(0x66 as f32 / 255.0));
        let caret_visible =
            FluentAnimator::step_caret_blink(key, is_focused && sel_s == sel_e, cursor, window, cx);

        let compact = self.spin_placement == NumberBoxSpinPlacement::Compact && is_focused;
        let spin_visible = self.spin_placement == NumberBoxSpinPlacement::Inline;
        // WinUI CTextBox::ArrangeOverride reserves the delete button only above 5em.
        let editor_width = FluentAnimator::anchor_bounds(key, cx)
            .map(|bounds| f32::from(bounds.size.width))
            .or(self.width)
            .map(|width| width - if spin_visible { NB_SPIN_W } else { 0. });
        let show_clear = is_focused
            && !raw_text.is_empty()
            && editor_width.is_some_and(|width| width > 5. * TB_FONT_SIZE);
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
        let text_alignment = self.order.align(&raw_text, self.align);
        let scroll_input = input.clone();
        let mark = input.read(cx).composition_range();
        let inp_down = input.clone();
        let inp_move = input.clone();
        let inp_up = input.clone();
        let inp_up_out = input.clone();
        let fh_vp = focus_handle.clone();

        let mut native = crate::TextInputHandler::new(input.clone(), Bounds::default());
        native.options.scope = self.scope;
        native.options.prevent_keyboard = self.prevent_keyboard;
        native.options.changed = self.draft.clone();
        let down = native.clone();
        let drag = native.clone();
        let native_key = native.clone();
        let draft = self.draft;
        let compact_key = anim_key(&ElementId::Name(format!("{id_str}-compact").into()));
        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-vp").into()))
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .child(
                canvas(
                    |_, _, _| {},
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
                        let layout = InputLayout::new(
                            &text_paint,
                            &Default::default(),
                            None,
                            text_alignment,
                            self.order,
                            false,
                            false,
                            cursor,
                            scroll_x,
                            &Default::default(),
                            inner,
                            text_primary,
                            window,
                        );
                        if (layout.scroll_x - scroll_x).abs() > 0.5 {
                            let x = layout.scroll_x;
                            window.defer(cx, move |_, cx| {
                                scroll_input.update(cx, |s, _| s.set_scroll_offset_x(x))
                            });
                        }
                        if text_paint.is_empty() && !placeholder_paint.is_empty() {
                            InputLayout::new(
                                &placeholder_paint,
                                &Default::default(),
                                None,
                                text_alignment,
                                self.order,
                                false,
                                false,
                                0,
                                0.,
                                &Default::default(),
                                inner,
                                placeholder_color,
                                window,
                            )
                            .paint(
                                inner,
                                0..0,
                                0,
                                None,
                                None,
                                None,
                                window,
                                cx,
                            );
                        }
                        layout.paint(
                            inner,
                            sel_s.min(sel_e)..sel_s.max(sel_e),
                            cursor,
                            mark,
                            is_focused.then_some(selection_color),
                            caret_visible.then_some(text_primary),
                            window,
                            cx,
                        );
                        native.layout.replace(Some(layout));
                        if self.enabled {
                            native.register(inner, window, cx);
                        }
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
                    inp_down.read(cx).pointer_activate(w);
                    let was_foc = fh_vp.is_focused(w);
                    if !was_foc {
                        w.focus(&fh_vp, cx);
                        inp_down.update(cx, |s, cx| s.select_all(cx));
                        return;
                    }
                    let pos = down
                        .layout
                        .borrow()
                        .as_ref()
                        .map_or(0, |l| l.hit(ev.position));
                    down.select_with(w, cx, |s, cx| {
                        s.pointer_down(pos, ev.click_count, ev.modifiers.shift, cx)
                    });
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, w, cx| {
                    if !inp_move.read(cx).is_dragging() {
                        return;
                    }
                    let pos = drag
                        .layout
                        .borrow()
                        .as_ref()
                        .map_or(0, |l| l.hit(ev.position));
                    drag.select_with(w, cx, |s, cx| s.pointer_drag(pos, cx));
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _w, cx| {
                    inp_up.update(cx, |s, cx| s.pointer_finish(cx));
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _w, cx| {
                    inp_up_out.update(cx, |s, cx| s.pointer_finish(cx));
                });
        }

        let small_change = self.step;
        let large_change = self.large_change.unwrap_or(10.0);
        let min = self.min;
        let max = self.max;
        let precision = self.precision;
        let wrap_enabled = self.wrap_enabled;
        let validation = self.validation;
        let on_change = self.on_change;

        let observer = on_change.clone();
        let update: super::callbacks::UiEvent<f64> = Rc::new(move |next, w, cx| {
            if store_number(key, next, precision, observer.as_ref(), w, cx) {
                w.refresh()
            }
        });
        let access = super::accessibility::NumericValue {
            name: self.accessible_name.or_else(|| self.header.clone()),
            enabled: self.enabled,
            value: Some(self.value),
            min,
            max,
            step: small_change,
        };
        let mut box_el = access
            .bind(div().id(self.id), gpui::Role::SpinButton, Some(update))
            .relative()
            .min_w(px(if spin_visible { NB_MIN_WIDTH } else { 64.0 }))
            .child(crate::anchor_bounds_tracker(key))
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
                            .on_click(move |_, w, cx| {
                                inp_clr.update(cx, |s, cx| s.clear(cx));
                                if let Some(cb) = &draft {
                                    cb(String::new(), w, cx)
                                }
                            })
                            .child(font_icon("Close").size(12.0).color(clr_fg)),
                    ),
            );
        }

        // Exact C inline spin buttons: Up FIRST (`40px` col), Down SECOND (`36px` col)!
        if spin_visible || compact {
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

            if compact {
                let popup = div()
                    .relative()
                    .child(crate::anchor_bounds_tracker(compact_key))
                    .occlude()
                    .w(px(40.))
                    .h(px(72.))
                    .rounded(px(6.))
                    .shadow_md()
                    .border_1()
                    .border_color(colors.ctrl_stroke_default)
                    .bg(colors.solid_background)
                    .flex()
                    .flex_col()
                    .p(px(4.))
                    .child(div().h(px(31.)).child(up_btn))
                    .child(div().h(px(31.)).child(dn_btn));
                if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                    let pos = crate::compute_popup_position(
                        anchor,
                        40.,
                        72.,
                        crate::PopupPlacement::Right,
                        window.viewport_size(),
                    );
                    box_el = box_el.child(
                        gpui::deferred(
                            gpui::anchored()
                                .position(gpui::point(px(pos.x), px(pos.y)))
                                .snap_to_window()
                                .child(popup),
                        )
                        .with_priority(10),
                    );
                } else {
                    window.request_animation_frame();
                }
            } else {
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
        }

        if self.enabled {
            let inp_key = input.clone();
            let fh_blur = focus_handle.clone();
            let fh_wheel = focus_handle.clone();
            let cb_key = on_change.clone();
            let cb_wheel = on_change;

            box_el = menu
                .attach(
                    box_el,
                    native_key.clone(),
                    self.selection_menu.unwrap_or_default(),
                    cx,
                )
                .track_focus(&focus_handle.clone().tab_stop(true))
                .on_mouse_down_out(move |ev: &MouseDownEvent, w, cx| {
                    if menu_open {
                        return;
                    }
                    if compact
                        && FluentAnimator::anchor_bounds(compact_key, cx)
                            .is_some_and(|b| b.contains(&ev.position))
                    {
                        return;
                    }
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
                        ScrollDelta::Lines(p) => p.y,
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
                        _ if inp_key.read(cx).is_composing() => {
                            native_key.clone().key_down(ev, w, cx);
                            cx.stop_propagation();
                        }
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
                            let fmt = self.format.print(cur, precision);
                            inp_key.update(cx, |s, cx| s.set_text_silent(fmt, cx));
                            cx.stop_propagation();
                        }
                        _ => {
                            native_key.clone().key_down(ev, w, cx);
                        }
                    },
                );
        }

        let box_el = if let Some(desc) = self.description {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(box_el)
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.text_secondary)
                        .child(desc),
                )
                .into_any_element()
        } else {
            box_el.into_any_element()
        };
        if let Some(header) = self
            .header_element
            .or_else(|| self.header.map(|h| h.into_any_element()))
        {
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
