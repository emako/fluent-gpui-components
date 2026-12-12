use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    StatefulInteractiveElement, Styled, Window, div, hsla, px,
};

use crate::controls::slider::Slider;
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes};

type ColorCallback = Rc<dyn Fn(Hsla, &mut Window, &mut App)>;

/// WinUI 3 `ColorPicker` (interactive spectrum grid + hue strip + alpha slider + swatch & hex readout).
#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    color: Hsla,
    show_alpha: bool,
    on_change: Option<ColorCallback>,
}

impl ColorPicker {
    pub fn new(id: impl Into<ElementId>, color: Hsla) -> Self {
        Self {
            id: id.into(),
            color,
            show_alpha: true,
            on_change: None,
        }
    }

    pub fn show_alpha(mut self, show: bool) -> Self {
        self.show_alpha = show;
        self
    }

    pub fn on_change(mut self, f: impl Fn(Hsla, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ColorPicker {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let cur = self.color;
        let on_change = self.on_change;

        let mut spectrum = div()
            .w(px(240.0))
            .h(px(140.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .overflow_hidden()
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex()
            .flex_col();

        for row_i in 0..7 {
            let l = 0.85 - (row_i as f32 / 6.0) * 0.70;
            let mut row = div().flex_1().flex();
            for col_i in 0..12 {
                let s = 0.15 + (col_i as f32 / 11.0) * 0.85;
                let cell_color = hsla(cur.h, s, l, cur.a);
                let cb = on_change.clone();
                let mut cell = div()
                    .id(ElementId::Name(
                        format!("{id_str}-sp-{row_i}-{col_i}").into(),
                    ))
                    .flex_1()
                    .h_full()
                    .bg(cell_color);
                if let Some(cb) = cb {
                    cell = cell.on_click(move |_, w, cx| cb(cell_color, w, cx));
                }
                row = row.child(cell);
            }
            spectrum = spectrum.child(row);
        }

        let mut hue_bar = div()
            .w(px(240.0))
            .h(px(18.0))
            .rounded(px(4.0))
            .overflow_hidden()
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex();
        for hi in 0..18 {
            let h = hi as f32 / 18.0;
            let target = hsla(h, cur.s.max(0.65), cur.l.clamp(0.35, 0.65), cur.a);
            let cb = on_change.clone();
            let mut stop = div()
                .id(ElementId::Name(format!("{id_str}-hue-{hi}").into()))
                .flex_1()
                .h_full()
                .bg(hsla(h, 0.9, 0.5, 1.0));
            if let Some(cb) = cb {
                stop = stop.on_click(move |_, w, cx| cb(target, w, cx));
            }
            hue_bar = hue_bar.child(stop);
        }

        let rgba: gpui::Rgba = cur.into();
        let r = (rgba.r * 255.0).round() as u8;
        let g = (rgba.g * 255.0).round() as u8;
        let b = (rgba.b * 255.0).round() as u8;
        let a = (rgba.a * 255.0).round() as u8;
        let hex = format!("#{r:02X}{g:02X}{b:02X}{a:02X}");

        let mut root = div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(spectrum)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(48.0))
                                    .h(px(96.0))
                                    .rounded(px(metrics::CORNER_RADIUS))
                                    .bg(cur)
                                    .border_1()
                                    .border_color(colors.ctrl_stroke_default),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(hex),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(colors.text_secondary)
                                    .child(format!("R {r} G {g} B {b}")),
                            ),
                    ),
            )
            .child(hue_bar);

        if self.show_alpha {
            let alpha_cb = on_change.clone();
            root = root.child(
                Slider::new(ElementId::Name(format!("{id_str}-alpha").into()))
                    .header("Opacity")
                    .range(0.0, 100.0)
                    .step(5.0)
                    .value((cur.a * 100.0).round())
                    .width(240.0)
                    .on_change(move |v, w, cx| {
                        if let Some(ref cb) = alpha_cb {
                            cb(
                                hsla(cur.h, cur.s, cur.l, (v / 100.0).clamp(0.0, 1.0)),
                                w,
                                cx,
                            );
                        }
                    }),
            );
        }

        let presets: [(u8, u8, u8); 6] = [
            (0x00, 0x5F, 0xB8),
            (0x03, 0x83, 0x87),
            (0x10, 0x7C, 0x10),
            (0xCA, 0x50, 0x10),
            (0xC4, 0x2B, 0x1C),
            (0x88, 0x17, 0x98),
        ];
        let mut swatch_row = div().flex().items_center().gap(px(6.0));
        for (idx, (pr, pg, pb)) in presets.into_iter().enumerate() {
            let sw = rgb_bytes(pr, pg, pb);
            let cb = on_change.clone();
            let mut dot = div()
                .id(ElementId::Name(format!("{id_str}-preset-{idx}").into()))
                .size(px(24.0))
                .rounded(px(4.0))
                .bg(sw)
                .border_1()
                .border_color(colors.ctrl_stroke_default);
            if let Some(cb) = cb {
                dot = dot.on_click(move |_, w, cx| cb(sw, w, cx));
            }
            swatch_row = swatch_row.child(dot);
        }

        root.child(swatch_row)
    }
}

pub fn color_picker(id: impl Into<ElementId>, color: Hsla) -> ColorPicker {
    ColorPicker::new(id, color)
}
