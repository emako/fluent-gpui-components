use gpui::{
    App, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};

use crate::theme::ActiveFluentTheme;

/// Family name inside the bundled Fluent System Icons Regular file.
/// Loaded by [`crate::init`] from `fonts/FluentSystemIcons-Regular.ttf`.
pub const ICON_FONT_FAMILY: &str = "FluentSystemIcons-Regular";

/// Named glyphs from Fluent System Icons Regular (`fonts/FluentSystemIcons-Regular.ttf`,
/// commit `a3de63245b4fa49c30e20d9838593a105affe774`). Names match `flux_icon.h`.
/// Codepoints are the `ic_fluent_*_20_regular` glyphs whose shapes match those Segoe icons.
pub const FLUENT_ICONS: &[(&str, &str)] = &[
    ("Accept", "\u{F294}"),
    ("Add", "\u{F109}"),
    ("Back", "\u{F15B}"),
    ("Camera", "\u{F254}"),
    ("Cancel", "\u{F369}"),
    ("CaretSolidDown", "\u{F261}"),
    ("CaretSolidLeft", "\u{F265}"),
    ("CaretSolidRight", "\u{F269}"),
    ("CaretSolidUp", "\u{E2A9}"),
    ("Check", "\u{F294}"),
    ("CheckMark", "\u{F294}"),
    ("CheckboxComposite", "\u{F28D}"),
    ("ChevronDown", "\u{F2A3}"),
    ("ChevronLeft", "\u{F2AA}"),
    ("ChevronRight", "\u{F2B0}"),
    ("ChevronUp", "\u{F2B6}"),
    ("Close", "\u{F369}"),
    ("Copy", "\u{F32B}"),
    ("Cut", "\u{F33A}"),
    ("DateTime", "\u{F21D}"),
    ("Delete", "\u{F34C}"),
    ("Download", "\u{F150}"),
    ("Edit", "\u{F3DD}"),
    ("Emoji", "\u{F3E0}"),
    ("Favorite", "\u{F70F}"),
    ("Filter", "\u{F406}"),
    ("Flag", "\u{F40B}"),
    ("Folder", "\u{F418}"),
    ("Font", "\u{F7E4}"),
    ("Forward", "\u{F181}"),
    ("Gear", "\u{F6A9}"),
    ("GlobalNavButton", "\u{F560}"),
    ("Globe", "\u{F45A}"),
    ("Heart", "\u{F479}"),
    ("Help", "\u{F63D}"),
    ("Hide", "\u{E5F5}"),
    ("Home", "\u{F480}"),
    ("Import", "\u{F150}"),
    ("Info", "\u{F4A3}"),
    ("Keyboard", "\u{F4B8}"),
    ("Like", "\u{F81F}"),
    ("Link", "\u{F4E4}"),
    ("List", "\u{ECD9}"),
    ("Location", "\u{F4F8}"),
    ("Lock", "\u{E78F}"),
    ("Mail", "\u{F506}"),
    ("Message", "\u{F286}"),
    ("Mic", "\u{E7F9}"),
    ("Minus", "\u{EBD0}"),
    ("More", "\u{E824}"),
    ("MoveToFolder", "\u{E64C}"),
    ("Mute", "\u{EB4F}"),
    ("NewFolder", "\u{F41C}"),
    ("Next", "\u{F569}"),
    ("OpenFile", "\u{F42E}"),
    ("Paste", "\u{F2D5}"),
    ("Pause", "\u{F5A1}"),
    ("People", "\u{F5A8}"),
    ("Phone", "\u{E270}"),
    ("Pin", "\u{F601}"),
    ("Play", "\u{F605}"),
    ("Plus", "\u{F109}"),
    ("PreviewLink", "\u{F625}"),
    ("Previous", "\u{F628}"),
    ("Print", "\u{F62A}"),
    ("RedEye", "\u{E5F2}"),
    ("Redo", "\u{F16E}"),
    ("Refresh", "\u{F13D}"),
    ("Rename", "\u{F669}"),
    ("Repair", "\u{EE86}"),
    ("Save", "\u{F67F}"),
    ("Search", "\u{F68F}"),
    ("Send", "\u{F699}"),
    ("Settings", "\u{F6A9}"),
    ("Share", "\u{F6AF}"),
    ("SlideShow", "\u{F05D1}"),
    ("Sort", "\u{F18A}"),
    ("Sound", "\u{EB42}"),
    ("Star", "\u{F70F}"),
    ("StarFilled", "\u{F70F}"),
    ("Stop", "\u{F75A}"),
    ("Sync", "\u{F190}"),
    ("TaskView", "\u{EB96}"),
    ("TiltDown", "\u{F462}"),
    ("Trash", "\u{F34C}"),
    ("Undo", "\u{F199}"),
    ("Unlock", "\u{E795}"),
    ("Upload", "\u{F1A4}"),
    ("Video", "\u{F84C}"),
    ("View", "\u{E5F2}"),
    ("Volume", "\u{EB42}"),
    ("Warning", "\u{F869}"),
    ("WeatherMoon", "\u{F87D}"),
    ("WeatherSunny", "\u{F8A1}"),
    ("ZoomIn", "\u{F8C4}"),
    ("ZoomOut", "\u{F8C6}"),
    ("ChromeMinimize", "\u{EBD0}"),
    ("ChromeMaximize", "\u{E7EB}"),
    ("ChromeRestore", "\u{EB96}"),
    ("ChromeClose", "\u{F369}"),
];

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
        assert_eq!(resolve_icon_glyph("Home").as_ref(), "\u{F480}");
        assert_eq!(resolve_icon_glyph("Settings").as_ref(), "\u{F6A9}");
        assert_eq!(resolve_icon_glyph("WeatherSunny").as_ref(), "\u{F8A1}");
        assert_eq!(resolve_icon_glyph("WeatherMoon").as_ref(), "\u{F87D}");
        assert_eq!(resolve_icon_glyph("\u{E734}").as_ref(), "\u{E734}");
    }
}
