use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, ElementId, Entity, FocusHandle, Focusable, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::basic_input::combo_box;
use crate::controls::primitives::textbox_chrome_layer;
use crate::controls::text_input::TextInputState;
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

// Exact constants from `vendor/fluxent/src/controls/data/flux_pager_data.h`.
const PAGER_BTN: f32 = 36.0;
const PAGER_SPACING: f32 = 4.0;
const PAGER_HEIGHT: f32 = 36.0;
const PAGER_AUTO_PAGES: usize = 10;
const PAGER_LARGE_STEP: isize = 5;

/// WinUI 3 `PagerControl` display mode matching `FluxPagerDisplayMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagerDisplayMode {
    #[default]
    Auto,
    ComboBox,
    NumberBox,
    ButtonPanel,
}

/// WinUI 3 `PagerControl` navigation button visibility matching `FluxPagerButtonVis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagerButtonVisibility {
    #[default]
    Visible,
    HiddenOnEdge,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PagerNavState {
    Hidden,
    Enabled,
    Disabled,
    Invisible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PagerCell {
    Page(usize), // 1-based page number
    Ellipsis,
}

/// Exact port of `flux_pager_nav_state` (`vendor/fluxent/src/controls/data/flux_pager_data.h:92-105`).
pub(crate) fn compute_nav_state(
    slot: usize,
    vis: PagerButtonVisibility,
    selected: usize,
    count: usize,
) -> PagerNavState {
    if vis == PagerButtonVisibility::Hidden {
        return PagerNavState::Hidden;
    }
    let edge = if slot < 2 {
        selected == 0
    } else {
        count <= 1 || selected >= count - 1
    };
    if vis == PagerButtonVisibility::HiddenOnEdge && edge {
        return PagerNavState::Invisible;
    }
    let enabled = if count <= 1 {
        false
    } else if selected == 0 {
        slot >= 2
    } else if selected >= count - 1 {
        slot < 2
    } else {
        true
    };
    if enabled {
        PagerNavState::Enabled
    } else {
        PagerNavState::Disabled
    }
}

/// Exact port of `flux_pager_build_cells` (`vendor/fluxent/src/controls/data/flux_pager_data.h:107-153`).
pub(crate) fn build_pager_cells(count: usize, selected: usize, hide_ends: bool) -> Vec<PagerCell> {
    let ends = !hide_ends;
    if count < 8 {
        return (1..=count).map(PagerCell::Page).collect();
    }
    let mut cells = Vec::with_capacity(7);
    if selected < 4 {
        for i in 1..=5 {
            cells.push(PagerCell::Page(i));
        }
        if ends {
            cells.push(PagerCell::Ellipsis);
            cells.push(PagerCell::Page(count));
        }
    } else if selected >= count - 4 {
        if ends {
            cells.push(PagerCell::Page(1));
            cells.push(PagerCell::Ellipsis);
        }
        for i in 0..5 {
            cells.push(PagerCell::Page(count - 4 + i));
        }
    } else {
        if ends {
            cells.push(PagerCell::Page(1));
            cells.push(PagerCell::Ellipsis);
        }
        // `selected` is 0-based -> 1-based triplet is [selected, selected + 1, selected + 2]
        for i in 0..3 {
            cells.push(PagerCell::Page(selected + i));
        }
        if ends {
            cells.push(PagerCell::Ellipsis);
            cells.push(PagerCell::Page(count));
        }
    }
    cells
}

struct PagerState {
    combo_open: bool,
    number_input: Option<Entity<TextInputState>>,
    last_synced_page: Option<usize>,
    was_number_focused: bool,
    focus_handle: FocusHandle,
    focused_part: usize,
    was_focused: bool,
    keyboard_focus: bool,
}

impl PagerState {
    fn new(cx: &mut App) -> Self {
        Self {
            combo_open: false,
            number_input: None,
            last_synced_page: None,
            was_number_focused: false,
            focus_handle: cx.focus_handle(),
            focused_part: 0,
            was_focused: false,
            keyboard_focus: false,
        }
    }
}

#[derive(Default)]
struct PagerStore {
    states: HashMap<u64, PagerState>,
}

impl Global for PagerStore {}

impl PagerStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut PagerState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = PagerState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }

    fn ensure_number_input(key: u64, page_1based: usize, cx: &mut App) -> Entity<TextInputState> {
        let existing = Self::with_state(key, cx, |st| st.number_input.clone());
        if let Some(ent) = existing {
            return ent;
        }
        let ent = cx.new(|cx| TextInputState::new(format!("{page_1based}"), cx));
        Self::with_state(key, cx, |st| {
            st.number_input = Some(ent.clone());
            st.last_synced_page = Some(page_1based.saturating_sub(1));
        });
        ent
    }
}

/// WinUI 3 `PagerControl` ported 1:1 from `vendor/fluxent`:
/// - `ButtonPanel`: `36x36` nav buttons (`First`/`Previous`/`Next`/`Last`) & number cells (`4px` gap)
///   with exact 7-cell ellipsis folding (`flux_pager_data.h:107-153`) and `2px` bottom accent indicator
/// - `NumberBox`: `Prefix` ("Page") + editable numeric box (Up/Down `±1`, PageUp/PageDown `±5`,
///   Enter/blur commit, no spin buttons) + `Suffix` ("of") + total count
/// - `ComboBox`: `Prefix` ("Page") + interactive `ComboBox` (`1..=N`) + `Suffix` ("of") + total count
/// - `Auto`: uses `ComboBox` when `< 10` pages, `NumberBox` otherwise (`FLUX_PAGER_AUTO_PAGES = 10`)
#[derive(IntoElement)]
pub struct PagerControl {
    id: ElementId,
    number_of_pages: usize,
    selected_page: usize,
    display_mode: PagerDisplayMode,
    first_button: PagerButtonVisibility,
    prev_button: PagerButtonVisibility,
    next_button: PagerButtonVisibility,
    last_button: PagerButtonVisibility,
    prefix: SharedString,
    suffix: SharedString,
    hide_ends: bool,
    enabled: bool,
    on_select: Option<IndexCallback>,
}

impl PagerControl {
    pub fn new(id: impl Into<ElementId>, number_of_pages: usize, selected_page: usize) -> Self {
        let total = number_of_pages.max(1);
        Self {
            id: id.into(),
            number_of_pages: total,
            selected_page: selected_page.min(total - 1),
            display_mode: PagerDisplayMode::Auto,
            first_button: PagerButtonVisibility::Visible,
            prev_button: PagerButtonVisibility::Visible,
            next_button: PagerButtonVisibility::Visible,
            last_button: PagerButtonVisibility::Visible,
            prefix: SharedString::from("Page"),
            suffix: SharedString::from("of"),
            hide_ends: false,
            enabled: true,
            on_select: None,
        }
    }

    pub fn display_mode(mut self, mode: PagerDisplayMode) -> Self {
        self.display_mode = mode;
        self
    }

    pub fn first_button_visibility(mut self, vis: PagerButtonVisibility) -> Self {
        self.first_button = vis;
        self
    }

    pub fn previous_button_visibility(mut self, vis: PagerButtonVisibility) -> Self {
        self.prev_button = vis;
        self
    }

    pub fn next_button_visibility(mut self, vis: PagerButtonVisibility) -> Self {
        self.next_button = vis;
        self
    }

    pub fn last_button_visibility(mut self, vis: PagerButtonVisibility) -> Self {
        self.last_button = vis;
        self
    }

    pub fn prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        let s: SharedString = prefix.into();
        if !s.is_empty() {
            self.prefix = s;
        }
        self
    }

    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        let s: SharedString = suffix.into();
        if !s.is_empty() {
            self.suffix = s;
        }
        self
    }

    pub fn hide_ends(mut self, hide: bool) -> Self {
        self.hide_ends = hide;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

fn focus_ring_overlay(colors: &crate::theme::FluentThemeColors) -> AnyElement {
    div()
        .absolute()
        .top(px(-3.0))
        .bottom(px(-3.0))
        .left(px(-3.0))
        .right(px(-3.0))
        .rounded(px(metrics::CORNER_RADIUS + 3.0))
        .border_2()
        .border_color(colors.focus_stroke_outer)
        .child(
            div()
                .size_full()
                .rounded(px(metrics::CORNER_RADIUS + 1.0))
                .border_1()
                .border_color(colors.focus_stroke_inner),
        )
        .into_any_element()
}

fn parse_page_input(text: &str, total: usize) -> Option<usize> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed: f64 = trimmed.parse().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    let clamped = parsed.round().clamp(1.0, total as f64) as usize;
    Some(clamped.saturating_sub(1))
}

impl RenderOnce for PagerControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let total = self.number_of_pages;
        let cur = self.selected_page;
        let enabled = self.enabled;
        let on_select = self.on_select;

        let boxed = self.display_mode != PagerDisplayMode::ButtonPanel;
        let use_combo = match self.display_mode {
            PagerDisplayMode::Auto => total < PAGER_AUTO_PAGES,
            PagerDisplayMode::ComboBox => true,
            PagerDisplayMode::NumberBox | PagerDisplayMode::ButtonPanel => false,
        };

        let first_st = compute_nav_state(0, self.first_button, cur, total);
        let prev_st = compute_nav_state(1, self.prev_button, cur, total);
        let next_st = compute_nav_state(2, self.next_button, cur, total);
        let last_st = compute_nav_state(3, self.last_button, cur, total);

        let cells = if boxed {
            Vec::new()
        } else {
            build_pager_cells(total, cur, self.hide_ends)
        };

        // Build list of focusable target actions in Left-to-Right order for keyboard navigation.
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum PartId {
            First,
            Prev,
            Cell(usize), // 1-based page
            Next,
            Last,
        }
        let mut focus_parts: Vec<(PartId, usize)> = Vec::new();
        if enabled {
            if first_st == PagerNavState::Enabled {
                focus_parts.push((PartId::First, 0));
            }
            if prev_st == PagerNavState::Enabled {
                focus_parts.push((PartId::Prev, cur.saturating_sub(1)));
            }
            if !boxed {
                for cell in &cells {
                    if let PagerCell::Page(p) = *cell {
                        focus_parts.push((PartId::Cell(p), p - 1));
                    }
                }
            }
            if next_st == PagerNavState::Enabled {
                focus_parts.push((PartId::Next, (cur + 1).min(total - 1)));
            }
            if last_st == PagerNavState::Enabled {
                focus_parts.push((PartId::Last, total - 1));
            }
        }

        let part_count = focus_parts.len();
        let (focus_handle, focused_part_idx, show_focus, combo_open) =
            PagerStore::with_state(key, cx, |st| {
                if part_count > 0 && st.focused_part >= part_count {
                    st.focused_part = part_count - 1;
                }
                let is_focused = st.focus_handle.is_focused(window);
                if is_focused && !st.was_focused {
                    st.keyboard_focus = true;
                } else if !is_focused {
                    st.keyboard_focus = false;
                }
                st.was_focused = is_focused;
                (
                    st.focus_handle.clone(),
                    st.focused_part,
                    enabled && is_focused && st.keyboard_focus && part_count > 0,
                    st.combo_open,
                )
            });

        let focused_part_id = if show_focus {
            focus_parts.get(focused_part_idx).map(|(pid, _)| *pid)
        } else {
            None
        };

        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let text_disabled = colors.text_disabled;
        let accent = colors.accent_default;

        let make_nav_btn = |suffix: &str,
                            glyph: &str,
                            state: PagerNavState,
                            target: usize,
                            part_id: PartId|
         -> Option<AnyElement> {
            match state {
                PagerNavState::Hidden => None,
                PagerNavState::Invisible => {
                    Some(div().size(px(PAGER_BTN)).flex_shrink_0().into_any_element())
                }
                PagerNavState::Enabled | PagerNavState::Disabled => {
                    let is_en = enabled && state == PagerNavState::Enabled;
                    let cb = on_select.clone();
                    let fh = focus_handle.clone();
                    let mut b = div()
                        .id(ElementId::Name(format!("{id_str}-{suffix}").into()))
                        .relative()
                        .size(px(PAGER_BTN))
                        .rounded(px(metrics::CORNER_RADIUS))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(font_icon(glyph).size(16.0).color(if is_en {
                            text_primary
                        } else {
                            text_disabled
                        }));
                    if is_en {
                        b = b
                            .hover(move |s| s.bg(hover_bg))
                            .active(move |s| s.bg(press_bg))
                            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                PagerStore::with_state(key, cx, |st| {
                                    st.keyboard_focus = false;
                                    st.was_focused = true;
                                });
                                w.focus(&fh, cx);
                            });
                        if let Some(cb) = cb {
                            b = b.on_click(move |_, w, cx| {
                                PagerStore::with_state(key, cx, |st| {
                                    st.keyboard_focus = false;
                                });
                                cb(target, w, cx);
                            });
                        }
                    }
                    if focused_part_id == Some(part_id) {
                        b = b.child(focus_ring_overlay(&colors));
                    }
                    Some(b.into_any_element())
                }
            }
        };

        let mut row = div()
            .id(self.id)
            .h(px(PAGER_HEIGHT))
            .flex()
            .items_center()
            .track_focus(&focus_handle)
            .children(make_nav_btn(
                "first",
                "Previous",
                first_st,
                0,
                PartId::First,
            ))
            .children(make_nav_btn(
                "prev",
                "ChevronLeft",
                prev_st,
                cur.saturating_sub(1),
                PartId::Prev,
            ));

        if !boxed {
            let mut panel = div()
                .h(px(PAGER_HEIGHT))
                .flex()
                .items_center()
                .gap(px(PAGER_SPACING));
            for (idx, cell) in cells.iter().enumerate() {
                match *cell {
                    PagerCell::Ellipsis => {
                        panel = panel.child(
                            div()
                                .id(ElementId::Name(format!("{id_str}-el-{idx}").into()))
                                .size(px(PAGER_BTN))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(font_icon("More").size(16.0).color(if enabled {
                                    text_secondary
                                } else {
                                    text_disabled
                                })),
                        );
                    }
                    PagerCell::Page(page_1based) => {
                        let page0 = page_1based - 1;
                        let is_selected = page0 == cur;
                        let cb = on_select.clone();
                        let fh = focus_handle.clone();
                        let mut btn = div()
                            .id(ElementId::Name(format!("{id_str}-p-{page_1based}").into()))
                            .relative()
                            .min_w(px(PAGER_BTN))
                            .h(px(PAGER_HEIGHT))
                            .px(px(6.0))
                            .rounded(px(metrics::CORNER_RADIUS))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .text_size(px(metrics::FONT_SIZE_DEFAULT))
                            .text_color(if enabled { text_primary } else { text_disabled })
                            .child(format!("{page_1based}"));

                        if enabled {
                            btn = btn
                                .hover(move |s| s.bg(hover_bg))
                                .active(move |s| s.bg(press_bg))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    PagerStore::with_state(key, cx, |st| {
                                        st.keyboard_focus = false;
                                        st.was_focused = true;
                                    });
                                    w.focus(&fh, cx);
                                });
                            if let Some(cb) = cb {
                                btn = btn.on_click(move |_, w, cx| {
                                    PagerStore::with_state(key, cx, |st| {
                                        st.keyboard_focus = false;
                                    });
                                    cb(page0, w, cx);
                                });
                            }
                        }

                        // Exact `flux_pager_record.c:46-48`: 2px bottom accent bar on selected page
                        if is_selected {
                            btn = btn.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .h(px(2.0))
                                    .rounded(px(1.0))
                                    .bg(if enabled { accent } else { text_disabled }),
                            );
                        }
                        if focused_part_id == Some(PartId::Cell(page_1based)) {
                            btn = btn.child(focus_ring_overlay(&colors));
                        }
                        panel = panel.child(btn);
                    }
                }
            }
            row = row.child(panel);
        } else {
            // Exact `flux_pager.c:481-500` boxed layout:
            // [prefix (mx=5)] [ComboBox OR NumberBox] [suffix (ml=5)] [total (mx=5)]
            let label_fg = if enabled { text_primary } else { text_disabled };
            let prefix_el = div()
                .mx(px(5.0))
                .text_size(px(metrics::FONT_SIZE_DEFAULT))
                .text_color(label_fg)
                .child(self.prefix);
            let suffix_el = div()
                .ml(px(5.0))
                .text_size(px(metrics::FONT_SIZE_DEFAULT))
                .text_color(label_fg)
                .child(self.suffix);
            let total_el = div()
                .mx(px(5.0))
                .text_size(px(metrics::FONT_SIZE_DEFAULT))
                .text_color(label_fg)
                .child(format!("{total}"));

            let picker_el: AnyElement = if use_combo {
                let items: Vec<String> = (1..=total).map(|i| i.to_string()).collect();
                let cb = on_select.clone();
                combo_box(ElementId::Name(format!("{id_str}-combo").into()), items)
                    .selected(Some(cur))
                    .open(combo_open && enabled)
                    .enabled(enabled)
                    .width(80.0)
                    .on_toggle(move |open, w, cx| {
                        PagerStore::with_state(key, cx, |st| {
                            st.combo_open = open;
                        });
                        w.refresh();
                    })
                    .on_select(move |idx, w, cx| {
                        PagerStore::with_state(key, cx, |st| {
                            st.combo_open = false;
                        });
                        if let Some(ref cb) = cb {
                            cb(idx, w, cx);
                        }
                        w.refresh();
                    })
                    .into_any_element()
            } else {
                // Editable NumberBox with spin buttons disabled (`flux_pager.c:455-464`).
                let input_ent = PagerStore::ensure_number_input(key, cur + 1, cx);
                let num_fh = input_ent.read(cx).focus_handle(cx);
                let num_focused = enabled && num_fh.is_focused(window);

                // Commit on blur or sync when `selected_page` changes externally.
                let (was_focused, last_synced) = PagerStore::with_state(key, cx, |st| {
                    let prev_f = st.was_number_focused;
                    let prev_p = st.last_synced_page;
                    st.was_number_focused = num_focused;
                    (prev_f, prev_p)
                });

                if was_focused && !num_focused {
                    let text_now = input_ent.read(cx).text().to_string();
                    if let Some(parsed_idx) = parse_page_input(&text_now, total) {
                        let canonical = format!("{}", parsed_idx + 1);
                        if text_now != canonical {
                            input_ent.update(cx, |s, cx| s.set_text(canonical, cx));
                        }
                        if parsed_idx != cur {
                            if let Some(ref cb) = on_select {
                                cb(parsed_idx, window, cx);
                            }
                        }
                    } else {
                        input_ent.update(cx, |s, cx| s.set_text(format!("{}", cur + 1), cx));
                    }
                    PagerStore::with_state(key, cx, |st| st.last_synced_page = Some(cur));
                } else if !num_focused && last_synced != Some(cur) {
                    input_ent.update(cx, |s, cx| s.set_text(format!("{}", cur + 1), cx));
                    PagerStore::with_state(key, cx, |st| st.last_synced_page = Some(cur));
                }

                let num_key = anim_key(&ElementId::Name(format!("{id_str}-num").into()));
                let num_hovered = FluentAnimator::global(cx)
                    .controls
                    .get(&num_key)
                    .map(|c| c.hovered)
                    .unwrap_or(false);
                let num_bg = if !enabled {
                    colors.ctrl_fill_disabled
                } else if num_focused {
                    colors.ctrl_fill_input_active
                } else if num_hovered {
                    colors.ctrl_fill_secondary
                } else {
                    colors.ctrl_fill_default
                };

                let text_snapshot = input_ent.read(cx).text().to_string();
                let cursor_idx = input_ent.read(cx).cursor().min(text_snapshot.len());
                let (before, after) = text_snapshot.split_at(cursor_idx);
                let caret_visible = num_focused
                    && window.is_window_active()
                    && FluentAnimator::step_caret_blink(num_key, true, cursor_idx, window, cx);

                let ent_key = input_ent.clone();
                let cb_key = on_select.clone();
                let fh_click = num_fh.clone();

                let mut box_el = div()
                    .id(ElementId::Name(format!("{id_str}-numbox").into()))
                    .relative()
                    .w(px(68.0))
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(metrics::CORNER_RADIUS))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .track_focus(&num_fh)
                    .child(textbox_chrome_layer(
                        num_bg,
                        metrics::CORNER_RADIUS,
                        enabled,
                        num_focused,
                        colors.clone(),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .text_size(px(metrics::FONT_SIZE_DEFAULT))
                            .text_color(label_fg)
                            .child(before.to_string())
                            .when(num_focused && caret_visible, |el| {
                                el.child(
                                    div()
                                        .w(px(1.5))
                                        .h(px(16.0))
                                        .bg(colors.text_primary)
                                        .flex_shrink_0(),
                                )
                            })
                            .child(after.to_string()),
                    );

                if enabled {
                    box_el = box_el
                        .on_hover(move |h, w, cx| FluentAnimator::set_hovered(num_key, *h, w, cx))
                        .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            w.focus(&fh_click, cx);
                            w.refresh();
                        })
                        .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                            let k = ev.keystroke.key.as_str();
                            let step: Option<isize> = match k {
                                "up" => Some(1),
                                "down" => Some(-1),
                                "pageup" => Some(PAGER_LARGE_STEP),
                                "pagedown" => Some(-PAGER_LARGE_STEP),
                                _ => None,
                            };
                            if let Some(delta) = step {
                                cx.stop_propagation();
                                let cur_val =
                                    parse_page_input(ent_key.read(cx).text(), total).unwrap_or(cur);
                                let next_idx = ((cur_val as isize) + delta)
                                    .clamp(0, (total - 1) as isize)
                                    as usize;
                                ent_key.update(cx, |s, cx| {
                                    s.set_text(format!("{}", next_idx + 1), cx);
                                });
                                PagerStore::with_state(key, cx, |st| {
                                    st.last_synced_page = Some(next_idx);
                                });
                                if let Some(ref cb) = cb_key {
                                    cb(next_idx, w, cx);
                                }
                                w.refresh();
                                return;
                            }
                            if k == "enter" {
                                cx.stop_propagation();
                                let text_now = ent_key.read(cx).text().to_string();
                                let next_idx = parse_page_input(&text_now, total).unwrap_or(cur);
                                ent_key.update(cx, |s, cx| {
                                    s.set_text(format!("{}", next_idx + 1), cx);
                                });
                                PagerStore::with_state(key, cx, |st| {
                                    st.last_synced_page = Some(next_idx);
                                });
                                if let Some(ref cb) = cb_key {
                                    cb(next_idx, w, cx);
                                }
                                w.refresh();
                                return;
                            }
                            if k == "escape" {
                                cx.stop_propagation();
                                ent_key.update(cx, |s, cx| {
                                    s.set_text(format!("{}", cur + 1), cx);
                                });
                                w.refresh();
                                return;
                            }
                            cx.stop_propagation();
                            ent_key.update(cx, |s, cx| s.handle_key_down(ev, w, cx));
                            w.refresh();
                        });
                }

                box_el.into_any_element()
            };

            row = row.child(
                div()
                    .h(px(PAGER_HEIGHT))
                    .flex()
                    .items_center()
                    .child(prefix_el)
                    .child(picker_el)
                    .child(suffix_el)
                    .child(total_el),
            );
        }

        row = row
            .children(make_nav_btn(
                "next",
                "ChevronRight",
                next_st,
                (cur + 1).min(total - 1),
                PartId::Next,
            ))
            .children(make_nav_btn(
                "last",
                "Next",
                last_st,
                total - 1,
                PartId::Last,
            ));

        if enabled && part_count > 0 {
            let targets: Vec<usize> = focus_parts.iter().map(|(_, t)| *t).collect();
            let cb_nav = on_select;
            row = row.on_key_down(move |ev: &KeyDownEvent, w, cx| {
                let k = ev.keystroke.key.as_str();
                match k {
                    "left" => {
                        cx.stop_propagation();
                        PagerStore::with_state(key, cx, |st| {
                            st.keyboard_focus = true;
                            if st.focused_part > 0 {
                                st.focused_part -= 1;
                            }
                        });
                        w.refresh();
                    }
                    "right" => {
                        cx.stop_propagation();
                        PagerStore::with_state(key, cx, |st| {
                            st.keyboard_focus = true;
                            if st.focused_part + 1 < targets.len() {
                                st.focused_part += 1;
                            }
                        });
                        w.refresh();
                    }
                    "enter" | "space" => {
                        cx.stop_propagation();
                        let idx = PagerStore::with_state(key, cx, |st| {
                            st.keyboard_focus = true;
                            st.focused_part
                        });
                        if let Some(&target) = targets.get(idx) {
                            if let Some(ref cb) = cb_nav {
                                cb(target, w, cx);
                            }
                        }
                    }
                    _ => {}
                }
            });
        }

        row
    }
}

pub fn pager_control(
    id: impl Into<ElementId>,
    number_of_pages: usize,
    selected_page: usize,
) -> PagerControl {
    PagerControl::new(id, number_of_pages, selected_page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pager_cells_match_flux_pager_data_h() {
        // Fewer than 8 pages: all shown
        assert_eq!(
            build_pager_cells(5, 0, false),
            vec![
                PagerCell::Page(1),
                PagerCell::Page(2),
                PagerCell::Page(3),
                PagerCell::Page(4),
                PagerCell::Page(5),
            ]
        );

        // 32 pages, near start (selected = 0..=3)
        assert_eq!(
            build_pager_cells(32, 0, false),
            vec![
                PagerCell::Page(1),
                PagerCell::Page(2),
                PagerCell::Page(3),
                PagerCell::Page(4),
                PagerCell::Page(5),
                PagerCell::Ellipsis,
                PagerCell::Page(32),
            ]
        );

        // 32 pages, middle (selected = 10 -> 1-based page 11, shows [1, ..., 10, 11, 12, ..., 32])
        assert_eq!(
            build_pager_cells(32, 10, false),
            vec![
                PagerCell::Page(1),
                PagerCell::Ellipsis,
                PagerCell::Page(10),
                PagerCell::Page(11),
                PagerCell::Page(12),
                PagerCell::Ellipsis,
                PagerCell::Page(32),
            ]
        );

        // 32 pages, near end (selected = 28..=31)
        assert_eq!(
            build_pager_cells(32, 31, false),
            vec![
                PagerCell::Page(1),
                PagerCell::Ellipsis,
                PagerCell::Page(28),
                PagerCell::Page(29),
                PagerCell::Page(30),
                PagerCell::Page(31),
                PagerCell::Page(32),
            ]
        );

        // hide_ends = true strips outer page + ellipsis
        assert_eq!(
            build_pager_cells(32, 10, true),
            vec![
                PagerCell::Page(10),
                PagerCell::Page(11),
                PagerCell::Page(12),
            ]
        );
    }

    #[test]
    fn pager_nav_states_match_flux_pager_data_h() {
        assert_eq!(
            compute_nav_state(0, PagerButtonVisibility::Visible, 0, 32),
            PagerNavState::Disabled
        );
        assert_eq!(
            compute_nav_state(0, PagerButtonVisibility::HiddenOnEdge, 0, 32),
            PagerNavState::Invisible
        );
        assert_eq!(
            compute_nav_state(0, PagerButtonVisibility::Hidden, 5, 32),
            PagerNavState::Hidden
        );
        assert_eq!(
            compute_nav_state(2, PagerButtonVisibility::Visible, 0, 32),
            PagerNavState::Enabled
        );
        assert_eq!(
            compute_nav_state(3, PagerButtonVisibility::Visible, 31, 32),
            PagerNavState::Disabled
        );
    }
}
