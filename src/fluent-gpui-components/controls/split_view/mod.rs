use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement, RenderOnce, Styled, Window, canvas, div, px,
};

use crate::motion::{FluentAnimator, anim_key, cubic_bezier};
use crate::theme::{ActiveFluentTheme, ContrastColors, rgba_u32};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

// Exact defaults from `vendor/fluxent/src/controls/data/flux_split_view_data.h`
// and `vendor/fluxent/src/controls/behavior/flux_split_view.c`.
const SPLITVIEW_DEFAULT_OPEN_LEN: f32 = 320.0;
const SPLITVIEW_DEFAULT_COMPACT_LEN: f32 = 48.0;
const SPLITVIEW_OVERLAY_OPEN_SECS: f64 = 0.350;
const SPLITVIEW_OVERLAY_CLOSE_SECS: f64 = 0.120;
const SPLITVIEW_INLINE_OPEN_SECS: f64 = 0.200;
const SPLITVIEW_INLINE_CLOSE_SECS: f64 = 0.100;

/// WinUI 3 `SplitView` display mode matching `FluxSplitViewDisplayMode` / `oxent::SplitViewDisplayMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewDisplayMode {
    #[default]
    Inline,
    CompactInline,
    Overlay,
    CompactOverlay,
}

impl SplitViewDisplayMode {
    #[inline]
    pub fn is_compact(self) -> bool {
        matches!(
            self,
            SplitViewDisplayMode::CompactInline | SplitViewDisplayMode::CompactOverlay
        )
    }

    #[inline]
    pub fn is_overlay(self) -> bool {
        matches!(
            self,
            SplitViewDisplayMode::Overlay | SplitViewDisplayMode::CompactOverlay
        )
    }
}

/// WinUI 3 `SplitView` pane placement matching `FluxSplitViewPanePlacement`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewPlacement {
    #[default]
    Left,
    Right,
}

struct SplitViewState {
    initialized: bool,
    pane_open: bool,
    anim_active: bool,
    anim_opening: bool,
    anim_start: f64,
    anim_t: f32,
    measured_w: Option<f32>,
    focus_handle: FocusHandle,
    dismiss_active: bool,
    restore: Option<FocusHandle>,
}

impl SplitViewState {
    fn new(cx: &mut App) -> Self {
        Self {
            initialized: false,
            pane_open: true,
            anim_active: false,
            anim_opening: true,
            anim_start: 0.0,
            anim_t: 1.0,
            measured_w: None,
            focus_handle: cx.focus_handle(),
            dismiss_active: false,
            restore: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SplitViewGeometry {
    pub content_x: f32,
    pub content_w: f32,
    pub pane_x: f32,
    pub pane_w: f32,
    pub open_w: f32,
    pub content_tx: f32,
    pub pane_tx: f32,
}

/// Exact port of `split_geometry` + `split_apply_anim` (`vendor/fluxent/src/controls/behavior/flux_split_view.c:145-224`).
pub(crate) fn compute_split_geometry(
    mode: SplitViewDisplayMode,
    placement: SplitViewPlacement,
    pane_open: bool,
    anim_active: bool,
    anim_opening: bool,
    anim_t: f32,
    open_len: f32,
    compact_len: f32,
    width: f32,
) -> SplitViewGeometry {
    let compact = mode.is_compact();
    let overlay = mode.is_overlay();
    let right = placement == SplitViewPlacement::Right;
    let closed = if compact { compact_len } else { 0.0 };
    let open_w = open_len.min(width);
    let pane_w = if compact && anim_active {
        closed + anim_t * (open_w - closed).max(0.0)
    } else if pane_open || anim_active {
        open_w
    } else {
        closed
    };
    let inset_w = if pane_open { open_w } else { closed };
    let inset = if overlay { closed } else { inset_w };

    let (content_x, content_w, pane_x) = if right {
        (0.0, (width - inset).max(0.0), width - pane_w)
    } else {
        (inset, (width - inset).max(0.0), 0.0)
    };

    let (pane_tx, content_tx) = if !anim_active {
        (0.0, 0.0)
    } else {
        let span = (open_w - closed).max(0.0);
        let side = if right { 1.0 } else { -1.0 };
        let p_tx = if compact {
            0.0
        } else {
            side * (1.0 - anim_t) * open_w
        };
        let c_tx = if overlay || (compact && right) {
            0.0
        } else {
            let shift = if anim_opening {
                -(1.0 - anim_t)
            } else {
                anim_t
            } * span;
            -side * shift
        };
        (p_tx, c_tx)
    };

    SplitViewGeometry {
        content_x,
        content_w,
        pane_x,
        pane_w,
        open_w,
        content_tx,
        pane_tx,
    }
}

/// Exact port of `split_anim_step` (`vendor/fluxent/src/controls/behavior/flux_split_view.c:226-244`).
pub(crate) fn eval_split_anim(
    elapsed_secs: f64,
    mode: SplitViewDisplayMode,
    opening: bool,
) -> (f32, bool) {
    let overlay = mode.is_overlay();
    let dur = if overlay {
        if opening {
            SPLITVIEW_OVERLAY_OPEN_SECS
        } else {
            SPLITVIEW_OVERLAY_CLOSE_SECS
        }
    } else if opening {
        SPLITVIEW_INLINE_OPEN_SECS
    } else {
        SPLITVIEW_INLINE_CLOSE_SECS
    };
    let u = (elapsed_secs / dur).clamp(0.0, 1.0) as f32;
    let e = if overlay {
        cubic_bezier(u, 0.1, 0.9, 0.2, 1.0)
    } else {
        cubic_bezier(u, 0.0, 0.35, 0.15, 1.0)
    };
    let anim_t = if opening { e } else { 1.0 - e };
    if elapsed_secs >= dur {
        (if opening { 1.0 } else { 0.0 }, false)
    } else {
        (anim_t, true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitViewTemplateSettings {
    pub open_pane_length: f32,
    pub compact_pane_length: f32,
    pub open_pane_length_minus_compact_length: f32,
    pub visible_pane_width: f32,
    pub content_width: f32,
    pub content_offset: f32,
}
impl SplitViewTemplateSettings {
    pub fn negative_open_pane_length(self) -> f32 {
        -self.open_pane_length
    }
    pub fn negative_open_pane_length_minus_compact_length(self) -> f32 {
        -self.open_pane_length_minus_compact_length
    }
}
/// WinUI 3 `SplitView` with geometry based on Fluxent's `flux_split_view.c`.
/// - Overlay / CompactOverlay: `350ms` open / `120ms` close, `cubic-bezier(0.1, 0.9, 0.2, 1.0)`
/// - Inline / CompactInline: `200ms` open / `100ms` close, `cubic-bezier(0.0, 0.35, 0.15, 1.0)`
/// - Exact slide transforms for non-compact modes & smooth width transitions for compact modes
/// - Overlay light-dismiss on outside click or Escape (`on_open(false)`)
/// - Overlay uses the WinUI pane brush and a transparent light-dismiss layer by default.
#[derive(IntoElement)]
pub struct SplitView {
    settings: Option<crate::TemplateSettingsHandle<SplitViewTemplateSettings>>,
    id: ElementId,
    pane_open: bool,
    display_mode: SplitViewDisplayMode,
    inspector_inline_width: Option<f32>,
    placement: SplitViewPlacement,
    open_pane_length: f32,
    compact_pane_length: f32,
    width: Option<f32>,
    height: f32,
    pane: Option<AnyElement>,
    content: Option<AnyElement>,
    on_open: Option<BoolCallback>,
    events: crate::controls::pane::PaneEvents,
    background: Option<gpui::Hsla>,
    dim: bool,
}

impl SplitView {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<SplitViewTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            settings: None,
            id: id.into(),
            pane_open: true,
            display_mode: SplitViewDisplayMode::Inline,
            inspector_inline_width: None,
            placement: SplitViewPlacement::Left,
            open_pane_length: SPLITVIEW_DEFAULT_OPEN_LEN,
            compact_pane_length: SPLITVIEW_DEFAULT_COMPACT_LEN,
            width: None,
            height: 300.0,
            pane: None,
            content: None,
            on_open: None,
            events: Default::default(),
            background: None,
            dim: false,
        }
    }

    /// Return false to reject a user-initiated close.
    pub fn before_pane_closing(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.events.allow_close = Some(Rc::new(f));
        self
    }
    pub fn on_pane_opening(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.opening = Some(Rc::new(f));
        self
    }
    pub fn on_pane_opened(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.opened = Some(Rc::new(f));
        self
    }
    pub fn on_pane_closing(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.closing = Some(Rc::new(f));
        self
    }
    pub fn on_pane_closed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.closed = Some(Rc::new(f));
        self
    }
    pub fn pane_background(mut self, color: gpui::Hsla) -> Self {
        self.background = Some(color);
        self
    }
    /// Show the theme's light-dismiss brush. The transparent desktop default also blocks clicks.
    pub fn light_dismiss_overlay(mut self, show: bool) -> Self {
        self.dim = show;
        self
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

    /// DetailsPane keeps the list anchored while its right edge follows the inspector.
    pub(crate) fn right_inspector(mut self, inline_width: f32) -> Self {
        self.placement = SplitViewPlacement::Right;
        self.inspector_inline_width = Some(inline_width);
        self
    }

    pub fn open_pane_length(mut self, len: f32) -> Self {
        if len > 0.0 {
            self.open_pane_length = len;
        }
        self
    }

    pub fn compact_pane_length(mut self, len: f32) -> Self {
        if len > 0.0 {
            self.compact_pane_length = len;
        }
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(1.0));
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.0);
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

    /// Invoked on light dismiss (clicking outside an open overlay pane or pressing Escape).
    pub fn on_open(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for SplitView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let state = window.use_keyed_state(("split-view", key), cx, |_, cx| {
            RefCell::new(SplitViewState::new(cx))
        });
        let measured = self.width.or(state.read(cx).borrow().measured_w);
        let width = measured.unwrap_or(400.).max(1.);
        // Wait for a real container measurement before taking focus for an adaptive overlay.
        let mode = match (self.inspector_inline_width, measured) {
            (Some(limit), Some(w)) if w < limit => SplitViewDisplayMode::Overlay,
            _ => self.display_mode,
        };
        let placement = self.placement;
        let overlay = mode.is_overlay();
        let right = placement == SplitViewPlacement::Right;
        let (focus_handle, anim_active, anim_opening, anim_t, needs_frame) = {
            let mut st = state.read(cx).borrow_mut();
            if !st.initialized {
                st.initialized = true;
                st.pane_open = self.pane_open;
                st.anim_active = false;
                st.anim_opening = self.pane_open;
                st.anim_t = if self.pane_open { 1.0 } else { 0.0 };
            } else if st.pane_open != self.pane_open {
                st.pane_open = self.pane_open;
                if animate {
                    st.anim_active = true;
                    st.anim_opening = self.pane_open;
                    st.anim_start = now;
                    st.anim_t = if self.pane_open { 0.0 } else { 1.0 };
                } else {
                    st.anim_active = false;
                    st.anim_t = if self.pane_open { 1.0 } else { 0.0 };
                }
            }

            let still_active = if st.anim_active {
                let elapsed = (now - st.anim_start).max(0.0);
                let (t, active) = eval_split_anim(elapsed, mode, st.anim_opening);
                st.anim_t = t;
                if !active {
                    st.anim_active = false;
                }
                active
            } else {
                false
            };

            (
                st.focus_handle.clone(),
                st.anim_active,
                st.anim_opening,
                st.anim_t,
                still_active,
            )
        };

        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        let mut geom = compute_split_geometry(
            mode,
            placement,
            self.pane_open,
            anim_active,
            anim_opening,
            anim_t,
            self.open_pane_length,
            self.compact_pane_length,
            width,
        );
        if self.inspector_inline_width.is_some() && !overlay && anim_active {
            geom.content_tx = 0.;
            geom.content_w = geom.pane_x + geom.pane_tx;
        }

        if let Some(settings) = self.settings {
            settings.publish(
                key,
                SplitViewTemplateSettings {
                    open_pane_length: self.open_pane_length,
                    compact_pane_length: self.compact_pane_length,
                    open_pane_length_minus_compact_length: self.open_pane_length
                        - self.compact_pane_length,
                    visible_pane_width: geom.pane_w,
                    content_width: geom.content_w,
                    content_offset: geom.content_x + geom.content_tx,
                },
                window,
            );
        }
        let light_dismiss_active = overlay && self.pane_open && geom.pane_w > 0.5;
        {
            let mut st = state.read(cx).borrow_mut();
            if light_dismiss_active != st.dismiss_active {
                st.dismiss_active = light_dismiss_active;
                if light_dismiss_active {
                    st.restore = window.focused(cx);
                    drop(st);
                    window.focus(&focus_handle, cx);
                } else if let Some(prev) = st.restore.take()
                    && focus_handle.contains_focused(window, cx)
                {
                    drop(st);
                    window.focus(&prev, cx);
                }
            }
        }
        self.events
            .observe(key, self.pane_open, anim_active, window, cx);
        let on_dismiss_key: Option<BoolCallback> = self.on_open.map(|handler| {
            Rc::new(move |open, w: &mut Window, cx: &mut App| {
                if self.events.allow_close.as_ref().is_none_or(|cb| cb()) {
                    handler(open, w, cx)
                }
            }) as BoolCallback
        });
        let on_dismiss_click = on_dismiss_key.clone();

        // Content layer (matches `flux_splitbody_init`: positioned at `content_x + content_tx`).
        let mut content_el = div()
            .id(ElementId::Name(format!("{id_str}-body").into()))
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(geom.content_x + geom.content_tx))
            .w(px(geom.content_w))
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(self.content);

        // SplitView_themeresources.xaml: PaneRoot has no drop shadow. Only high contrast
        // paints HCPaneBorder. Brush values follow WinUI's ValidateOverlayUIETree masters.
        let theme = cx.fluent_theme();
        let (pane_bg, dismiss_bg, divider_color) = if !overlay {
            (
                theme.colors.layer_default,
                gpui::transparent_black(),
                Some(theme.colors.divider_stroke_default),
            )
        } else if let Some(hc) = ContrastColors::system() {
            (hc.face, hc.face.opacity(0.6), Some(hc.text))
        } else if theme.is_dark() {
            (rgba_u32(0x171717ff), rgba_u32(0x00000099), None)
        } else {
            (rgba_u32(0xf2f2f2ff), rgba_u32(0xffffff99), None)
        };
        // WinUI fades the layer on the same spline as the pane, including during close.
        if light_dismiss_active || (overlay && anim_active) {
            let fill = if self.dim {
                dismiss_bg.opacity(anim_t)
            } else {
                gpui::transparent_black()
            };
            content_el =
                content_el.child(div().absolute().inset_0().bg(fill).occlude().on_mouse_down(
                    MouseButton::Left,
                    move |_: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        if light_dismiss_active && let Some(cb) = &on_dismiss_click {
                            cb(false, w, cx);
                        }
                    },
                ));
        }
        let pane_el = (geom.pane_w > 0.5).then(|| {
            // Inner child stays at full `open_w`, aligned Start (Left) or End (Right) (`flux_split_view.c:179-184`).
            let inner = div()
                .w(px(geom.open_w))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .children(self.pane);

            let divider = divider_color.map(|color| {
                let line = div().absolute().top_0().bottom_0().w(px(1.)).bg(color);
                if right { line.left_0() } else { line.right_0() }
            });

            let mut pane = div()
                .id(ElementId::Name(format!("{id_str}-pane").into()))
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(geom.pane_x + geom.pane_tx))
                .w(px(geom.pane_w))
                .bg(self.background.unwrap_or(pane_bg))
                .overflow_hidden()
                .flex();
            if overlay {
                pane = pane.block_mouse_except_scroll();
            }
            pane = if right {
                pane.justify_end()
            } else {
                pane.justify_start()
            };
            pane.child(inner).children(divider)
        });

        // Bounds tracker so fluid-width SplitViews measure exact container width.
        let measure_layer = div().absolute().inset_0().child(
            canvas(
                move |bounds: Bounds<gpui::Pixels>, window, cx| {
                    let w = f32::from(bounds.size.width);
                    if self.width.is_none() && w > 0.5 && measured != Some(w) {
                        state.read(cx).borrow_mut().measured_w = Some(w);
                        window.defer(cx, |w, _| w.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .size_full(),
        );

        let mut root = div()
            .id(self.id)
            .relative()
            .h(px(self.height))
            .overflow_hidden()
            .track_focus(&focus_handle)
            .child(measure_layer)
            .child(content_el)
            .children(pane_el);

        if let Some(w) = self.width {
            root = root.w(px(w));
        } else {
            root = root.w_full();
        }

        if (light_dismiss_active || (self.inspector_inline_width.is_some() && self.pane_open))
            && let Some(cb) = on_dismiss_key
        {
            root = root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    cb(false, window, cx);
                }
            });
        }

        root
    }
}

pub fn split_view(id: impl Into<ElementId>) -> SplitView {
    SplitView::new(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_matches_winui_pane_and_light_dismiss_brushes_without_an_edge_shadow() {
        use crate::{FluentTheme, ThemeMode};
        use gpui::{Context, Render, TestAppContext};

        struct View(bool);
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                split_view("overlay")
                    .width(400.)
                    .height(200.)
                    .open_pane_length(160.)
                    .display_mode(SplitViewDisplayMode::Overlay)
                    .placement(SplitViewPlacement::Right)
                    .light_dismiss_overlay(self.0)
            }
        }
        for (mode, pane, layer) in [
            (ThemeMode::Light, 0xf2f2f2ff, 0xffffff99),
            (ThemeMode::Dark, 0x171717ff, 0x00000099),
        ] {
            let mut app = TestAppContext::single();
            app.update(|cx| {
                crate::init(cx);
                FluentTheme::set_mode(mode, cx);
            });
            let (view, cx) = app.add_window_view(|_, _| View(false));
            for show in [false, true] {
                view.update(cx, |view, cx| {
                    view.0 = show;
                    cx.notify();
                });
                cx.run_until_parked();
                let fills = cx.update(|w, _| {
                    w.painted_quads()
                        .into_iter()
                        .filter(|q| q.bounds.size.height.0 == 200. * w.scale_factor())
                        .filter_map(|q| q.background.as_solid())
                        .filter(|color| color.a > 0.)
                        .collect::<Vec<_>>()
                });
                let mut expected = Vec::new();
                if let Some(hc) = ContrastColors::system() {
                    if show {
                        expected.push(hc.face.opacity(0.6));
                    }
                    expected.extend([hc.face, hc.text]);
                } else {
                    if show {
                        expected.push(rgba_u32(layer));
                    }
                    expected.push(rgba_u32(pane));
                }
                assert_eq!(fills, expected);
            }
        }
    }

    #[test]
    fn split_view_geometry_matches_flux_split_view_c() {
        // Inline Left open: content pushed right by open_len
        let g = compute_split_geometry(
            SplitViewDisplayMode::Inline,
            SplitViewPlacement::Left,
            true,
            false,
            true,
            1.0,
            256.0,
            48.0,
            400.0,
        );
        assert_eq!(g.pane_x, 0.0);
        assert_eq!(g.pane_w, 256.0);
        assert_eq!(g.content_x, 256.0);
        assert_eq!(g.content_w, 144.0);
        assert_eq!(g.pane_tx, 0.0);
        assert_eq!(g.content_tx, 0.0);

        // Inline Left opening start (anim_t = 0): pane translates -256, content translates -256 (visual x = 0)
        let g0 = compute_split_geometry(
            SplitViewDisplayMode::Inline,
            SplitViewPlacement::Left,
            true,
            true,
            true,
            0.0,
            256.0,
            48.0,
            400.0,
        );
        assert_eq!(g0.pane_tx, -256.0);
        assert_eq!(g0.content_x + g0.content_tx, 0.0);

        // CompactOverlay Right closed: content leaves 48px on right, pane is 48px at x = 352
        let gc = compute_split_geometry(
            SplitViewDisplayMode::CompactOverlay,
            SplitViewPlacement::Right,
            false,
            false,
            false,
            0.0,
            256.0,
            48.0,
            400.0,
        );
        assert_eq!(gc.content_x, 0.0);
        assert_eq!(gc.content_w, 352.0);
        assert_eq!(gc.pane_x, 352.0);
        assert_eq!(gc.pane_w, 48.0);

        // Overlay opening duration 350ms, Inline closing duration 100ms
        let (_, ov_active) = eval_split_anim(0.250, SplitViewDisplayMode::Overlay, true);
        assert!(ov_active);
        let (ov_t, ov_done) = eval_split_anim(0.350, SplitViewDisplayMode::Overlay, true);
        assert!(!ov_done);
        assert_eq!(ov_t, 1.0);

        let (in_t, in_done) = eval_split_anim(0.100, SplitViewDisplayMode::Inline, false);
        assert!(!in_done);
        assert_eq!(in_t, 0.0);
    }
}
