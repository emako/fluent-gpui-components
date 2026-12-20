use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseUpEvent, ParentElement, RenderOnce, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, px,
};

use crate::controls::interaction::click_target;
use crate::controls::primitives::{
    PopupAnimStyle, PopupPlacement, anchor_bounds_tracker, compute_combo_centered_layout,
    compute_popup_position, control_chrome_layer, eval_popup_split_frame, step_popup_open_progress,
    textbox_chrome_layer,
};
use crate::controls::scroll_bar::scroll_bar;
use crate::controls::scroll_viewer::scroll_event_delta;
use crate::controls::text_input::TextInputState;

use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// WinUI 3 `ComboBox` with exact 28-frame Down-Chevron bounce, editable input support,
/// and WinUI 3 `FLUX_POPUP_ANIM_SPLIT` bidirectional clip-reveal overlay animation.
#[derive(IntoElement)]
pub struct ComboBox {
    id: ElementId,
    header: Option<SharedString>,
    placeholder: SharedString,
    items: Vec<SharedString>,
    selected: Option<usize>,
    open: bool,
    enabled: bool,
    width: Option<f32>,
    editable_state: Option<Entity<TextInputState>>,
    on_toggle: Option<BoolCallback>,
    on_select: Option<IndexCallback>,
    on_submit: Option<Rc<dyn Fn(SharedString, &mut Window, &mut App)>>,
}

impl ComboBox {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            header: None,
            placeholder: SharedString::from("Select an option"),
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            open: false,
            enabled: true,
            width: None,
            editable_state: None,
            on_toggle: None,
            on_select: None,
            on_submit: None,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn selected(mut self, idx: Option<usize>) -> Self {
        self.selected = idx;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn editable(mut self, state: Entity<TextInputState>) -> Self {
        self.editable_state = Some(state);
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const CB_ROW_H: f32 = 36.0;
        const CB_CONTENT_MARGIN_Y: f32 = 4.0;
        const CB_MAX_HEIGHT: f32 = 360.0;

        let key = anim_key(&self.id);
        let popup_key = anim_key(&ElementId::Name(format!("{}-popup", self.id).into()));
        let theme = cx.fluent_theme();
        let is_dark = theme.is_dark();
        let colors = theme.colors.clone();
        let id_str = self.id.to_string();
        let (hovered, pressed) = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .map(|c| (c.hovered, c.pressed))
            .unwrap_or((false, false));

        let bounce_y = FluentAnimator::step_down_chevron(key, self.enabled, window, cx);
        let popup_anim = step_popup_open_progress(
            popup_key,
            self.open && self.enabled,
            PopupAnimStyle::Split,
            window,
            cx,
        );

        let is_editable = self.editable_state.is_some();
        let (edit_text, edit_cursor, edit_focused) = if let Some(ref st) = self.editable_state {
            let s = st.read(cx);
            let fh = s.focus_handle(cx);
            (
                s.text().to_string(),
                s.cursor(),
                fh.is_focused(window) && window.is_window_active(),
            )
        } else {
            (String::new(), 0, false)
        };

        let display = self
            .selected
            .and_then(|i| self.items.get(i).cloned())
            .unwrap_or_else(|| self.placeholder.clone());
        let is_placeholder = self.selected.is_none();

        let (target_bg, use_elevation, fg) = if !self.enabled {
            (colors.ctrl_fill_disabled, false, colors.text_disabled)
        } else if is_editable && edit_focused {
            (colors.ctrl_fill_input_active, false, colors.text_primary)
        } else if pressed {
            (
                colors.ctrl_fill_tertiary,
                false,
                if is_placeholder {
                    colors.text_tertiary
                } else {
                    colors.text_secondary
                },
            )
        } else if hovered {
            (
                colors.ctrl_fill_secondary,
                true,
                if is_placeholder {
                    colors.text_secondary
                } else {
                    colors.text_primary
                },
            )
        } else {
            (
                colors.ctrl_fill_default,
                true,
                if is_placeholder {
                    colors.text_secondary
                } else {
                    colors.text_primary
                },
            )
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);
        let chevron_fg = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let subtle_hover = colors.subtle_fill_secondary;
        let accent = colors.accent_default;

        let next_open = !self.open;
        let on_toggle = self.on_toggle;

        let chrome = if is_editable {
            textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                edit_focused,
                colors.clone(),
            )
        } else {
            control_chrome_layer(
                bg,
                colors.ctrl_stroke_default,
                metrics::CORNER_RADIUS,
                use_elevation,
                false,
                is_dark,
                colors.clone(),
            )
        };

        let mut trigger = div()
            .id(ElementId::Name(format!("{id_str}-trigger").into()))
            .relative()
            .h(px(32.0))
            .min_w(px(if is_editable { 180.0 } else { 80.0 }))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(14.0))
            .text_color(fg)
            .child(chrome)
            .child(anchor_bounds_tracker(key));

        if let Some(w) = self.width {
            trigger = trigger.w(px(w));
        }

        if let Some(ref edit_state) = self.editable_state {
            let focus_handle = edit_state.read(cx).focus_handle(cx);
            let is_empty = edit_text.is_empty();
            let caret_visible = FluentAnimator::step_caret_blink(
                key,
                edit_focused && self.enabled,
                edit_cursor,
                window,
                cx,
            );
            let caret = || {
                div()
                    .relative()
                    .w(px(0.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(1.5))
                            .h(px(16.0))
                            .bg(accent),
                    )
            };
            let text_content = if is_empty {
                div()
                    .relative()
                    .flex_1()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .children(caret_visible.then(caret))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(if self.enabled {
                                colors.text_secondary
                            } else {
                                colors.text_disabled
                            })
                            .whitespace_nowrap()
                            .child(self.placeholder.clone()),
                    )
            } else {
                let safe_cursor = if edit_text.is_char_boundary(edit_cursor) {
                    edit_cursor
                } else {
                    edit_text.len()
                };
                let before = edit_text[..safe_cursor].to_string();
                let after = edit_text[safe_cursor..].to_string();
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .text_size(px(14.0))
                    .text_color(if self.enabled {
                        colors.text_primary
                    } else {
                        colors.text_disabled
                    })
                    .whitespace_nowrap()
                    .child(before)
                    .children(caret_visible.then(caret))
                    .child(after)
            };

            let state_for_focus = edit_state.clone();
            let state_for_key = edit_state.clone();
            let items_for_key = self.items.clone();
            let on_select_key = self.on_select.clone();
            let on_submit_key = self.on_submit.clone();
            let on_toggle_key = on_toggle.clone();
            let is_open_now = self.open;

            let mut editor_zone = div()
                .id(ElementId::Name(format!("{id_str}-editor").into()))
                .flex_1()
                .h_full()
                .pl(px(12.0))
                .pr(px(4.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .child(text_content);

            if self.enabled {
                editor_zone = editor_zone
                    .track_focus(&focus_handle)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        let fh = state_for_focus.read(cx).focus_handle(cx);
                        w.focus(&fh, cx);
                    })
                    .on_key_down(
                        move |ev: &KeyDownEvent, w, cx| match ev.keystroke.key.as_str() {
                            "enter" => {
                                let text = state_for_key.read(cx).text().trim().to_string();
                                if !text.is_empty() {
                                    if let Some(exact) = items_for_key
                                        .iter()
                                        .position(|it| it.eq_ignore_ascii_case(&text))
                                    {
                                        let matched = items_for_key[exact].clone();
                                        state_for_key.update(cx, |s, cx| {
                                            s.set_text(matched.to_string(), cx);
                                        });
                                        if let Some(ref cb) = on_select_key {
                                            cb(exact, w, cx);
                                        }
                                    } else if let Some(ref cb) = on_submit_key {
                                        cb(SharedString::from(text), w, cx);
                                    }
                                }
                                if is_open_now {
                                    if let Some(ref cb) = on_toggle_key {
                                        cb(false, w, cx);
                                    }
                                }
                            }
                            "escape" => {
                                if is_open_now {
                                    if let Some(ref cb) = on_toggle_key {
                                        cb(false, w, cx);
                                    }
                                }
                            }
                            "down" if !is_open_now => {
                                if let Some(ref cb) = on_toggle_key {
                                    cb(true, w, cx);
                                }
                            }
                            _ => {
                                state_for_key.update(cx, |s, cx| s.handle_key_down(ev, w, cx));
                            }
                        },
                    );
            }

            let on_toggle_btn = on_toggle.clone();
            let mut chevron_btn = div()
                .id(ElementId::Name(format!("{id_str}-drop").into()))
                .w(px(30.0))
                .h(px(24.0))
                .mr(px(4.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    div()
                        .relative()
                        .child(crate::controls::animated_icon::down_icon(
                            bounce_y, chevron_fg, 12.0,
                        )),
                );

            if self.enabled {
                chevron_btn = chevron_btn
                    .hover(move |s| s.bg(subtle_hover))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(key, true, w, cx);
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(key, false, w, cx);
                    });
                if let Some(cb) = on_toggle_btn {
                    chevron_btn = chevron_btn.on_click(move |_, w, cx| cb(next_open, w, cx));
                }
            }

            let state_for_blur = edit_state.clone();
            trigger = trigger.child(editor_zone).child(chevron_btn);

            if self.enabled {
                trigger = trigger
                    .on_hover(move |h, w, cx| FluentAnimator::set_hovered(key, *h, w, cx))
                    .on_mouse_down_out(move |_: &MouseDownEvent, w, cx| {
                        let fh = state_for_blur.read(cx).focus_handle(cx);
                        if fh.is_focused(w) {
                            w.blur(cx);
                        }
                    });
            }
        } else {
            trigger = trigger
                .pl(px(12.0))
                .pr(px(14.0))
                .gap(px(12.0))
                .child(div().overflow_hidden().whitespace_nowrap().child(display))
                .child(
                    div()
                        .relative()
                        .w(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(crate::controls::animated_icon::down_icon(
                            bounce_y, chevron_fg, 12.0,
                        )),
                );

            if self.enabled {
                let on_toggle_click = on_toggle.clone();
                let dismiss = on_toggle.clone();
                let select = self.on_select.clone();
                let count = self.items.len();
                trigger = click_target(trigger, key, window, cx)
                    .role(gpui::Role::ComboBox)
                    .aria_expanded(self.open)
                    .on_key_down(move |ev, w, cx| match ev.keystroke.key.as_str() {
                        "escape" | "tab" if self.open => {
                            if let Some(cb) = &dismiss {
                                cb(false, w, cx);
                            }
                            if ev.keystroke.key == "escape" {
                                cx.stop_propagation();
                            }
                        }
                        direction @ ("up" | "down") if count > 0 => {
                            let next = match (self.selected, direction) {
                                (Some(i), "up") => i.saturating_sub(1),
                                (Some(i), _) => i.saturating_add(1),
                                (None, _) => 0,
                            }
                            .min(count - 1);
                            if let Some(cb) = &select
                                && Some(next) != self.selected
                            {
                                cb(next, w, cx);
                            }
                            cx.stop_propagation();
                        }
                        _ => {}
                    });
                if let Some(cb) = on_toggle_click {
                    trigger = trigger.on_click(move |_, w, cx| cb(next_open, w, cx));
                }
            }
        }

        let mut root = div().id(self.id).relative().flex().flex_col().gap(px(4.0));
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .text_size(px(13.0))
                    .text_color(colors.text_primary)
                    .child(header),
            );
        }

        let mut anchor_wrap = div().relative().child(trigger);

        if let Some((eased, closing)) = popup_anim {
            if let Some(anchor) = FluentAnimator::anchor_bounds(key, cx) {
                let viewport = window.viewport_size();
                let item_count = self.items.len();
                let max_chars = self
                    .items
                    .iter()
                    .map(|s| s.chars().count())
                    .max()
                    .unwrap_or(6);
                let anchor_w = f32::from(anchor.size.width).max(80.0);
                let est_w = (max_chars as f32 * 8.2 + 44.0).clamp(80.0, 280.0);
                let popup_w = self.width.unwrap_or(anchor_w).max(anchor_w).max(est_w);

                let (popup_x, popup_y, full_h, offset_from_center, scroll_y) =
                    if !is_editable && item_count > 0 {
                        let cl = compute_combo_centered_layout(
                            self.selected,
                            item_count,
                            CB_ROW_H,
                            anchor,
                            popup_w,
                            viewport,
                        );
                        (cl.x, cl.y, cl.height, cl.offset_from_center, cl.scroll_y)
                    } else {
                        let raw_h = 2.0 * CB_CONTENT_MARGIN_Y + item_count as f32 * CB_ROW_H + 2.0;
                        let h = raw_h.min(CB_MAX_HEIGHT).max(40.0);
                        let pos = compute_popup_position(
                            anchor,
                            popup_w,
                            h,
                            PopupPlacement::BottomEdgeLeft,
                            viewport,
                        );
                        let off = if pos.final_placement.is_top() {
                            h * 0.5 - 16.0
                        } else {
                            -h * 0.5 + 16.0
                        };
                        (pos.x, pos.y, h, off, 0.0)
                    };

                let scroll_handle = FluentAnimator::popup_scroll_handle(popup_key, cx);
                if eased < 0.02 {
                    scroll_handle.set_offset(point(px(0.0), px(-scroll_y)));
                }
                let _ = FluentAnimator::step_scroll(popup_key, window, cx);

                let split = eval_popup_split_frame(
                    full_h,
                    f32::from(anchor.size.height).max(32.0),
                    offset_from_center,
                    eased,
                    false,
                    closing,
                );

                let on_select = self.on_select;
                let edit_state_pick = self.editable_state.clone();
                let selected = self.selected;
                let text_primary = colors.text_primary;
                let prefix_match_idx = if is_editable && !edit_text.trim().is_empty() {
                    let q = edit_text.trim().to_ascii_lowercase();
                    self.items
                        .iter()
                        .position(|it| it.to_ascii_lowercase().starts_with(&q))
                } else {
                    None
                };

                let mut items_wrap = div()
                    .w_full()
                    .min_h_full()
                    .py(px(CB_CONTENT_MARGIN_Y))
                    .px(px(5.0))
                    .flex()
                    .flex_col()
                    .on_scroll(move |ev: &ScrollEvent, window, cx| {
                        let (dx, dy, smooth) = scroll_event_delta(ev, false, true);
                        if FluentAnimator::scroll_wheel(
                            popup_key, dx, dy, smooth, false, true, window, cx,
                        ) {
                            cx.stop_propagation();
                        }
                    });

                for (i, item) in self.items.into_iter().enumerate() {
                    let is_sel = selected == Some(i);
                    let is_match = !is_sel && prefix_match_idx == Some(i);
                    let cb = on_select.clone();
                    let st_pick = edit_state_pick.clone();
                    let item_text = item.clone();
                    let mut row = div()
                        .id(ElementId::Name(format!("{id_str}-opt-{i}").into()))
                        .h(px(CB_ROW_H - 4.0))
                        .my(px(2.0))
                        .pl(px(0.0))
                        .pr(px(11.0))
                        .rounded(px(3.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .bg(if is_sel || is_match {
                            subtle_hover
                        } else {
                            gpui::transparent_black()
                        })
                        .hover(move |s| s.bg(subtle_hover))
                        .child(div().w(px(3.0)).h(px(16.0)).rounded_full().bg(if is_sel {
                            accent
                        } else {
                            gpui::transparent_black()
                        }))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(text_primary)
                                .whitespace_nowrap()
                                .child(item),
                        );
                    row = row.on_click(move |_, w, cx| {
                        if let Some(ref st) = st_pick {
                            let s_val = item_text.to_string();
                            st.update(cx, |s, cx| s.set_text(s_val, cx));
                        }
                        if let Some(ref cb) = cb {
                            cb(i, w, cx);
                        }
                    });
                    items_wrap = items_wrap.child(row);
                }

                let list_inner = div()
                    .id(ElementId::Name(format!("{id_str}-scroll").into()))
                    .track_scroll(&scroll_handle)
                    .w(px(popup_w))
                    .h(px((full_h - 2.0).max(1.0)))
                    .overflow_y_scroll()
                    .child(items_wrap);

                let raw_content_h = 2.0 * CB_CONTENT_MARGIN_Y + item_count as f32 * CB_ROW_H + 2.0;
                let needs_scrollbar = raw_content_h > full_h + 1.0;

                let mut list_container = div()
                    .relative()
                    .top(px(-split.visible_top))
                    .w_full()
                    .h(px((full_h - 2.0).max(1.0)))
                    .child(list_inner);

                if needs_scrollbar {
                    list_container = list_container.child(
                        scroll_bar(ElementId::Name(format!("{id_str}-vscroll").into()))
                            .horizontal(false)
                            .overlay(true)
                            .scroll_key(popup_key)
                            .scroll_handle(
                                scroll_handle.clone(),
                                raw_content_h - 2.0,
                                (full_h - 2.0).max(1.0),
                            ),
                    );
                }

                let mut popup_shell = div()
                    .id(ElementId::Name(format!("{id_str}-popup-shell").into()))
                    .occlude()
                    .w(px(popup_w))
                    .h(px(split.visible_h.max(1.0)))
                    .opacity(split.opacity)
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .bg(colors.flyout_background)
                    .border_1()
                    .border_color(colors.flyout_border)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(list_container);

                if let Some(on_dismiss) = on_toggle {
                    popup_shell = popup_shell.on_mouse_down_out(move |_, w, cx| {
                        on_dismiss(false, w, cx);
                    });
                }

                anchor_wrap = anchor_wrap.child(
                    deferred(
                        anchored()
                            .position(point(px(popup_x), px(popup_y + split.visible_top)))
                            .snap_to_window()
                            .child(popup_shell),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }

        root.child(anchor_wrap)
    }
}

pub fn combo_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ComboBox {
    ComboBox::new(id, items)
}
