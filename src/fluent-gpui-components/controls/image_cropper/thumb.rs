use super::{CropThumbStyle, UiEvent};
use crate::{
    ActiveFluentTheme, anim_key,
    controls::interaction::{capture_drag, focus_target},
};
use gpui::{
    App, CursorStyle, Div, ElementId, InteractiveElement, IntoElement, MouseButton, Pixels, Point,
    RenderOnce, Stateful, StatefulInteractiveElement, Styled, Window, div, point, px,
};
use std::{cell::Cell, rc::Rc};

/// Coordinates locate the center of the grip in the containing surface.
#[derive(IntoElement)]
pub struct ImageCropperThumb {
    id: ElementId,
    position: Point<Pixels>,
    style: CropThumbStyle,
    enabled: bool,
    changed: Option<UiEvent<Point<Pixels>>>,
}
pub fn image_cropper_thumb(id: impl Into<ElementId>) -> ImageCropperThumb {
    ImageCropperThumb {
        id: id.into(),
        position: Default::default(),
        style: Default::default(),
        enabled: true,
        changed: None,
    }
}
impl ImageCropperThumb {
    pub fn x(mut self, v: f32) -> Self {
        self.position.x = px(v);
        self
    }
    pub fn y(mut self, v: f32) -> Self {
        self.position.y = px(v);
        self
    }
    pub fn thumb_style(mut self, v: CropThumbStyle) -> Self {
        self.style = v;
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn on_move(mut self, f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub(super) fn surface(self, pressed: bool, cx: &App) -> Stateful<Div> {
        let c = &cx.fluent_theme().colors;
        let diameter = px(self.style.size.max(1.));
        let bg = if !self.enabled {
            c.ctrl_on_image_disabled
        } else if pressed {
            c.ctrl_on_image_tertiary
        } else {
            self.style.background.unwrap_or(c.ctrl_on_image_default)
        };
        div()
            .id(self.id)
            .absolute()
            .size(diameter)
            .rounded_full()
            .left(self.position.x - diameter * 0.5)
            .top(self.position.y - diameter * 0.5)
            .bg(bg)
            .border_1()
            .border_color(self.style.border.unwrap_or(c.ctrl_stroke_default))
            .block_mouse_except_scroll()
            .role(gpui::Role::Slider)
    }
}
impl RenderOnce for ImageCropperThumb {
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let drag = w.use_keyed_state(("crop-grip", key), cx, |_, _| {
            Cell::new(None::<Point<Pixels>>)
        });
        let origin = self.position;
        let enabled = self.enabled;
        let changed = self.changed.take();
        if !enabled {
            drag.read(cx).set(None)
        }
        let grip = self
            .surface(drag.read(cx).get().is_some(), cx)
            .aria_label("Crop handle");
        if !enabled {
            return grip;
        }
        let down = drag.clone();
        let kb = changed.clone();
        let hover = cx.fluent_theme().colors.ctrl_on_image_secondary;
        let grip = focus_target(grip, key, None, w, cx)
            .absolute()
            .cursor(CursorStyle::Crosshair)
            .hover(move |s| s.bg(hover))
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                down.read(cx).set(Some(ev.position - origin));
                w.refresh();
                cx.stop_propagation()
            })
            .on_key_down(move |ev, w, cx| {
                let step = if ev.keystroke.modifiers.shift {
                    10.
                } else {
                    1.
                };
                let (dx, dy) = match ev.keystroke.key.as_str() {
                    "left" => (-step, 0.),
                    "right" => (step, 0.),
                    "up" => (0., -step),
                    "down" => (0., step),
                    _ => return,
                };
                if let Some(f) = &kb {
                    f(origin + point(px(dx), px(dy)), w, cx)
                }
                cx.stop_propagation()
            });
        capture_drag(
            grip,
            drag,
            CursorStyle::Crosshair,
            w,
            cx,
            move |delta, p, w, cx| {
                if let Some(f) = &changed {
                    f(p - delta, w, cx)
                }
            },
        )
    }
}
