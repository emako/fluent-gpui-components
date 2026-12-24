use crate::controls::callbacks::{ItemTemplate, RefGuard, UiEvent};
use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseUpEvent, ParentElement, RenderOnce, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, px,
};

use crate::controls::interaction::click_target_with_focus;
use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_combo_centered_layout,
    compute_popup_position, control_chrome_layer, eval_popup_split_frame, step_popup_open_progress,
    textbox_chrome_layer,
};
use crate::controls::scroll_bar::scroll_bar;
use crate::controls::scroll_viewer::scroll_event_delta;
use crate::controls::text_input::TextInputState;

use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ComboBoxSelectionChangedTrigger {
    #[default]
    Committed,
    Always,
}

#[derive(Clone, Default)]
pub struct ComboBoxHandle(Rc<std::cell::RefCell<Option<gpui::WeakEntity<ComboSession>>>>);
impl ComboBoxHandle {
    pub fn selected_index(&self, cx: &App) -> Option<usize> {
        self.0.borrow().as_ref()?.upgrade()?.read(cx).selected
    }
    pub fn selected_key(&self, cx: &App) -> Option<SharedString> {
        let session = self.0.borrow().as_ref()?.upgrade()?;
        let state = session.read(cx);
        state.keys.as_ref()?.get(state.selected?).cloned()
    }
    pub fn selection_box_item(&self, cx: &App) -> Option<SharedString> {
        let state = self.0.borrow().as_ref()?.upgrade()?;
        state.read(cx).item.clone()
    }
    pub fn is_selection_box_highlighted(&self, cx: &App) -> bool {
        self.0
            .borrow()
            .as_ref()
            .and_then(|st| st.upgrade())
            .is_some_and(|s| s.read(cx).highlighted)
    }
    pub fn preview_index(&self, cx: &App) -> Option<usize> {
        self.0.borrow().as_ref()?.upgrade()?.read(cx).preview
    }
}

#[derive(Default)]
struct ComboSession {
    selected: Option<usize>,
    keys: Option<Rc<super::items_repeater::ItemKeys>>,
    item: Option<SharedString>,
    highlighted: bool,
    open: bool,
    was_open: bool,
    preview: Option<usize>,
    last_edit: String,
    search: String,
    search_time: f64,
    notify_open: bool,
    focused: bool,
    submitted: Option<String>,
}

type ToggleCallback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
struct ComboNavigation {
    state: Entity<ComboSession>,
    items: Rc<Vec<SharedString>>,
    enabled: Rc<dyn Fn(usize) -> bool>,
    select: Option<IndexCallback>,
    toggle: BoolCallback,
    editor: Option<Entity<TextInputState>>,
    mode: ComboBoxSelectionChangedTrigger,
    selected: Option<usize>,
    open: bool,
    search: bool,
    submit: Option<UiEvent<SharedString>>,
    submitted: Option<RefGuard<str>>,
}
impl ComboNavigation {
    fn pick(&self, i: usize, w: &mut Window, cx: &mut App) {
        let Some(item) = self.items.get(i) else {
            return;
        };
        if !(self.enabled)(i) {
            return;
        }
        if let Some(edit) = &self.editor {
            edit.update(cx, |s, cx| s.set_text(item.to_string(), cx));
            self.state
                .update(cx, |st, _| st.submitted = Some(item.to_string()));
        }
        if let Some(cb) = &self.select {
            cb(i, w, cx)
        }
    }

    fn submit_text(&self, w: &mut Window, cx: &mut App) {
        let Some(editor) = &self.editor else { return };
        if editor.read(cx).is_composing() {
            return;
        }
        let input = editor.read(cx).text().trim().to_owned();
        if input.is_empty() {
            return;
        }
        self.state
            .update(cx, |s, _| s.submitted = Some(input.clone()));
        if let Some(i) =
            self.items.iter().enumerate().position(|(i, item)| {
                (self.enabled)(i) && item.to_lowercase() == input.to_lowercase()
            })
        {
            self.pick(i, w, cx);
        } else if !self.submitted.as_ref().is_some_and(|cb| cb(&input, w, cx))
            && let Some(cb) = &self.submit
        {
            cb(input.into(), w, cx);
        }
    }

    fn key_down(&self, ev: &KeyDownEvent, w: &mut Window, cx: &mut App) -> bool {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;
        let count = self.items.len();
        let preview = self.state.read(cx).preview;
        let current = preview.or(self.selected).filter(|&i| i < count);
        let editable = self.editor.is_some();
        let next = match key {
            "enter" | "space" if !editable && !self.open && !mods.modified() => {
                if !ev.is_held {
                    (self.toggle)(true, w, cx);
                }
                return true;
            }
            "f4" | "down" | "up" if key == "f4" || mods.alt => {
                (self.toggle)(!self.open, w, cx);
                return true;
            }
            "escape" | "tab" if self.open => {
                (self.toggle)(false, w, cx);
                return key == "escape";
            }
            "enter" | "space" if self.open && (key == "enter" || !editable) => {
                if let Some(i) = preview {
                    if self.mode == ComboBoxSelectionChangedTrigger::Committed {
                        self.pick(i, w, cx)
                    }
                } else if editable {
                    self.submit_text(w, cx);
                }
                (self.toggle)(false, w, cx);
                return true;
            }
            "enter" if editable => {
                self.submit_text(w, cx);
                return true;
            }
            "down" if editable && !self.open => {
                (self.toggle)(true, w, cx);
                return true;
            }
            "down" if !editable || self.open => {
                (current.map_or(0, |i| i + 1)..count).find(|&i| (self.enabled)(i))
            }
            "up" if !editable || self.open => (0..current.unwrap_or(count))
                .rev()
                .find(|&i| (self.enabled)(i)),
            "home" if !editable || self.open => (0..count).find(|&i| (self.enabled)(i)),
            "end" if !editable || self.open => (0..count).rev().find(|&i| (self.enabled)(i)),
            _ if self.search && !editable && !mods.control && !mods.alt && !mods.platform => {
                let Some(ch) = ev
                    .keystroke
                    .key_char
                    .as_deref()
                    .filter(|s| s.chars().any(|c| !c.is_control() && !c.is_whitespace()))
                else {
                    return false;
                };
                let now = FluentAnimator::global(cx).now();
                let q = self.state.update(cx, |st, _| {
                    if now - st.search_time > 1. {
                        st.search.clear()
                    }
                    st.search_time = now;
                    st.search.push_str(&ch.to_lowercase());
                    st.search.clone()
                });
                self.items
                    .iter()
                    .enumerate()
                    .position(|(i, it)| (self.enabled)(i) && it.to_lowercase().starts_with(&q))
            }
            _ => return false,
        };
        if let Some(i) = next {
            if self.open {
                self.state.update(cx, |st, _| st.preview = Some(i));
            }
            if !self.open || self.mode == ComboBoxSelectionChangedTrigger::Always {
                self.pick(i, w, cx)
            }
            w.refresh();
        }
        true
    }
}

/// WinUI 3 `ComboBox` with exact 28-frame Down-Chevron bounce, editable input support,
/// and WinUI 3 `FLUX_POPUP_ANIM_SPLIT` bidirectional clip-reveal overlay animation.
#[derive(IntoElement)]
pub struct ComboBox {
    accessible_name: Option<SharedString>,
    selection_bound: bool,
    keys: Option<Rc<super::items_repeater::ItemKeys>>,
    cursor: Option<crate::CurrentItem>,
    changed: Option<super::selection::SelectionHandler>,
    key_changed: Option<super::selection::SelectionHandler<SharedString>>,
    settings: Option<crate::TemplateSettingsHandle<ComboBoxTemplateSettings>>,
    handle: Option<ComboBoxHandle>,
    id: ElementId,
    editor_style: Option<Box<dyn FnOnce(crate::TextBox) -> crate::TextBox>>,
    overlay: bool,
    header_placement: crate::ControlHeaderPlacement,
    header: Option<SharedString>,
    header_element: Option<gpui::AnyElement>,
    description: Option<gpui::AnyElement>,
    placeholder_color: Option<gpui::Hsla>,
    controlled: bool,
    max_height: Option<f32>,
    trigger: ComboBoxSelectionChangedTrigger,
    search: bool,
    item_enabled: Rc<dyn Fn(usize) -> bool>,
    template: Option<ItemTemplate>,
    selection_template: Option<ItemTemplate>,
    on_opened: Option<ToggleCallback>,
    on_closed: Option<ToggleCallback>,
    submitted: Option<RefGuard<str>>,
    placeholder: SharedString,
    items: Vec<SharedString>,
    selected: Option<usize>,
    open: bool,
    enabled: bool,
    width: Option<f32>,
    editable_state: Option<Entity<TextInputState>>,
    on_toggle: Option<BoolCallback>,
    on_select: Option<IndexCallback>,
    on_submit: Option<UiEvent<SharedString>>,
}

impl ComboBox {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<ComboBoxTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            settings: None,
            id: id.into(),
            handle: None,
            editor_style: None,
            overlay: false,
            header_placement: Default::default(),
            header: None,
            header_element: None,
            description: None,
            placeholder_color: None,
            controlled: false,
            accessible_name: None,
            selection_bound: false,
            keys: None,
            cursor: None,
            changed: None,
            key_changed: None,
            max_height: None,
            trigger: Default::default(),
            search: true,
            item_enabled: Rc::new(|_| true),
            template: None,
            selection_template: None,
            on_opened: None,
            on_closed: None,
            submitted: None,
            placeholder: SharedString::from("Select an option"),
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            open: false,
            enabled: true,
            width: None,
            editable_state: None,
            on_toggle: None,
            on_select: None,
            on_submit: None,
        }
    }

    pub fn handle(mut self, handle: ComboBoxHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn from_source<T>(
        id: impl Into<ElementId>,
        source: &crate::ItemsSourceView<T>,
        text: impl Fn(&T) -> SharedString,
    ) -> Self {
        let mut view = Self::new(id, source.labels(text));
        view.keys = Some(source.index.clone());
        view
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.accessible_name = Some(name.into());
        self
    }
    pub fn header_element(mut self, el: impl IntoElement) -> Self {
        self.header_element = Some(el.into_any_element());
        self
    }
    pub fn description(mut self, el: impl IntoElement) -> Self {
        self.description = Some(el.into_any_element());
        self
    }
    pub fn placeholder_foreground(mut self, color: gpui::Hsla) -> Self {
        self.placeholder_color = Some(color);
        self
    }
    pub fn max_drop_down_height(mut self, h: f32) -> Self {
        self.max_height = Some(h.max(46.));
        self
    }
    pub fn selection_changed_trigger(mut self, trigger: ComboBoxSelectionChangedTrigger) -> Self {
        self.trigger = trigger;
        self
    }
    pub fn text_search_enabled(mut self, enabled: bool) -> Self {
        self.search = enabled;
        self
    }
    pub fn item_enabled(mut self, f: impl Fn(usize) -> bool + 'static) -> Self {
        self.item_enabled = Rc::new(f);
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, s| f(i, s).into_any_element()));
        self
    }
    pub fn selection_box_item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.selection_template = Some(Rc::new(move |i, s| f(i, s).into_any_element()));
        self
    }
    pub fn selected_item(mut self, label: &str) -> Self {
        self.selection_bound = true;
        self.selected = self.items.iter().position(|it| it.as_ref() == label);
        self
    }
    pub fn on_drop_down_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_opened = Some(Rc::new(f));
        self
    }
    pub fn on_drop_down_closed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_closed = Some(Rc::new(f));
        self
    }
    /// Return true if the application consumed the unmatched text.
    pub fn on_text_submitted(
        mut self,
        f: impl Fn(&str, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.submitted = Some(Rc::new(f));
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

    pub fn selected_key(self, key: &str) -> Self {
        let index = self.keys.as_ref().and_then(|keys| keys.position(key));
        self.selected(index)
    }
    pub fn synchronize_current_item(mut self, current: crate::CurrentItem) -> Self {
        self.cursor = Some(current);
        self
    }
    pub fn on_selection_changed(
        mut self,
        cb: impl Fn(crate::SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(cb));
        self
    }
    pub fn on_selection_keys_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.key_changed = Some(Rc::new(f));
        self
    }
    pub fn selected(mut self, idx: Option<usize>) -> Self {
        self.selection_bound = true;
        self.selected = idx;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.controlled = true;
        self.open = open;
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

    pub fn editable(mut self, state: Entity<TextInputState>) -> Self {
        self.editable_state = Some(state);
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ComboBox {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const CB_ROW_H: f32 = 36.0;
        const CB_CONTENT_MARGIN_Y: f32 = 4.0;
        const CB_MAX_HEIGHT: f32 = 360.0;

        let key = anim_key(&self.id);
        let template = self.settings.as_ref().map(|h| h.bind(key, window));
        let popup_key = anim_key(&ElementId::Name(format!("{}-popup", self.id).into()));
        let state = window.use_keyed_state(popup_key, cx, |_, _| ComboSession::default());
        if !self.controlled {
            self.open = state.read(cx).open;
        }
        self.open &= self.enabled;
        let current = self.cursor.zip(self.keys.clone());
        if let Some((cursor, keys)) = &current {
            self.selected = cursor.key().and_then(|name| keys.position(&name));
        } else if !self.selection_bound {
            let previous = state.read(cx);
            self.selected = match (&previous.keys, &self.keys) {
                (Some(old), Some(new)) => previous.selected.and_then(|i| new.relocate(old, i)),
                _ => previous.selected,
            };
        }
        self.selected = self.selected.filter(|&i| i < self.items.len());
        let old = window
            .use_keyed_state(("combo-previous", key), cx, |_, _| {
                std::cell::Cell::new(self.selected)
            })
            .read(cx)
            .replace(self.selected);
        let committed = self.selected;
        if old != committed
            && let Some(cb) = self.changed
        {
            window.defer(cx, move |w, cx| {
                cb(crate::SelectionChanged::between(old, committed), w, cx)
            })
        }
        super::selection::observe_keys(
            key,
            self.selected,
            self.keys.as_deref(),
            self.key_changed,
            window,
            cx,
        );
        let local = state.clone();
        let request = self.on_select.take();
        self.on_select = Some(Rc::new(move |i, w, cx| {
            if let Some((cursor, keys)) = &current {
                cursor.move_to(keys.get(i).cloned(), w);
            } else if !self.selection_bound {
                local.update(cx, |st, _| st.selected = Some(i));
                w.refresh();
            }
            if let Some(cb) = &request {
                cb(i, w, cx)
            }
        }));
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let id_str = self.id.to_string();
        let (hovered, pressed) = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| (c.hovered, c.pressed))
            .unwrap_or((false, false));

        let bounce_y = FluentAnimator::step_down_chevron(key, self.enabled, window, cx);
        let popup_anim = step_popup_open_progress(
            popup_key,
            self.open && self.enabled,
            PopupAnimStyle::Split,
            window,
            cx,
        );

        let is_editable = self.editable_state.is_some();
        let (edit_text, edit_focused) = if let Some(ref st) = self.editable_state {
            let s = st.read(cx);
            let fh = s.focus_handle(cx);
            (
                s.text().to_string(),
                self.enabled && fh.is_focused(window) && window.is_window_active(),
            )
        } else {
            (String::new(), false)
        };

        let focus = window
            .use_keyed_state(("combo-focus", key), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        if let Some(handle) = self.handle {
            handle.0.replace(Some(state.downgrade()));
        }
        let (preview, blurred, opened, closed, reset_scroll) = state.update(cx, |st, _| {
            if let (Some(old), Some(new)) = (&st.keys, &self.keys) {
                st.preview = st.preview.and_then(|i| new.relocate(old, i));
            }
            st.keys = self.keys.take();
            st.selected = self.selected;
            st.item = self.selected.and_then(|i| self.items.get(i)).cloned();
            st.highlighted = self.open
                && if is_editable {
                    edit_focused
                } else {
                    focus.is_focused(window)
                };
            let reset = st.was_open != self.open;
            if reset
                || st.last_edit != edit_text
                || st
                    .preview
                    .is_some_and(|i| i >= self.items.len() || !(self.item_enabled)(i))
            {
                st.preview = None;
                st.search.clear();
            }
            if st.last_edit != edit_text {
                st.last_edit = edit_text.clone();
                if st.submitted.as_ref() != Some(&edit_text) {
                    st.submitted = None;
                }
            }
            let blur = st.focused && !edit_focused;
            st.focused = edit_focused;
            st.was_open = self.open;
            let complete = popup_anim.is_none_or(|(p, closing)| !closing && p >= 0.999);
            let opened = self.open && complete && !st.notify_open;
            let closed = !self.open && popup_anim.is_none() && st.notify_open;
            if opened || closed {
                st.notify_open = opened;
            }
            (st.preview, blur, opened, closed, reset)
        });
        if let Some(cb) = if opened {
            self.on_opened
        } else if closed {
            self.on_closed
        } else {
            None
        } {
            window.defer(cx, move |w, cx| cb(w, cx))
        }
        let on_toggle = self.on_toggle.take();
        let state_toggle = state.clone();
        let toggle: BoolCallback = Rc::new(move |open, w, cx| {
            state_toggle.update(cx, |s, _| {
                s.open = open;
                s.preview = None;
            });
            if let Some(cb) = &on_toggle {
                cb(open, w, cx)
            }
            w.refresh();
        });
        let nav = Rc::new(ComboNavigation {
            state,
            items: Rc::new(self.items.clone()),
            enabled: self.item_enabled.clone(),
            select: self.on_select,
            toggle: toggle.clone(),
            editor: self.editable_state.clone(),
            mode: self.trigger,
            selected: self.selected,
            open: self.open,
            search: self.search,
            submit: self.on_submit,
            submitted: self.submitted,
        });
        if blurred && let Some(editor) = nav.editor.clone() {
            let blur = nav.clone();
            window.defer(cx, move |w, cx| {
                let composing = editor.read(cx).is_composing();
                // TextBox owns the paired IME cancellation and blur events.
                if self.enabled && !composing && blur.state.read(cx).submitted.is_none() {
                    blur.submit_text(w, cx);
                }
                w.refresh();
            });
        }
        let display = self
            .selected
            .and_then(|i| self.items.get(i).cloned())
            .unwrap_or_else(|| self.placeholder.clone());
        let is_placeholder = self.selected.is_none();

        let (target_bg, use_elevation, fg) = if !self.enabled {
            (colors.ctrl_fill_disabled, false, colors.text_disabled)
        } else if is_editable && edit_focused {
            (colors.ctrl_fill_input_active, false, colors.text_primary)
        } else if pressed {
            (
                colors.ctrl_fill_tertiary,
                false,
                if is_placeholder {
                    colors.text_tertiary
                } else {
                    colors.text_secondary
                },
            )
        } else if hovered {
            (
                colors.ctrl_fill_secondary,
                true,
                if is_placeholder {
                    colors.text_secondary
                } else {
                    colors.text_primary
                },
            )
        } else {
            (
                colors.ctrl_fill_default,
                true,
                if is_placeholder {
                    colors.text_secondary
                } else {
                    colors.text_primary
                },
            )
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);
        let chevron_fg = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let subtle_hover = colors.subtle_fill_secondary;
        let accent = colors.accent_default;

        let next_open = !self.open;
        let on_toggle = Some(toggle);

        let chrome = if is_editable {
            textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                edit_focused,
                colors.clone(),
            )
        } else {
            control_chrome_layer(
                bg,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                use_elevation,
                false,
                is_dark,
                colors.clone(),
            )
        };

        let mut trigger = div()
            .id(ElementId::Name(format!("{id_str}-trigger").into()))
            .relative()
            .h(px(32.0))
            .min_w(px(if is_editable { 180.0 } else { 80.0 }))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(14.0))
            .text_color(fg)
            .child(chrome)
            .child(anchor_bounds_tracker(key));

        if let Some(w) = self.width {
            trigger = trigger.w(px(w));
        }

        let name = self
            .accessible_name
            .or_else(|| self.header.clone())
            .unwrap_or_else(|| self.placeholder.clone());
        trigger = trigger
            .role(gpui::Role::ComboBox)
            .aria_label(name.clone())
            .aria_expanded(self.open);
        if !is_placeholder {
            trigger = trigger.aria_value(display.clone());
        }
        if !self.enabled {
            trigger = trigger.a11y_synthetic_children(|tree| tree.parent_node().set_disabled());
        } else if let Some(toggle) = &on_toggle {
            let expand = toggle.clone();
            let collapse = toggle.clone();
            trigger = trigger
                .on_a11y_action(gpui::AccessibleAction::Expand, move |_, w, cx| {
                    if !self.open {
                        expand(true, w, cx)
                    }
                })
                .on_a11y_action(gpui::AccessibleAction::Collapse, move |_, w, cx| {
                    if self.open {
                        collapse(false, w, cx)
                    }
                });
        }
        if let Some(ref edit_state) = self.editable_state {
            let nav_key = nav.clone();
            let mut editor = crate::TextBox::new(
                ElementId::Name(format!("{id_str}-editor").into()),
                edit_state.clone(),
            )
            .accessible_name(name)
            .placeholder(self.placeholder.clone());
            if let Some(color) = self.placeholder_color {
                editor = editor.placeholder_foreground(color);
            }
            if let Some(style) = self.editor_style {
                editor = style(editor);
            }
            let editor_zone = div().min_w_0().flex_1().child(
                editor
                    .embedded()
                    .full_width()
                    .enabled(self.enabled)
                    .blur_guard(move |pt, cx| {
                        FluentAnimator::anchor_bounds(key, cx).is_some_and(|b| b.contains(&pt))
                            || (self.open
                                && FluentAnimator::anchor_bounds(popup_key, cx)
                                    .is_some_and(|b| b.contains(&pt)))
                    })
                    .key_intercept(move |ev, w, cx| {
                        let consumed = nav_key.key_down(ev, w, cx);
                        if consumed {
                            cx.stop_propagation();
                        }
                        consumed
                    }),
            );

            let on_toggle_btn = on_toggle.clone();
            let mut chevron_btn = div()
                .id(ElementId::Name(format!("{id_str}-drop").into()))
                .w(px(30.0))
                .h(px(24.0))
                .mr(px(4.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    div()
                        .relative()
                        .child(crate::controls::animated_icon::down_icon(
                            bounce_y, chevron_fg, 12.0,
                        )),
                );

            if self.enabled {
                chevron_btn = chevron_btn
                    .hover(move |s| s.bg(subtle_hover))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(key, true, w, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    });
                if let Some(cb) = on_toggle_btn {
                    chevron_btn = chevron_btn.on_click(move |_, w, cx| cb(next_open, w, cx));
                }
            }

            trigger = trigger.child(editor_zone).child(chevron_btn);
            if self.enabled {
                trigger =
                    trigger.on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx));
            }
        } else {
            trigger = trigger
                .pl(px(12.0))
                .pr(px(14.0))
                .gap(px(12.0))
                .child(
                    if let (Some(i), Some(template)) = (self.selected, &self.selection_template) {
                        template(i, &display)
                    } else {
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_color(if is_placeholder {
                                self.placeholder_color.unwrap_or(fg)
                            } else {
                                fg
                            })
                            .child(display)
                            .into_any_element()
                    },
                )
                .child(
                    div()
                        .relative()
                        .w(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(crate::controls::animated_icon::down_icon(
                            bounce_y, chevron_fg, 12.0,
                        )),
                );

            if self.enabled {
                let on_toggle_click = on_toggle.clone();
                let nav_key = nav.clone();
                trigger = click_target_with_focus(trigger, key, Some(focus), window, cx)
                    .on_key_down(move |ev, w, cx| {
                        if nav_key.key_down(ev, w, cx) {
                            cx.stop_propagation();
                        }
                    });
                if let Some(cb) = on_toggle_click {
                    trigger = trigger.on_click(move |event, w, cx| {
                        // Keyboard activation was already handled on key down.
                        // Replaying the synthesized click on key up reopens a
                        // just-committed dropdown after a controlled rerender.
                        if !matches!(event, gpui::ClickEvent::Keyboard(_)) {
                            cb(next_open, w, cx);
                        }
                    });
                }
            }
        }

        let root = div().id(self.id).relative().flex().flex_col().gap(px(4.));
        let header = self.header_element.or_else(|| {
            self.header.map(|h| {
                div()
                    .text_size(px(13.0))
                    .text_color(colors.text_primary)
                    .child(h)
                    .into_any_element()
            })
        });
        let mut anchor_wrap = div().relative().child(trigger);
        let direction = self.selected.zip(old).map(|(next, old)| next.cmp(&old));
        if let Some(publish) = &template {
            publish.set(ComboBoxTemplateSettings {
                drop_down_closed_height: 32.,
                drop_down_content_min_width: self.width.unwrap_or_else(|| {
                    FluentAnimator::anchor_bounds(key, cx).map_or(0., |b| b.size.width.into())
                }),
                selected_item_direction: direction,
                ..Default::default()
            });
        }

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let item_count = self.items.len();
                let max_chars = self
                    .items
                    .iter()
                    .map(|s| s.chars().count())
                    .max()
                    .unwrap_or(6);
                let anchor_w = f32::from(anchor.size.width).max(80.0);
                let est_w = (max_chars as f32 * 8.2 + 44.0).clamp(80.0, 280.0);
                let popup_w = self.width.unwrap_or(anchor_w).max(anchor_w).max(est_w);

                let (popup_x, popup_y, full_h, offset_from_center, scroll_y) =
                    if !is_editable && item_count > 0 && self.max_height.is_none() {
                        let cl = compute_combo_centered_layout(
                            self.selected,
                            item_count,
                            CB_ROW_H,
                            anchor,
                            popup_w,
                            viewport,
                        );
                        (cl.x, cl.y, cl.height, cl.offset_from_center, cl.scroll_y)
                    } else {
                        let raw_h = 2.0 * CB_CONTENT_MARGIN_Y + item_count as f32 * CB_ROW_H + 2.0;
                        let h = raw_h
                            .min(self.max_height.unwrap_or(CB_MAX_HEIGHT))
                            .min(f32::from(viewport.height) - 16.)
                            .max(40.0);
                        let pos = compute_popup_position(
                            anchor,
                            popup_w,
                            h,
                            PopupPlacement::BottomEdgeLeft,
                            viewport,
                        );
                        let off = if pos.final_placement.is_top() {
                            h * 0.5 - 16.0
                        } else {
                            -h * 0.5 + 16.0
                        };
                        (pos.x, pos.y, h, off, 0.0)
                    };

                if let Some(publish) = &template {
                    publish.set(ComboBoxTemplateSettings {
                        drop_down_opened_height: full_h,
                        drop_down_closed_height: anchor.size.height.into(),
                        drop_down_offset: popup_y - f32::from(anchor.top()),
                        drop_down_content_min_width: popup_w,
                        selected_item_direction: direction,
                    });
                }
                let scroll_handle = FluentAnimator::popup_scroll_handle(popup_key, cx);
                if reset_scroll || eased < 0.02 {
                    scroll_handle.set_offset(point(px(0.0), px(-scroll_y)));
                }
                let _ = FluentAnimator::step_scroll(popup_key, window, cx);
                if let Some(i) = preview.or(self.selected.filter(|_| reset_scroll)) {
                    let y = i as f32 * CB_ROW_H;
                    let cur = -f32::from(scroll_handle.offset().y);
                    let next = cur.clamp((y + CB_ROW_H + 10. - full_h).max(0.).min(y), y);
                    if (next - cur).abs() > 0.5 {
                        FluentAnimator::scroll_set_immediate(
                            popup_key,
                            None,
                            Some(next),
                            window,
                            cx,
                        );
                    }
                }

                let split = eval_popup_split_frame(
                    full_h,
                    f32::from(anchor.size.height).max(32.0),
                    offset_from_center,
                    eased,
                    false,
                    closing,
                );

                let selected = self.selected;
                let text_primary = colors.text_primary;
                let prefix_match_idx = if self.search && is_editable && !edit_text.trim().is_empty()
                {
                    let q = edit_text.trim().to_ascii_lowercase();
                    self.items
                        .iter()
                        .position(|it| it.to_ascii_lowercase().starts_with(&q))
                } else {
                    None
                };

                let mut items_wrap = div()
                    .w_full()
                    .min_h_full()
                    .py(px(CB_CONTENT_MARGIN_Y))
                    .px(px(5.0))
                    .flex()
                    .flex_col()
                    .on_scroll(move |ev: &ScrollEvent, window, cx| {
                        let (dx, dy, smooth) = scroll_event_delta(ev, false, true);
                        if FluentAnimator::scroll_wheel(
                            popup_key, dx, dy, smooth, false, true, window, cx,
                        ) {
                            cx.stop_propagation();
                        }
                    });

                for (i, item) in self.items.into_iter().enumerate() {
                    let is_sel = selected == Some(i);
                    let is_match = !is_sel && preview.or(prefix_match_idx) == Some(i);
                    let nav = nav.clone();
                    let enabled = (self.item_enabled)(i) && !closing;
                    let template = self.template.as_ref().map(|f| f(i, &item));
                    let row_id = ElementId::Name(format!("{id_str}-opt-{i}").into());
                    let row_key = anim_key(&row_id);
                    let pressed = crate::controls::interaction::control_hover_press(row_key, cx).1;
                    let pill = crate::controls::list_view::step_selection_pill(
                        row_key, is_sel, pressed, 16., 10., window, cx,
                    );
                    let mut row = div()
                        .id(row_id)
                        .role(gpui::Role::ListBoxOption)
                        .aria_label(item.clone())
                        .aria_position_in_set(i)
                        .aria_selected(is_sel)
                        .h(px(CB_ROW_H - 4.0))
                        .my(px(2.0))
                        .pl(px(0.0))
                        .pr(px(11.0))
                        .rounded(px(3.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .bg(if is_sel || is_match {
                            subtle_hover
                        } else {
                            gpui::transparent_black()
                        })
                        .hover(move |s| s.bg(subtle_hover))
                        .child(
                            div()
                                .w(px(3.0))
                                .h(px(pill.extent))
                                .rounded_full()
                                .opacity(pill.opacity)
                                .bg(accent),
                        )
                        .child(template.unwrap_or_else(|| {
                            div()
                                .text_size(px(14.))
                                .text_color(text_primary)
                                .whitespace_nowrap()
                                .child(item)
                                .into_any_element()
                        }));
                    if enabled {
                        row = row
                            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                FluentAnimator::set_pressed(row_key, true, w, cx)
                            })
                            .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                                FluentAnimator::set_pressed(row_key, false, w, cx)
                            })
                            .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                                FluentAnimator::set_pressed(row_key, false, w, cx)
                            })
                            .on_click(move |_, w, cx| {
                                nav.pick(i, w, cx);
                                (nav.toggle)(false, w, cx);
                            });
                    } else {
                        row = row
                            .opacity(0.5)
                            .a11y_synthetic_children(|t| t.parent_node().set_disabled());
                    }
                    items_wrap = items_wrap.child(row);
                }

                let list_inner = div()
                    .id(ElementId::Name(format!("{id_str}-scroll").into()))
                    .track_scroll(&scroll_handle)
                    .w(px(popup_w))
                    .h(px((full_h - 2.0).max(1.0)))
                    .overflow_y_scroll()
                    .child(items_wrap);

                let raw_content_h = 2.0 * CB_CONTENT_MARGIN_Y + item_count as f32 * CB_ROW_H + 2.0;
                let needs_scrollbar = raw_content_h > full_h + 1.0;

                let mut list_container = div()
                    .relative()
                    .top(px(-split.visible_top))
                    .w_full()
                    .h(px((full_h - 2.0).max(1.0)))
                    .child(list_inner);

                if needs_scrollbar {
                    list_container = list_container.child(
                        scroll_bar(ElementId::Name(format!("{id_str}-vscroll").into()))
                            .horizontal(false)
                            .overlay(true)
                            .scroll_key(popup_key)
                            .scroll_handle(
                                scroll_handle.clone(),
                                raw_content_h - 2.0,
                                (full_h - 2.0).max(1.0),
                            ),
                    );
                }

                let mut popup_shell = div()
                    .id(ElementId::Name(format!("{id_str}-popup-shell").into()))
                    .occlude()
                    .w(px(popup_w))
                    .h(px(split.visible_h.max(1.0)))
                    .opacity(split.opacity)
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .bg(colors.flyout_background)
                    .border_1()
                    .border_color(colors.flyout_border)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(list_container)
                    .child(anchor_bounds_tracker(popup_key));

                if let Some(on_dismiss) = on_toggle {
                    popup_shell = popup_shell.on_mouse_down_out(move |_, w, cx| {
                        on_dismiss(false, w, cx);
                    });
                }

                if self.overlay {
                    anchor_wrap = anchor_wrap.child(
                        crate::controls::interaction::light_dismiss_overlay(window, 9),
                    );
                }
                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(popup_shell),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }

        let field = root
            .child(anchor_wrap)
            .children(self.description.map(|desc| {
                div()
                    .text_size(px(12.))
                    .text_color(colors.text_secondary)
                    .child(desc)
            }));
        self.header_placement.wrap(header, field, 4.)
    }
}

/// Dimensions are logical pixels. The selection direction compares indices
/// in the current and preceding rendered frame.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct ComboBoxTemplateSettings {
    pub drop_down_opened_height: f32,
    pub drop_down_closed_height: f32,
    pub drop_down_offset: f32,
    pub drop_down_content_min_width: f32,
    pub selected_item_direction: Option<std::cmp::Ordering>,
}
pub fn combo_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ComboBox {
    ComboBox::new(id, items)
}
