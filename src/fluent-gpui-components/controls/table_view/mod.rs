//! Typed, virtualized table based on the WinUI preview TableView contract.
//! Column IDs and source keys are stable. A table handle may be kept by the
//! application to observe or change selection, sorting, expansion and order.
mod projection;
mod state;
mod view;
use crate::{
    DetailsAlign, GridLength, ItemsSourceView, SelectionChanged, SortDir,
    controls::callbacks::UiEvent,
};
use gpui::{AnyElement, App, ElementId, Hsla, IntoElement, SharedString, StyleRefinement, Window};
use projection::Projection;
pub use projection::TableViewGroup;
pub use state::*;
use std::{cmp::Ordering, rc::Rc};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewSelectionMode {
    None,
    #[default]
    Single,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewHeadersVisibility {
    None,
    #[default]
    Column,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewGridLinesVisibility {
    #[default]
    All,
    Horizontal,
    None,
    Vertical,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewDensity {
    #[default]
    Standard,
    Compact,
    Comfortable,
}

type SortGuard = Box<dyn Fn(&TableViewSort) -> bool>;
type Label<T> = Rc<dyn Fn(&T) -> SharedString>;
type Parent<T> = Rc<dyn Fn(&T) -> Option<SharedString>>;
type Compare<T> = Rc<dyn Fn(&T, &T) -> Ordering>;
type Template<T> = Rc<dyn Fn(&T) -> AnyElement>;

pub struct TableViewColumn<T> {
    key: SharedString,
    header: SharedString,
    label: Label<T>,
    compare: Option<Compare<T>>,
    template: Option<Template<T>>,
    width: GridLength,
    min: f32,
    max: f32,
    visible: bool,
    can_resize: bool,
    can_sort: bool,
    align: DetailsAlign,
    cycle: TableViewSortCycle,
}
impl<T> TableViewColumn<T> {
    pub fn new(
        key: impl Into<SharedString>,
        header: impl Into<SharedString>,
        label: impl Fn(&T) -> SharedString + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            header: header.into(),
            label: Rc::new(label),
            compare: None,
            template: None,
            width: GridLength::Star(1.),
            min: 50.,
            max: 800.,
            visible: true,
            can_resize: true,
            can_sort: true,
            align: DetailsAlign::Left,
            cycle: Default::default(),
        }
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = GridLength::Pixel(width);
        self
    }
    pub fn grid_length(mut self, width: GridLength) -> Self {
        self.width = width;
        self
    }
    pub fn min_width(mut self, width: f32) -> Self {
        self.min = width.max(1.);
        self.max = self.max.max(self.min);
        self
    }
    pub fn max_width(mut self, width: f32) -> Self {
        self.max = width.max(self.min);
        self
    }
    pub fn visible(mut self, value: bool) -> Self {
        self.visible = value;
        self
    }
    pub fn can_user_resize(mut self, value: bool) -> Self {
        self.can_resize = value;
        self
    }
    pub fn can_sort(mut self, value: bool) -> Self {
        self.can_sort = value;
        self
    }
    pub fn align(mut self, align: DetailsAlign) -> Self {
        self.align = align;
        self
    }
    pub fn sort_cycle(mut self, cycle: TableViewSortCycle) -> Self {
        self.cycle = cycle;
        self
    }
    pub fn compare(mut self, cmp: impl Fn(&T, &T) -> Ordering + 'static) -> Self {
        self.compare = Some(Rc::new(cmp));
        self
    }
    pub fn cell_template<E: IntoElement>(mut self, render: impl Fn(&T) -> E + 'static) -> Self {
        self.template = Some(Rc::new(move |item| render(item).into_any_element()));
        self
    }
}

#[derive(IntoElement)]
pub struct TableView<T: 'static> {
    id: ElementId,
    source: Rc<ItemsSourceView<T>>,
    columns: Vec<TableViewColumn<T>>,
    handle: Option<TableViewHandle>,
    mode: TableViewSelectionMode,
    lines: TableViewGridLinesVisibility,
    density: TableViewDensity,
    headers: TableViewHeadersVisibility,
    sort: bool,
    resize: bool,
    reorder: bool,
    height: f32,
    background: Option<Hsla>,
    alternating: Option<Hsla>,
    empty: Option<AnyElement>,
    group: Option<Label<T>>,
    parent: Option<Parent<T>>,
    group_header: Option<Template<TableViewGroup>>,
    header_style: Option<StyleRefinement>,
    sorting: Option<SortGuard>,
    sorted: Option<UiEvent<TableViewSort>>,
    reordered: Option<UiEvent<TableViewColumnReordered>>,
    changed: Option<UiEvent<SelectionChanged>>,
    name: Option<SharedString>,
}
pub fn table_view<T: 'static>(
    id: impl Into<ElementId>,
    source: Rc<ItemsSourceView<T>>,
) -> TableView<T> {
    TableView::new(id, source)
}
impl<T: 'static> TableView<T> {
    pub fn new(id: impl Into<ElementId>, source: Rc<ItemsSourceView<T>>) -> Self {
        Self {
            id: id.into(),
            source,
            columns: vec![],
            handle: None,
            mode: Default::default(),
            lines: Default::default(),
            density: Default::default(),
            headers: Default::default(),
            sort: true,
            resize: true,
            reorder: false,
            height: 320.,
            background: None,
            alternating: None,
            empty: None,
            group: None,
            parent: None,
            group_header: None,
            header_style: None,
            sorting: None,
            sorted: None,
            reordered: None,
            changed: None,
            name: None,
        }
    }
    pub fn column(mut self, column: TableViewColumn<T>) -> Self {
        if let Some(old) = self.columns.iter_mut().find(|c| c.key == column.key) {
            *old = column
        } else {
            self.columns.push(column)
        }
        self
    }
    pub fn columns(mut self, columns: impl IntoIterator<Item = TableViewColumn<T>>) -> Self {
        for column in columns {
            self = self.column(column)
        }
        self
    }
    pub fn handle(mut self, h: TableViewHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(48.);
        self
    }
    pub fn density(mut self, density: TableViewDensity) -> Self {
        self.density = density;
        self
    }
    pub fn headers_visibility(mut self, value: TableViewHeadersVisibility) -> Self {
        self.headers = value;
        self
    }
    pub fn grid_lines_visibility(mut self, value: TableViewGridLinesVisibility) -> Self {
        self.lines = value;
        self
    }
    pub fn selection_mode(mut self, value: TableViewSelectionMode) -> Self {
        self.mode = value;
        self
    }
    pub fn can_user_sort_columns(mut self, value: bool) -> Self {
        self.sort = value;
        self
    }
    pub fn can_user_resize_columns(mut self, value: bool) -> Self {
        self.resize = value;
        self
    }
    pub fn can_user_reorder_columns(mut self, value: bool) -> Self {
        self.reorder = value;
        self
    }
    pub fn row_background(mut self, fill: impl Into<Hsla>) -> Self {
        self.background = Some(fill.into());
        self
    }
    pub fn alternating_row_background(mut self, fill: impl Into<Hsla>) -> Self {
        self.alternating = Some(fill.into());
        self
    }
    pub fn empty_template(mut self, element: impl IntoElement) -> Self {
        self.empty = Some(element.into_any_element());
        self
    }
    pub fn column_header_style(mut self, style: StyleRefinement) -> Self {
        self.header_style = Some(style);
        self
    }
    pub fn group_by(mut self, f: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.group = Some(Rc::new(f));
        self
    }
    pub fn parent_key(mut self, f: impl Fn(&T) -> Option<SharedString> + 'static) -> Self {
        self.parent = Some(Rc::new(f));
        self
    }
    pub fn group_header_template<E: IntoElement>(
        mut self,
        template: impl Fn(&TableViewGroup) -> E + 'static,
    ) -> Self {
        self.group_header = Some(Rc::new(move |group| template(group).into_any_element()));
        self
    }
    /// Return false to veto the pending sort before the projection changes.
    pub fn on_sorting(mut self, f: impl Fn(&TableViewSort) -> bool + 'static) -> Self {
        self.sorting = Some(Box::new(f));
        self
    }
    pub fn on_sorted(mut self, f: impl Fn(TableViewSort, &mut Window, &mut App) + 'static) -> Self {
        self.sorted = Some(Rc::new(f));
        self
    }
    pub fn on_column_reordered(
        mut self,
        f: impl Fn(TableViewColumnReordered, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reordered = Some(Rc::new(f));
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
