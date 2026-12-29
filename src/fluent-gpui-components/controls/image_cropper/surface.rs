use super::{
    CropRegion, CropShape, CropSource, ImageCropper,
    selection::{CropThumb, Drag, Viewport},
};
use crate::{
    ActiveFluentTheme, Easing, FluentAnimator, anim_key,
    controls::interaction::{capture_drag, focus_target},
};
use gpui::{
    App, Bounds, CursorStyle, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, PathBuilder, Pixels, RenderImage, RenderOnce, StatefulInteractiveElement,
    Styled, Window, canvas, div, point, px, size,
};
use std::{cell::Cell, sync::Arc};

fn texture(source: &CropSource, id: u64, w: &mut Window, cx: &mut App) -> Arc<RenderImage> {
    // Keep exactly one atlas image per mounted source. Scaling the preview
    // never re-opens the file or changes the pixels used by export.
    let ptr = Arc::as_ptr(&source.pixels) as u64;
    let image = w.use_keyed_state(("crop-source", id ^ ptr), cx, |_, cx| {
        let mut pixels = (*source.pixels).clone();
        for p in pixels.pixels_mut() {
            p.0.swap(0, 2);
        }
        let source_lifetime = Arc::downgrade(&source.pixels);
        cx.on_release(move |image: &mut Arc<RenderImage>, cx| {
            // Retain the allocation identity as long as this atlas entry lives.
            drop(source_lifetime);
            cx.drop_image(image.clone(), None)
        })
        .detach();
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
            pixels
        )]))
    });
    image.read(cx).clone()
}

fn paint_mask(
    bounds: Bounds<Pixels>,
    selection: CropRegion,
    shape: CropShape,
    mask: Hsla,
    overlay: Option<Hsla>,
    w: &mut Window,
) {
    let p = |x, y| bounds.origin + point(px(x), px(y));
    let hole = |path: &mut PathBuilder| {
        let CropRegion {
            x,
            y,
            width: a,
            height: b,
        } = selection;
        match shape {
            CropShape::Circle => {
                for j in 0..128 {
                    let t = -(j as f32) * std::f32::consts::TAU / 128.;
                    let v = p(x + a * (1. + t.cos()) * 0.5, y + b * (1. + t.sin()) * 0.5);
                    if j == 0 {
                        path.move_to(v)
                    } else {
                        path.line_to(v)
                    }
                }
            }
            CropShape::Rectangle => {
                path.move_to(p(x, y));
                path.line_to(p(x, y + b));
                path.line_to(p(x + a, y + b));
                path.line_to(p(x + a, y));
            }
        }
        path.close();
    };
    let mut path = PathBuilder::fill();
    path.move_to(bounds.origin);
    path.line_to(point(bounds.right(), bounds.top()));
    path.line_to(point(bounds.right(), bounds.bottom()));
    path.line_to(point(bounds.left(), bounds.bottom()));
    path.close();
    hole(&mut path);
    if let Ok(path) = path.build() {
        w.paint_path(path, mask);
    }
    if let Some(ink) = overlay {
        let mut path = PathBuilder::fill();
        hole(&mut path);
        if let Ok(path) = path.build() {
            w.paint_path(path, ink);
        }
    }
}
impl RenderOnce for ImageCropper {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let c = cx.fluent_theme().colors.clone();
        let rules = self.rules;
        let dims = self.source.dimensions();
        let r = rules.fit(dims, self.region);
        let active = self.enabled && self.changed.is_some();
        let drag = w.use_keyed_state(("crop-drag", key), cx, |_, _| Cell::new(None::<Drag>));
        if !active || !w.is_window_active() {
            drag.read(cx).set(None);
        }
        let gesture = drag.read(cx).get();
        let factor = w.scale_factor();
        let border = (factor.round() / factor).max(1.);
        let area = (
            (self.size.0 - 2. * border).max(1.),
            (self.size.1 - 2. * border).max(1.),
        );
        let padding = self
            .padding
            .min(((area.0.min(area.1) - rules.min_selected_length) * 0.5).max(0.));
        // While a thumb moves the bitmap stays still. On release fit the
        // new crop to the canvas and animate the picture and mask together.
        let target = match gesture {
            Some(Drag {
                thumb: Some(_),
                view,
                ..
            }) => view,
            _ => Viewport::new(area, padding, r),
        };
        let duration = if gesture.is_some() { 0. } else { 0.3 };
        let mut step = |channel: &'static str, v: f32| {
            FluentAnimator::step_scalar(
                anim_key(&ElementId::from((channel, key))),
                v,
                duration,
                Easing::Linear,
                w,
                cx,
            )
        };
        let view = Viewport {
            scale: step("crop-scale", target.scale),
            x: step("crop-x", target.x),
            y: step("crop-y", target.y),
        };
        // The Toolkit animates image translation/scale and the viewport
        // independently. During a same-ratio zoom the frame stays stationary.
        let dest = target.display(r);
        let rect = CropRegion {
            x: step("crop-frame-x", dest.x),
            y: step("crop-frame-y", dest.y),
            width: step("crop-frame-w", dest.width),
            height: step("crop-frame-h", dest.height),
        };
        let image = texture(&self.source, key, w, cx);
        let mask = self
            .mask
            .unwrap_or_else(|| crate::rgba_bytes(0, 0, 0, 0x4d));
        let picture = canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let dest = Bounds::new(
                    bounds.origin + point(px(view.x), px(view.y)),
                    size(
                        px(dims.0 as f32 * view.scale),
                        px(dims.1 as f32 * view.scale),
                    ),
                );
                let _ = w.paint_image(bounds, dest, Default::default(), image, 0, false);
                paint_mask(bounds, rect, rules.shape, mask, self.overlay, w);
            },
        )
        .absolute()
        .inset_0();
        let mut panel = div()
            .bg(c.card_bg_default)
            .relative()
            .size_full()
            .overflow_hidden()
            .child(picture);
        let emit = move |next: CropRegion, w: &mut Window, cx: &mut App| {
            let next = rules.fit(dims, next);
            if next != r
                && let Some(f) = &self.changed
            {
                f(next, w, cx);
            }
        };
        for thumb in CropThumb::all(rules.shape, self.placement) {
            let (sx, sy) = thumb.direction();
            let style = if sx != 0. && sy != 0. {
                self.primary
            } else {
                self.secondary
            };
            let diameter = style.size.max(1.);
            let id = ElementId::Name(format!("{}-thumb-{thumb:?}", self.id).into());
            let thumb_key = anim_key(&id);
            let pressed = gesture.is_some_and(|g| g.thumb == Some(thumb));
            let bg = if !self.enabled {
                c.ctrl_on_image_disabled
            } else if pressed {
                c.ctrl_on_image_tertiary
            } else {
                style.background.unwrap_or(c.ctrl_on_image_default)
            };
            let mut grip = div()
                .id(id)
                .absolute()
                .size(px(diameter))
                .rounded_full()
                .left(px(rect.x + (sx + 1.) * 0.5 * rect.width - diameter * 0.5))
                .top(px(rect.y + (sy + 1.) * 0.5 * rect.height - diameter * 0.5))
                .bg(bg)
                .border_1()
                .border_color(style.border.unwrap_or(c.ctrl_stroke_default))
                .block_mouse_except_scroll()
                .role(gpui::Role::Slider)
                .aria_label(thumb.label());
            #[cfg(feature = "test-support")]
            {
                grip = grip.child(crate::anchor_bounds_tracker(thumb_key));
            }
            if active {
                let focus = w
                    .use_keyed_state(("crop-thumb", thumb_key), cx, |_, cx| {
                        cx.focus_handle().tab_stop(true)
                    })
                    .read(cx)
                    .clone();
                let down = drag.clone();
                let keyboard = emit.clone();
                grip = focus_target(grip, thumb_key, Some(focus.clone()), w, cx)
                    .absolute()
                    .cursor(thumb.cursor())
                    .hover(move |s| s.bg(c.ctrl_on_image_secondary))
                    .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                        w.focus(&focus, cx);
                        down.read(cx).set(Some(Drag {
                            origin: ev.position,
                            region: r,
                            thumb: Some(thumb),
                            view,
                        }));
                        w.refresh();
                        cx.stop_propagation();
                    })
                    .on_key_down(move |ev, w, cx| {
                        let d = if ev.keystroke.modifiers.shift {
                            10.
                        } else {
                            1.
                        } / view.scale;
                        let (dx, dy) = match ev.keystroke.key.as_str() {
                            "up" => (0., -d),
                            "down" => (0., d),
                            "left" => (-d, 0.),
                            "right" => (d, 0.),
                            _ => return,
                        };
                        keyboard(rules.resize(dims, r, thumb, dx, dy, view.scale), w, cx);
                        cx.stop_propagation();
                    });
            }
            panel = panel.child(grip);
        }
        let root = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(self.size.0))
            .h(px(self.size.1))
            .border(px(border))
            .border_color(c.card_stroke_default)
            .child(panel);
        if !active {
            return root;
        }
        let down = drag.clone();
        let zoom = emit.clone();
        let keyboard = emit.clone();
        let focus = w
            .use_keyed_state(("crop-pan", key), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let root = focus_target(root, key, Some(focus.clone()), w, cx)
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                down.read(cx).set(Some(Drag {
                    origin: ev.position,
                    region: r,
                    thumb: None,
                    view,
                }));
                w.focus(&focus, cx);
                w.refresh();
                cx.stop_propagation();
            })
            .on_scroll(move |ev, w, cx| {
                let dy = f32::from(ev.delta.pixel_delta(px(16.)).y);
                if dy != 0. {
                    zoom(r.zoom((-dy / 480.).clamp(-0.5, 0.5).exp()), w, cx);
                    cx.stop_propagation();
                }
            })
            .on_key_down(move |ev, w, cx| {
                let mut next = r;
                let step = if ev.keystroke.modifiers.shift {
                    10.
                } else {
                    1.
                };
                match ev.keystroke.key.as_str() {
                    "left" => next.x -= step,
                    "right" => next.x += step,
                    "up" => next.y -= step,
                    "down" => next.y += step,
                    "+" | "=" => next = r.zoom(0.9),
                    "-" => next = r.zoom(1.1),
                    "home" => next = rules.initial(dims),
                    _ => return,
                }
                keyboard(next, w, cx);
                cx.stop_propagation();
            });
        let cursor = gesture
            .and_then(|d| d.thumb)
            .map_or(CursorStyle::ClosedHand, CropThumb::cursor);
        capture_drag(root, drag, cursor, w, cx, move |start, p, w, cx| {
            emit(start.update(p, rules, dims), w, cx)
        })
    }
}
