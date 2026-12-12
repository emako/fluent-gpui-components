use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, anchored, deferred, div, point, px,
};

use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_popup_position,
    eval_popup_menu_frame_directed, step_popup_open_progress,
};
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

use crate::controls::menu_flyout::{
    MenuBarStore, MenuFlyout, MenuFlyoutEntry, find_next_enabled, first_enabled, last_enabled,
};

const MENU_BAR_HEIGHT: f32 = 40.0;
const MENU_BAR_ITEM_PAD_H: f32 = 10.0;
const MENU_BAR_ITEM_MARGIN: f32 = 4.0;
const MENU_BAR_ITEM_H: f32 = MENU_BAR_HEIGHT - 2.0 * MENU_BAR_ITEM_MARGIN;
const MENU_BAR_ITEM_FONT: f32 = 14.0;

/// Top-level `MenuBar` menu descriptor.
#[derive(Clone, Debug)]
pub struct MenuBarGroup {
    pub title: SharedString,
    pub items: Vec<MenuFlyoutEntry>,
}

/// WinUI 3 `MenuBar` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_menu_bar.c`
/// and `flux_adv_record.c::flux_rec_menuitem`.
///
/// Supports hover-switching across top-level menus when open, keyboard navigation
/// (`Up`/`Down`/`Left`/`Right`/`Home`/`End`/`Enter`/`Space`/`Escape`), and both
/// controlled (`open_group` + `on_toggle_group`) and uncontrolled open state.
#[derive(IntoElement)]
pub struct MenuBar {
    id: ElementId,
    groups: Vec<MenuBarGroup>,
    open_group: Option<Option<usize>>,
    on_toggle_group: Option<Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>>,
    on_select: Option<Rc<dyn Fn(usize, usize, &mut Window, &mut App)>>,
}

impl MenuBar {
    pub fn new(id: impl Into<ElementId>, groups: Vec<MenuBarGroup>) -> Self {
        Self {
            id: id.into(),
            groups,
            open_group: None,
            on_toggle_group: None,
            on_select: None,
        }
    }

    pub fn open_group(mut self, open: Option<usize>) -> Self {
        self.open_group = Some(open);
        self
    }

    pub fn on_toggle_group(
        mut self,
        f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_group = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MenuBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let bar_key = anim_key(&self.id);
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let open_bg = colors.subtle_fill_tertiary;
        let text_primary = colors.text_primary;
        let group_count = self.groups.len();

        let controlled = self.open_group.is_some();
        let open_group = match self.open_group {
            Some(v) => v,
            None => MenuBarStore::open_group(bar_key, cx),
        };
        let on_toggle = self.on_toggle_group;
        let on_select = self.on_select;

        let set_open = move |next: Option<usize>, w: &mut Window, cx: &mut App| {
            if !controlled {
                MenuBarStore::set_open_group(bar_key, next, cx);
                w.refresh();
            }
            if let Some(ref cb) = on_toggle {
                cb(next, w, cx);
            }
        };
        let set_open = Rc::new(set_open);

        let mut bar = div()
            .h(px(MENU_BAR_HEIGHT))
            .px(px(MENU_BAR_ITEM_MARGIN))
            .flex()
            .items_center()
            .gap(px(2.0 * MENU_BAR_ITEM_MARGIN));

        let mut open_flyout: Option<(usize, u64, f32, f32, f32, Vec<MenuFlyoutEntry>, ElementId)> =
            None;

        for (gi, group) in self.groups.into_iter().enumerate() {
            let is_open = open_group == Some(gi);
            let btn_id = ElementId::Name(format!("{id_str}-mb-{gi}").into());
            let btn_key = anim_key(&btn_id);
            let mf_id = ElementId::Name(format!("{id_str}-mf-{gi}").into());
            let mf_key = anim_key(&mf_id);

            let pressed = FluentAnimator::global(cx)
                .controls
                .get(&btn_key)
                .map(|c| c.pressed)
                .unwrap_or(false);
            let popup_anim =
                step_popup_open_progress(mf_key, is_open, PopupAnimStyle::Menu, window, cx);

            let set_click = set_open.clone();
            let set_hover = set_open.clone();
            let any_open = open_group.is_some();
            let next_click = if is_open { None } else { Some(gi) };

            let inner_bg = if pressed || is_open {
                open_bg
            } else {
                gpui::transparent_black()
            };

            let mut btn = div()
                .id(btn_id)
                .relative()
                .h(px(MENU_BAR_ITEM_H))
                .p(px(1.0))
                .flex()
                .items_center()
                .child(anchor_bounds_tracker(btn_key))
                .child(
                    div()
                        .h_full()
                        .px(px(MENU_BAR_ITEM_PAD_H - 1.0))
                        .rounded(px(metrics::CORNER_RADIUS))
                        .bg(inner_bg)
                        .when(!is_open && !pressed, |d| d.hover(move |s| s.bg(hover_bg)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(MENU_BAR_ITEM_FONT))
                        .text_color(text_primary)
                        .whitespace_nowrap()
                        .child(group.title),
                )
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(btn_key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(btn_key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(btn_key, false, w, cx);
                })
                .on_click(move |_, w, cx| {
                    let store = MenuBarStore::ensure(cx);
                    let st = store.flyouts.entry(bar_key).or_default();
                    st.keyboard_index = None;
                    st.keyboard_focus = false;
                    set_click(next_click, w, cx);
                });

            // Hover-switching between top-level menus when any menu is open (`flux_menu_bar.c:59-64`)
            if any_open && !is_open {
                btn = btn.on_hover(move |hovered, w, cx| {
                    if *hovered {
                        let store = MenuBarStore::ensure(cx);
                        let st = store.flyouts.entry(bar_key).or_default();
                        st.keyboard_index = None;
                        st.keyboard_focus = false;
                        set_hover(Some(gi), w, cx);
                    }
                });
            }

            bar = bar.child(btn);

            if let Some((eased, _)) = popup_anim {
                let est_w = MenuFlyout::measured_width(&group.items);
                let est_h = MenuFlyout::estimated_height(&group.items);
                open_flyout = Some((gi, btn_key, est_w, est_h, eased, group.items, mf_id));
            }
        }

        let bar_anchor_key = anim_key(&ElementId::Name(format!("{id_str}-bar-bounds").into()));
        let mut root = div()
            .id(self.id)
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .child(anchor_bounds_tracker(bar_anchor_key))
                    .child(bar),
            );

        if let Some((gi, btn_key, est_w, est_h, eased, items, mf_id)) = open_flyout {
            if let Some(anchor) = FluentAnimator::anchor_bounds(btn_key, cx) {
                let bar_bounds = FluentAnimator::anchor_bounds(bar_anchor_key, cx);
                let pos = compute_popup_position(
                    anchor,
                    est_w,
                    est_h,
                    PopupPlacement::BottomEdgeLeft,
                    window.viewport_size(),
                );
                let upward = pos.final_placement.is_top();
                let reveal = eval_popup_menu_frame_directed(est_h, eased, upward);
                let draw_y = if upward && eased < 0.999 {
                    pos.y + (est_h - reveal.visible_h)
                } else {
                    pos.y
                };

                let (kb_idx, kb_focus, existing_fh) = {
                    let store = MenuBarStore::ensure(cx);
                    let st = store.flyouts.entry(bar_key).or_default();
                    (
                        st.keyboard_index,
                        st.keyboard_focus,
                        st.focus_handle.clone(),
                    )
                };
                let focus_handle = match existing_fh {
                    Some(fh) => fh,
                    None => {
                        let fh = cx.focus_handle();
                        MenuBarStore::ensure(cx)
                            .flyouts
                            .entry(bar_key)
                            .or_default()
                            .focus_handle = Some(fh.clone());
                        fh
                    }
                };
                if !focus_handle.is_focused(window) {
                    window.focus(&focus_handle, cx);
                }

                let entries_for_key = items.clone();
                let set_close_sel = set_open.clone();
                let on_sel_click = on_select.clone();
                let mut mf = MenuFlyout::new(mf_id, items)
                    .width(est_w)
                    .upward(upward)
                    .progress(eased)
                    .keyboard_highlight(kb_idx, kb_focus, Some(bar_key));
                mf = mf.on_select(move |ii, w, cx| {
                    set_close_sel(None, w, cx);
                    if let Some(ref cb) = on_sel_click {
                        cb(gi, ii, w, cx);
                    }
                });

                let set_dismiss = set_open.clone();
                let set_key = set_open.clone();
                let on_sel_key = on_select;
                let popup_wrap = div()
                    .track_focus(&focus_handle)
                    .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                        let key = ev.keystroke.key.as_str();
                        match key {
                            "down" => {
                                let next = {
                                    let store = MenuBarStore::ensure(cx);
                                    let st = store.flyouts.entry(bar_key).or_default();
                                    st.keyboard_index =
                                        find_next_enabled(&entries_for_key, st.keyboard_index, 1);
                                    st.keyboard_focus = true;
                                    st.keyboard_index
                                };
                                if next.is_some() {
                                    w.refresh();
                                }
                                cx.stop_propagation();
                            }
                            "up" => {
                                let next = {
                                    let store = MenuBarStore::ensure(cx);
                                    let st = store.flyouts.entry(bar_key).or_default();
                                    st.keyboard_index =
                                        find_next_enabled(&entries_for_key, st.keyboard_index, -1);
                                    st.keyboard_focus = true;
                                    st.keyboard_index
                                };
                                if next.is_some() {
                                    w.refresh();
                                }
                                cx.stop_propagation();
                            }
                            "home" => {
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = first_enabled(&entries_for_key);
                                st.keyboard_focus = true;
                                w.refresh();
                                cx.stop_propagation();
                            }
                            "end" => {
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = last_enabled(&entries_for_key);
                                st.keyboard_focus = true;
                                w.refresh();
                                cx.stop_propagation();
                            }
                            "left" if group_count > 1 => {
                                let prev_gi = (gi + group_count - 1) % group_count;
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = None;
                                st.keyboard_focus = true;
                                set_key(Some(prev_gi), w, cx);
                                cx.stop_propagation();
                            }
                            "right" if group_count > 1 => {
                                let next_gi = (gi + 1) % group_count;
                                let store = MenuBarStore::ensure(cx);
                                let st = store.flyouts.entry(bar_key).or_default();
                                st.keyboard_index = None;
                                st.keyboard_focus = true;
                                set_key(Some(next_gi), w, cx);
                                cx.stop_propagation();
                            }
                            "enter" | "space" => {
                                let cur = MenuBarStore::ensure(cx)
                                    .flyouts
                                    .get(&bar_key)
                                    .and_then(|s| s.keyboard_index);
                                if let Some(ii) = cur {
                                    set_key(None, w, cx);
                                    if let Some(ref cb) = on_sel_key {
                                        cb(gi, ii, w, cx);
                                    }
                                }
                                cx.stop_propagation();
                            }
                            "escape" => {
                                set_key(None, w, cx);
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    })
                    .on_mouse_down_out(move |ev, w, cx| {
                        if anchor.contains(&ev.position)
                            || bar_bounds.is_some_and(|b| b.contains(&ev.position))
                        {
                            return;
                        }
                        set_dismiss(None, w, cx);
                    })
                    .child(mf);

                root = root.child(
                    deferred(
                        anchored()
                            .position(point(px(pos.x), px(draw_y)))
                            .snap_to_window()
                            .child(popup_wrap),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }
        root
    }
}

pub fn menu_bar(id: impl Into<ElementId>, groups: Vec<MenuBarGroup>) -> MenuBar {
    MenuBar::new(id, groups)
}

trait DivWhenExt: Sized {
    fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond { f(self) } else { self }
    }
}

impl<T> DivWhenExt for T {}
