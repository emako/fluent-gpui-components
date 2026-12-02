use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseUpEvent, ParentElement, PathBuilder, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
};

use crate::icon::font_icon;
use crate::motion::{Easing, FluentAnimator, anim_key, chevron, lerpf};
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

        let mut container = div()
            .id(self.id)
            .w_full()
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .border_1()
            .border_color(colors.card_stroke_default)
            .overflow_hidden()
            .flex()
            .flex_col();

        match self.direction {
            ExpandDirection::Down => {
                container = container.child(hdr).children(body);
            }
            ExpandDirection::Up => {
                container = container.children(body).child(hdr);
            }
        }
        container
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

        let mut root = div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(self.height))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .border_1()
            .border_color(colors.card_stroke_default)
            .overflow_hidden()
            .flex();

        if is_overlay && anim_t > 0.01 {
            root = root.child(content_el).children(pane_el);
        } else {
            match self.placement {
                SplitViewPlacement::Left => {
                    root = root.children(pane_el).child(content_el);
                }
                SplitViewPlacement::Right => {
                    root = root.child(content_el).children(pane_el);
                }
            }
        }
        root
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
            .child(nav_btn("prev", "ChevronLeft", cur > 0, cur.saturating_sub(1)));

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

/// WinUI 3 `ScrollBar` with smooth animated thumb expansion on hover & value slide.
#[derive(IntoElement)]
pub struct ScrollBar {
    id: ElementId,
    horizontal: bool,
    value: f32,
    viewport_ratio: f32,
    length: f32,
    on_change: Option<Rc<dyn Fn(f32, &mut Window, &mut App)>>,
}

impl ScrollBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            horizontal: true,
            value: 0.0,
            viewport_ratio: 0.3,
            length: 260.0,
            on_change: None,
        }
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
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
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let st = FluentAnimator::step_control_states(key, true, false, false, window, cx);
        let smooth_val = FluentAnimator::step_scalar(
            key,
            self.value,
            0.167,
            Easing::OutQuad,
            window,
            cx,
        );
        let track_len = (self.length - 40.0).max(40.0);
        let thumb_len = (track_len * self.viewport_ratio).max(24.0);
        let travel = (track_len - thumb_len).max(0.0);
        let offset = smooth_val * travel;
        let thick = lerpf(3.0, 6.0, st.hover);
        let step_dec = (self.value - 0.1).clamp(0.0, 1.0);
        let step_inc = (self.value + 0.1).clamp(0.0, 1.0);
        let cb_dec = self.on_change.clone();
        let cb_inc = self.on_change;
        let hover_bg = colors.subtle_fill_secondary;
        let thumb_color = colors.ctrl_strong_fill_default;

        if self.horizontal {
            let mut dec = div()
                .id(ElementId::Name(format!("{id_str}-l").into()))
                .size(px(18.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(font_icon("ChevronLeft").size(9.0).color(colors.text_secondary));
            if let Some(cb) = cb_dec {
                dec = dec.on_click(move |_, w, cx| cb(step_dec, w, cx));
            }
            let mut inc = div()
                .id(ElementId::Name(format!("{id_str}-r").into()))
                .size(px(18.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(font_icon("ChevronRight").size(9.0).color(colors.text_secondary));
            if let Some(cb) = cb_inc {
                inc = inc.on_click(move |_, w, cx| cb(step_inc, w, cx));
            }
            div()
                .id(self.id)
                .w(px(self.length))
                .h(px(20.0))
                .px(px(2.0))
                .rounded_full()
                .bg(colors.ctrl_alt_fill_secondary.opacity(0.4 + 0.6 * st.hover))
                .flex()
                .items_center()
                .gap(px(2.0))
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .child(dec)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h(px(6.0))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .absolute()
                                .left(px(offset))
                                .w(px(thumb_len))
                                .h(px(thick))
                                .rounded_full()
                                .bg(thumb_color),
                        ),
                )
                .child(inc)
        } else {
            let mut dec = div()
                .id(ElementId::Name(format!("{id_str}-u").into()))
                .size(px(18.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(font_icon("ChevronUp").size(9.0).color(colors.text_secondary));
            if let Some(cb) = cb_dec {
                dec = dec.on_click(move |_, w, cx| cb(step_dec, w, cx));
            }
            let mut inc = div()
                .id(ElementId::Name(format!("{id_str}-d").into()))
                .size(px(18.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(font_icon("ChevronDown").size(9.0).color(colors.text_secondary));
            if let Some(cb) = cb_inc {
                inc = inc.on_click(move |_, w, cx| cb(step_inc, w, cx));
            }
            div()
                .id(self.id)
                .w(px(20.0))
                .h(px(self.length))
                .py(px(2.0))
                .rounded_full()
                .bg(colors.ctrl_alt_fill_secondary.opacity(0.4 + 0.6 * st.hover))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .child(dec)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .w(px(6.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .absolute()
                                .top(px(offset))
                                .w(px(thick))
                                .h(px(thumb_len))
                                .rounded_full()
                                .bg(thumb_color),
                        ),
                )
                .child(inc)
        }
    }
}

pub fn scroll_bar(id: impl Into<ElementId>) -> ScrollBar {
    ScrollBar::new(id)
}
