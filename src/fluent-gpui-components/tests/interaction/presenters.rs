use fluent_gpui_components::*;
use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div, px};
use std::{cell::Cell, rc::Rc};

#[test]
fn switch_builds_exactly_one_case_and_respects_default() {
    struct View(Rc<Cell<usize>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let built = self.1.clone();
            switch_presenter(self.0.get())
                .default_case(move || {
                    built.set(3);
                    div()
                })
                .case(1, || {
                    self.1.set(1);
                    div()
                })
                .case_when(
                    |n| *n < 3,
                    |_| {
                        self.1.set(2);
                        div()
                    },
                )
                .case(1, || -> gpui::Div { panic!("second match was built") })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let value = Rc::new(Cell::new(1));
    let built = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(value.clone(), built.clone()));
    for i in [1, 2, 3, 1] {
        value.set(i);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert_eq!(built.get(), i);
    }
}

#[test]
fn camera_displays_latest_frame_reports_errors_and_rejects_late_callbacks() {
    struct View(CameraPreviewHandle, Rc<Cell<usize>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let frames = self.1.clone();
            let errors = self.2.clone();
            camera_preview("test-preview", self.0.clone())
                .height(120.)
                .on_frame(move |frame, _, _| {
                    assert_eq!(frame.bgra[0], 42);
                    frames.set(frames.get() + 1);
                })
                .on_preview_failed(move |_, _, _| errors.set(errors.get() + 1))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = CameraPreviewHandle::default();
    let frames = Rc::new(Cell::new(0));
    let errors = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), frames.clone(), errors.clone()));
    let sink = cx.update(|w, _| {
        let sink = h.start(w);
        assert!(sink.submit(2, 2, vec![1; 16]));
        assert!(sink.submit(2, 2, vec![42; 16]));
        sink
    });
    cx.run_until_parked();
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(frames.get(), 1);
    assert_eq!(h.status(), CameraStatus::Streaming);
    assert!(!sink.submit(1, 1, vec![9; 3]));
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(errors.get(), 1);
    cx.update(|w, _| h.start(w).fail("Invalid BGRA camera frame"));
    cx.run_until_parked();
    assert_eq!(
        errors.get(),
        2,
        "identical errors belong to distinct sessions"
    );
    let second = cx.update(|w, _| h.start(w));
    assert!(!sink.active());
    assert!(!sink.submit(1, 1, vec![0; 4]));
    assert!(second.active());
    cx.update(|w, _| h.stop(w));
    assert!(!second.active());
    assert_eq!(h.status(), CameraStatus::Stopped);
    assert!(h.frame().is_none());
}

#[test]
fn adaptive_panels_reserve_height_for_following_siblings() {
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(320.))
                .flex()
                .flex_col()
                .child(
                    constrained_box(div().size_full())
                        .w(px(320.))
                        .aspect_ratio(16. / 9.),
                )
                .child(
                    staggered_panel()
                        .desired_column_width(120.)
                        .spacing(6.)
                        .children([66., 38., 52., 62., 52., 32.].map(|h| div().h(px(h)))),
                )
                .child(
                    div()
                        .relative()
                        .h(px(4.))
                        .child(anchor_bounds_tracker(anim_key(&"below-panels".into()))),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
    cx.update(|_, cx| {
        let y = FluentAnimator::anchor_bounds(anim_key(&"below-panels".into()), cx)
            .unwrap()
            .top();
        assert!((y - px(180. + 172.)).abs() < px(1.), "sibling top: {y:?}");
    });
}

#[test]
fn transformed_layout_moves_its_sibling_and_headers_stay_outside_tree() {
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mark = |name: &'static str| {
                div()
                    .h(px(20.))
                    .relative()
                    .child(anchor_bounds_tracker(anim_key(&name.into())))
            };
            div()
                .flex()
                .flex_col()
                .w(px(340.))
                .child(layout_transform_control(100., 40., |_| div()).rotate(90.))
                .child(
                    headered_tree_view(
                        mark("tree-heading"),
                        tree_view("files", vec![TreeNode::new("First")]).height(140.),
                    )
                    .spacing(8.)
                    .footer(mark("tree-footer")),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    cx.run_until_parked();
    cx.update(|_, cx| {
        let top = |name: &'static str| {
            FluentAnimator::anchor_bounds(anim_key(&name.into()), cx)
                .unwrap()
                .top()
        };
        assert!((top("tree-heading") - px(100.)).abs() < px(1.));
        assert!((top("tree-footer") - px(276.)).abs() < px(1.));
    });
}
