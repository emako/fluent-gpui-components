use fluent_gpui_components::*;
use gpui::{Context, IntoElement, Render, Styled, TestAppContext, Window, div, px};
use std::{cell::RefCell, rc::Rc};

#[test]
fn change_view_tracks_geometry_snaps_and_finishes_on_the_last_value() {
    struct Content(ScrollViewerHandle, Rc<RefCell<Vec<ScrollViewState>>>);
    impl Render for Content {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.1.clone();
            scroll_viewer("viewport")
                .h(120.)
                .handle(self.0.clone())
                .vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden)
                .vertical_snap_points([0., 100., 200., 300.])
                .zoom_range(1., 3.)
                .zoom_content(|factor| div().w_full().h(px(480. * factor)))
                .on_view_changed(move |v, _, _| events.borrow_mut().push(v))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let h = ScrollViewerHandle::default();
    let events = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Content(h.clone(), events.clone()));
    cx.update(|w, _| h.change_view(None, Some(162.), Some(5.), w));
    cx.run_until_parked();
    let v = h.view();
    assert_eq!(v.zoom_factor, 3.);
    assert_eq!(v.vertical_offset, 200.);
    assert_eq!(v.viewport_height, 120.);
    assert!(v.extent_height >= 1440., "{v:?}");
    assert_eq!(events.borrow().last().unwrap().vertical_offset, 200.);
    assert!(!events.borrow().last().unwrap().is_intermediate);
}

#[test]
fn refresh_request_is_coalesced_until_all_deferrals_complete() {
    struct Root(RefreshHandle, Rc<RefCell<Vec<RefreshDeferral>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let tasks = self.1.clone();
            refresh_container("refresh")
                .visualizer(|state, fraction| {
                    assert!(fraction.is_finite());
                    format!("{state:?}")
                })
                .direction(PullDirection::BottomToTop)
                .handle(self.0.clone())
                .on_refresh_requested(move |req, _, _| {
                    tasks
                        .borrow_mut()
                        .extend([req.get_deferral(), req.get_deferral()]);
                })
                .content(div())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = RefreshHandle::default();
    let tasks = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| Root(h.clone(), tasks.clone()));
    cx.update(|w, _| {
        assert!(h.request_refresh(w));
        assert!(!h.request_refresh(w));
    });
    cx.run_until_parked();
    assert_eq!(tasks.borrow().len(), 2);
    cx.update(|w, _| tasks.borrow_mut().pop().unwrap().complete(w));
    assert!(h.is_refreshing());
    cx.update(|w, _| tasks.borrow_mut().pop().unwrap().complete(w));
    assert!(!h.is_refreshing());
}

#[test]
fn floating_surface_interrupts_slider_scrollbar_and_refresh_gestures() {
    use gpui::{
        InteractiveElement, Modifiers, MouseButton, ParentElement, anchored, deferred, point,
    };
    use std::cell::Cell;
    struct View(usize, Rc<Cell<bool>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.2.clone();
            let control = match self.0 {
                0 => slider("moving")
                    .width(200.)
                    .show_value(false)
                    .on_intermediate_value(move |_, _, _| events.set(events.get() + 1))
                    .on_change(|_, _, _| {})
                    .into_any_element(),
                1 => scroll_bar("bar")
                    .indicator_mode(ScrollBarIndicatorMode::Mouse)
                    .horizontal(true)
                    .on_scroll(move |_, _, _, _| events.set(events.get() + 1))
                    .into_any_element(),
                _ => refresh_container("pull")
                    .height(210.)
                    .content(div().size_full())
                    .on_refresh(move |_, _| events.set(events.get() + 1))
                    .into_any_element(),
            };
            div()
                .relative()
                .size_full()
                .child(control)
                .children(self.1.get().then(|| {
                    deferred(
                        anchored()
                            .position(point(px(0.), px(0.)))
                            .child(div().w(px(320.)).h(px(250.)).occlude()),
                    )
                }))
        }
    }
    for i in 0..3 {
        for blocked in [false, true] {
            let mut app = TestAppContext::single();
            app.update(|cx| {
                init(cx);
                FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
            });
            let cover = Rc::new(Cell::new(false));
            let events = Rc::new(Cell::new(0));
            let (_, cx) = app.add_window_view(|_, _| View(i, cover.clone(), events.clone()));
            let start = point(px(30.), px(if i == 1 { 6. } else { 14. }));
            let end = if i == 2 {
                point(px(32.), px(148.))
            } else {
                point(px(128.), start.y)
            };
            cx.simulate_mouse_move(start, None, Modifiers::default());
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            if i == 2 {
                cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
            }
            events.set(0);
            cover.set(blocked);
            cx.update(|w, _| w.refresh());
            cx.run_until_parked();
            cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
            assert_eq!(
                events.get() > 0,
                !blocked,
                "kind={i} blocked={blocked} events={}",
                events.get()
            );
        }
    }
}

#[test]
fn adding_rows_above_a_keyed_anchor_keeps_the_same_item_at_the_same_position() {
    use gpui::ParentElement;
    use std::cell::Cell;
    struct View(ScrollViewerHandle, Rc<Cell<usize>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut content = div().flex().flex_col().w_full();
            if self.1.get() > 0 {
                content = content.child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .h(px(self.1.get() as f32 * 40.)),
                );
            }
            for i in 0..20 {
                content = content.child(
                    self.0
                        .anchor_candidate(i.to_string(), div().h(px(40.)).w_full()),
                );
            }
            let observed = self.2.clone();
            scroll_viewer("anchor")
                .handle(self.0.clone())
                .vertical_anchor_ratio(0.)
                .on_anchor_requested(move |items| {
                    observed.set(items.len());
                    items.first().map(|it| it.key.clone())
                })
                .h(120.)
                .child(content)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = ScrollViewerHandle::default();
    let count = Rc::new(Cell::new(0));
    let seen = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), count.clone(), seen.clone()));
    cx.update(|w, _| handle.scroll_to_vertical_offset(205., w));
    cx.run_until_parked();
    assert_eq!(seen.get(), 4);
    assert_eq!(handle.current_anchor().as_deref(), Some("5"));
    assert_eq!(handle.view().vertical_offset, 205.);
    for (inserted, expected) in [(2, 285.), (1, 245.), (0, 205.)] {
        count.set(inserted);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert_eq!(handle.view().vertical_offset, expected);
        assert_eq!(handle.current_anchor().as_deref(), Some("5"));
    }
}

#[test]
fn pinch_snaps_one_step_and_delivers_one_manipulation_lifecycle() {
    use gpui::{InputEvent, Modifiers, PinchEvent, TouchPhase, point};
    struct View(ScrollViewerHandle, Rc<RefCell<Vec<&'static str>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let start = self.1.clone();
            let end = start.clone();
            scroll_viewer("zoom")
                .handle(self.0.clone())
                .h(140.)
                .zoom_content(|z| div().w_full().h(px(400. * z)))
                .zoom_range(1., 4.)
                .zoom_snap_points([1., 1.5, 2., 4.])
                .zoom_snap_points_type(SnapPointsType::MandatorySingle)
                .on_direct_manipulation_started(move |_, _| start.borrow_mut().push("start"))
                .on_direct_manipulation_completed(move |_, _| end.borrow_mut().push("end"))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = ScrollViewerHandle::default();
    let events = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), events.clone()));
    let position = point(px(40.), px(40.));
    cx.simulate_mouse_move(position, None, Modifiers::default());
    for (phase, delta) in [
        (TouchPhase::Started, 0.),
        (TouchPhase::Moved, 3.),
        (TouchPhase::Ended, 0.),
    ] {
        cx.update(|w, cx| {
            w.dispatch_event(
                PinchEvent {
                    phase,
                    position,
                    delta,
                    modifiers: Modifiers::default(),
                }
                .to_platform_input(),
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(handle.view().is_intermediate, phase != TouchPhase::Ended);
    }
    assert_eq!(*events.borrow(), ["start", "end"]);
    assert_eq!(handle.view().zoom_factor, 1.5);
    assert_eq!(handle.view().extent_height, 600.);
    // The point at viewport y=40 originally referred to content y=40.
    // At 150% it is at y=60, so the viewport must compensate by 20.
    assert_eq!(handle.view().vertical_offset, 20.);
}
#[test]
fn horizontal_offsets_and_optional_snap_do_not_force_a_distant_target() {
    use gpui::ParentElement;
    struct View(ScrollViewerHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(200.)).child(
                scroll_viewer("wide")
                    .handle(self.0.clone())
                    .horizontal_scroll_mode(ScrollMode::Enabled)
                    .vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden)
                    .horizontal_snap_points([0., 100., 300., 500.])
                    .horizontal_snap_points_type(SnapPointsType::Optional)
                    .h(120.)
                    .child(div().w(px(800.)).h(px(300.))),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = ScrollViewerHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone()));
    for (requested, expected) in [(108., 100.), (155., 155.), (1000., 600.)] {
        cx.update(|w, _| handle.scroll_to_horizontal_offset(requested, w));
        cx.run_until_parked();
        let view = handle.view();
        assert_eq!(view.scrollable_width(), 600., "{view:?}");
        assert!(view.computed_horizontal_scroll_bar_visibility);
        assert!(!view.computed_vertical_scroll_bar_visibility);
        assert_eq!(view.horizontal_offset, expected);
    }
}

#[test]
fn visual_viewport_occlusion_reduces_height_and_restores_when_keyboard_leaves() {
    use gpui::{Bounds, point, size};
    struct View(ScrollViewerHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            scroll_viewer("short")
                .h(400.)
                .handle(self.0.clone())
                .reduce_viewport_for_core_input_view_occlusions(true)
                .child(div().h(px(1000.)))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = ScrollViewerHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone()));
    let win = cx.update(|w, _| w.window_handle());
    for h in [180., 240., 900.] {
        cx.simulate_window_visual_viewport_change(
            win,
            Bounds::new(point(px(0.), px(0.)), size(px(800.), px(h))),
        );
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert_eq!(handle.view().viewport_height, h.min(400.));
    }
}

#[test]
fn zoom_reflows_ordinary_rem_children_including_hitboxes_without_changing_the_sibling() {
    use gpui::{InteractiveElement, Modifiers, MouseButton, ParentElement, point, rems};
    use std::cell::Cell;
    struct View(ScrollViewerHandle, Rc<Cell<usize>>, Rc<Cell<f32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.1.clone();
            let sibling = self.2.clone();
            div()
                .flex()
                .flex_col()
                .child(
                    scroll_viewer("local-zoom")
                        .handle(self.0.clone())
                        .h(120.)
                        .zoom_mode(ZoomMode::Enabled)
                        .zoom_range(0.5, 3.)
                        .zoom_inertia_enabled(false)
                        .child(
                            div().w_full().h(rems(24.)).child(
                                div()
                                    .size(rems(2.))
                                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                        clicks.set(clicks.get() + 1)
                                    }),
                            ),
                        ),
                )
                .child(
                    div()
                        .child(div().h(rems(2.)))
                        .on_children_prepainted(move |b, _, _| {
                            sibling.set(b[0].size.height.into())
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ScrollViewerHandle::default();
    let clicks = Rc::new(Cell::new(0));
    let sibling = Rc::new(Cell::new(0.));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), clicks.clone(), sibling.clone()));
    let rem = f32::from(cx.update(|w, _| w.rem_size()));
    let target = point(px(rem * 3.), px(rem * 3.));
    cx.simulate_click(target, Modifiers::default());
    assert_eq!(clicks.get(), 0);
    let original = h.view().extent_height;
    assert_eq!(sibling.get(), 2. * rem);
    cx.update(|w, _| h.zoom_to(2., w));
    cx.run_until_parked();
    assert_eq!(h.view().zoom_factor, 2.);
    assert_eq!(h.view().extent_height, original * 2.);
    assert_eq!(sibling.get(), 2. * rem);
    cx.simulate_click(target, Modifiers::default());
    assert_eq!(clicks.get(), 1);
    cx.update(|w, _| h.zoom_to(0.5, w));
    cx.run_until_parked();
    assert_eq!(h.view().extent_height, (original * 0.5).max(120.));
    assert_eq!(sibling.get(), 2. * rem);
    cx.simulate_click(target, Modifiers::default());
    assert_eq!(clicks.get(), 1);
}

#[test]
fn two_axis_scroll_snaps_by_viewport_alignment_and_invalidating_unchanged_geometry_is_silent() {
    use gpui::ParentElement;
    type Events = Rc<RefCell<Vec<(bool, ScrollViewState)>>>;
    struct View(ScrollViewerHandle, Events);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changing = self.1.clone();
            let changed = changing.clone();
            div().w(px(250.)).h(px(180.)).child(
                scroll_viewer("sheet")
                    .handle(self.0.clone())
                    .horizontal_scroll_mode(ScrollMode::Enabled)
                    .vertical_scroll_mode(ScrollMode::Enabled)
                    .horizontal_scroll_bar_visibility(ScrollBarVisibility::Visible)
                    .horizontal_rail_enabled(true)
                    .vertical_rail_enabled(true)
                    .horizontal_scroll_chaining(false)
                    .vertical_scroll_chaining(false)
                    .zoom_chaining_enabled(false)
                    .scroll_inertia_enabled(false)
                    .deferred_scrolling_enabled(true)
                    .bring_into_view_on_focus_change(true)
                    .can_content_render_outside_bounds(false)
                    .horizontal_anchor_ratio(0.5)
                    .top_header(div().h(px(20.)).child("Columns"))
                    .left_header(div().w(px(30.)))
                    .top_left_header(div().size(px(20.)))
                    .horizontal_snap_points([300., 600.])
                    .horizontal_snap_points_alignment(SnapPointsAlignment::Center)
                    .vertical_snap_points([220., 440.])
                    .vertical_snap_points_alignment(SnapPointsAlignment::Far)
                    .vertical_snap_points_type(SnapPointsType::Mandatory)
                    .on_view_changing(move |v, _, _| changing.borrow_mut().push((true, v)))
                    .on_view_changed(move |v, _, _| changed.borrow_mut().push((false, v)))
                    .h(140.)
                    .child(div().w(px(960.)).h(px(780.))),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let log = Events::default();
    let h = ScrollViewerHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), log.clone()));
    cx.run_until_parked();
    log.borrow_mut().clear();
    cx.update(|w, _| h.scroll_to(185., 95., w));
    cx.run_until_parked();
    let v = h.view();
    assert_eq!(v.horizontal_offset, 300. - v.viewport_width * 0.5);
    assert_eq!(v.vertical_offset, 220. - v.viewport_height);
    assert_eq!(v.scrollable_height(), 780. - v.viewport_height);
    assert!(v.computed_horizontal_scroll_bar_visibility);
    assert_eq!(*log.borrow(), [(true, v), (false, v)]);
    cx.update(|w, _| h.invalidate_scroll_info(w));
    cx.run_until_parked();
    assert_eq!(log.borrow().len(), 2);
}

#[test]
fn presenter_distinguishes_completion_interruption_cancellation_and_no_op_after_clamping() {
    use gpui::ParentElement;
    type Reports = Rc<RefCell<Vec<ScrollCompletion>>>;
    struct View(ScrollPresenter, Reports);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let zoom = log.clone();
            div().w(px(320.)).h(px(120.)).child(
                scroll_view("ops")
                    .presenter(self.0.clone())
                    .height(120.)
                    .configure(|v| {
                        v.zoom_range(1., 2.)
                            .zoom_content(|z| div().h(px(550. * z)).w_full())
                    })
                    .on_scroll_completed(move |v, _, _| log.borrow_mut().push(v))
                    .on_zoom_completed(move |v, _, _| zoom.borrow_mut().push(v)),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let h = ScrollPresenter::default();
    let log = Reports::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), log.clone()));
    let (first, second) = cx.update(|w, _| {
        let first = h.scroll_to(0., 110., w).unwrap();
        let second = h.scroll_by(0., 75., w).unwrap();
        assert_eq!(h.state(), ScrollingInteractionState::Animation);
        (first, second)
    });
    cx.run_until_parked();
    assert_eq!(h.view().vertical_offset, 185.);
    assert_eq!(h.state(), ScrollingInteractionState::Idle);
    assert_eq!(log.borrow()[0].id, first);
    assert_eq!(log.borrow()[0].result, ScrollResult::Interrupted);
    assert_eq!(log.borrow()[1].id, second);
    assert_eq!(log.borrow()[1].result, ScrollResult::Completed);
    let zoom = cx.update(|w, _| {
        h.zoom_to(9., Some(gpui::point(px(0.), px(55.))), w)
            .unwrap()
    });
    cx.run_until_parked();
    assert_eq!(h.view().zoom_factor, 2.);
    assert_eq!(h.view().vertical_offset, 425.);
    assert_eq!(h.view().extent_height, 1100.);
    assert_eq!(log.borrow()[2].id, zoom);
    let cancelled = cx.update(|w, _| {
        let id = h.zoom_by(-0.5, None, w).unwrap();
        assert!(h.cancel(id, w));
        assert!(!h.cancel(id, w));
        assert!(h.scroll_to(f32::NAN, 0., w).is_none());
        id
    });
    cx.run_until_parked();
    assert_eq!(log.borrow()[3].id, cancelled);
    assert_eq!(log.borrow()[3].result, ScrollResult::Cancelled);
    assert_eq!(h.view().zoom_factor, 2.);
    cx.update(|w, _| {
        h.scroll_to(0., 425., w);
    });
    cx.run_until_parked();
    assert_eq!(log.borrow().len(), 5);
    assert_eq!(log.borrow()[4].result, ScrollResult::Completed);
}

#[test]
fn annotations_follow_the_linked_view_and_can_veto_pointer_and_keyboard_scrolls() {
    use gpui::{Modifiers, ParentElement, point};
    use std::cell::Cell;
    struct View(
        ScrollPresenter,
        Rc<Cell<bool>>,
        Rc<RefCell<Vec<AnnotatedScrollKind>>>,
    );
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let allowed = self.1.clone();
            let events = self.2.clone();
            div()
                .w(px(360.))
                .flex()
                .child(
                    div().w(px(240.)).child(
                        scroll_view("chapter")
                            .height(240.)
                            .presenter(self.0.clone())
                            .content(div().h(px(1240.)).w_full()),
                    ),
                )
                .child(
                    annotated_scroll_bar("labels", self.0.clone())
                        .height(240.)
                        .width(110.)
                        .small_change(50.)
                        .labels([
                            AnnotatedScrollBarLabel::new("End", 1000.),
                            AnnotatedScrollBarLabel::new("Start", 0.),
                            AnnotatedScrollBarLabel::new("Middle", 500.),
                        ])
                        .on_scrolling(move |request, _, _| {
                            events.borrow_mut().push(request.kind);
                            allowed.get()
                        }),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let scroll = ScrollPresenter::default();
    let allow = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(scroll.clone(), allow.clone(), log.clone()));
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    let middle = point(px(274.), px(120.));
    cx.simulate_click(middle, Modifiers::default());
    assert_eq!(scroll.view().vertical_offset, 0.);
    allow.set(true);
    cx.simulate_click(middle, Modifiers::default());
    assert_eq!(scroll.view().vertical_offset, 500.);
    cx.simulate_keystrokes("down");
    assert_eq!(scroll.view().vertical_offset, 550.);
    cx.simulate_keystrokes("end");
    assert_eq!(scroll.view().vertical_offset, 1000.);
    assert_eq!(log.borrow()[0], AnnotatedScrollKind::Click);
    assert_eq!(log.borrow().len(), 4);
}

#[test]
fn custom_refresh_content_sits_in_the_exposed_band_in_all_four_directions() {
    use gpui::{ParentElement, Pixels, Point, point};
    use std::cell::Cell;
    struct View(PullDirection, Rc<Cell<Point<Pixels>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let observed = self.1.clone();
            div().w(px(320.)).child(
                refresh_container("pull")
                    .visualizer_size(100.)
                    .threshold_ratio(0.8)
                    .height(200.)
                    .direction(self.0)
                    .refreshing(true)
                    .content(div().size_full().bg(gpui::red()))
                    .visualizer(move |_, _| {
                        div()
                            .child(div().size(px(12.)))
                            .on_children_prepainted(move |b, _, _| observed.set(b[0].center()))
                    }),
            )
        }
    }
    for (direction, x, y) in [
        (PullDirection::TopToBottom, 160., 40.),
        (PullDirection::BottomToTop, 160., 160.),
        (PullDirection::LeftToRight, 40., 100.),
        (PullDirection::RightToLeft, 280., 100.),
    ] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            init(cx);
            FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
        });
        let pos = Rc::new(Cell::new(Point::default()));
        let (_, cx) = app.add_window_view(|_, _| View(direction, pos.clone()));
        cx.run_until_parked();
        assert_eq!(pos.get(), point(px(x), px(y)), "{direction:?}");
    }
}

#[test]
fn refresh_visualizer_and_container_share_one_request_and_state_pair() {
    type States = Rc<RefCell<Vec<(RefreshState, RefreshState)>>>;
    struct View(RefreshHandle, States, Rc<RefCell<Vec<RefreshDeferral>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let pending = self.2.clone();
            let other = pending.clone();
            refresh_container("list")
                .refresh_visualizer(
                    refresh_visualizer("watch")
                        .handle(self.0.clone())
                        .orientation(RefreshVisualizerOrientation::Auto)
                        .on_state_changed(move |old, new, _, _| log.borrow_mut().push((old, new)))
                        .on_refresh_requested(move |req, _, _| {
                            pending.borrow_mut().push(req.get_deferral())
                        }),
                )
                .on_refresh_requested(move |req, _, _| other.borrow_mut().push(req.get_deferral()))
                .direction(PullDirection::LeftToRight)
                .content("Inbox")
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let h = RefreshHandle::default();
    let events = States::default();
    let tickets = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), events.clone(), tickets.clone()));
    cx.update(|w, _| assert!(h.request_refresh(w)));
    cx.run_until_parked();
    assert_eq!(tickets.borrow().len(), 2);
    assert_eq!(h.state(), RefreshState::Refreshing);
    for expected in [RefreshState::Refreshing, RefreshState::Idle] {
        cx.update(|w, _| tickets.borrow_mut().pop().unwrap().complete(w));
        cx.run_until_parked();
        assert_eq!(h.state(), expected);
    }
    use RefreshState::*;
    assert_eq!(*events.borrow(), [(Idle, Refreshing), (Refreshing, Idle)]);
}

#[test]
fn wheel_and_controller_take_over_from_pending_operations_without_a_position_jump() {
    use gpui::{InputEvent, Modifiers, ScrollDelta, ScrollEvent, point};
    type Events = Rc<RefCell<Vec<ScrollCompletion>>>;
    struct View(ScrollPresenter, Events);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let zoom = log.clone();
            scroll_view("handoff")
                .height(160.)
                .presenter(self.0.clone())
                .configure(|v| {
                    v.zoom_range(1., 2.)
                        .zoom_content(|z| div().h(px(1280. * z)).w_full())
                })
                .on_scroll_completed(move |e, _, _| log.borrow_mut().push(e))
                .on_zoom_completed(move |e, _, _| zoom.borrow_mut().push(e))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let log = Events::default();
    let h = ScrollPresenter::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), log.clone()));
    let position = point(px(25.), px(40.));
    cx.simulate_mouse_move(position, None, Modifiers::default());
    let id = cx.update(|w, cx| {
        let id = h.add_scroll_velocity(0., 5600., w).unwrap();
        w.dispatch_event(
            ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(-48.))),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        id
    });
    cx.run_until_parked();
    assert_eq!(h.view().vertical_offset, 48.);
    assert_eq!(
        (log.borrow()[0].id, log.borrow()[0].result),
        (id, ScrollResult::Interrupted)
    );
    let id = cx.update(|w, _| {
        let id = h.zoom_to(2., None, w).unwrap();
        h.scroll_controller().scroll_to_vertical_offset(430., w);
        id
    });
    cx.run_until_parked();
    assert_eq!(h.view().zoom_factor, 1.);
    assert_eq!(h.view().vertical_offset, 430.);
    assert_eq!(log.borrow().len(), 2);
    assert_eq!(
        (log.borrow()[1].id, log.borrow()[1].result),
        (id, ScrollResult::Interrupted)
    );
    assert_eq!(h.state(), ScrollingInteractionState::Idle);
}
