use crate::controls::callbacks::UiEvent;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, DispatchPhase, ElementId, FocusHandle, FontWeight, HitboxBehavior, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, px,
};

use crate::icon::{icon_optical_size, resolve_icon};
use crate::motion::anim_key;
use crate::theme::ActiveFluentTheme;

const FLUX_RATING_CAPTION_GAP: f32 = 12.0;

// A press belongs to one mounted control in one window. Never keep the old
// model or its callback in a process-wide drag record.
struct RatingPointer {
    focus: FocusHandle,
    hovered: Cell<Option<(f64, f32)>>,
    pressed: Cell<bool>,
}
impl RatingPointer {
    fn reset(&self) {
        self.pressed.set(false);
        self.hovered.set(None);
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

/// One rating item renderer is used for filled, placeholder, hover and
/// disabled states. The control clips partial coverage to a fractional star.
#[derive(Clone, Copy, Debug)]
pub struct RatingItemInfo {
    pub index: usize,
    pub size: f32,
    pub filled: bool,
    pub placeholder: bool,
    pub hovered: bool,
    pub enabled: bool,
    pub color: gpui::Hsla,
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
    template: Option<Rc<dyn Fn(RatingItemInfo) -> gpui::AnyElement>>,
    set_glyph: SharedString,
    unset_glyph: SharedString,
    on_change: Option<UiEvent<f64>>,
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
            clearable: true,
            template: None,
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

    pub fn item_info<E: IntoElement>(mut self, f: impl Fn(RatingItemInfo) -> E + 'static) -> Self {
        self.template = Some(Rc::new(move |info| f(info).into_any_element()));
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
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
        let pointer = window
            .use_keyed_state(("rating", key), cx, |_, cx| {
                Rc::new(RatingPointer {
                    focus: cx.focus_handle().tab_stop(true),
                    hovered: Cell::new(None),
                    pressed: Cell::new(false),
                })
            })
            .read(cx)
            .clone();
        if !enabled || read_only {
            pointer.reset();
        }
        let preview = pointer.hovered.get();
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
        let focus_handle = (enabled && !read_only).then(|| pointer.focus.clone());
        let mut stars_row = div()
            .flex()
            .items_center()
            .gap(px(gap))
            .w(px(strip_w))
            .h(px(32.0));

        for i in 0..max_rating {
            let center = star_size * 0.5 + i as f32 * (star_size + gap);
            let ink = icon_optical_size(star_size * star_scale(center, focal));
            let glyph = |filled| {
                if let Some(f) = &self.template {
                    f(RatingItemInfo {
                        index: i as usize,
                        size: star_size,
                        filled,
                        placeholder: !has_value && !hovering,
                        hovered: hovering,
                        enabled,
                        color: if filled { fill_color } else { unselected_color },
                    })
                } else if filled {
                    set_glyph.clone().into_any_element()
                } else {
                    unset_glyph.clone().into_any_element()
                }
            };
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
                        .child(glyph(false)),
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
                            .child(glyph(true)),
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
                                    .child(glyph(true)),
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
            let pointer_layer = canvas(
                |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hit, w, _| {
                    let at = move |point: gpui::Point<gpui::Pixels>, dragging| {
                        let x = f32::from(point.x - bounds.left());
                        (rating_value_at(x, strip_w, max_rating, dragging), x)
                    };
                    w.on_mouse_event({
                        let hit = hit.clone();
                        let pointer = pointer.clone();
                        move |event: &MouseMoveEvent, phase, w, _| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            if !hit.is_hovered(w) {
                                let old = pointer.hovered.take();
                                pointer.reset();
                                if old.is_some() {
                                    w.refresh()
                                }
                                return;
                            }
                            let value = at(event.position, pointer.pressed.get());
                            if pointer.hovered.replace(Some(value)) != Some(value) {
                                w.refresh()
                            }
                        }
                    });
                    w.on_mouse_event({
                        let hit = hit.clone();
                        let pointer = pointer.clone();
                        move |event: &MouseDownEvent, phase, w, cx| {
                            if phase != DispatchPhase::Bubble
                                || event.button != MouseButton::Left
                                || !hit.is_hovered(w)
                            {
                                return;
                            }
                            w.focus(&pointer.focus, cx);
                            pointer.hovered.set(Some(at(event.position, true)));
                            pointer.pressed.set(true);
                            cx.stop_propagation();
                            w.refresh();
                        }
                    });
                    w.on_mouse_event(move |event: &MouseUpEvent, phase, w, cx| {
                        if event.button != MouseButton::Left || !pointer.pressed.get() {
                            return;
                        }
                        if !hit.is_hovered(w) {
                            pointer.reset();
                            w.refresh();
                            return;
                        }
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        pointer.pressed.set(false);
                        let (v, _) = at(event.position, true);
                        if let Some(next) =
                            rating_next_for_set(v, value, max_rating, is_clear_enabled, true)
                            && next != value
                            && let Some(cb) = &on_change_ptr
                        {
                            cb(next, w, cx);
                        }
                        w.refresh();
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

        row = row
            .role(gpui::Role::Slider)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(max_rating as f64)
            .aria_numeric_value(value.max(0.))
            .aria_numeric_value_step(1.);
        if let Some(fh) = focus_handle {
            let on_change_key = on_change.clone();
            row = crate::controls::interaction::focus_target(row, key, Some(fh), window, cx)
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
                    if let (Some(next), Some(cb)) = (next, on_change_key.as_ref())
                        && next != value
                    {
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
