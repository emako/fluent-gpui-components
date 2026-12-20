use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, DispatchPhase, ElementId, FocusHandle, FontWeight, Global, HitboxBehavior,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, Styled, Window, canvas, div, px,
};

use crate::icon::{icon_optical_size, resolve_icon};
use crate::motion::anim_key;
use crate::theme::ActiveFluentTheme;

const FLUX_RATING_CAPTION_GAP: f32 = 12.0;

#[derive(Default)]
struct RatingPointer {
    hovered: HashMap<u64, (f64, f32)>,
    pressed: Option<RatingPress>,
    focus_handles: HashMap<u64, FocusHandle>,
}

struct RatingPress {
    key: u64,
    hover_value: f64,
    strip_left: f32,
    strip_w: f32,
    max_rating: i32,
    old_value: f64,
    is_clear_enabled: bool,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl Global for RatingPointer {}

impl RatingPointer {
    fn global_mut(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn focus_handle(key: u64, cx: &mut App) -> FocusHandle {
        if let Some(handle) = cx
            .try_global::<Self>()
            .and_then(|s| s.focus_handles.get(&key).cloned())
        {
            return handle;
        }
        let handle = cx.focus_handle();
        Self::global_mut(cx)
            .focus_handles
            .insert(key, handle.clone());
        handle
    }
}

// RatingControl::ApplyScaleExpressionAnimation. WinUI draws at double the
// resting size, with a 0.5 scale floor and a 0.8 peak under the pointer.
fn star_scale(center: f32, focal: Option<f32>) -> f32 {
    let Some(x) = focal else { return 1.0 };
    let dx = center - x;
    (2.0 * 0.8 * (1.0 - 0.0005 * dx * dx)).max(1.0)
}

fn rating_coerce(v: f64, max_rating: i32) -> f64 {
    if v < 0.0 {
        return -1.0;
    }
    if v <= 1.0 {
        return 1.0;
    }
    let hi = max_rating as f64;
    if v > hi { hi } else { v }
}

fn rating_committed_value(
    v: f64,
    old: f64,
    max_rating: i32,
    is_clear_enabled: bool,
    from_mouse: bool,
) -> f64 {
    if !is_clear_enabled && v <= 0.0 {
        return 1.0;
    }
    if v == old && is_clear_enabled && (v != max_rating as f64 || from_mouse) {
        return -1.0;
    }
    if v > 0.0 { v } else { -1.0 }
}

fn rating_value_at(local_x: f32, strip_w: f32, max_rating: i32, pointer_down: bool) -> f64 {
    if strip_w <= 0.0 {
        return -1.0;
    }
    if !pointer_down && (local_x < 0.0 || local_x > strip_w) {
        return -1.0;
    }
    let pct = ((local_x as f64) / (strip_w as f64)).max(0.0);
    let v = (pct * max_rating as f64).ceil();
    v.min(max_rating as f64)
}

fn rating_next_for_set(
    v: f64,
    old: f64,
    max_rating: i32,
    is_clear_enabled: bool,
    from_mouse: bool,
) -> Option<f64> {
    let clamped = v.clamp(0.0, max_rating as f64);
    if old <= -1.0 && clamped == 0.0 {
        return None;
    }
    Some(rating_committed_value(
        clamped,
        old,
        max_rating,
        is_clear_enabled,
        from_mouse,
    ))
}

fn rating_next_for_delta(
    old: f64,
    delta: i32,
    initial_set_value: i32,
    max_rating: i32,
    is_clear_enabled: bool,
) -> Option<f64> {
    if delta == 0 {
        return None;
    }
    let next = if old <= -1.0 {
        initial_set_value as f64
    } else if old.floor() != old {
        if delta < 0 {
            old.floor()
        } else {
            old.floor() + delta as f64
        }
    } else {
        old + delta as f64
    };
    rating_next_for_set(next, old, max_rating, is_clear_enabled, false)
}

/// WinUI 3 `RatingControl` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_rating.c`
/// and `vendor/fluxent/src/controls/draw/flux_value_record.c`.
#[derive(IntoElement)]
pub struct RatingControl {
    id: ElementId,
    value: f64,
    max: i32,
    placeholder_value: f64,
    initial_set_value: i32,
    caption: Option<SharedString>,
    read_only: bool,
    clearable: bool,
    enabled: bool,
    item_spacing: f32,
    star_size: f32,
    set_glyph: SharedString,
    unset_glyph: SharedString,
    on_change: Option<Rc<dyn Fn(f64, &mut Window, &mut App)>>,
}

impl RatingControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: -1.0,
            max: 5,
            placeholder_value: -1.0,
            initial_set_value: 1,
            caption: None,
            read_only: false,
            clearable: false,
            enabled: true,
            item_spacing: 8.0,
            star_size: 16.0,
            set_glyph: SharedString::from("StarFilled"),
            unset_glyph: SharedString::from("Star"),
            on_change: None,
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    pub fn max(mut self, max: i32) -> Self {
        self.max = max.max(1);
        self
    }

    pub fn placeholder_value(mut self, value: f64) -> Self {
        self.placeholder_value = value;
        self
    }

    pub fn initial_set_value(mut self, value: i32) -> Self {
        self.initial_set_value = value.max(1);
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn item_spacing(mut self, spacing: f32) -> Self {
        if spacing > 0.0 {
            self.item_spacing = spacing;
        }
        self
    }

    pub fn star_size(mut self, size: f32) -> Self {
        if size > 0.0 {
            self.star_size = size;
        }
        self
    }

    pub fn set_glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.set_glyph = glyph.into();
        self
    }

    pub fn unset_glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.unset_glyph = glyph.into();
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RatingControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let max_rating = self.max.max(1);
        let star_size = self.star_size;
        let gap = self.item_spacing;
        let strip_w = max_rating as f32 * star_size + (max_rating - 1) as f32 * gap;
        let value = if self.value > 0.0 {
            rating_coerce(self.value, max_rating)
        } else {
            -1.0
        };
        let placeholder_value = if self.placeholder_value != 0.0 {
            self.placeholder_value
        } else {
            -1.0
        };

        let key = anim_key(&self.id);
        let enabled = self.enabled;
        let read_only = self.read_only;
        let is_clear_enabled = self.clearable;
        let initial_set_value = self.initial_set_value;
        let preview = cx
            .try_global::<RatingPointer>()
            .and_then(|state| state.hovered.get(&key).copied())
            .filter(|_| enabled && !read_only);
        let hover_v = preview.map_or(-1.0, |p| p.0);
        let focal = preview
            .map(|p| p.1)
            .filter(|_| crate::motion::FluentAnimator::global(cx).animations_enabled());
        let hovering = hover_v >= 0.0;
        let has_value = value >= 0.0;
        let display_v = if has_value {
            value
        } else {
            placeholder_value.max(0.0)
        };
        let fill_v = if hovering { hover_v } else { display_v };

        // Matches `rating_fill_color` and `rating_unselected_color` in `flux_value_record.c`.
        let fill_color = if !enabled {
            colors.text_disabled
        } else if hovering && !has_value {
            colors.ctrl_alt_fill_tertiary
        } else if has_value || hovering {
            colors.accent_default
        } else {
            colors.text_primary
        };
        let unselected_color = if enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };

        let (set_glyph, set_family) = resolve_icon(&self.set_glyph);
        let (unset_glyph, unset_family) = resolve_icon(&self.unset_glyph);
        let on_change = self.on_change;
        let focus_handle = if !read_only && enabled {
            Some(RatingPointer::focus_handle(key, cx))
        } else {
            None
        };

        let mut stars_row = div()
            .flex()
            .items_center()
            .gap(px(gap))
            .w(px(strip_w))
            .h(px(32.0));

        for i in 0..max_rating {
            let center = star_size * 0.5 + i as f32 * (star_size + gap);
            let ink = icon_optical_size(star_size * star_scale(center, focal));
            let mut star_box = div()
                .relative()
                .w(px(star_size))
                .h(px(star_size))
                .flex_shrink_0()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(unset_family)
                        .text_size(px(ink))
                        .line_height(px(ink))
                        .text_color(unselected_color)
                        .child(unset_glyph.clone()),
                );

            let idx = i as f64;
            if idx < fill_v {
                if idx + 1.0 <= fill_v {
                    star_box = star_box.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(set_family)
                            .text_size(px(ink))
                            .line_height(px(ink))
                            .text_color(fill_color)
                            .child(set_glyph.clone()),
                    );
                } else {
                    let frac = (fill_v - fill_v.floor()) as f32;
                    star_box = star_box.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(px(star_size * frac))
                            .h(px(star_size))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(star_size))
                                    .h(px(star_size))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_family(set_family)
                                    .text_size(px(ink))
                                    .line_height(px(ink))
                                    .text_color(fill_color)
                                    .child(set_glyph.clone()),
                            ),
                    );
                }
            }

            stars_row = stars_row.child(star_box);
        }

        let mut strip = div()
            .relative()
            .w(px(strip_w))
            .h(px(32.0))
            .flex_shrink_0()
            .child(stars_row);

        if enabled && !read_only {
            let on_change_ptr = on_change.clone();
            let focus_ptr = focus_handle.clone();
            let pointer_layer = canvas(
                |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _cx| {
                    let strip_left = f32::from(bounds.origin.x);
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let state = RatingPointer::global_mut(cx);
                            if let Some(press) = state.pressed.as_mut().filter(|p| p.key == key) {
                                let local_x = f32::from(event.position.x) - press.strip_left;
                                let next_v =
                                    rating_value_at(local_x, press.strip_w, press.max_rating, true);
                                press.hover_value = next_v;
                                if state.hovered.insert(key, (next_v, local_x))
                                    != Some((next_v, local_x))
                                {
                                    window.refresh();
                                }
                                return;
                            }
                            if hitbox.is_hovered(window) {
                                let local_x = f32::from(event.position.x) - strip_left;
                                let next_v = rating_value_at(local_x, strip_w, max_rating, false);
                                if next_v >= 0.0 {
                                    if state.hovered.insert(key, (next_v, local_x))
                                        != Some((next_v, local_x))
                                    {
                                        window.refresh();
                                    }
                                } else if state.hovered.remove(&key).is_some() {
                                    window.refresh();
                                }
                            } else if state.hovered.remove(&key).is_some() {
                                window.refresh();
                            }
                        }
                    });
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        let on_change = on_change_ptr.clone();
                        let focus_ptr = focus_ptr.clone();
                        move |event: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble
                                || event.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            cx.stop_propagation();
                            if let Some(fh) = focus_ptr.as_ref() {
                                window.focus(fh, cx);
                            }
                            let local_x = f32::from(event.position.x) - strip_left;
                            let v = rating_value_at(local_x, strip_w, max_rating, true);
                            let state = RatingPointer::global_mut(cx);
                            state.hovered.insert(key, (v, local_x));
                            state.pressed = Some(RatingPress {
                                key,
                                hover_value: v,
                                strip_left,
                                strip_w,
                                max_rating,
                                old_value: value,
                                is_clear_enabled,
                                on_change: on_change.clone(),
                            });
                            window.refresh();
                        }
                    });
                    window.on_mouse_event({
                        let hitbox = hitbox.clone();
                        move |event: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                                return;
                            }
                            let taken = {
                                let state = RatingPointer::global_mut(cx);
                                if state.pressed.as_ref().is_some_and(|p| p.key == key) {
                                    let press = state.pressed.take();
                                    if !hitbox.is_hovered(window) {
                                        state.hovered.remove(&key);
                                    }
                                    press
                                } else {
                                    None
                                }
                            };
                            if let Some(press) = taken {
                                if press.hover_value >= 0.0 {
                                    if let Some(next) = rating_next_for_set(
                                        press.hover_value,
                                        press.old_value,
                                        press.max_rating,
                                        press.is_clear_enabled,
                                        true,
                                    ) {
                                        if let Some(cb) = press.on_change {
                                            cb(next, window, cx);
                                        }
                                    }
                                }
                                window.refresh();
                            }
                        }
                    });
                },
            )
            .absolute()
            .inset_0();
            strip = strip.child(pointer_layer);
        }

        let mut row = div()
            .id(self.id)
            .h(px(32.0))
            .flex()
            .items_center()
            .child(strip);

        if let Some(fh) = focus_handle {
            let on_change_key = on_change.clone();
            row = row
                .track_focus(&fh)
                .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                    let next = match ev.keystroke.key.as_str() {
                        "left" | "down" => rating_next_for_delta(
                            value,
                            -1,
                            initial_set_value,
                            max_rating,
                            is_clear_enabled,
                        ),
                        "right" | "up" => rating_next_for_delta(
                            value,
                            1,
                            initial_set_value,
                            max_rating,
                            is_clear_enabled,
                        ),
                        "home" => {
                            rating_next_for_set(0.0, value, max_rating, is_clear_enabled, false)
                        }
                        "end" => rating_next_for_set(
                            max_rating as f64,
                            value,
                            max_rating,
                            is_clear_enabled,
                            false,
                        ),
                        _ => return,
                    };
                    cx.stop_propagation();
                    if let (Some(next), Some(cb)) = (next, on_change_key.as_ref()) {
                        cb(next, w, cx);
                    }
                });
        }

        if let Some(caption) = self.caption {
            if !caption.is_empty() {
                row = row.child(
                    div()
                        .pl(px(FLUX_RATING_CAPTION_GAP))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(if enabled {
                            colors.text_secondary
                        } else {
                            colors.text_disabled
                        })
                        .child(caption),
                );
            }
        }
        row
    }
}

pub fn rating_control(id: impl Into<ElementId>) -> RatingControl {
    RatingControl::new(id)
}

#[cfg(test)]
mod rating_tests {
    use super::star_scale;
    #[test]
    fn star_scale_tracks_sub_rating_movement() {
        assert_eq!(star_scale(8.0, None), 1.0);
        assert_eq!(star_scale(8.0, Some(8.0)), 1.6);
        assert!(star_scale(8.0, Some(12.0)) < star_scale(8.0, Some(9.0)));
        assert_eq!(star_scale(8.0, Some(32.0)), star_scale(56.0, Some(32.0)));
        assert_eq!(star_scale(8.0, Some(56.0)), 1.0);
    }
    #[test]
    fn rating_coercion_and_clear_semantics_match_fluxent() {
        use super::{rating_coerce, rating_next_for_set, rating_value_at};
        assert_eq!(rating_coerce(-1.0, 5), -1.0);
        assert_eq!(rating_coerce(0.4, 5), 1.0);
        assert_eq!(rating_coerce(3.5, 5), 3.5);
        assert_eq!(rating_coerce(9.0, 5), 5.0);

        // Clicking current rating clears back to -1.0 when clearable.
        assert_eq!(rating_next_for_set(3.0, 3.0, 5, true, true), Some(-1.0));
        // Clicking max rating clears back to -1.0 when from_mouse, but keyboard End keeps max.
        assert_eq!(rating_next_for_set(5.0, 5.0, 5, true, true), Some(-1.0));
        assert_eq!(rating_next_for_set(5.0, 5.0, 5, true, false), Some(5.0));
        // Unset + 0 is a no-op.
        assert_eq!(rating_next_for_set(0.0, -1.0, 5, true, true), None);
        // Non-clearable clamps 0 to 1.
        assert_eq!(rating_next_for_set(0.0, 3.0, 5, false, false), Some(1.0));
        // Hover value mapping along 112px strip (5 * 16 + 4 * 8).
        assert_eq!(rating_value_at(1.0, 112.0, 5, false), 1.0);
        assert_eq!(rating_value_at(60.0, 112.0, 5, false), 3.0);
        assert_eq!(rating_value_at(120.0, 112.0, 5, false), -1.0);
        assert_eq!(rating_value_at(120.0, 112.0, 5, true), 5.0);
    }
}
