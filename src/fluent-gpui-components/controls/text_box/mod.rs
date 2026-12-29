use crate::controls::callbacks::UiEvent;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, Entity, Focusable, Font, FontFeatures, FontStyle, FontWeight, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, RenderOnce, ShapedLine, SharedString,
    StatefulInteractiveElement, Styled, TextAlign, TextRun, Window, canvas, div, px,
};

use crate::controls::text_input::EditOptions;
use crate::{CharacterCasing, TextComposition, TextInputHandler};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasswordRevealMode {
    #[default]
    Peek,
    Hidden,
    Visible,
}

use crate::controls::primitives::input_chrome_layer;
use crate::controls::text_input::{TextInputState, pb_build_mask, pb_mask_offset_to_original};
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};
use crate::typography::UI_FONT_FAMILY;

// Exact WinUI 3 / `vendor/fluxent` TextBox & PasswordBox metrics
// (`tb_metrics.h:6-24`, `flux_textbox_record.c:399-402, 482-510, 582-631`).
pub(crate) const TB_HEIGHT: f32 = 32.0;
pub(crate) const TB_FONT_SIZE: f32 = 14.0;
pub(crate) const TB_LINE_HEIGHT: f32 = 20.0;
pub(crate) const TB_ACTION_BTN_W: f32 = 30.0;
pub(crate) const TB_SUGGEST_CLEAR_W: f32 = 32.0;
pub(crate) const PB_REVEAL_BTN_W: f32 = TB_ACTION_BTN_W;

use crate::controls::text_input::candidates::{CandidatePopup, Provider};
type CandidateChanged = Rc<dyn Fn(Option<Bounds<Pixels>>, &mut Window, &mut App)>;
type TextCallback = Rc<dyn Fn(String, &mut Window, &mut App)>;
type SimpleCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type KeyIntercept = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App) -> bool>;
type BlurGuard = Rc<dyn Fn(gpui::Point<Pixels>, &App) -> bool>;

pub(crate) fn shape_input_line(
    window: &Window,
    text: &str,
    font_size: f32,
    color: Hsla,
) -> ShapedLine {
    let font = Font {
        family: SharedString::from(UI_FONT_FAMILY),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };
    let run = TextRun {
        len: text.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(font_size),
        &[run],
        None,
    )
}

/// Hit-test a window-space X coordinate into a UTF-8 byte offset within `raw_text`,
/// accounting for `scroll_offset_x` and optional PasswordBox `●` masking.
pub(crate) fn hit_test_input_x(
    window: &Window,
    viewport_x: f32,
    scroll_offset_x: f32,
    pointer_x: f32,
    raw_text: &str,
    masked: bool,
) -> usize {
    if raw_text.is_empty() {
        return 0;
    }
    let display = if masked {
        pb_build_mask(raw_text)
    } else {
        raw_text.to_string()
    };
    let shaped = shape_input_line(window, &display, TB_FONT_SIZE, gpui::black());
    let text_x = (pointer_x - viewport_x + scroll_offset_x).max(0.0);
    let display_idx = shaped.closest_index_for_x(px(text_x));
    if masked {
        pb_mask_offset_to_original(raw_text, display_idx)
    } else {
        display_idx.min(raw_text.len())
    }
}

/// WinUI 3 text and password inputs with native composition support, based on
/// `vendor/fluxent/src/controls/draw/flux_textbox_record.c` and `src/controls/textbox/*`:
/// - Full selection highlight (`accent_default` at 40% alpha), click/drag/double/triple-click selection,
///   word navigation (`Ctrl+Left/Right`), horizontal caret-following scroll, 50-entry Undo/Redo (`Ctrl+Z/Y`).
/// - `1px` `text_primary` caret blinking at `0.5s` phase, hidden while selection is active.
/// - `TextBox`: inline Clear (`Close`) button (`30px` / `32px` in AutoSuggestBox) shown only when focused & non-empty.
/// - `PasswordBox`: `●` (`U+25CF`) masking with press-and-hold Peek reveal (`RedEye`) button shown only when focused & non-empty.
/// - IBeam cursor over text viewport, Arrow cursor over Clear / Reveal / Query action buttons.
#[derive(IntoElement)]
pub struct TextBox {
    accessible_name: Option<SharedString>,
    id: ElementId,
    state: Entity<TextInputState>,
    header_placement: crate::ControlHeaderPlacement,
    header: Option<SharedString>,
    header_element: Option<gpui::AnyElement>,
    description: Option<gpui::AnyElement>,
    reveal_mode: PasswordRevealMode,
    mask_char: char,
    height: Option<f32>,
    align: TextAlign,
    order: crate::TextReadingOrder,
    inactive_selection: Option<Hsla>,
    selection_menu: Option<crate::TextCommandBarFlyout>,
    context_menu: Option<UiEvent<gpui::Point<Pixels>>>,
    placeholder_color: Option<Hsla>,
    selection_color: Option<Hsla>,
    edits: EditOptions,
    candidate_changed: Option<CandidateChanged>,
    provider: Option<Provider>,
    placeholder: SharedString,
    leading_icon: Option<SharedString>,
    trailing_icon: Option<SharedString>,

    password: bool,
    enabled: bool,
    readonly: bool,
    max_length: Option<usize>,
    suggest_mode: bool,
    embedded: bool,
    inset: Option<f32>,
    token_colors: Option<(Hsla, Hsla)>,
    auto_grow_limit: Option<f32>,
    color_fonts: bool,
    changing: Option<TextCallback>,
    width: Option<f32>,
    on_change: Option<TextCallback>,
    on_submit: Option<TextCallback>,
    on_trailing_click: Option<SimpleCallback>,
    key_intercept: Option<KeyIntercept>,
    blur_guard: Option<BlurGuard>,
}

impl TextBox {
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            accessible_name: None,
            state,
            header_placement: Default::default(),
            header: None,
            header_element: None,
            description: None,
            reveal_mode: PasswordRevealMode::Peek,
            mask_char: crate::PB_MASK_CHAR,
            height: None,
            align: TextAlign::Left,
            order: Default::default(),
            inactive_selection: None,
            selection_menu: None,
            context_menu: None,
            placeholder_color: None,
            selection_color: None,
            edits: EditOptions::default(),
            candidate_changed: None,
            provider: None,
            placeholder: SharedString::default(),
            leading_icon: None,
            trailing_icon: None,

            password: false,
            enabled: true,
            readonly: false,
            max_length: None,
            suggest_mode: false,
            embedded: false,
            inset: None,
            token_colors: None,
            auto_grow_limit: None,
            color_fonts: true,
            changing: None,
            width: Some(280.0),
            on_change: None,
            on_submit: None,
            on_trailing_click: None,
            key_intercept: None,
            blur_guard: None,
        }
    }

    pub fn accessible_name(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_name = Some(label.into());
        self
    }
    pub fn header_element(mut self, header: impl IntoElement) -> Self {
        self.header_element = Some(header.into_any_element());
        self
    }
    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(TB_HEIGHT));
        self
    }
    pub fn rich_edit(mut self, rich: bool) -> Self {
        self.edits.rich = rich;
        self
    }
    pub fn accepts_return(mut self, accept: bool) -> Self {
        self.edits.accepts_return = accept;
        self
    }
    pub fn text_wrapping(mut self, wrap: bool) -> Self {
        self.edits.wrap = wrap;
        self
    }
    pub fn color_font_enabled(mut self, value: bool) -> Self {
        self.color_fonts = value;
        self
    }
    pub fn text_reading_order(mut self, order: crate::TextReadingOrder) -> Self {
        self.order = order;
        self
    }
    pub fn text_alignment(mut self, value: TextAlign) -> Self {
        self.align = value;
        self
    }
    pub(crate) fn embedded(mut self) -> Self {
        self.embedded = true;
        self
    }
    pub(crate) fn token_editor(mut self) -> Self {
        self.inset = Some(8.);
        self.height = Some(30.);
        self.embedded()
    }
    pub(crate) fn rich_suggestion(
        mut self,
        max_height: f32,
        foreground: Hsla,
        background: Hsla,
    ) -> Self {
        self.auto_grow_limit = Some(max_height.max(TB_HEIGHT));
        self.token_colors = Some((foreground, background));
        self
    }
    pub fn prevent_keyboard_display_on_programmatic_focus(mut self, prevent: bool) -> Self {
        self.edits.prevent_keyboard = prevent;
        self
    }
    pub fn desired_candidate_window_alignment(
        mut self,
        align: crate::CandidateWindowAlignment,
    ) -> Self {
        self.edits.candidate_alignment = align;
        self
    }
    /// Supply choices for an application-managed input method. The provider
    /// receives only public, non-sensitive preedit text. Omit it when the
    /// operating system already owns the candidate window.
    pub fn candidate_provider(mut self, f: impl Fn(&str) -> Vec<SharedString> + 'static) -> Self {
        self.provider = Some(Rc::new(f));
        self
    }
    /// Reports the measured GPUI candidate strip or the platform-reported
    /// candidate bounds, and None when the candidate window closes.
    pub fn on_candidate_window_bounds_changed(
        mut self,
        f: impl Fn(Option<Bounds<Pixels>>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.candidate_changed = Some(Rc::new(f));
        self
    }
    pub fn input_scope(mut self, config: impl Into<crate::InputScope>) -> Self {
        self.edits.scope = config.into();
        self
    }
    pub fn password_reveal_button_enabled(self, enabled: bool) -> Self {
        self.password_reveal_mode(if enabled {
            PasswordRevealMode::Peek
        } else {
            PasswordRevealMode::Hidden
        })
    }
    pub fn on_text_changing(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.changing = Some(Rc::new(f));
        self
    }
    pub fn password_char(mut self, ch: char) -> Self {
        if !ch.is_control() {
            self.mask_char = ch
        }
        self.password = true;
        self
    }
    pub fn selection_highlight_color_when_not_focused(mut self, c: Hsla) -> Self {
        self.inactive_selection = Some(c);
        self
    }
    pub fn selection_flyout(mut self, flyout: crate::TextCommandBarFlyout) -> Self {
        self.selection_menu = Some(flyout);
        self
    }
    pub fn proofing_menu_flyout(mut self, f: impl Fn(&str) -> Vec<SharedString> + 'static) -> Self {
        self.selection_menu = Some(self.selection_menu.take().unwrap_or_default().proofing(f));
        self
    }
    pub fn on_context_menu_opening(
        mut self,
        f: impl Fn(gpui::Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.context_menu = Some(Rc::new(f));
        self
    }
    pub fn on_copying_to_clipboard(mut self, f: impl Fn(&str) -> bool + 'static) -> Self {
        self.edits.copying = Some(Rc::new(f));
        self
    }
    pub fn on_cutting_to_clipboard(mut self, f: impl Fn(&str) -> bool + 'static) -> Self {
        self.edits.cutting = Some(Rc::new(f));
        self
    }
    pub fn on_selection_changing(
        mut self,
        f: impl Fn(std::ops::Range<usize>) -> bool + 'static,
    ) -> Self {
        self.edits.selecting = Some(Rc::new(f));
        self
    }
    pub fn password_reveal_mode(mut self, mode: PasswordRevealMode) -> Self {
        self.reveal_mode = mode;
        self.password = true;
        self
    }
    pub fn placeholder_foreground(mut self, color: Hsla) -> Self {
        self.placeholder_color = Some(color);
        self
    }
    pub fn selection_highlight_color(mut self, color: Hsla) -> Self {
        self.selection_color = Some(color);
        self
    }
    pub fn character_casing(mut self, value: CharacterCasing) -> Self {
        self.edits.casing = value;
        self
    }
    pub fn proofing_dictionary(mut self, dictionary: crate::TextDictionary) -> Self {
        self.edits.dictionary = Some(dictionary);
        self
    }
    pub fn spell_check_enabled(mut self, enabled: bool) -> Self {
        self.edits.spell_check = Some(enabled);
        self
    }
    pub fn text_prediction_enabled(mut self, enabled: bool) -> Self {
        self.edits.prediction = Some(enabled);
        self
    }
    pub fn input_action(mut self, action: gpui::TextInputAction) -> Self {
        self.edits.action = Some(action);
        self
    }
    /// Return false to reject a user edit before the buffer is mutated.
    pub fn before_text_changing(mut self, f: impl Fn(&str) -> bool + 'static) -> Self {
        self.edits.before = Some(Rc::new(f));
        self
    }
    pub fn on_paste(mut self, f: impl Fn(&str) -> bool + 'static) -> Self {
        self.edits.paste = Some(Rc::new(f));
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(std::ops::Range<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.edits.selection_changed = Some(Rc::new(f));
        self
    }
    pub fn on_composition(
        mut self,
        f: impl Fn(TextComposition, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.edits.composing = Some(Rc::new(f));
        self
    }
    pub fn header_placement(mut self, placement: crate::ControlHeaderPlacement) -> Self {
        self.header_placement = placement;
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

    pub fn leading_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.leading_icon = Some(icon.into());
        self
    }

    pub fn trailing_icon(mut self, icon: impl Into<SharedString>) -> Self {
        let s: SharedString = icon.into();
        self.trailing_icon = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = Some(max_length);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn full_width(mut self) -> Self {
        self.width = None;
        self
    }

    pub fn on_change(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    pub(crate) fn allows_return(&self) -> bool {
        self.edits.accepts_return
    }
    pub(crate) fn suggest_mode(mut self, suggest: bool) -> Self {
        self.suggest_mode = suggest;
        self
    }

    pub(crate) fn on_trailing_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_trailing_click = Some(Rc::new(f));
        self
    }

    pub(crate) fn key_intercept(
        mut self,
        f: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.key_intercept = Some(Rc::new(f));
        self
    }

    pub(crate) fn blur_guard(
        mut self,
        f: impl Fn(gpui::Point<Pixels>, &App) -> bool + 'static,
    ) -> Self {
        self.blur_guard = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TextBox {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(changing) = self.changing.take() {
            let changed = self.on_change.take();
            self.on_change = Some(Rc::new(move |value, w, cx| {
                changing(value.clone(), w, cx);
                if let Some(cb) = &changed {
                    cb(value, w, cx);
                }
            }));
        }
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let scroll = window
            .use_keyed_state(("text-scroll", key), cx, |_, _| {
                Rc::new(crate::controls::text_input::layout::TextScroll::default())
            })
            .read(cx)
            .clone();
        let eligible = self.enabled
            && !self.readonly
            && !self.password
            && !self.edits.scope.is_sensitive()
            && self.state.read(cx).focus_handle(cx).is_focused(window);
        let candidates = CandidatePopup::prepare(
            self.state.read(cx),
            self.provider.filter(|_| eligible),
            self.edits.candidate_alignment,
        );
        if let Some(cb) = self.candidate_changed {
            let bounds = self.state.read(cx).candidate_window_bounds();
            let previous =
                window.use_keyed_state(("candidate", key), cx, |_, _| std::cell::Cell::new(None));
            if previous.read(cx).replace(bounds) != bounds {
                window.defer(cx, move |w, cx| cb(bounds, w, cx));
            }
        }
        let scroll_wheel = scroll.clone();
        let clear_id = ElementId::Name(format!("{id_str}-clear").into());
        let clear_key = anim_key(&clear_id);
        let reveal_id = ElementId::Name(format!("{id_str}-reveal").into());
        let reveal_key = anim_key(&reveal_id);
        let trailing_id = ElementId::Name(format!("{id_str}-trailing").into());
        let trailing_key = anim_key(&trailing_id);

        self.state.read(cx).set_secure_input(self.password);
        let focus_handle = self.state.read(cx).focus_handle(cx);
        let menu = crate::controls::text_input::EditMenu::new(key, self.enabled, window, cx);
        let menu_open = menu.is_open();
        let is_focused = self.enabled
            && (focus_handle.is_focused(window) || menu_open)
            && window.is_window_active();

        // Exact `tb_on_blur`: clear selection & re-mask password when focus leaves.
        let last = window.use_keyed_state(("editor-focus", key), cx, |_, cx| {
            let weak = self.state.downgrade();
            cx.on_release(move |focused: &mut std::cell::Cell<bool>, cx| {
                if focused.get()
                    && let Some(state) = weak.upgrade()
                {
                    state.update(cx, |s, cx| s.on_blur(cx));
                }
            })
            .detach();
            std::cell::Cell::new(false)
        });
        if last.read(cx).replace(is_focused) && !is_focused {
            let st_blur = self.state.clone();
            let composition = self.edits.composing.clone();
            window.defer(cx, move |w, cx| {
                let was_composing = st_blur.read(cx).is_composing();
                st_blur.update(cx, |s, cx| {
                    s.cancel_composition();
                    let range = s.selection_raw();
                    s.on_blur(cx);
                    if self.inactive_selection.is_some() && !self.password {
                        s.restore_selection(range);
                    }
                });
                if was_composing && let Some(cb) = composition {
                    cb(TextComposition::Ended, w, cx);
                }
                w.refresh();
            });
        }

        let (raw_text, cursor, sel_s, sel_e, scroll_x, revealed) = {
            let s = self.state.read(cx);
            let (ss, se) = s.selection_raw();
            (
                s.text().to_string(),
                s.cursor(),
                ss,
                se,
                s.scroll_offset_x(),
                s.is_password_revealed(),
            )
        };

        let formats = if self.edits.rich && !self.password {
            self.state.read(cx).formats(
                self.token_colors
                    .unwrap_or((colors.accent_text_primary, gpui::transparent_black())),
            )
        } else {
            Default::default()
        };
        let revision = self.state.read(cx).revision();
        let seen = window.use_keyed_state(("text-revision", key), cx, |_, _| {
            std::cell::Cell::new(revision)
        });
        // AutoSuggestBox owns programmatic changes and tags their reason.
        if !self.suggest_mode
            && !self.state.read(cx).is_composing()
            && seen.read(cx).replace(revision) != revision
            && let Some(cb) = self.on_change.clone()
        {
            let state = self.state.clone();
            window.defer(cx, move |w, cx| {
                if state.read(cx).revision() == revision {
                    cb(state.read(cx).text().to_string(), w, cx)
                }
            });
        }
        let shown_text = raw_text;
        let shown_cursor = cursor;
        let (shown_sel_s, shown_sel_e) = (sel_s, sel_e);
        let is_empty = shown_text.is_empty();
        let can_peek = self.reveal_mode == PasswordRevealMode::Peek
            && self.state.read(cx).can_peek_password()
            && self.width.is_none_or(|w| w >= 92.0);
        let masked = self.password
            && self.reveal_mode != PasswordRevealMode::Visible
            && !(can_peek && is_focused && revealed);

        let wrap = self.edits.wrap && !self.password;
        let multiline = (self.edits.accepts_return || wrap) && !self.password;
        let edge = window.scale_factor().round().max(1.) / window.scale_factor();
        let toolkit = self.auto_grow_limit.is_some();
        let left_inset = self
            .inset
            .unwrap_or(metrics::TEXTBOX_PAD_L + if toolkit { edge } else { 0. });
        let height = if let Some(max) = self.auto_grow_limit {
            (10. + 2. * edge + TB_LINE_HEIGHT * scroll.lines.get().max(1) as f32).min(max)
        } else {
            self.height
                .unwrap_or(if multiline { 96. } else { TB_HEIGHT })
        };
        let mask = masked.then_some(self.mask_char);
        let marked = self.state.read(cx).composition_range();
        let align = self.order.align(&shown_text, self.align);
        let hovered = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .is_some_and(|c| c.hovered);
        let target_bg = if !self.enabled {
            colors.ctrl_fill_disabled
        } else if is_focused {
            colors.ctrl_fill_input_active
        } else if hovered {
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
        let placeholder_color = self.placeholder_color.unwrap_or(placeholder_color);
        let selection_color = self
            .selection_color
            .unwrap_or_else(|| colors.accent_default.opacity(0x66 as f32 / 255.0));
        let caret_visible = FluentAnimator::step_caret_blink(
            key,
            is_focused && !self.readonly && shown_sel_s == shown_sel_e,
            shown_cursor,
            window,
            cx,
        );

        let show_reveal = can_peek && self.enabled && self.password && !is_empty && is_focused;
        let show_clear = self.enabled
            && !self.embedded
            && !self.password
            && !multiline
            && !is_empty
            && is_focused
            && !self.readonly;
        let has_trailing = self.trailing_icon.is_some();

        let pad_r = if show_reveal || show_clear || has_trailing {
            4.0
        } else {
            metrics::TEXTBOX_PAD_R
        };

        // Text viewport with exact hit-testing, drag-selection, and shaped painting.
        let placeholder_paint = self.placeholder.to_string();
        let text_paint = shown_text;
        let dict = self.edits.dictionary.as_ref().filter(|_| {
            !self.password && !self.edits.scope.is_sensitive() && marked.is_none() && self.enabled
        });
        let mut errors = dict
            .filter(|_| self.edits.spell_check == Some(true))
            .map_or_else(Vec::new, |dict| dict.misspelled_ranges(&text_paint));
        let prediction = dict
            .filter(|_| {
                self.edits.prediction == Some(true)
                    && is_focused
                    && !self.readonly
                    && !menu_open
                    && shown_sel_s == shown_sel_e
                    && shown_cursor == text_paint.len()
                    && align == TextAlign::Left
            })
            .and_then(|dict| dict.predict(&text_paint))
            .filter(|suffix| {
                self.max_length.is_none_or(|limit| {
                    limit == 0
                        || text_paint.encode_utf16().count() + suffix.encode_utf16().count()
                            <= limit
                })
            });
        if prediction.is_some() {
            errors.retain(|r| r.end != shown_cursor);
        }
        let suffix = prediction.clone();
        let st_paint = self.state.clone();
        let st_move = self.state.clone();
        let st_up = self.state.clone();
        let st_up_out = self.state.clone();
        let fh_down = focus_handle.clone();
        let pointer_input = self.state.clone();
        let enabled = self.enabled;
        let readonly = self.readonly;

        let sensitive = self.password || self.edits.scope.is_sensitive();
        let mut handler = TextInputHandler::new(self.state.clone(), Bounds::default());
        handler.options = self.edits;
        handler.options.max_length = self.max_length;
        handler.options.readonly = self.readonly;
        handler.options.password = self.password;
        let mark_seen = seen.clone();
        let changed_state = self.state.clone();
        handler.options.changed = self.on_change.clone().map(|cb| {
            let handler: TextCallback = Rc::new(move |value, w, cx| {
                mark_seen.read(cx).set(changed_state.read(cx).revision());
                cb(value, w, cx)
            });
            handler
        });
        let handler_down = handler.clone();
        let handler_move = handler.clone();
        let registered = handler.clone();
        let measured_candidates = candidates.clone();
        let inactive = self.inactive_selection;
        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-viewport").into()))
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        use crate::controls::text_input::layout::InputLayout;
                        let layout = InputLayout::new(
                            &text_paint,
                            &formats,
                            mask,
                            align,
                            self.order,
                            multiline,
                            wrap,
                            shown_cursor,
                            scroll_x,
                            &scroll,
                            bounds,
                            text_primary,
                            window,
                        );
                        if toolkit
                            && scroll.lines.replace(layout.line_count()) != layout.line_count()
                        {
                            window.request_animation_frame();
                        }
                        let layout = layout.with_color_fonts(self.color_fonts);
                        if (layout.scroll_x - scroll_x).abs() > 0.5 {
                            let x = layout.scroll_x;
                            window.defer(cx, move |_, cx| {
                                st_paint.update(cx, |s, _| s.set_scroll_offset_x(x))
                            });
                        }
                        if text_paint.is_empty() && !placeholder_paint.is_empty() {
                            InputLayout::new(
                                &placeholder_paint,
                                &Default::default(),
                                None,
                                align,
                                self.order,
                                multiline,
                                wrap,
                                0,
                                0.,
                                &Default::default(),
                                bounds,
                                placeholder_color,
                                window,
                            )
                            .with_color_fonts(self.color_fonts)
                            .paint(
                                bounds,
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
                            bounds,
                            shown_sel_s.min(shown_sel_e)..shown_sel_s.max(shown_sel_e),
                            shown_cursor,
                            marked,
                            if is_focused {
                                Some(selection_color)
                            } else {
                                inactive
                            },
                            (is_focused && !readonly && caret_visible).then_some(text_primary),
                            window,
                            cx,
                        );
                        layout.paint_proofing(
                            bounds,
                            &errors,
                            suffix.as_deref(),
                            placeholder_color,
                            window,
                            cx,
                        );
                        if let Some(popup) = &measured_candidates {
                            popup.place(&registered, &layout, bounds, window, cx);
                        }
                        registered.layout.replace(Some(layout));
                        if enabled {
                            registered.register(bounds, window, cx);
                        }
                    },
                )
                .size_full(),
            );

        if enabled {
            viewport = viewport
                .cursor_text()
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                    if !readonly {
                        pointer_input.read(cx).pointer_activate(window);
                    }
                    window.focus(&fh_down, cx);
                    let pos = handler_down
                        .layout
                        .borrow()
                        .as_ref()
                        .map_or(0, |l| l.hit(ev.position));
                    handler_down.select_with(window, cx, |s, cx| {
                        s.pointer_down(pos, ev.click_count, ev.modifiers.shift, cx)
                    });
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                    if !st_move.read(cx).is_dragging() {
                        return;
                    }
                    let pos = handler_move
                        .layout
                        .borrow()
                        .as_ref()
                        .map_or(0, |l| l.hit(ev.position));
                    handler_move.select_with(window, cx, |s, cx| s.pointer_drag(pos, cx));
                })
                .on_scroll(move |ev, window, cx| {
                    let delta = f32::from(ev.delta.pixel_delta(px(TB_LINE_HEIGHT)).y);
                    let cur = scroll_wheel.offset.get();
                    let next = (cur - delta).clamp(0., scroll_wheel.max.get());
                    if (next - cur).abs() > 0.01 {
                        scroll_wheel.offset.set(next);
                        cx.stop_propagation();
                        window.refresh();
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _window, cx| {
                    st_up.update(cx, |s, cx| s.pointer_finish(cx));
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _window, cx| {
                    st_up_out.update(cx, |s, cx| s.pointer_finish(cx));
                });
        }

        let built_in = enabled && (self.context_menu.is_none() || self.selection_menu.is_some());
        if enabled && let Some(cb) = self.context_menu.clone() {
            viewport = viewport.on_mouse_down(MouseButton::Right, move |ev, w, cx| {
                cb(ev.position, w, cx);
                cx.stop_propagation()
            });
        }
        let clear_filter = handler.options.before.clone();
        let state_for_key = self.state.clone();
        let state_for_blur = self.state.clone();
        let on_submit_key = self.on_submit.clone();
        let key_intercept = self.key_intercept;
        let blur_guard = self.blur_guard;
        let mut field = div()
            .id(self.id)
            .relative()
            .h(px(height))
            .pl(px(left_inset))
            .pr(px(pad_r))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .gap(px(if self.suggest_mode { 2.0 } else { 4.0 }));
        // Even a revealed password must not enter the automation tree. IME
        // previews are temporary and must not be exposed as committed input.
        let role = if sensitive {
            gpui::Role::PasswordInput
        } else if multiline {
            gpui::Role::MultilineTextInput
        } else if self.suggest_mode {
            gpui::Role::SearchInput
        } else {
            gpui::Role::TextInput
        };
        let label = self
            .accessible_name
            .or_else(|| self.header.clone())
            .unwrap_or_else(|| self.placeholder.clone());
        field = field
            .role(role)
            .aria_label(label)
            .aria_placeholder(self.placeholder.clone())
            .a11y_synthetic_children(move |tree| {
                if !enabled {
                    tree.parent_node().set_disabled()
                }
                if readonly {
                    tree.parent_node().set_read_only()
                }
            });
        if !sensitive && window.is_a11y_active() {
            field = field.aria_value(self.state.read(cx).committed_text().to_owned());
        }
        if self.enabled && !readonly {
            let input = self.state.clone();
            let mut edit = handler.clone();
            field = field.on_a11y_action(gpui::AccessibleAction::SetValue, move |data, w, cx| {
                if let Some(gpui::accesskit::ActionData::Value(text)) = data {
                    let len = input.read(cx).committed_text().encode_utf16().count();
                    gpui::InputHandler::replace_text_in_range(&mut edit, Some(0..len), text, w, cx);
                }
            })
        }
        if !self.embedded {
            field = field.child(input_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                is_focused,
                colors.clone(),
                toolkit,
            ));
        }

        field = if let Some(w) = self.width {
            field.w(px(w))
        } else {
            field.w_full()
        };

        if let Some(strip) = candidates
            .as_ref()
            .and_then(|popup| popup.element(key, &handler, window, cx))
        {
            field = field.child(strip);
        }
        if built_in {
            field = menu.attach(
                field,
                handler.clone(),
                self.selection_menu.unwrap_or_default(),
                cx,
            );
        }
        if self.enabled {
            field = field
                .track_focus(&focus_handle.clone().tab_stop(true))
                .on_hover(move |h, window, cx| FluentAnimator::set_hovered(key, *h, window, cx))
                .on_mouse_down_out(move |ev: &MouseDownEvent, window, cx| {
                    if menu_open
                        || state_for_blur
                            .read(cx)
                            .candidate_window_bounds()
                            .is_some_and(|b| b.contains(&ev.position))
                    {
                        return;
                    }
                    if let Some(ref guard) = blur_guard {
                        if guard(ev.position, cx) {
                            return;
                        }
                    }
                    let fh = state_for_blur.read(cx).focus_handle(cx);
                    if fh.is_focused(window) {
                        window.blur(cx);
                    }
                })
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let mut handler = handler.clone();
                    if let Some(cb) = &self.context_menu
                        && (ev.keystroke.key == "menu"
                            || ev.keystroke.key == "f10" && ev.keystroke.modifiers.shift)
                    {
                        let s = state_for_key.read(cx);
                        let position = s
                            .get_rect_from_character_index(s.selection_start(), false)
                            .map_or_else(
                                || window.mouse_position(),
                                |b| gpui::point(b.left(), b.bottom()),
                            );
                        cb(position, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if state_for_key.read(cx).is_composing() {
                        if !candidates
                            .as_ref()
                            .is_some_and(|p| p.key_down(ev, &handler, window, cx))
                        {
                            handler.key_down(ev, window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if let Some(ref intercept) = key_intercept {
                        if intercept(ev, window, cx) {
                            return;
                        }
                    }
                    if ev.keystroke.key == "right"
                        && !ev.keystroke.modifiers.modified()
                        && let Some(suffix) = &prediction
                        && state_for_key.read(cx).revision() == revision
                        && state_for_key.read(cx).cursor() == shown_cursor
                        && !state_for_key.read(cx).has_selection()
                    {
                        handler.accept_prediction(suffix, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    handler.key_down(ev, window, cx);
                    if ev.keystroke.key == "enter"
                        && !handler.options.accepts_return
                        && let Some(ref cb) = on_submit_key
                    {
                        cb(state_for_key.read(cx).text().to_string(), window, cx);
                        cx.stop_propagation();
                    }
                });
        }

        if let Some(icon) = self.leading_icon {
            field = field.child(font_icon(icon).size(14.0).color(colors.text_secondary));
        }

        field = field.child(viewport);

        // PasswordBox press-and-hold Peek reveal button (`password_record_reveal`, `tb_input.c:357-370`)
        if show_reveal {
            let (rev_hov, rev_prs) = FluentAnimator::global(cx)
                .controls
                .get(&reveal_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let rev_bg = if rev_hov && rev_prs {
                colors.ctrl_alt_fill_tertiary
            } else if rev_hov {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let rev_fg = if rev_hov && rev_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let st_rev_down = self.state.clone();
            let st_rev_up = self.state.clone();
            let st_rev_out = self.state.clone();
            let fh_rev = focus_handle.clone();

            field = field.child(
                div()
                    .id(reveal_id)
                    .w(px(PB_REVEAL_BTN_W - 4.0))
                    .h(px(TB_HEIGHT - 8.0))
                    .rounded(px(metrics::CORNER_RADIUS))
                    .bg(rev_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(reveal_key, h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(reveal_key, true, w, cx);
                        w.focus(&fh_rev, cx);
                        st_rev_down.update(cx, |s, cx| s.set_password_revealed(true, cx));
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(reveal_key, false, w, cx);
                        st_rev_up.update(cx, |s, cx| s.set_password_revealed(false, cx));
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(reveal_key, false, w, cx);
                        st_rev_out.update(cx, |s, cx| s.set_password_revealed(false, cx));
                    })
                    .child(
                        crate::animated_icon(
                            format!("{id_str}-peek-icon"),
                            crate::AnimatedIconSource::Password,
                        )
                        .checked(revealed)
                        .pressed(revealed)
                        .size(14.0)
                        .color(rev_fg),
                    ),
            );
        } else if show_clear {
            // TextBox Clear button (`tb_draw_delete`, `flux_textbox_record.c:482-510`)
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
            let clr_w = if self.suggest_mode {
                TB_SUGGEST_CLEAR_W
            } else {
                TB_ACTION_BTN_W - 4.0
            };
            let st_clear = self.state.clone();
            let fh_clear = focus_handle.clone();
            let on_change_clear = self.on_change.clone();

            field = field.child(
                div()
                    .id(clear_id)
                    .w(px(clr_w))
                    .h(px(TB_HEIGHT - 8.0))
                    .rounded(px(metrics::CORNER_RADIUS))
                    .bg(clr_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(clear_key, h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(clear_key, true, w, cx);
                        w.focus(&fh_clear, cx);
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(clear_key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(clear_key, false, w, cx);
                    })
                    .on_click(move |_, w, cx| {
                        if clear_filter.as_ref().is_some_and(|f| !f("")) {
                            return;
                        }
                        st_clear.update(cx, |s, cx| s.clear(cx));
                        seen.read(cx).set(st_clear.read(cx).revision());
                        if let Some(ref cb) = on_change_clear {
                            cb(String::new(), w, cx);
                        }
                    })
                    .child(font_icon("Close").size(12.0).color(clr_fg)),
            );
        }

        if let Some(icon) = self.trailing_icon {
            let (tr_hov, tr_prs) = FluentAnimator::global(cx)
                .controls
                .get(&trailing_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let tr_bg = if !self.enabled {
                gpui::transparent_black()
            } else if tr_hov && tr_prs {
                colors.subtle_fill_tertiary
            } else if tr_hov {
                colors.subtle_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let tr_fg = if !self.enabled {
                colors.text_disabled
            } else if tr_hov && tr_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let btn_w = if self.suggest_mode { 32.0 } else { 30.0 };
            let btn_h = if self.suggest_mode { 28.0 } else { 24.0 };
            let mut trailing = div()
                .id(trailing_id)
                .w(px(btn_w))
                .h(px(btn_h))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(tr_bg)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(font_icon(icon).size(12.0).color(tr_fg));
            if self.enabled {
                let on_tr = self.on_trailing_click;
                trailing = trailing
                    .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(trailing_key, h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(trailing_key, true, w, cx);
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(trailing_key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(trailing_key, false, w, cx);
                    });
                if let Some(cb) = on_tr {
                    trailing = trailing.on_click(move |_, w, cx| cb(w, cx));
                }
            }
            field = field.child(trailing);
        }

        let header = self.header_element.or_else(|| {
            self.header.map(|h| {
                div()
                    .text_size(px(14.0))
                    .text_color(text_primary)
                    .child(h)
                    .into_any_element()
            })
        });
        let body = if let Some(description) = self.description {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(field)
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.text_secondary)
                        .child(description),
                )
                .into_any_element()
        } else {
            field.into_any_element()
        };
        self.header_placement.wrap(header, body, 4.)
    }
}

pub fn text_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> TextBox {
    TextBox::new(id, state)
}

pub fn password_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> TextBox {
    TextBox::new(id, state).password(true)
}
