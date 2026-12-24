use gpui::Refineable;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, ElementId, Global, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, RenderOnce, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::icon::font_icon;
use crate::motion::anim_key;
use crate::theme::ActiveFluentTheme;

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Navigation button visibility for `PipsPager`, ported from `XtkPipsNavVis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PipsNavVisibility {
    Collapsed,
    Visible,
    #[default]
    OnHover,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum PipsPagerWrapMode {
    #[default]
    None,
    Wrap,
}
const PIP_MAIN: f32 = 24.0;
const PIP_CROSS: f32 = 12.0;
const PIP_NAV: f32 = 24.0;

#[derive(Default)]
struct PipsRuntimeState {
    hovered: bool,
    hover_pip: Option<usize>,
    pressed_pip: Option<usize>,
    hover_nav: u8,   // 0=none, 1=prev, 2=next
    pressed_nav: u8, // 0=none, 1=prev, 2=next
}

#[derive(Default)]
struct PipsPagerStore {
    states: HashMap<u64, PipsRuntimeState>,
}

impl Global for PipsPagerStore {}

impl PipsPagerStore {
    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    fn entry(key: u64, cx: &mut App) -> &mut PipsRuntimeState {
        Self::ensure(cx);
        cx.global_mut::<Self>().states.entry(key).or_default()
    }
}

/// WinUI 3 `PipsPager` dot indicator strip ported from
/// `vendor/fluxent/src/controls/behavior/flux_pips_pager.c` and
/// `vendor/fluxent/src/controls/draw/flux_pager_record.c`.
#[derive(IntoElement)]
pub struct PipsPager {
    id: ElementId,
    count: usize,
    selected: usize,
    max_visible: Option<usize>,
    vertical: bool,
    previous: PipsNavVisibility,
    next: PipsNavVisibility,
    wrap: PipsPagerWrapMode,
    enabled: bool,
    unbounded: bool,
    nav_styles: [Option<gpui::StyleRefinement>; 2],
    pip_template: Option<Rc<dyn Fn(usize, bool) -> gpui::AnyElement>>,
    on_select: Option<IndexCallback>,
    changed: Option<crate::controls::callbacks::UiEvent<crate::PagerIndexChanged>>,
    pip_styles: [Option<Box<gpui::StyleRefinement>>; 2],
}

impl PipsPager {
    pub fn new(id: impl Into<ElementId>, count: usize, selected: usize) -> Self {
        let n = count;
        Self {
            id: id.into(),
            count: n,
            selected: selected.min(n.saturating_sub(1)),
            max_visible: Some(5),
            vertical: false,
            previous: PipsNavVisibility::Collapsed,
            next: PipsNavVisibility::Collapsed,
            wrap: Default::default(),
            enabled: true,
            unbounded: false,
            nav_styles: [None, None],
            pip_template: None,
            on_select: None,
            changed: None,
            pip_styles: Default::default(),
        }
    }

    pub fn unbounded(id: impl Into<ElementId>, selected: usize) -> Self {
        let mut this = Self::new(id, usize::MAX, selected);
        this.unbounded = true;
        this
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn previous_button_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.nav_styles[0] = Some(style);
        self
    }
    pub fn next_button_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.nav_styles[1] = Some(style);
        self
    }
    pub fn previous_button_visibility(mut self, vis: PipsNavVisibility) -> Self {
        self.previous = vis;
        self
    }
    pub fn next_button_visibility(mut self, vis: PipsNavVisibility) -> Self {
        self.next = vis;
        self
    }
    pub fn wrap_mode(mut self, value: PipsPagerWrapMode) -> Self {
        self.wrap = value;
        self
    }
    pub fn normal_pip_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.pip_styles[0] = Some(Box::new(style));
        self
    }
    pub fn selected_pip_style(mut self, style: gpui::StyleRefinement) -> Self {
        self.pip_styles[1] = Some(Box::new(style));
        self
    }
    pub fn on_selected_index_changed(
        mut self,
        f: impl Fn(crate::PagerIndexChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn pip_template<E: IntoElement>(mut self, f: impl Fn(usize, bool) -> E + 'static) -> Self {
        self.pip_template = Some(Rc::new(move |i, s| f(i, s).into_any_element()));
        self
    }
    pub fn template_settings(&self) -> PipsPagerTemplateSettings {
        PipsPagerTemplateSettings {
            visible_pages: self.visible_pages(),
            number_of_pages: (!self.unbounded).then_some(self.count),
            selected_page_index: (self.count > 0).then_some(self.selected),
        }
    }
    pub fn visible_pages(&self) -> std::ops::Range<usize> {
        let visible = self.max_visible.unwrap_or(5).min(self.count);
        let start = self
            .selected
            .saturating_sub(visible / 2)
            .min(self.count - visible);
        start..start + visible
    }
    pub fn next_page(&self) -> Option<usize> {
        if self.selected + 1 < self.count {
            Some(self.selected + 1)
        } else if !self.unbounded && self.count > 1 && self.wrap == PipsPagerWrapMode::Wrap {
            Some(0)
        } else {
            None
        }
    }
    pub fn previous_page(&self) -> Option<usize> {
        if self.selected > 0 {
            Some(self.selected - 1)
        } else if !self.unbounded && self.count > 1 && self.wrap == PipsPagerWrapMode::Wrap {
            Some(self.count - 1)
        } else {
            None
        }
    }
    pub fn max_visible(mut self, max_visible: usize) -> Self {
        self.max_visible = Some(max_visible.max(1));
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn nav_visibility(mut self, vis: PipsNavVisibility) -> Self {
        self.previous = vis;
        self.next = vis;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PipsPager {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let cur = self.selected;
        let n = self.count;
        let pages = self.visible_pages();
        let vertical = self.vertical;
        let prev = self.previous_page();
        let next = self.next_page();
        let selected = (n != 0).then_some(cur);
        let previous = window
            .use_keyed_state(("pips-index", key), cx, |_, _| {
                std::cell::Cell::new(selected)
            })
            .read(cx)
            .replace(selected);
        if let (Some(previous), Some(current), Some(cb)) = (previous, selected, self.changed)
            && previous != current
        {
            window.defer(cx, move |w, cx| {
                cb(
                    crate::PagerIndexChanged {
                        previous_page_index: previous,
                        new_page_index: current,
                    },
                    w,
                    cx,
                )
            });
        }
        let on_select = self.on_select.filter(|_| self.enabled);
        let key_cb = on_select.clone();
        PipsPagerStore::ensure(cx);
        let (container_hovered, hover_pip, pressed_pip, hover_nav, pressed_nav) = {
            let st = cx.global::<PipsPagerStore>().states.get(&key);
            st.map(|s| {
                (
                    s.hovered,
                    s.hover_pip,
                    s.pressed_pip,
                    s.hover_nav,
                    s.pressed_nav,
                )
            })
            .unwrap_or((false, None, None, 0, 0))
        };

        let prev_enabled = prev.is_some() && self.enabled;
        let next_enabled = next.is_some() && self.enabled;
        let scales =
            [(false, prev_enabled, 1), (true, next_enabled, 2)].map(|(next, enabled, id)| {
                crate::controls::animated_icon::navigation_scale(
                    key,
                    next,
                    enabled && pressed_nav == id && hover_nav == id,
                    window,
                    cx,
                )
            });
        let make_nav_btn = |is_next: bool| {
            let nav_id: u8 = if is_next { 2 } else { 1 };
            let enabled = if is_next { next_enabled } else { prev_enabled };
            let nav_vis = if is_next { self.next } else { self.previous };
            let show_nav = n > 1 && (nav_vis == PipsNavVisibility::Visible || container_hovered);
            let visible_glyph = show_nav && (enabled || nav_vis == PipsNavVisibility::Visible);
            let hovered = hover_nav == nav_id;
            let pressed = hovered && pressed_nav == nav_id;
            let glyph = match (vertical, is_next) {
                (false, false) => "CaretSolidLeft",
                (false, true) => "CaretSolidRight",
                (true, false) => "CaretSolidUp",
                (true, true) => "CaretSolidDown",
            };
            let fg = if !enabled {
                colors.ctrl_strong_fill_disabled
            } else if hovered || pressed {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };
            let size = 8.0 * scales[is_next as usize];

            let mut btn = div()
                .id(ElementId::Name(
                    format!("{id_str}-{}", if is_next { "next" } else { "prev" }).into(),
                ))
                .size(px(PIP_NAV))
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |h, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if *h {
                        st.hover_nav = nav_id;
                    } else if st.hover_nav == nav_id {
                        st.hover_nav = 0;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    PipsPagerStore::entry(key, cx).pressed_nav = nav_id;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_nav == nav_id {
                        st.pressed_nav = 0;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_nav == nav_id {
                        st.pressed_nav = 0;
                        w.refresh();
                    }
                });

            if let Some(style) = &self.nav_styles[is_next as usize] {
                btn.style().refine(style);
            }
            if visible_glyph {
                if enabled {
                    if let Some(ref cb) = on_select {
                        let cb = cb.clone();
                        let target = if is_next { next } else { prev }.unwrap_or(cur);
                        btn = btn.on_click(move |_, w, cx| cb(target, w, cx));
                    }
                }
                btn = btn.child(font_icon(glyph).size(size).color(fg));
            }
            btn
        };

        let mut root = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .on_hover(move |h, w, cx| {
                let st = PipsPagerStore::entry(key, cx);
                st.hovered = *h;
                if !*h {
                    st.hover_pip = None;
                    st.hover_nav = 0;
                }
                w.refresh();
            });
        root = if vertical {
            root.flex_col().w(px(PIP_MAIN))
        } else {
            root.flex_row().h(px(PIP_MAIN))
        };

        if self.previous != PipsNavVisibility::Collapsed && n > 0 {
            root = root.child(make_nav_btn(false));
        }

        for idx in pages {
            let is_sel = idx == cur;
            let is_hov = hover_pip == Some(idx);
            let is_press = is_hov && pressed_pip == Some(idx);
            let dot_size = if !is_press && (is_sel || is_hov) {
                6.0
            } else {
                4.0
            };
            let dot_color = if is_hov || is_press {
                colors.text_secondary
            } else {
                colors.ctrl_strong_fill_default
            };

            let mut slot = div()
                .id(ElementId::Name(format!("{id_str}-pip-{idx}").into()))
                .w(px(if vertical { PIP_MAIN } else { PIP_CROSS }))
                .h(px(if vertical { PIP_CROSS } else { PIP_MAIN }))
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |h, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if *h {
                        st.hover_pip = Some(idx);
                    } else if st.hover_pip == Some(idx) {
                        st.hover_pip = None;
                    }
                    w.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    PipsPagerStore::entry(key, cx).pressed_pip = Some(idx);
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_pip == Some(idx) {
                        st.pressed_pip = None;
                        w.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    let st = PipsPagerStore::entry(key, cx);
                    if st.pressed_pip == Some(idx) {
                        st.pressed_pip = None;
                        w.refresh();
                    }
                })
                .child(if let Some(f) = &self.pip_template {
                    f(idx, is_sel)
                } else {
                    div()
                        .size(px(dot_size))
                        .rounded_full()
                        .bg(dot_color)
                        .into_any_element()
                });

            if let Some(style) = &self.pip_styles[is_sel as usize] {
                slot.style().refine(style.as_ref());
            }
            slot = slot
                .role(gpui::Role::Button)
                .aria_label(format!("Page {}", idx + 1))
                .aria_selected(is_sel);
            if let Some(ref cb) = on_select
                && !is_sel
            {
                let cb = cb.clone();
                slot = slot.on_click(move |_, w, cx| cb(idx, w, cx));
            }
            root = root.child(slot);
        }

        if self.next != PipsNavVisibility::Collapsed && n > 0 {
            root = root.child(make_nav_btn(true));
        }

        let focus = window
            .use_keyed_state(("pips-focus", key), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        if !self.enabled {
            return crate::controls::interaction::disabled_scope(root, &focus, window, cx);
        }
        if n > 0 {
            root = crate::controls::interaction::focus_target(root, key, Some(focus), window, cx)
                .on_key_down(move |ev, w, cx| {
                    let target = match ev.keystroke.key.as_str() {
                        "home" => Some(0),
                        "end" if !self.unbounded => Some(n - 1),
                        "left" if !vertical => prev,
                        "up" if vertical => prev,
                        "right" if !vertical => next,
                        "down" if vertical => next,
                        _ => return,
                    };
                    if let Some(i) = target
                        && i != cur
                        && let Some(cb) = &key_cb
                    {
                        cb(i, w, cx)
                    }
                    cx.stop_propagation();
                });
        }
        root
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipsPagerTemplateSettings {
    pub visible_pages: std::ops::Range<usize>,
    pub number_of_pages: Option<usize>,
    pub selected_page_index: Option<usize>,
}

pub fn pips_pager(id: impl Into<ElementId>, count: usize, selected: usize) -> PipsPager {
    PipsPager::new(id, count, selected)
}
