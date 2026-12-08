use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point, RenderOnce,
    SharedString, Styled, TransformationMatrix, Window, canvas, div, point, px, radians, size,
};

use crate::motion::ConnectedRect;
use crate::theme::{ActiveFluentTheme, rgba_bytes};

/// Cubic Bezier control-point factor for quarter-circle rounded corners (`4/3 * (sqrt(2) - 1)`).
const KAPPA: f32 = 0.552_284_8;

/// Apply the exact 2D node transform from `vendor/fluxent/src/render/flux_engine.c::build_node_transform`:
/// scale `(sx, sy)` around `pivot`, then rotate clockwise by `rot_rad`, then translate `(tx, ty)`.
#[inline]
fn xform_pt(
    x: f32,
    y: f32,
    pivot_x: f32,
    pivot_y: f32,
    sx: f32,
    sy: f32,
    cos_r: f32,
    sin_r: f32,
    tx: f32,
    ty: f32,
) -> Point<Pixels> {
    let dx = (x - pivot_x) * sx;
    let dy = (y - pivot_y) * sy;
    let rx = pivot_x + tx + dx * cos_r - dy * sin_r;
    let ry = pivot_y + ty + dx * sin_r + dy * cos_r;
    point(px(rx), px(ry))
}

/// Build an affine-transformed rounded-rectangle path (exact Bezier corners preserved under rotation/scale).
fn build_transformed_rounded_rect(
    builder: &mut PathBuilder,
    x0: f32,
    y0: f32,
    w: f32,
    h: f32,
    radius: f32,
    pivot_x: f32,
    pivot_y: f32,
    sx: f32,
    sy: f32,
    rot_deg: f32,
    tx: f32,
    ty: f32,
) {
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let rad = rot_deg.to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let p = |x: f32, y: f32| xform_pt(x, y, pivot_x, pivot_y, sx, sy, cos_r, sin_r, tx, ty);

    let x1 = x0 + w;
    let y1 = y0 + h;
    let k = r * KAPPA;

    builder.move_to(p(x0 + r, y0));
    builder.line_to(p(x1 - r, y0));
    if r > 0.01 {
        builder.cubic_bezier_to(p(x1, y0 + r), p(x1 - r + k, y0), p(x1, y0 + r - k));
    }
    builder.line_to(p(x1, y1 - r));
    if r > 0.01 {
        builder.cubic_bezier_to(p(x1 - r, y1), p(x1, y1 - r + k), p(x1 - r + k, y1));
    }
    builder.line_to(p(x0 + r, y1));
    if r > 0.01 {
        builder.cubic_bezier_to(p(x0, y1 - r), p(x0 + r - k, y1), p(x0, y1 - r + k));
    }
    builder.line_to(p(x0, y0 + r));
    if r > 0.01 {
        builder.cubic_bezier_to(p(x0 + r, y0), p(x0, y0 + r - k), p(x0 + r - k, y0));
    }
    builder.close();
}

/// Escape XML text for inline SVG `<text>` rendering.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Compute GPUI [`TransformationMatrix`] matching `flux_engine.c::build_node_transform`
/// around `pivot` in logical pixels.
fn gpui_node_matrix(
    pivot: Point<Pixels>,
    tx: f32,
    ty: f32,
    sx: f32,
    sy: f32,
    rot_deg: f32,
    scale_factor: f32,
) -> TransformationMatrix {
    TransformationMatrix::unit()
        .translate(pivot.scale(scale_factor) + point(px(tx), px(ty)).scale(scale_factor))
        .rotate(radians(rot_deg.to_radians()))
        .scale(size(sx, sy))
        .translate(pivot.scale(-scale_factor))
}

/// Build an SVG text badge for GPU-accelerated rotated/scaled text rendering via `window.paint_svg`.
fn build_single_line_svg(
    w: f32,
    h: f32,
    text: &str,
    font_size: f32,
    semibold: bool,
    align_center: bool,
    pad_x: f32,
) -> Vec<u8> {
    let weight = if semibold { "600" } else { "400" };
    let (x, anchor) = if align_center {
        (w * 0.5, "middle")
    } else {
        (pad_x, "start")
    };
    let y = h * 0.5 + font_size * 0.35;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><text x="{x}" y="{y}" text-anchor="{anchor}" font-family="Segoe UI, sans-serif" font-size="{font_size}" font-weight="{weight}" fill="#ffffff">{}</text></svg>"##,
        xml_escape(text)
    )
    .into_bytes()
}

fn build_two_line_svg(
    w: f32,
    h: f32,
    title: &str,
    title_size: f32,
    subtitle: &str,
    subtitle_size: f32,
    pad_x: f32,
    pad_y: f32,
    gap: f32,
) -> (Vec<u8>, Vec<u8>) {
    let y1 = pad_y + title_size * 0.9;
    let y2 = y1 + gap + subtitle_size * 1.1;
    let s1 = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><text x="{pad_x}" y="{y1}" text-anchor="start" font-family="Segoe UI, sans-serif" font-size="{title_size}" font-weight="600" fill="#ffffff">{}</text></svg>"##,
        xml_escape(title)
    )
    .into_bytes();
    let s2 = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><text x="{pad_x}" y="{y2}" text-anchor="start" font-family="Segoe UI, sans-serif" font-size="{subtitle_size}" font-weight="400" fill="#ffffff">{}</text></svg>"##,
        xml_escape(subtitle)
    )
    .into_bytes();
    (s1, s2)
}

/// Hardware-accelerated 2D affine-transformed Fluent card supporting true rotation, scale,
/// translation, corner-radius morphing, brush color interpolation, and opacity —
/// ported 1:1 from `vendor/fluxent/src/render/flux_engine.c::build_node_transform`.
#[derive(IntoElement)]
pub struct TransformedCard {
    base_w: f32,
    base_h: f32,
    tx: f32,
    ty: f32,
    sx: f32,
    sy: f32,
    rotation: f32,
    corner_radius: f32,
    background: Hsla,
    border_color: Hsla,
    border_width: f32,
    opacity: f32,
    label: SharedString,
    font_size: f32,
    text_color: Option<Hsla>,
    align_center: bool,
    pad_x: f32,
}

impl TransformedCard {
    pub fn new(base_w: f32, base_h: f32, label: impl Into<SharedString>) -> Self {
        Self {
            base_w,
            base_h,
            tx: 0.0,
            ty: 0.0,
            sx: 1.0,
            sy: 1.0,
            rotation: 0.0,
            corner_radius: 8.0,
            background: rgba_bytes(0, 120, 212, 0xcc),
            border_color: rgba_bytes(96, 205, 255, 0xff),
            border_width: 1.0,
            opacity: 1.0,
            label: label.into(),
            font_size: 13.0,
            text_color: None,
            align_center: true,
            pad_x: 14.0,
        }
    }

    pub fn translate(mut self, tx: f32, ty: f32) -> Self {
        self.tx = tx;
        self.ty = ty;
        self
    }

    pub fn scale(mut self, sx: f32, sy: f32) -> Self {
        self.sx = sx;
        self.sy = sy;
        self
    }

    pub fn rotation(mut self, degrees: f32) -> Self {
        self.rotation = degrees;
        self
    }

    pub fn corner_radius(mut self, r: f32) -> Self {
        self.corner_radius = r;
        self
    }

    pub fn background(mut self, bg: Hsla) -> Self {
        self.background = bg;
        self
    }

    pub fn border(mut self, color: Hsla, width: f32) -> Self {
        self.border_color = color;
        self.border_width = width;
        self
    }

    pub fn opacity(mut self, op: f32) -> Self {
        self.opacity = op.clamp(0.0, 1.0);
        self
    }

    pub fn font_size(mut self, sz: f32) -> Self {
        self.font_size = sz;
        self
    }

    pub fn text_color(mut self, color: Hsla) -> Self {
        self.text_color = Some(color);
        self
    }

    pub fn align_center(mut self, center: bool) -> Self {
        self.align_center = center;
        self
    }
}

impl RenderOnce for TransformedCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let fg = self
            .text_color
            .unwrap_or(cx.fluent_theme().colors.text_primary);
        let w = self.base_w;
        let h = self.base_h;
        let tx = self.tx;
        let ty = self.ty;
        let sx = self.sx;
        let sy = self.sy;
        let rot = self.rotation;
        let radius = self.corner_radius;
        let bg = self.background.opacity(self.opacity);
        let bc = self.border_color.opacity(self.opacity);
        let bw = self.border_width;
        let text_col = fg.opacity(self.opacity);
        let label = self.label;
        let font_size = self.font_size;
        let align_center = self.align_center;
        let pad_x = self.pad_x;

        let svg_bytes =
            build_single_line_svg(w, h, label.as_ref(), font_size, true, align_center, pad_x);
        let svg_key = SharedString::from(format!(
            "__fluent_xform_card_{}_{}_{}_{}_{}",
            w as i32, h as i32, font_size as i32, align_center as u8, label
        ));

        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if self.opacity <= 0.001 {
                    return;
                }
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let pivot_x = ox + w * 0.5;
                let pivot_y = oy + h * 0.5;

                // 1. Fill transformed rounded rect.
                let mut fill_b = PathBuilder::fill();
                build_transformed_rounded_rect(
                    &mut fill_b,
                    ox,
                    oy,
                    w,
                    h,
                    radius,
                    pivot_x,
                    pivot_y,
                    sx,
                    sy,
                    rot,
                    tx,
                    ty,
                );
                if let Ok(path) = fill_b.build() {
                    window.paint_path(path, bg);
                }

                // 2. Stroke transformed rounded border inset by half stroke width.
                if bw > 0.0 {
                    let inset = bw * 0.5;
                    let mut stroke_b = PathBuilder::stroke(px(bw));
                    build_transformed_rounded_rect(
                        &mut stroke_b,
                        ox + inset,
                        oy + inset,
                        (w - bw).max(1.0),
                        (h - bw).max(1.0),
                        (radius - inset).max(0.0),
                        pivot_x,
                        pivot_y,
                        sx,
                        sy,
                        rot,
                        tx,
                        ty,
                    );
                    if let Ok(path) = stroke_b.build() {
                        window.paint_path(path, bc);
                    }
                }

                // 3. Paint text with exact GPU affine TransformationMatrix.
                let text_bounds = Bounds {
                    origin: bounds.origin,
                    size: size(px(w), px(h)),
                };
                let matrix = gpui_node_matrix(
                    point(px(pivot_x), px(pivot_y)),
                    tx,
                    ty,
                    sx,
                    sy,
                    rot,
                    window.scale_factor(),
                );
                let _ = window.paint_svg(
                    text_bounds,
                    svg_key.clone(),
                    Some(&svg_bytes),
                    matrix,
                    text_col,
                    cx,
                );
            },
        )
        .w(px(w))
        .h(px(h))
    }
}

/// Hardware-scaled two-line card for `Frame` NavigationTransitionInfo (true center scale on `DrillIn`
/// without text reflow) and `Connected` coordinated details.
#[derive(IntoElement)]
pub struct ScaledTwoLineCard {
    base_w: f32,
    base_h: f32,
    tx: f32,
    ty: f32,
    sx: f32,
    sy: f32,
    pivot_center: bool,
    opacity: f32,
    draw_card_bg: bool,
    title: SharedString,
    title_size: f32,
    subtitle: SharedString,
    subtitle_size: f32,
    pad_x: f32,
    pad_y: f32,
    gap: f32,
}

impl ScaledTwoLineCard {
    pub fn new(
        base_w: f32,
        base_h: f32,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        Self {
            base_w,
            base_h,
            tx: 0.0,
            ty: 0.0,
            sx: 1.0,
            sy: 1.0,
            pivot_center: true,
            opacity: 1.0,
            draw_card_bg: true,
            title: title.into(),
            title_size: 16.0,
            subtitle: subtitle.into(),
            subtitle_size: 12.0,
            pad_x: 16.0,
            pad_y: 14.0,
            gap: 4.0,
        }
    }

    pub fn translate(mut self, tx: f32, ty: f32) -> Self {
        self.tx = tx;
        self.ty = ty;
        self
    }

    pub fn scale(mut self, sx: f32, sy: f32) -> Self {
        self.sx = sx;
        self.sy = sy;
        self
    }

    pub fn pivot_origin(mut self) -> Self {
        self.pivot_center = false;
        self
    }

    pub fn opacity(mut self, op: f32) -> Self {
        self.opacity = op.clamp(0.0, 1.0);
        self
    }

    pub fn card_surface(mut self, draw: bool) -> Self {
        self.draw_card_bg = draw;
        self
    }

    pub fn font_sizes(mut self, title: f32, subtitle: f32) -> Self {
        self.title_size = title;
        self.subtitle_size = subtitle;
        self
    }

    pub fn padding(mut self, pad_x: f32, pad_y: f32) -> Self {
        self.pad_x = pad_x;
        self.pad_y = pad_y;
        self
    }
}

impl RenderOnce for ScaledTwoLineCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let w = self.base_w;
        let h = self.base_h;
        let tx = self.tx;
        let ty = self.ty;
        let sx = self.sx;
        let sy = self.sy;
        let op = self.opacity;
        let pivot_center = self.pivot_center;
        let draw_bg = self.draw_card_bg;
        let bg = colors.card_bg_default.opacity(op);
        let stroke = colors.card_stroke_default.opacity(op);
        let c1 = colors.text_primary.opacity(op);
        let c2 = colors.text_secondary.opacity(op);

        let (svg1, svg2) = build_two_line_svg(
            w,
            h,
            self.title.as_ref(),
            self.title_size,
            self.subtitle.as_ref(),
            self.subtitle_size,
            self.pad_x,
            self.pad_y,
            self.gap,
        );
        let key1 = SharedString::from(format!(
            "__fluent_2l_t_{}_{}_{}_{}",
            w as i32, h as i32, self.title_size as i32, self.title
        ));
        let key2 = SharedString::from(format!(
            "__fluent_2l_s_{}_{}_{}_{}",
            w as i32, h as i32, self.subtitle_size as i32, self.subtitle
        ));

        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if op <= 0.001 {
                    return;
                }
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let pivot_x = if pivot_center { ox + w * 0.5 } else { ox };
                let pivot_y = if pivot_center { oy + h * 0.5 } else { oy };

                if draw_bg {
                    let mut fill_b = PathBuilder::fill();
                    build_transformed_rounded_rect(
                        &mut fill_b,
                        ox,
                        oy,
                        w,
                        h,
                        8.0,
                        pivot_x,
                        pivot_y,
                        sx,
                        sy,
                        0.0,
                        tx,
                        ty,
                    );
                    if let Ok(path) = fill_b.build() {
                        window.paint_path(path, bg);
                    }

                    let mut stroke_b = PathBuilder::stroke(px(1.0));
                    build_transformed_rounded_rect(
                        &mut stroke_b,
                        ox + 0.5,
                        oy + 0.5,
                        (w - 1.0).max(1.0),
                        (h - 1.0).max(1.0),
                        7.5,
                        pivot_x,
                        pivot_y,
                        sx,
                        sy,
                        0.0,
                        tx,
                        ty,
                    );
                    if let Ok(path) = stroke_b.build() {
                        window.paint_path(path, stroke);
                    }
                }

                let text_bounds = Bounds {
                    origin: bounds.origin,
                    size: size(px(w), px(h)),
                };
                let matrix = gpui_node_matrix(
                    point(px(pivot_x), px(pivot_y)),
                    tx,
                    ty,
                    sx,
                    sy,
                    0.0,
                    window.scale_factor(),
                );
                let _ = window.paint_svg(text_bounds, key1.clone(), Some(&svg1), matrix, c1, cx);
                let _ = window.paint_svg(text_bounds, key2.clone(), Some(&svg2), matrix, c2, cx);
            },
        )
        .w(px(w))
        .h(px(h))
    }
}

/// Dual-layer dynamic Z-elevation shadow ported 1:1 from
/// `vendor/fluxent/src/motion/flux_motion_connected.c::flux_motion_paint_shadow`.
pub fn connected_shadow(
    rect: ConnectedRect,
    z: f32,
    corner_radius: f32,
    is_dark: bool,
) -> impl IntoElement {
    let dir_off = z * 0.4;
    let dir_pad = z * 0.35;
    let dir_alpha: f32 = if is_dark { 0.22 } else { 0.14 };

    let amb_pad = z * 0.18;
    let amb_alpha: f32 = if is_dark { 0.18 } else { 0.11 };

    div()
        .absolute()
        .inset_0()
        .child(
            // Directional shadow
            div()
                .absolute()
                .left(px(rect.x - dir_pad))
                .top(px(rect.y + dir_off - dir_pad * 0.5))
                .w(px(rect.w + dir_pad * 2.0))
                .h(px(rect.h + dir_pad * 1.5))
                .rounded(px(corner_radius + dir_pad * 0.5))
                .bg(rgba_bytes(0, 0, 0, (dir_alpha * 255.0).round() as u8)),
        )
        .child(
            // Ambient shadow
            div()
                .absolute()
                .left(px(rect.x - amb_pad))
                .top(px(rect.y - amb_pad))
                .w(px(rect.w + amb_pad * 2.0))
                .h(px(rect.h + amb_pad * 2.0 + z * 0.04))
                .rounded(px(corner_radius + amb_pad * 0.5))
                .bg(rgba_bytes(0, 0, 0, (amb_alpha * 255.0).round() as u8)),
        )
}
