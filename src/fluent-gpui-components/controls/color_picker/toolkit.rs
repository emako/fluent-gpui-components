//! Windows Community Toolkit color controls. HSV uses the library's
//! percent convention for saturation and value, and normalized alpha.
use super::*;
use crate::controls::{callbacks::UiEvent, interaction::click_target};
use crate::{Easing, FluentAnimator, PanelOrientation, anim_key};
use gpui::{Bounds, Div, Rgba, StyleRefinement, canvas, fill, point, px, size};

mod picker;
pub use picker::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorRepresentation {
    Hsva,
    #[default]
    Rgba,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorChannel {
    Alpha,
    #[default]
    Channel1,
    Channel2,
    Channel3,
}

#[derive(Clone, Copy, Debug)]
struct Gradient {
    color: HsvColor,
    channel: ColorChannel,
    representation: ColorRepresentation,
    opaque: bool,
    vivid: bool,
}
impl Gradient {
    fn sample(self, fraction: f32) -> Hsla {
        let t = fraction.clamp(0., 1.);
        let mut c = self.color;
        if self.channel == ColorChannel::Alpha {
            c.a = t;
            return c.into();
        }
        if self.opaque {
            c.a = 1.
        }
        if self.representation == ColorRepresentation::Hsva {
            if self.vivid {
                if self.channel != ColorChannel::Channel2 {
                    c.s = 100.
                }
                if self.channel != ColorChannel::Channel3 {
                    c.v = 100.
                }
            }
            match self.channel {
                ColorChannel::Channel1 => c.h = 360. * t,
                ColorChannel::Channel2 => c.s = 100. * t,
                ColorChannel::Channel3 => c.v = 100. * t,
                ColorChannel::Alpha => unreachable!(),
            }
            c.into()
        } else {
            let mut rgb = Rgba::from(Hsla::from(c));
            match self.channel {
                ColorChannel::Channel1 => rgb.r = t,
                ColorChannel::Channel2 => rgb.g = t,
                ColorChannel::Channel3 => rgb.b = t,
                ColorChannel::Alpha => unreachable!(),
            }
            rgb.into()
        }
    }
}

fn checker() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |b, _, w, _| {
            let color = rgba_bytes(128, 128, 128, 25);
            let step = px(4.);
            for y in 0..(f32::from(b.size.height) / 4.).ceil() as usize {
                for x in ((1 - y % 2)..(f32::from(b.size.width) / 4.).ceil() as usize).step_by(2) {
                    let p = b.origin + point(step * x as f32, step * y as f32);
                    w.paint_quad(fill(
                        Bounds::new(
                            p,
                            size(step.min(b.right() - p.x), step.min(b.bottom() - p.y)),
                        ),
                        color,
                    ));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[derive(IntoElement)]
pub struct ColorPickerSlider {
    id: ElementId,
    slider: Slider,
    gradient: Gradient,
    auto: bool,
    update: bool,
    vertical: bool,
    foreground: Option<Hsla>,
    cross: f32,
}
pub fn color_picker_slider(id: impl Into<ElementId>) -> ColorPickerSlider {
    ColorPickerSlider::new(id)
}
impl ColorPickerSlider {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            slider: Slider::new(id.clone())
                .value(0.)
                .show_value(false)
                .thumb_tool_tip_enabled(false),
            id,
            gradient: Gradient {
                color: HsvColor {
                    h: 0.,
                    s: 0.,
                    v: 100.,
                    a: 1.,
                },
                channel: ColorChannel::Channel1,
                representation: ColorRepresentation::Rgba,
                opaque: true,
                vivid: true,
            },
            auto: true,
            update: false,
            vertical: false,
            foreground: None,
            cross: 32.,
        }
    }
    pub fn color(self, v: impl Into<Hsla>) -> Self {
        self.hsv_color(HsvColor::from(v.into()))
    }
    pub fn hsv_color(mut self, v: HsvColor) -> Self {
        self.gradient.color = v;
        self
    }
    pub fn color_channel(mut self, v: ColorChannel) -> Self {
        self.gradient.channel = v;
        self
    }
    pub fn color_representation(mut self, v: ColorRepresentation) -> Self {
        self.gradient.representation = v;
        self
    }
    pub fn default_foreground(mut self, v: impl Into<Hsla>) -> Self {
        self.foreground = Some(v.into());
        self
    }
    pub fn is_alpha_max_forced(mut self, v: bool) -> Self {
        self.gradient.opaque = v;
        self
    }
    pub fn is_saturation_value_max_forced(mut self, v: bool) -> Self {
        self.gradient.vivid = v;
        self
    }
    pub fn is_auto_updating_enabled(mut self, v: bool) -> Self {
        self.auto = v;
        self
    }
    /// Refresh a manually updated gradient on this render.
    pub fn update_colors(mut self) -> Self {
        self.update = true;
        self
    }
    pub fn color_at(&self, fraction: f32) -> Hsla {
        self.gradient.sample(fraction)
    }
    pub fn orientation(mut self, v: PanelOrientation) -> Self {
        self.vertical = v == PanelOrientation::Vertical;
        self
    }
    pub fn track_extent(mut self, extent: f32) -> Self {
        self.cross = extent.max(18.);
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.slider = self.slider.width(v);
        self
    }
    pub fn height(mut self, v: f32) -> Self {
        self.slider = self.slider.height(v);
        self
    }
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.slider = self.slider.range(min, max);
        self
    }
    pub fn value(mut self, v: f32) -> Self {
        self.slider = self.slider.value(v);
        self
    }
    pub fn step_frequency(mut self, v: f32) -> Self {
        self.slider = self.slider.step(v).small_change(v);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.slider = self.slider.enabled(v);
        self
    }
    pub fn accessible_name(mut self, v: impl Into<SharedString>) -> Self {
        self.slider = self.slider.accessible_name(v);
        self
    }
    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.slider = self.slider.on_change(f);
        self
    }
    pub fn on_value_changed(
        mut self,
        f: impl Fn(f32, f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.slider = self.slider.on_value_changed(f);
        self
    }
}
impl RenderOnce for ColorPickerSlider {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let saved = w.use_keyed_state(("color-track", anim_key(&self.id)), cx, |_, _| {
            Cell::new(self.gradient)
        });
        if self.auto || self.update {
            saved.read(cx).set(self.gradient)
        }
        let gradient = saved.read(cx).get();
        let vertical = self.vertical;
        let ink = self
            .foreground
            .unwrap_or(cx.fluent_theme().colors.text_primary);
        let mut strip = div().absolute().rounded_full().overflow_hidden();
        let inset = px((self.cross - 12.) * 0.5);
        strip = if vertical {
            strip.left(inset).top_0().w(px(12.)).h_full()
        } else {
            strip.top(inset).left_0().h(px(12.)).w_full()
        };
        if gradient.channel == ColorChannel::Alpha || (!gradient.opaque && gradient.color.a < 1.) {
            strip = strip.child(checker())
        }
        let strip = strip.child(
            canvas(
                |_, _, _| (),
                move |b, _, w, _| {
                    // Sample the color function once per device pixel, including
                    // the non-linear hue sector boundaries and the two rounded caps.
                    let length = f32::from(if vertical {
                        b.size.height
                    } else {
                        b.size.width
                    });
                    let count = (length * w.scale_factor()).round().max(1.) as usize;
                    let step = length / count as f32;
                    for i in 0..count {
                        let t = (i as f32 + 0.5) / count as f32;
                        let color = gradient.sample(if vertical { 1. - t } else { t });
                        let d = (6. - t.min(1. - t) * length).max(0.);
                        let r = px((36. - d * d).max(0.).sqrt());
                        let p = px(i as f32 * step);
                        let a = px(6.) - r;
                        let (origin, sz) = if vertical {
                            (point(a, p), size(r + r, px(step)))
                        } else {
                            (point(p, a), size(px(step), r + r))
                        };
                        w.paint_quad(fill(Bounds::new(b.origin + origin, sz), color));
                    }
                },
            )
            .size_full(),
        );
        self.slider
            .vertical(vertical)
            .channel(strip.into_any_element(), ink, self.cross)
    }
}

#[derive(IntoElement)]
pub struct ColorPreviewer {
    root: Div,
    id: ElementId,
    color: HsvColor,
    show: bool,
    change: Option<UiEvent<HsvColor>>,
}
pub fn color_previewer(id: impl Into<ElementId>) -> ColorPreviewer {
    ColorPreviewer::new(id)
}
impl ColorPreviewer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            root: div()
                .w(px(344.))
                .h(px(32.))
                .flex()
                .relative()
                .overflow_hidden()
                .border_1()
                .rounded(px(4.)),
            id: id.into(),
            color: HsvColor {
                h: 0.,
                s: 0.,
                v: 0.,
                a: 0.,
            },
            show: true,
            change: None,
        }
    }
    pub fn hsv_color(mut self, v: HsvColor) -> Self {
        self.color = v;
        self
    }
    pub fn show_accent_colors(mut self, v: bool) -> Self {
        self.show = v;
        self
    }
    pub fn on_color_change_requested(
        mut self,
        f: impl Fn(HsvColor, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.change = Some(Rc::new(f));
        self
    }
    pub fn accent(&self, steps: i32) -> HsvColor {
        if steps == 0 {
            return self.color;
        }
        HsvColor {
            v: (self.color.v + 10. * steps as f32)
                .round_ties_even()
                .clamp(0., 100.),
            ..self.color
        }
    }
}
impl Styled for ColorPreviewer {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for ColorPreviewer {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut parts = Vec::new();
        for i in -2..=2 {
            if i != 0 && !self.show {
                continue;
            }
            let color = self.accent(i);
            let id = ElementId::Name(format!("{}-shade-{i}", self.id).into());
            let key = anim_key(&id);
            let brush = FluentAnimator::step_color(key, color.into(), 0.083, Easing::Linear, w, cx);
            let mut part = div()
                .id(id)
                .h_full()
                .bg(brush)
                .w(gpui::relative(if !self.show {
                    1.
                } else if i == 0 {
                    3. / 7.
                } else {
                    1. / 7.
                }));
            if i != 0
                && let Some(change) = self.change.clone()
            {
                let key_change = change.clone();
                part = click_target(part, key, w, cx)
                    .role(gpui::Role::Button)
                    .aria_label(format!("Brightness {}%", color.v))
                    .on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| {
                        change(color, w, cx)
                    })
                    .on_click(move |ev, w, cx| {
                        if matches!(ev, gpui::ClickEvent::Keyboard(_)) {
                            key_change(color, w, cx)
                        }
                    });
            }
            parts.push(part);
        }
        self.root
            .border_color(cx.fluent_theme().colors.ctrl_stroke_default)
            .child(checker())
            .children(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accent_clamps_rounds_and_preserves_alpha() {
        let c = HsvColor {
            h: 217.,
            s: 52.,
            v: 89.8,
            a: 0.35,
        };
        let p = color_previewer("preview").hsv_color(c);
        assert_eq!(p.accent(0), c);
        assert_eq!(p.accent(-2).v, 70.);
        assert_eq!(p.accent(2), HsvColor { v: 100., ..c });
    }
    #[test]
    fn hsv_force_flags_and_alpha_ramp() {
        let s = color_picker_slider("h")
            .hsv_color(HsvColor {
                h: 210.,
                s: 40.,
                v: 50.,
                a: 0.3,
            })
            .color_representation(ColorRepresentation::Hsva);
        assert_eq!(format_color_hex(s.color_at(0.), true), "#FFFF0000");
        let s = s
            .is_alpha_max_forced(false)
            .is_saturation_value_max_forced(false);
        let c = HsvColor::from(s.color_at(0.5));
        assert!(
            (c.h - 180.).abs() < 0.001 && (c.v - 50.).abs() < 0.001 && (c.s - 40.).abs() < 0.001
        );
        assert_eq!(s.color_channel(ColorChannel::Alpha).color_at(0.72).a, 0.72);
    }
}
