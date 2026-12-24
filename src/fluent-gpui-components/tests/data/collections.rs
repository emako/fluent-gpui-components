use fluent_gpui_components::{TreeNode, TreeSelection};
#[test]
fn checked_items_follow_data_not_recycled_positions() {
    let mut nodes = vec![TreeNode::new("A"), TreeNode::new("B")];
    let mut selection = TreeSelection::default();
    selection.reconcile(&nodes);
    let ev = selection.set_selected(&nodes, &[0], true);
    assert_eq!(ev.added, vec![vec![0]]);
    nodes.swap(0, 1);
    selection.reconcile(&nodes);
    assert_eq!(selection.selected_paths(), vec![vec![1]]);
    nodes[1] = TreeNode::new("C");
    selection.reconcile(&nodes);
    assert!(selection.selected_paths().is_empty());
}
#[test]
fn keys_support_rename_duplicate_labels_reparenting_and_cascade() {
    let mut nodes = vec![TreeNode::new("parent").children(vec![
        TreeNode::new("x").key("a"),
        TreeNode::new("x").key("b"),
    ])];
    let mut selection = TreeSelection::default();
    selection.reconcile(&nodes);
    let event = selection.set_selected(&nodes, &[0], true);
    assert_eq!(event.added, vec![vec![0], vec![0, 0], vec![0, 1]]);
    let event = selection.set_selected(&nodes, &[0, 1], false);
    assert_eq!(event.removed, vec![vec![0], vec![0, 1]]);
    let mut a = nodes[0].children.remove(0);
    a.text = "renamed".into();
    nodes.push(a);
    selection.reconcile(&nodes);
    assert_eq!(selection.selected_paths(), vec![vec![1]]);
    assert_eq!(TreeNode::path_for_key(&nodes, "a"), Some(vec![1]));
}

#[test]
fn selection_model_supports_ranges_deltas_and_resize() {
    use fluent_gpui_components::SelectionModel;
    let mut model = SelectionModel::new(10);
    model.select_range(2..7);
    model.deselect_range(4..5);
    assert_eq!(model.selected_ranges(), vec![2..4, 5..7]);
    assert_eq!(model.selected_indices(), vec![2, 3, 5, 6]);
    model.set_item_count(6);
    assert_eq!(model.selected_indices(), vec![2, 3, 5]);
    model.select_all();
    model.deselect_range(3..usize::MAX);
    assert_eq!(model.selected_indices(), vec![0, 1, 2]);
    model.deselect_all();
    assert!(model.selected_indices().is_empty());
}

#[test]
fn list_keyboard_select_all_reports_the_entire_change_and_separate_invocation() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, div, point, px};
    use std::{cell::RefCell, rc::Rc};
    struct Root(Rc<RefCell<Vec<SelectionChanged>>>, Rc<RefCell<Vec<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changes = self.0.clone();
            let invoked = self.1.clone();
            list_view("list", 6, |_| div())
                .single_selection_follows_focus(false)
                .multi_select_check_box_enabled(false)
                .height(260.)
                .item_height(40.)
                .selection_mode(ListSelectionMode::Extended)
                .on_selection_changed(move |change, _, _| changes.borrow_mut().push(change))
                .on_item_click(move |index, _, _| invoked.borrow_mut().push(index))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let events = Rc::new(RefCell::new(Vec::new()));
    let clicks = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(events.clone(), clicks.clone()));
    cx.simulate_click(point(px(60.), px(20.)), Modifiers::default());
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(*clicks.borrow(), vec![0]);
    let events = events.borrow();
    assert_eq!(events[0].selected, vec![0]);
    assert_eq!(events[1].added, vec![1, 2, 3, 4, 5]);
    assert_eq!(events[1].selected, vec![0, 1, 2, 3, 4, 5]);
}

#[test]
fn grid_and_listbox_support_control_shift_and_select_all() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, div, point, px};
    use std::{cell::RefCell, rc::Rc};
    struct Root(bool, Rc<RefCell<Vec<SelectionChanged>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changes = self.1.clone();
            let cb =
                move |change, _: &mut Window, _: &mut gpui::App| changes.borrow_mut().push(change);
            if self.0 {
                grid_view("grid", 6, |_| div())
                    .columns(1)
                    .item_size(140., 40.)
                    .height(260.)
                    .selection_mode(ListSelectionMode::Extended)
                    .on_selection_changed(cb)
                    .into_any_element()
            } else {
                list_box("box", ["0", "1", "2", "3", "4", "5"])
                    .height(260.)
                    .selection_mode(ListSelectionMode::Extended)
                    .on_selection_changed(cb)
                    .into_any_element()
            }
        }
    }
    for grid in [false, true] {
        let mut app = TestAppContext::single();
        app.update(init);
        let events = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = app.add_window_view(|_, _| Root(grid, events.clone()));
        cx.simulate_click(point(px(60.), px(20.)), Modifiers::default());
        cx.simulate_click(
            point(px(60.), px(100.)),
            Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        cx.simulate_click(
            point(px(60.), px(60.)),
            Modifiers {
                control: true,
                ..Default::default()
            },
        );
        cx.simulate_keystrokes("ctrl-a");
        let e = events.borrow();
        assert_eq!(e.len(), 4, "grid={grid} events={e:?}");
        assert_eq!(e[1].selected, [0, 1, 2]);
        assert_eq!(e[2].removed, [1]);
        assert_eq!(e[3].added, [1, 3, 4, 5]);
    }
}

#[test]
fn repeater_virtualizes_and_realizes_requested_index() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, Styled, TestAppContext, Window, div, px};
    use std::{cell::RefCell, rc::Rc};
    struct Root(ItemsRepeaterHandle, Rc<RefCell<Vec<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            items_repeater("100k", 100_000, move |i| {
                log.borrow_mut().push(i);
                div().h(px(32.))
            })
            .height(128.)
            .item_size(120., 32.)
            .columns(2)
            .cache_rows(1)
            .handle(self.0.clone())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ItemsRepeaterHandle::default();
    let log = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(h.clone(), log.clone()));
    assert!(log.borrow().len() < 100);
    assert!(h.try_get_element(0).is_some());
    assert!(h.try_get_element(90_000).is_none());
    cx.update(|w, _| h.bring_into_view(90_000, w));
    cx.run_until_parked();
    assert!(h.try_get_element(90_000).is_some());
    assert!(h.try_get_element(0).is_none());
    assert!(log.borrow().len() < 200);
}
#[test]
fn keyed_source_rejects_duplicates_and_maps_values_after_sort() {
    use fluent_gpui_components::ItemsSourceView;
    let source = ItemsSourceView::new([("A", 7), ("B", 5)], |i| i.0).unwrap();
    assert_eq!(source.index_from_key("B"), Some(1));
    assert_eq!(source.get(0).unwrap().1, 7);
    assert_eq!(source.key_from_index(0).unwrap().as_ref(), "A");
    let m = fluent_gpui_components::SelectionModel::from_indices(2, [1]);
    assert_eq!(source.selected_items(&m), [&("B", 5)]);
    let sorted = ItemsSourceView::new([("B", 5), ("A", 7)], |i| i.0).unwrap();
    assert_eq!(sorted.index_from_key("B"), Some(0));
    assert!(ItemsSourceView::new([("A", 1), ("A", 2)], |i| i.0).is_err());
}

#[test]
fn items_view_selects_then_invokes_and_reports_current_index() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, div, point, px};
    use std::{cell::RefCell, rc::Rc};
    struct Root(ItemsViewHandle, Rc<RefCell<Vec<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            items_view("items", 100, |_| div())
                .height(160.)
                .item_size(120., 40.)
                .columns(3)
                .handle(self.0.clone())
                .on_item_invoked(move |i, _, _| log.borrow_mut().push(i))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ItemsViewHandle::default();
    let log = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(h.clone(), log.clone()));
    cx.simulate_click(point(px(60.), px(20.)), Modifiers::default());
    cx.simulate_keystrokes("right down enter");
    assert_eq!(h.current_item_index(), Some(4));
    assert_eq!(h.selected_indices(), vec![4]);
    assert_eq!(*log.borrow(), vec![0, 4]);
}

#[test]
fn reorder_callbacks_only_fire_for_accepted_drags_over_other_rows() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, IntoElement, Modifiers, MouseButton, Render, TestAppContext, Window, div, point,
        px,
    };
    use std::{cell::RefCell, rc::Rc};
    type Moves = Rc<RefCell<Vec<(usize, usize)>>>;
    struct Root(usize, bool, Moves, ListViewHandle, Moves);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.2.clone();
            let accept = self.1;
            let completed = self.4.clone();
            let moved = move |from: usize, to: usize, _: &mut Window, _: &mut gpui::App| {
                log.borrow_mut().push((from, to))
            };
            match self.0 {
                0 => list_view("list", 8, |_| div())
                    .handle(self.3.clone())
                    .can_drag_items(true)
                    .can_reorder_items(true)
                    .reorder_mode(ListViewReorderMode::Enabled)
                    .on_drag_items_completed(move |event, _, _| {
                        assert!(event.reordered);
                        completed
                            .borrow_mut()
                            .push((event.source, event.target.unwrap()))
                    })
                    .height(240.)
                    .item_height(40.)
                    .on_move(moved)
                    .on_drag_items_starting(move |_, _, _| accept)
                    .into_any_element(),
                1 => grid_view("grid", 8, |_| div())
                    .height(240.)
                    .item_size(140., 40.)
                    .columns(1)
                    .on_move(moved)
                    .on_drag_items_starting(move |_, _, _| accept)
                    .into_any_element(),
                _ => tree_view(
                    "tree",
                    vec![
                        TreeNode::new("a"),
                        TreeNode::new("b"),
                        TreeNode::new("c"),
                        TreeNode::new("d"),
                    ],
                )
                .height(240.)
                .can_drag_items(true)
                .can_reorder_items(true)
                .on_drag_items_completed(move |event, _, _| {
                    assert!(event.reordered);
                    completed
                        .borrow_mut()
                        .push((event.source[0], event.target.unwrap()[0]))
                })
                .on_move(move |a, b, w, cx| moved(a[0], b[0], w, cx))
                .on_drag_items_starting(move |_, _, _| accept)
                .into_any_element(),
            }
        }
    }
    for kind in 0..3 {
        for accept in [false, true] {
            let mut app = TestAppContext::single();
            app.update(init);
            let events = Rc::new(RefCell::new(Vec::new()));
            let h = ListViewHandle::default();
            let done = Moves::default();
            let (_, cx) = app.add_window_view(|_, _| {
                Root(kind, accept, events.clone(), h.clone(), done.clone())
            });
            let start = point(px(65.), px(18.));
            let end = point(px(65.), px(96.));
            cx.simulate_click(start, Modifiers::default());
            assert!(events.borrow().is_empty());
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
            if kind == 0 {
                assert_eq!(h.is_drag_source(0), accept);
            }
            cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
            assert!(!h.is_drag_source(0));
            if kind != 1 {
                assert_eq!(*done.borrow(), *events.borrow());
            }
            assert_eq!(
                *events.borrow(),
                if accept { vec![(0, 2)] } else { vec![] },
                "kind={kind}"
            );
        }
    }
}

#[test]
fn initial_scroll_request_reaches_a_virtual_row_after_layout() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div};
    use std::{cell::RefCell, rc::Rc};
    struct Root(Rc<RefCell<Vec<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let seen = self.0.clone();
            list_view("large", 100_000, move |i| {
                seen.borrow_mut().push(i);
                div()
            })
            .height(160.)
            .item_height(40.)
            .scroll_into_view(90_000)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let rows = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(rows.clone()));
    cx.run_until_parked();
    assert!(rows.borrow().contains(&90_000), "{rows:?}");
    assert!(rows.borrow().len() < 200);
}

#[test]
fn items_view_selection_tracks_keys_and_drops_deleted_current_item() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, div, point, px};
    use std::{cell::RefCell, rc::Rc};
    type Source = ItemsSourceView<&'static str>;
    struct Root(
        ItemsViewHandle,
        Rc<RefCell<Rc<Source>>>,
        Rc<RefCell<Vec<SelectionChanged>>>,
    );
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changes = self.2.clone();
            ItemsView::from_source("rows", self.1.borrow().clone(), |_| div())
                .handle(self.0.clone())
                .item_size(140., 40.)
                .columns(1)
                .height(240.)
                .on_selection_changed(move |e, _, _| changes.borrow_mut().push(e))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ItemsViewHandle::default();
    let data = Rc::new(RefCell::new(Rc::new(
        Source::new(["a", "b"], |s| *s).unwrap(),
    )));
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(h.clone(), data.clone(), log.clone()));
    cx.simulate_click(point(px(30.), px(20.)), Modifiers::default());
    assert_eq!(h.selected_indices(), [0]);
    for (items, index) in [
        (vec!["b", "a"], Some(1)),
        (vec!["z", "b", "a"], Some(2)),
        (vec!["z", "b"], None),
    ] {
        data.replace(Rc::new(Source::new(items, |s| *s).unwrap()));
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert_eq!(h.current_item_index(), index);
        assert_eq!(h.selected_indices(), index.into_iter().collect::<Vec<_>>());
    }
    assert_eq!(log.borrow().last().unwrap().removed, [2]);
}

#[test]
fn lazy_children_inherit_an_explicit_check_and_disabled_nodes_are_skipped() {
    let mut nodes = vec![
        TreeNode::new("parent")
            .key("a")
            .has_unrealized_children(true),
    ];
    let mut state = TreeSelection::default();
    state.set_selected(&nodes, &[0], true);
    nodes[0].children = vec![
        TreeNode::new("first"),
        TreeNode::new("disabled").disabled(true),
    ];
    state.reconcile(&nodes);
    assert_eq!(state.selected_paths(), vec![vec![0], vec![0, 0]]);
    state.deselect_all();
    state.select_all(&nodes);
    assert_eq!(state.selected_paths(), vec![vec![0], vec![0, 0]]);
    nodes.clear();
    let delta = state.reconcile(&nodes);
    assert_eq!(delta.removed, vec![vec![0], vec![0, 0]]);
    assert!(state.selected_paths().is_empty());
}

#[test]
fn list_selection_moves_without_wrong_key_events_then_reports_deletion() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, IntoElement, Modifiers, Render, SharedString, TestAppContext, Window, div, point,
        px,
    };
    use std::{cell::RefCell, rc::Rc};
    type Source = ItemsSourceView<&'static str>;
    #[derive(Default)]
    struct Log {
        indices: RefCell<Vec<SelectionChanged>>,
        keys: RefCell<Vec<SelectionChanged<SharedString>>>,
    }
    struct Root(Rc<RefCell<Rc<Source>>>, Rc<Log>, ListSelectionMode);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let indices = self.1.clone();
            let keys = indices.clone();
            ListView::from_source("rows", self.0.borrow().clone(), |_| div())
                .item_height(40.)
                .height(240.)
                .selection_mode(self.2)
                .on_selection_changed(move |e, _, _| indices.indices.borrow_mut().push(e))
                .on_selection_keys_changed(move |e, _, _| keys.keys.borrow_mut().push(e))
        }
    }
    for mode in [ListSelectionMode::Single, ListSelectionMode::Extended] {
        let mut app = TestAppContext::single();
        app.update(init);
        let data = Rc::new(RefCell::new(Rc::new(
            Source::new(["a", "b"], |s| *s).unwrap(),
        )));
        let log = Rc::new(Log::default());
        let (_, cx) = app.add_window_view(|_, _| Root(data.clone(), log.clone(), mode));
        cx.simulate_click(point(px(30.), px(20.)), Modifiers::default());
        for items in [vec!["b", "a"], vec!["z", "b", "a"], vec!["z", "b"]] {
            data.replace(Rc::new(Source::new(items, |s| *s).unwrap()));
            cx.update(|w, _| w.refresh());
            cx.run_until_parked();
        }
        let keys = log.keys.borrow();
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert_eq!(keys[0].added, [SharedString::from("a")]);
        assert_eq!(keys[1].removed, [SharedString::from("a")]);
        assert_eq!(
            log.indices
                .borrow()
                .iter()
                .map(|e| e.selected.clone())
                .collect::<Vec<_>>(),
            vec![vec![0], vec![1], vec![2], vec![]]
        );
    }
}

#[test]
fn incremental_page_rejects_stale_results_retries_failures_and_stops_at_end() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    struct Root(
        IncrementalLoading,
        Rc<Cell<usize>>,
        Rc<RefCell<Vec<LoadMoreRequest>>>,
    );
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let pending = self.2.clone();
            list_view("paged", self.1.get(), |_| div())
                .item_height(40.)
                .height(160.)
                .data_fetch_size(25)
                .incremental_loading(self.0.clone(), 2, move |request, _, _| {
                    pending.borrow_mut().push(request)
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let loader = IncrementalLoading::default();
    let count = Rc::new(Cell::new(2));
    let q = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(loader.clone(), count.clone(), q.clone()));
    cx.run_until_parked();
    assert_eq!(q.borrow().len(), 1);
    let old = q.borrow_mut().pop().unwrap();
    assert_eq!(old.start_index, 2);
    assert_eq!(old.requested_count, 25);
    cx.update(|w, _| loader.reset(w));
    cx.run_until_parked();
    assert_eq!(q.borrow().len(), 1);
    assert!(!old.check_current());
    cx.update(|w, _| assert!(!old.complete(false, w)));
    let next = q.borrow_mut().pop().unwrap();
    assert!(next.check_current());
    cx.update(|w, _| assert!(next.fail(w)));
    cx.run_until_parked();
    assert_eq!(loader.state(), LoadingState::Failed);
    assert!(q.borrow().is_empty());
    cx.update(|w, _| assert!(loader.retry(w)));
    cx.run_until_parked();
    let retry = q.borrow_mut().pop().unwrap();
    cx.update(|w, _| {
        assert!(retry.complete(true, w));
        count.set(4)
    });
    cx.run_until_parked();
    let last = q.borrow_mut().pop().unwrap();
    assert_eq!(last.start_index, 4);
    cx.update(|w, _| assert!(last.complete(false, w)));
    cx.run_until_parked();
    assert!(!loader.has_more_items());
    assert!(q.borrow().is_empty());
}

#[test]
fn disabled_collection_templates_cannot_activate_embedded_buttons() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, InputEvent, IntoElement, KeyUpEvent, Keystroke, Modifiers, Render, TestAppContext,
        Window, point, px,
    };
    use std::{cell::Cell, rc::Rc};
    struct Root(usize, Rc<Cell<u32>>, Rc<Cell<bool>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let row = move |_| {
                let log = log.clone();
                button("inner", "Hit")
                    .width(120.)
                    .on_click(move |_, _| log.set(log.get() + 1))
            };
            let enabled = self.2.get();
            match self.0 {
                0 => list_view("l", 1, row)
                    .height(80.)
                    .item_height(40.)
                    .enabled(enabled)
                    .into_any_element(),
                1 => grid_view("g", 1, row)
                    .height(80.)
                    .item_size(160., 48.)
                    .columns(1)
                    .enabled(enabled)
                    .into_any_element(),
                2 => list_box_items("b", [row(0)])
                    .height(80.)
                    .enabled(enabled)
                    .into_any_element(),
                _ => items_view("v", 1, row)
                    .height(80.)
                    .item_size(160., 48.)
                    .columns(1)
                    .enabled(enabled)
                    .into_any_element(),
            }
        }
    }
    for i in 0..4 {
        let mut app = TestAppContext::single();
        app.update(init);
        let log = Rc::new(Cell::new(0));
        let enabled = Rc::new(Cell::new(false));
        let (_, cx) = app.add_window_view(|_, _| Root(i, log.clone(), enabled.clone()));
        cx.simulate_click(point(px(53.), px(20.)), Modifiers::default());
        assert_eq!(log.get(), 0, "disabled pointer on {i}");
        cx.update(|w, cx| w.focus_next(cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.update(|w, cx| {
            w.dispatch_event(
                KeyUpEvent {
                    keystroke: Keystroke::parse("enter").unwrap(),
                }
                .to_platform_input(),
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(log.get(), 0, "disabled keyboard on {i}");
        enabled.set(true);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.simulate_click(point(px(53.), px(20.)), Modifiers::default());
        assert_eq!(log.get(), 1, "positive control on {i}");
    }
}

#[test]
fn listbox_and_grid_initial_scroll_make_the_requested_row_clickable() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, IntoElement, Modifiers, Render, Styled, TestAppContext, Window, div, point, px,
    };
    use std::{cell::Cell, rc::Rc};
    struct View(bool, Rc<Cell<Option<usize>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hit = self.1.clone();
            if self.0 {
                grid_view("gallery", 100, |_| div())
                    .columns(1)
                    .item_size(150., 40.)
                    .height(120.)
                    .scroll_into_view(90)
                    .on_item_click(move |i, _, _| hit.set(Some(i)))
                    .into_any_element()
            } else {
                list_box_items(
                    "gallery",
                    (0..100).map(|i| div().h(px(if i % 2 == 0 { 30. } else { 55. }))),
                )
                .height(120.)
                .scroll_into_view(90)
                .on_item_click(move |i, _, _| hit.set(Some(i)))
                .into_any_element()
            }
        }
    }
    for grid in [false, true] {
        let mut app = TestAppContext::single();
        app.update(init);
        let hit = Rc::new(Cell::new(None));
        let (_, cx) = app.add_window_view(|_, _| View(grid, hit.clone()));
        cx.run_until_parked();
        cx.simulate_click(point(px(65.), px(102.)), Modifiers::default());
        assert_eq!(hit.get(), Some(90), "grid={grid}");
    }
}

#[test]
fn virtual_containers_report_recycling_budget_and_connected_bounds() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, px};
    use std::{cell::RefCell, rc::Rc, time::Duration};
    struct View(ListViewHandle, Rc<RefCell<Vec<ContainerContentChanging>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            list_view("notify", 500, |i| format!("Item {i}"))
                .header("Catalog")
                .footer("End")
                .header_transitions(ContentTransition::default())
                .footer_transitions(ContentTransition::default())
                .item_container_style(gpui::StyleRefinement::default())
                .item_container_transitions(ContentTransition::default())
                .choosing_item_container(|index, _, child| {
                    assert!(index < 500);
                    child
                })
                .swipe_enabled(false)
                .incremental_loading_trigger(IncrementalLoadingTrigger::None)
                .item_height(40.)
                .height(160.)
                .selection_mode(ListSelectionMode::Multiple)
                .handle(self.0.clone())
                .groups([250, 250], |_| "Default")
                .choosing_group_header_container(|i| format!("Group {i}"))
                .set_desired_container_update_duration(Duration::ZERO)
                .scrolling_placeholder(|_| div())
                .on_container_content_changing(move |ev, _, _| log.borrow_mut().push(ev))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let handle = ListViewHandle::default();
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), log.clone()));
    cx.run_until_parked();
    assert!(!handle.realized_items().is_empty());
    assert!(log.borrow().iter().any(|e| e.container.placeholder));
    assert!(!handle.realized_items().iter().any(|item| item.placeholder));
    assert!(handle.container_from_index(420).is_none());
    assert_eq!(
        handle.group_header_container_from_item_container(0),
        Some(0)
    );
    cx.update(|w, cx| {
        assert!(
            handle
                .prepare_connected_animation("card", 420, w, cx)
                .is_none()
        );
        let anim = handle
            .prepare_connected_animation("card", 0, w, cx)
            .unwrap();
        let bounds = handle.container_from_index(0).unwrap().bounds;
        assert!(bounds.size.height > px(0.));
        assert!(
            anim.try_start_connected_animation(bounds, ConnectedKind::Direct, w, cx)
                .is_some()
        );
        handle.scroll_into_view(420, w);
        handle.select_range(418..423, w);
        handle.deselect_range(420..421, w);
    });
    cx.run_until_parked();
    assert_eq!(handle.selected_ranges(), vec![418..420, 421..423]);
    cx.update(|w, _| handle.select_all(w));
    cx.run_until_parked();
    let all = handle.selected_ranges();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0], 0..500);
    assert!(handle.container_from_index(420).is_some());
    assert!(handle.container_from_index(0).is_none());
    assert_eq!(
        handle.group_header_container_from_item_container(420),
        Some(1)
    );
    assert!(
        log.borrow()
            .iter()
            .any(|e| e.in_recycle_queue && e.container.index == 0)
    );
    assert!(!handle.realized_items().iter().any(|item| item.placeholder));
}

#[test]
fn two_lists_synchronize_by_key_across_different_item_orders() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext, Window,
        div, point, px,
    };
    use std::rc::Rc;
    struct View(CurrentItem, ListViewHandle, ListViewHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let list = |name: &'static str, keys: [&'static str; 2], handle: ListViewHandle| {
                let source = Rc::new(ItemsSourceView::new(keys, |k| *k).unwrap());
                ListView::from_source(name, source, |item| *item)
                    .height(100.)
                    .item_height(40.)
                    .handle(handle)
                    .synchronize_current_item(self.0.clone())
            };
            div()
                .flex()
                .flex_col()
                .w(px(300.))
                .child(list("first", ["a", "b"], self.1.clone()))
                .child(list("second", ["b", "a"], self.2.clone()))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let current = CurrentItem::default();
    let a = ListViewHandle::default();
    let b = ListViewHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(current.clone(), a.clone(), b.clone()));
    cx.simulate_click(point(px(35.), px(18.)), Modifiers::default());
    assert_eq!(current.key().as_deref(), Some("a"));
    assert_eq!(a.selection().selected_indices(), [0]);
    assert_eq!(b.selection().selected_indices(), [1]);
    cx.update(|w, _| current.move_to(Some("b".into()), w));
    cx.run_until_parked();
    assert_eq!(a.selection().selected_indices(), [1]);
    assert_eq!(b.selection().selected_indices(), [0]);
}

#[test]
fn collapsed_descendants_stay_selected_without_a_realized_container() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, Window};
    struct View(TreeViewHandle, Vec<TreeNode>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            tree_view("tree", self.1.clone())
                .handle(self.0.clone())
                .selection_mode(TreeSelectionMode::Multiple)
                .selected_paths([vec![0]])
        }
    }
    let nodes = vec![
        TreeNode::new("Group")
            .key("group")
            .children(vec![TreeNode::new("Hidden").key("hidden")]),
    ];
    let h = TreeViewHandle::default();
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), nodes.clone()));
    cx.run_until_parked();
    assert_eq!(h.selected_nodes(), [vec![0], vec![0, 0]]);
    assert_eq!(h.selected_items(&nodes)[1].text, "Hidden");
    assert!(h.container_from_item("hidden").is_none());
    assert_eq!(h.container_from_item("group"), Some(0));
}

#[test]
fn tree_templates_keep_child_identity_through_a_keyboard_collapse_and_reopen() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
    use std::{cell::RefCell, rc::Rc};
    #[derive(Clone, Default)]
    struct View {
        h: TreeViewHandle,
        nodes: Rc<RefCell<Vec<TreeNode>>>,
        selected: Rc<RefCell<Vec<SelectionChanged<Vec<usize>>>>>,
        expand: Rc<RefCell<Vec<(usize, bool)>>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let name = self.nodes.clone();
            let events = self.expand.clone();
            let selection = self.selected.clone();
            tree_view("outline", self.nodes.borrow().clone())
                .height(160.)
                .handle(self.h.clone())
                .selection_mode(TreeSelectionMode::Single)
                .selected_path(Some(vec![0, 0]))
                .selected_key("child")
                .item_template(|node, info| format!("{} {}", info.depth, node.text))
                .item_container_style(TreeItemStyle::default())
                .item_container_style_selector(|_, info| TreeItemStyle {
                    foreground: info.selected.then_some(gpui::blue()),
                    glyph_size: Some(13.),
                    glyph_brush: Some(gpui::green()),
                    glyph_opacity: Some(0.7),
                    expanded_glyph: Some("ChevronDown".to_string()),
                    collapsed_glyph: Some("ChevronRight".to_string()),
                })
                .item_container_transitions(ContentTransition::default())
                .on_expand(move |index, expanded, w, _| {
                    TreeNode::set_expanded_at_path(&mut name.borrow_mut(), &[index], expanded);
                    events.borrow_mut().push((index, expanded));
                    w.refresh()
                })
                .on_selection_changed(move |delta, _, _| selection.borrow_mut().push(delta))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let v = View::default();
    let mut nodes = vec![
        TreeNode::new("Folder")
            .key("root")
            .children(vec![TreeNode::new("File").key("child")]),
    ];
    TreeNode::set_expanded_at_path(&mut nodes, &[0], true);
    v.nodes.replace(nodes);
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    assert_eq!(v.h.container_from_node(&[0, 0]), Some(1));
    assert_eq!(v.h.item_from_container(1).as_deref(), Some("child"));
    assert_eq!(v.h.parent(1).unwrap().key.as_deref(), Some("root"));
    cx.simulate_click(point(px(72.), px(20.)), Modifiers::default());
    assert!(v.selected.borrow().iter().any(|e| e.selected == [vec![0]]));
    cx.simulate_keystrokes("left");
    cx.run_until_parked();
    assert_eq!(v.h.container_from_node(&[0, 0]), None);
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert_eq!(v.h.item_from_container(1).as_deref(), Some("child"));
    assert_eq!(*v.expand.borrow(), [(0, false), (0, true)]);
}
#[test]
fn controlled_list_box_can_move_focus_without_changing_its_selection_until_enter() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
    use std::{cell::RefCell, rc::Rc};
    struct View(Rc<RefCell<Vec<SelectionChanged>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.0.clone();
            list_box("options", ["a", "b", "c"])
                .height(150.)
                .selection_mode(ListSelectionMode::Single)
                .selection_model(SelectionModel::from_indices(3, [0]))
                .single_selection_follows_focus(false)
                .on_selection_changed(move |e, _, _| log.borrow_mut().push(e))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(log.clone()));
    cx.simulate_click(point(px(32.), px(18.)), Modifiers::default());
    log.borrow_mut().clear();
    cx.simulate_keystrokes("down");
    assert!(log.borrow().is_empty());
    cx.simulate_keystrokes("enter");
    assert_eq!(*log.borrow(), [SelectionChanged::between([0], [1])]);
}

#[test]
fn grid_none_mode_allows_invocation_without_legacy_selection_requests() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, div, point, px};
    use std::{cell::Cell, rc::Rc};
    struct View(Rc<Cell<u32>>, Rc<Cell<u32>>, usize);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let selected = self.0.clone();
            let clicked = self.1.clone();
            let invoke =
                move |_: usize, _: &mut Window, _: &mut gpui::App| clicked.set(clicked.get() + 1);
            let mode = ListSelectionMode::None;
            match self.2 {
                0 => grid_view("gallery", 6, |_| div())
                    .columns(2)
                    .height(140.)
                    .item_size(70., 60.)
                    .selection_mode(mode)
                    .on_select(move |_, _, _| selected.set(selected.get() + 1))
                    .on_item_click(invoke)
                    .into_any_element(),
                1 => list_view("rows", 6, |i| format!("Item {i}"))
                    .height(140.)
                    .item_height(40.)
                    .selection_mode(mode)
                    .on_select(move |_, _, _| selected.set(selected.get() + 1))
                    .on_item_click(invoke)
                    .into_any_element(),
                _ => list_box("box", ["One", "Two", "Three"])
                    .height(140.)
                    .selection_mode(mode)
                    .on_select(move |_, _, _| selected.set(selected.get() + 1))
                    .on_item_click(invoke)
                    .into_any_element(),
            }
        }
    }
    for kind in 0..3 {
        let mut app = TestAppContext::single();
        app.update(init);
        let selected = Rc::new(Cell::new(0));
        let clicked = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| View(selected.clone(), clicked.clone(), kind));
        cx.simulate_click(point(px(20.), px(24.)), Modifiers::default());
        cx.simulate_keystrokes("down enter");
        assert_eq!(clicked.get(), 2, "invoked {kind}");
        assert_eq!(selected.get(), 0, "selected {kind}");
    }
}

#[test]
fn grid_virtual_containers_share_selection_ranges_and_loading_without_stale_slots() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, px};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Duration,
    };
    struct View(
        GridViewHandle,
        IncrementalLoading,
        Rc<Cell<usize>>,
        Rc<RefCell<Vec<ContainerContentChanging>>>,
        Rc<Cell<bool>>,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if !self.4.get() {
                return div().into_any_element();
            }
            let n = self.2.clone();
            let events = self.3.clone();
            grid_view("tiles", 120, |i| format!("Item {i}"))
                .columns(3)
                .item_size(80., 60.)
                .height(200.)
                .selection_mode(ListSelectionMode::Multiple)
                .multi_select_check_box_enabled(true)
                .handle(self.0.clone())
                .header("Catalog")
                .footer("End")
                .header_transitions(Default::default())
                .footer_transitions(Default::default())
                .groups([60, 60], |_| "Unnamed")
                .choosing_group_header_container(|g| format!("Part {g}"))
                .choosing_item_container(|i, _, content| {
                    assert!(i < 120);
                    content
                })
                .item_container_style_selector(|_, _| Default::default())
                .item_container_transitions(Default::default())
                .set_desired_container_update_duration(Duration::ZERO)
                .scrolling_placeholder(|_| "Loading")
                .swipe_enabled(false)
                .on_container_content_changing(move |e, _, _| events.borrow_mut().push(e))
                .incremental_loading_trigger(IncrementalLoadingTrigger::Edge)
                .data_fetch_size(15)
                .incremental_loading(self.1.clone(), 2, move |page, w, _| {
                    assert_eq!(page.requested_count, 15);
                    n.set(n.get() + 1);
                    assert!(page.complete(false, w))
                })
                .into_any_element()
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let handle = GridViewHandle::default();
    let events = Rc::new(RefCell::new(vec![]));
    let pages = Rc::new(Cell::new(0));
    let mounted = Rc::new(Cell::new(true));
    let (_, cx) = app.add_window_view(|_, _| {
        View(
            handle.clone(),
            Default::default(),
            pages.clone(),
            events.clone(),
            mounted.clone(),
        )
    });
    cx.run_until_parked();
    let first = handle.container_from_index(0).unwrap();
    assert_eq!(first.bounds.size.width, px(76.));
    assert_eq!(first.bounds.size.height, px(56.));
    assert!(events.borrow().iter().any(|e| e.container.placeholder));
    assert!(handle.realized_items().len() < 40);
    assert_eq!(pages.get(), 0);
    cx.update(|w, _| {
        handle.scroll_into_view(119, w);
        handle.select_range(110..120, w);
        handle.deselect_range(112..115, w);
    });
    cx.run_until_parked();
    assert_eq!(handle.selected_ranges(), [110..112, 115..120]);
    assert_eq!(
        handle.group_header_container_from_item_container(119),
        Some(1)
    );
    let last = handle.container_from_index(119).unwrap();
    assert!(last.selected && !last.placeholder);
    assert!(
        events
            .borrow()
            .iter()
            .any(|e| e.in_recycle_queue && e.container.index == 0)
    );
    assert!(handle.container_from_index(0).is_none());
    assert_eq!(pages.get(), 1);
    cx.update(|w, cx| {
        assert!(
            handle
                .prepare_connected_animation("tile", 119, w, cx)
                .is_some()
        );
        handle.select_all(w)
    });
    cx.run_until_parked();
    assert_eq!(handle.selection().selected_indices().len(), 120);
    assert_eq!(pages.get(), 1);
    mounted.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(
        handle.realized_items().is_empty(),
        "no container survives unmount"
    );
}

#[test]
fn keyed_grid_current_item_tracks_rows_across_sort_and_repeated_scroll_requests() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    struct View(
        GridViewHandle,
        CurrentItem,
        Rc<Cell<bool>>,
        Rc<RefCell<Vec<usize>>>,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let keys = if self.2.get() {
                ["B", "C", "A"]
            } else {
                ["A", "B", "C"]
            };
            let source = Rc::new(ItemsSourceView::new(keys, |k| *k).unwrap());
            let events = self.3.clone();
            GridView::from_source("letters", source, |s| *s)
                .columns(1)
                .item_size(90., 72.)
                .height(72.)
                .handle(self.0.clone())
                .synchronize_current_item(self.1.clone())
                .on_selection_changed(move |ev, _, _| events.borrow_mut().extend(ev.selected))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = GridViewHandle::default();
    let current = CurrentItem::default();
    let swap = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) =
        app.add_window_view(|_, _| View(h.clone(), current.clone(), swap.clone(), log.clone()));
    cx.simulate_click(point(px(30.), px(20.)), Modifiers::default());
    assert_eq!(current.key().as_deref(), Some("A"));
    swap.set(true);
    cx.update(|w, _| h.scroll_into_view(2, w));
    cx.run_until_parked();
    assert_eq!(h.selection().first_selected(), Some(2));
    assert_eq!(h.container_from_index(2).unwrap().key.as_ref(), "A");
    for i in [0, 2, 0] {
        cx.update(|w, _| h.scroll_into_view(i, w));
        cx.run_until_parked();
        let item = h.container_from_index(i).unwrap();
        assert!(
            item.bounds.top().abs() <= px(1.),
            "index {i} {:?}",
            item.bounds
        );
    }
    cx.update(|w, _| current.move_to(Some("C".into()), w));
    cx.run_until_parked();
    assert_eq!(h.selection().first_selected(), Some(1));
    assert_eq!(*log.borrow(), [0, 2, 1]);
}

#[test]
fn fixed_height_listbox_only_builds_nearby_rows_and_reveals_the_end_from_the_keyboard() {
    use fluent_gpui_components::*;
    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, div, point, px};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    struct View(Rc<RefCell<Vec<usize>>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.borrow_mut().clear();
            let rendered = self.0.clone();
            let invoked = self.1.clone();
            list_box_custom("long", 4000, move |i, _| {
                rendered.borrow_mut().push(i);
                div().child(format!("Row {i}"))
            })
            .item_height(40.)
            .height(160.)
            .gap(2.)
            .scroll_into_view(1700)
            .on_item_click(move |i, _, _| invoked.set(i))
        }
    }
    use gpui::ParentElement;
    let mut app = TestAppContext::single();
    app.update(init);
    let rendered = Rc::new(RefCell::new(vec![]));
    let hit = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(rendered.clone(), hit.clone()));
    cx.run_until_parked();
    assert!(
        rendered.borrow().len() <= 16,
        "built {} rows in the last redraw",
        rendered.borrow().len()
    );
    assert!(rendered.borrow().contains(&1700));
    println!(
        "ListBox realized {} of 4000 fixed-height items after ScrollIntoView(1700)",
        rendered.borrow().len()
    );
    cx.simulate_click(point(px(30.), px(145.)), Modifiers::default());
    assert_eq!(hit.get(), 1700);
    cx.simulate_keystrokes("end");
    assert!(rendered.borrow().contains(&3999));
    cx.simulate_click(point(px(30.), px(145.)), Modifiers::default());
    assert_eq!(hit.get(), 3999);
    cx.simulate_keystrokes("home");
    assert!(rendered.borrow().contains(&0));
    cx.simulate_click(point(px(30.), px(18.)), Modifiers::default());
    assert_eq!(hit.get(), 0);
}

#[test]
fn five_selectors_share_duplicate_labels_by_key_and_preview_tracks_sort_before_commit() {
    use fluent_gpui_components::*;
    use gpui::{
        Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext, Window,
        div, point, px,
    };
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    type Log = Rc<RefCell<Vec<usize>>>;
    struct View {
        frames: usize,
        cursor: CurrentItem,
        combo: ComboBoxHandle,
        list: ListViewHandle,
        grid: GridViewHandle,
        sorted: Rc<Cell<bool>>,
        flip: Log,
        box_events: Log,
        commits: Log,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.frames += 1;
            // Recreating an immutable data source during Render must converge.
            assert!(self.frames < 64, "five selectors did not settle");
            let source = Rc::new(
                ItemsSourceView::new(
                    if self.sorted.get() {
                        ["B", "C", "A"]
                    } else {
                        ["A", "B", "C"]
                    },
                    |s| *s,
                )
                .unwrap(),
            );
            let commits = self.commits.clone();
            let events = self.box_events.clone();
            let shown = self.flip.clone();
            shown.borrow_mut().clear();
            div()
                .w(px(380.))
                .flex()
                .flex_col()
                .child(
                    ComboBox::from_source("option", &source, |_| "Same".into())
                        .handle(self.combo.clone())
                        .synchronize_current_item(self.cursor.clone())
                        .on_selection_changed(move |e, _, _| {
                            commits.borrow_mut().extend(e.selected)
                        }),
                )
                .child(
                    ListBox::from_shared_source("box", source.clone(), |_| "Same")
                        .height(120.)
                        .synchronize_current_item(self.cursor.clone())
                        .on_selection_changed(move |e, _, _| {
                            events.borrow_mut().extend(e.selected)
                        }),
                )
                .child(
                    ListView::from_source("list", source.clone(), |_| "Same")
                        .height(120.)
                        .handle(self.list.clone())
                        .synchronize_current_item(self.cursor.clone()),
                )
                .child(
                    GridView::from_source("tiles", source.clone(), |_| "Same")
                        .height(66.)
                        .columns(3)
                        .item_size(80., 60.)
                        .handle(self.grid.clone())
                        .synchronize_current_item(self.cursor.clone()),
                )
                .child(
                    FlipView::from_source("flip", source, move |name| {
                        shown.borrow_mut().push(match *name {
                            "A" => 1,
                            "B" => 2,
                            _ => 3,
                        });
                        *name
                    })
                    .height(95.)
                    .synchronize_current_item(self.cursor.clone()),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let sorted = Rc::new(Cell::new(false));
    let combo = ComboBoxHandle::default();
    let cursor = CurrentItem::default();
    let list = ListViewHandle::default();
    let grid = GridViewHandle::default();
    let commits = Log::default();
    let flip = Log::default();
    let events = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View {
        frames: 0,
        cursor: cursor.clone(),
        combo: combo.clone(),
        list: list.clone(),
        grid: grid.clone(),
        sorted: sorted.clone(),
        flip: flip.clone(),
        box_events: events.clone(),
        commits: commits.clone(),
    });
    cx.update(|w, cx| {
        cursor.move_to(Some("A".into()), w);
        w.focus_next(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| combo.selected_key(cx)).as_deref(),
        Some("A")
    );
    cx.simulate_keystrokes("f4 down");
    assert_eq!(cx.update(|_, cx| combo.preview_index(cx)), Some(1));
    assert_eq!(cursor.key().as_deref(), Some("A"));
    sorted.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| combo.preview_index(cx)), Some(0));
    assert_eq!(cx.update(|_, cx| combo.selected_index(cx)), Some(2));
    cx.simulate_keystrokes("enter");
    assert_eq!(cursor.key().as_deref(), Some("B"));
    assert_eq!(list.selection().first_selected(), Some(0));
    assert_eq!(grid.selection().first_selected(), Some(0));
    assert_eq!(*flip.borrow(), [2]);
    assert_eq!(*commits.borrow(), [0, 2, 0]);
    assert_eq!(*events.borrow(), [0, 2, 0]);
    cx.simulate_click(point(px(30.), px(93.)), Modifiers::default());
    assert_eq!(cursor.key().as_deref(), Some("C"));
    assert_eq!(
        cx.update(|_, cx| combo.selected_key(cx)).as_deref(),
        Some("C")
    );
    assert_eq!(*flip.borrow(), [3]);
}
