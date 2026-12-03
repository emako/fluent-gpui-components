use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FocusHandle, FontWeight, Global, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, RenderOnce, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, relative,
};

use crate::controls::basic_input::Button;
use crate::controls::layout::scroll_viewer;
use crate::controls::primitives::{
    hairline_px, inner_border_stroke_layer, inner_border_surface_layer,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, ease_out_cubic};
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type PathCallback = Rc<dyn Fn(Vec<usize>, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 `ListBox` inline list control ported from `vendor/fluxent`
/// (`flux_listbox_record`, `listbox_item_fill`, `list_item_apply_chrome`).
///
/// Unlike `ListView`, `ListBox` has no selection indicator pill: rows are
/// flush full-width rectangles inside a rounded `list_box_bg` surface, and
/// selection fills the row with `accent_default` at WinUI's 0.6 / 0.8 / 0.9
/// opacities (`0x99` / `0xcc` / `0xe6`).
#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    items: Vec<SharedString>,
    selected: Option<usize>,
    bordered: bool,
    height: Option<f32>,
    max_height: Option<f32>,
    item_height: f32,
    on_select: Option<IndexCallback>,
}

impl ListBox {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            bordered: true,
            height: None,
            max_height: None,
            item_height: 40.0,
            on_select: None,
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h.max(1.0));
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_height = Some(h.max(1.0));
        self
    }

    pub fn item_height(mut self, h: f32) -> Self {
        self.item_height = h.max(1.0);
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

fn list_accent_alpha(accent: Hsla, alpha: u8) -> Hsla {
    Hsla {
        a: alpha as f32 / 255.0,
        ..accent
    }
}

impl RenderOnce for ListBox {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let sel_rest_bg = list_accent_alpha(colors.accent_default, 0x99);
        let sel_hover_bg = list_accent_alpha(colors.accent_default, 0xcc);
        let sel_press_bg = list_accent_alpha(colors.accent_default, 0xe6);
        let text_primary = colors.text_primary;
        let selected = self.selected;
        let item_height = self.item_height;
        let on_select = self.on_select;

        let mut rows = div().w_full().flex().flex_col();

        for (i, item) in self.items.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let cb = on_select.clone();
            let (rest, hov, press) = if is_sel {
                (sel_rest_bg, sel_hover_bg, sel_press_bg)
            } else {
                (gpui::transparent_black(), hover_bg, press_bg)
            };
            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-li-{i}").into()))
                .w_full()
                .h(px(item_height))
                .pl(px(12.0))
                .pt(px(9.0))
                .pr(px(12.0))
                .pb(px(12.0))
                .flex()
                .flex_col()
                .justify_center()
                .cursor_pointer()
                .bg(rest)
                .hover(move |s| s.bg(hov))
                .active(move |s| s.bg(press))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .child(item),
                );
            if let Some(cb) = cb {
                row = row.on_click(move |_, w, cx| cb(i, w, cx));
            }
            rows = rows.child(row);
        }

        let bg = if self.bordered {
            colors.list_box_bg
        } else {
            colors.layer_default
        };
        let radius = px(metrics::CORNER_RADIUS);
        let shell = div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .bg(bg)
            .overflow_hidden();

        if let Some(h) = self.height {
            shell.h(px(h)).child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .h(h)
                    .child(rows),
            )
        } else if let Some(h) = self.max_height {
            shell.child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .max_h(h)
                    .child(rows),
            )
        } else {
            shell.child(rows)
        }
    }
}

pub fn list_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ListBox {
    ListBox::new(id, items).bordered(true)
}

/// Grid tile descriptor for `GridView` / `ItemsView`.
#[derive(Clone, Debug)]
pub struct GridTile {
    pub title: SharedString,
    pub subtitle: SharedString,
    pub icon: SharedString,
}

impl GridTile {
    pub fn new(
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
        icon: impl Into<SharedString>,
    ) -> Self {
        Self {
            title: title.into(),
            subtitle: subtitle.into(),
            icon: icon.into(),
        }
    }
}

/// WinUI 3 `GridView` tile collection with accent selection outline and badge.
#[derive(IntoElement)]
pub struct GridView {
    id: ElementId,
    tiles: Vec<GridTile>,
    selected: Option<usize>,
    tile_width: f32,
    on_select: Option<IndexCallback>,
}

impl GridView {
    pub fn new(id: impl Into<ElementId>, tiles: Vec<GridTile>) -> Self {
        Self {
            id: id.into(),
            tiles,
            selected: None,
            tile_width: 156.0,
            on_select: None,
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn tile_width(mut self, width: f32) -> Self {
        self.tile_width = width;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for GridView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.ctrl_fill_secondary;
        let accent = colors.accent_default;
        let on_accent = colors.text_on_accent_primary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let selected = self.selected;
        let on_select = self.on_select;

        let mut grid = div().id(self.id).w_full().flex().flex_wrap().gap(px(12.0));
        for (i, tile) in self.tiles.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let cb = on_select.clone();
            let mut card = div()
                .id(ElementId::Name(format!("{id_str}-tile-{i}").into()))
                .relative()
                .w(px(self.tile_width))
                .p(px(14.0))
                .rounded(px(metrics::CARD_CORNER_RADIUS))
                .bg(colors.card_bg_default)
                .border_2()
                .border_color(if is_sel {
                    accent
                } else {
                    colors.card_stroke_default
                })
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(font_icon(tile.icon).size(22.0).color(accent))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(text_primary)
                        .child(tile.title),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(text_secondary)
                        .child(tile.subtitle),
                );
            if is_sel {
                card = card.child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .size(px(18.0))
                        .rounded_full()
                        .bg(accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(font_icon("CheckMark").size(10.0).color(on_accent)),
                );
            }
            if let Some(cb) = cb {
                card = card.on_click(move |_, w, cx| cb(i, w, cx));
            }
            grid = grid.child(card);
        }
        grid
    }
}

pub fn grid_view(id: impl Into<ElementId>, tiles: Vec<GridTile>) -> GridView {
    GridView::new(id, tiles)
}

/// Navigation button visibility for `PipsPager`, ported from `XtkPipsNavVis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PipsNavVisibility {
    Collapsed,
    Visible,
    #[default]
    OnHover,
}

const PIP_MAIN: f32 = 24.0;
const PIP_CROSS: f32 = 12.0;
const PIP_NAV: f32 = 24.0;

#[derive(Default)]
struct PipsRuntimeState {
    hovered: bool,
    hover_pip: Option<usize>,
    pressed_pip: Option<usize>,
    hover_nav: u8,   // 0=none, 1=prev, 2=next
    pressed_nav: u8, // 0=none, 1=prev, 2=next
}

#[derive(Default)]
struct PipsPagerStore {
    states: HashMap<u64, PipsRuntimeState>,
}

impl Global for PipsPagerStore {}

impl PipsPagerStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn entry(key: u64, cx: &mut App) -> &mut PipsRuntimeState {
        Self::ensure(cx);
        cx.global_mut::<Self>().states.entry(key).or_default()
    }
}

/// WinUI 3 `PipsPager` dot indicator strip ported from
/// `vendor/fluxent/src/controls/behavior/flux_pips_pager.c` and
/// `vendor/fluxent/src/controls/draw/flux_pager_record.c`.
#[derive(IntoElement)]
pub struct PipsPager {
    id: ElementId,
    count: usize,
    selected: usize,
    max_visible: Option<usize>,
    vertical: bool,
    nav_visibility: PipsNavVisibility,
    on_select: Option<IndexCallback>,
}

impl PipsPager {
    pub fn new(id: impl Into<ElementId>, count: usize, selected: usize) -> Self {
        let n = count.max(1);
        Self {
            id: id.into(),
            count: n,
            selected: selected.min(n - 1),
            max_visible: None,
            vertical: false,
            nav_visibility: PipsNavVisibility::OnHover,
            on_select: None,
        }
    }

    pub fn max_visible(mut self, max_visible: usize) -> Self {
        self.max_visible = Some(max_visible.max(1));
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn nav_visibility(mut self, vis: PipsNavVisibility) -> Self {
        self.nav_visibility = vis;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PipsPager {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let cur = self.selected;
        let n = self.count;
        let visible = self.max_visible.unwrap_or(n).min(n).max(1);
        let window_start = cur.saturating_sub(visible / 2).min(n.saturating_sub(visible));
        let vertical = self.vertical;
        let nav_vis = self.nav_visibility;
        let on_select = self.on_select;

        PipsPagerStore::ensure(cx);
        let (container_hovered, hover_pip, pressed_pip, hover_nav, pressed_nav) = {
            let st = cx
                .global::<PipsPagerStore>()
                .states
                .get(&key);
            st.map(|s| {
                (
                    s.hovered,
                    s.hover_pip,
                    s.pressed_pip,
                    s.hover_nav,
                    s.pressed_nav,
                )
            })
            .unwrap_or((false, None, None, 0, 0))
        };

        let nav_reserved = nav_vis != PipsNavVisibility::Collapsed;
        let show_nav = nav_reserved
            && n > 1
            && (nav_vis == PipsNavVisibility::Visible || container_hovered);
        let prev_enabled = cur > 0;
        let next_enabled = cur + 1 < n;

        let make_nav_btn = |is_next: bool| {
            let nav_id: u8 = if is_next { 2 } else { 1 };
            let enabled = if is_next { next_enabled } else { prev_enabled };
            let visible_glyph = show_nav && (enabled || nav_vis == PipsNavVisibility::Visible);
            let hovered = hover_nav == nav_id;
            let pressed = hovered && pressed_nav == nav_id;
            let glyph = match (vertical, is_next) {
                (false, false) => "CaretSolidLeft",
                (false, true) => "CaretSolidRight",
                (true, false) => "CaretSolidUp",
                (true, true) => "CaretSolidDown",
            };
            let fg = if !enabled {
                colors.ctrl_strong_fill_disabled
            } else if hovered || pressed {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };
            let size = if enabled && pressed { 7.0 } else { 8.0 };

            let mut btn = div()
                .id(ElementId::Name(
                    format!("{id_str}-{}", if is_next { "next" } else { "prev" }).into(),
                ))
                .size(px(PIP_NAV))
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |h, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if *h {
                        st.hover_nav = nav_id;
                    } else if st.hover_nav == nav_id {
                        st.hover_nav = 0;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    PipsPagerStore::entry(key, cx).pressed_nav = nav_id;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_nav == nav_id {
                        st.pressed_nav = 0;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_nav == nav_id {
                        st.pressed_nav = 0;
                        w.refresh();
                    }
                });

            if visible_glyph {
                if enabled {
                    btn = btn.cursor_pointer();
                    if let Some(ref cb) = on_select {
                        let cb = cb.clone();
                        let target = if is_next { cur + 1 } else { cur - 1 };
                        btn = btn.on_click(move |_, w, cx| cb(target, w, cx));
                    }
                }
                btn = btn.child(font_icon(glyph).size(size).color(fg));
            }
            btn
        };

        let mut root = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .on_hover(move |h, w, cx| {
                let st = PipsPagerStore::entry(key, cx);
                st.hovered = *h;
                if !*h {
                    st.hover_pip = None;
                    st.hover_nav = 0;
                }
                w.refresh();
            });
        root = if vertical {
            root.flex_col().w(px(PIP_MAIN))
        } else {
            root.flex_row().h(px(PIP_MAIN))
        };

        if nav_reserved {
            root = root.child(make_nav_btn(false));
        }

        for offset in 0..visible {
            let idx = window_start + offset;
            let is_sel = idx == cur;
            let is_hov = hover_pip == Some(idx);
            let is_press = is_hov && pressed_pip == Some(idx);
            let dot_size = if !is_press && (is_sel || is_hov) {
                6.0
            } else {
                4.0
            };
            let dot_color = if is_hov || is_press {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };

            let mut slot = div()
                .id(ElementId::Name(format!("{id_str}-pip-{idx}").into()))
                .w(px(if vertical { PIP_MAIN } else { PIP_CROSS }))
                .h(px(if vertical { PIP_CROSS } else { PIP_MAIN }))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_hover(move |h, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if *h {
                        st.hover_pip = Some(idx);
                    } else if st.hover_pip == Some(idx) {
                        st.hover_pip = None;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    PipsPagerStore::entry(key, cx).pressed_pip = Some(idx);
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_pip == Some(idx) {
                        st.pressed_pip = None;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_pip == Some(idx) {
                        st.pressed_pip = None;
                        w.refresh();
                    }
                })
                .child(div().size(px(dot_size)).rounded_full().bg(dot_color));

            if let Some(ref cb) = on_select {
                let cb = cb.clone();
                slot = slot.on_click(move |_, w, cx| cb(idx, w, cx));
            }
            root = root.child(slot);
        }

        if nav_reserved {
            root = root.child(make_nav_btn(true));
        }

        root
    }
}

pub fn pips_pager(id: impl Into<ElementId>, count: usize, selected: usize) -> PipsPager {
    PipsPager::new(id, count, selected)
}

const FLIP_ANIM_SECS: f64 = 0.350;
const FLIP_WHEEL_GATE_SECS: f64 = 0.200;
const FLIP_BUTTONS_ALIVE_SECS: f64 = 3.0;
const FLIP_BTN_W: f32 = 16.0;
const FLIP_BTN_H: f32 = 38.0;
const FLIP_BTN_MARGIN: f32 = 1.0;

struct FlipViewRuntimeState {
    selected: usize,
    offset_pages: f32,
    anim_from: f32,
    anim_to: f32,
    anim_start: f64,
    anim: bool,
    pointer_activity: f64,
    hovered: bool,
    hover_btn: u8,   // 0=none, 1=prev, 2=next
    pressed_btn: u8, // 0=none, 1=prev, 2=next
    last_wheel: f64,
    wheel_sign: i32,
    focus_handle: FocusHandle,
}

#[derive(Default)]
struct FlipViewStore {
    states: HashMap<u64, FlipViewRuntimeState>,
}

impl Global for FlipViewStore {}

impl FlipViewStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn get_or_init(key: u64, selected: usize, cx: &mut App) -> &mut FlipViewRuntimeState {
        Self::ensure(cx);
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus_handle = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                FlipViewRuntimeState {
                    selected,
                    offset_pages: selected as f32,
                    anim_from: selected as f32,
                    anim_to: selected as f32,
                    anim_start: 0.0,
                    anim: false,
                    pointer_activity: -1000.0,
                    hovered: false,
                    hover_btn: 0,
                    pressed_btn: 0,
                    last_wheel: -1000.0,
                    wheel_sign: 0,
                    focus_handle,
                },
            );
        }
        cx.global_mut::<Self>().states.get_mut(&key).unwrap()
    }

    fn schedule_hide_check(window: &mut Window, cx: &mut App) {
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(3050))
                    .await;
                let _ = cx.update(|window, _cx| {
                    window.refresh();
                });
            })
            .detach();
    }
}

/// WinUI 3 `FlipView` carousel ported 1:1 from
/// `vendor/fluxent/src/controls/behavior/flux_flip_view.c` and
/// `vendor/fluxent/src/controls/draw/flux_flip_view.c`:
/// - 350ms cubic ease-out (`1 - (1 - t)^3`) sliding transition for adjacent pages,
///   instant jump for non-adjacent pages (matching `flip_go`).
/// - Hover / 3s-activity overlay navigation arrows (`16x38px`, `1px` edge margin,
///   `CaretSolid` `8px`/`7px` pressed glyph, no border, hidden at boundary).
/// - 200ms direction-gated mouse wheel flipping and keyboard arrow/Home/End navigation.
#[derive(IntoElement)]
pub struct FlipView {
    id: ElementId,
    slide_count: usize,
    selected: usize,
    width: Option<f32>,
    height: f32,
    vertical: bool,
    pages: Vec<AnyElement>,
    content: Option<AnyElement>,
    on_change: Option<IndexCallback>,
}

impl FlipView {
    pub fn new(id: impl Into<ElementId>, slide_count: usize, selected: usize) -> Self {
        let n = slide_count.max(1);
        Self {
            id: id.into(),
            slide_count: n,
            selected: selected.min(n - 1),
            width: None,
            height: 300.0,
            vertical: false,
            pages: Vec::new(),
            content: None,
            on_change: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn page(mut self, page: impl IntoElement) -> Self {
        self.pages.push(page.into_any_element());
        self.slide_count = self.pages.len().max(1);
        self.selected = self.selected.min(self.slide_count - 1);
        self
    }

    pub fn pages(mut self, pages: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.pages = pages.into_iter().map(IntoElement::into_any_element).collect();
        self.slide_count = self.pages.len().max(1);
        self.selected = self.selected.min(self.slide_count - 1);
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for FlipView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let n = if !self.pages.is_empty() {
            self.pages.len()
        } else {
            self.slide_count.max(1)
        };
        let cur = self.selected.min(n - 1);
        let vertical = self.vertical;
        let height = self.height;
        let on_change = self.on_change;

        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let (offset_pages, show_nav, hover_btn, pressed_btn, focus_handle, need_frame) = {
            let st = FlipViewStore::get_or_init(key, cur, cx);

            // Sample ongoing animation before handling selection change so retargeting
            // begins seamlessly from the current visual position.
            if st.anim {
                let t = ((now - st.anim_start) / FLIP_ANIM_SECS) as f32;
                if t >= 1.0 {
                    st.offset_pages = st.anim_to;
                    st.anim = false;
                } else {
                    let e = ease_out_cubic(t);
                    st.offset_pages = st.anim_from + (st.anim_to - st.anim_from) * e;
                }
            }

            if st.selected != cur {
                let adjacent = cur.abs_diff(st.selected) == 1;
                st.selected = cur;
                let target = cur as f32;
                if adjacent && animate {
                    st.anim_from = st.offset_pages;
                    st.anim_to = target;
                    st.anim_start = now;
                    st.anim = true;
                } else {
                    st.offset_pages = target;
                    st.anim = false;
                }
            }

            let buttons_alive = (now - st.pointer_activity) < FLIP_BUTTONS_ALIVE_SECS;
            (
                st.offset_pages,
                st.hovered || buttons_alive,
                st.hover_btn,
                st.pressed_btn,
                st.focus_handle.clone(),
                st.anim,
            )
        };

        if need_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        let prev_enabled = cur > 0 && n > 1;
        let next_enabled = cur + 1 < n && n > 1;

        let make_overlay_nav = |is_next: bool| {
            let btn_id: u8 = if is_next { 2 } else { 1 };
            let is_hov = hover_btn == btn_id;
            let is_press = is_hov && pressed_btn == btn_id;
            let fg = if is_hov || is_press {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };
            let glyph = match (vertical, is_next) {
                (false, false) => "CaretSolidLeft",
                (false, true) => "CaretSolidRight",
                (true, false) => "CaretSolidUp",
                (true, true) => "CaretSolidDown",
            };
            let glyph_size = if is_press { 7.0 } else { 8.0 };

            let mut btn = div()
                .id(ElementId::Name(
                    format!("{id_str}-{}", if is_next { "next" } else { "prev" }).into(),
                ))
                .absolute()
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(colors.flip_nav_bg_default)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_hover(move |h, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if *h {
                        st.hover_btn = btn_id;
                        st.pointer_activity = now;
                    } else if st.hover_btn == btn_id {
                        st.hover_btn = 0;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    st.pressed_btn = btn_id;
                    st.pointer_activity = now;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if st.pressed_btn == btn_id {
                        st.pressed_btn = 0;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if st.pressed_btn == btn_id {
                        st.pressed_btn = 0;
                        w.refresh();
                    }
                })
                .child(font_icon(glyph).size(glyph_size).color(fg));

            btn = if !vertical {
                let top_y = ((height - FLIP_BTN_H) * 0.5).max(0.0);
                let b = btn.w(px(FLIP_BTN_W)).h(px(FLIP_BTN_H)).top(px(top_y));
                if is_next {
                    b.right(px(FLIP_BTN_MARGIN))
                } else {
                    b.left(px(FLIP_BTN_MARGIN))
                }
            } else {
                let b = btn
                    .w(px(FLIP_BTN_H))
                    .h(px(FLIP_BTN_W))
                    .left(relative(0.5))
                    .ml(px(-FLIP_BTN_H * 0.5));
                if is_next {
                    b.bottom(px(FLIP_BTN_MARGIN))
                } else {
                    b.top(px(FLIP_BTN_MARGIN))
                }
            };

            if let Some(ref cb) = on_change {
                let cb = cb.clone();
                let target = if is_next { cur + 1 } else { cur - 1 };
                btn = btn.on_click(move |_, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    st.pressed_btn = 0;
                    st.pointer_activity = now;
                    cb(target, w, cx);
                });
            }
            btn
        };

        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .bg(colors.flip_view_bg)
            .h(px(height))
            .track_focus(&focus_handle)
            .on_hover(move |h, w, cx| {
                let now = FluentAnimator::global(cx).now();
                let st = FlipViewStore::get_or_init(key, cur, cx);
                st.hovered = *h;
                if *h {
                    st.pointer_activity = now;
                } else {
                    st.hover_btn = 0;
                    st.pressed_btn = 0;
                    FlipViewStore::schedule_hide_check(w, cx);
                }
                w.refresh();
            })
            .on_mouse_move(move |_: &MouseMoveEvent, w, cx| {
                let now = FluentAnimator::global(cx).now();
                let st = FlipViewStore::get_or_init(key, cur, cx);
                let was_alive = (now - st.pointer_activity) < FLIP_BUTTONS_ALIVE_SECS;
                st.pointer_activity = now;
                if !was_alive {
                    w.refresh();
                }
            });

        root = if let Some(w) = self.width {
            root.w(px(w))
        } else {
            root.w_full()
        };

        // Click to focus for keyboard arrow navigation.
        {
            let fh = focus_handle.clone();
            root = root.on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                w.focus(&fh, cx);
            });
        }

        // Mouse wheel flipping with 200ms same-direction gate (flux_flip_handle_wheel).
        if let Some(ref cb) = on_change {
            let cb_wheel = cb.clone();
            root = root.on_scroll(move |ev: &ScrollEvent, w, cx| {
                let wheel_y = match ev.delta {
                    ScrollDelta::Lines(pt) => pt.y,
                    ScrollDelta::Pixels(pt) => f32::from(pt.y),
                };
                if wheel_y == 0.0 {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let sign = if wheel_y < 0.0 { -1 } else { 1 };
                let can_flip = {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    let ok = sign != st.wheel_sign
                        || (now - st.last_wheel) >= FLIP_WHEEL_GATE_SECS;
                    st.wheel_sign = sign;
                    st.last_wheel = now;
                    ok
                };
                if !can_flip {
                    cx.stop_propagation();
                    return;
                }
                let target = if wheel_y < 0.0 {
                    cur.checked_add(1).filter(|&i| i < n)
                } else {
                    cur.checked_sub(1)
                };
                if let Some(target) = target {
                    cb_wheel(target, w, cx);
                    cx.stop_propagation();
                }
            });

            // Keyboard arrow / Home / End navigation (flip_key).
            let cb_key = cb.clone();
            root = root.on_key_down(move |ev: &KeyDownEvent, w, cx| {
                let prev_key = if vertical { "up" } else { "left" };
                let next_key = if vertical { "down" } else { "right" };
                let target = match ev.keystroke.key.as_str() {
                    k if k == prev_key => cur.checked_sub(1),
                    k if k == next_key => cur.checked_add(1).filter(|&i| i < n),
                    "home" => Some(0).filter(|&i| i != cur),
                    "end" => Some(n - 1).filter(|&i| i != cur),
                    _ => return,
                };
                let now = FluentAnimator::global(cx).now();
                FlipViewStore::get_or_init(key, cur, cx).pointer_activity = now;
                FlipViewStore::schedule_hide_check(w, cx);
                if let Some(target) = target {
                    cb_key(target, w, cx);
                } else {
                    w.refresh();
                }
                cx.stop_propagation();
            });
        }

        // Sliding page strip
        if !self.pages.is_empty() {
            for (i, page) in self.pages.into_iter().enumerate() {
                let rel_offset = i as f32 - offset_pages;
                let slide = if vertical {
                    div()
                        .absolute()
                        .left_0()
                        .top(relative(rel_offset))
                        .w_full()
                        .h_full()
                        .child(page)
                } else {
                    div()
                        .absolute()
                        .top_0()
                        .left(relative(rel_offset))
                        .w_full()
                        .h_full()
                        .child(page)
                };
                root = root.child(slide);
            }
        } else if let Some(content) = self.content {
            root = root.child(
                div()
                    .w_full()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            );
        }

        // Hover / activity overlay navigation arrows
        if show_nav {
            if prev_enabled {
                root = root.child(make_overlay_nav(false));
            }
            if next_enabled {
                root = root.child(make_overlay_nav(true));
            }
        }

        root
    }
}

pub fn flip_view(id: impl Into<ElementId>, slide_count: usize, selected: usize) -> FlipView {
    FlipView::new(id, slide_count, selected)
}

/// Recursive `TreeNode` model matching `oxent::TreeNode`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeNode {
    pub text: String,
    pub icon: Option<String>,
    pub expanded: bool,
    pub disabled: bool,
    pub checked: bool,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Default::default()
        }
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }

    pub fn toggle_at_path(roots: &mut [TreeNode], path: &[usize]) {
        if let Some((&first, rest)) = path.split_first() {
            if let Some(node) = roots.get_mut(first) {
                if rest.is_empty() {
                    node.expanded = !node.expanded;
                } else {
                    Self::toggle_at_path(&mut node.children, rest);
                }
            }
        }
    }
}

/// WinUI 3 `TreeView` recursive hierarchical control.
#[derive(IntoElement)]
pub struct TreeView {
    id: ElementId,
    nodes: Vec<TreeNode>,
    selected_path: Option<Vec<usize>>,
    on_toggle: Option<PathCallback>,
    on_select: Option<PathCallback>,
}

impl TreeView {
    pub fn new(id: impl Into<ElementId>, nodes: Vec<TreeNode>) -> Self {
        Self {
            id: id.into(),
            nodes,
            selected_path: None,
            on_toggle: None,
            on_select: None,
        }
    }

    pub fn selected_path(mut self, path: Option<Vec<usize>>) -> Self {
        self.selected_path = path;
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TreeView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;

        fn flatten(
            nodes: &[TreeNode],
            prefix: &mut Vec<usize>,
            out: &mut Vec<(Vec<usize>, usize, TreeNode)>,
        ) {
            for (i, node) in nodes.iter().enumerate() {
                prefix.push(i);
                let depth = prefix.len() - 1;
                out.push((prefix.clone(), depth, node.clone()));
                if node.expanded && !node.children.is_empty() {
                    flatten(&node.children, prefix, out);
                }
                prefix.pop();
            }
        }

        let mut flat = Vec::new();
        let mut prefix = Vec::new();
        flatten(&self.nodes, &mut prefix, &mut flat);

        let mut tree = div()
            .id(self.id)
            .relative()
            .w_full()
            .p(px(6.0))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(inner_border_surface_layer(
                colors.layer_default,
                colors.card_stroke_default,
                Corners::all(px(metrics::CARD_CORNER_RADIUS)),
                Edges::all(true),
            ));

        for (idx, (path, depth, node)) in flat.into_iter().enumerate() {
            let is_sel = self.selected_path.as_ref() == Some(&path);
            let has_kids = !node.children.is_empty();
            let p_tog = path.clone();
            let p_sel = path;
            let on_tog = self.on_toggle.clone();
            let on_sel = self.on_select.clone();

            let mut chev = div()
                .id(ElementId::Name(format!("{id_str}-chev-{idx}").into()))
                .size(px(22.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center();

            if has_kids {
                chev = chev.cursor_pointer().hover(move |s| s.bg(hover_bg)).child(
                    font_icon(if node.expanded {
                        "ChevronDown"
                    } else {
                        "ChevronRight"
                    })
                    .size(10.0)
                    .color(text_secondary),
                );
                if let Some(cb) = on_tog {
                    chev = chev.on_click(move |_, w, cx| {
                        cx.stop_propagation();
                        cb(p_tog.clone(), w, cx);
                    });
                }
            }

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-tn-{idx}").into()))
                .h(px(32.0))
                .pl(px(8.0 + depth as f32 * 20.0))
                .pr(px(10.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .bg(if is_sel {
                    hover_bg
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .child(div().w(px(3.0)).h(px(14.0)).rounded_full().bg(if is_sel {
                    accent
                } else {
                    gpui::transparent_black()
                }))
                .child(chev);

            if let Some(icon) = node.icon {
                row = row.child(font_icon(icon).size(14.0).color(text_primary));
            }
            row = row.child(
                div()
                    .text_size(px(13.0))
                    .text_color(text_primary)
                    .child(node.text),
            );
            if let Some(cb) = on_sel {
                row = row.on_click(move |_, w, cx| cb(p_sel.clone(), w, cx));
            }
            tree = tree.child(row);
        }

        tree
    }
}

pub fn tree_view(id: impl Into<ElementId>, nodes: Vec<TreeNode>) -> TreeView {
    TreeView::new(id, nodes)
}

/// Sort direction for `DetailsHeader`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDir {
    #[default]
    Ascending,
    Descending,
}

/// Column definition for `DetailsHeader`.
#[derive(Clone, Debug)]
pub struct DetailsColumn {
    pub label: SharedString,
    pub width: f32,
}

impl DetailsColumn {
    pub fn new(label: impl Into<SharedString>, width: f32) -> Self {
        Self {
            label: label.into(),
            width,
        }
    }
}

/// WinUI 3 / Explorer-style sortable `DetailsHeader` + rows.
#[derive(IntoElement)]
pub struct DetailsHeader {
    id: ElementId,
    columns: Vec<DetailsColumn>,
    rows: Vec<Vec<SharedString>>,
    sort_col: usize,
    sort_dir: SortDir,
    on_sort: Option<IndexCallback>,
}

impl DetailsHeader {
    pub fn new(
        id: impl Into<ElementId>,
        columns: Vec<DetailsColumn>,
        rows: Vec<Vec<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            columns,
            rows,
            sort_col: 0,
            sort_dir: SortDir::Ascending,
            on_sort: None,
        }
    }

    pub fn sort(mut self, col: usize, dir: SortDir) -> Self {
        self.sort_col = col;
        self.sort_dir = dir;
        self
    }

    pub fn on_sort(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_sort = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for DetailsHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let border = colors.divider_stroke_default;
        let sort_col = self.sort_col;
        let sort_dir = self.sort_dir;
        let on_sort = self.on_sort;

        let mut header_row = div()
            .w_full()
            .h(px(36.0))
            .px(px(12.0))
            .bg(colors.layer_alt)
            .border_b_1()
            .border_color(border)
            .flex()
            .items_center()
            .gap(px(12.0));

        for (ci, col) in self.columns.iter().enumerate() {
            let is_sorted = ci == sort_col;
            let cb = on_sort.clone();
            let mut cell = div()
                .id(ElementId::Name(format!("{id_str}-col-{ci}").into()))
                .w(px(col.width))
                .h(px(28.0))
                .px(px(6.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_sorted {
                            text_primary
                        } else {
                            text_secondary
                        })
                        .child(col.label.clone()),
                );
            if is_sorted {
                cell = cell.child(
                    font_icon(if sort_dir == SortDir::Ascending {
                        "ChevronUp"
                    } else {
                        "ChevronDown"
                    })
                    .size(9.0)
                    .color(colors.accent_default),
                );
            }
            if let Some(cb) = cb {
                cell = cell.on_click(move |_, w, cx| cb(ci, w, cx));
            }
            header_row = header_row.child(cell);
        }

        let radius = px(metrics::CARD_CORNER_RADIUS);
        let mut table = div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(inner_border_surface_layer(
                colors.layer_default,
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ))
            .child(header_row);

        for (ri, row_vals) in self.rows.into_iter().enumerate() {
            let mut r = div()
                .id(ElementId::Name(format!("{id_str}-row-{ri}").into()))
                .w_full()
                .h(px(34.0))
                .px(px(12.0))
                .border_b_1()
                .border_color(border)
                .hover(move |s| s.bg(hover_bg))
                .flex()
                .items_center()
                .gap(px(12.0));
            for (ci, col) in self.columns.iter().enumerate() {
                let text = row_vals.get(ci).cloned().unwrap_or_default();
                r = r.child(
                    div()
                        .w(px(col.width))
                        .px(px(6.0))
                        .text_size(px(13.0))
                        .text_color(if ci == 0 {
                            text_primary
                        } else {
                            text_secondary
                        })
                        .child(text),
                );
            }
            table = table.child(r);
        }

        table
    }
}

pub fn details_header(
    id: impl Into<ElementId>,
    columns: Vec<DetailsColumn>,
    rows: Vec<Vec<SharedString>>,
) -> DetailsHeader {
    DetailsHeader::new(id, columns, rows)
}

/// WinUI 3 `RefreshContainer` (pull-to-refresh interactive header + body).
#[derive(IntoElement)]
pub struct RefreshContainer {
    id: ElementId,
    refreshing: bool,
    status_text: SharedString,
    content: Option<AnyElement>,
    on_refresh: Option<ClickCallback>,
}

impl RefreshContainer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            refreshing: false,
            status_text: SharedString::from("Ready"),
            content: None,
            on_refresh: None,
        }
    }

    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }

    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status_text = status.into();
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_refresh(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_refresh = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RefreshContainer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let mut btn = Button::new(
            ElementId::Name(format!("{id_str}-btn").into()),
            if self.refreshing {
                "Refreshing..."
            } else {
                "Pull / Refresh"
            },
        )
        .icon("Refresh");
        if let Some(cb) = self.on_refresh {
            btn = btn.on_click(move |w, cx| cb(w, cx));
        }

        let hairline = hairline_px(window);
        let radius = px(metrics::CARD_CORNER_RADIUS);
        let inner_radius = px((metrics::CARD_CORNER_RADIUS - f32::from(hairline)).max(0.0));

        div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .p(hairline)
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .rounded(inner_radius)
                    .bg(colors.layer_default)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .px(px(14.0))
                            .py(px(10.0))
                            .bg(colors.layer_alt)
                            .border_b_1()
                            .border_color(colors.divider_stroke_default)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(btn)
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(colors.text_secondary)
                                    .child(self.status_text),
                            ),
                    )
                    .child(div().p(px(14.0)).children(self.content)),
            )
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ))
    }
}

pub fn refresh_container(id: impl Into<ElementId>) -> RefreshContainer {
    RefreshContainer::new(id)
}
