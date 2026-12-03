use std::rc::Rc;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Edges, ElementId, FontWeight,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, PathBuilder, RenderOnce, ScrollDelta, ScrollEvent, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px, quad,
};

use crate::controls::primitives::{hairline_px, inner_border_stroke_layer};
use crate::icon::{font_icon, resolve_icon_glyph};
use crate::motion::{
    Easing, FluentAnimator, SCROLL_EDGE_HOVER_PX, SCROLL_WHEEL_DURATION_SECS,
    SCROLLBAR_SMALL_CHANGE, anim_key, chevron, lerpf,
};
use crate::theme::{ActiveFluentTheme, metrics};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// WinUI 3 `Expander` expand direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExpandDirection {
    #[default]
    Down,
    Up,
}

/// WinUI 3 `Expander` with exact 260-frame 60fps Lottie Up/Down Chevron (`flux_animated_chevron.c`)
/// and smooth content reveal animation (`200ms`, `(0.1, 0.9, 0.2, 1.0)`).
#[derive(IntoElement)]
pub struct Expander {
    id: ElementId,
    header: SharedString,
    subtitle: Option<SharedString>,
    icon: Option<SharedString>,
    expanded: bool,
    direction: ExpandDirection,
    content: Option<AnyElement>,
    on_toggle: Option<BoolCallback>,
}

impl Expander {
    pub fn new(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            subtitle: None,
            icon: None,
            expanded: false,
            direction: ExpandDirection::Down,
            content: None,
            on_toggle: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn direction(mut self, direction: ExpandDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.content = Some(el.into_any_element());
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Expander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let next = !self.expanded;
        let on_toggle = self.on_toggle;

        let effective_expanded = match self.direction {
            ExpandDirection::Down => self.expanded,
            ExpandDirection::Up => !self.expanded,
        };
        let chev_frame =
            FluentAnimator::step_up_down_chevron(key, true, effective_expanded, window, cx);
        let body_progress = FluentAnimator::step_scalar(
            key,
            if self.expanded { 1.0 } else { 0.0 },
            0.200,
            Easing::Bezier(0.1, 0.9, 0.2, 1.0),
            window,
            cx,
        );

        let text_primary = colors.text_primary;
        let chev_canvas = canvas(
            |_bounds, _w, _cx| (),
            move |bounds, _, window, _cx| {
                let cx_pt = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                let cy_pt = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                let pts = chevron::up_down_points(chev_frame, cx_pt, cy_pt, 1.25);
                let mut pb = PathBuilder::stroke(px(1.35));
                pb.move_to(point(px(pts[0].0), px(pts[0].1)));
                pb.line_to(point(px(pts[1].0), px(pts[1].1)));
                pb.line_to(point(px(pts[2].0), px(pts[2].1)));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, text_primary);
                }
            },
        )
        .size(px(24.0))
        .flex_shrink_0();

        let hover_bg = colors.subtle_fill_secondary;
        let mut hdr = div()
            .id(ElementId::Name(format!("{id_str}-hdr").into()))
            .w_full()
            .min_h(px(52.0))
            .px(px(16.0))
            .py(px(12.0))
            .bg(colors.card_bg_default)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_hover(move |hovered, window, cx| {
                FluentAnimator::set_hovered(key, *hovered, window, cx);
            })
            .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                FluentAnimator::set_pressed(key, true, window, cx);
            })
            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                FluentAnimator::set_pressed(key, false, window, cx);
            })
            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                FluentAnimator::set_pressed(key, false, window, cx);
            });

        if let Some(cb) = on_toggle {
            hdr = hdr.on_click(move |_, w, cx| cb(next, w, cx));
        }

        let mut left = div().flex().items_center().gap(px(12.0));
        if let Some(icon) = self.icon {
            left = left.child(font_icon(icon).size(16.0).color(colors.text_primary));
        }
        left = left.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(self.header),
                )
                .children(self.subtitle.map(|s| {
                    div()
                        .text_size(px(12.0))
                        .text_color(colors.text_secondary)
                        .child(s)
                })),
        );

        hdr = hdr.child(left).child(chev_canvas);

        let body = if body_progress > 0.01 {
            let dir_sign = match self.direction {
                ExpandDirection::Down => -1.0,
                ExpandDirection::Up => 1.0,
            };
            let shift_y = dir_sign * 14.0 * (1.0 - body_progress);
            self.content.map(|c| {
                div()
                    .w_full()
                    .p(px(16.0))
                    .bg(colors.layer_default)
                    .border_t_1()
                    .border_color(colors.divider_stroke_default)
                    .opacity(body_progress)
                    .child(div().relative().top(px(shift_y)).child(c))
            })
        } else {
            None
        };

        let hairline = hairline_px(window);
        let radius = px(metrics::CARD_CORNER_RADIUS);
        let inner_radius = px((metrics::CARD_CORNER_RADIUS - f32::from(hairline)).max(0.0));

        let mut inner = div()
            .w_full()
            .rounded(inner_radius)
            .overflow_hidden()
            .flex()
            .flex_col();

        match self.direction {
            ExpandDirection::Down => {
                inner = inner.child(hdr).children(body);
            }
            ExpandDirection::Up => {
                inner = inner.children(body).child(hdr);
            }
        }

        div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .p(hairline)
            .overflow_hidden()
            .child(inner)
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ))
    }
}

pub fn expander(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Expander {
    Expander::new(id, header)
}

/// WinUI 3 `SplitView` display mode matching `oxent::SplitViewDisplayMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewDisplayMode {
    #[default]
    Inline,
    Overlay,
    CompactInline,
    CompactOverlay,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewPlacement {
    #[default]
    Left,
    Right,
}

/// WinUI 3 `SplitView` with exact pane animation durations from `flux_split_view.c`:
/// - Inline / Compact: `200ms` open / `100ms` close
/// - Overlay / CompactOverlay: `350ms` open / `120ms` close
#[derive(IntoElement)]
pub struct SplitView {
    id: ElementId,
    pane_open: bool,
    display_mode: SplitViewDisplayMode,
    placement: SplitViewPlacement,
    open_pane_length: f32,
    compact_pane_length: f32,
    height: f32,
    pane: Option<AnyElement>,
    content: Option<AnyElement>,
}

impl SplitView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            pane_open: true,
            display_mode: SplitViewDisplayMode::Inline,
            placement: SplitViewPlacement::Left,
            open_pane_length: 220.0,
            compact_pane_length: 48.0,
            height: 260.0,
            pane: None,
            content: None,
        }
    }

    pub fn pane_open(mut self, open: bool) -> Self {
        self.pane_open = open;
        self
    }

    pub fn display_mode(mut self, mode: SplitViewDisplayMode) -> Self {
        self.display_mode = mode;
        self
    }

    pub fn placement(mut self, placement: SplitViewPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn open_pane_length(mut self, len: f32) -> Self {
        self.open_pane_length = len;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn pane(mut self, pane: impl IntoElement) -> Self {
        self.pane = Some(pane.into_any_element());
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
}

impl RenderOnce for SplitView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let key = anim_key(&self.id);
        let is_overlay = matches!(
            self.display_mode,
            SplitViewDisplayMode::Overlay | SplitViewDisplayMode::CompactOverlay
        );
        let is_compact = matches!(
            self.display_mode,
            SplitViewDisplayMode::CompactInline | SplitViewDisplayMode::CompactOverlay
        );
        let dur = match (is_overlay, self.pane_open) {
            (true, true) => 0.350,
            (true, false) => 0.120,
            (false, true) => 0.200,
            (false, false) => 0.100,
        };
        let anim_t = FluentAnimator::step_scalar(
            key,
            if self.pane_open { 1.0 } else { 0.0 },
            dur,
            Easing::Bezier(0.1, 0.9, 0.2, 1.0),
            window,
            cx,
        );

        let closed_w = if is_compact {
            self.compact_pane_length
        } else {
            0.0
        };
        let pane_w = lerpf(closed_w, self.open_pane_length, anim_t);

        let pane_el = (pane_w > 0.5).then(|| {
            let mut p = div()
                .w(px(pane_w))
                .h_full()
                .bg(colors.layer_alt)
                .border_color(colors.divider_stroke_default)
                .overflow_hidden()
                .flex_shrink_0()
                .children(self.pane);
            p = match self.placement {
                SplitViewPlacement::Left => p.border_r_1(),
                SplitViewPlacement::Right => p.border_l_1(),
            };
            if is_overlay && anim_t > 0.01 {
                p = p.absolute().top_0().bottom_0().shadow_lg();
                p = match self.placement {
                    SplitViewPlacement::Left => p.left_0(),
                    SplitViewPlacement::Right => p.right_0(),
                };
            }
            p
        });

        let content_el = div()
            .flex_1()
            .h_full()
            .p(px(16.0))
            .bg(colors.layer_default)
            .overflow_hidden()
            .children(self.content);

        let hairline = hairline_px(window);
        let radius = px(metrics::CARD_CORNER_RADIUS);
        let inner_radius = px((metrics::CARD_CORNER_RADIUS - f32::from(hairline)).max(0.0));

        let mut inner = div()
            .relative()
            .size_full()
            .rounded(inner_radius)
            .overflow_hidden()
            .flex();

        if is_overlay && anim_t > 0.01 {
            inner = inner.child(content_el).children(pane_el);
        } else {
            match self.placement {
                SplitViewPlacement::Left => {
                    inner = inner.children(pane_el).child(content_el);
                }
                SplitViewPlacement::Right => {
                    inner = inner.child(content_el).children(pane_el);
                }
            }
        }

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(self.height))
            .rounded(radius)
            .p(hairline)
            .overflow_hidden()
            .child(inner)
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(radius),
                Edges::all(true),
            ))
    }
}

pub fn split_view(id: impl Into<ElementId>) -> SplitView {
    SplitView::new(id)
}

/// WinUI 3 `PagerControl` pagination bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagerDisplayMode {
    #[default]
    Auto,
    ButtonPanel,
    ComboBox,
    NumberBox,
}

#[derive(IntoElement)]
pub struct PagerControl {
    id: ElementId,
    number_of_pages: usize,
    selected_page: usize,
    display_mode: PagerDisplayMode,
    on_select: Option<IndexCallback>,
}

impl PagerControl {
    pub fn new(id: impl Into<ElementId>, number_of_pages: usize, selected_page: usize) -> Self {
        let total = number_of_pages.max(1);
        Self {
            id: id.into(),
            number_of_pages: total,
            selected_page: selected_page.min(total - 1),
            display_mode: PagerDisplayMode::Auto,
            on_select: None,
        }
    }

    pub fn display_mode(mut self, mode: PagerDisplayMode) -> Self {
        self.display_mode = mode;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PagerControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let total = self.number_of_pages;
        let cur = self.selected_page;
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let text_disabled = colors.text_disabled;
        let on_accent = colors.text_on_accent_primary;
        let on_select = self.on_select;

        let nav_btn = |suffix: &str, glyph: &str, enabled: bool, target: usize| {
            let cb = on_select.clone();
            let mut b = div()
                .id(ElementId::Name(format!("{id_str}-{suffix}").into()))
                .size(px(30.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .child(font_icon(glyph).size(11.0).color(if enabled {
                    text_primary
                } else {
                    text_disabled
                }));
            if enabled {
                b = b.cursor_pointer().hover(move |s| s.bg(hover_bg));
                if let Some(cb) = cb {
                    b = b.on_click(move |_, w, cx| cb(target, w, cx));
                }
            }
            b
        };

        let mut row = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(nav_btn("first", "Previous", cur > 0, 0))
            .child(nav_btn(
                "prev",
                "ChevronLeft",
                cur > 0,
                cur.saturating_sub(1),
            ));

        match self.display_mode {
            PagerDisplayMode::Auto | PagerDisplayMode::ButtonPanel => {
                let start = cur.saturating_sub(2);
                let end = (start + 5).min(total);
                for p in start..end {
                    let is_cur = p == cur;
                    let cb = on_select.clone();
                    let mut btn = div()
                        .id(ElementId::Name(format!("{id_str}-p-{p}").into()))
                        .min_w(px(30.0))
                        .h(px(30.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .bg(if is_cur {
                            accent
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if is_cur { on_accent } else { text_primary })
                        .child(format!("{}", p + 1));
                    if !is_cur {
                        btn = btn.hover(move |s| s.bg(hover_bg));
                    }
                    if let Some(cb) = cb {
                        btn = btn.on_click(move |_, w, cx| cb(p, w, cx));
                    }
                    row = row.child(btn);
                }
            }
            PagerDisplayMode::ComboBox | PagerDisplayMode::NumberBox => {
                row = row.child(
                    div()
                        .px(px(10.0))
                        .h(px(30.0))
                        .rounded(px(4.0))
                        .bg(colors.ctrl_fill_default)
                        .border_1()
                        .border_color(colors.ctrl_stroke_default)
                        .flex()
                        .items_center()
                        .text_size(px(13.0))
                        .text_color(text_primary)
                        .child(format!("Page {} / {}", cur + 1, total)),
                );
            }
        }

        row.child(nav_btn(
            "next",
            "ChevronRight",
            cur + 1 < total,
            (cur + 1).min(total - 1),
        ))
        .child(nav_btn("last", "Next", cur + 1 < total, total - 1))
    }
}

pub fn pager_control(
    id: impl Into<ElementId>,
    number_of_pages: usize,
    selected_page: usize,
) -> PagerControl {
    PagerControl::new(id, number_of_pages, selected_page)
}

/// WinUI 3 `ScrollBar` ported from `vendor/fluxent`:
/// - Slim indicator on first show; standard bar (arrows, track, thick thumb) only while
///   hovered, dragged, or an arrow is held
/// - Exponentially damped thumb/track expansion (`1 - exp(-dt * 16.0)`, `flux_scroll.c:56,270`)
/// - Scroll activity fades the slim indicator (`0.6s` hold + `0.4s` fade) without widening it
/// - Smooth `160ms` cubic ease-out (`1 - (1 - t)^3`) arrow/page stepping (`flux_scroll_viewer.c:35-58`)
/// - Exact relative-offset thumb dragging (`flux_input_scroll.c:192-214`, `flux_scroll_bar.c:121-143`)
#[derive(IntoElement)]
pub struct ScrollBar {
    id: ElementId,
    horizontal: bool,
    overlay: bool,
    value: f32,
    viewport_ratio: f32,
    length: f32,
    scroll_key: Option<u64>,
    scroll_handle: Option<ScrollHandle>,
    content_len: f32,
    viewport_len: f32,
    on_change: Option<Rc<dyn Fn(f32, &mut Window, &mut App)>>,
}

impl ScrollBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            horizontal: true,
            overlay: false,
            value: 0.0,
            viewport_ratio: 0.3,
            length: 260.0,
            scroll_key: None,
            scroll_handle: None,
            content_len: 0.0,
            viewport_len: 0.0,
            on_change: None,
        }
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    pub fn overlay(mut self, overlay: bool) -> Self {
        self.overlay = overlay;
        self
    }

    /// Share a `SmoothScrollState` key with an owning `ScrollViewer` or popup container so
    /// wheel activity, edge-hover expansion, and smooth stepping stay synchronized.
    pub fn scroll_key(mut self, key: u64) -> Self {
        self.scroll_key = Some(key);
        self
    }

    /// Bind this `ScrollBar` directly to a GPUI `ScrollHandle` for real-time smooth wheel sync,
    /// smooth arrow/page stepping, and relative-offset pointer drag scrolling.
    pub fn scroll_handle(
        mut self,
        handle: ScrollHandle,
        content_len: f32,
        viewport_len: f32,
    ) -> Self {
        self.scroll_handle = Some(handle);
        self.content_len = content_len;
        self.viewport_len = viewport_len;
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value.clamp(0.0, 1.0);
        self
    }

    pub fn viewport_ratio(mut self, ratio: f32) -> Self {
        self.viewport_ratio = ratio.clamp(0.1, 0.9);
        self
    }

    pub fn length(mut self, length: f32) -> Self {
        self.length = length;
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ScrollBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Exact constants from `flux_scroll_geom.h` & `flux_scroll.c`
        const BAR_SIZE: f32 = 12.0; // FLUX_SCROLLBAR_FULL_SIZE
        const MINI_SIZE: f32 = 2.0; // FLUX_SCROLLBAR_MINI_SIZE
        const OVERLAY_THUMB_MAX: f32 = 8.0; // flux_scroll.c:156
        const THUMB_THIN: f32 = 8.0; // FLUX_SCROLLBAR_THUMB_THIN
        const THUMB_OFFSET: f32 = 2.0; // FLUX_SCROLLBAR_THUMB_OFFSET
        const THUMB_STROKE: f32 = 6.0; // FLUX_SCROLLBAR_THUMB_STROKE
        const BTN_SIZE: f32 = 12.0; // FLUX_SCROLLBAR_BUTTON_SIZE
        const MIN_THUMB: f32 = 30.0; // FLUX_SCROLLBAR_MIN_THUMB
        const SMALL_CHANGE_PX: f32 = SCROLLBAR_SMALL_CHANGE; // 48.0

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let horizontal = self.horizontal;

        let (dec_glyph, inc_glyph) = if horizontal {
            (
                resolve_icon_glyph("CaretSolidLeft"),
                resolve_icon_glyph("CaretSolidRight"),
            )
        } else {
            (
                resolve_icon_glyph("CaretSolidUp"),
                resolve_icon_glyph("CaretSolidDown"),
            )
        };

        if let Some(scroll_handle) = self.scroll_handle {
            let skey = self.scroll_key.unwrap_or(key);
            if self.scroll_key.is_none() {
                FluentAnimator::bind_scroll_handle(skey, scroll_handle.clone(), cx);
            }
            let expanded = FluentAnimator::step_scroll(skey, window, cx);
            let (is_dragging, _, _) =
                FluentAnimator::scroll_drag_state(skey, cx).unwrap_or((false, 0.0, 0.0));
            let is_hovered = FluentAnimator::global(cx)
                .scrolls
                .get(&skey)
                .map(|s| s.bar_hovered)
                .unwrap_or(false);

            // Overlay scrollbars use `expanded * 0.35` (`flux_scroll.c:180`),
            // standalone mouse scrollbars use `expanded` (`flux_scroll.c:352`).
            let track_alpha = if self.overlay {
                if expanded > 0.05 {
                    expanded * 0.35
                } else {
                    0.0
                }
            } else if expanded > 0.005 {
                expanded
            } else {
                0.0
            };
            let track_bg = if track_alpha > 0.0 {
                colors.subtle_fill_secondary.opacity(track_alpha)
            } else {
                gpui::transparent_black()
            };

            let arrow_color = colors.text_secondary.opacity(expanded);
            let arrow_hover_bg = colors.subtle_fill_secondary.opacity(expanded);
            let thumb_w = lerpf(MINI_SIZE, OVERLAY_THUMB_MAX, expanded);
            let activity = FluentAnimator::scroll_activity(skey, cx);
            // Activity brightens the slim thumb. Only `expanded` (hover / drag) widens it.
            let thumb_alpha = if is_dragging || is_hovered {
                1.0
            } else {
                0.45 + 0.55 * activity.max(expanded)
            };
            let btn_along = BTN_SIZE * expanded.clamp(0.0, 1.0);
            let (btn_w, btn_h) = if horizontal {
                (btn_along, BTN_SIZE)
            } else {
                (BTN_SIZE, btn_along)
            };
            let thumb_color = if is_dragging {
                colors.text_tertiary
            } else if is_hovered && expanded > 0.5 {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default.opacity(thumb_alpha)
            };

            let hint_content = self.content_len;
            let hint_viewport = self.viewport_len;
            let sh_paint = scroll_handle.clone();
            let sh_down = scroll_handle.clone();
            let sh_move = scroll_handle.clone();

            let resolve_metrics = move |sh: &ScrollHandle| -> (f32, f32, f32) {
                let b = sh.bounds();
                let raw_max = if horizontal {
                    f32::from(sh.max_offset().x)
                } else {
                    f32::from(sh.max_offset().y)
                }
                .max(0.0);
                let live_vp = if horizontal {
                    f32::from(b.size.width)
                } else {
                    f32::from(b.size.height)
                };
                let vp = if live_vp > 1.0 {
                    live_vp
                } else {
                    hint_viewport.max(1.0)
                };
                let max_off = if raw_max > 0.5 {
                    raw_max
                } else {
                    (hint_content - vp).max(0.0)
                };
                let content = vp + max_off;
                (max_off, vp, content)
            };

            // Determine visibility from live ScrollHandle metrics
            let (live_max, _, _) = resolve_metrics(&scroll_handle);
            let has_overflow = live_max > 0.5;

            let mut dec = div()
                .id(ElementId::Name(format!("{id_str}-dec").into()))
                .w(px(btn_w))
                .h(px(btn_h))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .cursor_pointer()
                .hover(move |s| s.bg(arrow_hover_bg))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    cx.stop_propagation();
                    FluentAnimator::scroll_set_button_pressed(skey, true, false, w, cx);
                    if horizontal {
                        FluentAnimator::scroll_wheel(
                            skey,
                            -SMALL_CHANGE_PX,
                            0.0,
                            true,
                            true,
                            false,
                            w,
                            cx,
                        );
                    } else {
                        FluentAnimator::scroll_wheel(
                            skey,
                            0.0,
                            -SMALL_CHANGE_PX,
                            true,
                            false,
                            true,
                            w,
                            cx,
                        );
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                });
            if btn_along >= 1.0 {
                dec = dec.child(font_icon(dec_glyph).size(8.0).color(arrow_color));
            }

            let mut inc = div()
                .id(ElementId::Name(format!("{id_str}-inc").into()))
                .w(px(btn_w))
                .h(px(btn_h))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .cursor_pointer()
                .hover(move |s| s.bg(arrow_hover_bg))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    cx.stop_propagation();
                    FluentAnimator::scroll_set_button_pressed(skey, false, true, w, cx);
                    if horizontal {
                        FluentAnimator::scroll_wheel(
                            skey,
                            SMALL_CHANGE_PX,
                            0.0,
                            true,
                            true,
                            false,
                            w,
                            cx,
                        );
                    } else {
                        FluentAnimator::scroll_wheel(
                            skey,
                            0.0,
                            SMALL_CHANGE_PX,
                            true,
                            false,
                            true,
                            w,
                            cx,
                        );
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::scroll_set_button_pressed(skey, false, false, w, cx);
                });
            if btn_along >= 1.0 {
                inc = inc.child(font_icon(inc_glyph).size(8.0).color(arrow_color));
            }

            let track_key = anim_key(&ElementId::Name(format!("{id_str}-track").into()));
            let track = div()
                .id(ElementId::Name(format!("{id_str}-track").into()))
                .relative()
                .flex_1()
                .size_full()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    let (max_off, vp, content) = resolve_metrics(&sh_down);
                    if max_off <= 0.5 {
                        return;
                    }
                    if let Some(b) = FluentAnimator::anchor_bounds(track_key, cx) {
                        let (local, track_len) = if horizontal {
                            (
                                f32::from(ev.position.x - b.origin.x),
                                f32::from(b.size.width),
                            )
                        } else {
                            (
                                f32::from(ev.position.y - b.origin.y),
                                f32::from(b.size.height),
                            )
                        };
                        let track_len = track_len.max(1.0);
                        let thumb_len = (track_len * (vp / content)).clamp(MIN_THUMB, track_len);
                        let travel = (track_len - thumb_len).max(0.5);
                        let cur = if horizontal {
                            (-f32::from(sh_down.offset().x)).clamp(0.0, max_off)
                        } else {
                            (-f32::from(sh_down.offset().y)).clamp(0.0, max_off)
                        };
                        let thumb_start = (cur / max_off) * travel;
                        let thumb_end = thumb_start + thumb_len;

                        if local >= thumb_start && local <= thumb_end {
                            // Hit thumb -> start relative-offset drag (`flux_input_scroll.c:410`)
                            FluentAnimator::scroll_set_dragging(skey, true, local, cur, w, cx);
                        } else {
                            // Hit track outside thumb -> smooth page jump (`flux_input_scroll.c:477`)
                            let delta = if local < thumb_start { -vp } else { vp };
                            if horizontal {
                                FluentAnimator::scroll_wheel(
                                    skey, delta, 0.0, true, true, false, w, cx,
                                );
                            } else {
                                FluentAnimator::scroll_wheel(
                                    skey, 0.0, delta, true, false, true, w, cx,
                                );
                            }
                        }
                    }
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, w, cx| {
                    let (dragging, origin, start_scroll) =
                        FluentAnimator::scroll_drag_state(skey, cx).unwrap_or((false, 0.0, 0.0));
                    if dragging && ev.pressed_button == Some(MouseButton::Left) {
                        let (max_off, vp, content) = resolve_metrics(&sh_move);
                        if max_off <= 0.5 {
                            return;
                        }
                        if let Some(b) = FluentAnimator::anchor_bounds(track_key, cx) {
                            let (local, track_len) = if horizontal {
                                (
                                    f32::from(ev.position.x - b.origin.x),
                                    f32::from(b.size.width),
                                )
                            } else {
                                (
                                    f32::from(ev.position.y - b.origin.y),
                                    f32::from(b.size.height),
                                )
                            };
                            let track_len = track_len.max(1.0);
                            let thumb_len =
                                (track_len * (vp / content)).clamp(MIN_THUMB, track_len);
                            let travel = (track_len - thumb_len).max(0.5);
                            let target = (start_scroll + ((local - origin) / travel) * max_off)
                                .clamp(0.0, max_off);
                            if horizontal {
                                FluentAnimator::scroll_set_immediate(
                                    skey,
                                    Some(target),
                                    None,
                                    w,
                                    cx,
                                );
                            } else {
                                FluentAnimator::scroll_set_immediate(
                                    skey,
                                    None,
                                    Some(target),
                                    w,
                                    cx,
                                );
                            }
                        }
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::scroll_set_dragging(skey, false, 0.0, 0.0, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::scroll_set_dragging(skey, false, 0.0, 0.0, w, cx);
                })
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            FluentAnimator::set_anchor_bounds(track_key, bounds, cx);
                        },
                        move |bounds, _, window, _| {
                            let (max_off, vp, content) = resolve_metrics(&sh_paint);
                            if max_off <= 0.5 {
                                return;
                            }
                            let cur = if horizontal {
                                (-f32::from(sh_paint.offset().x)).clamp(0.0, max_off)
                            } else {
                                (-f32::from(sh_paint.offset().y)).clamp(0.0, max_off)
                            };
                            let ratio = (cur / max_off).clamp(0.0, 1.0);
                            let mut transparent_border = thumb_color;
                            transparent_border.a = 0.0;

                            // Mini padding shrinks thumb length slightly when collapsed (`flux_scroll.c:132`)
                            let mini_pad = 4.0 * (1.0 - expanded);

                            let thumb_bounds = if horizontal {
                                let track_w = f32::from(bounds.size.width);
                                if track_w <= 1.0 {
                                    return;
                                }
                                let base_len = (track_w * (vp / content)).clamp(MIN_THUMB, track_w);
                                let base_x =
                                    f32::from(bounds.origin.x) + ratio * (track_w - base_len);
                                let x0 = base_x + mini_pad;
                                let w = (base_len - 2.0 * mini_pad).max(4.0);
                                let bottom_y =
                                    f32::from(bounds.origin.y + bounds.size.height) - thumb_w - 1.0;
                                let center_y = f32::from(bounds.origin.y)
                                    + (f32::from(bounds.size.height) - thumb_w) * 0.5;
                                let y0 = lerpf(bottom_y, center_y, expanded);
                                Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + w), px(y0 + thumb_w)),
                                )
                            } else {
                                let track_h = f32::from(bounds.size.height);
                                if track_h <= 1.0 {
                                    return;
                                }
                                let base_len = (track_h * (vp / content)).clamp(MIN_THUMB, track_h);
                                let base_y =
                                    f32::from(bounds.origin.y) + ratio * (track_h - base_len);
                                let y0 = base_y + mini_pad;
                                let h = (base_len - 2.0 * mini_pad).max(4.0);
                                let right_x =
                                    f32::from(bounds.origin.x + bounds.size.width) - thumb_w - 1.0;
                                let center_x = f32::from(bounds.origin.x)
                                    + (f32::from(bounds.size.width) - thumb_w) * 0.5;
                                let x0 = lerpf(right_x, center_x, expanded);
                                Bounds::from_corners(
                                    point(px(x0), px(y0)),
                                    point(px(x0 + thumb_w), px(y0 + h)),
                                )
                            };

                            window.paint_quad(quad(
                                thumb_bounds,
                                Corners::all(px(thumb_w * 0.5)),
                                thumb_color,
                                Edges::default(),
                                transparent_border,
                                BorderStyle::Solid,
                            ));
                        },
                    )
                    .size_full(),
                );

            let mut bar = div()
                .id(self.id)
                .rounded(px(6.0))
                .bg(if has_overflow {
                    track_bg
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .on_hover(move |h, w, cx| FluentAnimator::scroll_set_bar_hovered(skey, *h, w, cx));

            if horizontal {
                bar = bar.h(px(BAR_SIZE));
                if self.overlay {
                    bar = bar.absolute().left_0().right_0().bottom_0();
                } else {
                    bar = bar.w(px(self.length));
                }
            } else {
                bar = bar.w(px(BAR_SIZE)).flex_col();
                if self.overlay {
                    bar = bar.absolute().top_0().bottom_0().right_0();
                } else {
                    bar = bar.h(px(self.length));
                }
            }

            if !has_overflow {
                return bar;
            }
            return bar.child(dec).child(track).child(inc);
        }

        // Controlled value mode — exact port of `flux_scroll.c:261-361` & `flux_scroll_bar.c`
        let is_hovered = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| c.hovered)
            .unwrap_or(false);
        let is_pressed = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| c.pressed)
            .unwrap_or(false);
        let expanded = FluentAnimator::step_exp_expansion(
            key,
            if is_hovered || is_pressed { 1.0 } else { 0.0 },
            window,
            cx,
        );

        // Track fill fades in on hover/drag (`flux_scroll.c:351`)
        let track_bg = if expanded > 0.005 {
            colors.subtle_fill_secondary.opacity(expanded)
        } else {
            gpui::transparent_black()
        };
        let arrow_color = colors.ctrl_strong_fill_default.opacity(expanded);
        let arrow_hover_bg = colors.subtle_fill_secondary.opacity(expanded);

        // Exact `scroll_bar_thumb_box` + `scroll_bar_inset` geometry (`flux_scroll.c:278-295, 341-348`)
        let box_size = THUMB_THIN + (BAR_SIZE - THUMB_THIN) * expanded;
        let box_offset = (BAR_SIZE - box_size) * 0.5 + THUMB_OFFSET * (1.0 - expanded);
        let thumb_visual_w = (box_size - THUMB_STROKE).max(MINI_SIZE);
        let thumb_cross_pos = box_offset + THUMB_STROKE * 0.5;
        let thumb_color = if is_pressed {
            colors.text_tertiary
        } else if is_hovered {
            colors.text_secondary
        } else {
            colors.ctrl_strong_fill_default
        };

        // Direct drag tracks pointer immediately; button/page clicks ease smoothly over 160ms OutCubic
        let smooth_val = if is_pressed {
            FluentAnimator::step_scalar(key, self.value, 0.0, Easing::Linear, window, cx)
        } else {
            FluentAnimator::step_scalar(
                key,
                self.value,
                SCROLL_WHEEL_DURATION_SECS,
                Easing::OutCubic,
                window,
                cx,
            )
        };
        let btn_along = BTN_SIZE * expanded.clamp(0.0, 1.0);
        let (btn_w, btn_h) = if horizontal {
            (btn_along, BTN_SIZE)
        } else {
            (BTN_SIZE, btn_along)
        };
        let track_len = (self.length - 2.0 * btn_along).max(40.0);
        let thumb_len = (track_len * self.viewport_ratio).clamp(MIN_THUMB, track_len);
        let travel = (track_len - thumb_len).max(0.0);
        let offset = smooth_val * travel;
        let step_dec = (self.value - 0.1).clamp(0.0, 1.0);
        let step_inc = (self.value + 0.1).clamp(0.0, 1.0);
        let cur_value = self.value;
        let cb_dec = self.on_change.clone();
        let cb_inc = self.on_change.clone();
        let cb_down = self.on_change.clone();
        let cb_move = self.on_change;
        let track_key = anim_key(&ElementId::Name(format!("{id_str}-ctrack").into()));

        let mut dec = div()
            .id(ElementId::Name(format!("{id_str}-dec").into()))
            .w(px(btn_w))
            .h(px(btn_h))
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .rounded(px(3.0))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .cursor_pointer()
            .hover(move |s| s.bg(arrow_hover_bg));
        if btn_along >= 1.0 {
            dec = dec.child(font_icon(dec_glyph).size(8.0).color(arrow_color));
        }
        if let Some(cb) = cb_dec {
            dec = dec.on_click(move |_, w, cx| cb(step_dec, w, cx));
        }

        let mut inc = div()
            .id(ElementId::Name(format!("{id_str}-inc").into()))
            .w(px(btn_w))
            .h(px(btn_h))
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .rounded(px(3.0))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .cursor_pointer()
            .hover(move |s| s.bg(arrow_hover_bg));
        if btn_along >= 1.0 {
            inc = inc.child(font_icon(inc_glyph).size(8.0).color(arrow_color));
        }
        if let Some(cb) = cb_inc {
            inc = inc.on_click(move |_, w, cx| cb(step_inc, w, cx));
        }

        let mut track = div()
            .id(ElementId::Name(format!("{id_str}-ctrack").into()))
            .relative()
            .flex_1()
            .size_full()
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, _, cx| {
                        FluentAnimator::set_anchor_bounds(track_key, bounds, cx);
                    },
                    move |bounds, _, window, _| {
                        let mut transparent_border = thumb_color;
                        transparent_border.a = 0.0;
                        let thumb_bounds = if horizontal {
                            let x0 = f32::from(bounds.origin.x) + offset;
                            let y0 = f32::from(bounds.origin.y) + thumb_cross_pos;
                            Bounds::from_corners(
                                point(px(x0), px(y0)),
                                point(px(x0 + thumb_len), px(y0 + thumb_visual_w)),
                            )
                        } else {
                            let y0 = f32::from(bounds.origin.y) + offset;
                            let x0 = f32::from(bounds.origin.x) + thumb_cross_pos;
                            Bounds::from_corners(
                                point(px(x0), px(y0)),
                                point(px(x0 + thumb_visual_w), px(y0 + thumb_len)),
                            )
                        };
                        window.paint_quad(quad(
                            thumb_bounds,
                            Corners::all(px((thumb_visual_w * 0.5).min(3.0))),
                            thumb_color,
                            Edges::default(),
                            transparent_border,
                            BorderStyle::Solid,
                        ));
                    },
                )
                .size_full(),
            );

        if let Some(cb) = cb_down {
            track = track
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, w, cx| {
                    if let Some(b) = FluentAnimator::anchor_bounds(track_key, cx) {
                        let (local, len) = if horizontal {
                            (
                                f32::from(ev.position.x - b.origin.x),
                                f32::from(b.size.width),
                            )
                        } else {
                            (
                                f32::from(ev.position.y - b.origin.y),
                                f32::from(b.size.height),
                            )
                        };
                        let tr = (len - thumb_len).max(1.0);
                        let thumb_start = cur_value * tr;
                        let thumb_end = thumb_start + thumb_len;
                        if local >= thumb_start && local <= thumb_end {
                            FluentAnimator::set_pressed(key, true, w, cx);
                            FluentAnimator::set_control_drag(key, local, cur_value, cx);
                        } else {
                            let page = 0.2f32;
                            let next = if local < thumb_start {
                                (cur_value - page).clamp(0.0, 1.0)
                            } else {
                                (cur_value + page).clamp(0.0, 1.0)
                            };
                            cb(next, w, cx);
                        }
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                });
            if let Some(cb_m) = cb_move {
                track = track.on_mouse_move(move |ev: &MouseMoveEvent, w, cx| {
                    let pressed = FluentAnimator::global(cx)
                        .controls
                        .get(&key)
                        .map(|c| c.pressed)
                        .unwrap_or(false);
                    if pressed && ev.pressed_button == Some(MouseButton::Left) {
                        if let Some(b) = FluentAnimator::anchor_bounds(track_key, cx) {
                            let (local, len) = if horizontal {
                                (
                                    f32::from(ev.position.x - b.origin.x),
                                    f32::from(b.size.width),
                                )
                            } else {
                                (
                                    f32::from(ev.position.y - b.origin.y),
                                    f32::from(b.size.height),
                                )
                            };
                            let tr = (len - thumb_len).max(1.0);
                            let (origin, start_val) = FluentAnimator::control_drag(key, cx);
                            let next = (start_val + (local - origin) / tr).clamp(0.0, 1.0);
                            cb_m(next, w, cx);
                        }
                    }
                });
            }
        }

        let bar = if horizontal {
            div()
                .id(self.id)
                .w(px(self.length))
                .h(px(BAR_SIZE))
                .flex()
                .items_center()
        } else {
            div()
                .id(self.id)
                .w(px(BAR_SIZE))
                .h(px(self.length))
                .flex()
                .flex_col()
                .items_center()
        };

        bar.rounded(px(6.0))
            .bg(track_bg)
            .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
            .child(dec)
            .child(track)
            .child(inc)
    }
}

pub fn scroll_bar(id: impl Into<ElementId>) -> ScrollBar {
    ScrollBar::new(id)
}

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
        ScrollDelta::Lines(pt) => {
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

        // Advance smooth wheel interpolation & expansion damping on every frame
        let _ = FluentAnimator::step_scroll(skey, window, cx);

        let allow_x = self.horizontal;
        let allow_y = self.vertical;

        let mut content_wrap =
            div()
                .w_full()
                .min_h_full()
                .on_scroll(move |ev: &ScrollEvent, window, cx| {
                    let (dx, dy, smooth) = scroll_event_delta(ev, allow_x, allow_y);
                    if FluentAnimator::scroll_wheel(
                        skey, dx, dy, smooth, allow_x, allow_y, window, cx,
                    ) {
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
