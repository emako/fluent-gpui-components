use fluent_gpui_components::*;
use gpui::{
    Context, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement, Render,
    Styled, TestAppContext, Window, deferred, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[test]
fn ink_selection_and_eraser_intersect_segments_and_preserve_stroke_ids_in_history() {
    let mut model = InkStrokeContainer::default();
    let ink = InkDrawingAttributes::default();
    assert!(InkStroke::new([], ink).is_none());
    assert!(InkStroke::new([InkPoint::new(f32::NAN, 1.)], ink).is_none());
    let first = model.add_stroke(
        InkStroke::new([InkPoint::new(10., 20.), InkPoint::new(190., 20.)], ink).unwrap(),
    );
    let other = model.add_stroke(
        InkStroke::new([InkPoint::new(10., 80.), InkPoint::new(190., 80.)], ink).unwrap(),
    );
    assert_ne!(first, other);
    let from = InkPoint::new(100., 5.);
    let to = InkPoint::new(100., 40.);
    assert_eq!(model.select_with_line(from, to), [first]);
    model.move_selected(30., 10.);
    assert_eq!(
        model.get_stroke_by_id(first).unwrap().points()[0],
        InkPoint::new(40., 30.)
    );
    assert_eq!(model.delete_selected().len(), 1);
    assert!(model.get_stroke_by_id(other).is_some());
    assert!(model.undo());
    assert!(model.undo());
    assert_eq!(
        model.get_stroke_by_id(first).unwrap().points()[0],
        InkPoint::new(10., 20.)
    );
    assert!(model.redo());
    let erased = model.erase_path(&[from, to], 5.);
    assert_eq!(erased.len(), 1);
    assert_eq!(erased[0].id(), first);
    assert!(!model.redo());
    let svg = model.to_svg(240., 120.);
    assert!(svg.contains("viewBox=\"0 0 240 120\""));
    assert!(model.bounding_rect().is_some());
    model.clear();
    assert!(model.bounding_rect().is_none());
}

#[test]
fn pointer_ink_and_toolbar_commit_once_and_abort_when_occluded() {
    struct Root(InkPresenter, Rc<Cell<bool>>, Rc<RefCell<Vec<usize>>>);
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let collected = self.2.clone();
            let erased = self.2.clone();
            let mut root = div()
                .relative()
                .w(px(430.))
                .h(px(300.))
                .flex()
                .flex_col()
                .child(
                    ink_canvas("ink", self.0.clone())
                        .height(180.)
                        .on_strokes_collected(move |e, _, _| collected.borrow_mut().push(e.len()))
                        .on_strokes_erased(move |e, _, _| erased.borrow_mut().push(10 * e.len())),
                )
                .child(ink_toolbar("tools", self.0.clone()));
            if self.1.get() {
                root = root.child(deferred(div().absolute().inset_0().occlude()).with_priority(99))
            }
            root
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let p = InkPresenter::default();
    let cover = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = app.add_window_view(|_, _| Root(p.clone(), cover.clone(), log.clone()));
    let m = Modifiers::default();
    let left = MouseButton::Left;
    let start = point(px(20.), px(40.));
    let end = point(px(210.), px(92.));
    cx.simulate_mouse_down(start, left, m);
    cx.simulate_mouse_move(end, left, m);
    cx.simulate_mouse_up(end, left, m);
    assert_eq!(*log.borrow(), [1]);
    assert_eq!(p.strokes().len(), 1);
    cx.simulate_mouse_down(start, left, m);
    cover.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_mouse_move(end, left, m);
    cx.simulate_mouse_up(end, left, m);
    assert_eq!(p.strokes().len(), 1);
    assert!(!p.is_drawing());
    cover.set(false);
    cx.update(|w, _| p.set_active_tool(InkToolbarTool::Eraser, w));
    cx.run_until_parked();
    cx.simulate_click(point(px(115.), px(66.)), m);
    assert!(p.strokes().is_empty());
    assert_eq!(*log.borrow(), [1, 10]);
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(p.strokes().len(), 1);
    cx.simulate_keystrokes("ctrl-y");
    assert!(p.strokes().is_empty());
}
