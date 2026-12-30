mod spectrum;
mod toolkit;
pub use toolkit::*;
mod values;
use crate::{ActiveFluentTheme, NumberBox, Slider, TextBox, TextInputState, button, rgba_bytes};
use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
pub use spectrum::*;
use std::{cell::Cell, rc::Rc};
use values::Limits;
pub use values::*;
type ColorCallback = Rc<dyn Fn(Hsla, &mut Window, &mut App)>;
type ColorChanged = Rc<dyn Fn(Hsla, Hsla, &mut Window, &mut App)>;
#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    color: Hsla,
    previous: Option<Hsla>,
    limits: Limits,
    shape: ColorSpectrumShape,
    pair: ColorSpectrumComponents,
    on_change: Option<ColorCallback>,
    changed: Option<ColorChanged>,
    alpha_enabled: bool,
    color_spectrum_visible: bool,
    color_preview_visible: bool,
    color_slider_visible: bool,
    alpha_slider_visible: bool,
    more_button_visible: bool,
    color_channel_text_input_visible: bool,
    alpha_text_input_visible: bool,
    hex_input_visible: bool,
    enabled: bool,
    horizontal: bool,
    hsv_channels: bool,
}
impl ColorPicker {
    pub fn new(id: impl Into<ElementId>, color: Hsla) -> Self {
        Self {
            id: id.into(),
            color,
            previous: None,
            limits: Limits::default(),
            shape: Default::default(),
            pair: Default::default(),
            on_change: None,
            changed: None,
            alpha_enabled: false,
            color_spectrum_visible: true,
            color_preview_visible: true,
            color_slider_visible: true,
            alpha_slider_visible: true,
            more_button_visible: false,
            color_channel_text_input_visible: true,
            alpha_text_input_visible: true,
            hex_input_visible: true,
            enabled: true,
            horizontal: false,
            hsv_channels: false,
        }
    }
    pub fn on_change(mut self, f: impl Fn(Hsla, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
    pub fn on_color_changed(
        mut self,
        f: impl Fn(Hsla, Hsla, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn previous_color(mut self, c: Hsla) -> Self {
        self.previous = Some(c);
        self
    }
    pub fn color_spectrum_shape(mut self, shape: ColorSpectrumShape) -> Self {
        self.shape = shape;
        self
    }
    pub fn color_spectrum_components(mut self, pair: ColorSpectrumComponents) -> Self {
        self.pair = pair;
        self
    }
    pub fn constrained_color(&self, c: Hsla) -> Hsla {
        self.limits.clamp(c)
    }
    pub fn show_alpha(self, show: bool) -> Self {
        self.alpha_enabled(show).alpha_slider_visible(show)
    }
    pub fn alpha_enabled(mut self, value: bool) -> Self {
        self.alpha_enabled = value;
        self
    }
    pub fn color_spectrum_visible(mut self, value: bool) -> Self {
        self.color_spectrum_visible = value;
        self
    }
    pub fn color_preview_visible(mut self, value: bool) -> Self {
        self.color_preview_visible = value;
        self
    }
    pub fn color_slider_visible(mut self, value: bool) -> Self {
        self.color_slider_visible = value;
        self
    }
    pub fn alpha_slider_visible(mut self, value: bool) -> Self {
        self.alpha_slider_visible = value;
        self
    }
    pub fn more_button_visible(mut self, value: bool) -> Self {
        self.more_button_visible = value;
        self
    }
    pub fn color_channel_text_input_visible(mut self, value: bool) -> Self {
        self.color_channel_text_input_visible = value;
        self
    }
    pub fn alpha_text_input_visible(mut self, value: bool) -> Self {
        self.alpha_text_input_visible = value;
        self
    }
    pub fn hex_input_visible(mut self, value: bool) -> Self {
        self.hex_input_visible = value;
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn horizontal(mut self, value: bool) -> Self {
        self.horizontal = value;
        self
    }
    pub fn hsv_channels(mut self, value: bool) -> Self {
        self.hsv_channels = value;
        self
    }
    pub fn min_hue(mut self, value: i32) -> Self {
        let value = value.clamp(0, 359) as f32;
        self.limits.lo[0] = value;
        self.limits.hi[0] = self.limits.hi[0].max(value);
        self
    }
    pub fn max_hue(mut self, value: i32) -> Self {
        let value = value.clamp(0, 359) as f32;
        self.limits.hi[0] = value;
        self.limits.lo[0] = self.limits.lo[0].min(value);
        self
    }
    pub fn min_saturation(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.lo[1] = value;
        self.limits.hi[1] = self.limits.hi[1].max(value);
        self
    }
    pub fn max_saturation(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.hi[1] = value;
        self.limits.lo[1] = self.limits.lo[1].min(value);
        self
    }
    pub fn min_value(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.lo[2] = value;
        self.limits.hi[2] = self.limits.hi[2].max(value);
        self
    }
    pub fn max_value(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.hi[2] = value;
        self.limits.lo[2] = self.limits.lo[2].min(value);
        self
    }
}
impl RenderOnce for ColorPicker {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.to_string();
        let key = crate::anim_key(&self.id);
        let current = self.constrained_color(self.color);
        let alpha = self.alpha_enabled;
        let limits = self.limits;
        let active = self.enabled;
        let emit: ColorCallback = Rc::new(move |next, w, cx| {
            if !active {
                return;
            }
            let next = limits.clamp(if alpha {
                next
            } else {
                Hsla {
                    a: current.a,
                    ..next
                }
            });
            if next == current || format_color_hex(next, true) == format_color_hex(current, true) {
                return;
            }
            if let Some(cb) = &self.on_change {
                cb(next, w, cx)
            }
            if let Some(cb) = &self.changed {
                cb(current, next, w, cx)
            }
        });
        let hsv = HsvColor::from(current);
        let rgb = gpui::Rgba::from(current);
        let child_id = |suffix: &str| ElementId::Name(SharedString::from(format!("{id}-{suffix}")));
        let colors = cx.fluent_theme().colors.clone();
        let mut surface = div().flex().flex_col().gap(px(10.)).w(px(264.));
        if self.color_spectrum_visible {
            let changed = emit.clone();
            surface = surface.child(
                color_spectrum(child_id("spectrum"), current)
                    .shape(self.shape)
                    .components(self.pair)
                    .limits(limits)
                    .enabled(active)
                    .on_change(move |c, w, cx| changed(c, w, cx)),
            );
        }
        let axes = self.pair.axes();
        for axis in [axes[2], 3] {
            if (axis == 3 && (!alpha || !self.alpha_slider_visible))
                || (axis != 3 && !self.color_slider_visible)
            {
                continue;
            }
            let cb = emit.clone();
            let (min, max) = if axis == 3 {
                (0., 100.)
            } else {
                (limits.lo[axis], limits.hi[axis])
            };
            let values = [hsv.h, hsv.s, hsv.v, hsv.a * 100.];
            surface = surface.child(
                Slider::new(child_id(if axis == 3 { "alpha" } else { "channel" }))
                    .width(264.)
                    .header(["Hue", "Saturation", "Value", "Opacity"][axis])
                    .range(min, max)
                    .value(values[axis])
                    .enabled(active && min < max)
                    .on_change(move |v, w, cx| {
                        let mut values = values;
                        values[axis] = v;
                        cb(
                            HsvColor {
                                h: values[0],
                                s: values[1],
                                v: values[2],
                                a: values[3] / 100.,
                            }
                            .into(),
                            w,
                            cx,
                        )
                    }),
            );
        }
        let mut fields = div().flex().flex_col().gap(px(10.)).w(px(264.));
        if self.color_preview_visible {
            let mut preview = div()
                .h(px(48.))
                .w_full()
                .rounded(px(5.))
                .overflow_hidden()
                .flex()
                .border_1()
                .border_color(colors.ctrl_stroke_default);
            if let Some(previous) = self.previous {
                let cb = emit.clone();
                preview = preview.child(
                    div()
                        .id(child_id("previous"))
                        .h_full()
                        .flex_1()
                        .bg(previous)
                        .on_click(move |_, w, cx| cb(previous, w, cx)),
                );
            }
            fields = fields.child(preview.child(div().flex_1().h_full().bg(current)));
        }
        let more = w.use_keyed_state(("color-more", key), cx, |_, _| Cell::new(false));
        let expanded = !self.more_button_visible || more.read(cx).get();
        if self.more_button_visible {
            fields = fields.child(
                button(child_id("details"), if expanded { "Less" } else { "More" })
                    .enabled(active)
                    .on_click(move |w, cx| {
                        more.read(cx).set(!expanded);
                        w.refresh()
                    }),
            );
        }
        let make_input = |i: usize, label: &str, value: f32, max: f32| {
            let cb = emit.clone();
            NumberBox::new(child_id(label), value.round() as f64)
                .header(label.to_string())
                .width(82.)
                .enabled(active)
                .range(0., max as f64)
                .on_change(move |v, w, cx| {
                    if !v.is_finite() {
                        return;
                    }
                    let v = v as f32;
                    let next = if i == 3 {
                        Hsla {
                            a: v / 100.,
                            ..current
                        }
                    } else if self.hsv_channels {
                        let mut values = [hsv.h, hsv.s, hsv.v];
                        values[i] = v;
                        HsvColor {
                            h: values[0],
                            s: values[1],
                            v: values[2],
                            a: current.a,
                        }
                        .into()
                    } else {
                        let mut values = [rgb.r, rgb.g, rgb.b];
                        values[i] = v / 255.;
                        gpui::Rgba {
                            r: values[0],
                            g: values[1],
                            b: values[2],
                            a: current.a,
                        }
                        .into()
                    };
                    cb(next, w, cx)
                })
        };
        if expanded && self.color_channel_text_input_visible {
            let mut channels = div().flex().gap(px(9.));
            let inputs = if self.hsv_channels {
                [("H", hsv.h, 359.), ("S", hsv.s, 100.), ("V", hsv.v, 100.)]
            } else {
                [
                    ("R", rgb.r * 255., 255.),
                    ("G", rgb.g * 255., 255.),
                    ("B", rgb.b * 255., 255.),
                ]
            };
            for (i, (label, value, max)) in inputs.into_iter().enumerate() {
                channels = channels.child(make_input(i, label, value, max));
            }
            fields = fields.child(channels);
        }
        let mut edit = div().flex().gap(px(9.));
        if expanded && self.hex_input_visible {
            let hex = format_color_hex(current, alpha);
            let state = w.use_keyed_state(("hex-field", key), cx, |_, cx| {
                TextInputState::new(&hex, cx)
            });
            let last = w.use_keyed_state(("hex-value", key), cx, |_, _| {
                std::cell::RefCell::new(hex.clone())
            });
            if *last.read(cx).borrow() != hex {
                last.read(cx).replace(hex.clone());
                state.update(cx, |s, cx| s.set_text_silent(hex.clone(), cx));
            }
            let cb = emit.clone();
            edit = edit.child(
                TextBox::new(child_id("hex"), state.clone())
                    .width(if alpha && self.alpha_text_input_visible {
                        173.
                    } else {
                        264.
                    })
                    .enabled(active)
                    .header(if alpha { "Hex (ARGB)" } else { "Hex (RGB)" })
                    .max_length(if alpha { 9 } else { 7 })
                    .on_submit(move |text, w, cx| {
                        let next = parse_color_hex(&text, alpha).map(|v| limits.clamp(v));
                        state.update(cx, |s, cx| {
                            s.set_text_silent(
                                next.map_or_else(|| hex.clone(), |v| format_color_hex(v, alpha)),
                                cx,
                            )
                        });
                        if let Some(next) = next {
                            cb(next, w, cx)
                        }
                    }),
            );
        }
        if expanded && alpha && self.alpha_text_input_visible {
            edit = edit.child(make_input(3, "A %", current.a * 100., 100.));
        }
        if expanded && (self.hex_input_visible || alpha && self.alpha_text_input_visible) {
            fields = fields.child(edit);
        }
        let mut presets = div().flex().gap(px(8.));
        for (i, (r, g, b)) in [
            (0, 95, 184),
            (3, 131, 135),
            (16, 124, 16),
            (202, 80, 16),
            (196, 43, 28),
            (136, 23, 152),
        ]
        .into_iter()
        .enumerate()
        {
            let color = rgba_bytes(r, g, b, 255);
            let cb = emit.clone();
            presets = presets.child(
                button(child_id(&format!("preset-{i}")), "")
                    .subtle()
                    .width(36.)
                    .enabled(active)
                    .content(div().size(px(24.)).rounded(px(4.)).bg(color))
                    .on_click(move |w, cx| {
                        cb(
                            Hsla {
                                a: current.a,
                                ..color
                            },
                            w,
                            cx,
                        )
                    }),
            );
        }
        fields = fields.child(presets);
        let root = div().id(self.id).flex().gap(px(14.));
        let root = if self.horizontal {
            root.flex_wrap()
        } else {
            root.flex_col()
        };
        root.child(surface).child(fields)
    }
}
pub fn color_picker(id: impl Into<ElementId>, color: Hsla) -> ColorPicker {
    ColorPicker::new(id, color)
}
