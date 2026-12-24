use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Render, TestAppContext, Window, div};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone)]
struct File(&'static str, i32, &'static str, Option<&'static str>);
type Log = Rc<RefCell<Vec<String>>>;
struct View(TableViewHandle, Rc<Cell<bool>>, Log, Rc<Cell<bool>>);
impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut values = vec![
            File("root", 3, "A", None),
            File("file", 5, "A", Some("root")),
            File("other", 1, "A", None),
            File("last", 4, "B", None),
        ];
        if self.3.get() {
            values.remove(1);
        }
        let items = Rc::new(ItemsSourceView::new(values, |f| f.0).unwrap());
        let filter = self.1.clone();
        let changes = self.2.clone();
        let sorted = changes.clone();
        let reordered = changes.clone();
        table_view("files", items)
            .handle(self.0.clone())
            .height(280.)
            .column(TableViewColumn::new("name", "Name", |f: &File| f.0.into()).width(150.))
            .column(
                TableViewColumn::new("bytes", "Size", |f: &File| f.1.to_string().into())
                    .compare(|a, b| a.1.cmp(&b.1))
                    .min_width(80.)
                    .max_width(130.)
                    .width(115.)
                    .sort_cycle(TableViewSortCycle::AscendingDescendingNone),
            )
            .group_by(|f| f.2.into())
            .parent_key(|f| f.3.map(Into::into))
            .on_sorting(move |_| filter.get())
            .on_sorted(move |s, _, _| sorted.borrow_mut().push(format!("sort {:?}", s.direction)))
            .on_selection_changed(move |s, _, _| {
                changes
                    .borrow_mut()
                    .push(format!("select {:?}", s.selected))
            })
            .on_column_reordered(move |e, _, _| {
                reordered
                    .borrow_mut()
                    .push(format!("{} {} {}", e.column, e.old_index, e.new_index))
            })
    }
}
fn stable(cx: &mut gpui::App) {
    init(cx);
    FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
}
#[test]
fn table_keeps_selected_key_through_group_collapse_reorder_sort_veto_and_source_removal() {
    let mut app = TestAppContext::single();
    app.update(stable);
    let h = TableViewHandle::default();
    let allow = Rc::new(Cell::new(false));
    let log = Log::default();
    let remove = Rc::new(Cell::new(false));
    let (_, cx) =
        app.add_window_view(|_, _| View(h.clone(), allow.clone(), log.clone(), remove.clone()));
    cx.update(|w, _| h.expand_all_rows(w));
    cx.run_until_parked();
    assert_eq!(h.display_order(), [0, 1, 2, 3]);
    cx.update(|w, _| {
        assert!(h.select(1, w));
        assert!(!h.select(99, w));
        assert!(h.sort_by_column("bytes", SortDir::Ascending, w));
    });
    cx.run_until_parked();
    assert_eq!(h.display_order(), [0, 1, 2, 3], "sorting vetoed");
    assert_eq!(h.selected_key().as_deref(), Some("file"));
    assert_eq!(h.selected_index(), Some(1));
    assert_eq!(*log.borrow(), ["select [1]"]);
    allow.set(true);
    cx.update(|w, _| {
        assert!(h.toggle_sort_direction("bytes", w));
        assert!(h.reorder_column("bytes", 0, w));
        assert!(h.resize_column("bytes", 250., w));
    });
    cx.run_until_parked();
    assert_eq!(h.display_order(), [2, 0, 1, 3]);
    assert_eq!(h.selected_view_index(), Some(2));
    assert_eq!(h.column_order()[0].as_ref(), "bytes");
    assert_eq!(h.column_width("bytes"), Some(130.));
    assert!(log.borrow().iter().any(|s| s == "bytes 1 0"));
    cx.update(|w, _| h.collapse_all_rows(w));
    cx.run_until_parked();
    assert_eq!(h.display_order(), [2, 0, 3]);
    assert!(h.is_selected(1));
    assert!(h.selected_view_index().is_none());
    cx.update(|w, _| h.collapse_all_groups(w));
    cx.run_until_parked();
    assert!(h.display_order().is_empty());
    cx.update(|w, _| {
        h.expand_all_groups(w);
        h.expand_all_rows(w);
        h.toggle_sort_direction("bytes", w);
    });
    cx.run_until_parked();
    assert_eq!(h.display_order(), [0, 1, 2, 3]);
    cx.update(|w, _| {
        h.toggle_sort_direction("bytes", w);
    });
    cx.run_until_parked();
    assert!(h.sort().is_none());
    remove.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(h.selected_index(), None);
    let actual = log
        .borrow()
        .iter()
        .filter(|s| s.starts_with("select"))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(actual, ["select [1]", "select []"]);
}

#[test]
fn table_virtualizes_cells_and_sorts_numbers_separately_from_their_display_text() {
    struct Rows(TableViewHandle, Rc<Cell<usize>>, Rc<ItemsSourceView<usize>>);
    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.1.clone();
            count.set(0);
            table_view("numbers", self.2.clone())
                .height(220.)
                .handle(self.0.clone())
                .density(TableViewDensity::Compact)
                .column(
                    TableViewColumn::new("n", "Number", |i: &usize| i.to_string().into())
                        .compare(Ord::cmp)
                        .cell_template(move |_| {
                            count.set(count.get() + 1);
                            div()
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let h = TableViewHandle::default();
    let count = Rc::new(Cell::new(0));
    let items = Rc::new(ItemsSourceView::new(0..10_000, |i| i.to_string()).unwrap());
    let (_, cx) = app.add_window_view(|_, _| Rows(h.clone(), count.clone(), items.clone()));
    cx.update(|w, _| assert!(h.sort_by_column("n", SortDir::Descending, w)));
    cx.run_until_parked();
    assert_eq!(h.display_order()[..3], [9999, 9998, 9997]);
    println!(
        "TableView realized {} out of 10000 cells after descending sort",
        count.get()
    );
    assert!(
        (1..=16).contains(&count.get()),
        "built {} templates",
        count.get()
    );
    cx.update(|w, _| {
        h.select(9997, w);
    });
    cx.run_until_parked();
    assert_eq!(h.selected_item(&items), Some(&9997));
    cx.update(|w, _| {
        h.clear_sort(w);
        h.deselect_all(w);
    });
    cx.run_until_parked();
    assert_eq!(h.display_order()[0], 0);
    assert!(h.selected_item(&items).is_none());
}

#[test]
fn cycles_missing_parents_and_duplicate_column_ids_keep_all_items_and_unique_headers() {
    struct Cycle(TableViewHandle);
    impl Render for Cycle {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let input = Rc::new(
                ItemsSourceView::new(
                    [("a", "b"), ("b", "a"), ("c", "missing"), ("d", "d")],
                    |p| p.0,
                )
                .unwrap(),
            );
            table_view("cycles", input)
                .handle(self.0.clone())
                .selection_mode(TableViewSelectionMode::None)
                .column(TableViewColumn::new(
                    "name",
                    "Initial",
                    |_: &(&str, &str)| "unused".into(),
                ))
                .column(
                    TableViewColumn::new("name", "Name", |row: &(&str, &str)| {
                        row.0.to_owned().into()
                    })
                    .can_sort(false),
                )
                .parent_key(|row| Some(row.1.into()))
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let h = TableViewHandle::default();
    let (_, cx) = app.add_window_view(|_, _| Cycle(h.clone()));
    cx.update(|w, _| {
        h.expand_all_rows(w);
        assert!(!h.select(0, w));
        assert!(!h.sort_by_column("name", SortDir::Ascending, w));
    });
    cx.run_until_parked();
    let mut order = h.display_order();
    order.sort();
    assert_eq!(order, [0, 1, 2, 3]);
    assert_eq!(h.column_order().len(), 1);
    assert_eq!(h.selected_key(), None);
}
