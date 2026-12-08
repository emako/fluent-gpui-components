use std::rc::Rc;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Edges, ElementId, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px, quad,
};

use crate::controls::layout::scroll_viewer;
use crate::controls::primitives::{
    hairline_px, inner_border_stroke_layer, inner_border_surface_layer,
};
use crate::icon::font_icon;
use crate::motion::{
    Easing, FluentAnimator, NavIndicatorAnchor, NavIndicatorFrame, NavIndicatorPlace, anim_key,
};
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type MoveCallback = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;

/// WinUI 3 `BreadcrumbBar` navigation trail.
#[derive(IntoElement)]
pub struct BreadcrumbBar {
    id: ElementId,
    items: Vec<SharedString>,
    on_select: Option<IndexCallback>,
}

impl BreadcrumbBar {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().map(Into::into).collect(),
            on_select: None,
        }
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for BreadcrumbBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let len = self.items.len();
        let hover_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let on_select = self.on_select;

        let mut row = div()
            .id(self.id)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0));
        for (i, label) in self.items.into_iter().enumerate() {
            let is_last = i + 1 == len;
            let cb = on_select.clone();
            let mut item = div()
                .id(ElementId::Name(format!("{id_str}-crumb-{i}").into()))
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .text_size(px(14.0))
                .font_weight(if is_last {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_last {
                    text_primary
                } else {
                    text_secondary
                })
                .child(label);
            if !is_last {
                item = item.hover(move |s| s.bg(hover_bg));
                if let Some(cb) = cb {
                    item = item.on_click(move |_, w, cx| cb(i, w, cx));
                }
            }
            row = row.child(item);
            if !is_last {
                row = row.child(font_icon("ChevronRight").size(12.0).color(text_secondary));
            }
        }
        row
    }
}

pub fn breadcrumb_bar(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> BreadcrumbBar {
    BreadcrumbBar::new(id, items)
}

/// Item descriptor for `SelectorBar`.
#[derive(Clone, Debug)]
pub struct SelectorBarItem {
    pub label: SharedString,
    pub icon: Option<SharedString>,
}

impl SelectorBarItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// WinUI 3 `SelectorBar` with exact `flux_selector_bar.c` `167ms` `(0, 0, 0, 1)` pill grow-in animation.
#[derive(IntoElement)]
pub struct SelectorBar {
    id: ElementId,
    items: Vec<SelectorBarItem>,
    selected: usize,
    on_select: Option<IndexCallback>,
}

impl SelectorBar {
    pub fn new(id: impl Into<ElementId>, items: Vec<SelectorBarItem>, selected: usize) -> Self {
        Self {
            id: id.into(),
            items,
            selected,
            on_select: None,
        }
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for SelectorBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let selected = self.selected;
        let on_select = self.on_select;

        let mut row = div().id(self.id).flex().items_center().gap(px(4.0));
        for (i, item) in self.items.into_iter().enumerate() {
            let is_sel = i == selected;
            let item_id = ElementId::Name(format!("{id_str}-sel-{i}").into());
            let item_key = anim_key(&item_id);
            let pill_t = FluentAnimator::step_scalar(
                item_key,
                if is_sel { 1.0 } else { 0.0 },
                0.167,
                Easing::Bezier(0.0, 0.0, 0.0, 1.0),
                window,
                cx,
            );
            let cb = on_select.clone();
            let fg = if is_sel { text_primary } else { text_secondary };
            let mut btn = div()
                .id(item_id)
                .relative()
                .h(px(36.0))
                .px(px(12.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .hover(move |s| s.bg(hover_bg));

            if let Some(icon) = item.icon {
                btn = btn.child(font_icon(icon).size(16.0).color(fg));
            }
            btn = btn.child(
                div()
                    .text_size(px(14.0))
                    .font_weight(if is_sel {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(fg)
                    .child(item.label),
            );
            if pill_t > 0.01 {
                btn = btn.child(
                    div()
                        .absolute()
                        .bottom(px(2.0))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w(gpui::relative(0.65 * pill_t))
                                .h(px(3.0))
                                .rounded_full()
                                .bg(accent.opacity(pill_t)),
                        ),
                );
            }
            if let Some(cb) = cb {
                btn = btn.on_click(move |_, w, cx| cb(i, w, cx));
            }
            row = row.child(btn);
        }
        row
    }
}

pub fn selector_bar(
    id: impl Into<ElementId>,
    items: Vec<SelectorBarItem>,
    selected: usize,
) -> SelectorBar {
    SelectorBar::new(id, items, selected)
}

/// Tab descriptor for `TabView`.
#[derive(Clone, Debug)]
pub struct TabItem {
    pub title: SharedString,
    pub icon: Option<SharedString>,
    pub closable: bool,
}

impl TabItem {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            closable: true,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }
}

/// WinUI 3 `TabView` with icon tabs, close buttons, add button, and reorder support.
#[derive(IntoElement)]
pub struct TabView {
    id: ElementId,
    tabs: Vec<TabItem>,
    selected: usize,
    can_add: bool,
    reorderable: bool,
    content: Option<AnyElement>,
    on_select: Option<IndexCallback>,
    on_close: Option<IndexCallback>,
    on_add: Option<ClickCallback>,
    on_move: Option<MoveCallback>,
}

impl TabView {
    pub fn new(id: impl Into<ElementId>, tabs: Vec<TabItem>, selected: usize) -> Self {
        Self {
            id: id.into(),
            tabs,
            selected,
            can_add: true,
            reorderable: false,
            content: None,
            on_select: None,
            on_close: None,
            on_add: None,
            on_move: None,
        }
    }

    pub fn can_add(mut self, can_add: bool) -> Self {
        self.can_add = can_add;
        self
    }

    pub fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
        self
    }

    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.content = Some(el.into_any_element());
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_close(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn on_add(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_add = Some(Rc::new(f));
        self
    }

    pub fn on_move(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.reorderable = true;
        self.on_move = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TabView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let tab_count = self.tabs.len();
        let selected = self.selected;
        let hover_bg = colors.subtle_fill_secondary;
        let active_tab_bg = colors.layer_alt;
        let strip_bg = colors.solid_background_secondary;
        let border = colors.card_stroke_default;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;

        let mut strip = div()
            .w_full()
            .h(px(40.0))
            .px(px(6.0))
            .pt(px(6.0))
            .bg(strip_bg)
            .border_b_1()
            .border_color(border)
            .flex()
            .items_end()
            .gap(px(2.0));

        for (i, tab) in self.tabs.into_iter().enumerate() {
            let is_sel = i == selected;
            let on_sel = self.on_select.clone();
            let on_cls = self.on_close.clone();
            let on_mv = self.on_move.clone();

            let mut item = div()
                .id(ElementId::Name(format!("{id_str}-tab-{i}").into()))
                .h(px(34.0))
                .min_w(px(120.0))
                .max_w(px(220.0))
                .px(px(10.0))
                .rounded_t(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .bg(if is_sel {
                    active_tab_bg
                } else {
                    gpui::transparent_black()
                });

            if is_sel {
                item = item
                    .border_t_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(border);
            } else {
                item = item.hover(move |s| s.bg(hover_bg));
            }
            if let Some(cb) = on_sel {
                item = item.on_click(move |_, w, cx| cb(i, w, cx));
            }

            let mut left = div().flex().items_center().gap(px(6.0)).overflow_hidden();
            if let Some(icon) = tab.icon {
                left = left.child(font_icon(icon).size(16.0).color(text_primary));
            }
            left = left.child(
                div()
                    .text_size(px(13.0))
                    .font_weight(if is_sel {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if is_sel { text_primary } else { text_secondary })
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(tab.title),
            );
            item = item.child(left);

            let mut actions = div().flex().items_center().gap(px(2.0)).flex_shrink_0();
            if self.reorderable && is_sel {
                if i > 0 {
                    let mv = on_mv.clone();
                    let mut mv_l = div()
                        .id(ElementId::Name(format!("{id_str}-mvl-{i}").into()))
                        .size(px(18.0))
                        .rounded(px(3.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(move |s| s.bg(hover_bg))
                        .child(font_icon("ChevronLeft").size(8.0).color(text_secondary));
                    if let Some(cb) = mv {
                        mv_l = mv_l.on_click(move |_, w, cx| {
                            cx.stop_propagation();
                            cb(i, i - 1, w, cx);
                        });
                    }
                    actions = actions.child(mv_l);
                }
                if i + 1 < tab_count {
                    let mv = on_mv;
                    let mut mv_r = div()
                        .id(ElementId::Name(format!("{id_str}-mvr-{i}").into()))
                        .size(px(18.0))
                        .rounded(px(3.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(move |s| s.bg(hover_bg))
                        .child(font_icon("ChevronRight").size(8.0).color(text_secondary));
                    if let Some(cb) = mv {
                        mv_r = mv_r.on_click(move |_, w, cx| {
                            cx.stop_propagation();
                            cb(i, i + 1, w, cx);
                        });
                    }
                    actions = actions.child(mv_r);
                }
            }

            if tab.closable {
                let mut close = div()
                    .id(ElementId::Name(format!("{id_str}-cls-{i}").into()))
                    .size(px(20.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(move |s| s.bg(hover_bg))
                    .child(font_icon("Close").size(12.0).color(text_secondary));
                if let Some(cb) = on_cls {
                    close = close.on_click(move |_, w, cx| {
                        cx.stop_propagation();
                        cb(i, w, cx);
                    });
                }
                actions = actions.child(close);
            }

            item = item.child(actions);
            strip = strip.child(item);
        }

        if self.can_add {
            let mut add = div()
                .id(ElementId::Name(format!("{id_str}-add").into()))
                .mb(px(3.0))
                .ml(px(4.0))
                .size(px(28.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .hover(move |s| s.bg(hover_bg))
                .child(font_icon("Add").size(12.0).color(text_primary));
            if let Some(cb) = self.on_add {
                add = add.on_click(move |_, w, cx| cb(w, cx));
            }
            strip = strip.child(add);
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
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(strip)
                    .child(
                        div()
                            .w_full()
                            .p(px(16.0))
                            .bg(active_tab_bg)
                            .children(self.content),
                    ),
            )
            .child(inner_border_stroke_layer(
                border,
                Corners::all(radius),
                Edges::all(true),
            ))
    }
}

pub fn tab_view(id: impl Into<ElementId>, tabs: Vec<TabItem>, selected: usize) -> TabView {
    TabView::new(id, tabs, selected)
}

/// Navigation item kind matching `oxent::NavKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavKind {
    #[default]
    Item,
    Child,
    Separator,
    Header,
    Footer,
}

/// Navigation pane mode matching `oxent::NavPaneMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavPaneMode {
    #[default]
    Auto,
    Left,
    Compact,
    Top,
}

/// Descriptor for one item in `NavigationView`.
#[derive(Clone, Debug)]
pub struct NavItem {
    pub id: usize,
    pub kind: NavKind,
    pub icon: Option<SharedString>,
    pub label: SharedString,
    pub expanded: bool,
    pub has_children: bool,
    pub visible: bool,
}

impl NavItem {
    pub fn item(id: usize, icon: Option<&str>, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Item,
            icon: icon.map(SharedString::from),
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn child(id: usize, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Child,
            icon: None,
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn separator(id: usize) -> Self {
        Self {
            id,
            kind: NavKind::Separator,
            icon: None,
            label: SharedString::default(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }

    pub fn footer(id: usize, icon: Option<&str>, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            kind: NavKind::Footer,
            icon: icon.map(SharedString::from),
            label: label.into(),
            expanded: false,
            has_children: false,
            visible: true,
        }
    }
}

/// WinUI 3 `NavigationView` with:
/// - Exact `flux_nav_view.c` **600ms elastic stretch-and-snap 3px accent indicator pill**!
/// - Smooth **250ms** pane width transition when toggling Left <-> Compact (`NAV_PANE_ANIM_MS`)!
#[derive(IntoElement)]
pub struct NavigationView {
    id: ElementId,
    items: Vec<NavItem>,
    selected: usize,
    mode: NavPaneMode,
    pane_width: f32,
    search_slot: Option<AnyElement>,
    content: Option<AnyElement>,
    on_select: Option<IndexCallback>,
    on_toggle_group: Option<IndexCallback>,
}

impl NavigationView {
    pub fn new(id: impl Into<ElementId>, items: Vec<NavItem>, selected: usize) -> Self {
        Self {
            id: id.into(),
            items,
            selected,
            mode: NavPaneMode::Left,
            pane_width: 280.0,
            search_slot: None,
            content: None,
            on_select: None,
            on_toggle_group: None,
        }
    }

    pub fn mode(mut self, mode: NavPaneMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn pane_width(mut self, width: f32) -> Self {
        self.pane_width = width;
        self
    }

    pub fn search(mut self, slot: impl IntoElement) -> Self {
        self.search_slot = Some(slot.into_any_element());
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_toggle_group(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle_group = Some(Rc::new(f));
        self
    }
}

// Exact WinUI 3 / `vendor/fluxent` NavigationView geometry constants
// (`flux_control_draw.h:226-251`, `flux_adv_record.c:15-18`, `flux_nav_view.c:469-477`).
const NAV_PANE_COMPACT_W: f32 = 48.0;
const NAV_ITEM_H: f32 = 36.0;
const NAV_ITEM_GAP: f32 = 4.0;
const NAV_PANE_PAD_X: f32 = 4.0;
const NAV_GRID_MARGIN_Y: f32 = 4.0;
const NAV_SEP_H: f32 = 8.0;
const NAV_HEADER_H: f32 = 40.0;
const NAV_ICON_BOX: f32 = 40.0;
const NAV_ICON_GLYPH: f32 = 16.0;
const NAV_ICON_COLLAPSED: f32 = 8.0;
const NAV_LEFT_TEXT_LEAD: f32 = 4.0;
const NAV_CHILD_INDENT: f32 = 31.0;
const NAV_INDICATOR_W: f32 = 3.0;
const NAV_INDICATOR_H: f32 = 16.0;
const NAV_INDICATOR_R: f32 = 1.5;
const NAV_TOP_IND_W: f32 = 16.0;
const NAV_TOP_IND_H: f32 = 3.0;

/// Exact port of `flux_nav_indicator_rect` (`vendor/fluxent/src/controls/behavior/flux_nav_view.c:469-477`).
fn nav_indicator_rect(row: Bounds<Pixels>, place: NavIndicatorPlace, depth: u8) -> Bounds<Pixels> {
    let rx = f32::from(row.origin.x);
    let ry = f32::from(row.origin.y);
    let rw = f32::from(row.size.width);
    let rh = f32::from(row.size.height);
    if place == NavIndicatorPlace::Top {
        let x = rx + (rw - NAV_TOP_IND_W) * 0.5;
        let y = ry + rh - 1.0 - NAV_TOP_IND_H;
        return Bounds::from_corners(
            point(px(x), px(y)),
            point(px(x + NAV_TOP_IND_W), px(y + NAV_TOP_IND_H)),
        );
    }
    let x = rx + depth as f32 * NAV_CHILD_INDENT;
    let y = ry + (rh - NAV_INDICATOR_H) * 0.5;
    Bounds::from_corners(
        point(px(x), px(y)),
        point(px(x + NAV_INDICATOR_W), px(y + NAV_INDICATOR_H)),
    )
}

/// Exact port of `nav_rec_item_indicator` (`vendor/fluxent/src/controls/draw/flux_adv_record.c:660-670`).
fn paint_nav_indicator_pill(
    pill: Bounds<Pixels>,
    frame: NavIndicatorFrame,
    accent: Hsla,
    window: &mut Window,
) {
    if !frame.visible || frame.scale <= 0.0 || frame.opacity <= 0.001 {
        return;
    }
    let px0 = f32::from(pill.origin.x);
    let py0 = f32::from(pill.origin.y);
    let pw = f32::from(pill.size.width);
    let ph = f32::from(pill.size.height);
    let (x, y, w, h) = if frame.horizontal {
        (px0 + frame.offset, py0, pw * frame.scale, ph)
    } else {
        (px0, py0 + frame.offset, pw, ph * frame.scale)
    };
    if w <= 0.01 || h <= 0.01 {
        return;
    }
    let radius = (w * 0.5).min(h * 0.5).min(NAV_INDICATOR_R);
    let fill = accent.opacity(frame.opacity);
    let mut transparent = fill;
    transparent.a = 0.0;
    window.paint_quad(quad(
        Bounds::from_corners(point(px(x), px(y)), point(px(x + w), px(y + h))),
        Corners::all(px(radius)),
        fill,
        Edges::default(),
        transparent,
        BorderStyle::Solid,
    ));
}

/// Per-item indicator overlay that captures the item's actual GPUI-laid-out `Bounds` during
/// `prepaint` and paints the indicator relative to that exact row in `paint`.
fn nav_indicator_layer(
    key: u64,
    item_id: usize,
    place: NavIndicatorPlace,
    depth: u8,
    accent: Hsla,
) -> impl IntoElement {
    div().absolute().inset_0().child(
        canvas(
            move |bounds: Bounds<Pixels>, _window, cx| {
                let pill = nav_indicator_rect(bounds, place, depth);
                if f32::from(bounds.size.width) > 0.0 && f32::from(bounds.size.height) > 0.0 {
                    FluentAnimator::record_nav_indicator_anchor(
                        key,
                        NavIndicatorAnchor {
                            item_id,
                            place,
                            x: f32::from(pill.origin.x),
                            y: f32::from(pill.origin.y),
                            extent: if place == NavIndicatorPlace::Top {
                                f32::from(pill.size.width)
                            } else {
                                f32::from(pill.size.height)
                            },
                        },
                        cx,
                    );
                }
                pill
            },
            move |_bounds, pill, window, cx| {
                let frame =
                    FluentAnimator::sample_nav_indicator_frame(key, item_id, place, window, cx);
                paint_nav_indicator_pill(pill, frame, accent, window);
            },
        )
        .size_full(),
    )
}

/// Mirrors `nav_indicator_climb` (`flux_nav_view.c:436-449`): if the selected `NavKind::Child`
/// is hidden (parent collapsed, Compact mode, or Top mode), climb to its owning parent item.
fn resolve_effective_selected(
    items: &[NavItem],
    selected: usize,
    compact: bool,
    top: bool,
) -> Option<usize> {
    let mut owning_parent: Option<usize> = None;
    for item in items {
        if item.kind == NavKind::Item {
            owning_parent = if item.has_children && item.visible {
                Some(item.id)
            } else {
                None
            };
        } else if item.kind != NavKind::Child {
            owning_parent = None;
        }

        if item.id == selected {
            let rendered = if top {
                item.visible && matches!(item.kind, NavKind::Item | NavKind::Footer)
            } else {
                item.visible
                    && !(compact && item.kind == NavKind::Child)
                    && matches!(item.kind, NavKind::Item | NavKind::Child | NavKind::Footer)
            };
            if rendered {
                return Some(item.id);
            }
            if item.kind == NavKind::Child {
                return owning_parent;
            }
            return None;
        }
    }
    None
}

impl RenderOnce for NavigationView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let hover_bg = colors.subtle_fill_secondary;
        let active_bg = colors.subtle_fill_tertiary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let divider_color = colors.divider_stroke_default;
        let layer_bg = colors.layer_default;
        let card_border = colors.card_stroke_default;

        let is_top = self.mode == NavPaneMode::Top;
        let compact = self.mode == NavPaneMode::Compact;
        let mode_tag = match self.mode {
            NavPaneMode::Top => 2,
            NavPaneMode::Compact => 1,
            NavPaneMode::Left | NavPaneMode::Auto => 0,
        };
        let effective_selected =
            resolve_effective_selected(&self.items, self.selected, compact, is_top);
        FluentAnimator::begin_nav_indicator_frame(key, mode_tag, effective_selected, is_top, cx);

        if is_top {
            let mut top_bar = div()
                .w_full()
                .px(px(12.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(divider_color)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.0));

            for item in self
                .items
                .into_iter()
                .filter(|it| it.visible && matches!(it.kind, NavKind::Item | NavKind::Footer))
            {
                let is_sel = effective_selected == Some(item.id);
                let item_id = item.id;
                let cb = self.on_select.clone();
                let mut btn = div()
                    .id(ElementId::Name(format!("{id_str}-top-{item_id}").into()))
                    .relative()
                    .h(px(34.0))
                    .px(px(10.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .bg(if is_sel {
                        hover_bg
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(move |s| s.bg(hover_bg));
                if let Some(icon) = item.icon {
                    btn = btn.child(font_icon(icon).size(NAV_ICON_GLYPH).color(text_primary));
                }
                btn = btn.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(text_primary)
                        .child(item.label),
                );
                btn = btn.child(nav_indicator_layer(
                    key,
                    item_id,
                    NavIndicatorPlace::Top,
                    0,
                    accent,
                ));
                if let Some(cb) = cb {
                    btn = btn.on_click(move |_, w, cx| cb(item_id, w, cx));
                }
                top_bar = top_bar.child(btn);
            }

            if let Some(search) = self.search_slot {
                top_bar = top_bar.child(div().ml_auto().w(px(220.0)).child(search));
            }

            return div()
                .id(self.id)
                .size_full()
                .flex()
                .flex_col()
                .child(top_bar)
                .child(
                    div()
                        .flex_1()
                        .w_full()
                        .bg(layer_bg)
                        .overflow_hidden()
                        .children(self.content),
                );
        }

        let target_pane_w = if compact {
            NAV_PANE_COMPACT_W
        } else {
            self.pane_width
        };
        let pane_w = FluentAnimator::step_scalar(
            key,
            target_pane_w,
            0.250,
            Easing::Bezier(0.1, 0.9, 0.2, 1.0),
            window,
            cx,
        );

        let mut inner_list = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(NAV_ITEM_GAP))
            .px(px(NAV_PANE_PAD_X))
            .py(px(NAV_GRID_MARGIN_Y));

        let mut footer_items = div()
            .flex()
            .flex_col()
            .gap(px(NAV_ITEM_GAP))
            .px(px(NAV_PANE_PAD_X))
            .py(px(6.0))
            .border_t_1()
            .border_color(divider_color)
            .flex_shrink_0();
        let mut has_footer = false;

        for item in self.items {
            if !item.visible {
                continue;
            }
            if item.kind == NavKind::Separator {
                inner_list = inner_list.child(
                    div()
                        .w_full()
                        .h(px(NAV_SEP_H))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .child(div().w_full().h(px(1.0)).bg(divider_color)),
                );
                continue;
            }
            if item.kind == NavKind::Header {
                if !compact {
                    inner_list = inner_list.child(
                        div()
                            .h(px(NAV_HEADER_H))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text_secondary)
                            .child(item.label),
                    );
                }
                continue;
            }
            if compact && item.kind == NavKind::Child {
                continue;
            }

            let is_sel = effective_selected == Some(item.id);
            let item_id = item.id;
            let is_child = item.kind == NavKind::Child;
            let depth: u8 = if is_child { 1 } else { 0 };
            let indent = depth as f32 * NAV_CHILD_INDENT;
            let place = if item.kind == NavKind::Footer {
                NavIndicatorPlace::Footer
            } else {
                NavIndicatorPlace::Left
            };
            let has_children = item.has_children;
            let expanded = item.expanded;
            let cb_sel = self.on_select.clone();
            let cb_grp = self.on_toggle_group.clone();

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-nav-{item_id}").into()))
                .relative()
                .w_full()
                .h(px(NAV_ITEM_H))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .bg(if is_sel {
                    hover_bg
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg));

            // Layout icon & label matching `flux_adv_record.c::nav_rec_left_item`:
            // `indent = depth * 31`, icon sits in a centered 40px box (`FLUX_NAV_ICON_BOX`),
            // and label starts after `(has_icon ? 40 : 8) + 4` (`NAV_LEFT_TEXT_LEAD`).
            let has_icon = item.icon.is_some();
            let mut left = div()
                .h_full()
                .flex_1()
                .min_w_0()
                .pl(px(indent))
                .flex()
                .items_center()
                .overflow_hidden();
            if let Some(icon) = item.icon {
                left = left.child(
                    div()
                        .w(px(NAV_ICON_BOX))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(font_icon(icon).size(NAV_ICON_GLYPH).color(text_primary)),
                );
            }
            if pane_w > 90.0 {
                let text_lead = if has_icon {
                    NAV_LEFT_TEXT_LEAD
                } else {
                    NAV_ICON_COLLAPSED + NAV_LEFT_TEXT_LEAD
                };
                left = left.child(
                    div()
                        .ml(px(text_lead))
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(item.label),
                );
            }
            row = row.child(left);

            if has_children && pane_w > 90.0 {
                row = row.child(
                    div()
                        .w(px(28.0))
                        .h_full()
                        .pr(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(
                            font_icon(if expanded { "ChevronUp" } else { "ChevronDown" })
                                .size(12.0)
                                .color(text_secondary),
                        ),
                );
                if let Some(cb) = cb_grp {
                    row = row.on_click(move |_, w, cx| cb(item_id, w, cx));
                } else if let Some(cb) = cb_sel {
                    row = row.on_click(move |_, w, cx| cb(item_id, w, cx));
                }
            } else if let Some(cb) = cb_sel {
                row = row.on_click(move |_, w, cx| cb(item_id, w, cx));
            }

            // Per-item indicator overlay matching `flux_rec_navitem` (`flux_adv_record.c:729`).
            row = row.child(nav_indicator_layer(key, item_id, place, depth, accent));

            if item.kind == NavKind::Footer {
                has_footer = true;
                footer_items = footer_items.child(row);
            } else {
                inner_list = inner_list.child(row);
            }
        }

        let main_items = scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
            .flex_1()
            .child(inner_list);

        let mut pane = div()
            .w(px(pane_w))
            .h_full()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .overflow_hidden();

        if let Some(search) = self.search_slot {
            if pane_w > 120.0 {
                pane = pane.child(div().px(px(10.0)).pt(px(6.0)).pb(px(6.0)).child(search));
            }
        }
        pane = pane.child(main_items);
        if has_footer {
            pane = pane.child(footer_items);
        }

        let hairline = hairline_px(window);
        let content_radius = px(metrics::CARD_CORNER_RADIUS);

        div().id(self.id).size_full().flex().child(pane).child(
            div()
                .relative()
                .flex_1()
                .h_full()
                .rounded_tl(content_radius)
                .pt(hairline)
                .pl(hairline)
                .overflow_hidden()
                .child(inner_border_surface_layer(
                    layer_bg,
                    card_border,
                    Corners {
                        top_left: content_radius,
                        top_right: px(0.0),
                        bottom_right: px(0.0),
                        bottom_left: px(0.0),
                    },
                    Edges {
                        top: true,
                        left: true,
                        right: false,
                        bottom: false,
                    },
                ))
                .children(self.content),
        )
    }
}

pub fn navigation_view(
    id: impl Into<ElementId>,
    items: Vec<NavItem>,
    selected: usize,
) -> NavigationView {
    NavigationView::new(id, items, selected)
}
