use gpui::{
    App, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};

use crate::theme::ActiveFluentTheme;

/// Default Segoe Fluent Icons font family on Windows 11 (falls back cleanly if unavailable).
pub const ICON_FONT_FAMILY: &str = "Segoe Fluent Icons";

/// Complete Fluent Design icon lookup table ported 1-to-1 from `vendor/fluxent/src/render/flux_icon.h`.
pub const FLUENT_ICONS: &[(&str, &str)] = &[
    ("Accept", "\u{E8FB}"),
    ("Add", "\u{E710}"),
    ("Back", "\u{E72B}"),
    ("Camera", "\u{E722}"),
    ("Cancel", "\u{E711}"),
    ("CaretSolidDown", "\u{EDDC}"),
    ("CaretSolidLeft", "\u{EDD9}"),
    ("CaretSolidRight", "\u{EDDA}"),
    ("CaretSolidUp", "\u{EDDB}"),
    ("Check", "\u{E8FB}"),
    ("CheckMark", "\u{E73E}"),
    ("CheckboxComposite", "\u{E73A}"),
    ("ChevronDown", "\u{E70D}"),
    ("ChevronLeft", "\u{E76B}"),
    ("ChevronRight", "\u{E76C}"),
    ("ChevronUp", "\u{E70E}"),
    ("Close", "\u{E711}"),
    ("Copy", "\u{E8C8}"),
    ("Cut", "\u{E8C6}"),
    ("DateTime", "\u{EC92}"),
    ("Delete", "\u{E74D}"),
    ("Download", "\u{E896}"),
    ("Edit", "\u{E70F}"),
    ("Emoji", "\u{E76E}"),
    ("Favorite", "\u{E734}"),
    ("Filter", "\u{E71C}"),
    ("Flag", "\u{E7C1}"),
    ("Folder", "\u{E8B7}"),
    ("Font", "\u{E8D2}"),
    ("Forward", "\u{E72A}"),
    ("Gear", "\u{E713}"),
    ("GlobalNavButton", "\u{E700}"),
    ("Globe", "\u{E774}"),
    ("Heart", "\u{EB51}"),
    ("Help", "\u{E897}"),
    ("Hide", "\u{ED1A}"),
    ("Home", "\u{E80F}"),
    ("Import", "\u{E8B5}"),
    ("Info", "\u{E946}"),
    ("Keyboard", "\u{E765}"),
    ("Like", "\u{EB51}"),
    ("Link", "\u{E71B}"),
    ("List", "\u{EA37}"),
    ("Location", "\u{E81D}"),
    ("Lock", "\u{E72E}"),
    ("Mail", "\u{E715}"),
    ("Message", "\u{E8BD}"),
    ("Mic", "\u{E720}"),
    ("Minus", "\u{E738}"),
    ("More", "\u{E712}"),
    ("MoveToFolder", "\u{E8DE}"),
    ("Mute", "\u{E74F}"),
    ("NewFolder", "\u{E8F4}"),
    ("Next", "\u{E893}"),
    ("OpenFile", "\u{E8E5}"),
    ("Paste", "\u{E77F}"),
    ("Pause", "\u{E769}"),
    ("People", "\u{E716}"),
    ("Phone", "\u{E717}"),
    ("Pin", "\u{E718}"),
    ("Play", "\u{E768}"),
    ("Plus", "\u{E710}"),
    ("PreviewLink", "\u{E8A1}"),
    ("Previous", "\u{E892}"),
    ("Print", "\u{E749}"),
    ("RedEye", "\u{E7B3}"),
    ("Redo", "\u{E7A6}"),
    ("Refresh", "\u{E72C}"),
    ("Rename", "\u{E8AC}"),
    ("Repair", "\u{E90F}"),
    ("Save", "\u{E74E}"),
    ("Search", "\u{E721}"),
    ("Send", "\u{E724}"),
    ("Settings", "\u{E713}"),
    ("Share", "\u{E72D}"),
    ("SlideShow", "\u{E173}"),
    ("Sort", "\u{E8CB}"),
    ("Sound", "\u{E767}"),
    ("Star", "\u{E734}"),
    ("StarFilled", "\u{E735}"),
    ("Stop", "\u{E71A}"),
    ("Sync", "\u{E895}"),
    ("TaskView", "\u{E7C4}"),
    ("TiltDown", "\u{E80A}"),
    ("Trash", "\u{E74D}"),
    ("Undo", "\u{E7A7}"),
    ("Unlock", "\u{E785}"),
    ("Upload", "\u{E898}"),
    ("Video", "\u{E714}"),
    ("View", "\u{E890}"),
    ("Volume", "\u{E767}"),
    ("Warning", "\u{E7BA}"),
    ("ZoomIn", "\u{E8A3}"),
    ("ZoomOut", "\u{E71F}"),
    // Window caption glyphs
    ("ChromeMinimize", "\u{E921}"),
    ("ChromeMaximize", "\u{E922}"),
    ("ChromeRestore", "\u{E923}"),
    ("ChromeClose", "\u{E8BB}"),
];

/// Lookup a named Fluent icon codepoint (binary search or linear fallback), returning the input verbatim if it is already a raw glyph.
pub fn resolve_icon_glyph(name_or_glyph: &str) -> SharedString {
    if name_or_glyph.is_empty() {
        return SharedString::default();
    }
    if let Some((_, cp)) = FLUENT_ICONS.iter().find(|(k, _)| *k == name_or_glyph) {
        return SharedString::from(*cp);
    }
    SharedString::from(name_or_glyph.to_string())
}

/// WinUI 3 `FontIcon` element ported from `flux_font_icon_data.h` / `oxent::fonticon`.
#[derive(IntoElement)]
pub struct FontIcon {
    glyph: SharedString,
    font_family: Option<SharedString>,
    size: f32,
    color: Option<Hsla>,
    mirror_rtl: bool,
}

impl FontIcon {
    pub fn new(glyph: impl Into<SharedString>) -> Self {
        Self {
            glyph: glyph.into(),
            font_family: None,
            size: 16.0,
            color: None,
            mirror_rtl: false,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn mirror_rtl(mut self, mirror: bool) -> Self {
        self.mirror_rtl = mirror;
        self
    }
}

impl RenderOnce for FontIcon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.fluent_theme();
        let resolved = if self.font_family.is_none() {
            resolve_icon_glyph(&self.glyph)
        } else {
            self.glyph
        };
        let family = self
            .font_family
            .unwrap_or_else(|| SharedString::from(ICON_FONT_FAMILY));
        let fg = self.color.unwrap_or(theme.colors.text_primary);

        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .font_family(family)
            .text_size(px(self.size))
            .line_height(px(self.size))
            .text_color(fg)
            .child(resolved)
    }
}

/// Shorthand constructor for `FontIcon`.
pub fn font_icon(glyph: impl Into<SharedString>) -> FontIcon {
    FontIcon::new(glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_lookup_resolves_named_and_raw_glyphs() {
        assert_eq!(resolve_icon_glyph("Home").as_ref(), "\u{E80F}");
        assert_eq!(resolve_icon_glyph("Settings").as_ref(), "\u{E713}");
        assert_eq!(resolve_icon_glyph("\u{E734}").as_ref(), "\u{E734}");
    }
}
