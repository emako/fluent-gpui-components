use fluent_gpui_components::*;
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
    Window, div, px,
};
use std::{cell::Cell, rc::Rc};
struct View {
    input: Entity<TextInputState>,
    side: Rc<Cell<ControlHeaderPlacement>>,
    height: Rc<Cell<f32>>,
    kind: usize,
}
impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.side.get();
        let header = div().w(px(65.)).h(px(20.));
        let control = match self.kind {
            0 => text_box("text", self.input.clone())
                .width(210.)
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
            1 => password_box("pass", self.input.clone())
                .width(210.)
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
            2 => auto_suggest_box("suggest", self.input.clone())
                .width(210.)
                .header(header)
                .header_placement(p)
                .into_any_element(),
            3 => combo_box("combo", ["a", "b"])
                .width(210.)
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
            4 => slider("slider")
                .width(210.)
                .show_value(false)
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
            5 => toggle_switch("switch")
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
            6 => date_picker("date")
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
            _ => time_picker("time")
                .header_element(header)
                .header_placement(p)
                .into_any_element(),
        };
        let height = self.height.clone();
        div()
            .w(px(520.))
            .child(control)
            .on_children_prepainted(move |b, _, _| height.set(b[0].size.height.into()))
    }
}
#[test]
fn all_eight_header_hosts_move_the_custom_element_without_including_it_in_popup_bounds() {
    for kind in 0..8 {
        let mut app = TestAppContext::single();
        app.update(init);
        let input = app.new(|cx| TextInputState::new("", cx));
        let height = Rc::new(Cell::new(0.));
        let side = Rc::new(Cell::new(ControlHeaderPlacement::Top));
        let (_, cx) = app.add_window_view(|_, _| View {
            input,
            side: side.clone(),
            height: height.clone(),
            kind,
        });
        let top = height.get();
        side.set(ControlHeaderPlacement::Left);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        let left = height.get();
        assert!(top >= left + 19., "{kind} {top} / {left}");
        if let Some(id) = match kind {
            2 => Some("suggest"),
            3 => Some("combo"),
            6 => Some("date"),
            7 => Some("time"),
            _ => None,
        } {
            let b =
                cx.update(|_, cx| FluentAnimator::anchor_bounds(anim_key(&id.into()), cx).unwrap());
            assert!(b.left() >= px(65.), "{kind} {b:?}");
            assert!(b.size.height <= px(left), "{kind} {b:?}");
        }
        side.set(ControlHeaderPlacement::Top);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert_eq!(height.get(), top);
    }
}
