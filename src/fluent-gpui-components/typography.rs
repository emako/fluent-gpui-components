use std::collections::HashMap;

use gpui::{
    App, BorderStyle, Bounds, ClipboardItem, Corners, Edges, ElementId, FocusHandle, Font,
    FontFeatures, FontStyle, FontWeight, Global, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, SharedString, Styled, TextAlign, TextRun, Window, canvas, div, point, px, quad,
};

use crate::motion::anim_key;
use crate::theme::ActiveFluentTheme;

/// Default Fluent Design UI font family on Windows 11.
///
/// DirectWrite only exposes the weight/stretch/style family names of Segoe UI Variable
/// (`Text`, `Display`, `Small`). The bare typographic name falls back to Segoe UI Regular
/// and ignores every requested weight.
pub const UI_FONT_FAMILY: &str = "Segoe UI Variable Text";

/// WinUI 3 Type Ramp matching `vendor/oxent/oxent/examples/gallery/pages/typography.rs`
/// and `vendor/fluxent/examples/gallery_decl/pages/text/typography.c`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TypeStyle {
    Caption,
    #[default]
    Body,
    BodyStrong,
    BodyLarge,
    Subtitle,
    Title,
    TitleLarge,
    Display,
}

impl TypeStyle {
    pub fn font_size(self) -> f32 {
        match self {
            TypeStyle::Caption => 12.0,
            TypeStyle::Body => 14.0,
            TypeStyle::BodyStrong => 14.0,
            TypeStyle::BodyLarge => 18.0,
            TypeStyle::Subtitle => 20.0,
            TypeStyle::Title => 28.0,
            TypeStyle::TitleLarge => 40.0,
            TypeStyle::Display => 68.0,
        }
    }

    pub fn line_height(self) -> f32 {
        match self {
            TypeStyle::Caption => 16.0,
            TypeStyle::Body => 20.0,
            TypeStyle::BodyStrong => 20.0,
            TypeStyle::BodyLarge => 24.0,
            TypeStyle::Subtitle => 28.0,
            TypeStyle::Title => 36.0,
            TypeStyle::TitleLarge => 52.0,
            TypeStyle::Display => 92.0,
        }
    }

    pub fn font_weight(self) -> FontWeight {
        match self {
            TypeStyle::Caption | TypeStyle::Body | TypeStyle::BodyLarge => FontWeight::NORMAL,
            TypeStyle::BodyStrong
            | TypeStyle::Subtitle
            | TypeStyle::Title
            | TypeStyle::TitleLarge
            | TypeStyle::Display => FontWeight::SEMIBOLD,
        }
    }
}

struct SelectableTextEntry {
    focus_handle: FocusHandle,
    sel_start: usize,
    sel_end: usize,
    drag_anchor: usize,
    dragging: bool,
    bounds: Option<Bounds<Pixels>>,
}

#[derive(Default)]
struct SelectableTextStore {
    entries: HashMap<u64, SelectableTextEntry>,
}

impl Global for SelectableTextStore {}

impl SelectableTextStore {
    fn ensure_entry(key: u64, cx: &mut App) -> &mut SelectableTextEntry {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().entries.contains_key(&key) {
            let fh = cx.focus_handle();
            cx.global_mut::<Self>().entries.insert(
                key,
                SelectableTextEntry {
                    focus_handle: fh,
                    sel_start: 0,
                    sel_end: 0,
                    drag_anchor: 0,
                    dragging: false,
                    bounds: None,
                },
            );
        }
        cx.global_mut::<Self>().entries.get_mut(&key).unwrap()
    }
}

fn shape_text_line(
    window: &Window,
    text: &str,
    family: &str,
    size: f32,
    weight: FontWeight,
    color: Hsla,
) -> gpui::ShapedLine {
    let font = Font {
        family: SharedString::from(family.to_string()),
        features: FontFeatures::default(),
        fallbacks: None,
        weight,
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
    window
        .text_system()
        .shape_line(SharedString::from(text.to_string()), px(size), &[run], None)
}

/// Text element styled with WinUI 3 Fluent Design typography tokens, ported from
/// `vendor/fluxent/src/controls/draw/flux_control_record.c:32-119` and
/// `src/controls/behavior/flux_text_select.c`.
#[derive(IntoElement)]
pub struct FluentText {
    text: SharedString,
    style: TypeStyle,
    font_size: Option<f32>,
    font_weight: Option<FontWeight>,
    font_family: Option<SharedString>,
    color: Option<Hsla>,
    secondary: bool,
    disabled: bool,
    truncate: bool,
    max_lines: Option<usize>,
    selectable_id: Option<ElementId>,
}

impl FluentText {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            style: TypeStyle::Body,
            font_size: None,
            font_weight: None,
            font_family: None,
            color: None,
            secondary: false,
            disabled: false,
            truncate: false,
            max_lines: None,
            selectable_id: None,
        }
    }

    pub fn style(mut self, style: TypeStyle) -> Self {
        self.style = style;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = Some(weight);
        self
    }

    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn secondary(mut self) -> Self {
        self.secondary = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }

    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines.max(1));
        self
    }

    /// Enable WinUI 3 / `flux_text_select.c` text selection (click-drag, double-click select all,
    /// `Ctrl+A` / `Ctrl+C`, and `accent_default` 40% highlight).
    pub fn selectable(mut self, id: impl Into<ElementId>) -> Self {
        self.selectable_id = Some(id.into());
        self
    }
}

impl RenderOnce for FluentText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let size = self.font_size.unwrap_or_else(|| self.style.font_size());
        let line_h = if self.font_size.is_some() {
            (size * 1.4).round()
        } else {
            self.style.line_height()
        };
        let weight = self.font_weight.unwrap_or_else(|| self.style.font_weight());
        let color = if self.disabled {
            colors.text_disabled
        } else {
            self.color.unwrap_or(if self.secondary {
                colors.text_secondary
            } else {
                colors.text_primary
            })
        };

        if let Some(sel_id) = self.selectable_id {
            let key = anim_key(&sel_id);
            let family = self
                .font_family
                .as_ref()
                .map(|s| s.to_string())
                .unwrap_or_else(|| UI_FONT_FAMILY.to_string());
            let (fh, sel_s, sel_e) = {
                let entry = SelectableTextStore::ensure_entry(key, cx);
                let len = self.text.len();
                entry.sel_start = entry.sel_start.min(len);
                entry.sel_end = entry.sel_end.min(len);
                (entry.focus_handle.clone(), entry.sel_start, entry.sel_end)
            };
            let focused = fh.is_focused(window);
            let sel_fill = colors.accent_default.opacity(0x66 as f32 / 255.0);
            let shaped_w = f32::from(
                shape_text_line(window, self.text.as_ref(), &family, size, weight, color).width(),
            )
            .ceil()
            .max(1.0);

            let text_paint = self.text.clone();
            let fam_paint = family.clone();
            let text_down = self.text.clone();
            let fam_down = family.clone();
            let text_move = self.text.clone();
            let fam_move = family;
            let text_key = self.text;
            let fh_down = fh.clone();
            let fh_out = fh.clone();

            return div()
                .id(sel_id)
                .w(px(shaped_w))
                .h(px(line_h))
                .cursor_text()
                .track_focus(&fh)
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, w, cx| {
                    w.focus(&fh_down, cx);
                    let entry = SelectableTextStore::ensure_entry(key, cx);
                    if ev.click_count >= 2 {
                        entry.sel_start = 0;
                        entry.sel_end = text_down.len();
                        entry.dragging = false;
                        w.refresh();
                        return;
                    }
                    let bx = entry.bounds.map(|b| f32::from(b.origin.x)).unwrap_or(0.0);
                    let shaped = shape_text_line(
                        w,
                        text_down.as_ref(),
                        &fam_down,
                        size,
                        weight,
                        gpui::black(),
                    );
                    let at =
                        shaped.closest_index_for_x(px((f32::from(ev.position.x) - bx).max(0.0)));
                    entry.drag_anchor = at;
                    entry.sel_start = at;
                    entry.sel_end = at;
                    entry.dragging = true;
                    w.refresh();
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, w, cx| {
                    let entry = SelectableTextStore::ensure_entry(key, cx);
                    if !entry.dragging {
                        return;
                    }
                    let bx = entry.bounds.map(|b| f32::from(b.origin.x)).unwrap_or(0.0);
                    let shaped = shape_text_line(
                        w,
                        text_move.as_ref(),
                        &fam_move,
                        size,
                        weight,
                        gpui::black(),
                    );
                    let at =
                        shaped.closest_index_for_x(px((f32::from(ev.position.x) - bx).max(0.0)));
                    entry.sel_start = entry.drag_anchor;
                    entry.sel_end = at;
                    w.refresh();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _w, cx| {
                    SelectableTextStore::ensure_entry(key, cx).dragging = false;
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _w, cx| {
                    SelectableTextStore::ensure_entry(key, cx).dragging = false;
                })
                .on_mouse_down_out(move |_: &MouseDownEvent, w, cx| {
                    let entry = SelectableTextStore::ensure_entry(key, cx);
                    entry.sel_start = 0;
                    entry.sel_end = 0;
                    entry.dragging = false;
                    if fh_out.is_focused(w) {
                        w.blur(cx);
                    }
                    w.refresh();
                })
                .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                    let ks = &ev.keystroke;
                    if !(ks.modifiers.control || ks.modifiers.platform) {
                        return;
                    }
                    match ks.key.as_str() {
                        "a" => {
                            let entry = SelectableTextStore::ensure_entry(key, cx);
                            entry.sel_start = 0;
                            entry.sel_end = text_key.len();
                            cx.stop_propagation();
                            w.refresh();
                        }
                        "c" => {
                            let entry = SelectableTextStore::ensure_entry(key, cx);
                            let (lo, hi) = if entry.sel_start <= entry.sel_end {
                                (entry.sel_start, entry.sel_end)
                            } else {
                                (entry.sel_end, entry.sel_start)
                            };
                            if hi > lo && hi <= text_key.len() {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    text_key[lo..hi].to_string(),
                                ));
                                cx.stop_propagation();
                            }
                        }
                        _ => {}
                    }
                })
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            SelectableTextStore::ensure_entry(key, cx).bounds = Some(bounds);
                        },
                        move |bounds, _, window, cx| {
                            let shaped = shape_text_line(
                                window,
                                text_paint.as_ref(),
                                &fam_paint,
                                size,
                                weight,
                                color,
                            );
                            if focused && sel_s != sel_e {
                                let (lo, hi) = if sel_s <= sel_e {
                                    (sel_s, sel_e)
                                } else {
                                    (sel_e, sel_s)
                                };
                                let bx = f32::from(bounds.origin.x);
                                let by = f32::from(bounds.origin.y);
                                let x0 = bx + f32::from(shaped.x_for_index(lo));
                                let x1 = bx + f32::from(shaped.x_for_index(hi));
                                if x1 > x0 {
                                    window.paint_quad(quad(
                                        Bounds::from_corners(
                                            point(px(x0), px(by)),
                                            point(px(x1), px(by + line_h)),
                                        ),
                                        Corners::default(),
                                        sel_fill,
                                        Edges::default(),
                                        gpui::transparent_black(),
                                        BorderStyle::Solid,
                                    ));
                                }
                            }
                            let _ = shaped.paint(
                                bounds.origin,
                                px(line_h),
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                        },
                    )
                    .size_full(),
                )
                .into_any_element();
        }

        let mut el = div()
            .text_size(px(size))
            .line_height(px(line_h))
            .font_weight(weight)
            .text_color(color);

        if let Some(family) = self.font_family {
            el = el.font_family(family);
        }
        if self.truncate {
            el = el.overflow_hidden().whitespace_nowrap().text_ellipsis();
        } else if let Some(lines) = self.max_lines {
            el = el.overflow_hidden().max_h(px(line_h * lines as f32));
        }
        el.child(self.text).into_any_element()
    }
}

pub fn fluent_text(text: impl Into<SharedString>) -> FluentText {
    FluentText::new(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_ramp_matches_winui3_and_fluxent_typography() {
        assert_eq!(TypeStyle::Caption.font_size(), 12.0);
        assert_eq!(TypeStyle::Body.font_size(), 14.0);
        assert_eq!(TypeStyle::BodyStrong.font_size(), 14.0);
        assert_eq!(TypeStyle::BodyStrong.font_weight(), FontWeight::SEMIBOLD);
        assert_eq!(TypeStyle::BodyLarge.font_size(), 18.0);
        assert_eq!(TypeStyle::Subtitle.font_size(), 20.0);
        assert_eq!(TypeStyle::Title.font_size(), 28.0);
        assert_eq!(TypeStyle::TitleLarge.font_size(), 40.0);
        assert_eq!(TypeStyle::Display.font_size(), 68.0);
    }
}
