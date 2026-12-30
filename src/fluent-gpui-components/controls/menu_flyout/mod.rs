mod checks;
pub use checks::{MenuCheckChanged, MenuCheckState};
mod popup;
use crate::controls::callbacks::{UiAction, UiEvent};
pub use popup::{AnchoredMenuFlyout, MenuFlyoutHandle};
use std::rc::Rc;

use gpui::{
    App, Corners, Edges, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, eval_popup_menu_frame_directed, inner_border_surface_layer,
    step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::ActiveFluentTheme;

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

// Exact WinUI 3 MenuFlyout & MenuBar metrics ported from
// `vendor/fluxent/include/fluxent/flux_menu.h` and `flux_control_draw.h`.
const MENU_PRESENTER_PAD_TOP: f32 = 2.0;
const MENU_PRESENTER_PAD_BOTTOM: f32 = 2.0;
const MENU_PRESENTER_CORNER: f32 = 8.0;
const MENU_PRESENTER_BORDER: f32 = 1.0;

const MENU_ITEM_PAD_LEFT: f32 = 11.0;
const MENU_ITEM_PAD_RIGHT: f32 = 11.0;
const MENU_ITEM_PAD_TOP: f32 = 4.0;
const MENU_ITEM_PAD_BOTTOM: f32 = 5.0;
const MENU_ITEM_MARGIN_H: f32 = 4.0;
const MENU_ITEM_MARGIN_V: f32 = 2.0;
const MENU_ITEM_CORNER: f32 = 4.0;
const MENU_ITEM_ICON_SIZE: f32 = 16.0;
const MENU_ITEM_ICON_GAP: f32 = 12.0;
const MENU_ITEM_CHECK_WIDTH: f32 = 28.0;
const MENU_ITEM_CHECK_GLYPH_SIZE: f32 = 12.0;
const MENU_ITEM_ACCEL_GAP: f32 = 24.0;
const MENU_ITEM_ACCEL_FONT_SIZE: f32 = 12.0;
const MENU_SEP_HEIGHT: f32 = 1.0;
const MENU_SEP_PAD_TOP: f32 = 1.0;
const MENU_SEP_PAD_BOTTOM: f32 = 1.0;
const MENU_ITEM_FONT_SIZE: f32 = 14.0;
const MENU_ITEM_LINE_H: f32 = 19.0;
const MENU_THEME_MIN_HEIGHT: f32 = 32.0;
const MENU_MIN_WIDTH: f32 = 96.0;

/// Entry in a `MenuFlyout` or `MenuBar` dropdown.
#[derive(Clone, Debug)]
pub enum MenuFlyoutEntry {
    Item {
        label: SharedString,
        icon: Option<SharedString>,
        shortcut: Option<SharedString>,
        checked: Option<bool>,
        radio: bool,
        command: Option<Rc<crate::FluentCommand>>,
        children: Vec<MenuFlyoutEntry>,
        group: Option<SharedString>,
        disabled: bool,
    },
    Separator,
}

/// A split row invokes its primary command from the label or Enter. The
/// chevron and Right Arrow independently navigate into the submenu.
pub struct SplitMenuFlyoutItem {
    command: crate::FluentCommand,
    items: Vec<MenuFlyoutEntry>,
}
impl SplitMenuFlyoutItem {
    pub fn new(command: crate::FluentCommand, items: Vec<MenuFlyoutEntry>) -> Self {
        Self { command, items }
    }
    pub fn items(&self) -> &[MenuFlyoutEntry] {
        &self.items
    }
}
impl From<SplitMenuFlyoutItem> for MenuFlyoutEntry {
    fn from(item: SplitMenuFlyoutItem) -> Self {
        let mut entry = MenuFlyoutEntry::command(item.command);
        if let MenuFlyoutEntry::Item { children, .. } = &mut entry {
            *children = item.items
        }
        entry
    }
}
impl MenuFlyoutEntry {
    pub fn split(command: crate::FluentCommand, items: Vec<Self>) -> Self {
        SplitMenuFlyoutItem::new(command, items).into()
    }
    pub fn is_split(&self) -> bool {
        matches!(self,Self::Item{command:Some(_),children,..} if !children.is_empty())
    }
    pub fn template_settings(&self, w: &Window) -> crate::AcceleratorTemplateSettings {
        let value = match self {
            Self::Item { shortcut, .. } => shortcut.as_deref(),
            Self::Separator => None,
        };
        crate::AcceleratorTemplateSettings::measure(value, MENU_ITEM_ACCEL_FONT_SIZE, w)
    }
    pub fn command(command: crate::FluentCommand) -> Self {
        Self::Item {
            label: command.label.clone(),
            icon: command.icon.clone(),
            shortcut: command
                .accelerator
                .as_ref()
                .map(|k| SharedString::from(k.display(gpui::OperatingSystem::Windows).to_string())),
            checked: None,
            radio: false,
            disabled: false,
            command: Some(Rc::new(command)),
            children: vec![],
            group: None,
        }
    }
    pub(crate) fn resolve_enabled(&mut self, cx: &App) {
        if let Self::Item {
            command: Some(c),
            disabled,
            ..
        } = self
        {
            *disabled |= !c.can_execute(cx)
        }
    }
    pub fn invoke(&self, w: &mut Window, cx: &mut App) -> bool {
        match self {
            Self::Item {
                disabled: false,
                command,
                ..
            } => command.as_ref().is_none_or(|c| c.execute(w, cx)),
            _ => false,
        }
    }
    pub fn submenu(label: impl Into<SharedString>, children: Vec<Self>) -> Self {
        let mut item = Self::item(label);
        if let Self::Item {
            children: items, ..
        } = &mut item
        {
            *items = children;
        }
        item
    }
    pub fn icon(mut self, symbol: impl Into<SharedString>) -> Self {
        if let Self::Item { icon, .. } = &mut self {
            *icon = Some(symbol.into());
        }
        self
    }
    pub fn group_name(mut self, name: impl Into<SharedString>) -> Self {
        if let Self::Item {
            group, radio: true, ..
        } = &mut self
        {
            *group = Some(name.into());
        }
        self
    }
    pub fn items(&self) -> &[Self] {
        match self {
            Self::Item { children, .. } => children,
            Self::Separator => &[],
        }
    }
    pub fn item(label: impl Into<SharedString>) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: None,
            radio: false,
            disabled: false,
            command: None,
            children: vec![],
            group: None,
        }
    }

    pub fn with_icon(label: impl Into<SharedString>, icon: impl Into<SharedString>) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: Some(icon.into()),
            shortcut: None,
            checked: None,
            radio: false,
            disabled: false,
            command: None,
            children: vec![],
            group: None,
        }
    }

    pub fn with_shortcut(
        label: impl Into<SharedString>,
        icon: Option<&str>,
        shortcut: impl Into<SharedString>,
    ) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: icon.map(SharedString::from),
            shortcut: Some(shortcut.into()),
            checked: None,
            radio: false,
            disabled: false,
            command: None,
            children: vec![],
            group: None,
        }
    }

    pub fn toggle(label: impl Into<SharedString>, checked: bool) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: Some(checked),
            radio: false,
            disabled: false,
            command: None,
            children: vec![],
            group: None,
        }
    }

    pub fn radio(label: impl Into<SharedString>, checked: bool) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: Some(checked),
            radio: true,
            disabled: false,
            command: None,
            children: vec![],
            group: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        if let MenuFlyoutEntry::Item {
            disabled: ref mut d,
            ..
        } = self
        {
            *d = disabled;
        }
        self
    }

    fn is_enabled_item(&self) -> bool {
        matches!(
            self,
            MenuFlyoutEntry::Item {
                disabled: false,
                ..
            }
        )
    }
}

pub(crate) fn find_next_enabled(
    entries: &[MenuFlyoutEntry],
    from: Option<usize>,
    dir: isize,
) -> Option<usize> {
    let n = entries.len();
    if n == 0 {
        return None;
    }
    let mut idx = match from {
        Some(i) => i as isize,
        None => {
            if dir > 0 {
                -1
            } else {
                n as isize
            }
        }
    };
    for _ in 0..n {
        idx += dir;
        if idx < 0 {
            idx = n as isize - 1;
        } else if idx >= n as isize {
            idx = 0;
        }
        if entries[idx as usize].is_enabled_item() {
            return Some(idx as usize);
        }
    }
    None
}

pub(crate) fn first_enabled(entries: &[MenuFlyoutEntry]) -> Option<usize> {
    entries.iter().position(|e| e.is_enabled_item())
}

pub(crate) fn last_enabled(entries: &[MenuFlyoutEntry]) -> Option<usize> {
    entries.iter().rposition(|e| e.is_enabled_item())
}

/// WinUI 3 `MenuFlyout` surface ported 1-to-1 from `vendor/fluxent/src/popup/flux_menu_flyout*.c`.
#[derive(IntoElement)]
pub struct MenuFlyout {
    shadow: bool,
    backdrop: Option<crate::SystemBackdrop>,
    id: ElementId,
    entries: Vec<MenuFlyoutEntry>,
    width: Option<f32>,
    upward: bool,
    progress_override: Option<f32>,
    keyboard_index: Option<usize>,
    keyboard_focus: bool,
    parent: Option<usize>,
    checks: Option<MenuCheckState>,
    checked_changed: Option<UiEvent<MenuCheckChanged>>,
    on_select: Option<IndexCallback>,
    select_path: Option<UiEvent<Vec<usize>>>,
    dismiss: Option<UiAction>,
    background: Option<gpui::Hsla>,
    corner_radius: f32,
}

impl MenuFlyout {
    pub fn new(id: impl Into<ElementId>, entries: Vec<MenuFlyoutEntry>) -> Self {
        Self {
            shadow: true,
            backdrop: None,
            id: id.into(),
            entries,
            width: None,
            upward: false,
            progress_override: None,
            keyboard_index: None,
            keyboard_focus: false,
            parent: None,
            checks: None,
            checked_changed: None,
            on_select: None,
            select_path: None,
            dismiss: None,
            background: None,
            corner_radius: MENU_PRESENTER_CORNER,
        }
    }

    /// Estimate width following `flux_menu_flyout_layout.c::menu_measure_standard`.
    pub fn measured_width(entries: &[MenuFlyoutEntry]) -> f32 {
        let mut has_icons = false;
        let mut has_toggles = false;
        let mut has_accels = false;
        let mut max_label_w: f32 = 0.0;
        let mut max_accel_w: f32 = 0.0;

        for e in entries {
            if let MenuFlyoutEntry::Item {
                label,
                icon,
                shortcut,
                checked,
                ..
            } = e
            {
                if icon.is_some() {
                    has_icons = true;
                }
                if checked.is_some() {
                    has_toggles = true;
                }
                if let Some(sc) = shortcut {
                    has_accels = true;
                    max_accel_w = max_accel_w.max(sc.chars().count() as f32 * 6.8);
                }
                max_label_w = max_label_w.max(label.chars().count() as f32 * 7.8);
            }
        }

        let toggle_band = if has_toggles {
            MENU_ITEM_CHECK_WIDTH
        } else {
            0.0
        };
        let icon_band = if has_icons {
            MENU_ITEM_ICON_SIZE + MENU_ITEM_ICON_GAP
        } else {
            0.0
        };
        let trailing = if has_accels {
            MENU_ITEM_ACCEL_GAP + max_accel_w
        } else {
            0.0
        };

        let item_inner_w = MENU_ITEM_PAD_LEFT
            + toggle_band
            + icon_band
            + max_label_w
            + trailing
            + MENU_ITEM_PAD_RIGHT;
        let total_w = item_inner_w + 2.0 * MENU_ITEM_MARGIN_H + 2.0 * MENU_PRESENTER_BORDER;
        total_w.ceil().max(MENU_MIN_WIDTH)
    }

    /// Estimate presenter height following `flux_menu_flyout_layout.c::menu_measure_standard`.
    pub fn estimated_height(entries: &[MenuFlyoutEntry]) -> f32 {
        let item_slot_h = MENU_ITEM_PAD_TOP
            + MENU_ITEM_LINE_H.max(MENU_ITEM_ICON_SIZE)
            + MENU_ITEM_PAD_BOTTOM
            + 2.0 * MENU_ITEM_MARGIN_V;
        let sep_slot_h = MENU_SEP_PAD_TOP + MENU_SEP_HEIGHT + MENU_SEP_PAD_BOTTOM;
        let rows_h: f32 = entries
            .iter()
            .map(|e| match e {
                MenuFlyoutEntry::Separator => sep_slot_h,
                MenuFlyoutEntry::Item { .. } => item_slot_h,
            })
            .sum();
        let h = MENU_PRESENTER_PAD_TOP
            + rows_h
            + MENU_PRESENTER_PAD_BOTTOM
            + 2.0 * MENU_PRESENTER_BORDER;
        h.max(MENU_THEME_MIN_HEIGHT)
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn upward(mut self, upward: bool) -> Self {
        self.upward = upward;
        self
    }

    pub fn progress(mut self, eased: f32) -> Self {
        self.progress_override = Some(eased);
        self
    }

    pub fn check_state(mut self, state: MenuCheckState) -> Self {
        self.checks = Some(state);
        self
    }
    pub fn on_checked_changed(
        mut self,
        f: impl Fn(MenuCheckChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.checked_changed = Some(Rc::new(f));
        self
    }
    pub(crate) fn in_menu_bar(
        mut self,
        group: usize,
        keyboard: bool,
        state: MenuCheckState,
        changed: Option<UiEvent<MenuCheckChanged>>,
    ) -> Self {
        self.parent = Some(group);
        self.keyboard_focus = keyboard;
        self.checks = Some(state);
        self.checked_changed = changed;
        self
    }
    pub fn on_select_path(
        mut self,
        f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.select_path = Some(Rc::new(f));
        self
    }
    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.dismiss = Some(Rc::new(f));
        self
    }
    pub fn background(mut self, color: gpui::Hsla) -> Self {
        self.background = Some(color);
        self
    }
    pub fn is_default_shadow_enabled(mut self, v: bool) -> Self {
        self.shadow = v;
        self
    }
    pub fn system_backdrop(mut self, v: impl Into<crate::SystemBackdrop>) -> Self {
        self.backdrop = Some(v.into());
        self
    }
    pub fn template_settings(&self, w: &Window) -> crate::AcceleratorTemplateSettings {
        crate::AcceleratorTemplateSettings {
            keyboard_accelerator_text_min_width: self
                .entries
                .iter()
                .map(|item| {
                    item.template_settings(w)
                        .keyboard_accelerator_text_min_width
                })
                .fold(0., f32::max),
        }
    }
    pub fn corner_radius(mut self, r: f32) -> Self {
        self.corner_radius = r.max(0.);
        self
    }
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

#[derive(Default)]
struct MenuState {
    mounted: bool,
    keyboard: Option<bool>,
    path: Vec<usize>,
    highlight: Option<usize>,
    checks: MenuCheckState,
}
impl RenderOnce for MenuFlyout {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let state = window.use_keyed_state(("menu-nav", key), cx, |_, _| MenuState::default());
        let focus = window
            .use_keyed_state(("menu-fh", key), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let checks = self.checks.unwrap_or_else(|| state.read(cx).checks.clone());
        if self.parent.is_none() {
            checks.sync([(vec![], self.entries.as_slice())]);
        }
        let mounted = state.read(cx).mounted;
        if !mounted {
            state.update(cx, |s, _| s.mounted = true);
            window.focus(&focus, cx);
        }
        let path = state.read(cx).path.clone();
        let mut shown = self.entries.as_slice();
        for &idx in &path {
            if let Some(item) = shown.get(idx).filter(|i| !i.items().is_empty()) {
                shown = item.items();
            } else {
                state.update(cx, |s, _| *s = MenuState::default());
                window.refresh();
                return div().into_any_element();
            }
        }
        let nested = !path.is_empty();
        let mut entries = shown.to_vec();
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.resolve_enabled(cx);
            if let MenuFlyoutEntry::Item {
                checked: Some(checked),
                ..
            } = entry
            {
                let at = self
                    .parent
                    .into_iter()
                    .chain(path.iter().copied())
                    .chain([i])
                    .collect::<Vec<_>>();
                if let Some(current) = checks.checked(&at) {
                    *checked = current;
                }
            }
        }
        if !mounted && self.keyboard_focus {
            state.update(cx, |s, _| s.highlight = first_enabled(&entries));
        }
        if nested {
            entries.insert(0, MenuFlyoutEntry::with_icon("Back", "Back"));
        }
        self.entries = entries;
        let keyboard = state.read(cx).highlight;
        self.keyboard_index = keyboard.or(self.keyboard_index);
        self.keyboard_focus =
            state.read(cx).keyboard.unwrap_or(self.keyboard_focus) && focus.is_focused(window);
        let menu = Rc::new(self.entries.clone());
        let dispatch = menu.clone();
        let target = state.clone();
        let choose: super::callbacks::UiPair<usize, bool> = Rc::new(move |i, expand, w, cx| {
            if nested && i == 0 {
                target.update(cx, |m, _| {
                    m.highlight = m.path.pop().map(|i| i + usize::from(!m.path.is_empty()));
                });
                w.refresh();
                return;
            }
            let Some(entry) = dispatch.get(i).filter(|e| e.is_enabled_item()) else {
                return;
            };
            let mut selected = path.clone();
            selected.push(i - usize::from(nested));
            if !entry.items().is_empty() && (expand || !entry.is_split()) {
                let mut children = entry.items().to_vec();
                for child in &mut children {
                    child.resolve_enabled(cx);
                }
                target.update(cx, |m, _| {
                    m.path = selected;
                    m.highlight = first_enabled(&children).map(|i| i + 1);
                });
                w.refresh();
                return;
            }
            if !entry.invoke(w, cx) {
                return;
            }
            if let Some(change) = checks.choose(
                self.parent
                    .into_iter()
                    .chain(selected.iter().copied())
                    .collect(),
            ) {
                if let Some(cb) = &self.checked_changed {
                    cb(change, w, cx)
                }
                w.refresh();
            }
            if let Some(cb) = &self.select_path {
                cb(selected.clone(), w, cx);
            }
            if let Some(cb) = &self.on_select {
                cb(selected[0], w, cx)
            }
        });
        let key_select = choose.clone();
        let keys = state.clone();
        let navigate = move |ev: &gpui::KeyDownEvent, w: &mut Window, cx: &mut App| {
            let cur = keys.read(cx).highlight.or(self.keyboard_index);
            if matches!(
                ev.keystroke.key.as_str(),
                "left" | "right" | "home" | "end" | "up" | "down" | "enter" | "space" | "escape"
            ) {
                keys.update(cx, |s, _| s.keyboard = Some(true));
            }
            let next = match ev.keystroke.key.as_str() {
                "down" => find_next_enabled(&menu, cur, 1),
                "up" => find_next_enabled(&menu, cur, -1),
                "home" => first_enabled(&menu),
                "end" => last_enabled(&menu),
                "escape" | "left" if nested => {
                    key_select(0, false, w, cx);
                    cx.stop_propagation();
                    return;
                }
                "escape" if self.dismiss.is_some() => {
                    if let Some(cb) = &self.dismiss {
                        cb(w, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                "right"
                    if cur
                        .and_then(|i| menu.get(i))
                        .is_some_and(|e| !e.items().is_empty()) =>
                {
                    key_select(cur.unwrap(), true, w, cx);
                    cx.stop_propagation();
                    return;
                }
                "space" | "enter" => {
                    if let Some(i) = cur {
                        key_select(i, false, w, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                _ => return,
            };
            keys.update(cx, |s, _| s.highlight = next);
            cx.stop_propagation();
            w.refresh();
        };
        let eased = match self.progress_override {
            Some(p) => p,
            None => step_popup_open_progress(key, true, PopupAnimStyle::Menu, window, cx)
                .map(|(e, _)| e)
                .unwrap_or(1.0),
        };
        let full_w = self
            .width
            .unwrap_or_else(|| Self::measured_width(&self.entries));
        let full_h = Self::estimated_height(&self.entries);
        let reveal = eval_popup_menu_frame_directed(full_h, eased, self.upward);

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let text_tertiary = colors.text_tertiary;
        let text_disabled = colors.text_disabled;
        let focus_outer = colors.focus_stroke_outer;
        let focus_inner = colors.focus_stroke_inner;

        let has_icons = self
            .entries
            .iter()
            .any(|e| matches!(e, MenuFlyoutEntry::Item { icon: Some(_), .. }));
        let has_toggles = self.entries.iter().any(|e| {
            matches!(
                e,
                MenuFlyoutEntry::Item {
                    checked: Some(_),
                    ..
                }
            )
        });

        let item_inner_h =
            MENU_ITEM_PAD_TOP + MENU_ITEM_LINE_H.max(MENU_ITEM_ICON_SIZE) + MENU_ITEM_PAD_BOTTOM;

        let mut content = div()
            .relative()
            .top(px(reveal.content_offset_y))
            .w(px(full_w))
            .px(px(MENU_PRESENTER_BORDER))
            .pt(px(MENU_PRESENTER_BORDER + MENU_PRESENTER_PAD_TOP))
            .pb(px(MENU_PRESENTER_BORDER + MENU_PRESENTER_PAD_BOTTOM))
            .flex()
            .flex_col()
            .flex_shrink_0();

        for (i, entry) in self.entries.into_iter().enumerate() {
            match entry {
                MenuFlyoutEntry::Separator => {
                    content = content.child(
                        div()
                            .w_full()
                            .pt(px(MENU_SEP_PAD_TOP))
                            .pb(px(MENU_SEP_PAD_BOTTOM))
                            .child(
                                div()
                                    .w_full()
                                    .h(px(MENU_SEP_HEIGHT))
                                    .bg(colors.divider_stroke_default),
                            ),
                    );
                }
                MenuFlyoutEntry::Item {
                    label,
                    icon,
                    shortcut,
                    checked,
                    radio,
                    command,
                    children,
                    group: _,
                    disabled,
                } => {
                    let row_id = ElementId::Name(format!("{id_str}-mi-{i}").into());
                    let row_key = anim_key(&row_id);
                    let pressed = !disabled
                        && FluentAnimator::global(cx)
                            .controls
                            .get(&row_key)
                            .map(|c| c.pressed)
                            .unwrap_or(false);
                    let kb_active = !disabled && self.keyboard_index == Some(i);
                    let show_kb_ring = kb_active && self.keyboard_focus;

                    let fg = if disabled {
                        text_disabled
                    } else {
                        text_primary
                    };
                    let accel_fg = if disabled {
                        text_disabled
                    } else if pressed {
                        text_tertiary
                    } else {
                        text_secondary
                    };
                    let bg = if disabled {
                        gpui::transparent_black()
                    } else if pressed {
                        press_bg
                    } else if kb_active {
                        hover_bg
                    } else {
                        gpui::transparent_black()
                    };

                    let cb = choose.clone();
                    let mut row = div()
                        .id(row_id)
                        .relative()
                        .mx(px(MENU_ITEM_MARGIN_H))
                        .my(px(MENU_ITEM_MARGIN_V))
                        .h(px(item_inner_h))
                        .pl(px(MENU_ITEM_PAD_LEFT))
                        .pr(px(MENU_ITEM_PAD_RIGHT))
                        .rounded(px(MENU_ITEM_CORNER))
                        .bg(bg)
                        .flex()
                        .items_center()
                        .justify_between();

                    if !disabled {
                        let pointer = state.clone();
                        row = row
                            .hover(move |s| s.bg(hover_bg))
                            .on_hover(move |hovered, w, cx| {
                                if *hovered
                                    && pointer.read(cx).highlight.is_some()
                                    && !w.last_input_was_keyboard()
                                {
                                    pointer.update(cx, |s, _| {
                                        s.highlight = None;
                                        s.keyboard = Some(false);
                                    });
                                    w.refresh();
                                }
                            })
                            .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                                FluentAnimator::set_pressed(row_key, true, w, cx);
                            })
                            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                                FluentAnimator::set_pressed(row_key, false, w, cx);
                            })
                            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                                FluentAnimator::set_pressed(row_key, false, w, cx);
                            });
                        row = row.on_click(move |_, w, cx| cb(i, false, w, cx));
                    }

                    // Keyboard-only focus ring (`menu_rec_focus_ring` in `flux_menu_flyout_render.c`)
                    if show_kb_ring {
                        row = row.child(crate::controls::interaction::focus_ring_overlay(
                            MENU_ITEM_CORNER,
                            0.,
                            focus_outer,
                            focus_inner,
                        ));
                    }

                    let mut left = div().flex().items_center();

                    if has_toggles {
                        let mut check_col = div()
                            .w(px(MENU_ITEM_CHECK_WIDTH))
                            .flex()
                            .items_center()
                            .justify_start()
                            .flex_shrink_0();
                        if checked == Some(true) {
                            if radio {
                                check_col = check_col.child(
                                    div()
                                        .w(px(16.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(div().size(px(5.0)).rounded(px(2.5)).bg(fg)),
                                );
                            } else {
                                check_col = check_col.child(
                                    div()
                                        .w(px(16.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            font_icon("CheckMark")
                                                .size(MENU_ITEM_CHECK_GLYPH_SIZE)
                                                .color(fg),
                                        ),
                                );
                            }
                        }
                        left = left.child(check_col);
                    }

                    if has_icons {
                        let mut icon_col = div()
                            .w(px(MENU_ITEM_ICON_SIZE + MENU_ITEM_ICON_GAP))
                            .flex()
                            .items_center()
                            .justify_start()
                            .flex_shrink_0();
                        if let Some(icon_name) = icon {
                            icon_col = icon_col.child(
                                div()
                                    .w(px(MENU_ITEM_ICON_SIZE))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        font_icon(icon_name).size(MENU_ITEM_ICON_SIZE).color(fg),
                                    ),
                            );
                        }
                        left = left.child(icon_col);
                    }

                    left = left.child(
                        div()
                            .text_size(px(MENU_ITEM_FONT_SIZE))
                            .text_color(fg)
                            .whitespace_nowrap()
                            .child(label),
                    );
                    row = row.child(left);

                    if command.is_some() && !children.is_empty() {
                        let open = choose.clone();
                        let id = ElementId::Name(format!("{id_str}-expand-{i}").into());
                        let mut expand = div()
                            .id(id.clone())
                            .w(px(34.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_l_1()
                            .border_color(colors.divider_stroke_default)
                            .role(gpui::Role::Button)
                            .aria_label("Open submenu")
                            .child(font_icon("ChevronRight").size(12.).color(fg));
                        if !disabled {
                            expand =
                                expand
                                    .hover(move |s| s.bg(hover_bg))
                                    .on_click(move |_, w, cx| {
                                        cx.stop_propagation();
                                        open(i, true, w, cx)
                                    });
                        }
                        row = row.pr_0().child(expand);
                    } else if !children.is_empty() {
                        row = row.child(font_icon("ChevronRight").size(12.).color(fg));
                    } else if let Some(sc) = shortcut {
                        row = row.child(
                            div()
                                .pl(px(MENU_ITEM_ACCEL_GAP))
                                .text_size(px(MENU_ITEM_ACCEL_FONT_SIZE))
                                .text_color(accel_fg)
                                .whitespace_nowrap()
                                .child(sc),
                        );
                    }
                    #[cfg(feature = "test-support")]
                    {
                        row = row.child(crate::anchor_bounds_tracker(row_key));
                    }
                    content = content.child(row);
                }
            }
        }

        let radius = px(self.corner_radius);
        let down = state.clone();
        let clear = |state: &gpui::Entity<MenuState>, w: &mut Window, cx: &mut App| {
            if state.read(cx).keyboard != Some(false) {
                state.update(cx, |s, _| s.keyboard = Some(false));
                w.refresh();
            }
        };
        let material = self.backdrop.map(|material| {
            crate::system_backdrop_element(("menu-material", key))
                .absolute()
                .inset_0()
                .corner_radius(self.corner_radius)
                .system_backdrop(material)
        });
        let background = self.background.unwrap_or(if material.is_some() {
            gpui::transparent_black()
        } else {
            colors.flyout_background
        });
        let mut shell = div()
            .id(self.id)
            .capture_any_mouse_down(move |_, w, cx| clear(&down, w, cx))
            .capture_any_mouse_up(move |_, w, cx| clear(&state, w, cx))
            .track_focus(&focus)
            .on_key_down(navigate)
            .occlude()
            .relative()
            .opacity(reveal.opacity)
            .w(px(full_w))
            .rounded(radius)
            .overflow_hidden()
            .children(material)
            .child(inner_border_surface_layer(
                background,
                colors.flyout_border,
                Corners::all(radius),
                Edges::all(true),
            ))
            .child(content);
        if self.shadow {
            shell = shell.shadow_lg()
        }
        if eased < 0.999 {
            shell = shell.h(px(reveal.visible_h.max(1.0)));
        }
        shell.into_any_element()
    }
}

pub fn menu_flyout(id: impl Into<ElementId>, entries: Vec<MenuFlyoutEntry>) -> MenuFlyout {
    MenuFlyout::new(id, entries)
}
