use std::cell::Cell;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Div, Edges, FocusHandle, Font, FontFeatures,
    FontStyle, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, TextRun, Window, canvas,
    div, point, px, quad,
};

use crate::motion::FluentAnimator;
use crate::theme::{ActiveFluentTheme, metrics};
use crate::typography::UI_FONT_FAMILY;

/// Capture an active drag beyond the initial hit target without bypassing
/// popup hit testing. Both release paths and deactivation end the gesture.
pub(super) fn capture_drag<T: Copy + 'static>(
    root: Stateful<Div>,
    drag: gpui::Entity<Cell<Option<T>>>,
    cursor: gpui::CursorStyle,
    w: &Window,
    cx: &App,
    moved: impl Fn(T, gpui::Point<Pixels>, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    if !w.is_window_active() {
        drag.read(cx).set(None);
    }
    let release = drag.clone();
    let outside = drag.clone();
    let root = root
        .on_mouse_up(MouseButton::Left, move |_, w, cx| {
            if release.read(cx).take().is_some() {
                w.refresh();
            }
        })
        .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
            if outside.read(cx).take().is_some() {
                w.refresh();
            }
        });
    if drag.read(cx).get().is_none() {
        return root;
    }
    let size = w.viewport_size();
    let overlay = div()
        .w(size.width)
        .h(size.height)
        .occlude()
        .cursor(cursor)
        .on_mouse_move(move |ev, w, cx| {
            if !ev.dragging() {
                drag.read(cx).set(None);
                w.refresh();
                return;
            }
            if let Some(start) = drag.read(cx).get() {
                moved(start, ev.position, w, cx);
                cx.stop_propagation();
            }
        });
    root.child(gpui::deferred(
        gpui::anchored()
            .position(point(px(0.), px(0.)))
            .child(overlay),
    ))
}

/// Read `(hovered, pressed)` pointer flags tracked by `FluentAnimator::set_hovered`/`set_pressed`.
#[inline]
pub(crate) fn control_hover_press(key: u64, cx: &App) -> (bool, bool) {
    FluentAnimator::global(cx)
        .controls
        .get(&key)
        .map(|st| (st.hovered, st.pressed))
        .unwrap_or((false, false))
}

struct ClickFocus {
    handle: FocusHandle,
    was_focused: Cell<bool>,
    keyboard_focus: Cell<bool>,
}

/// A focusable click target. GPUI already synthesizes `on_click` for Space/Enter
/// on the focused element, so nested actions do not need a second key handler.
pub(crate) fn click_target(
    el: Stateful<Div>,
    key: u64,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    click_target_with_focus(el, key, None, window, cx)
}

pub(crate) fn click_target_with_focus(
    el: Stateful<Div>,
    key: u64,
    focus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    focus_target(el, key, focus, window, cx)
        .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
            FluentAnimator::set_pressed(key, true, w, cx)
        })
        .on_mouse_up(MouseButton::Left, move |_, w, cx| {
            FluentAnimator::set_pressed(key, false, w, cx)
        })
        .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
            FluentAnimator::set_pressed(key, false, w, cx)
        })
}

pub(crate) fn focus_target(
    mut el: Stateful<Div>,
    key: u64,
    handle: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let state = window.use_keyed_state(key, cx, |_, cx| ClickFocus {
        handle: handle.unwrap_or_else(|| cx.focus_handle().tab_stop(true)),
        was_focused: Cell::new(false),
        keyboard_focus: Cell::new(false),
    });
    let focus = state.read(cx);
    let focused = focus.handle.is_focused(window);
    let changed = focus.was_focused.replace(focused) != focused;
    if changed {
        focus
            .keyboard_focus
            .set(focused && window.last_input_was_keyboard());
    }
    if focused && focus.keyboard_focus.get() && window.last_input_was_keyboard() {
        let c = &cx.fluent_theme().colors;
        el = el.relative().child(focus_ring_overlay(
            metrics::CORNER_RADIUS,
            0.0,
            c.focus_stroke_outer,
            c.focus_stroke_inner,
        ));
        if changed {
            el = el.child(
                canvas(
                    |bounds, window, _| window.request_autoscroll(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
    }
    let down = state.clone();
    let up = state.clone();
    el.track_focus(&focus.handle)
        .capture_any_mouse_down(move |_, _, cx| down.read(cx).keyboard_focus.set(false))
        .capture_any_mouse_up(move |_, _, cx| up.read(cx).keyboard_focus.set(false))
        .on_key_down(move |ev, w, cx| {
            let focus = state.read(cx);
            if focus.handle.is_focused(w)
                && matches!(
                    ev.keystroke.key.as_str(),
                    "space"
                        | "enter"
                        | "left"
                        | "right"
                        | "up"
                        | "down"
                        | "home"
                        | "end"
                        | "pageup"
                        | "pagedown"
                )
                && !focus.keyboard_focus.replace(true)
            {
                w.refresh();
            }
        })
}

/// Measure exact single-line text width in logical pixels using GPUI's text system.
pub(crate) fn measure_text_w(
    window: &Window,
    text: &str,
    font_size: f32,
    weight: FontWeight,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let font = Font {
        family: SharedString::from(UI_FONT_FAMILY),
        features: FontFeatures::default(),
        fallbacks: None,
        weight,
        style: FontStyle::Normal,
    };
    let run = TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(font_size),
        &[run],
        None,
    );
    f32::from(shaped.width())
}

/// Keyboard-only WinUI 3 double-ring focus visual (`2px` outer + `1px` inner),
/// outset by `outset + 3px` outside the element bounds so inward GPUI borders
/// sit strictly outside the control chrome and never cover 3px selection pills.
pub(crate) fn focus_ring_overlay(radius: f32, outset: f32, outer: Hsla, inner: Hsla) -> AnyElement {
    let pad = outset + 3.0;
    let outer_r = (radius + pad).max(0.0);
    let inner_r = (outer_r - 2.0).max(0.0);
    div()
        .absolute()
        .top(px(-pad))
        .left(px(-pad))
        .right(px(-pad))
        .bottom(px(-pad))
        .child(
            canvas(
                |_bounds: Bounds<Pixels>, _w, _cx| (),
                move |bounds, _, window, _cx| {
                    let transparent = gpui::transparent_black();
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(outer_r)),
                        transparent,
                        Edges::all(px(2.0)),
                        outer,
                        BorderStyle::Solid,
                    ));
                    let inner_bounds = Bounds::from_corners(
                        point(bounds.origin.x + px(2.0), bounds.origin.y + px(2.0)),
                        point(
                            bounds.origin.x + bounds.size.width - px(2.0),
                            bounds.origin.y + bounds.size.height - px(2.0),
                        ),
                    );
                    if f32::from(inner_bounds.size.width) > 2.0
                        && f32::from(inner_bounds.size.height) > 2.0
                    {
                        window.paint_quad(quad(
                            inner_bounds,
                            Corners::all(px(inner_r)),
                            transparent,
                            Edges::all(px(1.0)),
                            inner,
                            BorderStyle::Solid,
                        ));
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Paint the exact 260-frame 60fps Lottie Up/Down chevron (`flux_animated_chevron.c`).
pub(crate) fn up_down_chevron_canvas(
    frame: f32,
    color: Hsla,
    width: f32,
    height: f32,
) -> AnyElement {
    div()
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(crate::controls::animated_icon::up_down_icon(
            frame, color, 12.0,
        ))
        .into_any_element()
}

/// Disable the entire templated subtree, including nested button activations.
/// A pointer shield alone still admits Enter/Space and child input handlers.
pub(crate) fn disabled_scope(
    el: Stateful<Div>,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    if focus.contains_focused(window, cx) {
        window.blur(cx);
    }
    el.relative()
        .track_focus(&focus.clone().tab_stop(false))
        .capture_key_down(|_, _, cx| cx.stop_propagation())
        .capture_key_up(|_, _, cx| cx.stop_propagation())
        .child(div().absolute().inset_0().occlude())
}

/// A smoke layer underneath an anchored popup. Keep it a separate deferred
/// surface so no child of the popup inherits the smoke's transparency.
pub(crate) fn light_dismiss_overlay(window: &Window, priority: usize) -> AnyElement {
    let size = window.viewport_size();
    gpui::deferred(
        gpui::anchored().position(point(px(0.), px(0.))).child(
            div()
                .w(size.width)
                .h(size.height)
                .bg(crate::rgba_bytes(0, 0, 0, 60))
                .occlude(),
        ),
    )
    .with_priority(priority)
    .into_any_element()
}
