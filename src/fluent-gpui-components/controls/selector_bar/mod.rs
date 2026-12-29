use crate::controls::callbacks::ItemTemplate;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, ElementId, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, px, quad,
};

use crate::controls::interaction::{control_hover_press, focus_ring_overlay};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, cubic_bezier};
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

// Exact WinUI 3 / `vendor/fluxent` SelectorBar constants
// (`flux_selector_bar.c:24,175,213-218`, `flux_adv_record.c:819-865`).
const SB_ANIM_SECS: f64 = 0.167;
const SB_VIEWPORT_PAD_V: f32 = 4.0;
const SB_ITEM_PAD_X: f32 = 12.0;
const SB_ITEM_PAD_Y: f32 = 10.0;
const SB_ICON_SIZE: f32 = 16.0;
const SB_ICON_ADVANCE: f32 = 24.0; // 16px glyph + 8px gap
const SB_FONT: f32 = 14.0;
const SB_PILL_MIN_W: f32 = 4.0;
const SB_PILL_GROW_W: f32 = 12.0; // 4.0 -> 16.0
const SB_PILL_H: f32 = 3.0;
const SB_PILL_R: f32 = 1.0;

struct SelectorBarState {
    initialized: bool,
    selected: Option<usize>,
    anim_item: Option<usize>,
    anim_start: f64,
    focused_idx: Option<usize>,
    keyboard_focus: bool,
    focus_handle: FocusHandle,
}

impl SelectorBarState {
    fn new(cx: &mut App) -> Self {
        Self {
            initialized: false,
            selected: None,
            anim_item: None,
            anim_start: 0.0,
            focused_idx: None,
            keyboard_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }
}

#[derive(Default)]
struct SelectorBarStore {
    states: HashMap<u64, SelectorBarState>,
}

impl Global for SelectorBarStore {}

impl SelectorBarStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut SelectorBarState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = SelectorBarState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let store = cx.global_mut::<Self>();
        let st = store.states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Exact port of `selector_draw_pill` width formula (`flux_adv_record.c:833`).
#[inline]
pub(crate) fn selector_pill_width(pill_t: f32) -> f32 {
    SB_PILL_MIN_W + SB_PILL_GROW_W * pill_t.clamp(0.0, 1.0)
}

/// Item descriptor for `SelectorBar` matching `XtkSelectorItem` (`flux_selector_bar_data.h`).
#[derive(Clone, Debug)]
pub struct SelectorBarItem {
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub disabled: bool,
}

impl SelectorBarItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// WinUI 3 `SelectorBar` ported 1:1 from `vendor/fluxent/src/controls/behavior/flux_selector_bar.c`
/// and `flux_adv_record.c:819-865`:
/// - Horizontal strip of pill toggles with no background fill hover box (pure foreground state color)
/// - `167ms` `(0, 0, 0, 1)` bottom indicator pill growing from `4px` to `16px` (`3px` tall, `1px` radius)
/// - Deselected items clear `pill_t = 0.0` immediately; initial selection starts at `1.0` without intro animation
/// - Keyboard navigation (`Left` / `Right` / `Home` / `End` / `Enter` / `Space`) skipping disabled items
///   with keyboard-only focus ring (`2px` outset around item bounds)
#[derive(IntoElement)]
pub struct SelectorBar {
    tab_strip: Option<Vec<bool>>,
    enabled: bool,
    template: Option<ItemTemplate<SelectorBarItem>>,
    changed: Option<crate::controls::selection::SelectionHandler>,
    id: ElementId,
    items: Vec<SelectorBarItem>,
    selected: Option<usize>,
    on_select: Option<IndexCallback>,
}

impl SelectorBar {
    pub(super) fn tab_strip(mut self, contextual: Vec<bool>) -> Self {
        self.tab_strip = Some(contextual);
        self
    }
    pub fn new(id: impl Into<ElementId>, items: Vec<SelectorBarItem>, selected: usize) -> Self {
        Self {
            tab_strip: None,
            id: id.into(),
            items,
            enabled: true,
            template: None,
            changed: None,
            selected: Some(selected),
            on_select: None,
        }
    }

    pub fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }
    pub fn selected_item(mut self, label: &str) -> Self {
        self.selected = self.items.iter().position(|i| i.label.as_ref() == label);
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SelectorBarItem) -> E + 'static,
    ) -> Self {
        self.template = Some(Rc::new(move |i, it| f(i, it).into_any_element()));
        self
    }
    pub fn selected_opt(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

fn enabled_from(disabled_flags: &[bool], start: isize, dir: isize) -> Option<usize> {
    let n = disabled_flags.len() as isize;
    let mut i = start;
    while i >= 0 && i < n {
        if !disabled_flags[i as usize] {
            return Some(i as usize);
        }
        i += dir;
    }
    None
}

impl RenderOnce for SelectorBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();
        let selected = self.selected.filter(|&i| i < self.items.len());
        let previous = window
            .use_keyed_state(("selector-bar", key), cx, |_, _| {
                std::cell::Cell::new(selected)
            })
            .read(cx)
            .replace(selected);
        if previous != selected
            && let Some(cb) = self.changed
        {
            window.defer(cx, move |w, cx| {
                cb(crate::SelectionChanged::between(previous, selected), w, cx)
            });
        }
        let disabled_flags: Vec<bool> = self
            .items
            .iter()
            .map(|it| !self.enabled || it.disabled)
            .collect();

        // Exact `sb_select` + `sb_anim_step` (`flux_selector_bar.c:32-66`):
        // Initial selection snaps immediately to pill_t = 1.0; selection change animates new item
        // from 0.0 -> 1.0 over 167ms cubic_bezier(0, 0, 0, 1) while old item drops to 0.0 immediately.
        let (pill_anim_item, pill_t, anim_active, focused_idx, keyboard_focus, focus_handle) =
            SelectorBarStore::with_state(key, cx, |st| {
                if !st.initialized {
                    st.initialized = true;
                    st.selected = selected;
                    st.anim_item = None;
                } else if st.selected != selected {
                    st.selected = selected;
                    if let Some(idx) = selected {
                        if animate {
                            st.anim_item = Some(idx);
                            st.anim_start = now;
                        } else {
                            st.anim_item = None;
                        }
                    } else {
                        st.anim_item = None;
                    }
                }

                let (t, active) = if let Some(ai) = st.anim_item {
                    if Some(ai) == st.selected {
                        let raw = ((now - st.anim_start) / SB_ANIM_SECS).clamp(0.0, 1.0) as f32;
                        if raw >= 1.0 {
                            st.anim_item = None;
                            (1.0, false)
                        } else {
                            (cubic_bezier(raw, 0.0, 0.0, 0.0, 1.0), true)
                        }
                    } else {
                        st.anim_item = None;
                        (1.0, false)
                    }
                } else {
                    (1.0, false)
                };

                (
                    st.anim_item,
                    t,
                    active,
                    st.focused_idx,
                    st.keyboard_focus,
                    st.focus_handle.clone(),
                )
            });

        if anim_active {
            FluentAnimator::schedule_frame(window, cx);
        }

        let is_focused = focus_handle.is_focused(window);
        let show_focus = is_focused && keyboard_focus && window.last_input_was_keyboard();
        let tab_strip = self.tab_strip.is_some();
        let on_select = self.on_select;

        let mut host = div().flex().items_stretch().flex_shrink_0();

        for (i, item) in self.items.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let enabled = self.enabled && !item.disabled;
            let item_id = ElementId::Name(format!("{id_str}-sel-{i}").into());
            let item_key = anim_key(&item_id);
            let (hovered, pressed) = control_hover_press(item_key, cx);

            // Exact `selector_fg` (`flux_adv_record.c:819-828`):
            let contextual = self.tab_strip.as_ref().is_some_and(|flags| flags[i]);
            let fg = if !enabled {
                colors.text_disabled
            } else if contextual {
                colors.accent_text_primary
            } else if pressed {
                if is_sel {
                    colors.text_secondary
                } else {
                    colors.text_tertiary
                }
            } else if hovered {
                colors.text_secondary
            } else {
                colors.text_primary
            };

            let item_pill_t = if !is_sel {
                0.0
            } else if pill_anim_item == Some(i) {
                pill_t
            } else {
                1.0
            };

            let accent = if enabled {
                colors.accent_default
            } else {
                colors.accent_disabled
            };

            let has_icon = item.icon.is_some();
            let mut btn = div()
                .id(item_id)
                .relative()
                .pl(px(SB_ITEM_PAD_X))
                .pr(px(SB_ITEM_PAD_X))
                .pt(px(SB_ITEM_PAD_Y))
                .pb(px(SB_ITEM_PAD_Y))
                .flex()
                .items_center()
                .flex_shrink_0();
            if tab_strip {
                btn = btn
                    .h(px(44.))
                    .mx(px(4.))
                    .my(px(2.))
                    .rounded(px(4.))
                    .role(gpui::Role::Tab)
                    .aria_selected(is_sel)
                    .aria_label(item.label.clone());
                if enabled && hovered {
                    btn = btn.bg(if pressed {
                        colors.subtle_fill_tertiary
                    } else {
                        colors.subtle_fill_secondary
                    });
                }
            }

            // Content sits vertically centered in `bounds.h - 3.0` (`flux_adv_record.c:851,856`).
            let mut inner = div()
                .mb(px(if tab_strip { 0. } else { SB_PILL_H * 0.5 }))
                .flex()
                .items_center()
                .flex_shrink_0();

            if let Some(template) = &self.template {
                inner = inner.child(template(i, &item));
            } else {
                if let Some(icon) = item.icon {
                    inner = inner.child(
                        div()
                            .w(px(SB_ICON_ADVANCE))
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .child(font_icon(icon).size(SB_ICON_SIZE).color(fg)),
                    );
                }
                if !item.label.is_empty() || !has_icon {
                    inner = inner.child(
                        div()
                            .text_size(px(SB_FONT))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(fg)
                            .whitespace_nowrap()
                            .child(item.label),
                    );
                }
            }
            btn = btn.child(inner);
            #[cfg(feature = "test-support")]
            {
                btn = btn.child(crate::anchor_bounds_tracker(item_key));
            }

            // Exact `selector_draw_pill` (`flux_adv_record.c:830-839`).
            if item_pill_t > 0.001 {
                btn = btn.child(
                    div().absolute().inset_0().child(
                        canvas(
                            |_bounds: Bounds<Pixels>, _w, _cx| (),
                            move |bounds, _, window, _cx| {
                                let w = selector_pill_width(item_pill_t);
                                let bx = f32::from(bounds.origin.x);
                                let by = f32::from(bounds.origin.y);
                                let bw = f32::from(bounds.size.width);
                                let bh = f32::from(bounds.size.height);
                                let center = bx + (bw - w) * 0.5;
                                let (px0, py0, height, radius) = if tab_strip {
                                    // The top NavigationView indicator is a 3-DIP capsule.
                                    // At fractional DPI its measured height rounds up.
                                    let scale = window.scale_factor();
                                    let h = (SB_PILL_H * scale).ceil() / scale;
                                    (
                                        (center * scale).round() / scale,
                                        by + bh - 4. - h,
                                        h,
                                        h * 0.5,
                                    )
                                } else {
                                    (center, by + bh - SB_PILL_H, SB_PILL_H, SB_PILL_R)
                                };
                                let fill = accent.opacity(item_pill_t);
                                let mut transparent = fill;
                                transparent.a = 0.0;
                                window.paint_quad(quad(
                                    Bounds::from_corners(
                                        point(px(px0), px(py0)),
                                        point(px(px0 + w), px(py0 + height)),
                                    ),
                                    Corners::all(px(radius)),
                                    fill,
                                    Edges::default(),
                                    transparent,
                                    BorderStyle::Solid,
                                ));
                            },
                        )
                        .size_full(),
                    ),
                );
            }

            let is_item_focused =
                show_focus && enabled && focused_idx.or(selected).unwrap_or(0) == i;
            if is_item_focused {
                btn = btn.child(focus_ring_overlay(
                    metrics::CORNER_RADIUS,
                    2.0,
                    colors.focus_stroke_outer,
                    colors.focus_stroke_inner,
                ));
            }

            if enabled {
                let fh = focus_handle.clone();
                let cb = on_select.clone();
                btn = btn
                    .on_hover(move |&h, window, cx| {
                        FluentAnimator::set_hovered(item_key, h, window, cx);
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                        FluentAnimator::set_pressed(item_key, true, window, cx);
                        SelectorBarStore::with_state(key, cx, |st| {
                            st.keyboard_focus = false;
                            st.focused_idx = Some(i);
                        });
                        window.focus(&fh, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, cx| {
                        FluentAnimator::set_pressed(item_key, false, window, cx);
                        SelectorBarStore::with_state(key, cx, |st| {
                            st.keyboard_focus = false;
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(cb) = &cb {
                            cb(i, window, cx);
                        }
                    });
            }

            host = host.child(btn);
        }

        let on_sel_kb = on_select;
        let len = disabled_flags.len();
        let mut root = div().id(self.id);
        if tab_strip {
            root = root.role(gpui::Role::TabList);
        }
        root.py(px(if tab_strip { 0. } else { SB_VIEWPORT_PAD_V }))
            .flex()
            .items_center()
            .track_focus(&focus_handle.clone().tab_stop(self.enabled))
            .capture_any_mouse_down(move |_, _, cx| {
                SelectorBarStore::with_state(key, cx, |st| st.keyboard_focus = false)
            })
            .capture_any_mouse_up(move |_, _, cx| {
                SelectorBarStore::with_state(key, cx, |st| st.keyboard_focus = false)
            })
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if len == 0 {
                    return;
                }
                let cur = SelectorBarStore::with_state(key, cx, |st| {
                    st.focused_idx.or(st.selected).unwrap_or(0)
                });
                let next_focus = match ev.keystroke.key.as_str() {
                    "left" => enabled_from(&disabled_flags, cur as isize - 1, -1),
                    "right" => enabled_from(&disabled_flags, cur as isize + 1, 1),
                    "home" => enabled_from(&disabled_flags, 0, 1),
                    "end" => enabled_from(&disabled_flags, len as isize - 1, -1),
                    "enter" | "space" => {
                        if cur < len && !disabled_flags[cur] {
                            cx.stop_propagation();
                            if let Some(cb) = &on_sel_kb {
                                cb(cur, window, cx);
                            }
                        }
                        return;
                    }
                    _ => return,
                };
                if let Some(target) = next_focus {
                    cx.stop_propagation();
                    SelectorBarStore::with_state(key, cx, |st| {
                        st.focused_idx = Some(target);
                        st.keyboard_focus = true;
                    });
                    window.refresh();
                }
            })
            .child(host)
    }
}

pub fn selector_bar(
    id: impl Into<ElementId>,
    items: Vec<SelectorBarItem>,
    selected: usize,
) -> SelectorBar {
    SelectorBar::new(id, items, selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_pill_grows_from_4_to_16() {
        assert!((selector_pill_width(0.0) - 4.0).abs() < 0.001);
        assert!((selector_pill_width(0.5) - 10.0).abs() < 0.001);
        assert!((selector_pill_width(1.0) - 16.0).abs() < 0.001);
    }

    #[test]
    fn selector_keyboard_skips_disabled() {
        let flags = [false, true, false, false];
        assert_eq!(enabled_from(&flags, 1, 1), Some(2));
        assert_eq!(enabled_from(&flags, 1, -1), Some(0));
        assert_eq!(enabled_from(&flags, 3, -1), Some(3));
    }
}
