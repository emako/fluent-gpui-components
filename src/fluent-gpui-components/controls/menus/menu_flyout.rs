use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Corners, Edges, ElementId, FocusHandle, Global, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_popup_position,
    eval_popup_menu_frame_directed, inner_border_surface_layer, step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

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

const MENU_BAR_HEIGHT: f32 = 40.0;
const MENU_BAR_ITEM_PAD_H: f32 = 10.0;
const MENU_BAR_ITEM_MARGIN: f32 = 4.0;
const MENU_BAR_ITEM_H: f32 = MENU_BAR_HEIGHT - 2.0 * MENU_BAR_ITEM_MARGIN;
const MENU_BAR_ITEM_FONT: f32 = 14.0;

/// Entry in a `MenuFlyout` or `MenuBar` dropdown.
#[derive(Clone, Debug)]
pub enum MenuFlyoutEntry {
    Item {
        label: SharedString,
        icon: Option<SharedString>,
        shortcut: Option<SharedString>,
        checked: Option<bool>,
        radio: bool,
        disabled: bool,
    },
    Separator,
}

impl MenuFlyoutEntry {
    pub fn item(label: impl Into<SharedString>) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: None,
            radio: false,
            disabled: false,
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

#[derive(Default)]
struct MenuFlyoutKeyState {
    keyboard_index: Option<usize>,
    keyboard_focus: bool,
    focus_handle: Option<FocusHandle>,
}

#[derive(Default)]
struct MenuBarStore {
    open_groups: HashMap<u64, Option<usize>>,
    flyouts: HashMap<u64, MenuFlyoutKeyState>,
}

impl Global for MenuBarStore {}

impl MenuBarStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn open_group(key: u64, cx: &App) -> Option<usize> {
        cx.try_global::<Self>()
            .and_then(|s| s.open_groups.get(&key).copied().flatten())
    }

    fn set_open_group(key: u64, open: Option<usize>, cx: &mut App) {
        Self::ensure(cx).open_groups.insert(key, open);
    }
}

fn find_next_enabled(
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

fn first_enabled(entries: &[MenuFlyoutEntry]) -> Option<usize> {
    entries.iter().position(|e| e.is_enabled_item())
}

fn last_enabled(entries: &[MenuFlyoutEntry]) -> Option<usize> {
    entries.iter().rposition(|e| e.is_enabled_item())
}

/// WinUI 3 `MenuFlyout` surface ported 1-to-1 from `vendor/fluxent/src/popup/flux_menu_flyout*.c`.
#[derive(IntoElement)]
pub struct MenuFlyout {
    id: ElementId,
    entries: Vec<MenuFlyoutEntry>,
    width: Option<f32>,
    upward: bool,
    progress_override: Option<f32>,
    keyboard_index: Option<usize>,
    keyboard_focus: bool,
    parent_bar_key: Option<u64>,
    on_select: Option<IndexCallback>,
}

impl MenuFlyout {
    pub fn new(id: impl Into<ElementId>, entries: Vec<MenuFlyoutEntry>) -> Self {
        Self {
            id: id.into(),
            entries,
            width: None,
            upward: false,
            progress_override: None,
            keyboard_index: None,
            keyboard_focus: false,
            parent_bar_key: None,
            on_select: None,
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

    fn keyboard_highlight(
        mut self,
        index: Option<usize>,
        show_focus: bool,
        bar_key: Option<u64>,
    ) -> Self {
        self.keyboard_index = index;
        self.keyboard_focus = show_focus;
        self.parent_bar_key = bar_key;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MenuFlyout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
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
        let on_select = self.on_select;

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

                    let cb = on_select.clone();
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
                        let parent_bar_key = self.parent_bar_key;
                        row = row
                            .hover(move |s| s.bg(hover_bg))
                            .on_hover(move |hovered, w, cx| {
                                if *hovered {
                                    if let Some(bk) = parent_bar_key {
                                        let store = MenuBarStore::ensure(cx);
                                        if let Some(st) = store.flyouts.get_mut(&bk) {
                                            if st.keyboard_focus || st.keyboard_index.is_some() {
                                                st.keyboard_focus = false;
                                                st.keyboard_index = None;
                                                w.refresh();
                                            }
                                        }
                                    }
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
                        if let Some(cb) = cb {
                            row = row.on_click(move |_, w, cx| cb(i, w, cx));
                        }
                    }

                    // Keyboard-only focus ring (`menu_rec_focus_ring` in `flux_menu_flyout_render.c`)
                    if show_kb_ring {
                        row = row.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(MENU_ITEM_CORNER))
                                .border_2()
                                .border_color(focus_outer)
                                .child(
                                    div()
                                        .size_full()
                                        .rounded(px((MENU_ITEM_CORNER - 2.0).max(0.0)))
                                        .border_1()
                                        .border_color(focus_inner),
                                ),
                        );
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

                    if let Some(sc) = shortcut {
                        row = row.child(
                            div()
                                .pl(px(MENU_ITEM_ACCEL_GAP))
                                .text_size(px(MENU_ITEM_ACCEL_FONT_SIZE))
                                .text_color(accel_fg)
                                .whitespace_nowrap()
                                .child(sc),
                        );
                    }
                    content = content.child(row);
                }
            }
        }

        let radius = px(MENU_PRESENTER_CORNER);
        let mut shell = div()
            .id(self.id)
            .relative()
            .opacity(reveal.opacity)
            .w(px(full_w))
            .rounded(radius)
            .shadow_lg()
            .overflow_hidden()
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.flyout_border,
                Corners::all(radius),
                Edges::all(true),
            ))
            .child(content);
        if eased < 0.999 {
            shell = shell.h(px(reveal.visible_h.max(1.0)));
        }
        shell
    }
}

pub fn menu_flyout(id: impl Into<ElementId>, entries: Vec<MenuFlyoutEntry>) -> MenuFlyout {
    MenuFlyout::new(id, entries)
}

/// Top-level `MenuBar` menu descriptor.
#[derive(Clone, Debug)]
pub struct MenuBarGroup {
    pub title: SharedString,
    pub items: Vec<MenuFlyoutEntry>,
}

/// WinUI 3 `MenuBar` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_menu_bar.c`
/// and `flux_adv_record.c::flux_rec_menuitem`.
///
/// Supports hover-switching across top-level menus when open, keyboard navigation
/// (`Up`/`Down`/`Left`/`Right`/`Home`/`End`/`Enter`/`Space`/`Escape`), and both
/// controlled (`open_group` + `on_toggle_group`) and uncontrolled open state.
#[derive(IntoElement)]
pub struct MenuBar {
    id: ElementId,
    groups: Vec<MenuBarGroup>,
    open_group: Option<Option<usize>>,
    on_toggle_group: Option<Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>>,
    on_select: Option<Rc<dyn Fn(usize, usize, &mut Window, &mut App)>>,
}

impl MenuBar {
    pub fn new(id: impl Into<ElementId>, groups: Vec<MenuBarGroup>) -> Self {
        Self {
            id: id.into(),
            groups,
            open_group: None,
            on_toggle_group: None,
            on_select: None,
        }
    }

    pub fn open_group(mut self, open: Option<usize>) -> Self {
        self.open_group = Some(open);
        self
    }

    pub fn on_toggle_group(
        mut self,
        f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_group = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MenuBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let bar_key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let open_bg = colors.subtle_fill_tertiary;
        let text_primary = colors.text_primary;
        let group_count = self.groups.len();

        let controlled = self.open_group.is_some();
        let open_group = match self.open_group {
            Some(v) => v,
            None => MenuBarStore::open_group(bar_key, cx),
        };
        let on_toggle = self.on_toggle_group;
        let on_select = self.on_select;

        let set_open = move |next: Option<usize>, w: &mut Window, cx: &mut App| {
            if !controlled {
                MenuBarStore::set_open_group(bar_key, next, cx);
                w.refresh();
            }
            if let Some(ref cb) = on_toggle {
                cb(next, w, cx);
            }
        };
        let set_open = Rc::new(set_open);

        let mut bar = div()
            .h(px(MENU_BAR_HEIGHT))
            .px(px(MENU_BAR_ITEM_MARGIN))
            .flex()
            .items_center()
            .gap(px(2.0 * MENU_BAR_ITEM_MARGIN));

        let mut open_flyout: Option<(usize, u64, f32, f32, f32, Vec<MenuFlyoutEntry>, ElementId)> =
            None;

        for (gi, group) in self.groups.into_iter().enumerate() {
            let is_open = open_group == Some(gi);
            let btn_id = ElementId::Name(format!("{id_str}-mb-{gi}").into());
            let btn_key = anim_key(&btn_id);
            let mf_id = ElementId::Name(format!("{id_str}-mf-{gi}").into());
            let mf_key = anim_key(&mf_id);

            let pressed = FluentAnimator::global(cx)
                .controls
                .get(&btn_key)
                .map(|c| c.pressed)
                .unwrap_or(false);
            let popup_anim =
                step_popup_open_progress(mf_key, is_open, PopupAnimStyle::Menu, window, cx);

            let set_click = set_open.clone();
            let set_hover = set_open.clone();
            let any_open = open_group.is_some();
            let next_click = if is_open { None } else { Some(gi) };

            let inner_bg = if pressed || is_open {
                open_bg
            } else {
                gpui::transparent_black()
            };

            let mut btn = div()
                .id(btn_id)
                .relative()
                .h(px(MENU_BAR_ITEM_H))
                .p(px(1.0))
                .flex()
                .items_center()
                .child(anchor_bounds_tracker(btn_key))
                .child(
                    div()
                        .h_full()
                        .px(px(MENU_BAR_ITEM_PAD_H - 1.0))
                        .rounded(px(metrics::CORNER_RADIUS))
                        .bg(inner_bg)
                        .when(!is_open && !pressed, |d| d.hover(move |s| s.bg(hover_bg)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(MENU_BAR_ITEM_FONT))
                        .text_color(text_primary)
                        .whitespace_nowrap()
                        .child(group.title),
                )
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(btn_key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(btn_key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(btn_key, false, w, cx);
                })
                .on_click(move |_, w, cx| {
                    let store = MenuBarStore::ensure(cx);
                    let st = store.flyouts.entry(bar_key).or_default();
                    st.keyboard_index = None;
                    st.keyboard_focus = false;
                    set_click(next_click, w, cx);
                });

            // Hover-switching between top-level menus when any menu is open (`flux_menu_bar.c:59-64`)
            if any_open && !is_open {
                btn = btn.on_hover(move |hovered, w, cx| {
                    if *hovered {
                        let store = MenuBarStore::ensure(cx);
                        let st = store.flyouts.entry(bar_key).or_default();
                        st.keyboard_index = None;
                        st.keyboard_focus = false;
                        set_hover(Some(gi), w, cx);
                    }
                });
            }

            bar = bar.child(btn);

            if let Some((eased, _)) = popup_anim {
                let est_w = MenuFlyout::measured_width(&group.items);
                let est_h = MenuFlyout::estimated_height(&group.items);
                open_flyout = Some((gi, btn_key, est_w, est_h, eased, group.items, mf_id));
            }
        }

        let bar_anchor_key = anim_key(&ElementId::Name(format!("{id_str}-bar-bounds").into()));
        let mut root = div()
            .id(self.id)
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .child(anchor_bounds_tracker(bar_anchor_key))
                    .child(bar),
            );

        if let Some((gi, btn_key, est_w, est_h, eased, items, mf_id)) = open_flyout {
            if let Some(anchor) = FluentAnimator::anchor_bounds(btn_key, cx) {
                let bar_bounds = FluentAnimator::anchor_bounds(bar_anchor_key, cx);
                let pos = compute_popup_position(
                    anchor,
                    est_w,
                    est_h,
                    PopupPlacement::BottomEdgeLeft,
                    window.viewport_size(),
                );
                let upward = pos.final_placement.is_top();
                let reveal = eval_popup_menu_frame_directed(est_h, eased, upward);
                let draw_y = if upward && eased < 0.999 {
                    pos.y + (est_h - reveal.visible_h)
                } else {
                    pos.y
                };

                let (kb_idx, kb_focus, existing_fh) = {
                    let store = MenuBarStore::ensure(cx);
                    let st = store.flyouts.entry(bar_key).or_default();
                    (
                        st.keyboard_index,
                        st.keyboard_focus,
                        st.focus_handle.clone(),
                    )
                };
                let focus_handle = match existing_fh {
                    Some(fh) => fh,
                    None => {
                        let fh = cx.focus_handle();
                        MenuBarStore::ensure(cx)
                            .flyouts
                            .entry(bar_key)
                            .or_default()
                            .focus_handle = Some(fh.clone());
                        fh
                    }
                };
                if !focus_handle.is_focused(window) {
                    window.focus(&focus_handle, cx);
                }

                let entries_for_key = items.clone();
                let set_close_sel = set_open.clone();
                let on_sel_click = on_select.clone();
                let mut mf = MenuFlyout::new(mf_id, items)
                    .width(est_w)
                    .upward(upward)
                    .progress(eased)
                    .keyboard_highlight(kb_idx, kb_focus, Some(bar_key));
                mf = mf.on_select(move |ii, w, cx| {
                    set_close_sel(None, w, cx);
                    if let Some(ref cb) = on_sel_click {
                        cb(gi, ii, w, cx);
                    }
                });

                let set_dismiss = set_open.clone();
                let set_key = set_open.clone();
                let on_sel_key = on_select;
                let popup_wrap = div()
                    .track_focus(&focus_handle)
                    .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                        let key = ev.keystroke.key.as_str();
                        match key {
                            "down" => {
                                let next = {
                                    let store = MenuBarStore::ensure(cx);
                                    let st = store.flyouts.entry(bar_key).or_default();
                                    st.keyboard_index =
                                        find_next_enabled(&entries_for_key, st.keyboard_index, 1);
                                    st.keyboard_focus = true;
                                    st.keyboard_index
                                };
                                if next.is_some() {
                                    w.refresh();
                                }
                                cx.stop_propagation();
                            }
                            "up" => {
                                let next = {
                                    let store = MenuBarStore::ensure(cx);
                                    let st = store.flyouts.entry(bar_key).or_default();
                                    st.keyboard_index =
                                        find_next_enabled(&entries_for_key, st.keyboard_index, -1);
                                    st.keyboard_focus = true;
                                    st.keyboard_index
                                };
                                if next.is_some() {
                                    w.refresh();
                                }
                                cx.stop_propagation();
                            }
                            "home" => {
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = first_enabled(&entries_for_key);
                                st.keyboard_focus = true;
                                w.refresh();
                                cx.stop_propagation();
                            }
                            "end" => {
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = last_enabled(&entries_for_key);
                                st.keyboard_focus = true;
                                w.refresh();
                                cx.stop_propagation();
                            }
                            "left" if group_count > 1 => {
                                let prev_gi = (gi + group_count - 1) % group_count;
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = None;
                                st.keyboard_focus = true;
                                set_key(Some(prev_gi), w, cx);
                                cx.stop_propagation();
                            }
                            "right" if group_count > 1 => {
                                let next_gi = (gi + 1) % group_count;
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = None;
                                st.keyboard_focus = true;
                                set_key(Some(next_gi), w, cx);
                                cx.stop_propagation();
                            }
                            "enter" | "space" => {
                                let cur = MenuBarStore::ensure(cx)
                                    .flyouts
                                    .get(&bar_key)
                                    .and_then(|s| s.keyboard_index);
                                if let Some(ii) = cur {
                                    set_key(None, w, cx);
                                    if let Some(ref cb) = on_sel_key {
                                        cb(gi, ii, w, cx);
                                    }
                                }
                                cx.stop_propagation();
                            }
                            "escape" => {
                                set_key(None, w, cx);
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    })
                    .on_mouse_down_out(move |ev, w, cx| {
                        if anchor.contains(&ev.position)
                            || bar_bounds.is_some_and(|b| b.contains(&ev.position))
                        {
                            return;
                        }
                        set_dismiss(None, w, cx);
                    })
                    .child(mf);

                root = root.child(
                    deferred(
                        anchored()
                            .position(point(px(pos.x), px(draw_y)))
                            .snap_to_window()
                            .child(popup_wrap),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }
        root
    }
}

pub fn menu_bar(id: impl Into<ElementId>, groups: Vec<MenuBarGroup>) -> MenuBar {
    MenuBar::new(id, groups)
}

trait DivWhenExt: Sized {
    fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond { f(self) } else { self }
    }
}

impl<T> DivWhenExt for T {}
