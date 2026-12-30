use fluent_gpui_components::*;
use gpui::{
    App, Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext, Window,
    div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
type Log = Rc<RefCell<Vec<String>>>;
fn stable(cx: &mut App) {
    init(cx);
    FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
}

#[test]
fn semantic_zoom_carries_the_group_anchor_through_both_events_and_blocks_locked_changes() {
    struct View(SemanticZoomHandle, Log, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changes = self.1.clone();
            let done = changes.clone();
            div().w(px(380.)).h(px(210.)).child(
                semantic_zoom("directory", "All names", "Groups")
                    .handle(self.0.clone())
                    .can_change_views(self.2.get())
                    .zoom_out_button_enabled(true)
                    .on_view_change_started(move |e, _, _| {
                        changes.borrow_mut().push(format!(
                            "begin {} {}",
                            e.zoomed_in,
                            e.anchor.as_deref().unwrap_or("")
                        ))
                    })
                    .on_view_change_completed(move |e, _, _| {
                        done.borrow_mut().push(format!(
                            "end {} {}",
                            e.zoomed_in,
                            e.anchor.as_deref().unwrap_or("")
                        ))
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let h = SemanticZoomHandle::default();
    let events = Log::default();
    let can = Rc::new(Cell::new(false));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), events.clone(), can.clone()));
    assert!(h.is_zoomed_in_view_active());
    assert!(!cx.update(|w, _| h.toggle_active_view(w)));
    can.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|w, _| assert!(h.show_overview(Some("B".into()), w)));
    cx.run_until_parked();
    assert!(!h.is_zoomed_in_view_active());
    assert_eq!(h.anchor().as_deref(), Some("B"));
    cx.update(|w, _| assert!(h.show_details(Some("R".into()), w)));
    cx.run_until_parked();
    assert!(h.is_zoomed_in_view_active());
    assert_eq!(
        *events.borrow(),
        ["begin false B", "end false B", "begin true R", "end true R"]
    );
    cx.update(|w, _| assert!(!h.show_details(Some("R".into()), w)));
    cx.run_until_parked();
    assert_eq!(events.borrow().len(), 4);
}
#[test]
fn pivot_skips_disabled_items_cycles_headers_and_observes_page_load_order() {
    struct View(Rc<Cell<usize>>, Log, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let chosen = self.0.clone();
            let log = self.1.clone();
            let event = |name: &'static str| {
                let log = log.clone();
                move |e: PivotItemEvent, _: &mut Window, _: &mut App| {
                    log.borrow_mut().push(format!("{name} {}", e.key))
                }
            };
            div().w(px(560.)).h(px(240.)).child(
                pivot(
                    "section",
                    vec![
                        PivotItem::new("One", "A").key("one"),
                        PivotItem::new("Two", "B").enabled(false),
                        PivotItem::new("Three", "C").key("three"),
                    ],
                    chosen.get(),
                )
                .title("Reports")
                .left_header("‹")
                .right_header("›")
                .header_template(|item| fluent_text(item.header.clone()).size(17.))
                .locked(self.2.get())
                .header_items_carousel_enabled(true)
                .on_select(move |i, w, _| {
                    chosen.set(i);
                    w.refresh()
                })
                .on_item_loading(event("loading"))
                .on_item_loaded(event("loaded"))
                .on_item_unloading(event("unloading"))
                .on_item_unloaded(event("unloaded"))
                .on_selection_changed(move |e, _, _| {
                    log.borrow_mut().push(format!("selected {}", e.selected[0]))
                }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let selection = Rc::new(Cell::new(0));
    let events = Log::default();
    let locked = Rc::new(Cell::new(false));
    let (_, cx) =
        app.add_window_view(|_, _| View(selection.clone(), events.clone(), locked.clone()));
    cx.run_until_parked();
    assert_eq!(*events.borrow(), ["loading one", "loaded one"]);
    events.borrow_mut().clear();
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("right");
    assert_eq!(selection.get(), 2);
    assert_eq!(
        *events.borrow(),
        [
            "unloading one",
            "loading three",
            "selected 2",
            "unloaded one",
            "loaded three"
        ]
    );
    cx.simulate_keystrokes("right");
    assert_eq!(selection.get(), 0);
    locked.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("right end");
    cx.simulate_click(point(px(195.), px(58.)), Modifiers::default());
    assert_eq!(selection.get(), 0);
}

#[test]
fn pivot_overflow_buttons_occlude_headers_and_skip_disabled_items() {
    struct View(Rc<RefCell<Vec<usize>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let selected = self.0.borrow().last().copied().unwrap_or(0);
            let requests = self.0.clone();
            div().w(px(140.)).h(px(180.)).child(
                pivot(
                    "narrow",
                    vec![
                        PivotItem::new("A very wide first heading", "A"),
                        PivotItem::new("Disabled", "B").enabled(false),
                        PivotItem::new("Final heading", "C"),
                    ],
                    selected,
                )
                .on_select(move |i, w, _| {
                    requests.borrow_mut().push(i);
                    w.refresh();
                }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| View(requests.clone()));
    for x in [130., 10.] {
        let p = point(px(x), px(24.));
        cx.simulate_mouse_move(p, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_click(p, Modifiers::default());
        cx.run_until_parked();
    }
    assert_eq!(*requests.borrow(), [2, 0]);
}

#[test]
fn pivot_a_rejected_request_does_not_change_selection_or_unload_a_page() {
    struct View(Rc<Cell<u8>>, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut pages = vec![
                PivotItem::new("Archive", "Older"),
                PivotItem::new("News", "Latest"),
            ];
            match self.0.get() {
                1 => pages[0] = PivotItem::new("Archive", "Replacement").key("other"),
                2 => pages.clear(),
                _ => {}
            }
            let log = self.1.clone();
            let request = log.clone();
            let unloaded = log.clone();
            div().w(px(400.)).h(px(240.)).child(
                pivot("reader", pages, 0)
                    .flow_direction(FlowDirection::Rtl)
                    .header_focus_visual_placement(PivotHeaderFocusVisualPlacement::ItemHeaders)
                    .header_items_carousel_enabled(false)
                    .on_select(move |i, _, _| request.borrow_mut().push(format!("request {i}")))
                    .on_item_unloaded(move |e, _, _| {
                        unloaded.borrow_mut().push(format!("unloaded {}", e.key))
                    })
                    .on_selection_changed(move |e, _, _| {
                        log.borrow_mut()
                            .push(format!("+{:?} -{:?}", e.added, e.removed))
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let step = Rc::new(Cell::new(0));
    let log = Log::default();
    let (_, cx) = app.add_window_view(|_, _| View(step.clone(), log.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("right left");
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["request 1"]);
    for i in 1..=2 {
        step.set(i);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("left right home end");
    assert_eq!(
        *log.borrow(),
        [
            "request 1",
            "+[0] -[0]",
            "unloaded Archive",
            "+[] -[0]",
            "unloaded other"
        ]
    );
}

#[test]
fn semantic_zoom_maps_item_locations_and_routes_keyboard_and_pinch_once() {
    use gpui::{Bounds, InputEvent, PinchEvent, TouchPhase, size};
    struct View(SemanticZoomHandle, Log);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let visible = self.1.clone();
            let observed = visible.clone();
            div().w(px(410.)).h(px(300.)).child(
                semantic_zoom("names", "Names", "All groups")
                    .handle(self.0.clone())
                    .zoom_out_button_enabled(false)
                    .on_make_visible(move |dest, _, _| {
                        visible
                            .borrow_mut()
                            .push(format!("show {}", dest.item.unwrap()))
                    })
                    .on_view_change_completed(move |e, _, _| {
                        assert_ne!(e.is_source_zoomed_in_view(), e.zoomed_in);
                        assert!(!e.interrupted);
                        observed.borrow_mut().push(format!(
                            "{} -> {}",
                            e.source.item.unwrap(),
                            e.destination.item.unwrap()
                        ))
                    }),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(stable);
    let log = Log::default();
    let handle = SemanticZoomHandle::new(true);
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), log.clone()));
    let bounds = Bounds::new(point(px(2.), px(30.)), size(px(32.), px(40.)));
    cx.update(|w, cx| {
        w.focus_next(cx);
        handle.change_view(
            false,
            SemanticZoomLocation::new("Robert"),
            SemanticZoomLocation::new("R").bounds(bounds),
            w,
        )
    });
    cx.run_until_parked();
    assert_eq!(handle.location().bounds, Some(bounds));
    cx.simulate_keystrokes("escape");
    assert!(handle.is_zoomed_in_view_active());
    let position = point(px(22.), px(27.));
    cx.simulate_mouse_move(position, None, Modifiers::default());
    for (phase, delta) in [
        (TouchPhase::Started, 0.),
        (TouchPhase::Moved, -0.05),
        (TouchPhase::Moved, -0.06),
        (TouchPhase::Ended, 0.),
    ] {
        cx.update(|w, cx| {
            w.dispatch_event(
                PinchEvent {
                    position,
                    delta,
                    phase,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        });
        cx.run_until_parked();
    }
    assert!(!handle.is_zoomed_in_view_active());
    assert_eq!(
        *log.borrow(),
        [
            "show R",
            "Robert -> R",
            "show R",
            "R -> R",
            "show R",
            "R -> R"
        ]
    );
}

#[test]
fn frame_switches_preserve_required_and_lru_page_instances_and_rebind_parameters() {
    struct Editor(u32, u32);
    impl Render for Editor {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            page(format!("Draft {}", self.0))
                .top_app_bar("Edit")
                .bottom_app_bar("Status")
        }
    }
    type Routes = Frame<&'static str, u32>;
    fn resolve(
        frame: &mut Routes,
        mode: NavigationCacheMode,
        cx: &mut App,
    ) -> gpui::Entity<Editor> {
        frame.resolve_page(
            mode,
            |_, _| Editor(0, 0),
            |editor, entry, _, _| {
                editor.0 = entry.parameter;
                editor.1 += 1;
            },
            cx,
        )
    }
    use NavigationCacheMode::*;
    let mut app = TestAppContext::single();
    app.update(stable);
    let mut frame = Routes::new("inbox", 0);
    assert_eq!(frame.cache_size(), 10);
    frame.set_cache_size(2);
    app.update(|cx| {
        let inbox = resolve(&mut frame, Required, cx);
        assert_eq!(resolve(&mut frame, Required, cx), inbox);
        assert_eq!(inbox.read(cx).1, 1, "redraw must not rebind");
        assert!(frame.navigate("A", 1));
        let a = resolve(&mut frame, Enabled, cx);
        assert!(frame.navigate("B", 2));
        let b = resolve(&mut frame, Enabled, cx);
        assert!(frame.navigate("A", 3));
        assert_eq!(resolve(&mut frame, Enabled, cx), a);
        assert_eq!((a.read(cx).0, a.read(cx).1), (3, 2));
        assert!(frame.navigate("C", 4));
        let _ = resolve(&mut frame, Enabled, cx);
        assert!(frame.go_back());
        assert_eq!(resolve(&mut frame, Enabled, cx), a);
        assert!(frame.go_back());
        assert_ne!(
            resolve(&mut frame, Enabled, cx),
            b,
            "evict least recently used B"
        );
        frame.set_cache_size(0);
        assert!(frame.navigate("inbox", 5));
        assert_eq!(resolve(&mut frame, Required, cx), inbox);
        assert_eq!(inbox.read(cx).0, 5);
        assert!(frame.navigate("A", 6));
        let draft = resolve(&mut frame, Disabled, cx);
        assert_eq!(resolve(&mut frame, Disabled, cx), draft);
        assert!(frame.go_back());
        assert!(frame.go_forward());
        assert_ne!(resolve(&mut frame, Disabled, cx), draft);
    });
    let (_, cx) = app.add_window_view(|_, _| Editor(1, 0));
    cx.run_until_parked();
}

#[test]
fn page_veto_load_failure_and_restore_preserve_history_and_event_order() {
    let mut frame = Frame::new("home", 0);
    let log = Log::default();
    let stop = log.clone();
    frame.on_navigation_stopped(move |e| stop.borrow_mut().push(format!("stop {}", e.target.page)));
    let fail = log.clone();
    frame.on_navigation_failed(move |dest, message| {
        fail.borrow_mut().push(format!("{} {message}", dest.page))
    });
    let nav = log.clone();
    frame.on_navigated(move |e, _| nav.borrow_mut().push(format!("entered {}", e.page)));
    let left = log.clone();
    frame.on_navigated_from(move |e| left.borrow_mut().push(format!("left {}", e.source.page)));
    frame.on_navigating_from(|e| e.target.page != "locked");
    assert!(!frame.navigate("locked", 7));
    assert_eq!(frame.try_navigate("missing", 1, |_| Err("404")), Err("404"));
    assert_eq!(frame.current_source_page_type(), &"home");
    assert_eq!(frame.back_stack_depth(), 0);
    assert!(frame.navigate("edit", 7));
    assert!(frame.navigate("preview", 8));
    assert!(frame.go_back());
    let saved = frame.navigation_state();
    assert_eq!(saved.current.page, "edit");
    assert_eq!(saved.forward.len(), 1);
    assert!(frame.navigate_with_options(
        "help",
        9,
        FrameNavigationOptions {
            history: Some(false),
            ..Default::default()
        }
    ));
    assert_eq!(frame.back_stack_depth(), 1);
    assert!(frame.set_navigation_state(saved));
    assert_eq!(frame.current().parameter, 7);
    assert!(frame.go_forward());
    assert_eq!(frame.current_source_page_type(), &"preview");
    assert_eq!(
        &log.borrow()[..4],
        ["stop locked", "missing 404", "entered edit", "left home"]
    );
}

#[test]
fn semantic_zoom_wheel_precedes_inner_scroll_but_respects_an_occluding_popup() {
    use gpui::{InputEvent, InteractiveElement, ScrollDelta, ScrollEvent, deferred};
    struct View(SemanticZoomHandle, Rc<Cell<bool>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let list = scroll_view("list")
                .height(160.)
                .content(div().w_full().h(px(640.)));
            let mut root = div()
                .relative()
                .w(px(320.))
                .h(px(160.))
                .child(semantic_zoom("wheel", list, "Groups").handle(self.0.clone()));
            if self.1.get() {
                root =
                    root.child(deferred(div().absolute().inset_0().occlude()).with_priority(100));
            }
            root
        }
    }
    let h = SemanticZoomHandle::default();
    let open = Rc::new(Cell::new(true));
    let mut app = TestAppContext::single();
    app.update(stable);
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), open.clone()));
    let position = point(px(60.), px(60.));
    for occluded in [true, false] {
        open.set(occluded);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.simulate_mouse_move(position, None, Modifiers::default());
        cx.update(|w, cx| {
            w.dispatch_event(
                ScrollEvent {
                    position,
                    delta: ScrollDelta::Lines(point(0., -3.)),
                    modifiers: Modifiers {
                        control: true,
                        ..Default::default()
                    },
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(
            h.is_zoomed_in_view_active(),
            occluded,
            "occluded={occluded}"
        );
    }
}
