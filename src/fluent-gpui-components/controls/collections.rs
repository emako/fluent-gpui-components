use std::rc::Rc;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::basic_input::Button;
use crate::controls::layout::scroll_viewer;
use crate::controls::primitives::{
    hairline_px, inner_border_stroke_layer, inner_border_surface_layer,
};
use crate::icon::font_icon;
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type PathCallback = Rc<dyn Fn(Vec<usize>, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 `ListView` with Fluent accent selection indicator pill.
#[derive(IntoElement)]
pub struct ListView {
    id: ElementId,
    items: Vec<SharedString>,
    selected: Option<usize>,
    bordered: bool,
    max_height: Option<f32>,
    on_select: Option<IndexCallback>,
}

impl ListView {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            bordered: false,
            max_height: None,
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

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_height = Some(h);
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ListView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let selected = self.selected;
        let on_select = self.on_select;

        let mut rows = div().w_full().p(px(4.0)).flex().flex_col().gap(px(2.0));

        for (i, item) in self.items.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let cb = on_select.clone();
            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-li-{i}").into()))
                .h(px(36.0))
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
                .hover(move |s| s.bg(hover_bg))
                .child(div().w(px(3.0)).h(px(16.0)).rounded_full().bg(if is_sel {
                    accent
                } else {
                    gpui::transparent_black()
                }))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(if is_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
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
            .overflow_hidden()
            .child(inner_border_surface_layer(
                bg,
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ));

        if let Some(h) = self.max_height {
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

pub fn list_view(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ListView {
    ListView::new(id, items)
}

pub fn list_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ListView {
    ListView::new(id, items).bordered(true)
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

/// WinUI 3 `PipsPager` dot indicator strip.
#[derive(IntoElement)]
pub struct PipsPager {
    id: ElementId,
    count: usize,
    selected: usize,
    on_select: Option<IndexCallback>,
}

impl PipsPager {
    pub fn new(id: impl Into<ElementId>, count: usize, selected: usize) -> Self {
        let n = count.max(1);
        Self {
            id: id.into(),
            count: n,
            selected: selected.min(n - 1),
            on_select: None,
        }
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PipsPager {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let cur = self.selected;
        let n = self.count;
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let dot_idle = colors.ctrl_strong_fill_disabled;
        let on_select = self.on_select;

        let mut prev = div()
            .id(ElementId::Name(format!("{id_str}-prev").into()))
            .size(px(24.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .child(
                font_icon("ChevronLeft")
                    .size(10.0)
                    .color(colors.text_secondary),
            );
        if cur > 0 {
            if let Some(ref cb) = on_select {
                let cb = cb.clone();
                prev = prev.on_click(move |_, w, cx| cb(cur - 1, w, cx));
            }
        }

        let mut next = div()
            .id(ElementId::Name(format!("{id_str}-next").into()))
            .size(px(24.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .child(
                font_icon("ChevronRight")
                    .size(10.0)
                    .color(colors.text_secondary),
            );
        if cur + 1 < n {
            if let Some(ref cb) = on_select {
                let cb = cb.clone();
                next = next.on_click(move |_, w, cx| cb(cur + 1, w, cx));
            }
        }

        let mut row = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(prev);
        for i in 0..n {
            let is_sel = i == cur;
            let cb = on_select.clone();
            let mut pip = div()
                .id(ElementId::Name(format!("{id_str}-pip-{i}").into()))
                .size(px(if is_sel { 8.0 } else { 6.0 }))
                .rounded_full()
                .bg(if is_sel { accent } else { dot_idle })
                .cursor_pointer();
            if let Some(cb) = cb {
                pip = pip.on_click(move |_, w, cx| cb(i, w, cx));
            }
            row = row.child(pip);
        }
        row.child(next)
    }
}

pub fn pips_pager(id: impl Into<ElementId>, count: usize, selected: usize) -> PipsPager {
    PipsPager::new(id, count, selected)
}

/// WinUI 3 `FlipView` carousel with previous/next Fluent overlay buttons and PipsPager.
#[derive(IntoElement)]
pub struct FlipView {
    id: ElementId,
    slide_count: usize,
    selected: usize,
    height: f32,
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
            height: 220.0,
            content: None,
            on_change: None,
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let cur = self.selected;
        let n = self.slide_count;
        let nav_bg = colors.flip_nav_bg_default;
        let text_primary = colors.text_primary;
        let on_change = self.on_change;

        let mut prev_btn = div()
            .id(ElementId::Name(format!("{id_str}-prev").into()))
            .w(px(28.0))
            .h(px(40.0))
            .rounded(px(4.0))
            .bg(nav_bg)
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(font_icon("ChevronLeft").size(12.0).color(text_primary));
        if let Some(ref cb) = on_change {
            let cb = cb.clone();
            let target = if cur == 0 { n - 1 } else { cur - 1 };
            prev_btn = prev_btn.on_click(move |_, w, cx| cb(target, w, cx));
        }

        let mut next_btn = div()
            .id(ElementId::Name(format!("{id_str}-next").into()))
            .w(px(28.0))
            .h(px(40.0))
            .rounded(px(4.0))
            .bg(nav_bg)
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(font_icon("ChevronRight").size(12.0).color(text_primary));
        if let Some(ref cb) = on_change {
            let cb = cb.clone();
            let target = (cur + 1) % n;
            next_btn = next_btn.on_click(move |_, w, cx| cb(target, w, cx));
        }

        let mut pager = PipsPager::new(ElementId::Name(format!("{id_str}-pips").into()), n, cur);
        if let Some(cb) = on_change {
            pager = pager.on_select(move |i, w, cx| cb(i, w, cx));
        }

        div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(self.height))
                    .px(px(12.0))
                    .rounded(px(metrics::CARD_CORNER_RADIUS))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(inner_border_surface_layer(
                        colors.flip_view_bg,
                        colors.card_stroke_default,
                        Corners::all(px(metrics::CARD_CORNER_RADIUS)),
                        Edges::all(true),
                    ))
                    .child(prev_btn)
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(self.content),
                    )
                    .child(next_btn),
            )
            .child(pager)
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
