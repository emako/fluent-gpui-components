use gpui::{
    App, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    div, px,
};

use crate::icon::font_icon;
use crate::theme::ActiveFluentTheme;

// Exact WinUI 3 / `vendor/fluxent` InfoBadge metrics
// (`flux_factory.c:472-476`, `flux_progress_record.c:304-343`).
const BADGE_DOT_SIZE: f32 = 8.0;
const BADGE_HEIGHT: f32 = 16.0;
const BADGE_WIDTH_SINGLE: f32 = 16.0;
const BADGE_WIDTH_DOUBLE: f32 = 24.0;
const BADGE_WIDTH_TRIPLE: f32 = 30.0;
const BADGE_TEXT_PAD_X: f32 = 4.0;
const BADGE_TEXT_PAD_BOTTOM: f32 = 2.0;
const BADGE_FONT_SIZE: f32 = 11.0;
const BADGE_ICON_SIZE: f32 = 10.0;

/// InfoBadge display mode matching `FluxInfoBadgeMode` / `oxent::BadgeMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeMode {
    #[default]
    Dot,
    Number,
    Icon,
}

/// InfoBadge semantic tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeSeverity {
    #[default]
    Attention,
    Informational,
    Success,
    Caution,
    Critical,
}

/// Exact port of `info_badge_default_size` (`vendor/fluxent/src/controls/factory/flux_factory.c:472-476`).
pub(crate) fn info_badge_default_size(mode: BadgeMode, value: i32) -> (f32, f32) {
    match mode {
        BadgeMode::Dot => (BADGE_DOT_SIZE, BADGE_DOT_SIZE),
        BadgeMode::Icon => (BADGE_WIDTH_SINGLE, BADGE_HEIGHT),
        BadgeMode::Number => {
            let w = if value < 10 {
                BADGE_WIDTH_SINGLE
            } else if value < 100 {
                BADGE_WIDTH_DOUBLE
            } else {
                BADGE_WIDTH_TRIPLE
            };
            (w, BADGE_HEIGHT)
        }
    }
}

/// WinUI 3 `InfoBadge` control ported 1-to-1 from
/// `vendor/fluxent/src/controls/draw/flux_progress_record.c:304-343` and
/// `vendor/fluxent/src/controls/factory/flux_factory.c:472-508`:
/// - `Dot`: `8×8` filled accent circle.
/// - `Number`: hidden when `value < 1` (reserving `16×16`), otherwise `16px`-tall pill
///   (`16px` / `24px` / `30px` min width for 1 / 2 / 3+ digits), exact `%d` label at `11px` Regular.
/// - `Icon`: `16×16` filled circle with `10px` centered glyph.
#[derive(IntoElement)]
pub struct InfoBadge {
    mode: BadgeMode,
    severity: BadgeSeverity,
    background: Option<Hsla>,
    value: i32,
    icon: Option<SharedString>,
}

impl InfoBadge {
    pub fn new() -> Self {
        Self {
            mode: BadgeMode::Dot,
            severity: BadgeSeverity::Attention,
            background: None,
            value: 0,
            icon: None,
        }
    }

    pub fn mode(mut self, mode: BadgeMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn severity(mut self, severity: BadgeSeverity) -> Self {
        self.severity = severity;
        self
    }

    pub fn background(mut self, color: Hsla) -> Self {
        self.background = Some(color);
        self
    }

    pub fn value(mut self, value: i32) -> Self {
        self.mode = BadgeMode::Number;
        self.value = value;
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.mode = BadgeMode::Icon;
        let s: SharedString = icon.into();
        self.icon = if s.is_empty() { None } else { Some(s) };
        self
    }
}

impl Default for InfoBadge {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for InfoBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let bg: Hsla = self.background.unwrap_or(match self.severity {
            BadgeSeverity::Attention => colors.accent_default,
            BadgeSeverity::Informational => colors.text_secondary,
            BadgeSeverity::Success => colors.info_success.icon_bg,
            BadgeSeverity::Caution => colors.info_warning.icon_bg,
            BadgeSeverity::Critical => colors.info_error.icon_bg,
        });
        let fg = colors.text_on_accent_primary;
        let (default_w, default_h) = info_badge_default_size(self.mode, self.value);

        match self.mode {
            BadgeMode::Dot => div()
                .size(px(default_w))
                .rounded_full()
                .bg(bg)
                .flex_shrink_0(),
            BadgeMode::Number => {
                // Exact `badge_number` (`flux_progress_record.c:305`): values < 1 paint nothing
                // while retaining the default 16x16 layout slot (`info_badge_default_size`).
                if self.value < 1 {
                    return div().w(px(default_w)).h(px(default_h)).flex_shrink_0();
                }
                div()
                    .h(px(default_h))
                    .min_w(px(default_w))
                    .px(px(BADGE_TEXT_PAD_X))
                    .pb(px(BADGE_TEXT_PAD_BOTTOM))
                    .rounded_full()
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .text_size(px(BADGE_FONT_SIZE))
                    .line_height(px(BADGE_HEIGHT - BADGE_TEXT_PAD_BOTTOM))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(fg)
                    .child(self.value.to_string())
            }
            BadgeMode::Icon => {
                let mut badge = div()
                    .size(px(default_w))
                    .rounded_full()
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0();
                if let Some(glyph) = self.icon {
                    badge = badge.child(font_icon(glyph).size(BADGE_ICON_SIZE).color(fg));
                }
                badge
            }
        }
    }
}

pub fn info_badge() -> InfoBadge {
    InfoBadge::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_badge_default_sizes_match_fluxent() {
        assert_eq!(info_badge_default_size(BadgeMode::Dot, 0), (8.0, 8.0));
        assert_eq!(info_badge_default_size(BadgeMode::Icon, 0), (16.0, 16.0));
        assert_eq!(info_badge_default_size(BadgeMode::Number, 0), (16.0, 16.0));
        assert_eq!(info_badge_default_size(BadgeMode::Number, 9), (16.0, 16.0));
        assert_eq!(info_badge_default_size(BadgeMode::Number, 10), (24.0, 16.0));
        assert_eq!(info_badge_default_size(BadgeMode::Number, 99), (24.0, 16.0));
        assert_eq!(
            info_badge_default_size(BadgeMode::Number, 100),
            (30.0, 16.0)
        );
    }
}
