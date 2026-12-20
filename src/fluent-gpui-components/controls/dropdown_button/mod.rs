use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, ElementId, Global, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, anchored, deferred, div, point, px,
};

use crate::controls::menu_flyout::{MenuFlyout, MenuFlyoutEntry};
use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_popup_position,
    control_chrome_layer, eval_popup_menu_frame_directed, step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{FluentAnimator, anim_key, lerp_color};
use crate::theme::{ActiveFluentTheme, metrics};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(Default)]
struct DropDownMenuStore {
    open: HashMap<u64, bool>,
}

impl Global for DropDownMenuStore {}

impl DropDownMenuStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn is_open(key: u64, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|s| s.open.get(&key).copied())
            .unwrap_or(false)
    }

    fn set_open(key: u64, open: bool, cx: &mut App) {
        Self::ensure(cx).open.insert(key, open);
    }
}

/// WinUI 3 `DropDownButton` ported 1-to-1 from `flux_button_record.c::flux_rec_build_dropdown`
/// and `flux_host_menu.c`, with animated down-chevron bounce and optional integrated `MenuFlyout`.
#[derive(IntoElement)]
pub struct DropDownButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    enabled: bool,
    on_click: Option<ClickCallback>,
    menu_entries: Option<Vec<MenuFlyoutEntry>>,
    on_select: Option<IndexCallback>,
}

impl DropDownButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            enabled: true,
            on_click: None,
            menu_entries: None,
            on_select: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Attach an integrated `MenuFlyout` that opens beneath the button with exact C
    /// `flux_host_menu.c` placement (`PopupPlacement::Bottom`) and 250ms menu reveal.
    pub fn menu(
        mut self,
        entries: Vec<MenuFlyoutEntry>,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu_entries = Some(entries);
        self.on_select = Some(Rc::new(on_select));
        self
    }
}

impl RenderOnce for DropDownButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let id_str = self.id.to_string();
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let pressed = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| c.pressed)
            .unwrap_or(false);
        let st = FluentAnimator::step_control_states(key, self.enabled, false, false, window, cx);
        let bounce_y = FluentAnimator::step_down_chevron(key, self.enabled, window, cx);

        let bg = if !self.enabled {
            colors.ctrl_fill_disabled
        } else {
            lerp_color(
                lerp_color(
                    colors.ctrl_fill_default,
                    colors.ctrl_fill_secondary,
                    st.hover,
                ),
                colors.ctrl_fill_tertiary,
                st.press,
            )
        };
        let fg = if !self.enabled {
            colors.text_disabled
        } else if pressed {
            colors.text_secondary
        } else {
            colors.text_primary
        };
        let chev_color = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let use_elevation = self.enabled && !pressed;
        let has_menu = self.menu_entries.is_some();

        let mut btn = div()
            .id(self.id)
            .relative()
            .min_h(px(32.0))
            .px(px(metrics::BTN_PAD_LEFT))
            .pt(px(metrics::BTN_PAD_TOP))
            .pb(px(metrics::BTN_PAD_BOTTOM))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .gap(px(metrics::BTN_CONTENT_GAP))
            .text_size(px(metrics::FONT_SIZE_DEFAULT))
            .text_color(fg)
            .flex_shrink_0()
            .child(control_chrome_layer(
                bg,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                use_elevation,
                false,
                is_dark,
                colors,
            ));

        if has_menu {
            btn = btn.child(anchor_bounds_tracker(key));
        }

        if self.enabled {
            let on_click = self.on_click;
            btn = btn
                .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(key, false, w, cx);
                })
                .on_click(move |_, w, cx| {
                    if has_menu {
                        let next = !DropDownMenuStore::is_open(key, cx);
                        DropDownMenuStore::set_open(key, next, cx);
                        w.refresh();
                    }
                    if let Some(ref cb) = on_click {
                        cb(w, cx);
                    }
                });
        }
        if let Some(icon) = self.icon {
            btn = btn.child(font_icon(icon).size(16.0).color(fg));
        }
        btn = btn.child(self.label).child(
            div()
                .relative()
                .w(px(12.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::controls::animated_icon::down_icon(
                    bounce_y, chev_color, 12.0,
                )),
        );

        let Some(entries) = self.menu_entries else {
            return btn.into_any_element();
        };

        let is_open = self.enabled && DropDownMenuStore::is_open(key, cx);
        let fly_id = ElementId::Name(format!("{id_str}-flyout").into());
        let fly_key = anim_key(&fly_id);
        let popup_anim =
            step_popup_open_progress(fly_key, is_open, PopupAnimStyle::Menu, window, cx);

        let mut wrap = div().relative().flex().items_center().child(btn);
        if let Some((eased, _)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let fly_w = MenuFlyout::measured_width(&entries);
                let fly_h = MenuFlyout::estimated_height(&entries);
                let pos = compute_popup_position(
                    anchor,
                    fly_w,
                    fly_h,
                    PopupPlacement::Bottom,
                    window.viewport_size(),
                );
                let upward = pos.final_placement.is_top();
                let reveal = eval_popup_menu_frame_directed(fly_h, eased, upward);
                let draw_y = if upward && eased < 0.999 {
                    pos.y + (fly_h - reveal.visible_h)
                } else {
                    pos.y
                };
                let on_select = self.on_select;
                let mut mf = MenuFlyout::new(fly_id, entries)
                    .width(fly_w)
                    .upward(upward)
                    .progress(eased);
                if let Some(cb) = on_select {
                    mf = mf.on_select(move |idx, w, cx| {
                        DropDownMenuStore::set_open(key, false, cx);
                        cb(idx, w, cx);
                        w.refresh();
                    });
                }
                let popup_wrap = div()
                    .on_mouse_down_out(move |ev, w, cx| {
                        if anchor.contains(&ev.position) {
                            return;
                        }
                        DropDownMenuStore::set_open(key, false, cx);
                        w.refresh();
                    })
                    .child(mf);
                wrap = wrap.child(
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
        wrap.into_any_element()
    }
}

pub fn dropdown_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> DropDownButton {
    DropDownButton::new(id, label)
}
