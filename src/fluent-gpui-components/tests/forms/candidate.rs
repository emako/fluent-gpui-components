use fluent_gpui_components::*;
use gpui::{
    AppContext, Bounds, Context, Entity, Focusable, InputHandler, InteractiveElement, IntoElement,
    Modifiers, MouseButton, ParentElement, Pixels, Render, Styled, TestAppContext, Window, div,
    point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Default)]
struct Trace {
    rects: Rc<RefCell<Vec<Option<Bounds<Pixels>>>>>,
    preedits: Rc<RefCell<Vec<String>>>,
    changes: Rc<RefCell<Vec<String>>>,
    clicks: Rc<Cell<u32>>,
}
struct View(Entity<TextInputState>, Trace, bool);
impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let trace = self.1.clone();
        div()
            .w(px(350.))
            .child(
                text_box("local", self.0.clone())
                    .password(self.2)
                    .accepts_return(true)
                    .height(90.)
                    .desired_candidate_window_alignment(CandidateWindowAlignment::BottomEdge)
                    .candidate_provider(move |s| {
                        trace.preedits.borrow_mut().push(s.to_string());
                        match s {
                            "shang" => vec!["上".into(), "商".into(), "尚".into()],
                            "hai" => vec!["海".into()],
                            _ => vec![],
                        }
                    })
                    .on_candidate_window_bounds_changed(move |b, _, _| {
                        trace.rects.borrow_mut().push(b)
                    })
                    .on_change(move |v, _, _| trace.changes.borrow_mut().push(v)),
            )
            .child(
                div()
                    .w_full()
                    .h(px(160.))
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        trace.clicks.set(trace.clicks.get() + 1)
                    }),
            )
    }
}

#[test]
fn custom_candidate_rect_tracks_the_popup_and_keyboard_commit_is_undoable() {
    let mut app = TestAppContext::single();
    app.update(init);
    let s = app.new(|cx| TextInputState::new("🚀", cx));
    let trace = Trace::default();
    let (_, cx) = app.add_window_view(|w, cx| {
        w.focus(&s.read(cx).focus_handle(cx), cx);
        View(s.clone(), trace.clone(), false)
    });
    cx.update(|w, cx| {
        w.activate_window();
        TextInputHandler::new(s.clone(), Bounds::default())
            .replace_and_mark_text_in_range(None, "shang", None, w, cx);
    });
    cx.run_until_parked();
    assert_eq!(trace.rects.borrow().len(), 1);
    let first = trace.rects.borrow()[0].unwrap();
    assert!(
        first.top() >= px(90.) && first.size.width > px(80.) && first.size.height >= px(24.),
        "{first:?}"
    );
    cx.update(|_, cx| {
        assert_eq!(s.read(cx).candidate_window_bounds(), Some(first));
        assert_eq!(s.read(cx).text(), "🚀shang");
        assert_eq!(s.read(cx).committed_text(), "🚀");
    });
    cx.simulate_keystrokes("right");
    assert_eq!(*trace.rects.borrow(), [Some(first)]);
    assert!(trace.changes.borrow().is_empty());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(*trace.changes.borrow(), ["🚀商"]);
    assert_eq!(*trace.rects.borrow(), [Some(first), None]);
    cx.simulate_keystrokes("ctrl-z");
    cx.update(|_, cx| assert_eq!(s.read(cx).text(), "🚀"));
    cx.update(|w, cx| {
        TextInputHandler::new(s.clone(), Bounds::default())
            .replace_and_mark_text_in_range(None, "hai", None, w, cx)
    });
    cx.run_until_parked();
    let second = trace.rects.borrow().last().copied().flatten().unwrap();
    assert!(second.size.width < first.size.width);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(trace.rects.borrow().last(), Some(&None));
    cx.update(|_, cx| assert_eq!(s.read(cx).text(), "🚀"));
}

#[test]
fn picking_a_candidate_keeps_input_focus_and_blocks_the_element_behind_it() {
    for secure in [false, true] {
        let mut app = TestAppContext::single();
        app.update(init);
        let s = app.new(|cx| TextInputState::new("", cx));
        let trace = Trace::default();
        let (_, cx) = app.add_window_view(|w, cx| {
            w.focus(&s.read(cx).focus_handle(cx), cx);
            View(s.clone(), trace.clone(), secure)
        });
        cx.update(|w, cx| {
            w.activate_window();
            TextInputHandler::new(s.clone(), Bounds::default())
                .password(secure)
                .replace_and_mark_text_in_range(None, "shang", None, w, cx);
        });
        cx.run_until_parked();
        if secure {
            assert!(trace.preedits.borrow().is_empty());
            assert!(trace.rects.borrow().is_empty());
            continue;
        }
        let b = trace.rects.borrow()[0].unwrap();
        cx.simulate_click(
            point(b.left() + b.size.width * (5. / 6.), b.center().y),
            Modifiers::default(),
        );
        cx.run_until_parked();
        assert_eq!(trace.clicks.get(), 0);
        assert_eq!(*trace.changes.borrow(), ["尚"]);
        cx.update(|w, cx| {
            assert!(s.read(cx).focus_handle(cx).is_focused(w));
            assert!(!s.read(cx).is_composing());
        });
    }
}
