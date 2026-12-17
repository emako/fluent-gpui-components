use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, MouseMoveEvent, ParentElement,
    RenderOnce, ScrollDelta, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::motion::{FluentAnimator, SCROLL_EDGE_HOVER_PX, SCROLLBAR_SMALL_CHANGE, anim_key};

use crate::controls::scroll_bar::scroll_bar;

/// WinUI 3 `ScrollViewer` ported 1:1 from `vendor/fluxent`:
/// - `160ms` cubic ease-out (`1 - (1 - t)^3`) smooth wheel scrolling with mid-flight retargeting
///   (`flux_scroll_viewer.c:35-58`, `flux_input_scroll.c:615-652`)
/// - Immediate 1:1 tracking for precision touchpad pixel deltas (`ScrollDelta::Pixels`)
/// - Nested scroll chaining when a child reaches its scroll bounds
/// - Auto-hiding Fluent overlay scrollbars: first show is the slim indicator; the standard
///   bar opens on edge-hover (`24px`) or drag. Scroll activity holds the slim thumb for `0.6s`
///   then fades it over `0.4s` (`flux_scroll.c:18-25`) without widening it. Width eases with
///   `1 - exp(-dt * 16.0)`.
#[derive(IntoElement)]
pub struct ScrollViewer {
    id: ElementId,
    vertical: bool,
    horizontal: bool,
    fill: bool,
    flex_1: bool,
    height: Option<f32>,
    max_height: Option<f32>,
    pad_x: f32,
    pad_y: f32,
    scroll_handle: Option<ScrollHandle>,
    child: Option<AnyElement>,
}

impl ScrollViewer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            vertical: true,
            horizontal: false,
            fill: true,
            flex_1: false,
            height: None,
            max_height: None,
            pad_x: 0.0,
            pad_y: 0.0,
            scroll_handle: None,
            child: None,
        }
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Stretch inside a flex column (`flex_1().min_h_0().w_full()`).
    pub fn flex_1(mut self) -> Self {
        self.flex_1 = true;
        self.fill = false;
        self
    }

    pub fn h(mut self, height: f32) -> Self {
        self.height = Some(height);
        self.fill = false;
        self
    }

    pub fn max_h(mut self, max_height: f32) -> Self {
        self.max_height = Some(max_height);
        self.fill = false;
        self
    }

    pub fn p(mut self, pad: f32) -> Self {
        self.pad_x = pad;
        self.pad_y = pad;
        self
    }

    pub fn px(mut self, pad_x: f32) -> Self {
        self.pad_x = pad_x;
        self
    }

    pub fn py(mut self, pad_y: f32) -> Self {
        self.pad_y = pad_y;
        self
    }

    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Self {
        self.scroll_handle = Some(handle);
        self
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.child = Some(el.into_any_element());
        self
    }
}

/// Convert a GPUI `ScrollEvent` into `(dx, dy, smooth)` matching `flux_input.c:982-984`.
pub fn scroll_event_delta(ev: &ScrollEvent, allow_x: bool, allow_y: bool) -> (f32, f32, bool) {
    match ev.delta {
        ScrollDelta::Lines(pt) | ScrollDelta::Pages(pt) => {
            // Windows wheel typically reports 3.0 lines/detent -> 3 * 16 = 48px == FLUX_SCROLLBAR_SMALL_CHANGE
            let px_per_line = SCROLLBAR_SMALL_CHANGE / 3.0;
            let mut dx = -pt.x * px_per_line;
            let mut dy = -pt.y * px_per_line;
            if allow_x && !allow_y && dx == 0.0 {
                dx = dy;
                dy = 0.0;
            }
            (dx, dy, true)
        }
        ScrollDelta::Pixels(pt) => {
            let mut dx = -f32::from(pt.x);
            let mut dy = -f32::from(pt.y);
            if allow_x && !allow_y && dx == 0.0 {
                dx = dy;
                dy = 0.0;
            }
            (dx, dy, false)
        }
    }
}

impl RenderOnce for ScrollViewer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id_str = self.id.to_string();
        let skey = anim_key(&self.id);
        let handle = if let Some(h) = self.scroll_handle {
            FluentAnimator::bind_scroll_handle(skey, h.clone(), cx);
            h
        } else {
            FluentAnimator::scroll_handle(skey, cx)
        };

        let _ = FluentAnimator::step_scroll(skey, window, cx);

        let allow_x = self.horizontal;
        let allow_y = self.vertical;

        let focus_scroll = handle.clone();
        let mut content_wrap = div()
            .on_children_prepainted(move |children, window, cx| {
                let Some(target) = window.take_autoscroll() else {
                    return;
                };
                if !allow_y || !children.iter().any(|b| b.contains(&target.center())) {
                    window.request_autoscroll(target);
                    return;
                }
                let viewport = focus_scroll.bounds();
                let above = target.top() - viewport.top() - px(4.0);
                let below = target.bottom() - viewport.bottom() + px(4.0);
                let delta = if above < px(0.0) {
                    above
                } else {
                    below.max(px(0.0))
                };
                if delta != px(0.0) {
                    let y = f32::from(delta - focus_scroll.offset().y);
                    FluentAnimator::scroll_set_immediate(skey, None, Some(y), window, cx);
                    // The current frame already laid out its children at the old offset.
                    window.request_animation_frame();
                }
            })
            .w_full()
            .min_h_full()
            .on_scroll(move |ev: &ScrollEvent, window, cx| {
                let (dx, dy, smooth) = scroll_event_delta(ev, allow_x, allow_y);
                if FluentAnimator::scroll_wheel(skey, dx, dy, smooth, allow_x, allow_y, window, cx)
                {
                    cx.stop_propagation();
                }
            });

        if self.pad_x > 0.0 {
            content_wrap = content_wrap.px(px(self.pad_x));
        }
        if self.pad_y > 0.0 {
            content_wrap = content_wrap.py(px(self.pad_y));
        }
        if let Some(child) = self.child {
            content_wrap = content_wrap.child(child);
        }

        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-vp").into()))
            .track_scroll(&handle)
            .child(content_wrap);

        if allow_x && allow_y {
            viewport = viewport.overflow_scroll();
        } else if allow_y {
            viewport = viewport.overflow_y_scroll();
        } else if allow_x {
            viewport = viewport.overflow_x_scroll();
        }

        if let Some(h) = self.height {
            viewport = viewport.w_full().h(px(h));
        } else if let Some(mh) = self.max_height {
            viewport = viewport.w_full().max_h(px(mh));
        } else {
            viewport = viewport.size_full();
        }

        let sh_edge = handle.clone();
        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                let b = sh_edge.bounds();
                let mut edge = 0.0f32;
                if allow_y && f32::from(b.size.width) > 1.0 {
                    let dist = f32::from(b.right() - ev.position.x);
                    if dist >= 0.0 && dist < SCROLL_EDGE_HOVER_PX {
                        edge = edge.max(1.0 - dist / SCROLL_EDGE_HOVER_PX);
                    }
                }
                if allow_x && f32::from(b.size.height) > 1.0 {
                    let dist = f32::from(b.bottom() - ev.position.y);
                    if dist >= 0.0 && dist < SCROLL_EDGE_HOVER_PX {
                        edge = edge.max(1.0 - dist / SCROLL_EDGE_HOVER_PX);
                    }
                }
                FluentAnimator::scroll_set_edge_hover(skey, edge, window, cx);
            })
            .on_hover(move |hovered, window, cx| {
                if !hovered {
                    FluentAnimator::scroll_set_edge_hover(skey, 0.0, window, cx);
                }
            })
            .child(viewport);

        if self.flex_1 {
            root = root.flex_1().min_h_0().w_full();
        } else if let Some(h) = self.height {
            root = root.w_full().h(px(h));
        } else if let Some(mh) = self.max_height {
            root = root.w_full().max_h(px(mh));
        } else if self.fill {
            root = root.size_full();
        } else {
            root = root.w_full();
        }

        if allow_y {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-vbar").into()))
                    .horizontal(false)
                    .overlay(true)
                    .scroll_key(skey)
                    .scroll_handle(handle.clone(), 0.0, 0.0),
            );
        }
        if allow_x {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-hbar").into()))
                    .horizontal(true)
                    .overlay(true)
                    .scroll_key(skey)
                    .scroll_handle(handle, 0.0, 0.0),
            );
        }

        root
    }
}

pub fn scroll_viewer(id: impl Into<ElementId>) -> ScrollViewer {
    ScrollViewer::new(id)
}
