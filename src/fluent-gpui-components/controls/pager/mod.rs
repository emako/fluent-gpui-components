use super::interaction::focus_ring_overlay;
use crate::motion::{Easing, FluentAnimator, MotionTween};
use crate::theme::{ActiveFluentTheme, metrics};
use crate::{FluentCommand, anim_key, combo_box, font_icon, number_box, with_tooltip};
use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Refineable, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, canvas, div, fill, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

// controls/dev/PagerControl/PagerControl{,_themeresources}.xaml
const NAV_SIZE: f32 = 40.;
const PAGE_MIN_WIDTH: f32 = 32.;
const PAGER_SPACING: f32 = 5.;
const PAGER_AUTO_PAGES: usize = 10;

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
pub enum PagerCell {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagerIndexChanged {
    pub previous_page_index: usize,
    pub new_page_index: usize,
}
type IndexChanged = Rc<dyn Fn(PagerIndexChanged, &mut Window, &mut App)>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagerTemplateSettings {
    /// One-based labels exposed to the ComboBox. Large pagers use a window
    /// around the selection to avoid allocating one string per possible page.
    pub pages: std::ops::RangeInclusive<usize>,
    pub number_panel_items: Vec<PagerCell>,
    pub selected_page_index: Option<usize>,
    pub display_mode: PagerDisplayMode,
    pub unbounded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Nav(usize),
    Page(usize),
}
impl Part {
    fn slot(self) -> usize {
        match self {
            Self::Nav(slot) => slot,
            Self::Page(_) => 4,
        }
    }
}
struct PagerState {
    focus: FocusHandle,
    current: Cell<Option<usize>>,
    combo_open: Cell<bool>,
    focused: Cell<Option<Part>>,
    keyboard_focus: Cell<bool>,
    was_focused: Cell<bool>,
    indicator: RefCell<MotionTween>,
}
impl PagerState {
    fn pointer(&self, part: Part, w: &mut Window, cx: &mut App) {
        self.focused.set(Some(part));
        self.keyboard_focus.set(false);
        self.was_focused.set(true);
        w.focus(&self.focus, cx);
    }
}

struct Actions {
    selected: usize,
    commands: [Option<FluentCommand>; 5],
    on_select: Option<IndexCallback>,
}
impl Actions {
    fn can_execute(&self, slot: usize, cx: &App) -> bool {
        self.commands[slot]
            .as_ref()
            .is_none_or(|c| c.can_execute(cx))
    }
    fn select(&self, part: Part, page: usize, w: &mut Window, cx: &mut App) {
        if page == self.selected {
            return;
        }
        if let Some(cmd) = &self.commands[part.slot()]
            && !cmd.execute(w, cx)
        {
            return;
        }
        if let Some(cb) = &self.on_select {
            cb(page, w, cx)
        }
    }
}

/// Controlled WinUI-style pager. on_select requests a page. The separate
/// index-changed notification observes the value the application renders.
/// - `ButtonPanel`: 40px navigation buttons, up to seven number/ellipsis cells
///   spaced 5px apart and a single repositioning 2px indicator
/// - `NumberBox`: `Prefix` ("Page") + editable numeric box (Up/Down `±1`, PageUp/PageDown `±5`,
///   Enter/blur commit, no spin buttons) + `Suffix` ("of") + total count
/// - `ComboBox`: `Prefix` ("Page") + interactive `ComboBox` (`1..=N`) + `Suffix` ("of") + total count
/// - `Auto`: uses `ComboBox` when `< 10` pages, `NumberBox` otherwise (`FLUX_PAGER_AUTO_PAGES = 10`)
#[derive(IntoElement)]
pub struct PagerControl {
    id: ElementId,
    number_of_pages: usize,
    selected_page: usize,
    unbounded: bool,
    commands: [Option<FluentCommand>; 5],
    styles: [Option<Box<StyleRefinement>>; 4],
    index_changed: Option<IndexChanged>,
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
        Self {
            id: id.into(),
            number_of_pages,
            selected_page,
            unbounded: false,
            commands: Default::default(),
            styles: Default::default(),
            index_changed: None,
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

    /// A negative count represents a forward stream without a known last page.
    pub fn number_of_pages(mut self, count: i32) -> Self {
        self.unbounded = count < 0;
        self.number_of_pages = count.max(0) as usize;
        self
    }
    pub fn selected_page_index(mut self, index: usize) -> Self {
        self.selected_page = index;
        self
    }
    pub fn button_panel_always_show_first_last_page_index(self, show: bool) -> Self {
        self.hide_ends(!show)
    }
    pub fn on_selected_index_changed(
        mut self,
        f: impl Fn(PagerIndexChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.index_changed = Some(Rc::new(f));
        self
    }
    pub fn template_settings(&self) -> PagerTemplateSettings {
        let total = self.total();
        let selected = self.selected_page.min(total.saturating_sub(1));
        let display_mode = match self.display_mode {
            PagerDisplayMode::Auto if total < PAGER_AUTO_PAGES => PagerDisplayMode::ComboBox,
            PagerDisplayMode::Auto => PagerDisplayMode::NumberBox,
            mode => mode,
        };
        let limit = if self.unbounded { 100 } else { total.min(4096) };
        let first = selected.saturating_sub(limit / 2).min(total - limit);
        let cells = if display_mode != PagerDisplayMode::ButtonPanel {
            vec![]
        } else if !self.unbounded {
            build_pager_cells(total, selected, self.hide_ends)
        } else if selected < 3 {
            (1..=5).map(PagerCell::Page).collect()
        } else {
            let mut cells = vec![PagerCell::Page(1), PagerCell::Ellipsis];
            cells.extend((selected..=(selected + 2).min(total)).map(PagerCell::Page));
            cells
        };
        PagerTemplateSettings {
            display_mode,
            pages: first + 1..=first + limit,
            number_panel_items: cells,
            selected_page_index: (total > 0).then_some(selected),
            unbounded: self.unbounded,
        }
    }
    fn total(&self) -> usize {
        if self.unbounded {
            i32::MAX as usize
        } else {
            self.number_of_pages.min(i32::MAX as usize)
        }
    }

    pub fn first_button_command(mut self, command: FluentCommand) -> Self {
        self.commands[0] = Some(command);
        self
    }

    pub fn first_button_style(mut self, style: StyleRefinement) -> Self {
        self.styles[0] = Some(Box::new(style));
        self
    }

    pub fn previous_button_command(mut self, command: FluentCommand) -> Self {
        self.commands[1] = Some(command);
        self
    }

    pub fn previous_button_style(mut self, style: StyleRefinement) -> Self {
        self.styles[1] = Some(Box::new(style));
        self
    }

    pub fn next_button_command(mut self, command: FluentCommand) -> Self {
        self.commands[2] = Some(command);
        self
    }

    pub fn next_button_style(mut self, style: StyleRefinement) -> Self {
        self.styles[2] = Some(Box::new(style));
        self
    }

    pub fn last_button_command(mut self, command: FluentCommand) -> Self {
        self.commands[3] = Some(command);
        self
    }

    pub fn last_button_style(mut self, style: StyleRefinement) -> Self {
        self.styles[3] = Some(Box::new(style));
        self
    }

    pub fn pager_input_command(mut self, command: FluentCommand) -> Self {
        self.commands[4] = Some(command);
        self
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
        self.prefix = prefix.into();
        self
    }

    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = suffix.into();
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

// RepositionThemeTransition translates the rectangle, while its width follows
// the destination immediately (PagerControl::MoveIdentifierToElement).
fn reposition(tween: &mut MotionTween, x: f32, now: f64, animate: bool) -> (f32, bool) {
    tween.step(now);
    tween.update(x, 0.367, now, Easing::Bezier(0.1, 0.9, 0.2, 1.), animate)
}

impl RenderOnce for PagerControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let state = window
            .use_keyed_state(("pager", key), cx, |_, cx| {
                Rc::new(PagerState {
                    focus: cx.focus_handle(),
                    current: Cell::new(None),
                    combo_open: Cell::new(false),
                    focused: Cell::new(None),
                    keyboard_focus: Cell::new(false),
                    was_focused: Cell::new(false),
                    indicator: RefCell::default(),
                })
            })
            .read(cx)
            .clone();
        let settings = self.template_settings();
        let total = self.total();
        let cur = settings.selected_page_index.unwrap_or(0);
        if let Some(previous) = state.current.replace(settings.selected_page_index)
            && total != 0
            && previous != cur
            && let Some(cb) = self.index_changed
        {
            window.defer(cx, move |w, cx| {
                cb(
                    PagerIndexChanged {
                        previous_page_index: previous,
                        new_page_index: cur,
                    },
                    w,
                    cx,
                )
            });
        }
        let enabled = self.enabled && total != 0;
        let actions = Rc::new(Actions {
            selected: cur,
            commands: self.commands,
            on_select: self.on_select,
        });
        let input_enabled = enabled && actions.can_execute(4, cx);
        let panel = settings.display_mode == PagerDisplayMode::ButtonPanel;
        if !panel || total == 0 {
            state.indicator.take();
        }
        let combo = settings.display_mode == PagerDisplayMode::ComboBox;
        if !combo || !input_enabled {
            state.combo_open.set(false)
        }
        let targets = [
            0,
            cur.saturating_sub(1),
            (cur + 1).min(total.saturating_sub(1)),
            total.saturating_sub(1),
        ];
        let visible = [
            self.first_button,
            self.prev_button,
            self.next_button,
            if self.unbounded {
                PagerButtonVisibility::Hidden
            } else {
                self.last_button
            },
        ];
        let nav = std::array::from_fn::<_, 4, _>(|i| {
            let status = compute_nav_state(i, visible[i], cur, total);
            if status == PagerNavState::Enabled && (!enabled || !actions.can_execute(i, cx)) {
                PagerNavState::Disabled
            } else {
                status
            }
        });
        let mut parts = Vec::new();
        for i in 0..4 {
            if i == 2 && panel && input_enabled {
                parts.extend(
                    settings
                        .number_panel_items
                        .iter()
                        .filter_map(|cell| match cell {
                            PagerCell::Page(p) => Some((Part::Page(p - 1), p - 1)),
                            PagerCell::Ellipsis => None,
                        }),
                );
            }
            if nav[i] == PagerNavState::Enabled {
                parts.push((Part::Nav(i), targets[i]));
            }
        }
        let focused = state.focus.is_focused(window);
        if state.was_focused.replace(focused) != focused {
            state
                .keyboard_focus
                .set(focused && window.last_input_was_keyboard());
        }
        if !parts.iter().any(|(p, _)| Some(*p) == state.focused.get()) {
            state.focused.set(parts.first().map(|(p, _)| *p));
        }
        let focus_on = |p| {
            focused
                && window.last_input_was_keyboard()
                && state.keyboard_focus.get()
                && state.focused.get() == Some(p)
        };
        let make_button =
            |part: Part, target: usize, button: gpui::Stateful<gpui::Div>, active: bool| {
                let pointer = state.clone();
                let cb = actions.clone();
                let mut b = button.role(Role::Button);
                if active {
                    b = b
                        .hover(move |s| s.bg(colors.subtle_fill_secondary))
                        .active(move |s| s.bg(colors.subtle_fill_tertiary))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            pointer.pointer(part, w, cx)
                        })
                        .on_click(move |ev, w, cx| {
                            if matches!(ev, gpui::ClickEvent::Keyboard(_)) {
                                return;
                            }
                            cb.select(part, target, w, cx)
                        });
                    if focus_on(part) {
                        b = b.child(focus_ring_overlay(
                            metrics::CORNER_RADIUS,
                            0.,
                            colors.focus_stroke_outer,
                            colors.focus_stroke_inner,
                        ))
                    }
                } else {
                    b = b.a11y_synthetic_children(|s| s.parent_node().set_disabled());
                }
                b
            };
        let nav_button = |index: usize| -> Option<AnyElement> {
            let (suffix, glyph, label) = [
                ("first", "Previous", "First page"),
                ("prev", "ChevronLeft", "Previous page"),
                ("next", "ChevronRight", "Next page"),
                ("last", "Next", "Last page"),
            ][index];
            let status = nav[index];
            if status == PagerNavState::Hidden {
                return None;
            }
            let mut b = div()
                .id(ElementId::Name(format!("{id_str}-{suffix}").into()))
                .relative()
                .size(px(NAV_SIZE))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0();
            if let Some(style) = &self.styles[index] {
                b.style().refine(style.as_ref());
            }
            if status == PagerNavState::Invisible {
                return Some(b.invisible().into_any_element());
            }
            let active = status == PagerNavState::Enabled;
            b = b
                .aria_label(label)
                .child(font_icon(glyph).size(14.).color(if active {
                    colors.text_primary
                } else {
                    colors.text_disabled
                }));
            let button = make_button(Part::Nav(index), targets[index], b, active);
            Some(
                with_tooltip(format!("{id_str}-{suffix}-tip"), button, label)
                    .enabled(active)
                    .into_any_element(),
            )
        };
        let (down, up) = (state.clone(), state.clone());
        let mut row = div()
            .id(self.id)
            .capture_any_mouse_down(move |_, w, _| {
                if down.keyboard_focus.replace(false) {
                    w.refresh();
                }
            })
            .capture_any_mouse_up(move |_, w, _| {
                if up.keyboard_focus.replace(false) {
                    w.refresh();
                }
            })
            .flex()
            .items_center()
            .track_focus(&state.focus.clone().tab_stop(!parts.is_empty()))
            .children(nav_button(0))
            .children(nav_button(1));
        let label_fg = if input_enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        if panel {
            let destination = Rc::new(Cell::new(None));
            let mut group = div()
                .relative()
                .min_h(px(20.))
                .self_stretch()
                .flex()
                .gap(px(PAGER_SPACING));
            #[cfg(feature = "test-support")]
            {
                group = group.child(crate::anchor_bounds_tracker(key));
            }
            for cell in settings.number_panel_items {
                match cell {
                    PagerCell::Ellipsis => {
                        group = group.child(
                            div()
                                .w(px(20.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(font_icon("More").size(20.).color(label_fg)),
                        )
                    }
                    PagerCell::Page(n) => {
                        let selected = n - 1 == cur;
                        let mut b = div()
                            .id(ElementId::Name(format!("{id_str}-p-{n}").into()))
                            .relative()
                            .min_w(px(PAGE_MIN_WIDTH))
                            .min_h(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .text_size(px(metrics::FONT_SIZE_DEFAULT))
                            .text_color(label_fg)
                            .aria_label(format!("Page {n}"))
                            .aria_position_in_set(n - 1)
                            .aria_selected(selected)
                            .child(n.to_string());
                        if !self.unbounded {
                            b = b.aria_size_of_set(total);
                        }
                        if selected {
                            let target = destination.clone();
                            b = b.child(
                                canvas(
                                    move |bounds, _, _| target.set(Some(bounds)),
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            );
                        }
                        group = group.child(make_button(Part::Page(n - 1), n - 1, b, input_enabled))
                    }
                }
            }
            // Measure the actual cell after layout, including wide numbers and folded
            // ranges. Keep the translation local so scrolling the host never animates it.
            let indicator = state.clone();
            row = row.child(
                group.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, w, cx| {
                            let Some(mut rect) = destination.get() else {
                                return;
                            };
                            let animator = FluentAnimator::global(cx);
                            let (offset, moving) = reposition(
                                &mut indicator.indicator.borrow_mut(),
                                (rect.origin.x - bounds.origin.x).into(),
                                animator.now(),
                                animator.animations_enabled(),
                            );
                            if moving {
                                FluentAnimator::schedule_frame(w, cx);
                            }
                            rect.origin.x = bounds.origin.x + px(offset);
                            rect.origin.y = bounds.bottom() - px(2.);
                            rect.size.height = px(2.);
                            w.paint_quad(fill(rect, colors.accent_default).corner_radii(px(1.)));
                        },
                    )
                    .absolute()
                    .inset_0(),
                ),
            );
        } else {
            let cb = actions.clone();
            let picker = if combo {
                let first = *settings.pages.start() - 1;
                let open = state.clone();
                let chosen = state.clone();
                combo_box(
                    ElementId::Name(format!("{id_str}-combo").into()),
                    settings.pages.map(|n| n.to_string()),
                )
                .selected(settings.selected_page_index.map(|idx| idx - first))
                .open(state.combo_open.get())
                .enabled(input_enabled)
                .width(80.)
                .on_toggle(move |v, w, _| {
                    open.combo_open.set(v);
                    w.refresh()
                })
                .on_select(move |i, w, cx| {
                    chosen.combo_open.set(false);
                    cb.select(Part::Page(i + first), i + first, w, cx);
                    w.refresh();
                })
                .into_any_element()
            } else {
                number_box(
                    ElementId::Name(format!("{id_str}-numbox").into()),
                    (cur + 1).min(total) as f64,
                )
                .range(if total == 0 { 0. } else { 1. }, total as f64)
                .precision(0)
                .large_change(5.)
                .enabled(input_enabled)
                .width(64.)
                .on_change(move |v, w, cx| {
                    if v.is_finite() {
                        let page = (v.round() as usize).saturating_sub(1);
                        cb.select(Part::Page(page), page, w, cx)
                    }
                })
                .into_any_element()
            };
            let label = |s: SharedString, right: f32| {
                div()
                    .ml(px(5.))
                    .mr(px(right))
                    .text_size(px(metrics::FONT_SIZE_DEFAULT))
                    .text_color(label_fg)
                    .child(s)
            };
            if !self.prefix.is_empty() {
                row = row.child(label(self.prefix, 5.));
            }
            row = row.child(picker);
            if !self.unbounded {
                if !self.suffix.is_empty() {
                    row = row.child(label(self.suffix, 0.));
                }
                row = row.child(label(total.to_string().into(), 5.));
            }
        }
        row = row.children(nav_button(2)).children(nav_button(3));
        if enabled && !parts.is_empty() {
            row = row.on_key_down(move |ev: &KeyDownEvent, w, cx| {
                if !state.focus.is_focused(w) {
                    return;
                }
                let i = parts
                    .iter()
                    .position(|(p, _)| Some(*p) == state.focused.get())
                    .unwrap_or(0);
                let last = parts.len() - 1;
                let index = match ev.keystroke.key.as_str() {
                    "home" => 0,
                    "end" => last,
                    "left" => i.saturating_sub(1),
                    "right" => (i + 1).min(last),
                    "enter" | "space" => {
                        actions.select(parts[i].0, parts[i].1, w, cx);
                        i
                    }
                    _ => return,
                };
                state.focused.set(Some(parts[index].0));
                state.keyboard_focus.set(true);
                cx.stop_propagation();
                w.refresh();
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
    fn indicator_retargets_from_the_visible_position_and_honors_reduced_motion() {
        let mut tween = MotionTween::default();
        assert_eq!(reposition(&mut tween, 37., 0., true), (37., false));
        assert_eq!(reposition(&mut tween, 111., 1., true), (37., true));
        let (mid, moving) = reposition(&mut tween, 111., 1.040, true);
        assert!(moving && mid > 37. && mid < 111.);
        assert_eq!(reposition(&mut tween, 0., 1.040, true), (mid, true));
        assert_eq!(reposition(&mut tween, 0., 1.408, true), (0., false));
        assert_eq!(reposition(&mut tween, 74., 2., false), (74., false));
    }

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
