//! Windows Community Toolkit `SettingsControls/SettingsCard` and the shared
//! row template used by `SettingsExpander`.

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, px,
};

use crate::controls::interaction::{click_target, control_hover_press, up_down_chevron_canvas};
use crate::controls::primitives::{control_chrome_layer, inner_border_surface_layer};
use crate::controls::tooltip::with_tooltip;
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, ContrastColors, FlowDirection, FluentThemeColors, metrics};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsCardContentAlignment {
    /// Put the content at the trailing edge, stacking it under the text on narrow cards.
    #[default]
    Right,
    /// Only show the content, e.g. a check box.
    Left,
    /// Always stack the content below the header and description.
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    show_text: bool,
    show_icon: bool,
    stacked: bool,
}

impl Layout {
    fn at(width: f32, alignment: SettingsCardContentAlignment, wrap: f32, hide: f32) -> Self {
        let show_text = alignment != SettingsCardContentAlignment::Left;
        Self {
            show_text,
            show_icon: show_text && width >= hide,
            stacked: alignment == SettingsCardContentAlignment::Vertical || width < wrap,
        }
    }
}

enum Icon {
    Glyph(SharedString),
    Element(AnyElement),
}

#[derive(Clone, Copy, Default)]
pub(super) enum Row {
    #[default]
    Standalone,
    Header {
        expanded: bool,
    },
    Item {
        last: bool,
    },
}

type Click = Box<dyn Fn(&mut Window, &mut App)>;

/// A setting with a leading icon, header, description and an independent content slot.
/// An ordinary row is not a tab stop. Use `on_click` for navigation rows, with
/// non-interactive content so that there is only one action on the row.
#[derive(IntoElement)]
pub struct SettingsCard {
    id: ElementId,
    label: Option<SharedString>,
    header: Option<AnyElement>,
    description: Option<AnyElement>,
    icon: Option<Icon>,
    content: Option<AnyElement>,
    alignment: SettingsCardContentAlignment,
    stretch: bool,
    wrap: f32,
    hide: f32,
    indent: f32,
    direction: FlowDirection,
    enabled: bool,
    clickable: bool,
    action: Option<SharedString>,
    action_tooltip: Option<SharedString>,
    show_action: bool,
    on_click: Option<Click>,
    pub(super) row: Row,
}

impl SettingsCard {
    pub fn new(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Self {
        let header = header.into();
        Self {
            id: id.into(),
            label: (!header.is_empty()).then_some(header),
            header: None,
            description: None,
            icon: None,
            content: None,
            alignment: Default::default(),
            stretch: false,
            wrap: 476.0,
            hide: 286.0,
            indent: 0.0,
            direction: FlowDirection::Ltr,
            enabled: true,
            clickable: false,
            action: None,
            action_tooltip: None,
            show_action: true,
            on_click: None,
            row: Row::Standalone,
        }
    }

    /// Replace the visible header; the constructor text remains its accessible name.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self
    }

    pub fn header_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(Icon::Glyph(icon.into()));
        self
    }

    pub fn header_icon_element(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(Icon::Element(icon.into_any_element()));
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn content_alignment(mut self, alignment: SettingsCardContentAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    pub fn stretch_content(mut self, stretch: bool) -> Self {
        self.stretch = stretch;
        self
    }

    /// Breakpoints in logical pixels of the card, not the window.
    pub fn wrap_thresholds(mut self, wrap: f32, hide_icon: f32) -> Self {
        self.wrap = wrap.max(0.0);
        self.hide = hide_icon.max(0.0).min(self.wrap);
        self
    }

    pub fn left_indention(mut self, indent: f32) -> Self {
        self.indent = indent.max(0.0);
        self
    }

    pub fn flow_direction(mut self, direction: FlowDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn click_enabled(mut self, clickable: bool) -> Self {
        self.clickable = clickable;
        self
    }

    pub fn action_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.action = Some(icon.into());
        self
    }

    pub fn action_icon_tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.action_tooltip = Some(text.into());
        self
    }

    pub fn action_icon_visible(mut self, visible: bool) -> Self {
        self.show_action = visible;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.clickable = true;
        self.on_click = Some(Box::new(f));
        self
    }
}

struct Brushes {
    fill: Hsla,
    stroke: Hsla,
    text: Hsla,
    caption: Hsla,
    elevation: bool,
}

fn brushes(c: &FluentThemeColors, enabled: bool, hover: bool, press: bool) -> Brushes {
    if let Some(hc) = ContrastColors::system() {
        let (fill, stroke, text) = if !enabled {
            (hc.face, gpui::transparent_black(), hc.disabled)
        } else if press {
            (hc.highlight_text, hc.highlight_text, hc.highlight)
        } else if hover {
            (hc.highlight_text, hc.highlight, hc.highlight)
        } else {
            (hc.face, hc.text, hc.text)
        };
        return Brushes {
            fill,
            stroke,
            text,
            caption: text,
            elevation: false,
        };
    }
    let (fill, stroke, text) = if !enabled {
        (c.ctrl_fill_disabled, c.ctrl_stroke_default, c.text_disabled)
    } else if press {
        (
            c.ctrl_fill_tertiary,
            c.ctrl_stroke_default,
            c.text_secondary,
        )
    } else if hover {
        (c.ctrl_fill_secondary, c.ctrl_stroke_default, c.text_primary)
    } else {
        (c.card_bg_default, c.card_stroke_default, c.text_primary)
    };
    Brushes {
        fill,
        stroke,
        text,
        caption: if enabled {
            c.text_secondary
        } else {
            c.text_disabled
        },
        elevation: enabled && hover && !press,
    }
}

impl RenderOnce for SettingsCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let interactive = self.enabled && self.clickable;
        let (hover, press) = control_hover_press(key, cx);
        let theme = cx.fluent_theme();
        let dark = theme.is_dark();
        let c = theme.colors.clone();
        let b = brushes(&c, self.enabled, interactive && hover, interactive && press);
        let fill =
            FluentAnimator::step_color(key, b.fill, ANIM_FAST_SECS, Easing::OutQuad, window, cx);
        let is_header = matches!(self.row, Row::Header { .. });
        let nested = matches!(self.row, Row::Item { .. });
        let radius = px(metrics::CORNER_RADIUS);
        let top = if nested { px(0.) } else { radius };
        let bottom = match self.row {
            Row::Header { expanded: true } | Row::Item { last: false } => px(0.),
            _ => radius,
        };
        let corners = Corners {
            top_left: top,
            top_right: top,
            bottom_left: bottom,
            bottom_right: bottom,
        };
        let surface = if b.elevation && top == radius && bottom == radius {
            control_chrome_layer(fill, b.stroke, metrics::CORNER_RADIUS, true, false, dark, c)
        } else {
            let edges = Edges {
                top: true,
                left: !nested,
                right: !nested,
                bottom: !nested && bottom == radius,
            };
            inner_border_surface_layer(fill, b.stroke, corners, edges)
        };

        // A container_query has no intrinsic height. Measure the full row instead,
        // letting the text and real child controls determine its wrapped height.
        let width = window.use_keyed_state(key, cx, |_, _| std::cell::Cell::new(f32::INFINITY));
        let layout_at = move |width| Layout::at(width, self.alignment, self.wrap, self.hide);
        let layout = layout_at(width.read(cx).get());
        let measure = canvas(
            move |bounds, w, cx| {
                let next = f32::from(bounds.size.width);
                width.read(cx).set(next);
                if layout_at(next) != layout {
                    w.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let rtl = self.direction == FlowDirection::Rtl;
        let leading = if nested { 58.0 } else { 16.0 };
        let trailing = if is_header {
            4.0
        } else if nested && !self.clickable {
            44.0
        } else {
            16.0
        };
        let mut row = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .items_center()
            .w_full()
            .min_w(px(148.0))
            .min_h(px(if nested { 52.0 } else { 68.0 }))
            .flex_shrink_0()
            .pl(px(if rtl { trailing } else { leading }))
            .pr(px(if rtl { leading } else { trailing }))
            .py(px(if nested { 8.0 } else { 16.0 }))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(b.text)
            .role(if self.clickable {
                Role::Button
            } else {
                Role::Group
            })
            .child(surface)
            .child(measure);
        if rtl {
            row = row.flex_row_reverse();
        }
        if let Some(name) = &self.label {
            row = row.aria_label(name.clone());
        }
        // The icon lives in the same grid row as the text, not the content below it.
        let mut heading = div().flex().items_center().min_w_0();
        if rtl {
            heading = heading.flex_row_reverse();
        }
        let mut indent = self.indent;
        if layout.show_icon
            && let Some(icon) = self.icon
        {
            // Center the optically scaled FontIcon without clipping it to the 20 DIP slot.
            let slot = div()
                .size(px(20.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center();
            let icon = match icon {
                Icon::Glyph(name) => slot.child(font_icon(name).size(20.0).color(b.text)),
                Icon::Element(el) => slot.opacity(if self.enabled { 1.0 } else { 0.4 }).child(el),
            };
            indent = indent.max(42.0);
            heading = heading.child(
                div()
                    .w(px(indent))
                    .flex_shrink_0()
                    .flex()
                    .pl(px(if rtl { 20.0 } else { 2.0 }))
                    .child(icon),
            );
        } else if layout.show_text && indent > 0.0 {
            heading = heading.child(div().w(px(indent)).flex_shrink_0());
        }

        let mut body = div().flex().flex_1().min_w_0();
        if layout.stacked || !layout.show_text {
            body = body.flex_col().gap(px(8.0));
        } else {
            body = body.items_center().gap(px(24.0));
            if rtl {
                body = body.flex_row_reverse();
            }
        }
        let header = self
            .header
            .or_else(|| self.label.map(IntoElement::into_any_element));
        if layout.show_text && (header.is_some() || self.description.is_some() || indent > 0.0) {
            if !layout.stacked {
                heading = heading.flex_1();
            }
            let text = div().flex().flex_col().flex_1().min_w_0();
            body = body.child(
                heading.child(text.children(header).children(self.description.map(|el| {
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(b.caption)
                        .child(el)
                }))),
            );
        }
        if let Some(content) = self.content {
            let mut slot = div().flex().items_center().min_w_0();
            if is_header {
                slot = slot.min_h(px(16.0));
            }
            if layout.show_text && !layout.stacked {
                slot = slot.min_w(px(120.0)).flex_shrink_0().justify_end();
                if rtl {
                    slot = slot.justify_start();
                }
            } else {
                slot = if rtl {
                    slot.mr(px(indent))
                } else {
                    slot.ml(px(indent))
                };
                if self.stretch {
                    slot = slot.flex_col().items_stretch();
                } else if rtl {
                    slot = slot.justify_end();
                }
            }
            // The expander's trailing control owns its hit area. GPUI dispatches
            // mouse events to all overlapping hitboxes, including ancestors.
            body = body.child(if is_header {
                slot.child(div().block_mouse_except_scroll().child(content))
            } else {
                slot.child(content)
            });
        }
        row = row.child(body);
        if let Row::Header { expanded } = self.row {
            let frame =
                FluentAnimator::step_up_down_chevron(key, self.enabled, expanded, window, cx);
            row = row.aria_expanded(expanded).child(
                div().mx(px(8.0)).size(px(32.0)).flex_shrink_0().child(
                    with_tooltip(
                        format!("{}-chevron", self.id),
                        up_down_chevron_canvas(frame, b.text, 32.0, 32.0),
                        "Show all settings",
                    )
                    .enabled(self.enabled),
                ),
            );
        } else if self.clickable && self.show_action {
            let name = self
                .action
                .unwrap_or_else(|| if rtl { "chevron_left" } else { "chevron_right" }.into());
            let icon = font_icon(name).size(13.0).color(b.text);
            let mut action = div().size(px(13.0)).flex_shrink_0();
            action = if rtl {
                action.mr(px(14.0))
            } else {
                action.ml(px(14.0))
            };
            row = row.child(if let Some(tip) = self.action_tooltip {
                action.child(
                    with_tooltip(format!("{}-action", self.id), icon, tip).enabled(self.enabled),
                )
            } else {
                action.child(icon)
            });
        }
        if interactive {
            row = click_target(row, key, window, cx);
            if let Some(cb) = self.on_click {
                row = row.on_click(move |_, w, cx| cb(w, cx));
            }
        } else if !self.enabled {
            row = row
                .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                .capture_key_down(|ev, w, cx| {
                    if ev.keystroke.key != "tab" {
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                })
                .child(div().absolute().inset_0().block_mouse_except_scroll());
        }
        row
    }
}

pub fn settings_card(id: impl Into<ElementId>, header: impl Into<SharedString>) -> SettingsCard {
    SettingsCard::new(id, header)
}

#[cfg(test)]
mod tests {
    use super::{Layout, SettingsCardContentAlignment::*};

    #[test]
    fn breakpoints_use_the_card_width_and_are_exclusive() {
        let layout = |width| Layout::at(width, Right, 476.0, 286.0);
        assert!(!layout(476.0).stacked);
        assert!(layout(475.0).stacked);
        assert!(layout(286.0).show_icon);
        assert!(!layout(285.0).show_icon);
        assert!(layout(285.0).show_text);
    }

    #[test]
    fn alignment_and_overrides() {
        let left = Layout::at(900.0, Left, 476.0, 286.0);
        assert!(!left.show_text && !left.show_icon);
        assert!(Layout::at(900.0, Vertical, 476.0, 286.0).stacked);
        assert!(!Layout::at(599.0, Right, 800.0, 600.0).show_icon);
        assert!(Layout::at(799.0, Right, 800.0, 600.0).stacked);
    }
}
