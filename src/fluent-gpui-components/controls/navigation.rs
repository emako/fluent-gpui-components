use std::rc::Rc;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::layout::scroll_viewer;
use crate::controls::primitives::{
    hairline_px, inner_border_stroke_layer, inner_border_surface_layer,
};
use crate::icon::font_icon;
use crate::motion::{Easing, FluentAnimator, anim_key};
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
                item = item.cursor_pointer().hover(move |s| s.bg(hover_bg));
                if let Some(cb) = cb {
                    item = item.on_click(move |_, w, cx| cb(i, w, cx));
                }
            }
            row = row.child(item);
            if !is_last {
                row = row.child(font_icon("ChevronRight").size(10.0).color(text_secondary));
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
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg));

            if let Some(icon) = item.icon {
                btn = btn.child(font_icon(icon).size(14.0).color(fg));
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
                .cursor_pointer()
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
                left = left.child(font_icon(icon).size(13.0).color(text_primary));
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
                        .child(font_icon("ChevronLeft").size(9.0).color(text_secondary));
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
                        .child(font_icon("ChevronRight").size(9.0).color(text_secondary));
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
                    .child(font_icon("Close").size(9.0).color(text_secondary));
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
                .cursor_pointer()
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
        let selected = self.selected;

        if self.mode == NavPaneMode::Top {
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
                let is_sel = item.id == selected;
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
                    .cursor_pointer()
                    .bg(if is_sel {
                        hover_bg
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(move |s| s.bg(hover_bg));
                if let Some(icon) = item.icon {
                    btn = btn.child(font_icon(icon).size(14.0).color(text_primary));
                }
                btn = btn.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(text_primary)
                        .child(item.label),
                );
                if is_sel {
                    btn = btn.child(
                        div()
                            .absolute()
                            .bottom(px(1.0))
                            .left(px(10.0))
                            .right(px(10.0))
                            .h(px(3.0))
                            .rounded_full()
                            .bg(accent),
                    );
                }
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

        let compact = self.mode == NavPaneMode::Compact;
        let target_pane_w = if compact { 52.0 } else { self.pane_width };
        let pane_w = FluentAnimator::step_scalar(
            key,
            target_pane_w,
            0.250,
            Easing::Bezier(0.1, 0.9, 0.2, 1.0),
            window,
            cx,
        );

        // Compute exact pixel Y of every visible main row inside `inner_list` (which has
        // py=4, gap=2, and flex_shrink_0 on every item: row=36, separator=9, header=28).
        const ROW_H: f32 = 36.0;
        const SEP_H: f32 = 9.0;
        const HDR_H: f32 = 28.0;
        const GAP: f32 = 2.0;
        const PAD_TOP: f32 = 4.0;
        const PILL_LEN: f32 = 16.0;

        let mut selected_main_pill_top: Option<f32> = None;
        let mut y_acc: f32 = PAD_TOP;
        let mut visible_count: usize = 0;

        for item in &self.items {
            if !item.visible || item.kind == NavKind::Footer {
                continue;
            }
            if compact && item.kind == NavKind::Child {
                continue;
            }
            if item.kind == NavKind::Header && compact {
                continue;
            }
            if visible_count > 0 {
                y_acc += GAP;
            }
            visible_count += 1;

            match item.kind {
                NavKind::Separator => {
                    y_acc += SEP_H;
                }
                NavKind::Header => {
                    y_acc += HDR_H;
                }
                NavKind::Item | NavKind::Child => {
                    if item.id == selected {
                        selected_main_pill_top = Some(y_acc + (ROW_H - PILL_LEN) * 0.5);
                    }
                    y_acc += ROW_H;
                }
                NavKind::Footer => {}
            }
        }

        let ind_visual = if let Some(target_top) = selected_main_pill_top {
            let ind =
                FluentAnimator::step_nav_indicator(key, selected, target_top, PILL_LEN, window, cx);
            Some((ind.top_px, ind.length_px))
        } else {
            FluentAnimator::reset_nav_indicator(key, cx);
            None
        };

        let mut inner_list = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .px(px(6.0))
            .py(px(PAD_TOP));

        let mut footer_items = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(6.0))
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
                        .h(px(SEP_H))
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
                            .h(px(HDR_H))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .text_size(px(12.0))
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

            let is_sel = item.id == selected;
            let item_id = item.id;
            let is_child = item.kind == NavKind::Child;
            let has_children = item.has_children;
            let expanded = item.expanded;
            let cb_sel = self.on_select.clone();
            let cb_grp = self.on_toggle_group.clone();

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-nav-{item_id}").into()))
                .relative()
                .w_full()
                .h(px(ROW_H))
                .px(px(if is_child { 36.0 } else { 10.0 }))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .flex_shrink_0()
                .cursor_pointer()
                .bg(if is_sel {
                    hover_bg
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg));

            // Footer items render their own pill; main items share the 600ms elastic pill overlay
            if is_sel && item.kind == NavKind::Footer {
                row = row.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px((ROW_H - PILL_LEN) * 0.5))
                        .w(px(3.0))
                        .h(px(PILL_LEN))
                        .rounded_full()
                        .bg(accent),
                );
            }

            let mut left = div().flex().items_center().gap(px(12.0)).overflow_hidden();
            if let Some(icon) = item.icon {
                left = left.child(font_icon(icon).size(15.0).color(text_primary));
            }
            if pane_w > 90.0 {
                left = left.child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(if is_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(item.label),
                );
            }
            row = row.child(left);

            if has_children && pane_w > 90.0 {
                row = row.child(
                    font_icon(if expanded { "ChevronUp" } else { "ChevronDown" })
                        .size(10.0)
                        .color(text_secondary),
                );
                if let Some(cb) = cb_grp {
                    row = row.on_click(move |_, w, cx| cb(item_id, w, cx));
                } else if let Some(cb) = cb_sel {
                    row = row.on_click(move |_, w, cx| cb(item_id, w, cx));
                }
            } else if let Some(cb) = cb_sel {
                row = row.on_click(move |_, w, cx| cb(item_id, w, cx));
            }

            if item.kind == NavKind::Footer {
                has_footer = true;
                footer_items = footer_items.child(row);
            } else {
                inner_list = inner_list.child(row);
            }
        }

        // Paint the elastic stretch-and-snap WinUI 3 accent indicator pill inside `inner_list`
        // so it aligns pixel-perfectly with rows and scrolls 1:1 with the list.
        if let Some((pill_top, pill_h)) = ind_visual {
            inner_list = inner_list.child(
                div()
                    .absolute()
                    .left(px(6.0))
                    .top(px(pill_top))
                    .w(px(3.0))
                    .h(px(pill_h))
                    .rounded_full()
                    .bg(accent),
            );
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
