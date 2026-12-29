mod bidi;
pub(crate) use bidi::VisualLine;
mod display;
mod stretch;
use crate::TextFormat;
pub(crate) use display::monochrome;
use display::{Geometry, LineOptions};
pub use display::{OpticalMarginAlignment, TextLineBounds};
use gpui::{
    App, ClipboardItem, ElementId, FontStyle, FontWeight, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point,
    RenderOnce, SharedString, Styled, StyledText, TextAlign, TextLayout, TextRun, Window, div, px,
};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};
pub use stretch::FontStretch;

use crate::motion::anim_key;
use crate::theme::ActiveFluentTheme;

/// Default Fluent Design UI font family on Windows 11.
///
/// DirectWrite only exposes the weight/stretch/style family names of Segoe UI Variable
/// (`Text`, `Display`, `Small`). The bare typographic name falls back to Segoe UI Regular
/// and ignores every requested weight.
pub const UI_FONT_FAMILY: &str = "Segoe UI Variable Text";

/// OpenType features used by WinUI TextBlock for body text. Tabular figures
/// keep labels such as a percentage or row number from shifting as they change.
pub fn winui_text_features() -> gpui::FontFeatures {
    static FEATURES: std::sync::LazyLock<gpui::FontFeatures> = std::sync::LazyLock::new(|| {
        gpui::FontFeatures(std::sync::Arc::new(vec![
            ("tnum".into(), 1),
            ("kern".into(), 1),
        ]))
    });
    FEATURES.clone()
}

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextReadingOrder {
    #[default]
    LeftToRight,
    RightToLeft,
    DetectFromContent,
}
impl TextReadingOrder {
    pub fn is_rtl(self, text: &str) -> bool {
        match self {
            Self::LeftToRight => false,
            Self::RightToLeft => true,
            Self::DetectFromContent => unicode_bidi::BidiInfo::new(text, None)
                .paragraphs
                .first()
                .is_some_and(|p| p.level.is_rtl()),
        }
    }
    pub(crate) fn align(self, text: &str, fallback: TextAlign) -> TextAlign {
        if self.is_rtl(text) && fallback == TextAlign::Left {
            TextAlign::Right
        } else {
            fallback
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextTrimming {
    #[default]
    None,
    CharacterEllipsis,
    StartEllipsis,
    MiddleEllipsis,
    Clip,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineStackingStrategy {
    #[default]
    BlockLineHeight,
    MaxHeight,
}

#[derive(Clone, Default)]
pub struct TextSelectionHandle {
    trimmed: Rc<Cell<bool>>,
    layout: Rc<RefCell<Option<Geometry>>>,
    drag: Rc<Cell<Option<usize>>>,
    data: std::rc::Rc<std::cell::RefCell<(SharedString, std::ops::Range<usize>)>>,
    request: std::rc::Rc<std::cell::Cell<Option<(usize, usize)>>>,
}
impl TextSelectionHandle {
    pub fn content_start(&self) -> usize {
        0
    }
    pub fn content_end(&self) -> usize {
        self.data.borrow().0.len()
    }
    pub fn selection_start(&self) -> usize {
        self.selection().start
    }
    pub fn selection_end(&self) -> usize {
        self.selection().end
    }
    pub fn is_text_trimmed(&self) -> bool {
        self.trimmed.get()
    }
    pub fn baseline_offset(&self) -> Option<Pixels> {
        self.layout.borrow().as_ref()?.baseline_offset()
    }
    pub fn position_for_index(&self, index: usize) -> Option<Point<Pixels>> {
        self.layout.borrow().as_ref()?.position_for_index(index)
    }
    fn hit(&self, pos: Point<Pixels>) -> Option<usize> {
        let layout = self.layout.borrow();
        let index = layout.as_ref()?.hit(pos);
        let data = self.data.borrow();
        Some(data.0.floor_char_boundary(index.min(data.0.len())))
    }
    /// Select UTF-8 byte offsets. Invalid endpoints snap down to scalar boundaries.
    pub fn select(&self, range: std::ops::Range<usize>, w: &mut Window) {
        self.request.set(Some((range.start, range.end)));
        w.refresh();
    }
    pub fn select_all(&self, w: &mut Window) {
        self.select(0..usize::MAX, w)
    }
    pub fn selected_text(&self) -> String {
        let data = self.data.borrow();
        data.0.get(data.1.clone()).unwrap_or("").to_owned()
    }
    pub fn selection(&self) -> std::ops::Range<usize> {
        self.data.borrow().1.clone()
    }
    pub fn copy_selection_to_clipboard(&self, cx: &mut App) -> bool {
        let text = self.selected_text();
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        true
    }
}

type SelectionEvent = Rc<dyn Fn(Range<usize>, &mut Window, &mut App)>;
type TrimEvent = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type MenuEvent = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;

fn styled_runs(
    text: &str,
    base: TextFormat,
    spans: &[(Range<usize>, TextFormat)],
    fg: Hsla,
) -> Vec<TextRun> {
    let mut edges = vec![0, text.len()];
    for (r, _) in spans {
        edges.push(r.start);
        edges.push(r.end);
    }
    edges.sort_unstable();
    edges.dedup();
    edges
        .windows(2)
        .map(|edge| {
            let mut f = base.clone();
            for (_, style) in spans.iter().filter(|(r, _)| r.contains(&edge[0])) {
                f.italic |= style.italic;
                f.underline |= style.underline;
                f.strikethrough |= style.strikethrough;
                f.weight = style.weight.or(f.weight);
                f.family = style.family.clone().or(f.family);
                f.foreground = style.foreground.or(f.foreground);
                f.background = style.background.or(f.background);
            }
            f.run(edge[1] - edge[0], fg)
        })
        .collect()
}

/// Text element styled with WinUI 3 Fluent Design typography tokens, ported from
/// `vendor/fluxent/src/controls/draw/flux_control_record.c:32-119` and
/// `src/controls/behavior/flux_text_select.c`.
#[derive(IntoElement, Clone)]
pub struct FluentText {
    options: LineOptions,
    stretch: FontStretch,
    text: SharedString,
    style: TypeStyle,
    font_size: Option<f32>,
    font_weight: Option<FontWeight>,
    font_family: Option<SharedString>,
    color: Option<Hsla>,
    secondary: bool,
    disabled: bool,
    trimming: TextTrimming,
    stacking: LineStackingStrategy,
    order: TextReadingOrder,
    spans: Vec<(Range<usize>, TextFormat)>,
    trim_event: Option<(ElementId, TrimEvent)>,
    menu: Option<MenuEvent>,
    selection_menu: Option<crate::TextCommandBarFlyout>,
    strike: bool,
    max_lines: Option<usize>,
    selectable_id: Option<ElementId>,
    selection: Option<TextSelectionHandle>,
    selection_color: Option<Hsla>,
    line_height: Option<f32>,
    align: TextAlign,
    wrap: bool,
    padding: f32,
    italic: bool,
    underline: bool,
    scale: f32,
    on_selection: Option<SelectionEvent>,
}

impl FluentText {
    /// Reflect the glyph coverage, run decorations and alpha of this text
    /// in a solid-color GPUI mask. Selections and event handlers stay with
    /// the original view.
    pub fn get_alpha_mask(&self) -> crate::AlphaMask {
        let mut source = self.clone();
        source.selectable_id = None;
        source.selection = None;
        source.selection_menu = None;
        source.menu = None;
        source.trim_event = None;
        source.on_selection = None;
        source.options.color_font = false;
        crate::AlphaMask(Rc::new(move |ink| {
            let mut text = source.clone();
            text.disabled = false;
            text.secondary = false;
            text.color = Some(ink.opacity(source.color.map_or(1., |c| c.a)));
            for (_, style) in &mut text.spans {
                style.foreground = style.foreground.map(|fg| ink.opacity(fg.a));
                style.background = style.background.map(|bg| ink.opacity(bg.a));
            }
            text.into_any_element()
        }))
    }

    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            style: TypeStyle::Body,
            options: Default::default(),
            stretch: Default::default(),
            font_size: None,
            font_weight: None,
            font_family: None,
            color: None,
            secondary: false,
            disabled: false,
            trimming: Default::default(),
            stacking: Default::default(),
            order: Default::default(),
            spans: Vec::new(),
            trim_event: None,
            menu: None,
            selection_menu: None,
            strike: false,
            max_lines: None,
            selectable_id: None,
            selection: None,
            selection_color: None,
            line_height: None,
            align: TextAlign::Left,
            wrap: true,
            padding: 0.,
            italic: false,
            underline: false,
            scale: 1.,
            on_selection: None,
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

    pub fn selection_handle(mut self, handle: TextSelectionHandle) -> Self {
        self.selection = Some(handle);
        self
    }
    pub fn selection_highlight_color(mut self, color: Hsla) -> Self {
        self.selection_color = Some(color);
        self
    }
    pub fn text_alignment(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }
    pub fn line_height(mut self, h: f32) -> Self {
        self.line_height = Some(h.max(1.));
        self
    }
    pub fn padding(mut self, p: f32) -> Self {
        self.padding = p.max(0.);
        self
    }
    pub fn text_wrapping(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
    pub fn font_style(mut self, style: FontStyle) -> Self {
        self.italic = style != FontStyle::Normal;
        self
    }
    pub fn underline(mut self, yes: bool) -> Self {
        self.underline = yes;
        self
    }
    pub fn text_scale_factor(mut self, scale: f32) -> Self {
        self.scale = scale.max(0.1);
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(std::ops::Range<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_selection = Some(std::rc::Rc::new(f));
        self
    }
    pub fn font_stretch(mut self, stretch: FontStretch) -> Self {
        self.stretch = stretch;
        self
    }
    /// Additional space between shaped clusters in thousandths of an em.
    pub fn character_spacing(mut self, spacing: i32) -> Self {
        self.options.spacing = spacing;
        self
    }
    pub fn color_font_enabled(mut self, enabled: bool) -> Self {
        self.options.color_font = enabled;
        self
    }
    pub fn text_line_bounds(mut self, bounds: TextLineBounds) -> Self {
        self.options.bounds = bounds;
        self
    }
    pub fn optical_margin_alignment(mut self, alignment: OpticalMarginAlignment) -> Self {
        self.options.optical = alignment;
        self
    }
    pub fn text_reading_order(mut self, order: TextReadingOrder) -> Self {
        self.order = order;
        self
    }
    pub fn line_stacking_strategy(mut self, strategy: LineStackingStrategy) -> Self {
        self.stacking = strategy;
        self
    }
    pub fn text_trimming(mut self, trimming: TextTrimming) -> Self {
        self.trimming = trimming;
        self
    }
    pub fn strikethrough(mut self, enabled: bool) -> Self {
        self.strike = enabled;
        self
    }
    /// Style a UTF-8 byte range. Overlapping ranges merge in insertion order.
    pub fn inline(mut self, range: Range<usize>, style: TextFormat) -> Self {
        let start = self
            .text
            .floor_char_boundary(range.start.min(self.text.len()));
        let end = self
            .text
            .floor_char_boundary(range.end.min(self.text.len()));
        if end > start {
            self.spans.push((start..end, style));
        }
        self
    }
    pub fn highlight(self, range: Range<usize>, color: Hsla) -> Self {
        self.inline(range, TextFormat::default().highlight(color))
    }
    pub fn on_is_text_trimmed_changed(
        mut self,
        id: impl Into<ElementId>,
        f: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.trim_event = Some((id.into(), Rc::new(f)));
        self
    }
    pub fn selection_flyout(mut self, flyout: crate::TextCommandBarFlyout) -> Self {
        self.selection_menu = Some(flyout);
        self
    }
    pub fn on_context_menu_opening(
        mut self,
        f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(f));
        self
    }
    pub fn truncate(mut self) -> Self {
        self.trimming = TextTrimming::CharacterEllipsis;
        self
    }

    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = (lines > 0).then_some(lines);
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.stretch != FontStretch::Normal {
            let family = self
                .font_family
                .take()
                .unwrap_or_else(|| window.text_style().font_family.clone());
            self.font_family = Some(self.stretch.resolve(family, cx));
        }
        let colors = cx.fluent_theme().colors.clone();
        let size = self.font_size.unwrap_or_else(|| self.style.font_size());
        let line_h = if self.font_size.is_some() {
            (size * 1.4).round()
        } else {
            self.style.line_height()
        };
        let size = size * self.scale;
        let line_h = self.line_height.unwrap_or(line_h) * self.scale;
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

        let line_h = if self.stacking == LineStackingStrategy::MaxHeight {
            line_h.max(size)
        } else {
            line_h
        };
        let align = self.order.align(&self.text, self.align);
        let mut root = div()
            .text_size(px(size))
            .line_height(px(line_h))
            .font_weight(weight)
            .text_color(color)
            .text_align(align)
            .p(px(self.padding));
        if let Some(family) = self.font_family.clone() {
            root = root.font_family(family);
        }
        if self.italic {
            root = root.italic();
        }
        if self.underline {
            root = root.underline();
        }
        if self.strike {
            root = root.line_through();
        }
        if !self.wrap || (self.trimming != TextTrimming::None && self.max_lines.is_none()) {
            root = root.whitespace_nowrap();
        }
        if let Some(n) = self.max_lines {
            root = root
                .line_clamp(n)
                .max_h(px(line_h * n as f32 + 2. * self.padding))
                .overflow_hidden();
        }
        root = match self.trimming {
            TextTrimming::None => root,
            TextTrimming::CharacterEllipsis => root.overflow_hidden().text_ellipsis(),
            TextTrimming::StartEllipsis => root.overflow_hidden().text_ellipsis_start(),
            TextTrimming::MiddleEllipsis => root.overflow_hidden().text_ellipsis_middle(),
            TextTrimming::Clip => root
                .overflow_hidden()
                .text_overflow(gpui::TextOverflow::Truncate("".into())),
        };
        let observable =
            self.selection.is_some() || self.selectable_id.is_some() || self.trim_event.is_some();
        let adjusted = self.options.custom() || VisualLine::needed(&self.text, self.order);
        if !adjusted && !observable && self.spans.is_empty() && self.menu.is_none() {
            return root.child(self.text).into_any_element();
        }
        let tracking = self
            .selectable_id
            .as_ref()
            .or_else(|| self.trim_event.as_ref().map(|(id, _)| id));
        let handle = self.selection.unwrap_or_else(|| {
            if let Some(id) = tracking {
                window
                    .use_keyed_state(("text-display", anim_key(id)), cx, |_, _| {
                        TextSelectionHandle::default()
                    })
                    .read(cx)
                    .clone()
            } else {
                TextSelectionHandle::default()
            }
        });
        let mut spans = self.spans;
        let focus = self.selectable_id.as_ref().map(|id| {
            window
                .use_keyed_state(("text-focus", anim_key(id)), cx, |_, cx| {
                    cx.focus_handle().tab_stop(true)
                })
                .read(cx)
                .clone()
        });
        if observable {
            let mut data = handle.data.borrow_mut();
            let old = data.1.clone();
            if data.0 != self.text {
                *data = (self.text.clone(), 0..0);
                handle.drag.set(None);
            }
            if let Some((a, b)) = handle.request.take() {
                let pos = |i: usize| self.text.floor_char_boundary(i.min(self.text.len()));
                data.1 = pos(a.min(b))..pos(a.max(b));
            }
            if data.1 != old
                && let Some(cb) = self.on_selection
            {
                let range = data.1.clone();
                window.defer(cx, move |w, cx| cb(range, w, cx));
            }
            if !data.1.is_empty() && focus.as_ref().is_some_and(|fh| fh.is_focused(window)) {
                let ink = self
                    .selection_color
                    .unwrap_or_else(|| colors.accent_default.opacity(0.4));
                spans.push((data.1.clone(), TextFormat::default().highlight(ink)));
            }
        }
        let runs = if adjusted || !spans.is_empty() {
            let style = TextFormat {
                family: self
                    .font_family
                    .or_else(|| Some(window.text_style().font_family.clone())),
                weight: Some(weight),
                italic: self.italic,
                underline: self.underline,
                strikethrough: self.strike,
                ..Default::default()
            };
            styled_runs(&self.text, style, &spans, color)
        } else {
            vec![]
        };
        let (text, layout) = if adjusted {
            let measured = display::Measured::default();
            let text = display::AdjustedText {
                text: self.text.clone(),
                runs,
                options: self.options,
                order: self.order,
                wrap: self.wrap
                    && (self.trimming == TextTrimming::None || self.max_lines.is_some()),
                lines: self.max_lines,
                trim: self.trimming,
                measured: measured.clone(),
            };
            (text.into_any_element(), Geometry::Custom(measured))
        } else {
            let mut text = StyledText::new(self.text.clone());
            if !runs.is_empty() {
                text = text.with_runs(runs);
            }
            let layout = Geometry::Native(text.layout().clone());
            (text.into_any_element(), layout)
        };
        if observable {
            let owner = handle.clone();
            root = root.on_children_prepainted(move |_, w, cx| {
                let trimmed = layout.trimmed(&self.text);
                owner.layout.replace(Some(layout.clone()));
                if owner.trimmed.replace(trimmed) != trimmed
                    && let Some((_, cb)) = &self.trim_event
                {
                    let cb = cb.clone();
                    w.defer(cx, move |w, cx| cb(trimmed, w, cx));
                }
            });
        }
        let context = self.menu.filter(|_| !self.disabled);
        if self.selectable_id.is_none()
            && let Some(menu) = context.clone()
        {
            root = root.on_mouse_down(MouseButton::Right, move |event, w, cx| {
                menu(event.position, w, cx);
                cx.stop_propagation();
            });
        }
        let root = root.child(text);
        let (Some(id), Some(fh)) = (self.selectable_id, focus) else {
            return root.into_any_element();
        };
        if self.disabled {
            return root.into_any_element();
        }
        let popup = window
            .use_keyed_state(("text-menu", anim_key(&id)), cx, |_, _| {
                crate::MenuFlyoutHandle::default()
            })
            .read(cx)
            .clone();
        let open = popup.is_open();
        let by_key = popup.clone();
        let popup_origin = handle.clone();
        let right = popup.clone();
        let pointer_menu = context.clone();
        let menu = if open {
            let entries = self
                .selection_menu
                .unwrap_or_default()
                .for_display(handle.clone());
            Some(
                crate::menu_flyout(ElementId::Name(format!("{id}-menu").into()), entries)
                    .anchored(popup),
            )
        } else {
            None
        };
        let down = handle.clone();
        let moving = handle.clone();
        let up = handle.clone();
        let out = handle.clone();
        let blur = handle.clone();
        let on_blur = fh.clone();
        root.id(id)
            .children(menu)
            .on_mouse_down(MouseButton::Right, move |ev, w, cx| {
                if let Some(cb) = &pointer_menu {
                    cb(ev.position, w, cx)
                } else {
                    right.show_at(ev.position, w, cx)
                }
                cx.stop_propagation();
            })
            .cursor_text()
            .track_focus(&fh)
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, w, cx| {
                w.focus(&fh, cx);
                if e.click_count >= 2 {
                    down.drag.set(None);
                    down.select_all(w);
                } else if let Some(at) = down.hit(e.position) {
                    down.drag.set(Some(at));
                    down.select(at..at, w);
                }
            })
            .on_mouse_move(move |e: &MouseMoveEvent, w, _| {
                if let Some(a) = moving.drag.get()
                    && let Some(b) = moving.hit(e.position)
                {
                    moving.select(a.min(b)..a.max(b), w);
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _, _| up.drag.set(None))
            .on_mouse_up_out(MouseButton::Left, move |_, _, _| out.drag.set(None))
            .on_mouse_down_out(move |_, w, cx| {
                if open {
                    return;
                }
                blur.drag.set(None);
                if on_blur.is_focused(w) {
                    blur.select(0..0, w);
                    w.blur(cx);
                }
            })
            .on_key_down(move |e: &KeyDownEvent, w, cx| {
                let ks = &e.keystroke;
                if ks.key == "menu" || ks.key == "f10" && ks.modifiers.shift {
                    let pos = popup_origin
                        .position_for_index(popup_origin.selection_start())
                        .unwrap_or_else(|| w.mouse_position());
                    if let Some(cb) = &context {
                        cb(pos, w, cx)
                    } else {
                        by_key.show_at(pos, w, cx)
                    }
                    cx.stop_propagation();
                    return;
                }
                if ks.modifiers.control || ks.modifiers.platform {
                    match ks.key.as_str() {
                        "a" => handle.select_all(w),
                        "c" => {
                            handle.copy_selection_to_clipboard(cx);
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            })
            .into_any_element()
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
