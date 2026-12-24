use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, px,
};
use smallvec::SmallVec;

use crate::controls::primitives::{inner_border_surface_layer, paint_inner_border_surface};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics, rgba_bytes};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

// Exact constants from `vendor/fluxent/src/controls/draw/flux_control_draw.h`
// and `vendor/fluxent/src/controls/behavior/flux_expander.c`.
const EXP_MIN_WIDTH: f32 = 96.0;
const EXP_MIN_HEIGHT: f32 = 48.0; // FLUX_EXPANDER_MIN_HEIGHT
const EXP_HEADER_PAD: f32 = 16.0; // FLUX_EXPANDER_HEADER_PAD
const EXP_CHEVRON_BOX: f32 = 32.0; // FLUX_EXPANDER_CHEVRON_BOX
const EXP_CHEVRON_ML: f32 = 20.0; // FLUX_EXPANDER_CHEVRON_ML
const EXP_CHEVRON_MR: f32 = 8.0; // FLUX_EXPANDER_CHEVRON_MR
const EXP_CONTENT_PAD: f32 = 16.0; // FLUX_EXPANDER_CONTENT_PAD
const EXP_EXPAND_SECS: f64 = 0.333; // EXP_EXPAND_MS
const EXP_COLLAPSE_SECS: f64 = 0.167; // EXP_COLLAPSE_MS

struct ExpanderState {
    initialized: bool,
    expanded: bool,
    anim_active: bool,
    anim_expanding: bool,
    anim_start: f64,
    measured_content_h: f32,
    focus_handle: FocusHandle,
    was_focused: bool,
    keyboard_focus: bool,
}

impl ExpanderState {
    fn new(cx: &mut App) -> Self {
        Self {
            initialized: false,
            expanded: false,
            anim_active: false,
            anim_expanding: false,
            anim_start: 0.0,
            measured_content_h: EXP_MIN_HEIGHT,
            focus_handle: cx.focus_handle(),
            was_focused: false,
            keyboard_focus: false,
        }
    }
}

#[derive(Default)]
struct ExpanderStore {
    states: HashMap<u64, ExpanderState>,
}

impl Global for ExpanderStore {}

impl ExpanderStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut ExpanderState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = ExpanderState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Evaluate exact `flux_expander.c::expander_step` translate Y offset and whether animation continues.
pub(crate) fn eval_expander_slide(
    elapsed_secs: f64,
    expanding: bool,
    content_height: f32,
) -> (f32, bool) {
    let duration = if expanding {
        EXP_EXPAND_SECS
    } else {
        EXP_COLLAPSE_SECS
    };
    let h = content_height.max(EXP_MIN_HEIGHT);
    let t = (elapsed_secs / duration).clamp(0.0, 1.0) as f32;
    let eased = 1.0 - (1.0 - t).powi(3);
    let dy = if expanding {
        -(1.0 - eased) * h
    } else {
        -eased * h
    };
    let still_active = elapsed_secs < duration;
    (if still_active { dy } else { 0.0 }, still_active)
}

/// WinUI 3 `Expander` expand direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExpandDirection {
    #[default]
    Down,
    Up,
}

/// WinUI 3 `Expander` ported 1:1 from `vendor/fluxent`:
/// - Header height `48px`, `4px` corner radius, `16px` left pad, `32x32` chevron box (`ml=20`, `mr=8`)
/// - Hover/press highlight strictly on the `32x32` chevron button box (`flux_container_record.c:39-64`)
/// - Exact 260-frame 60fps Lottie Up/Down Chevron (`flux_animated_chevron.c`)
/// - Asymmetric OutCubic clipped slide animation (`333ms` expand, `167ms` collapse, `flux_expander.c:20-81`)
/// - Content fill `rgba(255,255,255,0x08)` (Dark) / `rgba(0xf6,0xf6,0xf6,0x80)` (Light) (`flux_container_record.c:77-84`)
#[derive(IntoElement)]
pub struct Expander {
    settings: Option<crate::TemplateSettingsHandle<ExpanderTemplateSettings>>,
    id: ElementId,
    header: SharedString,
    subtitle: Option<SharedString>,
    icon: Option<SharedString>,
    expanded: bool,
    enabled: bool,
    direction: ExpandDirection,
    content: SmallVec<[AnyElement; 4]>,
    content_gap: f32,
    on_toggle: Option<BoolCallback>,
    lifecycle: crate::controls::pane::PaneEvents,
    header_element: Option<AnyElement>,
}

impl Expander {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<ExpanderTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Self {
        Self {
            settings: None,
            id: id.into(),
            header: header.into(),
            subtitle: None,
            icon: None,
            expanded: false,
            enabled: true,
            direction: ExpandDirection::Down,
            content: SmallVec::new(),
            content_gap: 8.0,
            on_toggle: None,
            lifecycle: Default::default(),
            header_element: None,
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

    pub fn header_element(mut self, el: impl IntoElement) -> Self {
        self.header_element = Some(el.into_any_element());
        self
    }
    pub fn on_expanding(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.lifecycle.opening = Some(Rc::new(f));
        self
    }
    pub fn on_collapsed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.lifecycle.closed = Some(Rc::new(f));
        self
    }
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn direction(mut self, direction: ExpandDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.content.clear();
        self.content.push(el.into_any_element());
        self
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.content.push(el.into_any_element());
        self
    }

    pub fn children(mut self, els: impl IntoIterator<Item = AnyElement>) -> Self {
        self.content.extend(els);
        self
    }

    pub fn content_gap(mut self, gap: f32) -> Self {
        self.content_gap = gap;
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Expander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let enabled = self.enabled;
        let next = !self.expanded;
        let on_toggle = self.on_toggle;

        let (hovered, pressed) = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| (c.hovered, c.pressed))
            .unwrap_or((false, false));

        let (focus_handle, show_content, slide_dy, needs_frame, show_focus) =
            ExpanderStore::with_state(key, cx, |st| {
                if !st.initialized {
                    st.initialized = true;
                    st.expanded = self.expanded;
                    st.anim_active = false;
                } else if st.expanded != self.expanded {
                    st.expanded = self.expanded;
                    if animate {
                        st.anim_active = true;
                        st.anim_expanding = self.expanded;
                        st.anim_start = now;
                    } else {
                        st.anim_active = false;
                    }
                }

                let is_focused = st.focus_handle.is_focused(window);
                if is_focused && !st.was_focused {
                    // Focus entered without a pointer down clearing keyboard_focus
                    // -> show keyboard focus visual (Tab navigation).
                    st.keyboard_focus = true;
                } else if !is_focused {
                    st.keyboard_focus = false;
                }
                st.was_focused = is_focused;

                let (dy, still_active) = if st.anim_active {
                    let elapsed = (now - st.anim_start).max(0.0);
                    let (dy, active) =
                        eval_expander_slide(elapsed, st.anim_expanding, st.measured_content_h);
                    if !active {
                        st.anim_active = false;
                    }
                    (dy, active)
                } else {
                    (0.0, false)
                };

                let show_content = st.expanded || st.anim_active;
                let show_focus = enabled && is_focused && st.keyboard_focus;
                (
                    st.focus_handle.clone(),
                    show_content,
                    dy,
                    still_active,
                    show_focus,
                )
            });

        self.lifecycle
            .observe(key, self.expanded, needs_frame, window, cx);
        if needs_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        let measure = self.settings.map(|h| h.bind(key, window));
        if let Some(measure) = &measure {
            measure.set(ExpanderTemplateSettings::default());
        }
        let effective_expanded = match self.direction {
            ExpandDirection::Down => self.expanded,
            ExpandDirection::Up => !self.expanded,
        };
        let chev_frame =
            FluentAnimator::step_up_down_chevron(key, enabled, effective_expanded, window, cx);

        let chev_fg = if enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let chev_hot = enabled && (pressed || hovered);
        let chev_box_bg = if !chev_hot {
            gpui::transparent_black()
        } else if pressed {
            colors.subtle_fill_tertiary
        } else {
            colors.subtle_fill_secondary
        };

        let chev_canvas = div()
            .flex()
            .items_center()
            .justify_center()
            .child(crate::controls::animated_icon::up_down_icon(
                chev_frame, chev_fg, 12.0,
            ))
            .size(px(EXP_CHEVRON_BOX))
            .rounded(px(metrics::CORNER_RADIUS))
            .bg(chev_box_bg)
            .flex_shrink_0();

        let radius = px(metrics::CORNER_RADIUS);
        let header_corners = if show_content {
            match self.direction {
                ExpandDirection::Down => Corners {
                    top_left: radius,
                    top_right: radius,
                    bottom_right: px(0.0),
                    bottom_left: px(0.0),
                },
                ExpandDirection::Up => Corners {
                    top_left: px(0.0),
                    top_right: px(0.0),
                    bottom_right: radius,
                    bottom_left: radius,
                },
            }
        } else {
            Corners::all(radius)
        };

        let text_color = if enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let sub_color = if enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };

        let mut left = div().flex().items_center().gap(px(12.0));
        if let Some(icon) = self.icon {
            left = left.child(font_icon(icon).size(16.0).color(text_color));
        }
        let header_title_weight = if self.subtitle.is_some() {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        };
        left = left.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(metrics::FONT_SIZE_DEFAULT))
                        .font_weight(header_title_weight)
                        .text_color(text_color)
                        .child(
                            self.header_element
                                .unwrap_or_else(|| self.header.into_any_element()),
                        ),
                )
                .children(
                    self.subtitle
                        .map(|s| div().text_size(px(12.0)).text_color(sub_color).child(s)),
                ),
        );

        let fh_down = focus_handle.clone();
        let on_toggle_key = on_toggle.clone();
        let mut hdr = div()
            .id(ElementId::Name(format!("{id_str}-hdr").into()))
            .relative()
            .w_full()
            .min_h(px(EXP_MIN_HEIGHT))
            .pl(px(EXP_HEADER_PAD))
            .pr(px(EXP_CHEVRON_MR))
            .py(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(EXP_CHEVRON_ML))
            .track_focus(&focus_handle.clone().tab_stop(enabled))
            .child(inner_border_surface_layer(
                colors.card_bg_default,
                colors.card_stroke_default,
                header_corners,
                Edges::all(true),
            ))
            .child(left)
            .child(chev_canvas);

        if enabled {
            hdr = hdr
                .on_hover(move |h, window, cx| {
                    FluentAnimator::set_hovered(key, *h, window, cx);
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                    ExpanderStore::with_state(key, cx, |st| {
                        st.keyboard_focus = false;
                        st.was_focused = true;
                    });
                    window.focus(&fh_down, cx);
                    FluentAnimator::set_pressed(key, true, window, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    ExpanderStore::with_state(key, cx, |st| {
                        st.keyboard_focus = false;
                    });
                    FluentAnimator::set_pressed(key, false, window, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                    FluentAnimator::set_pressed(key, false, window, cx);
                })
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let k = ev.keystroke.key.as_str();
                    if k == "space" || k == "enter" {
                        cx.stop_propagation();
                        ExpanderStore::with_state(key, cx, |st| {
                            st.keyboard_focus = true;
                        });
                        if let Some(ref cb) = on_toggle_key {
                            cb(next, window, cx);
                        }
                    }
                });

            if let Some(cb) = on_toggle {
                hdr = hdr.on_click(move |_, w, cx| {
                    ExpanderStore::with_state(key, cx, |st| {
                        st.keyboard_focus = false;
                    });
                    cb(next, w, cx);
                });
            }
        }

        if show_focus {
            // Outset 3px outside header bounds so inward GPUI borders never obscure content.
            hdr = hdr.child(
                div()
                    .absolute()
                    .top(px(-3.0))
                    .bottom(px(-3.0))
                    .left(px(-3.0))
                    .right(px(-3.0))
                    .rounded(px(metrics::CORNER_RADIUS + 3.0))
                    .border_2()
                    .border_color(colors.focus_stroke_outer)
                    .child(
                        div()
                            .size_full()
                            .rounded(px(metrics::CORNER_RADIUS + 1.0))
                            .border_1()
                            .border_color(colors.focus_stroke_inner),
                    ),
            );
        }

        let body = if show_content && !self.content.is_empty() {
            // Exact `flux_rec_expbody` background (`flux_container_record.c:80`).
            let body_bg = if is_dark {
                rgba_bytes(255, 255, 255, 0x08)
            } else {
                rgba_bytes(0xf6, 0xf6, 0xf6, 0x80)
            };
            let body_stroke = colors.card_stroke_default;
            let (body_corners, body_edges, signed_dy) = match self.direction {
                ExpandDirection::Down => (
                    Corners {
                        top_left: px(0.0),
                        top_right: px(0.0),
                        bottom_right: radius,
                        bottom_left: radius,
                    },
                    Edges {
                        top: false,
                        right: true,
                        bottom: true,
                        left: true,
                    },
                    slide_dy,
                ),
                ExpandDirection::Up => (
                    Corners {
                        top_left: radius,
                        top_right: radius,
                        bottom_right: px(0.0),
                        bottom_left: px(0.0),
                    },
                    Edges {
                        top: true,
                        right: true,
                        bottom: false,
                        left: true,
                    },
                    -slide_dy,
                ),
            };

            let chrome_and_measure = div().absolute().inset_0().child(
                canvas(
                    move |bounds: Bounds<gpui::Pixels>, _, cx| {
                        let h = f32::from(bounds.size.height);
                        if let Some(measure) = &measure {
                            measure.set(ExpanderTemplateSettings {
                                content_height: h,
                                negative_content_height: -h,
                            });
                        }
                        if h > 0.5 {
                            ExpanderStore::with_state(key, cx, |st| {
                                st.measured_content_h = h;
                            });
                        }
                    },
                    move |bounds, _, window, _| {
                        paint_inner_border_surface(
                            bounds,
                            body_corners,
                            body_edges,
                            body_bg,
                            body_stroke,
                            window,
                        );
                    },
                )
                .size_full(),
            );

            let panel = div()
                .relative()
                .top(px(signed_dy))
                .w_full()
                .min_h(px(EXP_MIN_HEIGHT))
                .p(px(EXP_CONTENT_PAD))
                .flex()
                .flex_col()
                .gap(px(self.content_gap))
                .child(chrome_and_measure)
                .children(self.content);

            Some(div().w_full().overflow_hidden().child(panel))
        } else {
            None
        };

        let mut root = div()
            .id(self.id)
            .w_full()
            .min_w(px(EXP_MIN_WIDTH))
            .flex()
            .flex_col();

        match self.direction {
            ExpandDirection::Down => {
                root = root.child(hdr).children(body);
            }
            ExpandDirection::Up => {
                root = root.children(body).child(hdr);
            }
        }

        root
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExpanderTemplateSettings {
    pub content_height: f32,
    pub negative_content_height: f32,
}
pub fn expander(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Expander {
    Expander::new(id, header)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expander_slide_matches_flux_expander_c() {
        // Expanding: starts at -h, eases OutCubic over 333ms to 0.0
        let (dy0, a0) = eval_expander_slide(0.0, true, 120.0);
        assert!(a0);
        assert!((dy0 + 120.0).abs() < 0.01);

        let (dy_mid, a_mid) = eval_expander_slide(EXP_EXPAND_SECS * 0.5, true, 120.0);
        assert!(a_mid);
        // OutCubic at t=0.5 is 1 - 0.5^3 = 0.875 => -(1 - 0.875) * 120 = -15.0
        assert!((dy_mid + 15.0).abs() < 0.1);

        let (dy1, a1) = eval_expander_slide(EXP_EXPAND_SECS, true, 120.0);
        assert!(!a1);
        assert!(dy1.abs() < 0.01);

        // Collapsing: starts at 0, eases OutCubic over 167ms to -h
        let (c0, ca0) = eval_expander_slide(0.0, false, 120.0);
        assert!(ca0);
        assert!(c0.abs() < 0.01);

        let (c_mid, ca_mid) = eval_expander_slide(EXP_COLLAPSE_SECS * 0.5, false, 120.0);
        assert!(ca_mid);
        // OutCubic at t=0.5 is 0.875 => -0.875 * 120 = -105.0
        assert!((c_mid + 105.0).abs() < 0.1);

        let (_c1, ca1) = eval_expander_slide(EXP_COLLAPSE_SECS, false, 120.0);
        assert!(!ca1);
    }
}
