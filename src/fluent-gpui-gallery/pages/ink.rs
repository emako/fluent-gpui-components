use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::{
    InkDrawingAttributes, InkPoint, InkPresenter, InkStroke, InkToolbarTool, TypeStyle,
    anchor_bounds_tracker, anim_key, fluent_text, ink_canvas, ink_toolbar,
};
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

pub fn sample() -> InkPresenter {
    // Two ordinary, editable strokes. Use a varying pressure profile for the pen.
    let marker = InkStroke::new(
        [InkPoint::new(52., 193.), InkPoint::new(374., 180.)],
        InkDrawingAttributes::for_tool(InkToolbarTool::Highlighter),
    )
    .unwrap();
    let points = (0..=200).map(|i| {
        let t = i as f32 / 200.;
        let a = std::f32::consts::TAU * t;
        InkPoint::new(
            44. + t * 362. + 14. * (4. * a).sin(),
            154. + (4. * a).cos() * 29. - 13. * t,
        )
        .pressure(0.65 + 0.35 * (4. * a).cos())
    });
    let pen = InkStroke::new(
        points,
        InkDrawingAttributes {
            width: 6.,
            ..Default::default()
        },
    )
    .unwrap();
    InkPresenter::from_strokes([marker, pen])
}
pub fn render(app: &GalleryApp) -> AnyElement {
    let h = app.ink.clone();
    let style = h.copy_default_drawing_attributes();
    let tool = match h.active_tool() {
        InkToolbarTool::BallpointPen => "Pen",
        InkToolbarTool::Pencil => "Pencil",
        InkToolbarTool::Highlighter => "Highlighter",
        InkToolbarTool::Eraser => "Eraser",
    };
    let caption = format!(
        "{} strokes    ·    {tool}    ·    {:.0} px",
        h.stroke_container().get_strokes().len(),
        style.width
    );
    let tools = ink_toolbar("draw-tools", h.clone()).palette([
        gpui::rgb(0x246bce),
        gpui::rgb(0x239978),
        gpui::rgb(0xcf5832),
    ]);
    let surface = ink_canvas("draw-surface", h)
        .height(252.)
        .accessible_name("Sketch")
        .right_button_eraser(true);
    div().flex().flex_col().gap(px(18.)).w_full()
        .child(page_header("InkCanvas","Preview. Draw with the left mouse button. Use the eraser or right-drag across a stroke to remove it."))
        .child(example_section("InkToolbar",
            div().w_full().flex().flex_col().gap(px(14.))
                .child(div().relative().w_full().child(tools).child(anchor_bounds_tracker(anim_key(&"ink-tools".into()))))
                .child(div().relative().w_full().h(px(252.)).rounded(px(6.)).overflow_hidden().child(surface)
                    .child(anchor_bounds_tracker(anim_key(&"ink-area".into()))))
                .child(div().flex().items_center().justify_between().gap(px(10.)).flex_wrap()
                    .child(fluent_text(caption).style(TypeStyle::BodyStrong))
                    .child(fluent_text("Ctrl+Z to undo    ·    Ctrl+Y to redo").secondary())),None))
        .into_any_element()
}
