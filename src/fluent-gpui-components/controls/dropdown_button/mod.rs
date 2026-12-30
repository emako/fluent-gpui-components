use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, ElementId, Global, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, px,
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
    preview_width: Option<f32>,
    id: ElementId,
    click_mode: crate::ClickMode,
    content: Option<gpui::AnyElement>,
    focus: Option<gpui::FocusHandle>,
    label: SharedString,
    icon: Option<SharedString>,
    command: Option<crate::FluentCommand>,
    enabled: bool,
    on_click: Option<ClickCallback>,
    menu_entries: Option<Vec<MenuFlyoutEntry>>,
    flyout: Option<crate::Flyout>,
    on_select: Option<IndexCallback>,
}

impl DropDownButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            preview_width: None,
            click_mode: Default::default(),
            content: None,
            focus: None,
            label: label.into(),
            icon: None,
            command: None,
            enabled: true,
            on_click: None,
            menu_entries: None,
            flyout: None,
            on_select: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn click_mode(mut self, mode: crate::ClickMode) -> Self {
        self.click_mode = mode;
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
    pub(crate) fn color_preview(mut self, width: f32) -> Self {
        self.preview_width = Some(width);
        self
    }
    pub fn focus_handle(mut self, handle: gpui::FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }
    pub fn command(mut self, command: crate::FluentCommand) -> Self {
        self.command = Some(command);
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
    pub fn flyout(mut self, flyout: crate::Flyout) -> Self {
        self.flyout = Some(flyout);
        self
    }
    pub fn menu_items(mut self, entries: Vec<MenuFlyoutEntry>) -> Self {
        self.menu_entries = Some(entries);
        self
    }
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.enabled &= self.command.as_ref().is_none_or(|cmd| cmd.can_execute(cx));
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
        let has_menu = self.menu_entries.is_some() && self.flyout.is_none();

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

        if let Some(width) = self.preview_width {
            btn = btn
                .w(px(width))
                .pl(px(6.))
                .pr(px(7.))
                .py(px(5.))
                .gap(px(9.))
                .h(px(33.));
        }
        if has_menu {
            btn = btn.child(anchor_bounds_tracker(key));
        }

        btn = btn.role(gpui::Role::Button);
        if !self.label.is_empty() {
            btn = btn.aria_label(self.label.clone())
        }
        if has_menu {
            btn = btn.aria_expanded(self.enabled && DropDownMenuStore::is_open(key, cx))
        }
        if let Some(icon) = self.icon {
            btn = btn.child(font_icon(icon).size(16.0).color(fg));
        }
        btn = btn
            .child(
                self.content
                    .unwrap_or_else(|| self.label.into_any_element()),
            )
            .child(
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

        if self.enabled {
            let action = super::button::Activation {
                key,
                focus: self.focus,
                mode: self.click_mode,
                command: self.command.clone(),
                callback: Some(Rc::new(move |w, cx| {
                    if has_menu {
                        let next = !DropDownMenuStore::is_open(key, cx);
                        DropDownMenuStore::set_open(key, next, cx);
                        w.refresh()
                    }
                    if let Some(cb) = &self.on_click {
                        cb(w, cx)
                    }
                })),
            };
            let mut flyout = self.flyout;
            let opener = flyout.as_mut().map(|f| f.keyboard_opener(key, window, cx));
            btn = btn.on_key_down(move |ev, w, cx| {
                if (has_menu || opener.is_some())
                    && matches!(ev.keystroke.key.as_str(), "down" | "f4" | "escape")
                {
                    let open = ev.keystroke.key != "escape";
                    if open
                        && self
                            .command
                            .as_ref()
                            .is_some_and(|cmd| !cmd.can_execute(cx))
                    {
                        return;
                    }
                    if has_menu {
                        DropDownMenuStore::set_open(key, open, cx);
                    } else if let Some(f) = &opener
                        && open
                    {
                        f(w, cx)
                    } else {
                        return;
                    }
                    cx.stop_propagation();
                    w.refresh()
                }
            });
            if let Some(flyout) = flyout {
                return flyout.action_trigger(btn, action).into_any_element();
            }
            btn = action.bind(btn, None, window, cx)
        } else {
            if has_menu && DropDownMenuStore::is_open(key, cx) {
                DropDownMenuStore::set_open(key, false, cx)
            }
            btn = btn.a11y_synthetic_children(|t| t.parent_node().set_disabled());
        }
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
                let previous =
                    window.use_keyed_state(("dropdown-return", key), cx, |w, cx| w.focused(cx));
                let close = move |w: &mut Window, cx: &mut App| {
                    DropDownMenuStore::set_open(key, false, cx);
                    if let Some(fh) = previous.read(cx).clone() {
                        w.focus(&fh, cx);
                    }
                    w.refresh();
                };
                let dismiss = close.clone();
                let mf = MenuFlyout::new(fly_id, entries)
                    .width(fly_w)
                    .upward(upward)
                    .progress(eased)
                    .on_dismiss(dismiss)
                    .on_select(move |idx, w, cx| {
                        close(w, cx);
                        if let Some(cb) = &self.on_select {
                            cb(idx, w, cx);
                        }
                    });
                let popup_wrap = div()
                    .occlude()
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
