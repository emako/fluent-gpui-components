use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window, point, px};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[test]
fn adaptive_thresholds_and_explicit_modes() {
    let view = navigation_view("v", vec![], 0)
        .compact_mode_threshold_width(400.)
        .expanded_mode_threshold_width(800.);
    assert_eq!(view.display_mode_at(399.), NavDisplayMode::Minimal);
    assert_eq!(view.display_mode_at(400.), NavDisplayMode::Compact);
    assert_eq!(view.display_mode_at(800.), NavDisplayMode::Expanded);
    assert_eq!(
        view.mode(NavPaneMode::Top).display_mode_at(480.),
        NavDisplayMode::Top
    );
}
#[test]
fn repeated_invocation_is_distinct_from_selection_and_can_be_nonselecting() {
    struct Root(
        Rc<Cell<usize>>,
        Rc<RefCell<Vec<(usize, usize)>>>,
        Rc<RefCell<Vec<usize>>>,
    );
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let selected = self.0.clone();
            let changes = self.1.clone();
            let inv = self.2.clone();
            navigation_view(
                "test",
                vec![
                    NavItem::item(0, None, "first"),
                    NavItem::item(1, None, "second"),
                    NavItem::item(2, None, "help"),
                ],
                selected.get(),
            )
            .mode(NavPaneMode::Left)
            .window_title_bar(true)
            .selects_on_invoked(2, false)
            .on_item_invoked(move |i, _, _| inv.borrow_mut().push(i))
            .on_selection_changed(move |old, new, _, _| changes.borrow_mut().push((old, new)))
            .on_select(move |i, w, _| {
                selected.set(i);
                w.refresh()
            })
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let state = Rc::new(Cell::new(0));
    let changes = Rc::new(RefCell::new(vec![]));
    let inv = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(state.clone(), changes.clone(), inv.clone()));
    for y in [66., 66., 106.] {
        cx.simulate_click(point(px(90.), px(y)), Modifiers::default());
    }
    assert_eq!(*inv.borrow(), [1, 1, 2]);
    assert_eq!(*changes.borrow(), [(0, 1)]);
    assert_eq!(state.get(), 1);
}

#[test]
fn ctrl_f4_respects_closability_cancellation_and_stable_id_while_awaiting() {
    #[derive(Default)]
    struct State {
        pinned: Cell<bool>,
        cancel: Cell<bool>,
        swapped: Cell<bool>,
        pending: RefCell<Option<CloseDeferral>>,
        calls: RefCell<Vec<usize>>,
    }
    struct Tabs(Rc<State>);
    impl Render for Tabs {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let state = self.0.clone();
            let closed = state.clone();
            let mut tabs = vec![
                TabItem::new("Document")
                    .key("A")
                    .closable(!state.pinned.get()),
                TabItem::new("Document").key("B"),
            ];
            if state.swapped.get() {
                tabs.swap(0, 1);
            }
            tab_view("test-tabs", tabs, 0)
                .height(180.)
                .can_add(false)
                .on_tab_close_requested(move |req, _, _| {
                    if state.cancel.get() {
                        req.cancel();
                    } else {
                        *state.pending.borrow_mut() = Some(req.get_deferral());
                    }
                })
                .on_close(move |index, _, _| closed.calls.borrow_mut().push(index))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let s = Rc::new(State::default());
    s.pinned.set(true);
    let (_, cx) = app.add_window_view(|_, _| Tabs(s.clone()));
    cx.simulate_click(point(px(40.), px(23.)), Modifiers::default());
    cx.simulate_keystrokes("ctrl-f4");
    assert!(s.pending.borrow().is_none());
    s.pinned.set(false);
    s.cancel.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-f4");
    assert!(s.calls.borrow().is_empty());
    s.cancel.set(false);
    cx.simulate_keystrokes("ctrl-f4");
    let pending = s.pending.borrow_mut().take().unwrap();
    s.swapped.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|w, cx| pending.complete(true, w, cx));
    cx.run_until_parked();
    assert_eq!(*s.calls.borrow(), [1]);
}

#[test]
fn external_tab_drop_uses_target_window_veto_and_unique_keys() {
    use gpui::div;
    #[derive(Default)]
    struct ViewState {
        tabs: RefCell<Vec<TabItem>>,
        enabled: Cell<bool>,
        accept: Cell<bool>,
        mounted: Cell<bool>,
        events: RefCell<Vec<&'static str>>,
        handle: TabViewHandle,
    }
    struct Root(Rc<ViewState>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if !self.0.mounted.get() {
                return div().into_any_element();
            }
            let over = self.0.clone();
            let check = over.clone();
            let drop = over.clone();
            let finish = over.clone();
            tab_view("same-id", self.0.tabs.borrow().clone(), 0)
                .handle(self.0.handle.clone())
                .height(150.)
                .enabled(self.0.enabled.get())
                .allow_drop_tabs(true)
                .on_tab_strip_drag_over(move |_, _, _| {
                    over.events.borrow_mut().push("over");
                    true
                })
                .on_external_torn_out_tabs_dropping(move |_, _, _| {
                    check.events.borrow_mut().push("dropping");
                    check.accept.get()
                })
                .on_tab_strip_drop(move |_, _, _| drop.events.borrow_mut().push("drop"))
                .on_external_torn_out_tabs_dropped(move |event, w, _| {
                    assert_eq!(event.new_window_id, Some(w.window_handle().window_id()));
                    finish.events.borrow_mut().push("dropped");
                    finish
                        .tabs
                        .borrow_mut()
                        .insert(event.destination.unwrap(), event.source.item)
                })
                .into_any_element()
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let a = Rc::new(ViewState::default());
    let b = Rc::new(ViewState::default());
    for (view, key) in [(&a, "a"), (&b, "b")] {
        view.enabled.set(true);
        view.mounted.set(true);
        view.tabs.borrow_mut().push(TabItem::new("File").key(key));
    }
    let (_, left) = app.add_window_view(|_, _| Root(a.clone()));
    let mut left = left.clone();
    let (_, right) = app.add_window_view(|_, _| Root(b.clone()));
    assert_ne!(a.handle.window_id(), b.handle.window_id());
    let source = a.handle.selected_item().unwrap();
    let transfer = |w: &mut Window, cx: &mut gpui::App| {
        b.handle
            .try_drop_external(source.clone(), 1, point(px(80.), px(23.)), w, cx)
    };
    assert!(!left.update(transfer));
    assert!(b.events.borrow().is_empty());
    assert!(!right.update(transfer));
    assert_eq!(b.events.take(), ["over", "dropping"]);
    b.accept.set(true);
    b.enabled.set(false);
    right.update(|w, _| w.refresh());
    right.run_until_parked();
    assert!(!right.update(transfer));
    b.enabled.set(true);
    right.update(|w, _| w.refresh());
    right.run_until_parked();
    assert!(right.update(transfer));
    right.run_until_parked();
    assert_eq!(b.events.take(), ["over", "dropping", "drop", "dropped"]);
    assert_eq!(b.handle.container_from_key("a").unwrap().index, 1);
    assert_eq!(a.handle.container_from_key("a").unwrap().index, 0);
    assert!(!right.update(transfer));
    b.mounted.set(false);
    right.update(|w, _| w.refresh());
    right.run_until_parked();
    assert!(b.handle.window_id().is_none());
}

#[test]
fn navigation_skips_collapsed_children_and_enter_toggles_the_parent() {
    struct Root(Rc<Cell<bool>>, Rc<RefCell<Vec<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut parent = NavItem::item(1, None, "Group");
            parent.has_children = true;
            parent.expanded = self.0.get();
            let expanded = self.0.clone();
            let log = self.1.clone();
            navigation_view(
                "nav-group",
                vec![
                    parent,
                    NavItem::child(2, "Child"),
                    NavItem::item(3, None, "Last"),
                ],
                1,
            )
            .mode(NavPaneMode::Left)
            .pane_open(true)
            .window_title_bar(true)
            .on_toggle_group(move |id, w, _| {
                assert_eq!(id, 1);
                expanded.set(!expanded.get());
                w.refresh()
            })
            .on_select(move |i, _, _| log.borrow_mut().push(i))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let expanded = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(expanded.clone(), log.clone()));
    cx.simulate_click(point(px(90.), px(66.)), Modifiers::default());
    assert_eq!(log.take(), [3]);
    cx.simulate_keystrokes("home down enter");
    assert_eq!(log.take(), [3]);
    cx.simulate_keystrokes("home enter");
    assert!(expanded.get());
    assert!(log.take().is_empty());
    cx.simulate_keystrokes("down enter");
    assert_eq!(log.take(), [2]);
}

#[test]
fn navigation_handle_maps_parent_selection_lazy_groups_and_expansion() {
    struct View(NavigationViewHandle, Rc<RefCell<Vec<bool>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut parent = NavItem::item(0, None, "Files");
            parent.has_children = true;
            let mut lazy = NavItem::item(2, None, "Remote");
            lazy.has_children = true;
            let a = self.1.clone();
            let b = a.clone();
            navigation_view("handle", vec![parent, NavItem::child(1, "Report"), lazy], 1)
                .mode(NavPaneMode::Left)
                .handle(self.0.clone())
                .settings_item(NavItem::footer(
                    NAV_SETTINGS_ID,
                    Some("Settings"),
                    "Preferences",
                ))
                .on_expanding(move |id, _, _| {
                    assert_eq!(id, 0);
                    a.borrow_mut().push(true)
                })
                .on_collapsed(move |id, _, _| {
                    assert_eq!(id, 0);
                    b.borrow_mut().push(false)
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let h = NavigationViewHandle::default();
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), log.clone()));
    assert_eq!(h.display_mode(), Some(NavDisplayMode::Expanded));
    assert_eq!(h.settings_item().unwrap().label.as_ref(), "Preferences");
    let child = h.container_from_menu_item(1).unwrap();
    assert_eq!(child.parent_id, Some(0));
    assert_eq!(
        h.menu_item_from_container(&child).unwrap().label.as_ref(),
        "Report"
    );
    assert!(h.container_from_menu_item(0).unwrap().is_child_selected);
    assert!(
        h.container_from_menu_item(2)
            .unwrap()
            .has_unrealized_children
    );
    cx.update(|w, _| assert!(!h.expand(1, w)));
    cx.update(|w, _| assert!(h.expand(0, w)));
    cx.run_until_parked();
    assert!(h.container_from_menu_item(0).unwrap().is_expanded);
    cx.update(|w, _| assert!(h.collapse(0, w)));
    cx.run_until_parked();
    assert!(!h.container_from_menu_item(0).unwrap().is_expanded);
    assert_eq!(*log.borrow(), [true, false]);
}

#[test]
fn programmatic_navigation_reveals_the_selected_row_and_does_not_pin_scroll() {
    use gpui::{ElementId, ParentElement, Styled, div};
    struct View(Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let data = (0..45)
                .map(|i| NavItem::item(i, None, format!("Page {i}")))
                .collect();
            div().w(px(600.)).h(px(320.)).child(
                navigation_view("reveal", data, self.0.get())
                    .mode(NavPaneMode::Left)
                    .window_title_bar(true)
                    .show_settings(false),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let selected = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(selected.clone()));
    let key = anim_key(&ElementId::from("reveal-scroll"));
    selected.set(40);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|w, cx| {
        let scroll = FluentAnimator::scroll_handle(key, cx);
        let selected =
            FluentAnimator::anchor_bounds(anim_key(&ElementId::from("reveal-left-anc-40")), cx)
                .unwrap();
        assert!(
            scroll.bounds().contains(&selected.center()),
            "viewport {:?} item {selected:?}",
            scroll.bounds()
        );
        FluentAnimator::scroll_set_immediate(key, None, Some(0.), w, cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(FluentAnimator::scroll_handle(key, cx).offset().y, px(0.)));
}

#[test]
fn pane_lifecycle_templates_and_shoulder_selection_follow_the_effective_mode() {
    use gpui::StyleRefinement;
    #[derive(Clone, Default)]
    struct View {
        top: Rc<Cell<bool>>,
        open: Rc<Cell<bool>>,
        value: Rc<Cell<usize>>,
        h: NavigationViewHandle,
        events: Rc<RefCell<Vec<&'static str>>>,
        rendered: Rc<RefCell<Vec<usize>>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let record = |name| {
                let events = self.events.clone();
                move |_: &mut Window, _: &mut gpui::App| events.borrow_mut().push(name)
            };
            let log = self.events.clone();
            let items = self.rendered.clone();
            let pick = self.value.clone();
            let mut nav = navigation_view(
                "groups",
                vec![
                    NavItem::item(0, None, "Inbox"),
                    NavItem::item(1, None, "Drafts"),
                ],
                self.value.get(),
            )
            .handle(self.h.clone())
            .pane_visible(true)
            .pane_toggle_button_visible(true)
            .pane_header("Mail")
            .pane_footer("Online")
            .pane_custom_content("Account")
            .compact_pane_length(52.)
            .pane_toggle_button_style(StyleRefinement::default())
            .title_bar_auto_padding_enabled(true)
            .overflow_label_mode(NavigationViewOverflowLabelMode::MoreLabel)
            .item_info_badge(0, 4)
            .menu_item_template(move |item| {
                items.borrow_mut().push(item.id);
                item.label.clone()
            })
            .on_display_mode_changed(move |mode, _, _| {
                assert_eq!(mode, NavDisplayMode::Top);
                log.borrow_mut().push("top")
            })
            .on_pane_opening(record("opening"))
            .on_pane_opened(record("opened"))
            .on_pane_closing(record("closing"))
            .on_pane_closed(record("closed"))
            .on_select(move |id, w, _| {
                pick.set(id);
                w.refresh()
            })
            .shoulder_navigation_enabled(ShoulderNavigation::Always);
            if self.top.get() {
                nav = nav
                    .mode(NavPaneMode::Top)
                    .menu_item_container_style(StyleRefinement::default());
            } else {
                nav = nav
                    .mode(NavPaneMode::Left)
                    .pane_open(self.open.get())
                    .menu_item_container_style_selector(|_| StyleRefinement::default());
            }
            nav
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let v = View::default();
    v.open.set(true);
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    assert_eq!(v.h.selected_item().unwrap().label.as_ref(), "Inbox");
    assert!(v.rendered.borrow().contains(&1));
    for open in [false, false, true, true] {
        v.open.set(open);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    assert_eq!(
        *v.events.borrow(),
        ["closing", "closed", "opening", "opened"]
    );
    v.top.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(v.h.display_mode(), Some(NavDisplayMode::Top));
    assert!(v.events.borrow().contains(&"top"));
    cx.update(|w, _| v.h.shoulder_navigation(true, w));
    cx.run_until_parked();
    assert_eq!(v.h.selected_item().unwrap().label.as_ref(), "Drafts");
}

#[test]
fn tab_strip_reports_model_changes_and_orders_tear_out_notifications_to_a_real_test_window() {
    use gpui::{MouseButton, ParentElement, Styled, div};
    #[derive(Clone, Default)]
    struct State {
        log: Rc<RefCell<Vec<&'static str>>>,
        selected: Rc<Cell<usize>>,
        extra: Rc<Cell<bool>>,
        allow: Rc<Cell<bool>>,
        target: Rc<Cell<Option<gpui::WindowId>>>,
    }
    impl Render for State {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut items = vec![
                TabItem::new("Report").key("report"),
                TabItem::new("Memo").key("memo"),
            ];
            if self.extra.get() {
                items.push(TabItem::new("Chart").key("chart"));
            }
            let state = self.clone();
            let add = self.log.clone();
            let selection = self.log.clone();
            let update = self.log.clone();
            let start = self.clone();
            let outside = self.log.clone();
            let owner = self.clone();
            let tear = self.clone();
            let done = self.clone();
            div().w(px(690.)).child(
                tab_view("documents", items, self.selected.get())
                    .height(165.)
                    .width_mode(TabWidthMode::SizeToContent)
                    .close_overlay(TabCloseOverlayMode::OnHover)
                    .tab_strip_header(div().w(px(4.)))
                    .tab_strip_footer(div().w(px(6.)))
                    .item_template(|_, item| item.title.clone())
                    .can_add(true)
                    .add_tab_button_command(FluentCommand::new("Add", move |_, _| {
                        add.borrow_mut().push("add")
                    }))
                    .on_select(move |i, w, _| {
                        state.selected.set(i);
                        w.refresh()
                    })
                    .on_selection_changed(move |e, _, _| {
                        assert_eq!(e.selected, [1]);
                        selection.borrow_mut().push("selection")
                    })
                    .on_tab_items_changed(move |items, _, _| {
                        assert_eq!(items.len(), 3);
                        update.borrow_mut().push("items")
                    })
                    .can_drag_tabs(true)
                    .reorderable(true)
                    .can_tear_out_tabs(true)
                    .on_tab_drag_starting(move |req, _, _| {
                        assert_eq!(req.index, 0);
                        start.log.borrow_mut().push("start");
                        start.allow.get()
                    })
                    .on_tab_dropped_outside(move |ev, _, _| {
                        assert_eq!(ev.destination, None);
                        outside.borrow_mut().push("outside")
                    })
                    .on_tab_tear_out_window_requested(move |_, _, _| {
                        owner.log.borrow_mut().push("window");
                        owner.target.get()
                    })
                    .on_tear_out_requested(move |ev, _, _| {
                        assert_eq!(ev.new_window_id, tear.target.get());
                        tear.log.borrow_mut().push("tear")
                    })
                    .on_tab_drag_completed(move |ev, _, _| {
                        assert_eq!(ev.new_window_id, done.target.get());
                        done.log.borrow_mut().push("done")
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let s = State::default();
    s.target.set(Some(
        app.add_empty_window()
            .update(|w, _| w.window_handle().window_id()),
    ));
    let (_, cx) = app.add_window_view(|_, _| s.clone());
    let p = point(px(36.), px(22.));
    let mods = Modifiers::default();
    cx.simulate_click(p, mods);
    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(s.selected.get(), 1);
    s.extra.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(*s.log.borrow(), ["selection", "items"]);
    for allowed in [false, true] {
        s.log.borrow_mut().clear();
        s.allow.set(allowed);
        cx.simulate_mouse_move(p, None, mods);
        cx.simulate_mouse_down(p, MouseButton::Left, mods);
        cx.simulate_mouse_move(point(px(53.), px(25.)), MouseButton::Left, mods);
        let outside = point(px(65.), px(250.));
        cx.simulate_mouse_move(outside, MouseButton::Left, mods);
        cx.simulate_mouse_up(outside, MouseButton::Left, mods);
        cx.run_until_parked();
        if allowed {
            assert_eq!(
                *s.log.borrow(),
                ["start", "outside", "window", "tear", "done"]
            )
        } else {
            assert_eq!(*s.log.borrow(), ["start"])
        }
    }
}
