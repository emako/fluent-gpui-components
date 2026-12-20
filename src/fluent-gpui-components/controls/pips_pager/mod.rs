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
    nav_visibility: PipsNavVisibility,
    on_select: Option<IndexCallback>,
}

impl PipsPager {
    pub fn new(id: impl Into<ElementId>, count: usize, selected: usize) -> Self {
        let n = count.max(1);
        Self {
            id: id.into(),
            count: n,
            selected: selected.min(n - 1),
            max_visible: None,
            vertical: false,
            nav_visibility: PipsNavVisibility::OnHover,
            on_select: None,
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
        self.nav_visibility = vis;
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
        let visible = self.max_visible.unwrap_or(n).min(n).max(1);
        let window_start = cur
            .saturating_sub(visible / 2)
            .min(n.saturating_sub(visible));
        let vertical = self.vertical;
        let nav_vis = self.nav_visibility;
        let on_select = self.on_select;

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

        let nav_reserved = nav_vis != PipsNavVisibility::Collapsed;
        let show_nav =
            nav_reserved && n > 1 && (nav_vis == PipsNavVisibility::Visible || container_hovered);
        let prev_enabled = cur > 0;
        let next_enabled = cur + 1 < n;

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

            if visible_glyph {
                if enabled {
                    if let Some(ref cb) = on_select {
                        let cb = cb.clone();
                        let target = if is_next { cur + 1 } else { cur - 1 };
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

        if nav_reserved {
            root = root.child(make_nav_btn(false));
        }

        for offset in 0..visible {
            let idx = window_start + offset;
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
                .child(div().size(px(dot_size)).rounded_full().bg(dot_color));

            if let Some(ref cb) = on_select {
                let cb = cb.clone();
                slot = slot.on_click(move |_, w, cx| cb(idx, w, cx));
            }
            root = root.child(slot);
        }

        if nav_reserved {
            root = root.child(make_nav_btn(true));
        }

        root
    }
}

pub fn pips_pager(id: impl Into<ElementId>, count: usize, selected: usize) -> PipsPager {
    PipsPager::new(id, count, selected)
}
