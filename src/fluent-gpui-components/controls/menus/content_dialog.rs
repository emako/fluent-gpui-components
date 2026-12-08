use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    RenderOnce, SharedString, Styled, Window, anchored, deferred, div, point, px,
};

use crate::controls::basic_input::{Button, ButtonStyle};
use crate::controls::primitives::{
    hairline_px, inner_border_stroke_layer, inner_border_surface_layer,
};
use crate::motion::{FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, rgba_bytes};

// Exact WinUI 3 ContentDialog metrics & timings ported from
// `vendor/fluxent/src/controls/behavior/flux_content_dialog.c`.
const DLG_MIN_W: f32 = 320.0;
const DLG_MAX_W: f32 = 548.0;
const DLG_MIN_H: f32 = 184.0;
const DLG_MAX_H: f32 = 756.0;
const DLG_CORNER: f32 = 8.0;
const DLG_PADDING: f32 = 24.0;
const DLG_BTN_SPACING: f32 = 8.0;
const DLG_TITLE_GAP: f32 = 12.0;
const DLG_TITLE_SIZE: f32 = 20.0;
const DLG_TITLE_H: f32 = 28.0;
const DLG_BTN_H: f32 = 32.0;
const DLG_ANIM_SECS: f64 = 0.250;
const DLG_FADE_SECS: f64 = 0.083;

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type ResultCallback = Rc<dyn Fn(DialogResult, &mut Window, &mut App)>;

/// Result of closing a `ContentDialog`, matching `FluxDialogResult` (`flux_content_dialog_data.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum DialogResult {
    #[default]
    None = 0,
    Primary = 1,
    Secondary = 2,
}

impl DialogResult {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// Which button is accented and invoked by pressing `Enter`, matching `XtkDialogButton`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogButton {
    #[default]
    None,
    Primary,
    Secondary,
    Close,
}

#[derive(Default)]
struct DialogAnimState {
    was_open: bool,
    open_time: f64,
    focus_handle: Option<FocusHandle>,
}

#[derive(Default)]
struct ContentDialogStore {
    dialogs: HashMap<u64, DialogAnimState>,
}

impl Global for ContentDialogStore {}

impl ContentDialogStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }
}

/// Pure function evaluating C `dialog_step` (`flux_content_dialog.c:105-118`):
/// returns `(scale, fade, active)`.
pub(crate) fn eval_dialog_entrance(elapsed_secs: f64, animate: bool) -> (f32, f32, bool) {
    if !animate || elapsed_secs >= DLG_ANIM_SECS {
        return (1.0, 1.0, false);
    }
    let t = (elapsed_secs / DLG_ANIM_SECS).clamp(0.0, 1.0) as f32;
    let ease = 1.0 - (1.0 - t).powi(3);
    let fade = (elapsed_secs / DLG_FADE_SECS).clamp(0.0, 1.0) as f32;
    (1.05 - 0.05 * ease, fade, true)
}

/// WinUI 3 modal `ContentDialog` ported 1-to-1 from `vendor/fluxent/src/controls/behavior/flux_content_dialog.c`,
/// `flux_control_record.c`, and `flux_container_record.c::flux_rec_dialogbody`.
#[derive(IntoElement)]
pub struct ContentDialog {
    id: ElementId,
    title: SharedString,
    open: bool,
    body: Option<AnyElement>,
    primary_text: Option<SharedString>,
    secondary_text: Option<SharedString>,
    close_text: Option<SharedString>,
    default_button: DialogButton,
    width: f32,
    content_height: f32,
    on_primary: Option<ClickCallback>,
    on_secondary: Option<ClickCallback>,
    on_close: Option<ClickCallback>,
    on_result: Option<ResultCallback>,
}

impl ContentDialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            open: true,
            body: None,
            primary_text: None,
            secondary_text: None,
            close_text: Some(SharedString::from("Close")),
            default_button: DialogButton::None,
            width: DLG_MIN_W,
            content_height: 0.0,
            on_primary: None,
            on_secondary: None,
            on_close: None,
            on_result: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    pub fn primary_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.primary_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn secondary_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.secondary_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn close_text(mut self, label: impl Into<SharedString>) -> Self {
        let s: SharedString = label.into();
        self.close_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn default_button(mut self, button: DialogButton) -> Self {
        self.default_button = button;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn content_height(mut self, height: f32) -> Self {
        self.content_height = height;
        self
    }

    pub fn primary(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.primary_text = Some(label.into());
        self.on_primary = Some(Rc::new(f));
        self
    }

    pub fn secondary(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.secondary_text = Some(label.into());
        self.on_secondary = Some(Rc::new(f));
        self
    }

    pub fn close(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.close_text = Some(label.into());
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn on_result(mut self, f: impl Fn(DialogResult, &mut Window, &mut App) + 'static) -> Self {
        self.on_result = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ContentDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let now = FluentAnimator::global(cx).now();
        let animate = FluentAnimator::global(cx).animations_enabled();

        if !self.open {
            let store = ContentDialogStore::ensure(cx);
            if let Some(st) = store.dialogs.get_mut(&key) {
                st.was_open = false;
            }
            return div().into_any_element();
        }

        let (elapsed, just_opened, existing_fh) = {
            let store = ContentDialogStore::ensure(cx);
            let st = store.dialogs.entry(key).or_default();
            let just = !st.was_open;
            if just {
                st.was_open = true;
                st.open_time = now;
            }
            ((now - st.open_time).max(0.0), just, st.focus_handle.clone())
        };
        let focus_handle = match existing_fh {
            Some(fh) => fh,
            None => {
                let fh = cx.focus_handle();
                ContentDialogStore::ensure(cx)
                    .dialogs
                    .entry(key)
                    .or_default()
                    .focus_handle = Some(fh.clone());
                fh
            }
        };

        if just_opened || !focus_handle.is_focused(window) {
            window.focus(&focus_handle, cx);
        }

        let (scale, fade, active) = eval_dialog_entrance(elapsed, animate);
        if active {
            FluentAnimator::schedule_frame(window, cx);
        }

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let viewport = window.viewport_size();
        let hairline = hairline_px(window);

        let w = self.width.clamp(DLG_MIN_W, DLG_MAX_W) * scale;
        let pad = DLG_PADDING * scale;
        let corner = DLG_CORNER * scale;
        let title_gap = DLG_TITLE_GAP * scale;
        let title_size = DLG_TITLE_SIZE * scale;
        let title_h = DLG_TITLE_H * scale;
        let btn_gap = DLG_BTN_SPACING * scale;
        let btn_h = DLG_BTN_H * scale;
        let content_min_h = self.content_height * scale;

        let on_primary = self.on_primary;
        let on_secondary = self.on_secondary;
        let on_close = self.on_close;
        let on_result = self.on_result;

        let fire = Rc::new(move |res: DialogResult, w: &mut Window, cx: &mut App| {
            match res {
                DialogResult::Primary => {
                    if let Some(ref cb) = on_primary {
                        cb(w, cx);
                    }
                }
                DialogResult::Secondary => {
                    if let Some(ref cb) = on_secondary {
                        cb(w, cx);
                    }
                }
                DialogResult::None => {
                    if let Some(ref cb) = on_close {
                        cb(w, cx);
                    }
                }
            }
            if let Some(ref cb) = on_result {
                cb(res, w, cx);
            }
        });

        let has_primary = self.primary_text.is_some();
        let has_secondary = self.secondary_text.is_some();
        let has_close = self.close_text.is_some();

        // Command area (`flux_content_dialog.c:434-441`): equal-width buttons (`flex_1`)
        // on card's `solid_background`, with `default_button` styled as `Accent`.
        let mut command_area = div()
            .w_full()
            .p(px(pad))
            .flex()
            .items_center()
            .gap(px(btn_gap));

        if let Some(p_lbl) = self.primary_text {
            let f = fire.clone();
            let style = if self.default_button == DialogButton::Primary {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            command_area = command_area.child(
                div().flex_1().child(
                    Button::new(ElementId::Name(format!("{id_str}-prim").into()), p_lbl)
                        .style(style)
                        .full_width(true)
                        .height(btn_h)
                        .on_click(move |w, cx| f(DialogResult::Primary, w, cx)),
                ),
            );
        }
        if let Some(s_lbl) = self.secondary_text {
            let f = fire.clone();
            let style = if self.default_button == DialogButton::Secondary {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            command_area = command_area.child(
                div().flex_1().child(
                    Button::new(ElementId::Name(format!("{id_str}-sec").into()), s_lbl)
                        .style(style)
                        .full_width(true)
                        .height(btn_h)
                        .on_click(move |w, cx| f(DialogResult::Secondary, w, cx)),
                ),
            );
        }
        if let Some(c_lbl) = self.close_text {
            let f = fire.clone();
            let style = if self.default_button == DialogButton::Close {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            };
            command_area = command_area.child(
                div().flex_1().child(
                    Button::new(ElementId::Name(format!("{id_str}-cls").into()), c_lbl)
                        .style(style)
                        .full_width(true)
                        .height(btn_h)
                        .on_click(move |w, cx| f(DialogResult::None, w, cx)),
                ),
            );
        }

        // Top content region (`flux_rec_dialogbody`: `layer_alt` + 1px bottom `card_stroke_default`).
        let mut content_region = div()
            .w_full()
            .bg(colors.layer_alt)
            .border_b_1()
            .border_color(colors.card_stroke_default)
            .p(px(pad))
            .flex()
            .flex_col()
            .gap(px(title_gap));

        if !self.title.is_empty() {
            content_region = content_region.child(
                div()
                    .w_full()
                    .min_h(px(title_h))
                    .text_size(px(title_size))
                    .line_height(px(title_h))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(self.title),
            );
        }
        content_region =
            content_region.child(div().w_full().min_h(px(content_min_h)).children(self.body));

        let inner_r = (corner - f32::from(hairline)).max(0.0);
        let card = div()
            .relative()
            .w(px(w))
            .min_h(px(DLG_MIN_H * scale))
            .max_h(px(DLG_MAX_H))
            .rounded(px(corner))
            .p(hairline)
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .w_full()
                    .rounded(px(inner_r))
                    .bg(colors.solid_background)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(content_region)
                    .child(command_area),
            )
            .child(inner_border_stroke_layer(
                colors.card_stroke_default,
                Corners::all(px(corner)),
                Edges::all(true),
            ));

        let default_btn = self.default_button;
        let fire_key = fire;
        let overlay = div()
            .id(self.id)
            .track_focus(&focus_handle)
            .w(viewport.width)
            .h(viewport.height)
            .opacity(fade)
            .bg(rgba_bytes(0, 0, 0, 0x4d))
            .flex()
            .items_center()
            .justify_center()
            // Absorb pointer events on modal smoke backdrop so background controls stay locked.
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .on_key_down(
                move |ev: &KeyDownEvent, w, cx| match ev.keystroke.key.as_str() {
                    "escape" => {
                        fire_key(DialogResult::None, w, cx);
                        cx.stop_propagation();
                    }
                    "enter" => {
                        let target = match default_btn {
                            DialogButton::Primary if has_primary => Some(DialogResult::Primary),
                            DialogButton::Secondary if has_secondary => {
                                Some(DialogResult::Secondary)
                            }
                            DialogButton::Close if has_close => Some(DialogResult::None),
                            _ => None,
                        };
                        if let Some(res) = target {
                            fire_key(res, w, cx);
                            cx.stop_propagation();
                        }
                    }
                    _ => {}
                },
            )
            .child(card);

        // Keep `inner_border_surface_layer` imported/usable and mount modal at full window root.
        let _ = inner_border_surface_layer;

        deferred(anchored().position(point(px(0.0), px(0.0))).child(overlay))
            .with_priority(50)
            .into_any_element()
    }
}

pub fn content_dialog(id: impl Into<ElementId>, title: impl Into<SharedString>) -> ContentDialog {
    ContentDialog::new(id, title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_entrance_matches_fluxent_250ms_scale_and_83ms_fade() {
        let (s0, f0, a0) = eval_dialog_entrance(0.0, true);
        assert!(a0);
        assert!((s0 - 1.05).abs() < 1e-4);
        assert!((f0 - 0.0).abs() < 1e-4);

        let (s_fade, f_fade, a_fade) = eval_dialog_entrance(0.083, true);
        assert!(a_fade);
        assert!((f_fade - 1.0).abs() < 1e-3);
        assert!(s_fade < 1.05 && s_fade > 1.0);

        let (s1, f1, a1) = eval_dialog_entrance(0.250, true);
        assert!(!a1);
        assert_eq!(s1, 1.0);
        assert_eq!(f1, 1.0);
    }
}
