use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, ElementId, Entity, Focusable, Font,
    FontFeatures, FontStyle, FontWeight, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, ShapedLine, SharedString, StatefulInteractiveElement, Styled, TextAlign, TextRun,
    Window, canvas, div, point, px, quad,
};

use crate::controls::primitives::textbox_chrome_layer;
use crate::controls::text_input::{
    TextInputState, pb_build_mask, pb_mask_offset_to_original, pb_original_offset_to_mask,
    scroll_x_into_view,
};
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics};
use crate::typography::UI_FONT_FAMILY;

// Exact WinUI 3 / `vendor/fluxent` TextBox & PasswordBox metrics
// (`tb_metrics.h:6-24`, `flux_textbox_record.c:399-402, 482-510, 582-631`).
pub(crate) const TB_HEIGHT: f32 = 32.0;
pub(crate) const TB_FONT_SIZE: f32 = 14.0;
pub(crate) const TB_LINE_HEIGHT: f32 = 20.0;
pub(crate) const TB_ACTION_BTN_W: f32 = 30.0;
pub(crate) const TB_SUGGEST_CLEAR_W: f32 = 32.0;
pub(crate) const PB_REVEAL_BTN_W: f32 = TB_ACTION_BTN_W;

type TextCallback = Rc<dyn Fn(String, &mut Window, &mut App)>;
type SimpleCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type KeyIntercept = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App) -> bool>;
type BlurGuard = Rc<dyn Fn(gpui::Point<Pixels>, &App) -> bool>;

#[derive(Default)]
struct TextBoxViewportStore {
    viewports: HashMap<u64, Bounds<Pixels>>,
    was_focused: HashMap<u64, bool>,
}

impl Global for TextBoxViewportStore {}

impl TextBoxViewportStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    pub(crate) fn set_viewport(key: u64, bounds: Bounds<Pixels>, cx: &mut App) {
        Self::ensure(cx).viewports.insert(key, bounds);
    }

    pub(crate) fn viewport(key: u64, cx: &App) -> Option<Bounds<Pixels>> {
        cx.try_global::<Self>()
            .and_then(|s| s.viewports.get(&key).copied())
    }

    pub(crate) fn sync_focus(key: u64, focused: bool, cx: &mut App) -> bool {
        let store = Self::ensure(cx);
        let prev = store.was_focused.insert(key, focused).unwrap_or(false);
        prev && !focused
    }
}

pub(crate) fn shape_input_line(
    window: &Window,
    text: &str,
    font_size: f32,
    color: Hsla,
) -> ShapedLine {
    let font = Font {
        family: SharedString::from(UI_FONT_FAMILY),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };
    let run = TextRun {
        len: text.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(font_size),
        &[run],
        None,
    )
}

/// Hit-test a window-space X coordinate into a UTF-8 byte offset within `raw_text`,
/// accounting for `scroll_offset_x` and optional PasswordBox `●` masking.
pub(crate) fn hit_test_input_x(
    window: &Window,
    viewport_x: f32,
    scroll_offset_x: f32,
    pointer_x: f32,
    raw_text: &str,
    masked: bool,
) -> usize {
    if raw_text.is_empty() {
        return 0;
    }
    let display = if masked {
        pb_build_mask(raw_text)
    } else {
        raw_text.to_string()
    };
    let shaped = shape_input_line(window, &display, TB_FONT_SIZE, gpui::black());
    let text_x = (pointer_x - viewport_x + scroll_offset_x).max(0.0);
    let display_idx = shaped.closest_index_for_x(px(text_x));
    if masked {
        pb_mask_offset_to_original(raw_text, display_idx)
    } else {
        display_idx.min(raw_text.len())
    }
}

/// Paint single-line text content, WinUI 3 `0x66`-alpha selection rect, placeholder, and
/// `1px` `text_primary` blinking caret clipped cleanly to `bounds` (`flux_textbox_record.c:180-456`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_input_viewport(
    bounds: Bounds<Pixels>,
    raw_text: &str,
    placeholder: &str,
    cursor: usize,
    sel_start: usize,
    sel_end: usize,
    scroll_offset_x: f32,
    masked: bool,
    focused: bool,
    readonly: bool,
    caret_visible: bool,
    text_color: Hsla,
    placeholder_color: Hsla,
    selection_color: Hsla,
    caret_color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let bx = f32::from(bounds.origin.x);
    let by = f32::from(bounds.origin.y);
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }

    let text_y = by + (bh - TB_LINE_HEIGHT) * 0.5;

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        if raw_text.is_empty() {
            if !placeholder.is_empty() {
                let shaped = shape_input_line(window, placeholder, TB_FONT_SIZE, placeholder_color);
                let _ = shaped.paint(
                    point(px(bx), px(text_y)),
                    px(TB_LINE_HEIGHT),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if focused && !readonly && caret_visible {
                let caret_h = (TB_FONT_SIZE * 1.2).round();
                let caret_y = by + (bh - caret_h) * 0.5;
                window.paint_quad(quad(
                    Bounds::from_corners(
                        point(px(bx), px(caret_y)),
                        point(px(bx + 1.0), px(caret_y + caret_h)),
                    ),
                    Corners::default(),
                    caret_color,
                    Edges::default(),
                    gpui::transparent_black(),
                    BorderStyle::Solid,
                ));
            }
            return;
        }

        let display = if masked {
            pb_build_mask(raw_text)
        } else {
            raw_text.to_string()
        };
        let (d_cursor, d_sel_s, d_sel_e) = if masked {
            (
                pb_original_offset_to_mask(raw_text, cursor),
                pb_original_offset_to_mask(raw_text, sel_start),
                pb_original_offset_to_mask(raw_text, sel_end),
            )
        } else {
            (
                cursor.min(display.len()),
                sel_start.min(display.len()),
                sel_end.min(display.len()),
            )
        };

        let shaped = shape_input_line(window, &display, TB_FONT_SIZE, text_color);

        // Selection highlight (`tb_selection_fill`: accent_default with alpha 0x66 / 40%)
        if focused && d_sel_s != d_sel_e {
            let (lo, hi) = if d_sel_s <= d_sel_e {
                (d_sel_s, d_sel_e)
            } else {
                (d_sel_e, d_sel_s)
            };
            let x0 = (bx - scroll_offset_x + f32::from(shaped.x_for_index(lo))).max(bx);
            let x1 = (bx - scroll_offset_x + f32::from(shaped.x_for_index(hi))).min(bx + bw);
            let sel_h = (TB_FONT_SIZE * 1.25).round();
            let sel_y = by + (bh - sel_h) * 0.5;
            if x1 > x0 {
                window.paint_quad(quad(
                    Bounds::from_corners(
                        point(px(x0), px(sel_y)),
                        point(px(x1), px(sel_y + sel_h)),
                    ),
                    Corners::default(),
                    selection_color,
                    Edges::default(),
                    gpui::transparent_black(),
                    BorderStyle::Solid,
                ));
            }
        }

        // Paint shaped text line at `bx - scroll_offset_x`
        let _ = shaped.paint(
            point(px(bx - scroll_offset_x), px(text_y)),
            px(TB_LINE_HEIGHT),
            TextAlign::Left,
            None,
            window,
            cx,
        );

        // Paint 1px `text_primary` caret when focused, not readonly, and no active selection
        if focused && !readonly && d_sel_s == d_sel_e && caret_visible {
            let raw_cx = bx - scroll_offset_x + f32::from(shaped.x_for_index(d_cursor));
            let caret_x = raw_cx.clamp(bx, (bx + bw - 1.0).max(bx));
            let caret_h = (TB_FONT_SIZE * 1.2).round();
            let caret_y = by + (bh - caret_h) * 0.5;
            window.paint_quad(quad(
                Bounds::from_corners(
                    point(px(caret_x), px(caret_y)),
                    point(px(caret_x + 1.0), px(caret_y + caret_h)),
                ),
                Corners::default(),
                caret_color,
                Edges::default(),
                gpui::transparent_black(),
                BorderStyle::Solid,
            ));
        }
    });
}

/// WinUI 3 `TextBox` & `PasswordBox` ported 1-to-1 from
/// `vendor/fluxent/src/controls/draw/flux_textbox_record.c` and `src/controls/textbox/*`:
/// - Full selection highlight (`accent_default` at 40% alpha), click/drag/double/triple-click selection,
///   word navigation (`Ctrl+Left/Right`), horizontal caret-following scroll, 50-entry Undo/Redo (`Ctrl+Z/Y`).
/// - `1px` `text_primary` caret blinking at `0.5s` phase, hidden while selection is active.
/// - `TextBox`: inline Clear (`Close`) button (`30px` / `32px` in AutoSuggestBox) shown only when focused & non-empty.
/// - `PasswordBox`: `●` (`U+25CF`) masking with press-and-hold Peek reveal (`RedEye`) button shown only when focused & non-empty.
/// - IBeam cursor over text viewport, Arrow cursor over Clear / Reveal / Query action buttons.
#[derive(IntoElement)]
pub struct TextBox {
    id: ElementId,
    state: Entity<TextInputState>,
    header: Option<SharedString>,
    placeholder: SharedString,
    leading_icon: Option<SharedString>,
    trailing_icon: Option<SharedString>,
    preview_text: Option<SharedString>,
    password: bool,
    enabled: bool,
    readonly: bool,
    max_length: Option<usize>,
    suggest_mode: bool,
    width: Option<f32>,
    on_change: Option<TextCallback>,
    on_submit: Option<TextCallback>,
    on_trailing_click: Option<SimpleCallback>,
    key_intercept: Option<KeyIntercept>,
    blur_guard: Option<BlurGuard>,
}

impl TextBox {
    pub fn new(id: impl Into<ElementId>, state: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            state,
            header: None,
            placeholder: SharedString::default(),
            leading_icon: None,
            trailing_icon: None,
            preview_text: None,
            password: false,
            enabled: true,
            readonly: false,
            max_length: None,
            suggest_mode: false,
            width: Some(280.0),
            on_change: None,
            on_submit: None,
            on_trailing_click: None,
            key_intercept: None,
            blur_guard: None,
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

    pub fn leading_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.leading_icon = Some(icon.into());
        self
    }

    pub fn trailing_icon(mut self, icon: impl Into<SharedString>) -> Self {
        let s: SharedString = icon.into();
        self.trailing_icon = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = Some(max_length);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn full_width(mut self) -> Self {
        self.width = None;
        self
    }

    pub fn on_change(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    pub(crate) fn suggest_mode(mut self, suggest: bool) -> Self {
        self.suggest_mode = suggest;
        self
    }

    pub(crate) fn preview_text(mut self, preview: Option<SharedString>) -> Self {
        self.preview_text = preview;
        self
    }

    pub(crate) fn on_trailing_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_trailing_click = Some(Rc::new(f));
        self
    }

    pub(crate) fn key_intercept(
        mut self,
        f: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.key_intercept = Some(Rc::new(f));
        self
    }

    pub(crate) fn blur_guard(
        mut self,
        f: impl Fn(gpui::Point<Pixels>, &App) -> bool + 'static,
    ) -> Self {
        self.blur_guard = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let key = anim_key(&self.id);
        let vp_key = anim_key(&ElementId::Name(format!("{id_str}-vp").into()));
        let clear_id = ElementId::Name(format!("{id_str}-clear").into());
        let clear_key = anim_key(&clear_id);
        let reveal_id = ElementId::Name(format!("{id_str}-reveal").into());
        let reveal_key = anim_key(&reveal_id);
        let trailing_id = ElementId::Name(format!("{id_str}-trailing").into());
        let trailing_key = anim_key(&trailing_id);

        let focus_handle = self.state.read(cx).focus_handle(cx);
        let is_focused =
            self.enabled && focus_handle.is_focused(window) && window.is_window_active();

        // Exact `tb_on_blur`: clear selection & re-mask password when focus leaves.
        if TextBoxViewportStore::sync_focus(key, is_focused, cx) {
            let st_blur = self.state.clone();
            window.defer(cx, move |_w, cx| {
                st_blur.update(cx, |s, cx| s.on_blur(cx));
            });
        }

        let (raw_text, cursor, sel_s, sel_e, scroll_x, revealed) = {
            let s = self.state.read(cx);
            let (ss, se) = s.selection_raw();
            (
                s.text().to_string(),
                s.cursor(),
                ss,
                se,
                s.scroll_offset_x(),
                s.is_password_revealed(),
            )
        };

        let is_preview = self.preview_text.is_some();
        let shown_text = self
            .preview_text
            .as_ref()
            .map(|p| p.to_string())
            .unwrap_or_else(|| raw_text.clone());
        let shown_cursor = if is_preview { shown_text.len() } else { cursor };
        let (shown_sel_s, shown_sel_e) = if is_preview {
            (shown_text.len(), shown_text.len())
        } else {
            (sel_s, sel_e)
        };
        let is_empty = shown_text.is_empty();
        let masked = self.password && !revealed;

        // Keep horizontal scroll synced to caret (`tb_update_scroll`).
        let effective_scroll_x = if let Some(vp) = TextBoxViewportStore::viewport(vp_key, cx) {
            let vis_w = f32::from(vp.size.width);
            if shown_text.is_empty() {
                if scroll_x != 0.0 {
                    let st = self.state.clone();
                    window.defer(cx, move |_, cx| {
                        st.update(cx, |s, _| s.set_scroll_offset_x(0.0));
                    });
                }
                0.0
            } else {
                let disp = if masked {
                    pb_build_mask(&shown_text)
                } else {
                    shown_text.clone()
                };
                let d_cur = if masked {
                    pb_original_offset_to_mask(&shown_text, shown_cursor)
                } else {
                    shown_cursor.min(disp.len())
                };
                let shaped = shape_input_line(window, &disp, TB_FONT_SIZE, gpui::black());
                let caret_x = f32::from(shaped.x_for_index(d_cur));
                let next_scroll =
                    scroll_x_into_view(caret_x, f32::from(shaped.width()), vis_w, scroll_x);
                if (next_scroll - scroll_x).abs() > 0.5 {
                    let st = self.state.clone();
                    window.defer(cx, move |_, cx| {
                        st.update(cx, |s, _| s.set_scroll_offset_x(next_scroll));
                    });
                }
                next_scroll
            }
        } else {
            scroll_x
        };

        let hovered = FluentAnimator::global(cx)
            .controls
            .get(&key)
            .is_some_and(|c| c.hovered);
        let target_bg = if !self.enabled {
            colors.ctrl_fill_disabled
        } else if is_focused {
            colors.ctrl_fill_input_active
        } else if hovered {
            colors.ctrl_fill_secondary
        } else {
            colors.ctrl_fill_default
        };
        let bg =
            FluentAnimator::step_color(key, target_bg, ANIM_FAST_SECS, Easing::OutQuad, window, cx);

        let text_primary = if self.enabled {
            colors.text_primary
        } else {
            colors.text_disabled
        };
        let placeholder_color = if self.enabled {
            colors.text_secondary
        } else {
            colors.text_disabled
        };
        let selection_color = colors.accent_default.opacity(0x66 as f32 / 255.0);
        let caret_visible = FluentAnimator::step_caret_blink(
            key,
            is_focused && !self.readonly && shown_sel_s == shown_sel_e,
            shown_cursor,
            window,
            cx,
        );

        let show_reveal = self.enabled && self.password && !is_empty && is_focused;
        let show_clear =
            self.enabled && !self.password && !is_empty && is_focused && !self.readonly;
        let has_trailing = self.trailing_icon.is_some();

        let pad_r = if show_reveal || show_clear || has_trailing {
            4.0
        } else {
            metrics::TEXTBOX_PAD_R
        };

        // Text viewport with exact hit-testing, drag-selection, and shaped painting.
        let placeholder_paint = self.placeholder.to_string();
        let text_paint = shown_text.clone();
        let text_for_down = shown_text.clone();
        let text_for_move = shown_text;
        let st_down = self.state.clone();
        let st_move = self.state.clone();
        let st_up = self.state.clone();
        let st_up_out = self.state.clone();
        let fh_down = focus_handle.clone();
        let enabled = self.enabled;
        let readonly = self.readonly;

        let mut viewport = div()
            .id(ElementId::Name(format!("{id_str}-viewport").into()))
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .child(
                canvas(
                    move |bounds, _window, cx| {
                        TextBoxViewportStore::set_viewport(vp_key, bounds, cx);
                    },
                    move |bounds, _, window, cx| {
                        paint_input_viewport(
                            bounds,
                            &text_paint,
                            &placeholder_paint,
                            shown_cursor,
                            shown_sel_s,
                            shown_sel_e,
                            effective_scroll_x,
                            masked,
                            is_focused,
                            readonly,
                            caret_visible,
                            text_primary,
                            placeholder_color,
                            selection_color,
                            colors.text_primary,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            );

        if enabled {
            viewport = viewport
                .cursor_text()
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                    window.focus(&fh_down, cx);
                    let vp_x = TextBoxViewportStore::viewport(vp_key, cx)
                        .map(|b| f32::from(b.origin.x))
                        .unwrap_or(0.0);
                    let pos = hit_test_input_x(
                        window,
                        vp_x,
                        effective_scroll_x,
                        f32::from(ev.position.x),
                        &text_for_down,
                        masked,
                    );
                    st_down.update(cx, |s, cx| {
                        s.pointer_down(pos, ev.click_count, ev.modifiers.shift, cx);
                    });
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                    if !st_move.read(cx).is_dragging() {
                        return;
                    }
                    let vp_x = TextBoxViewportStore::viewport(vp_key, cx)
                        .map(|b| f32::from(b.origin.x))
                        .unwrap_or(0.0);
                    let pos = hit_test_input_x(
                        window,
                        vp_x,
                        effective_scroll_x,
                        f32::from(ev.position.x),
                        &text_for_move,
                        masked,
                    );
                    st_move.update(cx, |s, cx| s.pointer_drag(pos, cx));
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _window, cx| {
                    st_up.update(cx, |s, cx| s.pointer_finish(cx));
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _window, cx| {
                    st_up_out.update(cx, |s, cx| s.pointer_finish(cx));
                });
        }

        let state_for_key = self.state.clone();
        let state_for_blur = self.state.clone();
        let on_change_key = self.on_change.clone();
        let on_submit_key = self.on_submit.clone();
        let key_intercept = self.key_intercept;
        let blur_guard = self.blur_guard;
        let max_len = self.max_length;
        let is_password = self.password;

        let mut field = div()
            .id(self.id)
            .relative()
            .h(px(TB_HEIGHT))
            .pl(px(metrics::TEXTBOX_PAD_L))
            .pr(px(pad_r))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .gap(px(if self.suggest_mode { 2.0 } else { 4.0 }))
            .child(textbox_chrome_layer(
                bg,
                metrics::CORNER_RADIUS,
                self.enabled,
                is_focused,
                colors.clone(),
            ));

        field = if let Some(w) = self.width {
            field.w(px(w))
        } else {
            field.w_full()
        };

        if self.enabled {
            field = field
                .track_focus(&focus_handle)
                .tab_stop(true)
                .on_hover(move |h, window, cx| FluentAnimator::set_hovered(key, *h, window, cx))
                .on_mouse_down_out(move |ev: &MouseDownEvent, window, cx| {
                    if let Some(ref guard) = blur_guard {
                        if guard(ev.position, cx) {
                            return;
                        }
                    }
                    let fh = state_for_blur.read(cx).focus_handle(cx);
                    if fh.is_focused(window) {
                        window.blur(cx);
                    }
                })
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    if let Some(ref intercept) = key_intercept {
                        if intercept(ev, window, cx) {
                            return;
                        }
                    }
                    let before = state_for_key.read(cx).text().to_string();
                    let is_enter = ev.keystroke.key.as_str() == "enter";
                    state_for_key.update(cx, |s, cx| {
                        let mask_copy = is_password && !s.is_password_revealed();
                        s.handle_key_down_ex(ev, readonly, mask_copy, max_len, window, cx);
                    });
                    let after = state_for_key.read(cx).text().to_string();
                    if after != before {
                        if let Some(ref cb) = on_change_key {
                            cb(after.clone(), window, cx);
                        }
                    }
                    if is_enter {
                        if let Some(ref cb) = on_submit_key {
                            cb(after, window, cx);
                        }
                    }
                });
        }

        if let Some(icon) = self.leading_icon {
            field = field.child(font_icon(icon).size(14.0).color(colors.text_secondary));
        }

        field = field.child(viewport);

        // PasswordBox press-and-hold Peek reveal button (`password_record_reveal`, `tb_input.c:357-370`)
        if show_reveal {
            let (rev_hov, rev_prs) = FluentAnimator::global(cx)
                .controls
                .get(&reveal_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let rev_bg = if rev_hov && rev_prs {
                colors.ctrl_alt_fill_tertiary
            } else if rev_hov {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let rev_fg = if rev_hov && rev_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let st_rev_down = self.state.clone();
            let st_rev_up = self.state.clone();
            let st_rev_out = self.state.clone();
            let fh_rev = focus_handle.clone();

            field = field.child(
                div()
                    .id(reveal_id)
                    .w(px(PB_REVEAL_BTN_W - 4.0))
                    .h(px(TB_HEIGHT - 8.0))
                    .rounded(px(metrics::CORNER_RADIUS))
                    .bg(rev_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(reveal_key, h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(reveal_key, true, w, cx);
                        w.focus(&fh_rev, cx);
                        st_rev_down.update(cx, |s, cx| s.set_password_revealed(true, cx));
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(reveal_key, false, w, cx);
                        st_rev_up.update(cx, |s, cx| s.set_password_revealed(false, cx));
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(reveal_key, false, w, cx);
                        st_rev_out.update(cx, |s, cx| s.set_password_revealed(false, cx));
                    })
                    .child(
                        crate::animated_icon(
                            format!("{id_str}-peek-icon"),
                            crate::AnimatedIconSource::Password,
                        )
                        .checked(revealed)
                        .pressed(revealed)
                        .size(14.0)
                        .color(rev_fg),
                    ),
            );
        } else if show_clear {
            // TextBox Clear button (`tb_draw_delete`, `flux_textbox_record.c:482-510`)
            let (clr_hov, clr_prs) = FluentAnimator::global(cx)
                .controls
                .get(&clear_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let clr_bg = if clr_hov && clr_prs {
                colors.ctrl_alt_fill_tertiary
            } else if clr_hov {
                colors.ctrl_alt_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let clr_fg = if clr_hov && clr_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let clr_w = if self.suggest_mode {
                TB_SUGGEST_CLEAR_W
            } else {
                TB_ACTION_BTN_W - 4.0
            };
            let st_clear = self.state.clone();
            let fh_clear = focus_handle.clone();
            let on_change_clear = self.on_change.clone();

            field = field.child(
                div()
                    .id(clear_id)
                    .w(px(clr_w))
                    .h(px(TB_HEIGHT - 8.0))
                    .rounded(px(metrics::CORNER_RADIUS))
                    .bg(clr_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(clear_key, h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(clear_key, true, w, cx);
                        w.focus(&fh_clear, cx);
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(clear_key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(clear_key, false, w, cx);
                    })
                    .on_click(move |_, w, cx| {
                        st_clear.update(cx, |s, cx| s.clear(cx));
                        if let Some(ref cb) = on_change_clear {
                            cb(String::new(), w, cx);
                        }
                    })
                    .child(font_icon("Close").size(12.0).color(clr_fg)),
            );
        }

        if let Some(icon) = self.trailing_icon {
            let (tr_hov, tr_prs) = FluentAnimator::global(cx)
                .controls
                .get(&trailing_key)
                .map(|c| (c.hovered, c.pressed))
                .unwrap_or((false, false));
            let tr_bg = if !self.enabled {
                gpui::transparent_black()
            } else if tr_hov && tr_prs {
                colors.subtle_fill_tertiary
            } else if tr_hov {
                colors.subtle_fill_secondary
            } else {
                gpui::transparent_black()
            };
            let tr_fg = if !self.enabled {
                colors.text_disabled
            } else if tr_hov && tr_prs {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let btn_w = if self.suggest_mode { 32.0 } else { 30.0 };
            let btn_h = if self.suggest_mode { 28.0 } else { 24.0 };
            let mut trailing = div()
                .id(trailing_id)
                .w(px(btn_w))
                .h(px(btn_h))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(tr_bg)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(font_icon(icon).size(12.0).color(tr_fg));
            if self.enabled {
                let on_tr = self.on_trailing_click;
                trailing = trailing
                    .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(trailing_key, h, w, cx))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(trailing_key, true, w, cx);
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(trailing_key, false, w, cx);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(trailing_key, false, w, cx);
                    });
                if let Some(cb) = on_tr {
                    trailing = trailing.on_click(move |_, w, cx| cb(w, cx));
                }
            }
            field = field.child(trailing);
        }

        if let Some(header) = self.header {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_primary)
                        .child(header),
                )
                .child(field)
                .into_any_element()
        } else {
            field.into_any_element()
        }
    }
}

pub fn text_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> TextBox {
    TextBox::new(id, state)
}

pub fn password_box(id: impl Into<ElementId>, state: Entity<TextInputState>) -> TextBox {
    TextBox::new(id, state).password(true)
}
