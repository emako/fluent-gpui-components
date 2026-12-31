//! Checkmark geometry and trim for AnimatedAccept, CheckBox and multi-select rows.
use crate::motion::{clamp01, lerpf};
use gpui::{AnyElement, Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};
pub(crate) fn accept(
    size: f32,
    glyph_fg: Hsla,
    trim_from: f32,
    trim_to: f32,
    is_indet: bool,
) -> AnyElement {
    accept_canvas(size, glyph_fg, trim_from, trim_to, is_indet, None)
        .flex_shrink_0()
        .into_any_element()
}

pub(crate) fn accept_canvas(
    size: f32,
    glyph_fg: Hsla,
    trim_from: f32,
    trim_to: f32,
    is_indet: bool,
    y_offset: Option<f32>,
) -> gpui::Canvas<()> {
    canvas(
        |_bounds, _w, _cx| (),
        move |bounds, _, window, _cx| {
            let bx = f32::from(bounds.origin.x);
            let by = f32::from(bounds.origin.y);
            let sz = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let check_map = |v: f32, origin: f32| -> f32 {
                let c = (v * 0.7 + origin - 24.0) * 1.05 + 24.0;
                c * sz / 48.0
            };
            let stroke_w = 4.0 * 0.7 * 1.05 * sz / 48.0;

            if is_indet {
                let y = by + check_map(-0.125, 24.0);
                let mut pb = PathBuilder::stroke(px(stroke_w));
                pb.move_to(point(px(bx + check_map(-11.75, 24.0)), px(y)));
                pb.line_to(point(px(bx + check_map(11.875, 24.0)), px(y)));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, glyph_fg);
                }
                return;
            }

            if trim_to <= trim_from + 0.001 {
                return;
            }
            const PTS: [(f32, f32); 3] = [(-15.172, 0.016), (-5.0, 10.188), (15.337, -10.337)];
            let x = [
                bx + check_map(PTS[0].0, 24.0),
                bx + check_map(PTS[1].0, 24.0),
                bx + check_map(PTS[2].0, 24.0),
            ];
            let dy = y_offset.unwrap_or(sz / 20.0);
            let y = [
                by + check_map(PTS[0].1, 23.0) + dy,
                by + check_map(PTS[1].1, 23.0) + dy,
                by + check_map(PTS[2].1, 23.0) + dy,
            ];
            let l0 = (x[1] - x[0]).hypot(y[1] - y[0]);
            let l1 = (x[2] - x[1]).hypot(y[2] - y[1]);
            let total = l0 + l1;
            let s0 = trim_from * total;
            let s1 = trim_to * total;
            let starts = [0.0, l0];
            let lengths = [l0, l1];

            for seg in 0..2 {
                let base = starts[seg];
                let len = lengths[seg].max(1e-4);
                let a = clamp01((s0 - base) / len);
                let e = clamp01((s1 - base) / len);
                if e <= a {
                    continue;
                }
                let ax = lerpf(x[seg], x[seg + 1], a);
                let ay = lerpf(y[seg], y[seg + 1], a);
                let ex = lerpf(x[seg], x[seg + 1], e);
                let ey = lerpf(y[seg], y[seg + 1], e);
                let mut pb = PathBuilder::stroke(px(stroke_w));
                pb.move_to(point(px(ax), px(ay)));
                pb.line_to(point(px(ex), px(ey)));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, glyph_fg);
                }
            }
        },
    )
    .size(px(size))
}
