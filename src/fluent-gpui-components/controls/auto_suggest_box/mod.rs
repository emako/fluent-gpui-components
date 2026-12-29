use crate::controls::callbacks::ItemTemplate;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, Corners, Edges, ElementId, Entity, Focusable, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window,
    anchored, canvas, deferred, div, point, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_popup_position,
    inner_border_surface_layer, step_popup_open_progress,
};
use crate::controls::text_box::TextBox;
use crate::controls::text_input::TextInputState;
use crate::motion::{FluentAnimator, anim_key, cubic_bezier};
use crate::theme::{ActiveFluentTheme, metrics};

// Exact WinUI 3 / `vendor/fluxent` AutoSuggestBox constants
// (`flux_auto_suggest.c:36-47, 210, 250-253`).
const ASB_ROW_H: f32 = 40.0;
const ASB_MAX_H: f32 = 374.0;
const ASB_GAP: f32 = 2.0;
const ASB_PAD_Y: f32 = 2.0;
const ASB_CORNER: f32 = 8.0;
const ASB_BORDER: f32 = 1.0;
const ASB_TEXT_PAD_L: f32 = 16.0;
const ASB_TEXT_PAD_R: f32 = 12.0;
const ASB_SCROLL_ANIM_SECS: f64 = 0.250;
const ASB_POPIN_SECS: f64 = 0.367;
const ASB_POPIN_FADE_IN_SECS: f64 = 0.083;
const ASB_POPIN_FADE_LEN_SECS: f64 = 0.083;
const ASB_POPIN_OFFSET: f32 = 50.0;
const ASB_FLYOUT_OFFSET_Y: f32 = 50.0;

type TextCallback = Rc<dyn Fn(String, &mut Window, &mut App)>;
type PickCallback = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
type QueryCallback = Rc<dyn Fn(SharedString, Option<usize>, &mut Window, &mut App)>;
type ChosenCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoSuggestionBoxTextChangeReason {
    UserInput,
    ProgrammaticChange,
    SuggestionChosen,
}

#[derive(Clone)]
pub struct SuggestionTextChanged {
    pub text: String,
    pub reason: AutoSuggestionBoxTextChangeReason,
    revision: u64,
    owner: std::rc::Weak<std::cell::Cell<u64>>,
}
impl SuggestionTextChanged {
    /// Check after awaiting a data source before replacing suggestions.
    pub fn check_current(&self) -> bool {
        self.owner
            .upgrade()
            .is_some_and(|r| r.get() == self.revision)
    }
}
type ReasonHandler = Rc<dyn Fn(SuggestionTextChanged, &mut Window, &mut App)>;

#[derive(Clone)]
struct Changes {
    revision: Rc<std::cell::Cell<u64>>,
    cb: Option<ReasonHandler>,
}
impl Changes {
    fn issue(
        &self,
        text: String,
        reason: AutoSuggestionBoxTextChangeReason,
    ) -> SuggestionTextChanged {
        let revision = self.revision.get().wrapping_add(1);
        self.revision.set(revision);
        SuggestionTextChanged {
            text,
            reason,
            revision,
            owner: Rc::downgrade(&self.revision),
        }
    }
    fn notify(
        &self,
        key: u64,
        text: String,
        reason: AutoSuggestionBoxTextChangeReason,
        w: &mut Window,
        cx: &mut App,
    ) {
        let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
        entry.last_user_text = text.clone();
        if reason == AutoSuggestionBoxTextChangeReason::UserInput {
            entry.draft = None;
            entry.highlight = None;
            entry.dismissed = false;
            entry.scroll_y = 0.;
            entry.scroll_anim_start = None;
        }
        let event = self.issue(text, reason);
        if let Some(cb) = &self.cb {
            cb(event, w, cx)
        }
    }
}
#[derive(Default)]
struct AsbEntry {
    draft: Option<String>,
    initialized: bool,
    highlight: Option<usize>,
    dismissed: bool,
    was_open: bool,
    was_focused: bool,
    last_user_text: String,
    last_items_sig: Vec<SharedString>,
    rows_anim_start: Option<f64>,
    scroll_y: f32,
    scroll_from: f32,
    scroll_to: f32,
    scroll_anim_start: Option<f64>,
    popup_bounds: Option<Bounds<Pixels>>,
}

impl AsbEntry {
    fn dismiss(&mut self) {
        self.draft = None;
        self.highlight = None;
        self.dismissed = true;
        self.popup_bounds = None;
    }
}

#[derive(Default)]
struct AsbStore {
    entries: HashMap<u64, AsbEntry>,
}

impl Global for AsbStore {}

impl AsbStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn popup_contains(key: u64, pt: gpui::Point<Pixels>, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|s| s.entries.get(&key))
            .and_then(|e| e.popup_bounds)
            .is_some_and(|b| b.contains(&pt))
    }
}

/// Exact port of `asb_popin_params` (`flux_auto_suggest.c:269-279`).
pub(crate) fn eval_asb_row_popin(elapsed_secs: f64) -> (f32, f32, bool) {
    if elapsed_secs >= ASB_POPIN_SECS {
        return (1.0, 0.0, false);
    }
    let alpha =
        ((elapsed_secs - ASB_POPIN_FADE_IN_SECS) / ASB_POPIN_FADE_LEN_SECS).clamp(0.0, 1.0) as f32;
    let t = (elapsed_secs / ASB_POPIN_SECS).clamp(0.0, 1.0) as f32;
    let slide = (1.0 - cubic_bezier(t, 0.1, 0.9, 0.2, 1.0)) * ASB_POPIN_OFFSET;
    (alpha, slide, true)
}

/// Exact port of `asb_move_highlight` index cycling (`flux_auto_suggest.c:476-481`).
pub(crate) fn cycle_asb_highlight(
    current: Option<usize>,
    count: usize,
    forward: bool,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if forward {
        match current {
            None => Some(0),
            Some(i) if i + 1 >= count => None,
            Some(i) => Some(i + 1),
        }
    } else {
        match current {
            None => Some(count - 1),
            Some(0) => None,
            Some(i) => Some(i - 1),
        }
    }
}

/// Exact port of `asb_ensure_visible` scroll target (`flux_auto_suggest.c:223-236`).
pub(crate) fn compute_asb_scroll_target(index: usize, current_scroll: f32, viewport_h: f32) -> f32 {
    let top = (index as f32) * ASB_ROW_H;
    if top < current_scroll {
        top
    } else if top + ASB_ROW_H > current_scroll + viewport_h {
        (top + ASB_ROW_H - viewport_h).max(0.0)
    } else {
        current_scroll
    }
}

/// WinUI 3 `AutoSuggestBox` ported 1-to-1 from
/// `vendor/fluxent/src/controls/behavior/flux_auto_suggest.c`:
/// - Focus-gated popup (`focused && !suggestions.is_empty()`), dismissed on selection, Enter, Escape, Tab, or blur.
/// - `Down`/`Up` cycles highlight through `-1 -> 0..n-1 -> -1`, showing live preview text in the box
///   without clobbering `user_text`, with `250ms` cubic-out smooth scroll into view.
/// - `Enter` or clicking the `32×28` query icon button submits the query (`on_query` / `on_pick`).
/// - `PopupAnimStyle::Flyout` (`167ms`) entrance + `367ms` `(0.1, 0.9, 0.2, 1.0)` row pop-in on live
///   suggestion refresh (`ASB_POPIN_OFFSET = 50px`, alpha `83..166ms`).
/// - `40px` rows with `3×16px` `accent_default` selection indicator pill on the highlighted row.
#[derive(IntoElement)]
pub struct AutoSuggestBox {
    popup: Option<SuggestionPopup>,
    id: ElementId,
    editor_style: Option<Box<dyn FnOnce(crate::TextBox) -> crate::TextBox>>,
    overlay: bool,
    state: Entity<TextInputState>,
    placeholder: SharedString,
    suggestions: Vec<SharedString>,
    enabled_item: Rc<dyn Fn(usize) -> bool>,
    query_icon: Option<SharedString>,
    width: Option<f32>,
    enabled: bool,
    on_text: Option<TextCallback>,
    on_pick: Option<PickCallback>,
    on_query: Option<QueryCallback>,
    on_chosen: Option<ChosenCallback>,
    update_text: bool,
    controlled_open: Option<bool>,
    max_height: f32,
    maximize: bool,
    header_placement: crate::ControlHeaderPlacement,
    header: Option<gpui::AnyElement>,
    description: Option<gpui::AnyElement>,
    on_changed: Option<ReasonHandler>,
    template: Option<ItemTemplate>,
}

/// Shared popup presentation for the rich editor, with optional measured adornments.
pub(super) struct SuggestionPopup {
    pub floating: bool,
    pub radius: f32,
    pub header: Option<(f32, gpui::AnyElement)>,
    pub footer: Option<(f32, gpui::AnyElement)>,
}
impl SuggestionPopup {
    fn extra_height(&self) -> f32 {
        self.header.as_ref().map_or(0., |v| v.0) + self.footer.as_ref().map_or(0., |v| v.0)
    }
}

impl AutoSuggestBox {
    pub(super) fn popup(mut self, popup: SuggestionPopup) -> Self {
        self.popup = Some(popup);
        self
    }
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            editor_style: None,
            popup: None,
            overlay: false,
            state,
            placeholder: SharedString::from("Search"),
            suggestions: Vec::new(),
            enabled_item: Rc::new(|_| true),
            query_icon: Some(SharedString::from("Search")),
            width: None,
            enabled: true,
            on_text: None,
            on_pick: None,
            on_query: None,
            on_chosen: None,
            update_text: true,
            controlled_open: None,
            max_height: ASB_MAX_H,
            maximize: false,
            header_placement: Default::default(),
            header: None,
            description: None,
            on_changed: None,
            template: None,
        }
    }

    /// Filter a dynamic data source using the last query while arrow keys
    /// temporarily preview a suggestion in the visible editor.
    pub fn query_text(&self, cx: &App) -> String {
        let visible = self.state.read(cx).text();
        cx.try_global::<AsbStore>()
            .and_then(|store| store.entries.get(&anim_key(&self.id)))
            .filter(|entry| entry.last_user_text == visible)
            .and_then(|entry| entry.draft.clone())
            .unwrap_or_else(|| visible.to_owned())
    }
    pub fn update_text_on_select(mut self, enabled: bool) -> Self {
        self.update_text = enabled;
        self
    }
    pub fn suggestion_list_open(mut self, open: bool) -> Self {
        self.controlled_open = Some(open);
        self
    }
    pub fn max_suggestion_list_height(mut self, h: f32) -> Self {
        self.max_height = h.max(ASB_ROW_H + 6.);
        self
    }
    pub fn auto_maximize_suggestion_area(mut self, value: bool) -> Self {
        self.maximize = value;
        self
    }
    pub fn header_placement(mut self, placement: crate::ControlHeaderPlacement) -> Self {
        self.header_placement = placement;
        self
    }

    pub fn header(mut self, el: impl IntoElement) -> Self {
        self.header = Some(el.into_any_element());
        self
    }
    pub fn description(mut self, el: impl IntoElement) -> Self {
        self.description = Some(el.into_any_element());
        self
    }
    pub fn on_text_changed(
        mut self,
        f: impl Fn(SuggestionTextChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_changed = Some(Rc::new(f));
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, text| f(i, text).into_any_element()));
        self
    }
    pub fn text_box_style(
        mut self,
        style: impl FnOnce(crate::TextBox) -> crate::TextBox + 'static,
    ) -> Self {
        self.editor_style = Some(Box::new(style));
        self
    }
    pub fn light_dismiss_overlay(mut self, enabled: bool) -> Self {
        self.overlay = enabled;
        self
    }
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn items_source<T>(
        self,
        items: &crate::ItemsSourceView<T>,
        text: impl Fn(&T) -> SharedString,
    ) -> Self {
        self.suggestions(items.labels(text))
    }
    pub fn item_enabled(mut self, f: impl Fn(usize) -> bool + 'static) -> Self {
        self.enabled_item = Rc::new(f);
        self
    }
    pub fn suggestions(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.suggestions = items.into_iter().map(Into::into).collect();
        self
    }

    pub fn query_icon(mut self, icon: impl Into<SharedString>) -> Self {
        let s: SharedString = icon.into();
        self.query_icon = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_text(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_text = Some(Rc::new(f));
        self
    }

    pub fn on_pick(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(f));
        self
    }

    pub fn on_query(
        mut self,
        f: impl Fn(SharedString, Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_query = Some(Rc::new(f));
        self
    }

    pub fn on_chosen(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_chosen = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for AutoSuggestBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let popup_key = anim_key(&ElementId::Name(format!("{id_str}-sug-popup").into()));
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let focus_handle = self.state.read(cx).focus_handle(cx);
        let is_focused =
            self.enabled && focus_handle.is_focused(window) && window.is_window_active();
        let revision = window.use_keyed_state(popup_key, cx, |_, cx| {
            cx.on_release(move |_, cx| {
                if cx.has_global::<AsbStore>() {
                    cx.global_mut::<AsbStore>().entries.remove(&key);
                }
            })
            .detach();
            Rc::new(std::cell::Cell::new(0))
        });
        let changes = Changes {
            revision: revision.read(cx).clone(),
            cb: self.on_changed,
        };
        let update = self.update_text;
        let composing = self.state.read(cx).is_composing();
        let user_text = self.state.read(cx).text().to_string();
        let count = self.suggestions.len();
        let extra = self
            .popup
            .as_ref()
            .map_or(0., SuggestionPopup::extra_height);
        let body_h = (count as f32) * ASB_ROW_H + 2.0 * (ASB_BORDER + ASB_PAD_Y) + extra;
        let viewport_limit = (f32::from(window.viewport_size().height) - 48.).max(ASB_ROW_H + 6.);
        let popup_h = body_h.min(if self.maximize {
            viewport_limit
        } else {
            self.max_height.min(viewport_limit)
        });
        let mut programmatic = None;
        let viewport_h = (popup_h - 2.0 * (ASB_BORDER + ASB_PAD_Y) - extra).max(0.0);
        let max_scroll = ((count as f32) * ASB_ROW_H - viewport_h).max(0.0);

        let (show_popup, highlight, row_alpha, row_slide, scroll_y, needs_frame) = {
            let entry = AsbStore::ensure(cx).entries.entry(key).or_default();

            // User edited text -> re-enable popup and reset highlight (`asb_text_changed`).
            if !composing && entry.last_user_text != user_text {
                if entry.initialized {
                    programmatic = Some(changes.issue(
                        user_text.clone(),
                        AutoSuggestionBoxTextChangeReason::ProgrammaticChange,
                    ));
                }
                entry.draft = None;
                entry.last_user_text = user_text.clone();
                entry.highlight = None;
                entry.dismissed = false;
                entry.scroll_y = 0.0;
                entry.scroll_anim_start = None;
            }

            // Focus gained with existing non-empty text re-opens popup (`asb_focus`).
            if is_focused && !entry.was_focused && !user_text.is_empty() {
                entry.dismissed = false;
            }
            if !is_focused && entry.was_focused {
                entry.dismiss();
            }
            entry.was_focused = is_focused;

            if entry
                .highlight
                .is_some_and(|h| h >= count || !(self.enabled_item)(h))
            {
                entry.highlight = None;
            }

            entry.initialized = true;
            let open_now = self.enabled
                && !composing
                && self
                    .controlled_open
                    .unwrap_or(is_focused && !entry.dismissed)
                && count > 0;

            // Detect live suggestion refresh while already open -> 367ms row pop-in (`asb_open_if_ready:453-458`).
            let items_changed = entry.last_items_sig != self.suggestions;
            if items_changed {
                if open_now && entry.was_open && animate {
                    entry.rows_anim_start = Some(now);
                    entry.scroll_y = 0.0;
                    entry.scroll_anim_start = None;
                }
                entry.last_items_sig = self.suggestions.clone();
            }
            if !open_now {
                entry.rows_anim_start = None;
                entry.scroll_anim_start = None;
                entry.popup_bounds = None;
            }
            entry.was_open = open_now;

            let mut active = false;

            let (alpha, slide) = if let Some(t0) = entry.rows_anim_start {
                if animate {
                    let (a, s, running) = eval_asb_row_popin((now - t0).max(0.0));
                    if running {
                        active = true;
                    } else {
                        entry.rows_anim_start = None;
                    }
                    (a, s)
                } else {
                    entry.rows_anim_start = None;
                    (1.0, 0.0)
                }
            } else {
                (1.0, 0.0)
            };

            // Step 250ms cubic-out keyboard highlight smooth scroll (`asb_scroll_step`).
            if let Some(t0) = entry.scroll_anim_start {
                if animate {
                    let t = ((now - t0).max(0.0) / ASB_SCROLL_ANIM_SECS) as f32;
                    if t >= 1.0 {
                        entry.scroll_y = entry.scroll_to.clamp(0.0, max_scroll);
                        entry.scroll_anim_start = None;
                    } else {
                        let u = 1.0 - t;
                        let e = 1.0 - u * u * u;
                        entry.scroll_y = (entry.scroll_from
                            + (entry.scroll_to - entry.scroll_from) * e)
                            .clamp(0.0, max_scroll);
                        active = true;
                    }
                } else {
                    entry.scroll_y = entry.scroll_to.clamp(0.0, max_scroll);
                    entry.scroll_anim_start = None;
                }
            } else {
                entry.scroll_y = entry.scroll_y.clamp(0.0, max_scroll);
            }

            (
                open_now,
                entry.highlight,
                alpha,
                slide,
                entry.scroll_y,
                active,
            )
        };

        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        if let Some(event) = programmatic
            && let Some(cb) = changes.cb.clone()
        {
            window.defer(cx, move |w, cx| {
                if event.check_current() {
                    cb(event, w, cx)
                }
            });
        }
        let kb_changes = changes.clone();
        let click_changes = changes.clone();

        let popup_anim =
            step_popup_open_progress(popup_key, show_popup, PopupAnimStyle::Flyout, window, cx);

        let enabled_kb = self.enabled_item.clone();
        let suggestions_kb = self.suggestions.clone();
        let state_kb = self.state.clone();
        let on_query_kb = self.on_query.clone();
        let on_pick_kb = self.on_pick.clone();
        let on_chosen_kb = self.on_chosen.clone();
        let vp_h_kb = viewport_h;

        let state_trailing = self.state.clone();
        let on_query_trailing = self.on_query.clone();
        let on_pick_trailing = self.on_pick.clone();

        let mut tb = TextBox::new(
            ElementId::Name(format!("{id_str}-tb").into()),
            self.state.clone(),
        )
        .placeholder(self.placeholder)
        .input_scope(crate::InputScope::Search);
        if let Some(style) = self.editor_style {
            tb = style(tb);
        }
        let multiline = tb.allows_return();
        tb = tb
            .enabled(self.enabled)
            .suggest_mode(true)
            .input_action(gpui::TextInputAction::Search)
            .blur_guard(move |pt, cx| AsbStore::popup_contains(key, pt, cx))
            .on_trailing_click(move |w, cx| {
                let text = SharedString::from(state_trailing.read(cx).text().to_string());
                {
                    let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                    entry.dismiss();
                }
                if let Some(ref cb) = on_query_trailing {
                    cb(text.clone(), None, w, cx);
                }
                if let Some(ref cb) = on_pick_trailing {
                    cb(text, w, cx);
                }
                w.refresh();
            })
            .key_intercept(move |ev: &KeyDownEvent, w, cx| {
                let ks = ev.keystroke.key.as_str();
                let now = FluentAnimator::global(cx).now();
                match ks {
                    "down" | "up" if show_popup && !suggestions_kb.is_empty() => {
                        let forward = ks == "down";
                        let next = {
                            let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                            let mut next =
                                cycle_asb_highlight(entry.highlight, suggestions_kb.len(), forward);
                            if multiline && suggestions_kb.len() == 1 && enabled_kb(0) {
                                next = Some(0);
                            }
                            while next.is_some_and(|i| !enabled_kb(i)) {
                                next = cycle_asb_highlight(next, suggestions_kb.len(), forward);
                            }
                            entry.highlight = next;
                            if let Some(idx) = next {
                                let cur_scroll = if entry.scroll_anim_start.is_some() {
                                    entry.scroll_to
                                } else {
                                    entry.scroll_y
                                };
                                let target = compute_asb_scroll_target(idx, cur_scroll, vp_h_kb);
                                if (target - cur_scroll).abs() > 0.5 {
                                    entry.scroll_from = entry.scroll_y;
                                    entry.scroll_to = target;
                                    entry.scroll_anim_start = Some(now);
                                }
                            }
                            next
                        };
                        if update {
                            let current = state_kb.read(cx).text().to_string();
                            let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                            let draft = entry.draft.get_or_insert(current).clone();
                            let text = next.map(|i| suggestions_kb[i].to_string()).unwrap_or(draft);
                            state_kb.update(cx, |s, cx| s.set_text_silent(text.clone(), cx));
                            kb_changes.notify(
                                key,
                                text,
                                AutoSuggestionBoxTextChangeReason::SuggestionChosen,
                                w,
                                cx,
                            );
                        }
                        if let Some(idx) = next
                            && let Some(ref cb) = on_chosen_kb
                        {
                            cb(idx, w, cx);
                        }
                        FluentAnimator::schedule_frame(w, cx);
                        w.refresh();
                        cx.stop_propagation();
                        true
                    }
                    "enter"
                        if multiline
                            && (!show_popup
                                || highlight.is_none()
                                || ev.keystroke.modifiers.shift) =>
                    {
                        false
                    }
                    "enter" | "tab"
                        if ks == "enter"
                            || (multiline
                                && show_popup
                                && highlight.is_some()
                                && !ev.keystroke.modifiers.shift) =>
                    {
                        let hi = AsbStore::ensure(cx)
                            .entries
                            .get(&key)
                            .and_then(|e| e.highlight);
                        let submitted = if let Some(idx) = hi.filter(|_| update) {
                            suggestions_kb.get(idx).cloned().unwrap_or_else(|| {
                                SharedString::from(state_kb.read(cx).text().to_string())
                            })
                        } else {
                            SharedString::from(state_kb.read(cx).text().to_string())
                        };
                        {
                            let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                            entry.dismiss();
                            entry.last_user_text = submitted.to_string();
                        }
                        if hi.is_some() && update {
                            let txt = submitted.to_string();
                            state_kb.update(cx, |s, cx| s.set_text_silent(txt, cx));
                        }
                        if let Some(ref cb) = on_query_kb {
                            cb(submitted.clone(), hi, w, cx);
                        }
                        if let Some(ref cb) = on_pick_kb {
                            cb(submitted, w, cx);
                        }
                        w.refresh();
                        cx.stop_propagation();
                        true
                    }
                    "escape" if show_popup => {
                        if let Some(text) = AsbStore::ensure(cx)
                            .entries
                            .entry(key)
                            .or_default()
                            .draft
                            .take()
                        {
                            state_kb.update(cx, |s, cx| s.set_text_silent(text.clone(), cx));
                            kb_changes.notify(
                                key,
                                text,
                                AutoSuggestionBoxTextChangeReason::ProgrammaticChange,
                                w,
                                cx,
                            );
                        }
                        {
                            let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                            entry.dismiss();
                        }
                        w.refresh();
                        cx.stop_propagation();
                        true
                    }
                    "tab" if show_popup => {
                        let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                        entry.dismiss();
                        w.refresh();
                        false
                    }
                    _ => {
                        // If a preview item is highlighted and user starts typing/editing, commit preview first
                        // only if we want editing to continue from user_text (C keeps user_text unless committed).
                        false
                    }
                }
            });

        tb = tb.on_change(move |text, w, cx| {
            changes.notify(
                key,
                text.clone(),
                AutoSuggestionBoxTextChangeReason::UserInput,
                w,
                cx,
            );
            if let Some(cb) = &self.on_text {
                cb(text, w, cx);
            }
        });
        if let Some(icon) = self.query_icon {
            tb = tb.trailing_icon(icon);
        }
        tb = if let Some(w) = self.width {
            tb.width(w)
        } else {
            tb.full_width()
        };

        let mut root = div().id(self.id).relative().flex().flex_col();
        if let Some(w) = self.width {
            root = root.w(px(w));
        } else {
            root = root.w_full();
        }
        root = root.child(
            div()
                .relative()
                .w_full()
                .child(tb)
                .child(anchor_bounds_tracker(key)),
        );

        if let Some((eased, _)) = popup_anim {
            if let Some(mut anchor) = FluentAnimator::anchor_bounds(key, cx) {
                anchor.size.height = anchor.size.height + px(ASB_GAP);
                let viewport = window.viewport_size();
                let mut popup_w = f32::from(anchor.size.width).max(self.width.unwrap_or(240.0));
                let mut radius = ASB_CORNER;
                let mut header = None;
                let mut footer = None;
                let mut attached = false;
                if let Some(popup) = self.popup {
                    radius = popup.radius;
                    let adorn = |(h, el)| div().w_full().h(px(h)).overflow_hidden().child(el);
                    header = popup.header.map(adorn);
                    footer = popup.footer.map(adorn);
                    let field_w = f32::from(anchor.size.width);
                    popup_w = field_w;
                    attached = !popup.floating;
                    if popup.floating {
                        popup_w = self
                            .suggestions
                            .iter()
                            .map(|t| {
                                super::interaction::measure_text_w(
                                    window,
                                    t,
                                    14.,
                                    gpui::FontWeight::NORMAL,
                                ) + 56.
                            })
                            .fold(180., f32::max)
                            .min(field_w);
                        let input = self.state.read(cx);
                        if let Some(caret) =
                            input.get_rect_from_character_index(input.selection_start(), false)
                        {
                            let portion = ((f32::from(caret.left() - anchor.left()) - 11.)
                                / (field_w - 22.).max(1.))
                            .clamp(0., 1.);
                            anchor.origin.x += px((field_w - popup_w) * portion);
                            anchor.origin.y = caret.top() - px(6.);
                            anchor.size.height = caret.size.height + px(12.);
                        }
                    }
                }
                popup_w = popup_w.min(f32::from(viewport.width).max(1.));
                let pos = compute_popup_position(
                    anchor,
                    popup_w,
                    popup_h,
                    PopupPlacement::BottomEdgeLeft,
                    viewport,
                );
                let upward = pos.final_placement.is_top();
                let mut corners = Corners::all(px(radius));
                if attached {
                    if upward {
                        corners.bottom_left = px(0.);
                        corners.bottom_right = px(0.);
                    } else {
                        corners.top_left = px(0.);
                        corners.top_right = px(0.);
                    }
                }
                let fly_delta = (1.0 - eased) * ASB_FLYOUT_OFFSET_Y;
                let draw_y = if upward {
                    pos.y + fly_delta
                } else {
                    pos.y - fly_delta
                };

                let on_pick = self.on_pick;
                let on_query = self.on_query;
                let on_chosen = self.on_chosen;
                let state_click = self.state;

                let mut rows_col = div()
                    .relative()
                    .top(px(-scroll_y + row_slide))
                    .w_full()
                    .flex()
                    .flex_col();

                for (i, item) in self.suggestions.into_iter().enumerate() {
                    let row_id = ElementId::Name(format!("{id_str}-sug-{i}").into());
                    let row_key = anim_key(&row_id);
                    let (r_hov, r_prs) = FluentAnimator::global(cx)
                        .controls
                        .get(&row_key)
                        .map(|c| (c.hovered, c.pressed))
                        .unwrap_or((false, false));
                    let is_sel = highlight == Some(i);
                    let enabled = (self.enabled_item)(i);
                    let active = enabled && (is_sel || r_hov || r_prs);
                    let row_fill = if active {
                        let stronger = if r_prs { !is_sel } else { is_sel && r_hov };
                        let base = if stronger {
                            colors.subtle_fill_tertiary
                        } else {
                            colors.subtle_fill_secondary
                        };
                        base.opacity(row_alpha)
                    } else {
                        gpui::transparent_black()
                    };

                    let click_changes = click_changes.clone();
                    let picked = item.clone();
                    let cb_pick = on_pick.clone();
                    let cb_query = on_query.clone();
                    let cb_chosen = on_chosen.clone();
                    let st_c = state_click.clone();

                    let mut inner_pill = div()
                        .relative()
                        .size_full()
                        .rounded(px(metrics::CORNER_RADIUS))
                        .bg(row_fill)
                        .flex()
                        .items_center()
                        .pl(px(ASB_TEXT_PAD_L - 4.0))
                        .pr(px(ASB_TEXT_PAD_R - 4.0));

                    let pill = crate::controls::list_view::step_selection_pill(
                        row_key, is_sel, r_prs, 16., 10., window, cx,
                    );
                    if pill.opacity > 0.001 {
                        inner_pill = inner_pill.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px((ASB_ROW_H - 4. - pill.extent) * 0.5))
                                .w(px(3.))
                                .h(px(pill.extent))
                                .rounded(px(1.5))
                                .bg(colors.accent_default.opacity(row_alpha * pill.opacity)),
                        );
                    }

                    inner_pill = inner_pill.child(
                        div()
                            .text_size(px(metrics::FONT_SIZE_DEFAULT))
                            .text_color(colors.text_primary.opacity(row_alpha))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(if let Some(template) = &self.template {
                                template(i, &item)
                            } else {
                                item.into_any_element()
                            }),
                    );

                    if !enabled {
                        rows_col = rows_col.child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(ASB_ROW_H))
                                .px(px(4.))
                                .py(px(2.))
                                .flex_shrink_0()
                                .opacity(0.5)
                                .child(inner_pill)
                                .child(div().absolute().inset_0().occlude()),
                        );
                        continue;
                    }
                    rows_col = rows_col.child(
                        div()
                            .id(row_id)
                            .w_full()
                            .h(px(ASB_ROW_H))
                            .px(px(4.0))
                            .py(px(2.0))
                            .flex_shrink_0()
                            .on_hover(move |&h, w, cx| {
                                FluentAnimator::set_hovered(row_key, h, w, cx);
                            })
                            .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                                FluentAnimator::set_pressed(row_key, true, w, cx);
                                cx.stop_propagation();
                            })
                            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                                FluentAnimator::set_pressed(row_key, false, w, cx);
                            })
                            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                                FluentAnimator::set_pressed(row_key, false, w, cx);
                            })
                            .on_click(move |_, w, cx| {
                                let text = if update {
                                    picked.to_string()
                                } else {
                                    st_c.read(cx).text().to_owned()
                                };
                                {
                                    let entry =
                                        AsbStore::ensure(cx).entries.entry(key).or_default();
                                    entry.dismiss();
                                    entry.last_user_text = text.clone();
                                }
                                if update {
                                    st_c.update(cx, |s, cx| s.set_text_silent(text.clone(), cx));
                                    click_changes.notify(
                                        key,
                                        text.clone(),
                                        AutoSuggestionBoxTextChangeReason::SuggestionChosen,
                                        w,
                                        cx,
                                    );
                                }
                                if let Some(ref cb) = cb_chosen {
                                    cb(i, w, cx);
                                }
                                if let Some(ref cb) = cb_query {
                                    cb(text.into(), Some(i), w, cx);
                                }
                                if let Some(ref cb) = cb_pick {
                                    cb(picked.clone(), w, cx);
                                }
                                w.refresh();
                            })
                            .child(inner_pill),
                    );
                }

                let list_shell = div()
                    .id(ElementId::Name(format!("{id_str}-popup-shell").into()))
                    .occlude()
                    .relative()
                    .w(px(popup_w))
                    .h(px(popup_h))
                    .opacity(eased)
                    .rounded(px(radius))
                    .flex()
                    .flex_col()
                    .shadow_lg()
                    .overflow_hidden()
                    .py(px(ASB_BORDER + ASB_PAD_Y))
                    .on_scroll(move |ev: &ScrollEvent, w, cx| {
                        let dy = match ev.delta {
                            ScrollDelta::Lines(p) => -p.y * ASB_ROW_H,
                            ScrollDelta::Pixels(p) => -f32::from(p.y),
                        };
                        let entry = AsbStore::ensure(cx).entries.entry(key).or_default();
                        entry.scroll_anim_start = None;
                        entry.scroll_y = (entry.scroll_y + dy).clamp(0.0, max_scroll);
                        cx.stop_propagation();
                        w.refresh();
                    })
                    .child(inner_border_surface_layer(
                        colors.flyout_background,
                        colors.flyout_border,
                        corners,
                        Edges::all(true),
                    ))
                    .child(
                        div().absolute().inset_0().child(
                            canvas(
                                move |bounds, _, cx| {
                                    AsbStore::ensure(cx)
                                        .entries
                                        .entry(key)
                                        .or_default()
                                        .popup_bounds = Some(bounds);
                                },
                                |_, _, _, _| {},
                            )
                            .size_full(),
                        ),
                    )
                    .children(header)
                    .child(
                        div()
                            .w_full()
                            .h(px(viewport_h))
                            .overflow_hidden()
                            .child(rows_col),
                    )
                    .children(footer);

                if self.overlay {
                    root = root.child(crate::controls::interaction::light_dismiss_overlay(
                        window, 29,
                    ));
                }
                root = root.child(
                    deferred(
                        anchored()
                            .position(point(px(pos.x), px(draw_y)))
                            .snap_to_window()
                            .child(list_shell),
                    )
                    .with_priority(30),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }

        let field = root.children(self.description.map(|d| {
            div()
                .pt(px(4.))
                .text_size(px(12.))
                .text_color(colors.text_secondary)
                .child(d)
        }));
        self.header_placement.wrap(self.header, field, 4.)
    }
}

pub fn auto_suggest_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> AutoSuggestBox {
    AutoSuggestBox::new(id, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asb_highlight_cycles_through_user_text_and_items() {
        assert_eq!(cycle_asb_highlight(None, 3, true), Some(0));
        assert_eq!(cycle_asb_highlight(Some(0), 3, true), Some(1));
        assert_eq!(cycle_asb_highlight(Some(2), 3, true), None);

        assert_eq!(cycle_asb_highlight(None, 3, false), Some(2));
        assert_eq!(cycle_asb_highlight(Some(1), 3, false), Some(0));
        assert_eq!(cycle_asb_highlight(Some(0), 3, false), None);
        assert_eq!(cycle_asb_highlight(None, 0, true), None);
    }

    #[test]
    fn asb_row_popin_matches_flux_auto_suggest_c() {
        let (a0, s0, r0) = eval_asb_row_popin(0.0);
        assert_eq!(a0, 0.0);
        assert!((s0 - 50.0).abs() < 1e-4);
        assert!(r0);

        let (a_mid, s_mid, r_mid) = eval_asb_row_popin(0.1245);
        assert!(a_mid > 0.45 && a_mid < 0.55);
        assert!(s_mid > 0.0 && s_mid < 20.0);
        assert!(r_mid);

        let (a1, s1, r1) = eval_asb_row_popin(ASB_POPIN_SECS);
        assert_eq!(a1, 1.0);
        assert_eq!(s1, 0.0);
        assert!(!r1);
    }

    #[test]
    fn asb_scroll_target_keeps_highlighted_row_visible() {
        assert_eq!(compute_asb_scroll_target(0, 0.0, 200.0), 0.0);
        assert_eq!(compute_asb_scroll_target(6, 0.0, 200.0), 80.0);
        assert_eq!(compute_asb_scroll_target(1, 80.0, 200.0), 40.0);
    }
}
