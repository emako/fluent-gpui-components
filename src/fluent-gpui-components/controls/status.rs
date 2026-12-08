mod info_badge;
mod info_bar;
mod progress;
mod tooltip;

use gpui::Hsla;

use crate::theme::rgb_bytes;

pub use info_badge::{BadgeMode, BadgeSeverity, InfoBadge, info_badge};
pub use info_bar::{InfoBar, InfoBarSeverity, info_bar};
pub use progress::{ProgressBar, ProgressRing, ProgressState, progress_bar, progress_ring};
pub use tooltip::{
    TOOLTIP_CORNER_RADIUS, TOOLTIP_CURSOR_ANCHOR_H, TOOLTIP_DELAY_MS, TOOLTIP_FONT_SIZE,
    TOOLTIP_LINE_HEIGHT, TOOLTIP_MAX_WIDTH, TOOLTIP_PAD_BOTTOM, TOOLTIP_PAD_LEFT,
    TOOLTIP_PAD_RIGHT, TOOLTIP_PAD_TOP, TOOLTIP_RESHOW_WINDOW_SECS, ToolTip, ToolTipHost,
    TooltipManager, tooltip, with_tooltip,
};

#[allow(dead_code)]
pub fn accent_fallback() -> Hsla {
    rgb_bytes(0, 95, 184)
}
