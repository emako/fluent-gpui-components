use fluent_gpui_components::*;
use gpui::{
    Context, IntoElement, Modifiers, ParentElement, Render, TestAppContext, Window, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
fn no_motion(cx: &mut gpui::App) {
    init(cx);
    FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
}
type Picks = Rc<RefCell<Vec<(usize, String)>>>;
#[test]
fn wheel_label_formatter_keeps_the_original_items_and_reduced_motion_clicks_notify() {
    struct View(Picks, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let picks = self.0.clone();
            let page = self.1.clone();
            div().child(
                looping_selector("wheel", ["Mon", "Tue", "Wed", "Thu"], page.get())
                    .item_height(32.)
                    .item_width(160.)
                    .height(160.)
                    .should_loop(false)
                    .item_template(|i, s| format!("{} - {}", i + 1, s).into())
                    .on_selection_changed(move |index, label, _, _| {
                        picks.borrow_mut().push((index, label.to_string()))
                    })
                    .on_select(move |i, w, _| {
                        page.set(i);
                        w.refresh()
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let log = Picks::default();
    let index = Rc::new(Cell::new(1));
    let (_, cx) = app.add_window_view(|_, _| View(log.clone(), index.clone()));
    cx.simulate_click(point(px(58.), px(112.)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(index.get(), 2);
    assert_eq!(*log.borrow(), [(2, "Wed".to_string())]);
    cx.simulate_keystrokes("down down home up");
    cx.run_until_parked();
    assert_eq!(
        *log.borrow(),
        [(2, "Wed".into()), (3, "Thu".into()), (0, "Mon".into())]
    );
}
#[test]
fn breadcrumb_item_clicked_reports_original_index_and_label_alongside_selection() {
    struct View(Picks, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let picks = self.0.clone();
            let selected = self.1.clone();
            div().child(
                breadcrumb_bar("crumbs", ["Root", "Folder", "Here"])
                    .width(540.)
                    .item_template(|_, v| div().child(v.clone()))
                    .on_item_clicked(move |i, item, _, _| {
                        picks.borrow_mut().push((i, item.to_string()))
                    })
                    .on_select(move |i, _, _| selected.set(i)),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let log = Picks::default();
    let index = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(log.clone(), index.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("right enter");
    assert_eq!(index.get(), 1);
    assert_eq!(*log.borrow(), [(1, "Folder".to_owned())]);
}
#[test]
fn selector_bar_and_flip_view_emit_deltas_only_when_the_controlled_selection_changes() {
    struct View(bool, Rc<RefCell<Vec<SelectionChanged>>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let pos = self.2.clone();
            let i = pos.get();
            let cb = move |next: usize, w: &mut Window, _: &mut gpui::App| {
                pos.set(next);
                w.refresh()
            };
            let changed = move |e: SelectionChanged, _: &mut Window, _: &mut gpui::App| {
                log.borrow_mut().push(e)
            };
            if self.0 {
                div().child(
                    flip_view("flip", 3, i)
                        .width(300.)
                        .height(180.)
                        .pages(["One", "Two", "Three"])
                        .use_touch_animations_for_all_navigation(true)
                        .on_selection_changed(changed)
                        .on_change(cb),
                )
            } else {
                div().child(
                    selector_bar(
                        "selectors",
                        vec![
                            SelectorBarItem::new("One").icon("Add"),
                            SelectorBarItem::new("Two").disabled(true),
                            SelectorBarItem::new("Three"),
                        ],
                        i,
                    )
                    .on_select(cb)
                    .on_selection_changed(changed),
                )
            }
        }
    }
    for flip in [false, true] {
        let mut app = TestAppContext::single();
        app.update(no_motion);
        let log = Rc::new(RefCell::new(vec![]));
        let pos = Rc::new(Cell::new(0));
        let (_, cx) = app.add_window_view(|_, _| View(flip, log.clone(), pos.clone()));
        cx.update(|w, cx| w.focus_next(cx));
        cx.run_until_parked();
        cx.simulate_keystrokes(if flip { "end end" } else { "right enter enter" });
        assert_eq!(pos.get(), 2, "flip {flip}");
        assert_eq!(*log.borrow(), [SelectionChanged::between([0], [2])]);
        pos.set(0);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert_eq!(log.borrow()[1], SelectionChanged::between([2], [0]));
    }
}
#[test]
fn overlay_pane_takes_escape_respects_veto_and_returns_focus_to_the_opener() {
    struct View(
        Rc<Cell<bool>>,
        Rc<Cell<bool>>,
        Rc<RefCell<Vec<&'static str>>>,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let cb = |v| {
                let log = self.2.clone();
                move |_: &mut Window, _: &mut gpui::App| log.borrow_mut().push(v)
            };
            let open = self.0.clone();
            let allow = self.1.clone();
            div().child(button("opener", "Menu")).child(
                split_view("pane")
                    .display_mode(SplitViewDisplayMode::Overlay)
                    .width(360.)
                    .height(210.)
                    .open_pane_length(160.)
                    .light_dismiss_overlay(true)
                    .pane_background(gpui::blue())
                    .pane_open(open.get())
                    .pane(button("inside", "Inside"))
                    .content("Body")
                    .before_pane_closing(move || allow.get())
                    .on_open(move |v, w, _| {
                        open.set(v);
                        w.refresh()
                    })
                    .on_pane_opening(cb("opening"))
                    .on_pane_opened(cb("opened"))
                    .on_pane_closing(cb("closing"))
                    .on_pane_closed(cb("closed")),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let log = Rc::new(RefCell::new(vec![]));
    let open = Rc::new(Cell::new(false));
    let allow = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| View(open.clone(), allow.clone(), log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    let source = cx.update(|w, cx| w.focused(cx).unwrap());
    open.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(open.get());
    assert_eq!(*log.borrow(), ["opening", "opened"]);
    allow.set(true);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!open.get());
    assert_eq!(*log.borrow(), ["opening", "opened", "closing", "closed"]);
    cx.update(|w, _| assert!(source.is_focused(w)));
}

#[test]
fn details_pane_adapts_to_container_width_and_blocks_clicks_behind_the_drawer() {
    use gpui::{InteractiveElement, MouseButton, Styled};

    struct View {
        width: f32,
        open: Rc<Cell<bool>>,
        clicks: Rc<Cell<usize>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            let open = self.open.clone();
            let main = div()
                .size_full()
                .on_mouse_down(MouseButton::Left, move |_, _, _| {
                    clicks.set(clicks.get() + 1);
                });
            div().w(px(self.width)).child(
                details_pane("inspector")
                    .height(240.)
                    .pane_width(180.)
                    .min_inline_width(500.)
                    .open(open.get())
                    .content(main)
                    .details("File properties")
                    .on_close(move |w, _| {
                        assert!(open.replace(false), "duplicate close request");
                        w.refresh();
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let open = Rc::new(Cell::new(true));
    let clicks = Rc::new(Cell::new(0));
    let (view, cx) = app.add_window_view(|_, _| View {
        width: 500.,
        open: open.clone(),
        clicks: clicks.clone(),
    });
    cx.run_until_parked();
    let left = point(px(30.), px(80.));
    cx.simulate_click(left, Modifiers::default());
    assert!(open.get());
    assert_eq!(clicks.get(), 1);
    view.update(cx, |view, cx| {
        view.width = 420.;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click(point(px(300.), px(170.)), Modifiers::default());
    assert!(open.get());
    assert_eq!(clicks.get(), 1, "pane covers the main view");
    cx.simulate_click(left, Modifiers::default());
    assert!(!open.get());
    assert_eq!(clicks.get(), 1);
    open.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(!open.get());
    open.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_click(point(px(392.), px(26.)), Modifiers::default());
    assert!(!open.get(), "close button");
}

#[test]
fn label_based_selection_resolves_underlying_items_not_the_formatted_strings() {
    struct View(Rc<RefCell<Vec<usize>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let report = self.0.clone();
            div()
                .child(
                    looping_selector("sort", ["A", "B", "C"], 0)
                        .item_template(|i, _| format!("Row {i}").into())
                        .selected_item("B")
                        .on_select(move |i, _, _| report.borrow_mut().push(i)),
                )
                .child(
                    selector_bar(
                        "mode",
                        vec![SelectorBarItem::new("A"), SelectorBarItem::new("B")],
                        0,
                    )
                    .selected_item("B"),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    assert_eq!(*log.borrow(), [2]);
}

#[test]
fn looping_selector_reaches_the_last_of_2400_items_and_wraps_without_an_index_jump() {
    struct View(Rc<Cell<usize>>, Picks);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let chosen = self.0.clone();
            let log = self.1.clone();
            looping_selector(
                "long-wheel",
                (0..2400).map(|i| format!("Row {i}")),
                chosen.get(),
            )
            .height(180.)
            .item_height(36.)
            .should_loop(true)
            .on_selection_changed(move |i, s, _, _| log.borrow_mut().push((i, s.to_string())))
            .on_select(move |i, w, _| {
                chosen.set(i);
                w.refresh()
            })
        }
    }
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let selected = Rc::new(Cell::new(0));
    let log = Picks::default();
    let (_, cx) = app.add_window_view(|_, _| View(selected.clone(), log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("end");
    assert_eq!(selected.get(), 2399);
    cx.simulate_keystrokes("down");
    assert_eq!(selected.get(), 0);
    cx.simulate_keystrokes("up");
    assert_eq!(selected.get(), 2399);
    cx.simulate_keystrokes("home");
    assert_eq!(
        *log.borrow(),
        [
            (2399, "Row 2399".into()),
            (0, "Row 0".into()),
            (2399, "Row 2399".into()),
            (0, "Row 0".into())
        ]
    );
}

#[test]
fn wheel_templates_receive_only_visible_rows_and_do_not_replace_original_values() {
    type Tiles = Rc<RefCell<Vec<(usize, bool)>>>;
    struct View(Tiles, Picks, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let tiles = self.0.clone();
            tiles.borrow_mut().clear();
            let events = self.1.clone();
            let active = self.2.clone();
            looping_selector("badges", (0..101).map(|i| format!("Row {i}")), active.get())
                .height(200.)
                .item_height(40.)
                .item_width(180.)
                .item_element_template(move |index, name, state| {
                    tiles.borrow_mut().push((index, state.selected));
                    div()
                        .child(font_icon("Calendar"))
                        .child(format!("{} · {}", index + 1, name))
                })
                .on_select(move |i, w, _| {
                    active.set(i);
                    w.refresh()
                })
                .on_selection_changed(move |i, item, _, _| {
                    events.borrow_mut().push((i, item.to_string()))
                })
        }
    }
    let tiles = Tiles::default();
    let events = Picks::default();
    let mut app = TestAppContext::single();
    app.update(no_motion);
    let (_, cx) =
        app.add_window_view(|_, _| View(tiles.clone(), events.clone(), Rc::new(Cell::new(45))));
    cx.run_until_parked();
    assert!(tiles.borrow().len() <= 7);
    assert!(tiles.borrow().contains(&(45, true)));
    cx.simulate_click(point(px(76.), px(140.)), Modifiers::default());
    assert_eq!(*events.borrow(), [(46, "Row 46".to_owned())]);
    assert!(tiles.borrow().contains(&(46, true)));
}
