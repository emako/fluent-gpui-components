mod annotated;
pub use annotated::*;
mod content;
mod presenter;
pub use content::*;
pub use presenter::*;
mod anchor;
mod zoom;
pub use anchor::ScrollAnchorCandidate;
use anchor::{Anchors, ChooseAnchor};
use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    ScrollDelta, ScrollEvent, ScrollHandle, ScrollSource, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use std::{cell::Cell, rc::Rc};
use zoom::{Pivot, ZoomChild};

use crate::motion::{FluentAnimator, SCROLL_ACTIVITY_HOLD_SECS, SCROLLBAR_SMALL_CHANGE, anim_key};

use crate::controls::scroll_bar::{ScrollBarIndicatorMode, scroll_bar};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBarVisibility {
    Disabled,
    Hidden,
    #[default]
    Auto,
    Visible,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollMode {
    Disabled,
    #[default]
    Enabled,
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnapPointsAlignment {
    #[default]
    Near,
    Center,
    Far,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnapPointsType {
    None,
    Optional,
    OptionalSingle,
    #[default]
    Mandatory,
    MandatorySingle,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoomMode {
    #[default]
    Disabled,
    Enabled,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollViewState {
    pub horizontal_offset: f32,
    pub vertical_offset: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub extent_width: f32,
    pub extent_height: f32,
    pub zoom_factor: f32,
    pub is_intermediate: bool,
    pub computed_horizontal_scroll_bar_visibility: bool,
    pub computed_vertical_scroll_bar_visibility: bool,
}
impl ScrollViewState {
    pub fn scrollable_width(self) -> f32 {
        (self.extent_width - self.viewport_width).max(0.)
    }
    pub fn scrollable_height(self) -> f32 {
        (self.extent_height - self.viewport_height).max(0.)
    }
}
#[derive(Clone, Copy, Default)]
struct Request {
    x: Option<f32>,
    y: Option<f32>,
    zoom: Option<f32>,
}

/// The handle stores positive logical offsets. GPUI's negative offset convention
/// stays inside the view. Pending requests are applied after layout has real bounds.
#[derive(Clone, Default)]
pub struct ScrollViewerHandle {
    anchors: Anchors,
    input_indicator: Rc<Cell<ScrollBarIndicatorMode>>,
    manipulating: Rc<Cell<bool>>,
    input_revision: Rc<Cell<u64>>,
    completing: Rc<Cell<bool>>,
    zoom_target: Rc<Cell<Option<f32>>>,
    pivot: Rc<Cell<Option<Pivot>>>,
    view: Rc<Cell<ScrollViewState>>,
    request: Rc<Cell<Option<Request>>>,
}
impl ScrollViewerHandle {
    // WinUI keeps a visible mouse indicator until it has finished hiding.
    // Check before applying the delta, which restarts the activity clock.
    fn input_mode(&self, touch: bool, key: u64, cx: &App) -> ScrollBarIndicatorMode {
        use ScrollBarIndicatorMode::{Mouse, Touch};
        if !touch {
            return Mouse;
        }
        let animator = FluentAnimator::global(cx);
        if self.input_indicator.get() == Mouse
            && animator.scrolls.get(&key).is_some_and(|s| {
                s.dragging
                    || s.dec_pressed
                    || s.inc_pressed
                    || s.indicator_opacity(
                        animator.now(),
                        SCROLL_ACTIVITY_HOLD_SECS,
                        animator.animations_enabled(),
                    )
                    .0 > 0.
            })
        {
            return Mouse;
        }
        Touch
    }

    pub fn anchor_candidate(
        &self,
        key: impl Into<gpui::SharedString>,
        element: impl IntoElement,
    ) -> AnyElement {
        self.anchors.marker(key.into(), element)
    }
    pub fn current_anchor(&self) -> Option<gpui::SharedString> {
        self.anchors.current()
    }
    pub fn scroll_to_horizontal_offset(&self, x: f32, w: &mut Window) {
        self.change_view(Some(x), None, None, w)
    }
    pub fn scroll_to_vertical_offset(&self, y: f32, w: &mut Window) {
        self.change_view(None, Some(y), None, w)
    }
    pub fn view(&self) -> ScrollViewState {
        self.view.get()
    }
    fn take_control(&self) {
        self.input_revision
            .set(self.input_revision.get().wrapping_add(1));
    }
    pub fn change_view(&self, x: Option<f32>, y: Option<f32>, zoom: Option<f32>, w: &mut Window) {
        let x = x.filter(|v| v.is_finite());
        let y = y.filter(|v| v.is_finite());
        let zoom = zoom.filter(|v| v.is_finite() && *v > 0.);
        if x.is_none() && y.is_none() && zoom.is_none() {
            return;
        }
        self.take_control();
        self.pivot.set(None);
        let old = self.request.get().unwrap_or_default();
        self.request.set(Some(Request {
            x: x.or(old.x),
            y: y.or(old.y),
            zoom: zoom.or(old.zoom),
        }));
        w.refresh()
    }
    pub fn scroll_to(&self, x: f32, y: f32, w: &mut Window) {
        self.change_view(Some(x), Some(y), None, w);
    }
    pub fn zoom_to(&self, zoom: f32, w: &mut Window) {
        self.change_view(None, None, Some(zoom), w);
    }
    pub fn invalidate_scroll_info(&self, w: &mut Window) {
        w.refresh();
    }
}

#[derive(Clone, Default)]
struct Snap {
    interval: Option<f32>,
    points: Vec<f32>,
    align: SnapPointsAlignment,
    kind: SnapPointsType,
}
impl Snap {
    fn empty(&self) -> bool {
        self.points.is_empty() && self.interval.is_none()
    }
    fn fit(&self, value: f32, viewport: f32, limit: f32) -> f32 {
        let offset = match self.align {
            SnapPointsAlignment::Near => 0.,
            SnapPointsAlignment::Center => viewport / 2.,
            SnapPointsAlignment::Far => viewport,
        };
        let value = value.clamp(0., limit);
        if self.kind == SnapPointsType::None {
            return value;
        }
        if let Some(pitch) = self.interval {
            let nearest = (((value + offset) / pitch).round() * pitch - offset).clamp(0., limit);
            return if limit - value < (nearest - value).abs() {
                limit
            } else {
                nearest
            };
        }
        let closest = self
            .points
            .iter()
            .filter(|n| n.is_finite())
            .map(|n| (n - offset).clamp(0., limit))
            .min_by(|a, b| ((a - value).abs()).total_cmp(&(b - value).abs()))
            .unwrap_or(value);
        let optional = matches!(
            self.kind,
            SnapPointsType::Optional | SnapPointsType::OptionalSingle
        );
        if optional
            && (closest - value).abs()
                > if viewport == 0. {
                    0.05
                } else {
                    (viewport * 0.1).clamp(4., 32.)
                }
        {
            value
        } else {
            closest
        }
    }

    fn step(&self, old: f32, delta: f32, viewport: f32, limit: f32) -> f32 {
        if self.empty() || self.kind == SnapPointsType::None || delta == 0. {
            return (old + delta).clamp(0., limit);
        }
        if let Some(pitch) = self.interval {
            let nearest = self.fit(old + delta, viewport, limit);
            if (nearest - old) * delta > 0. {
                return nearest;
            }
            return ((if delta > 0. {
                (old / pitch).floor() + 1.
            } else {
                (old / pitch).ceil() - 1.
            }) * pitch)
                .clamp(0., limit);
        }
        let single = matches!(
            self.kind,
            SnapPointsType::OptionalSingle | SnapPointsType::MandatorySingle
        );
        let align = match self.align {
            SnapPointsAlignment::Near => 0.,
            SnapPointsAlignment::Center => 0.5,
            SnapPointsAlignment::Far => 1.,
        };
        let adjacent = self
            .points
            .iter()
            .filter(|p| p.is_finite())
            .map(|p| (p - viewport * align).clamp(0., limit))
            .filter(|p| (*p - old) * delta > 0. && (*p - old).abs() > 0.0001)
            .min_by(|a, b| (a - old).abs().total_cmp(&(b - old).abs()));
        let desired = if single && let Some(next) = adjacent {
            (old + delta).clamp(old.min(next), old.max(next))
        } else {
            old + delta
        };
        let closest = self.fit(desired, viewport, limit);
        if (closest - old) * delta > 0.
            || matches!(
                self.kind,
                SnapPointsType::Optional | SnapPointsType::OptionalSingle
            )
        {
            closest
        } else {
            adjacent.unwrap_or(old)
        }
    }
}

type Manipulation = Rc<dyn Fn(&mut Window, &mut App)>;
type ViewCallback = Rc<dyn Fn(ScrollViewState, &mut Window, &mut App)>;

/// WinUI 3 `ScrollViewer`.
/// - `160ms` cubic ease-out (`1 - (1 - t)^3`) smooth wheel scrolling with mid-flight retargeting
///
/// - Immediate 1:1 tracking for precision touchpad pixel deltas (`ScrollDelta::Pixels`)
/// - Nested scroll chaining when a child reaches its scroll bounds
/// - Overlay bars follow the system auto-hide preference. Pointer movement
///   reveals the slim thumb. Only dwelling on the 12 DIP strip expands it.
#[derive(IntoElement)]
pub struct ScrollViewer {
    control: Option<ScrollViewerHandle>,
    bars: [ScrollBarVisibility; 2],
    auto_hide_bars: Option<bool>,
    indicator_mode: Option<ScrollBarIndicatorMode>,
    snap: [Snap; 2],
    zoom_snap: Snap,
    zoom_mode: Option<ZoomMode>,
    zoom_chain: bool,
    zoom_inertia: bool,
    ratios: [Option<f32>; 2],
    anchor_request: Option<ChooseAnchor>,
    started: Option<Manipulation>,
    completed: Option<Manipulation>,
    zoom_range: (f32, f32),
    zoom_content: Option<Box<dyn FnOnce(f32) -> AnyElement>>,
    changing: Option<ViewCallback>,
    changed: Option<ViewCallback>,
    chain: [bool; 2],
    rails: [bool; 2],
    inertia: bool,
    focus_scroll: bool,
    render_outside: bool,
    reduce_viewport: bool,
    defer_thumb: bool,
    top: Option<AnyElement>,
    left: Option<AnyElement>,
    corner: Option<AnyElement>,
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

/// Hosts a ScrollViewer with WinUI ItemsRepeaterScrollHost anchor ratios.
/// Existing candidates and the current anchor stay on the viewer's handle.
#[derive(IntoElement)]
pub struct ItemsRepeaterScrollHost(ScrollViewer);
pub fn items_repeater_scroll_host(viewer: ScrollViewer) -> ItemsRepeaterScrollHost {
    ItemsRepeaterScrollHost(viewer)
}
impl ItemsRepeaterScrollHost {
    pub fn handle(self, h: ScrollViewerHandle) -> Self {
        Self(self.0.handle(h))
    }
    pub fn horizontal_anchor_ratio(self, ratio: f32) -> Self {
        Self(self.0.horizontal_anchor_ratio(ratio))
    }
    pub fn vertical_anchor_ratio(self, ratio: f32) -> Self {
        Self(self.0.vertical_anchor_ratio(ratio))
    }
    pub fn current_anchor(&self) -> Option<gpui::SharedString> {
        self.0.control.as_ref()?.current_anchor()
    }
    pub fn scroll_viewer(&self) -> &ScrollViewer {
        &self.0
    }
}
impl RenderOnce for ItemsRepeaterScrollHost {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

impl ScrollViewer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            vertical: true,
            control: None,
            bars: [ScrollBarVisibility::Auto; 2],
            auto_hide_bars: None,
            indicator_mode: None,
            snap: Default::default(),
            zoom_snap: Default::default(),
            zoom_mode: None,
            zoom_chain: true,
            zoom_inertia: false,
            ratios: [None, None],
            anchor_request: None,
            started: None,
            completed: None,
            zoom_range: (0.1, 10.),
            zoom_content: None,
            changing: None,
            changed: None,
            chain: [true; 2],
            rails: [false; 2],
            inertia: true,
            focus_scroll: true,
            render_outside: false,
            reduce_viewport: false,
            defer_thumb: false,
            top: None,
            left: None,
            corner: None,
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

    pub fn handle(mut self, handle: ScrollViewerHandle) -> Self {
        self.control = Some(handle);
        self
    }
    /// Override Windows' automatic scrollbar hiding for this viewport only.
    /// The per-axis visibility policies still decide which bars participate.
    pub fn auto_hide_scroll_bars(mut self, enabled: bool) -> Self {
        self.auto_hide_bars = Some(enabled);
        self
    }
    /// Override the indicator on both axes without changing scrollability.
    /// By default touch pans show a passive position indicator, while mouse
    /// and trackpad input or disabling auto-hide favor interactive scroll bars.
    pub fn indicator_mode(mut self, mode: ScrollBarIndicatorMode) -> Self {
        self.indicator_mode = Some(mode);
        self
    }
    pub fn horizontal_scroll_bar_visibility(mut self, value: ScrollBarVisibility) -> Self {
        self.bars[0] = value;
        self
    }
    pub fn vertical_scroll_bar_visibility(mut self, value: ScrollBarVisibility) -> Self {
        self.bars[1] = value;
        self
    }
    pub fn horizontal_scroll_mode(self, mode: ScrollMode) -> Self {
        self.horizontal(mode != ScrollMode::Disabled)
    }
    pub fn vertical_scroll_mode(self, mode: ScrollMode) -> Self {
        self.vertical(mode != ScrollMode::Disabled)
    }
    pub fn horizontal_snap_points(mut self, points: impl IntoIterator<Item = f32>) -> Self {
        self.snap[0].points = points.into_iter().collect();
        self
    }
    /// Constant-space snapping for fixed-pitch virtualizing panels.
    pub(super) fn regular_snap(mut self, sideways: bool, pitch: f32) -> Self {
        self.snap[usize::from(!sideways)].interval = Some(pitch.max(1.));
        self
    }
    pub fn vertical_snap_points(mut self, points: impl IntoIterator<Item = f32>) -> Self {
        self.snap[1].points = points.into_iter().collect();
        self
    }
    pub fn horizontal_snap_points_alignment(mut self, a: SnapPointsAlignment) -> Self {
        self.snap[0].align = a;
        self
    }
    pub fn vertical_snap_points_alignment(mut self, a: SnapPointsAlignment) -> Self {
        self.snap[1].align = a;
        self
    }
    pub fn horizontal_snap_points_type(mut self, kind: SnapPointsType) -> Self {
        self.snap[0].kind = kind;
        self
    }
    pub fn vertical_snap_points_type(mut self, kind: SnapPointsType) -> Self {
        self.snap[1].kind = kind;
        self
    }
    pub fn zoom_snap_points_type(mut self, kind: SnapPointsType) -> Self {
        self.zoom_snap.kind = kind;
        self
    }
    pub fn horizontal_anchor_ratio(mut self, v: f32) -> Self {
        self.ratios[0] = v.is_finite().then_some(v.clamp(0., 1.));
        self
    }
    pub fn vertical_anchor_ratio(mut self, v: f32) -> Self {
        self.ratios[1] = v.is_finite().then_some(v.clamp(0., 1.));
        self
    }
    pub fn on_anchor_requested(
        mut self,
        f: impl Fn(&[ScrollAnchorCandidate]) -> Option<gpui::SharedString> + 'static,
    ) -> Self {
        self.anchor_request = Some(Rc::new(f));
        self
    }
    /// Enable Ctrl+wheel and pinch. Zoom gestures default to off for ordinary
    /// children and on for zoom_content. Programmatic change_view works in both modes.
    pub fn zoom_mode(mut self, mode: ZoomMode) -> Self {
        self.zoom_mode = Some(mode);
        self
    }
    pub fn zoom_chaining_enabled(mut self, v: bool) -> Self {
        self.zoom_chain = v;
        self
    }
    pub fn zoom_inertia_enabled(mut self, v: bool) -> Self {
        self.zoom_inertia = v;
        self
    }
    pub fn on_direct_manipulation_started(
        mut self,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.started = Some(Rc::new(f));
        self
    }
    pub fn on_direct_manipulation_completed(
        mut self,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.completed = Some(Rc::new(f));
        self
    }
    pub fn horizontal_scroll_chaining(mut self, enabled: bool) -> Self {
        self.chain[0] = enabled;
        self
    }
    pub fn vertical_scroll_chaining(mut self, enabled: bool) -> Self {
        self.chain[1] = enabled;
        self
    }
    pub fn horizontal_rail_enabled(mut self, enabled: bool) -> Self {
        self.rails[0] = enabled;
        self
    }
    pub fn vertical_rail_enabled(mut self, enabled: bool) -> Self {
        self.rails[1] = enabled;
        self
    }
    pub fn scroll_inertia_enabled(mut self, enabled: bool) -> Self {
        self.inertia = enabled;
        self
    }
    pub fn deferred_scrolling_enabled(mut self, enabled: bool) -> Self {
        self.defer_thumb = enabled;
        self
    }
    pub fn bring_into_view_on_focus_change(mut self, enabled: bool) -> Self {
        self.focus_scroll = enabled;
        self
    }
    pub fn reduce_viewport_for_core_input_view_occlusions(mut self, enabled: bool) -> Self {
        self.reduce_viewport = enabled;
        self
    }
    pub fn can_content_render_outside_bounds(mut self, enabled: bool) -> Self {
        self.render_outside = enabled;
        self
    }
    pub fn top_header(mut self, el: impl IntoElement) -> Self {
        self.top = Some(el.into_any_element());
        self
    }
    pub fn left_header(mut self, el: impl IntoElement) -> Self {
        self.left = Some(el.into_any_element());
        self
    }
    pub fn top_left_header(mut self, el: impl IntoElement) -> Self {
        self.corner = Some(el.into_any_element());
        self
    }
    pub fn zoom_range(mut self, min: f32, max: f32) -> Self {
        let min = if min.is_finite() { min.max(0.01) } else { 0.1 };
        self.zoom_range = (
            min,
            if max.is_finite() {
                max.max(min)
            } else {
                10f32.max(min)
            },
        );
        self
    }
    pub fn zoom_snap_points(mut self, points: impl IntoIterator<Item = f32>) -> Self {
        self.zoom_snap.points = points.into_iter().filter(|v| *v > 0.).collect();
        self
    }
    /// Rebuild at the requested scale so layout, hit testing, and text all
    /// agree. No window-wide DPI changes or post-paint bitmap scaling.
    pub fn zoom_content<E: IntoElement>(mut self, render: impl FnOnce(f32) -> E + 'static) -> Self {
        self.zoom_content = Some(Box::new(move |z| render(z).into_any_element()));
        self
    }
    pub fn on_view_changing(
        mut self,
        f: impl Fn(ScrollViewState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changing = Some(Rc::new(f));
        self
    }
    pub fn on_view_changed(
        mut self,
        f: impl Fn(ScrollViewState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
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

    /// Children expressed in rem units and their hitboxes scale locally.
    /// For absolute-pixel dimensions use zoom_content to rebuild them.
    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.child = Some(el.into_any_element());
        self
    }
}

/// Convert a GPUI `ScrollEvent` into `(dx, dy, smooth)`.
pub fn scroll_event_delta(ev: &ScrollEvent, allow_x: bool, allow_y: bool) -> (f32, f32, bool) {
    match ev.delta {
        ScrollDelta::Lines(pt) => {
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

        let allow_x = self.horizontal && self.bars[0] != ScrollBarVisibility::Disabled;
        let allow_y = self.vertical && self.bars[1] != ScrollBarVisibility::Disabled;
        let control = self.control.unwrap_or_else(|| {
            window
                .use_keyed_state(("scroll-info", skey), cx, |_, _| {
                    ScrollViewerHandle::default()
                })
                .read(cx)
                .clone()
        });
        let zoomable = self.zoom_content.is_some() || self.child.is_some();
        let input_zoom = zoomable
            && self.zoom_mode.map_or(self.zoom_content.is_some(), |mode| {
                mode == ZoomMode::Enabled
            });
        let requested = control
            .request
            .get()
            .and_then(|r| r.zoom)
            .or(control.zoom_target.get())
            .unwrap_or(1.);
        let target = if zoomable {
            self.zoom_snap
                .fit(requested, 0., self.zoom_range.1)
                .clamp(self.zoom_range.0, self.zoom_range.1)
        } else {
            1.
        };
        control.zoom_target.set(Some(target));
        // Rebase the zoom tween during presenter-driven moves as well.
        // Otherwise an old inertial target can pull the view back on the next frame.
        let explicit_zoom = control.request.get().is_some_and(|r| r.zoom.is_some());
        let zoom = if zoomable && (self.zoom_inertia || explicit_zoom) {
            let key = anim_key(&ElementId::Name(format!("{id_str}-zoom").into()));
            FluentAnimator::step_scalar(
                key,
                target,
                if self.zoom_inertia { 0.160 } else { 0. },
                crate::motion::Easing::OutCubic,
                window,
                cx,
            )
        } else {
            target
        };
        control.anchors.begin();
        let layout_handle = handle.clone();
        let wheel_handle = handle.clone();
        let requested_view = control.clone();
        let [sx, sy] = self.snap;
        let wheel_x = sx.clone();
        let wheel_y = sy.clone();
        let capture = move |_: Vec<gpui::Bounds<gpui::Pixels>>, w: &mut Window, cx: &mut App| {
            let b = layout_handle.bounds();
            let vw = f32::from(b.size.width);
            let vh = f32::from(b.size.height);
            if vw <= 0. || vh <= 0. {
                return;
            }
            let max = layout_handle.max_offset();
            let mx = f32::from(max.x).max(0.);
            let my = f32::from(max.y).max(0.);
            let req = requested_view.request.take().unwrap_or_default();
            let pivot = requested_view.pivot.get();
            if (zoom - target).abs() <= 0.0001 {
                requested_view.pivot.set(None);
            }
            let desired = [
                req.x
                    .map(|x| sx.fit(x, vw, mx))
                    .or_else(|| pivot.map(|p| p.offset(0, zoom, mx)))
                    .filter(|_| allow_x),
                req.y
                    .map(|y| sy.fit(y, vh, my))
                    .or_else(|| pivot.map(|p| p.offset(1, zoom, my)))
                    .filter(|_| allow_y),
            ];
            let ratios = [
                self.ratios[0].filter(|_| allow_x),
                self.ratios[1].filter(|_| allow_y),
            ];
            let [x, y] = requested_view.anchors.arrange(
                b,
                layout_handle.offset(),
                desired,
                ratios,
                self.anchor_request.as_ref(),
            );
            if x.is_some() || y.is_some() {
                FluentAnimator::scroll_set_immediate(skey, x, y, w, cx);
                w.request_animation_frame();
            }
            let offset = layout_handle.offset();
            let motion = FluentAnimator::global(cx).scrolls.get(&skey);
            let moving = requested_view.manipulating.get()
                || (zoom - target).abs() > 0.0001
                || motion.is_some_and(|m| {
                    m.wheel_active || m.dragging || m.inc_pressed || m.dec_pressed
                });
            let visible = |i: usize, allowed: bool, extent: f32| {
                allowed
                    && match self.bars[i] {
                        ScrollBarVisibility::Visible => true,
                        ScrollBarVisibility::Auto => extent > 0.,
                        _ => false,
                    }
            };
            let view = ScrollViewState {
                horizontal_offset: -f32::from(offset.x),
                vertical_offset: -f32::from(offset.y),
                viewport_width: vw,
                viewport_height: vh,
                extent_width: vw + mx,
                extent_height: vh + my,
                zoom_factor: zoom,
                is_intermediate: moving,
                computed_horizontal_scroll_bar_visibility: visible(0, allow_x, mx),
                computed_vertical_scroll_bar_visibility: visible(1, allow_y, my),
            };
            let prev = requested_view.view.replace(view);
            let ended = !moving && requested_view.completing.replace(false);
            if ended && let Some(cb) = self.completed.clone() {
                w.defer(cx, move |w, cx| cb(w, cx))
            }
            if view == prev {
                return;
            }
            let updating = self.changing.clone();
            let settled = self.changed.clone();
            if updating.is_some() || settled.is_some() {
                w.defer(cx, move |w, cx| {
                    if let Some(f) = updating {
                        f(view, w, cx);
                    }
                    if !moving && let Some(f) = settled {
                        f(view, w, cx);
                    }
                });
            }
        };

        let auto_hide = self
            .auto_hide_bars
            .unwrap_or_else(|| FluentAnimator::global(cx).auto_hide_scroll_bars());
        let automatic = auto_hide && self.indicator_mode.is_none();
        let input_indicator = control.input_indicator.clone();
        if !automatic {
            input_indicator.set(ScrollBarIndicatorMode::Mouse);
        }
        let wheel_control = control.clone();
        let gesture_control = control.clone();
        let phase = move |phase: gpui::TouchPhase, w: &mut Window, cx: &mut App| match phase {
            gpui::TouchPhase::Started => {
                if !gesture_control.manipulating.replace(true) {
                    gesture_control.take_control();
                    gesture_control.completing.set(false);
                    if let Some(cb) = &self.started {
                        cb(w, cx);
                    }
                    w.refresh();
                }
            }
            gpui::TouchPhase::Ended | gpui::TouchPhase::Cancelled
                if gesture_control.manipulating.replace(false) =>
            {
                gesture_control.completing.set(true);
                w.refresh();
            }
            _ => {}
        };
        let pinch_phase = phase.clone();
        let zoom_handle = handle.clone();
        let zoom_input = move |delta: f32,
                               position: gpui::Point<gpui::Pixels>,
                               touch: bool,
                               w: &mut Window,
                               cx: &mut App| {
            if !input_zoom || !delta.is_finite() || delta == 0. {
                return;
            }
            let current = control.zoom_target.get().unwrap_or(zoom);
            let next = self
                .zoom_snap
                .step(current, current * delta, 0., self.zoom_range.1)
                .clamp(self.zoom_range.0, self.zoom_range.1);
            if (next - current).abs() > 0.0001 {
                if automatic {
                    control
                        .input_indicator
                        .set(control.input_mode(touch, skey, cx));
                }
                control.zoom_to(next, w);
                control.pivot.set(Some(Pivot::new(
                    position,
                    zoom_handle.bounds(),
                    zoom_handle.offset(),
                    zoom,
                )));
                cx.stop_propagation();
            } else if !self.zoom_chain {
                cx.stop_propagation();
            }
        };
        let pinch = zoom_input.clone();
        let focus_scroll = handle.clone();
        let mut content_wrap = div()
            .on_children_prepainted(move |children, window, cx| {
                let Some(target) = window.take_autoscroll() else {
                    return;
                };
                if !self.focus_scroll
                    || !(allow_x || allow_y)
                    || !children.iter().any(|b| b.contains(&target.center()))
                {
                    window.request_autoscroll(target);
                    return;
                }
                let viewport = focus_scroll.bounds();
                let adjust =
                    |near: gpui::Pixels, far: gpui::Pixels, old: gpui::Pixels, allowed: bool| {
                        let delta = if near < px(0.) { near } else { far.max(px(0.)) };
                        (allowed && delta != px(0.)).then_some(f32::from(delta - old))
                    };
                let x = adjust(
                    target.left() - viewport.left() - px(4.),
                    target.right() - viewport.right() + px(4.),
                    focus_scroll.offset().x,
                    allow_x,
                );
                let y = adjust(
                    target.top() - viewport.top() - px(4.),
                    target.bottom() - viewport.bottom() + px(4.),
                    focus_scroll.offset().y,
                    allow_y,
                );
                if x.is_some() || y.is_some() {
                    FluentAnimator::scroll_set_immediate(skey, x, y, window, cx);
                    // The current frame already laid out its children at the old offset.
                    window.request_animation_frame();
                }
            })
            .w_full()
            .min_h_full()
            .on_pinch(move |ev, window, cx| {
                if input_zoom {
                    pinch_phase(ev.phase, window, cx);
                    if ev.phase != gpui::TouchPhase::Cancelled {
                        pinch(
                            ev.delta,
                            ev.position,
                            window.last_input_was_touch(),
                            window,
                            cx,
                        );
                    }
                }
            })
            .on_scroll(move |ev: &ScrollEvent, window, cx| {
                phase(ev.touch_phase, window, cx);
                if ev.touch_phase == gpui::TouchPhase::Cancelled {
                    return;
                }
                let (mut dx, mut dy, smooth) = scroll_event_delta(ev, allow_x, allow_y);
                let touch = ev.source == ScrollSource::Touch;
                if input_zoom && ev.modifiers.control {
                    let delta = dx + dy;
                    if delta != 0. {
                        zoom_input(
                            if delta < 0. { 0.1 } else { 1. / 1.1 - 1. },
                            ev.position,
                            touch,
                            window,
                            cx,
                        );
                    }
                    return;
                }
                if self.rails[0] && dx.abs() > dy.abs() {
                    dy = 0.;
                }
                if self.rails[1] && dy.abs() > dx.abs() {
                    dx = 0.;
                }
                let offset = wheel_handle.offset();
                let viewport = wheel_handle.bounds().size;
                let max = wheel_handle.max_offset();
                let snap = |policy: &Snap,
                            offset: gpui::Pixels,
                            vp: gpui::Pixels,
                            limit: gpui::Pixels,
                            d: f32| {
                    if d == 0. || policy.empty() || policy.kind == SnapPointsType::None {
                        return d;
                    }
                    let old = -f32::from(offset);
                    policy.step(old, d, vp.into(), limit.into()) - old
                };
                let block = (!self.chain[0] && dx != 0.) || (!self.chain[1] && dy != 0.);
                dx = snap(&wheel_x, offset.x, viewport.width, max.x, dx);
                dy = snap(&wheel_y, offset.y, viewport.height, max.y, dy);
                let mode = automatic.then(|| wheel_control.input_mode(touch, skey, cx));
                let moved = FluentAnimator::scroll_wheel(
                    skey,
                    dx,
                    dy,
                    smooth && self.inertia,
                    allow_x,
                    allow_y,
                    window,
                    cx,
                );
                if moved && let Some(mode) = mode {
                    wheel_control.input_indicator.set(mode);
                }
                if moved || block {
                    wheel_control.take_control();
                    cx.stop_propagation();
                }
            });

        // Let the child determine horizontal content extent when horizontal
        // scrolling is enabled. A fixed full-width wrapper hides wider children.
        if allow_x {
            content_wrap = content_wrap.w_auto().min_w_full().flex_shrink_0();
        }
        if self.pad_x > 0.0 {
            content_wrap = content_wrap.px(px(self.pad_x));
        }
        if self.pad_y > 0.0 {
            content_wrap = content_wrap.py(px(self.pad_y));
        }
        if let Some(render) = self.zoom_content {
            content_wrap = content_wrap.child(render(zoom));
        } else if let Some(child) = self.child {
            content_wrap = if zoom == 1. {
                content_wrap.child(child)
            } else {
                content_wrap.child(ZoomChild {
                    rem: window.rem_size() * zoom,
                    child,
                })
            };
        }

        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-vp").into()))
            .track_scroll(&handle)
            .child(content_wrap);

        if allow_x {
            viewport = viewport.flex().flex_row().items_start();
        }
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

        if self.reduce_viewport {
            let visible = window.fully_visible_bounds();
            let previous = handle.bounds();
            let top = previous.top().max(visible.top());
            let left = previous.left().max(visible.left());
            viewport = viewport
                .max_h((visible.bottom() - top).max(px(0.)))
                .max_w((visible.right() - left).max(px(0.)));
            let first = window.use_keyed_state(("occlusion", skey), cx, |_, _| Cell::new(true));
            if first.read(cx).replace(false) {
                window.defer(cx, |w, _| w.refresh());
            }
        }
        let mut root = div()
            .on_children_prepainted(capture)
            .id(self.id)
            .relative()
            .child(viewport);

        if !self.render_outside {
            root = root.overflow_hidden();
        }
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

        let vertical_bar = allow_y && self.bars[1] != ScrollBarVisibility::Hidden;
        let horizontal_bar = allow_x && self.bars[0] != ScrollBarVisibility::Hidden;
        let pair =
            (vertical_bar && horizontal_bar).then(crate::controls::scroll_bar::BarPair::default);
        let mode = self.indicator_mode.unwrap_or_else(|| input_indicator.get());
        if automatic && mode == ScrollBarIndicatorMode::Touch {
            // Passive indicators have no hitboxes. Observe the viewport so the
            // first mouse movement can bring back both interactive bars.
            root = root.on_mouse_move(move |_, w, cx| {
                input_indicator.set(ScrollBarIndicatorMode::Mouse);
                let anim = FluentAnimator::global_mut(cx);
                let now = anim.now();
                anim.scrolls.entry(skey).or_default().last_activity_time = now;
                w.refresh();
            });
        }
        if vertical_bar {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-vbar").into()))
                    .indicator_mode(mode)
                    .horizontal(false)
                    .overlay(true)
                    .paired(pair.clone())
                    .always_visible(!auto_hide)
                    .deferred_scrolling(self.defer_thumb)
                    .scroll_key(skey)
                    .scroll_handle(handle.clone(), 0.0, 0.0),
            );
        }
        if horizontal_bar {
            root = root.child(
                scroll_bar(ElementId::Name(format!("{id_str}-hbar").into()))
                    .indicator_mode(mode)
                    .horizontal(true)
                    .overlay(true)
                    .paired(pair)
                    .always_visible(!auto_hide)
                    .deferred_scrolling(self.defer_thumb)
                    .scroll_key(skey)
                    .scroll_handle(handle, 0.0, 0.0),
            );
        }

        if self.top.is_none() && self.left.is_none() && self.corner.is_none() {
            return root.into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(div().flex().children(self.corner).children(self.top))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(self.left)
                    .child(div().flex_1().min_w_0().child(root)),
            )
            .into_any_element()
    }
}

pub fn scroll_viewer(id: impl Into<ElementId>) -> ScrollViewer {
    ScrollViewer::new(id)
}
