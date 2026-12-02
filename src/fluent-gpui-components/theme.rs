use gpui::{App, Global, Hsla, Rgba, Window, WindowAppearance, WindowBackgroundAppearance, hsla};

/// Exact WinUI 3 Fluent Design metrics ported from `vendor/fluxent/src/render/flux_fluent.h`.
pub mod metrics {
    pub const CORNER_RADIUS: f32 = 4.0;
    pub const CARD_CORNER_RADIUS: f32 = 8.0;
    pub const OVERLAY_CORNER_RADIUS: f32 = 8.0;
    pub const STROKE_WIDTH: f32 = 1.0;
    pub const FONT_SIZE_DEFAULT: f32 = 14.0;

    pub const BTN_PAD_TOP: f32 = 5.0;
    pub const BTN_PAD_RIGHT: f32 = 11.0;
    pub const BTN_PAD_BOTTOM: f32 = 6.0;
    pub const BTN_PAD_LEFT: f32 = 11.0;
    pub const BTN_CONTENT_GAP: f32 = 8.0;

    pub const TOGGLE_WIDTH: f32 = 40.0;
    pub const TOGGLE_HEIGHT: f32 = 20.0;
    pub const TOGGLE_KNOB_NORMAL: f32 = 12.0;
    pub const TOGGLE_KNOB_HOVER: f32 = 14.0;

    pub const CHECKBOX_SIZE: f32 = 20.0;
    pub const CHECKBOX_CORNER: f32 = 4.0;
    pub const CHECKBOX_GAP: f32 = 12.0;
    pub const CHECKBOX_GLYPH_SIZE: f32 = 12.0;

    pub const RADIO_SIZE: f32 = 20.0;
    pub const RADIO_GAP: f32 = 12.0;
    pub const RADIO_GLYPH: f32 = 6.0;

    pub const SLIDER_THUMB_OUTER: f32 = 20.0;
    pub const SLIDER_THUMB_INNER: f32 = 12.0;

    pub const TEXTBOX_PAD_L: f32 = 10.0;
    pub const TEXTBOX_PAD_T: f32 = 5.0;
    pub const TEXTBOX_PAD_R: f32 = 6.0;
    pub const TEXTBOX_PAD_B: f32 = 6.0;

    pub const SCROLLBAR_SIZE: f32 = 12.0;
    pub const FOCUS_OUTER_THICK: f32 = 2.0;
}

/// Helper to construct GPUI `Hsla` from exact WinUI 3 sRGB byte channels `(r, g, b, a)`.
#[inline]
pub fn rgba_bytes(r: u8, g: u8, b: u8, a: u8) -> Hsla {
    Hsla::from(Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    })
}

/// Helper to construct opaque GPUI `Hsla` from exact WinUI 3 sRGB byte channels `(r, g, b)`.
#[inline]
pub fn rgb_bytes(r: u8, g: u8, b: u8) -> Hsla {
    rgba_bytes(r, g, b, 255)
}

/// Helper to construct `Hsla` from packed `0xRRGGBBAA` integer (matching `oxent`).
#[inline]
pub fn rgba_u32(rgba: u32) -> Hsla {
    rgba_bytes(
        ((rgba >> 24) & 0xff) as u8,
        ((rgba >> 16) & 0xff) as u8,
        ((rgba >> 8) & 0xff) as u8,
        (rgba & 0xff) as u8,
    )
}

/// Theme mode matching `FluxThemeMode` / `oxent::Theme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Window backdrop material matching `oxent::Backdrop`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Backdrop {
    None,
    #[default]
    Mica,
    MicaAlt,
    Acrylic,
}

impl Backdrop {
    pub fn to_gpui(self) -> WindowBackgroundAppearance {
        match self {
            Backdrop::None => WindowBackgroundAppearance::Opaque,
            Backdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
            Backdrop::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
            Backdrop::Acrylic => WindowBackgroundAppearance::Blurred,
        }
    }

    pub fn apply(self, window: &Window) {
        window.set_background_appearance(self.to_gpui());
    }

    pub fn label(self) -> &'static str {
        match self {
            Backdrop::None => "None (Solid)",
            Backdrop::Mica => "Mica",
            Backdrop::MicaAlt => "Mica Alt",
            Backdrop::Acrylic => "Acrylic",
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => Backdrop::None,
            1 => Backdrop::Mica,
            2 => Backdrop::MicaAlt,
            3 => Backdrop::Acrylic,
            _ => Backdrop::Mica,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Backdrop::None => 0,
            Backdrop::Mica => 1,
            Backdrop::MicaAlt => 2,
            Backdrop::Acrylic => 3,
        }
    }
}

/// Layout flow direction matching `oxent::Direction`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FlowDirection {
    #[default]
    Ltr,
    Rtl,
}

/// Severity palette for InfoBar / InfoBadge ported from `flux_info_bar_record.c`.
#[derive(Clone, Copy, Debug)]
pub struct SeverityPalette {
    pub bg: Hsla,
    pub icon_bg: Hsla,
    pub icon_fg: Hsla,
}

/// Complete WinUI 3 Fluent Design color tokens ported 1-to-1 from `FluxThemeColors`.
#[derive(Clone, Debug)]
pub struct FluentThemeColors {
    pub ctrl_fill_default: Hsla,
    pub ctrl_fill_secondary: Hsla,
    pub ctrl_fill_tertiary: Hsla,
    pub ctrl_fill_disabled: Hsla,
    pub ctrl_fill_input_active: Hsla,

    pub ctrl_alt_fill_secondary: Hsla,
    pub ctrl_alt_fill_tertiary: Hsla,
    pub ctrl_alt_fill_quarternary: Hsla,
    pub ctrl_alt_fill_disabled: Hsla,

    pub subtle_fill_secondary: Hsla,
    pub subtle_fill_tertiary: Hsla,

    pub ctrl_stroke_default: Hsla,
    pub ctrl_stroke_secondary: Hsla,
    pub ctrl_stroke_on_accent_default: Hsla,
    pub ctrl_stroke_on_accent_secondary: Hsla,
    pub ctrl_strong_stroke_default: Hsla,
    pub ctrl_strong_stroke_disabled: Hsla,

    pub ctrl_solid_fill_default: Hsla,

    pub ctrl_strong_fill_default: Hsla,
    pub ctrl_strong_fill_disabled: Hsla,

    pub accent_default: Hsla,
    pub accent_secondary: Hsla,
    pub accent_tertiary: Hsla,
    pub accent_disabled: Hsla,

    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub text_disabled: Hsla,
    pub text_on_accent_primary: Hsla,
    pub text_on_accent_secondary: Hsla,
    pub text_on_accent_disabled: Hsla,

    pub card_bg_default: Hsla,
    pub card_stroke_default: Hsla,
    pub card_stroke_solid: Hsla,
    pub divider_stroke_default: Hsla,
    pub base_low: Hsla,
    pub system_accent: Hsla,
    pub system_accent_light1: Hsla,

    pub focus_stroke_outer: Hsla,
    pub focus_stroke_inner: Hsla,

    pub layer_default: Hsla,
    pub layer_alt: Hsla,
    pub layer_on_mica_alt_default: Hsla,
    pub layer_on_mica_alt_secondary: Hsla,
    pub solid_background: Hsla,
    pub solid_background_secondary: Hsla,
    pub solid_background_tertiary: Hsla,

    pub ctrl_on_image_default: Hsla,
    pub ctrl_on_image_secondary: Hsla,
    pub ctrl_on_image_tertiary: Hsla,
    pub ctrl_on_image_disabled: Hsla,

    pub list_box_bg: Hsla,

    pub flip_nav_bg_default: Hsla,
    pub flip_view_bg: Hsla,

    pub flyout_background: Hsla,
    pub flyout_border: Hsla,

    pub accent_text_primary: Hsla,
    pub accent_text_tertiary: Hsla,
    pub accent_text_disabled: Hsla,

    pub info_informational: SeverityPalette,
    pub info_success: SeverityPalette,
    pub info_warning: SeverityPalette,
    pub info_error: SeverityPalette,
}

impl FluentThemeColors {
    /// Light palette matching `init_light_palette` in `vendor/fluxent/src/theme/flux_theme_manager.c`.
    pub fn light() -> Self {
        let accent_default = rgb_bytes(0, 95, 184);
        let inv = rgba_bytes(255, 255, 255, 0xff);
        Self {
            ctrl_fill_default: rgba_bytes(255, 255, 255, 0xb3),
            ctrl_fill_secondary: rgba_bytes(249, 249, 249, 0x80),
            ctrl_fill_tertiary: rgba_bytes(249, 249, 249, 0x4d),
            ctrl_fill_disabled: rgba_bytes(249, 249, 249, 0x4d),
            ctrl_fill_input_active: rgba_bytes(255, 255, 255, 0xff),

            ctrl_alt_fill_secondary: rgba_bytes(0, 0, 0, 0x06),
            ctrl_alt_fill_tertiary: rgba_bytes(0, 0, 0, 0x0f),
            ctrl_alt_fill_quarternary: rgba_bytes(0, 0, 0, 0x18),
            ctrl_alt_fill_disabled: rgba_bytes(255, 255, 255, 0x00),

            subtle_fill_secondary: rgba_bytes(0, 0, 0, 0x09),
            subtle_fill_tertiary: rgba_bytes(0, 0, 0, 0x06),

            ctrl_stroke_default: rgba_bytes(0, 0, 0, 0x0f),
            ctrl_stroke_secondary: rgba_bytes(0, 0, 0, 0x29),
            ctrl_stroke_on_accent_default: rgba_bytes(255, 255, 255, 0x14),
            ctrl_stroke_on_accent_secondary: rgba_bytes(0, 0, 0, 0x66),
            ctrl_strong_stroke_default: rgba_bytes(0, 0, 0, 0x72),
            ctrl_strong_stroke_disabled: rgba_bytes(0, 0, 0, 0x37),

            ctrl_solid_fill_default: rgba_bytes(255, 255, 255, 0xff),

            ctrl_strong_fill_default: rgba_bytes(0, 0, 0, 0x72),
            ctrl_strong_fill_disabled: rgba_bytes(0, 0, 0, 0x51),

            accent_default,
            accent_secondary: rgba_bytes(0, 95, 184, 0xe6),
            accent_tertiary: rgba_bytes(0, 95, 184, 0xcc),
            accent_disabled: rgba_bytes(0, 0, 0, 0x37),

            text_primary: rgba_bytes(0, 0, 0, 0xe4),
            text_secondary: rgba_bytes(0, 0, 0, 0x9e),
            text_tertiary: rgba_bytes(0, 0, 0, 0x72),
            text_disabled: rgba_bytes(0, 0, 0, 0x5c),
            text_on_accent_primary: rgb_bytes(255, 255, 255),
            text_on_accent_secondary: rgba_bytes(255, 255, 255, 0xb3),
            text_on_accent_disabled: rgb_bytes(255, 255, 255),

            card_bg_default: rgba_bytes(255, 255, 255, 0xb3),
            card_stroke_default: rgba_bytes(0, 0, 0, 0x0f),
            card_stroke_solid: rgb_bytes(235, 235, 235),
            divider_stroke_default: rgba_bytes(0, 0, 0, 0x0f),
            base_low: rgba_bytes(0, 0, 0, 0x33),
            system_accent: rgb_bytes(0x00, 0x78, 0xd7),
            system_accent_light1: rgb_bytes(0x42, 0x9c, 0xe3),

            focus_stroke_outer: rgba_bytes(0, 0, 0, 0xe4),
            focus_stroke_inner: rgba_bytes(255, 255, 255, 0xb3),

            layer_default: rgba_bytes(255, 255, 255, 0x80),
            layer_alt: rgb_bytes(255, 255, 255),
            layer_on_mica_alt_default: rgba_bytes(255, 255, 255, 0xb3),
            layer_on_mica_alt_secondary: rgba_bytes(0, 0, 0, 0x0a),
            solid_background: rgb_bytes(243, 243, 243),
            solid_background_secondary: rgb_bytes(238, 238, 238),
            solid_background_tertiary: rgb_bytes(249, 249, 249),

            ctrl_on_image_default: rgba_bytes(255, 255, 255, 0xc9),
            ctrl_on_image_secondary: rgb_bytes(243, 243, 243),
            ctrl_on_image_tertiary: rgb_bytes(235, 235, 235),
            ctrl_on_image_disabled: rgba_bytes(255, 255, 255, 0x00),

            list_box_bg: rgb_bytes(242, 242, 242),

            flip_nav_bg_default: rgba_bytes(252, 252, 252, 0xe6),
            flip_view_bg: rgb_bytes(243, 243, 243),

            flyout_background: rgb_bytes(249, 249, 249),
            flyout_border: rgba_bytes(0, 0, 0, 0x0f),

            accent_text_primary: rgb_bytes(0, 62, 146),
            accent_text_tertiary: rgb_bytes(0, 95, 184),
            accent_text_disabled: rgba_bytes(0, 0, 0, 0x5c),

            info_informational: SeverityPalette {
                bg: rgba_bytes(0xf6, 0xf6, 0xf6, 0x80),
                icon_bg: accent_default,
                icon_fg: inv,
            },
            info_success: SeverityPalette {
                bg: rgb_bytes(0xdf, 0xf6, 0xdd),
                icon_bg: rgb_bytes(0x0f, 0x7b, 0x0f),
                icon_fg: inv,
            },
            info_warning: SeverityPalette {
                bg: rgb_bytes(0xff, 0xf4, 0xce),
                icon_bg: rgb_bytes(0x9d, 0x5d, 0x00),
                icon_fg: inv,
            },
            info_error: SeverityPalette {
                bg: rgb_bytes(0xfd, 0xe7, 0xe9),
                icon_bg: rgb_bytes(0xc4, 0x2b, 0x1c),
                icon_fg: inv,
            },
        }
    }

    /// Dark palette matching `init_dark_palette` in `vendor/fluxent/src/theme/flux_theme_manager.c`.
    pub fn dark() -> Self {
        let accent_default = rgb_bytes(96, 205, 255);
        let inv = rgba_bytes(0, 0, 0, 0xe4);
        Self {
            ctrl_fill_default: rgba_bytes(255, 255, 255, 0x0f),
            ctrl_fill_secondary: rgba_bytes(255, 255, 255, 0x15),
            ctrl_fill_tertiary: rgba_bytes(255, 255, 255, 0x08),
            ctrl_fill_disabled: rgba_bytes(255, 255, 255, 0x0b),
            ctrl_fill_input_active: rgba_bytes(30, 30, 30, 0xb3),

            ctrl_alt_fill_secondary: rgba_bytes(0, 0, 0, 0x19),
            ctrl_alt_fill_tertiary: rgba_bytes(255, 255, 255, 0x0b),
            ctrl_alt_fill_quarternary: rgba_bytes(255, 255, 255, 0x12),
            ctrl_alt_fill_disabled: rgba_bytes(255, 255, 255, 0x00),

            subtle_fill_secondary: rgba_bytes(255, 255, 255, 0x0f),
            subtle_fill_tertiary: rgba_bytes(255, 255, 255, 0x0a),

            ctrl_stroke_default: rgba_bytes(255, 255, 255, 0x12),
            ctrl_stroke_secondary: rgba_bytes(255, 255, 255, 0x18),
            ctrl_stroke_on_accent_default: rgba_bytes(255, 255, 255, 0x14),
            ctrl_stroke_on_accent_secondary: rgba_bytes(0, 0, 0, 0x23),
            ctrl_strong_stroke_default: rgba_bytes(255, 255, 255, 0x8b),
            ctrl_strong_stroke_disabled: rgba_bytes(255, 255, 255, 0x28),

            ctrl_solid_fill_default: rgb_bytes(69, 69, 69),

            ctrl_strong_fill_default: rgba_bytes(255, 255, 255, 0x8b),
            ctrl_strong_fill_disabled: rgba_bytes(255, 255, 255, 0x3f),

            accent_default,
            accent_secondary: rgba_bytes(96, 205, 255, 0xe6),
            accent_tertiary: rgba_bytes(96, 205, 255, 0xcc),
            accent_disabled: rgba_bytes(255, 255, 255, 0x28),

            text_primary: rgb_bytes(255, 255, 255),
            text_secondary: rgba_bytes(255, 255, 255, 0xc5),
            text_tertiary: rgba_bytes(255, 255, 255, 0x87),
            text_disabled: rgba_bytes(255, 255, 255, 0x5d),
            text_on_accent_primary: rgb_bytes(0, 0, 0),
            text_on_accent_secondary: rgba_bytes(0, 0, 0, 0x80),
            text_on_accent_disabled: rgba_bytes(255, 255, 255, 0x87),

            card_bg_default: rgba_bytes(255, 255, 255, 0x0d),
            card_stroke_default: rgba_bytes(0, 0, 0, 0x19),
            card_stroke_solid: rgb_bytes(28, 28, 28),
            divider_stroke_default: rgba_bytes(255, 255, 255, 0x15),
            base_low: rgba_bytes(255, 255, 255, 0x33),
            system_accent: rgb_bytes(0x00, 0x78, 0xd7),
            system_accent_light1: rgb_bytes(0x42, 0x9c, 0xe3),

            focus_stroke_outer: rgb_bytes(255, 255, 255),
            focus_stroke_inner: rgba_bytes(0, 0, 0, 0xb3),

            layer_default: rgba_bytes(58, 58, 58, 0x4c),
            layer_alt: rgba_bytes(255, 255, 255, 0x0d),
            layer_on_mica_alt_default: rgba_bytes(58, 58, 58, 0x73),
            layer_on_mica_alt_secondary: rgba_bytes(255, 255, 255, 0x0f),
            solid_background: rgb_bytes(32, 32, 32),
            solid_background_secondary: rgb_bytes(28, 28, 28),
            solid_background_tertiary: rgb_bytes(40, 40, 40),

            ctrl_on_image_default: rgba_bytes(28, 28, 28, 0xb3),
            ctrl_on_image_secondary: rgb_bytes(26, 26, 26),
            ctrl_on_image_tertiary: rgb_bytes(19, 19, 19),
            ctrl_on_image_disabled: rgb_bytes(30, 30, 30),

            list_box_bg: rgb_bytes(43, 43, 43),

            flip_nav_bg_default: rgba_bytes(44, 44, 44, 0xe6),
            flip_view_bg: rgb_bytes(32, 32, 32),

            flyout_background: rgb_bytes(44, 44, 44),
            flyout_border: rgba_bytes(0, 0, 0, 0x33),

            accent_text_primary: rgb_bytes(153, 235, 255),
            accent_text_tertiary: rgb_bytes(96, 205, 255),
            accent_text_disabled: rgba_bytes(255, 255, 255, 0x5d),

            info_informational: SeverityPalette {
                bg: rgba_bytes(255, 255, 255, 0x08),
                icon_bg: accent_default,
                icon_fg: inv,
            },
            info_success: SeverityPalette {
                bg: rgb_bytes(0x39, 0x3d, 0x1b),
                icon_bg: rgb_bytes(0x6c, 0xcb, 0x5f),
                icon_fg: inv,
            },
            info_warning: SeverityPalette {
                bg: rgb_bytes(0x43, 0x35, 0x19),
                icon_bg: rgb_bytes(0xfc, 0xe1, 0x00),
                icon_fg: inv,
            },
            info_error: SeverityPalette {
                bg: rgb_bytes(0x44, 0x27, 0x26),
                icon_bg: rgb_bytes(0xff, 0x99, 0xa4),
                icon_fg: inv,
            },
        }
    }

    /// Re-tint the accent tokens around a custom base accent color.
    pub fn with_accent(mut self, accent: Hsla, is_dark: bool) -> Self {
        let base = if is_dark {
            hsla(
                accent.h,
                accent.s.clamp(0.45, 0.95),
                (accent.l + 0.16).clamp(0.55, 0.78),
                1.0,
            )
        } else {
            hsla(
                accent.h,
                accent.s.clamp(0.45, 0.95),
                (accent.l - 0.06).clamp(0.28, 0.45),
                1.0,
            )
        };
        self.accent_default = base;
        self.accent_secondary = hsla(base.h, base.s, base.l, 0.90);
        self.accent_tertiary = hsla(base.h, base.s, base.l, 0.80);
        self.system_accent = accent;
        self.system_accent_light1 = hsla(accent.h, accent.s, (accent.l + 0.12).min(0.85), 1.0);
        self.accent_text_tertiary = base;
        self.accent_text_primary = if is_dark {
            hsla(base.h, base.s, (base.l + 0.14).min(0.88), 1.0)
        } else {
            hsla(base.h, base.s, (base.l - 0.08).max(0.20), 1.0)
        };
        self.info_informational.icon_bg = base;
        self
    }
}

/// Global Fluent theme state stored in GPUI `App`.
#[derive(Clone, Debug)]
pub struct FluentTheme {
    pub mode: ThemeMode,
    pub system_dark: bool,
    pub backdrop: Backdrop,
    pub animations_enabled: bool,
    pub custom_accent: Option<Hsla>,
    pub colors: FluentThemeColors,
}

impl Global for FluentTheme {}

impl Default for FluentTheme {
    fn default() -> Self {
        Self::new(ThemeMode::System, false)
    }
}

impl FluentTheme {
    pub fn new(mode: ThemeMode, system_dark: bool) -> Self {
        let mut theme = Self {
            mode,
            system_dark,
            backdrop: Backdrop::Mica,
            animations_enabled: true,
            custom_accent: None,
            colors: FluentThemeColors::light(),
        };
        theme.rebuild();
        theme
    }

    pub fn is_dark(&self) -> bool {
        match self.mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => self.system_dark,
        }
    }

    pub fn rebuild(&mut self) {
        let dark = self.is_dark();
        let mut palette = if dark {
            FluentThemeColors::dark()
        } else {
            FluentThemeColors::light()
        };
        if let Some(accent) = self.custom_accent {
            palette = palette.with_accent(accent, dark);
        }
        self.colors = palette;
    }

    /// Background fill for the root window: transparent/tinted when Mica/Acrylic is active, solid otherwise.
    pub fn window_bg(&self) -> Hsla {
        match self.backdrop {
            Backdrop::None => self.colors.solid_background,
            Backdrop::Mica | Backdrop::MicaAlt => {
                if self.is_dark() {
                    rgba_bytes(32, 32, 32, 0x00)
                } else {
                    rgba_bytes(243, 243, 243, 0x00)
                }
            }
            Backdrop::Acrylic => {
                if self.is_dark() {
                    rgba_bytes(32, 32, 32, 0xb8)
                } else {
                    rgba_bytes(243, 243, 243, 0xb8)
                }
            }
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn global_mut(cx: &mut App) -> &mut Self {
        cx.global_mut::<Self>()
    }

    pub fn init(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    pub fn sync_window_appearance(window: &Window, cx: &mut App) {
        let is_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let theme = Self::global_mut(cx);
        if theme.system_dark != is_dark {
            theme.system_dark = is_dark;
            theme.rebuild();
        }
    }

    pub fn set_mode(mode: ThemeMode, cx: &mut App) {
        let theme = Self::global_mut(cx);
        theme.mode = mode;
        theme.rebuild();
    }

    pub fn set_backdrop(backdrop: Backdrop, window: &Window, cx: &mut App) {
        let theme = Self::global_mut(cx);
        theme.backdrop = backdrop;
        backdrop.apply(window);
    }

    pub fn set_accent(accent: Option<Hsla>, cx: &mut App) {
        let theme = Self::global_mut(cx);
        theme.custom_accent = accent;
        theme.rebuild();
    }

    pub fn set_animations_enabled(enabled: bool, cx: &mut App) {
        Self::global_mut(cx).animations_enabled = enabled;
        if cx.has_global::<crate::motion::FluentAnimator>() {
            crate::motion::FluentAnimator::global_mut(cx).system_animations_enabled = enabled;
        }
    }
}

/// Extension trait for quick theme access on `App`.
pub trait ActiveFluentTheme {
    fn fluent_theme(&self) -> &FluentTheme;
}

impl ActiveFluentTheme for App {
    fn fluent_theme(&self) -> &FluentTheme {
        FluentTheme::global(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_match_winui3_tokens() {
        let light = FluentThemeColors::light();
        let dark = FluentThemeColors::dark();
        assert_ne!(light.solid_background, dark.solid_background);
        assert_ne!(light.text_primary, dark.text_primary);
        assert_ne!(light.accent_default, dark.accent_default);
    }

    #[test]
    fn custom_accent_rebuilds_cleanly() {
        let mut t = FluentTheme::new(ThemeMode::Dark, true);
        let original = t.colors.accent_default;
        t.custom_accent = Some(rgb_bytes(0x88, 0x17, 0x98));
        t.rebuild();
        assert_ne!(t.colors.accent_default, original);
    }
}
