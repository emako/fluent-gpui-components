use super::*;
use gpui::{Bounds, MouseButton, Pixels, Point, canvas, fill, point, size};

#[derive(Clone, Copy)]
struct Plane {
    color: Hsla,
    axes: [usize; 3],
    limits: Limits,
    ring: bool,
}
impl Plane {
    fn sample(self, x: f32, y: f32) -> Option<Hsla> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let (u, v) = if self.ring {
            let (dx, dy) = (2. * x - 1., 2. * y - 1.);
            let r = dx.hypot(dy);
            if r > 1. {
                return None;
            }
            (
                (-dy).atan2(dx).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU,
                r,
            )
        } else {
            (x, 1. - y)
        };
        Some(self.limits.at(self.color, self.axes, u, v))
    }
    fn position(self) -> (f32, f32) {
        let hsv = HsvColor::from(self.color);
        let vals = [hsv.h, hsv.s, hsv.v];
        let ratio = |i: usize| {
            ((vals[i] - self.limits.lo[i]) / (self.limits.hi[i] - self.limits.lo[i]).max(1.))
                .clamp(0., 1.)
        };
        let x = ratio(self.axes[0]);
        let y = ratio(self.axes[1]);
        if self.ring {
            let (sin, cos) = (x * std::f32::consts::TAU).sin_cos();
            (0.5 + 0.5 * y * cos, 0.5 - 0.5 * y * sin)
        } else {
            (x, 1. - y)
        }
    }
}

#[derive(IntoElement)]
pub struct ColorSpectrum {
    square: Option<f32>,
    id: ElementId,
    plane: Plane,
    enabled: bool,
    on_change: Option<ColorCallback>,
}
impl ColorSpectrum {
    pub fn new(id: impl Into<ElementId>, color: Hsla) -> Self {
        Self {
            square: None,
            id: id.into(),
            plane: Plane {
                color,
                axes: ColorSpectrumComponents::default().axes(),
                ring: false,
                limits: Limits::default(),
            },
            enabled: true,
            on_change: None,
        }
    }
    pub fn shape(mut self, shape: ColorSpectrumShape) -> Self {
        self.plane.ring = shape == ColorSpectrumShape::Ring;
        self
    }
    pub fn square(mut self, size: f32) -> Self {
        self.square = Some(size.max(16.));
        self
    }
    pub fn components(mut self, pair: ColorSpectrumComponents) -> Self {
        self.plane.axes = pair.axes();
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub(super) fn limits(mut self, limits: Limits) -> Self {
        self.plane.limits = limits;
        self
    }
    pub fn hsv_range(mut self, lo: [f32; 3], hi: [f32; 3]) -> Self {
        for (i, max) in [359., 100., 100.].into_iter().enumerate() {
            let lower = if lo[i].is_finite() {
                lo[i].clamp(0., max)
            } else {
                0.
            };
            self.plane.limits.lo[i] = lower;
            self.plane.limits.hi[i] = if hi[i].is_finite() {
                hi[i].clamp(lower, max)
            } else {
                max
            };
        }
        self
    }
    pub fn color_at(&self, x: f32, y: f32) -> Option<Hsla> {
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return None;
        }
        self.plane.sample(x, y)
    }
    pub fn on_change(mut self, f: impl Fn(Hsla, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}
pub fn color_spectrum(id: impl Into<ElementId>, color: Hsla) -> ColorSpectrum {
    ColorSpectrum::new(id, color)
}
impl RenderOnce for ColorSpectrum {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.plane;
        let mut paint_plane = p;
        if self.square.is_some() {
            let mut hsv = HsvColor::from(p.color);
            match p.axes[2] {
                1 => hsv.s = 100.,
                2 => hsv.v = 100.,
                _ => {}
            }
            paint_plane.color = hsv.into();
        }
        let key = crate::anim_key(&self.id);
        let region = window.use_keyed_state(("spectrum-bounds", key), cx, |_, cx| {
            (
                Cell::new(Bounds::<Pixels>::default()),
                Cell::new(false),
                cx.focus_handle().tab_stop(true),
            )
        });
        let paint = region.clone();
        let mut root = div()
            .id(self.id)
            .relative()
            .w(px(self.square.unwrap_or(264.)))
            .h(px(self.square.unwrap_or(if p.ring { 264. } else { 170. })))
            .rounded(px(4.))
            .overflow_hidden()
            .child(
                canvas(
                    move |b, _, cx| paint.read(cx).0.set(b),
                    move |b, _, w, _| {
                        let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
                        let (nx, ny) = if self.square.is_some() {
                            (160, 120)
                        } else {
                            (96, if p.ring { 96 } else { 60 })
                        };
                        let (dx, dy) = (bw / nx as f32, bh / ny as f32);
                        for iy in 0..ny {
                            for ix in 0..nx {
                                if let Some(c) = paint_plane.sample(
                                    (ix as f32 + 0.5) / nx as f32,
                                    (iy as f32 + 0.5) / ny as f32,
                                ) {
                                    let origin =
                                        b.origin + point(px(ix as f32 * dx), px(iy as f32 * dy));
                                    w.paint_quad(fill(
                                        Bounds::new(origin, size(px(dx + 0.6), px(dy + 0.6))),
                                        Hsla { a: 1., ..c },
                                    ));
                                }
                            }
                        }
                        let (x, y) = p.position();
                        let center = b.origin
                            + point(
                                px((x * bw).clamp(7., (bw - 7.).max(7.))),
                                px((y * bh).clamp(7., (bh - 7.).max(7.))),
                            );
                        for (radius, color) in [(7., gpui::black()), (6., gpui::white())] {
                            let r = px(radius);
                            w.paint_quad(gpui::quad(
                                Bounds::new(center - point(r, r), size(r + r, r + r)),
                                gpui::Corners::all(r),
                                gpui::transparent_black(),
                                gpui::Edges::all(px(1.5)),
                                color,
                                gpui::BorderStyle::Solid,
                            ));
                        }
                    },
                )
                .size_full(),
            );
        if self.enabled {
            let focus = region.read(cx).2.clone();
            let cb = self.on_change;
            let pointer = region.clone();
            let emit = move |pos: Point<Pixels>, w: &mut Window, cx: &mut App| {
                let b = pointer.read(cx).0.get();
                if let Some(color) = p.sample(
                    f32::from(pos.x - b.left()) / f32::from(b.size.width).max(1.),
                    f32::from(pos.y - b.top()) / f32::from(b.size.height).max(1.),
                ) && let Some(cb) = &cb
                {
                    cb(color, w, cx);
                }
            };
            let down = emit.clone();
            let r1 = region.clone();
            let r2 = region.clone();
            let r3 = region.clone();
            let key_change = emit.clone();
            let key_bounds = region.clone();
            root = root
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                    w.focus(&focus, cx);
                    r1.read(cx).1.set(true);
                    down(ev.position, w, cx);
                    cx.stop_propagation()
                })
                .on_mouse_move(move |ev, w, cx| {
                    if ev.dragging() && r2.read(cx).1.get() {
                        emit(ev.position, w, cx)
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, _, cx| r3.read(cx).1.set(false))
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    region.read(cx).1.set(false)
                })
                .on_key_down(move |ev, w, cx| {
                    let (dx, dy) = match ev.keystroke.key.as_str() {
                        "left" => (-1., 0.),
                        "right" => (1., 0.),
                        "up" => (0., -1.),
                        "down" => (0., 1.),
                        _ => return,
                    };
                    let b = key_bounds.read(cx).0.get();
                    let (x, y) = p.position();
                    let step = if ev.keystroke.modifiers.control {
                        0.1
                    } else {
                        0.01
                    };
                    key_change(
                        b.origin
                            + point(
                                b.size.width * (x + dx * step),
                                b.size.height * (y + dy * step),
                            ),
                        w,
                        cx,
                    );
                    cx.stop_propagation()
                });
        }
        root
    }
}
