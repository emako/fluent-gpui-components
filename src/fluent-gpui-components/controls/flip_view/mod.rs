use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Global, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, RenderOnce,
    ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, Window, div, px, relative,
};

use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, ease_out_cubic};
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

const FLIP_ANIM_SECS: f64 = 0.350;
const FLIP_WHEEL_GATE_SECS: f64 = 0.200;
const FLIP_BUTTONS_ALIVE_SECS: f64 = 3.0;
const FLIP_BTN_W: f32 = 16.0;
const FLIP_BTN_H: f32 = 38.0;
const FLIP_BTN_MARGIN: f32 = 1.0;

struct FlipViewRuntimeState {
    selected: usize,
    offset_pages: f32,
    anim_from: f32,
    anim_to: f32,
    anim_start: f64,
    anim: bool,
    pointer_activity: f64,
    hovered: bool,
    hover_btn: u8,   // 0=none, 1=prev, 2=next
    pressed_btn: u8, // 0=none, 1=prev, 2=next
    last_wheel: f64,
    wheel_sign: i32,
    focus_handle: FocusHandle,
}

#[derive(Default)]
struct FlipViewStore {
    states: HashMap<u64, FlipViewRuntimeState>,
}

impl Global for FlipViewStore {}

impl FlipViewStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn get_or_init(key: u64, selected: usize, cx: &mut App) -> &mut FlipViewRuntimeState {
        Self::ensure(cx);
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus_handle = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                FlipViewRuntimeState {
                    selected,
                    offset_pages: selected as f32,
                    anim_from: selected as f32,
                    anim_to: selected as f32,
                    anim_start: 0.0,
                    anim: false,
                    pointer_activity: -1000.0,
                    hovered: false,
                    hover_btn: 0,
                    pressed_btn: 0,
                    last_wheel: -1000.0,
                    wheel_sign: 0,
                    focus_handle,
                },
            );
        }
        cx.global_mut::<Self>().states.get_mut(&key).unwrap()
    }

    fn schedule_hide_check(window: &mut Window, cx: &mut App) {
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(3050))
                    .await;
                let _ = cx.update(|window, _cx| {
                    window.refresh();
                });
            })
            .detach();
    }
}

/// WinUI 3 `FlipView` carousel ported 1:1 from
/// `vendor/fluxent/src/controls/behavior/flux_flip_view.c` and
/// `vendor/fluxent/src/controls/draw/flux_flip_view.c`:
/// - 350ms cubic ease-out (`1 - (1 - t)^3`) sliding transition for adjacent pages,
///   instant jump for non-adjacent pages (matching `flip_go`).
/// - Hover / 3s-activity overlay navigation arrows (`16x38px`, `1px` edge margin,
///   `CaretSolid` `8px`/`7px` pressed glyph, no border, hidden at boundary).
/// - 200ms direction-gated mouse wheel flipping and keyboard arrow/Home/End navigation.
#[derive(IntoElement)]
pub struct FlipView {
    accessible_name: Option<gpui::SharedString>,
    keys: Option<Rc<super::items_repeater::ItemKeys>>,
    key_changed: Option<super::selection::SelectionHandler<gpui::SharedString>>,
    cursor: Option<crate::CurrentItem>,
    source_template: Option<Rc<dyn Fn(usize) -> AnyElement>>,
    enabled: bool,
    animate_all: bool,
    changed: Option<crate::controls::selection::SelectionHandler>,
    id: ElementId,
    slide_count: usize,
    selected: usize,
    width: Option<f32>,
    height: f32,
    vertical: bool,
    pages: Vec<AnyElement>,
    content: Option<AnyElement>,
    on_change: Option<IndexCallback>,
}

impl FlipView {
    pub fn new(id: impl Into<ElementId>, slide_count: usize, selected: usize) -> Self {
        let n = slide_count.max(1);
        Self {
            id: id.into(),
            slide_count: n,
            accessible_name: None,
            keys: None,
            key_changed: None,
            cursor: None,
            source_template: None,
            selected: selected.min(n - 1),
            width: None,
            height: 300.0,
            vertical: false,
            pages: Vec::new(),
            content: None,
            on_change: None,
            enabled: true,
            animate_all: false,
            changed: None,
        }
    }

    /// Build the visible page and the adjacent page participating in a transition.
    pub fn from_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<crate::ItemsSourceView<T>>,
        template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        let mut view = Self::new(id, source.len(), 0);
        view.keys = Some(source.index.clone());
        view.source_template = Some(Rc::new(move |i| {
            template(source.get(i).unwrap()).into_any_element()
        }));
        view
    }
    pub fn selected(mut self, index: usize) -> Self {
        self.selected = index;
        self
    }
    pub fn selected_key(mut self, key: &str) -> Self {
        if let Some(i) = self.keys.as_ref().and_then(|keys| keys.position(key)) {
            self.selected = i;
        }
        self
    }
    pub fn synchronize_current_item(mut self, current: crate::CurrentItem) -> Self {
        self.cursor = Some(current);
        self
    }
    pub fn on_selection_keys_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged<gpui::SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.key_changed = Some(Rc::new(f));
        self
    }
    pub fn accessible_name(mut self, label: impl Into<gpui::SharedString>) -> Self {
        self.accessible_name = Some(label.into());
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn page(mut self, page: impl IntoElement) -> Self {
        self.pages.push(page.into_any_element());
        self.slide_count = self.pages.len().max(1);
        self.selected = self.selected.min(self.slide_count - 1);
        self
    }

    pub fn pages(mut self, pages: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.pages = pages
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect();
        self.slide_count = self.pages.len().max(1);
        self.selected = self.selected.min(self.slide_count - 1);
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn use_touch_animations_for_all_navigation(mut self, yes: bool) -> Self {
        self.animate_all = yes;
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for FlipView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let n = if !self.pages.is_empty() {
            self.pages.len()
        } else {
            self.slide_count.max(1)
        };
        let sync = self.cursor.zip(self.keys.clone());
        let cur = sync
            .as_ref()
            .and_then(|(cursor, keys)| keys.position(&cursor.key()?))
            .unwrap_or(self.selected)
            .min(n - 1);
        super::selection::observe_keys(
            key,
            [cur],
            self.keys.as_deref(),
            self.key_changed,
            window,
            cx,
        );
        let vertical = self.vertical;
        let height = self.height;
        let mut on_change = self.on_change;
        if let Some((cursor, keys)) = sync {
            let request = on_change.take();
            on_change = Some(Rc::new(move |i, w, cx| {
                cursor.move_to(keys.get(i).cloned(), w);
                if let Some(cb) = &request {
                    cb(i, w, cx)
                }
            }));
        }
        let on_change = on_change.filter(|_| self.enabled);
        let old = window
            .use_keyed_state(("flip-selection", key), cx, |_, _| {
                std::cell::Cell::new(cur)
            })
            .read(cx)
            .replace(cur);
        if old != cur
            && let Some(cb) = self.changed
        {
            window.defer(cx, move |w, cx| {
                cb(crate::SelectionChanged::between([old], [cur]), w, cx)
            });
        }

        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        let (offset_pages, show_nav, hover_btn, pressed_btn, focus_handle, need_frame) = {
            let st = FlipViewStore::get_or_init(key, cur, cx);

            // Sample ongoing animation before handling selection change so retargeting
            // begins seamlessly from the current visual position.
            if st.anim {
                let t = ((now - st.anim_start) / FLIP_ANIM_SECS) as f32;
                if t >= 1.0 {
                    st.offset_pages = st.anim_to;
                    st.anim = false;
                } else {
                    let e = ease_out_cubic(t);
                    st.offset_pages = st.anim_from + (st.anim_to - st.anim_from) * e;
                }
            }

            if st.selected != cur {
                let adjacent = cur.abs_diff(st.selected) == 1;
                st.selected = cur;
                let target = cur as f32;
                if (adjacent || self.animate_all) && animate {
                    st.anim_from = st.offset_pages;
                    st.anim_to = target;
                    st.anim_start = now;
                    st.anim = true;
                } else {
                    st.offset_pages = target;
                    st.anim = false;
                }
            }

            let buttons_alive = (now - st.pointer_activity) < FLIP_BUTTONS_ALIVE_SECS;
            (
                st.offset_pages,
                st.hovered || buttons_alive,
                st.hover_btn,
                st.pressed_btn,
                st.focus_handle.clone(),
                st.anim,
            )
        };

        if need_frame {
            FluentAnimator::schedule_frame(window, cx);
        }

        let prev_enabled = cur > 0 && n > 1;
        let next_enabled = cur + 1 < n && n > 1;

        let scales = [(false, 1), (true, 2)].map(|(next, id)| {
            crate::controls::animated_icon::navigation_scale(
                key,
                next,
                pressed_btn == id && hover_btn == id,
                window,
                cx,
            )
        });
        let make_overlay_nav = |is_next: bool| {
            let btn_id: u8 = if is_next { 2 } else { 1 };
            let is_hov = hover_btn == btn_id;
            let is_press = is_hov && pressed_btn == btn_id;
            let fg = if is_hov || is_press {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };
            let glyph = match (vertical, is_next) {
                (false, false) => "CaretSolidLeft",
                (false, true) => "CaretSolidRight",
                (true, false) => "CaretSolidUp",
                (true, true) => "CaretSolidDown",
            };
            let glyph_size = 8.0 * scales[is_next as usize];

            let mut btn = div()
                .id(ElementId::Name(
                    format!("{id_str}-{}", if is_next { "next" } else { "prev" }).into(),
                ))
                .absolute()
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(colors.flip_nav_bg_default)
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |h, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if *h {
                        st.hover_btn = btn_id;
                        st.pointer_activity = now;
                    } else if st.hover_btn == btn_id {
                        st.hover_btn = 0;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    st.pressed_btn = btn_id;
                    st.pointer_activity = now;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if st.pressed_btn == btn_id {
                        st.pressed_btn = 0;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    if st.pressed_btn == btn_id {
                        st.pressed_btn = 0;
                        w.refresh();
                    }
                })
                .child(font_icon(glyph).size(glyph_size).color(fg));

            btn = if !vertical {
                let top_y = ((height - FLIP_BTN_H) * 0.5).max(0.0);
                let b = btn.w(px(FLIP_BTN_W)).h(px(FLIP_BTN_H)).top(px(top_y));
                if is_next {
                    b.right(px(FLIP_BTN_MARGIN))
                } else {
                    b.left(px(FLIP_BTN_MARGIN))
                }
            } else {
                let b = btn
                    .w(px(FLIP_BTN_H))
                    .h(px(FLIP_BTN_W))
                    .left(relative(0.5))
                    .ml(px(-FLIP_BTN_H * 0.5));
                if is_next {
                    b.bottom(px(FLIP_BTN_MARGIN))
                } else {
                    b.top(px(FLIP_BTN_MARGIN))
                }
            };

            if let Some(ref cb) = on_change {
                let cb = cb.clone();
                let target = if is_next { cur + 1 } else { cur - 1 };
                btn = btn.on_click(move |_, w, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    st.pressed_btn = 0;
                    st.pointer_activity = now;
                    cb(target, w, cx);
                });
            }
            btn
        };

        let value = self
            .keys
            .as_ref()
            .and_then(|keys| keys.get(cur))
            .cloned()
            .unwrap_or_else(|| format!("{} / {n}", cur + 1).into());
        let mut root = div()
            .id(self.id)
            .role(gpui::Role::Group)
            .aria_label(self.accessible_name.unwrap_or_default())
            .aria_value(value)
            .relative()
            .overflow_hidden()
            .bg(colors.flip_view_bg)
            .h(px(height))
            .track_focus(&focus_handle.clone().tab_stop(self.enabled))
            .on_hover(move |h, w, cx| {
                let now = FluentAnimator::global(cx).now();
                let st = FlipViewStore::get_or_init(key, cur, cx);
                st.hovered = *h;
                if *h {
                    st.pointer_activity = now;
                } else {
                    st.hover_btn = 0;
                    st.pressed_btn = 0;
                    FlipViewStore::schedule_hide_check(w, cx);
                }
                w.refresh();
            })
            .on_mouse_move(move |_: &MouseMoveEvent, w, cx| {
                let now = FluentAnimator::global(cx).now();
                let st = FlipViewStore::get_or_init(key, cur, cx);
                let was_alive = (now - st.pointer_activity) < FLIP_BUTTONS_ALIVE_SECS;
                st.pointer_activity = now;
                if !was_alive {
                    w.refresh();
                }
            });

        root = if let Some(w) = self.width {
            root.w(px(w))
        } else {
            root.w_full()
        };

        // Click to focus for keyboard arrow navigation.
        if self.enabled {
            let fh = focus_handle.clone();
            root = root.on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                w.focus(&fh, cx);
            });
        }

        // Mouse wheel flipping with 200ms same-direction gate (flux_flip_handle_wheel).
        if let Some(ref cb) = on_change {
            let cb_wheel = cb.clone();
            root = root.on_scroll(move |ev: &ScrollEvent, w, cx| {
                let wheel_y = match ev.delta {
                    ScrollDelta::Lines(pt) => pt.y,
                    ScrollDelta::Pixels(pt) => f32::from(pt.y),
                };
                if wheel_y == 0.0 {
                    return;
                }
                let now = FluentAnimator::global(cx).now();
                let sign = if wheel_y < 0.0 { -1 } else { 1 };
                let can_flip = {
                    let st = FlipViewStore::get_or_init(key, cur, cx);
                    let ok = sign != st.wheel_sign || (now - st.last_wheel) >= FLIP_WHEEL_GATE_SECS;
                    st.wheel_sign = sign;
                    st.last_wheel = now;
                    ok
                };
                if !can_flip {
                    cx.stop_propagation();
                    return;
                }
                let target = if wheel_y < 0.0 {
                    cur.checked_add(1).filter(|&i| i < n)
                } else {
                    cur.checked_sub(1)
                };
                if let Some(target) = target {
                    cb_wheel(target, w, cx);
                    cx.stop_propagation();
                }
            });

            // Keyboard arrow / Home / End navigation (flip_key).
            let cb_key = cb.clone();
            root = root.on_key_down(move |ev: &KeyDownEvent, w, cx| {
                let prev_key = if vertical { "up" } else { "left" };
                let next_key = if vertical { "down" } else { "right" };
                let target = match ev.keystroke.key.as_str() {
                    k if k == prev_key => cur.checked_sub(1),
                    k if k == next_key => cur.checked_add(1).filter(|&i| i < n),
                    "home" => Some(0).filter(|&i| i != cur),
                    "end" => Some(n - 1).filter(|&i| i != cur),
                    _ => return,
                };
                let now = FluentAnimator::global(cx).now();
                FlipViewStore::get_or_init(key, cur, cx).pointer_activity = now;
                FlipViewStore::schedule_hide_check(w, cx);
                if let Some(target) = target {
                    cb_key(target, w, cx);
                } else {
                    w.refresh();
                }
                cx.stop_propagation();
            });
        }

        // Sliding page strip
        if !self.pages.is_empty() || self.source_template.is_some() {
            let visible = if let Some(template) = self.source_template {
                let first = (offset_pages.floor() as usize).min(n - 1);
                let last = (offset_pages.ceil() as usize).min(n - 1);
                (first..=last)
                    .filter(|&i| self.keys.as_ref().is_some_and(|keys| keys.get(i).is_some()))
                    .map(|i| (i, template(i)))
                    .collect::<Vec<_>>()
            } else {
                self.pages.into_iter().enumerate().collect()
            };
            for (i, page) in visible {
                let rel_offset = i as f32 - offset_pages;
                let slide = if vertical {
                    div()
                        .absolute()
                        .left_0()
                        .top(relative(rel_offset))
                        .w_full()
                        .h_full()
                        .child(page)
                } else {
                    div()
                        .absolute()
                        .top_0()
                        .left(relative(rel_offset))
                        .w_full()
                        .h_full()
                        .child(page)
                };
                root = root.child(slide);
            }
        } else if let Some(content) = self.content {
            root = root.child(
                div()
                    .w_full()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            );
        }

        // Hover / activity overlay navigation arrows
        if show_nav && self.enabled {
            if prev_enabled {
                root = root.child(make_overlay_nav(false));
            }
            if next_enabled {
                root = root.child(make_overlay_nav(true));
            }
        }

        root
    }
}

pub fn flip_view(id: impl Into<ElementId>, slide_count: usize, selected: usize) -> FlipView {
    FlipView::new(id, slide_count, selected)
}
