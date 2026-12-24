use gpui::{
    App, Global, Hsla, Pixels, Point, Rgba, Window, WindowAppearance, WindowBackgroundAppearance,
    hsla,
};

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

/// Window backdrop material matching `FluxBackdropType` / `oxent::Backdrop`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Backdrop {
    None,
    #[default]
    Mica,
    MicaAlt,
    Acrylic,
}

/// Anti-flicker two-phase delay matching `FLUX_WINDOW_BACKDROP_DELAY_MS` in `flux_window_internal.h`.
pub const BACKDROP_SWITCH_DELAY_MS: u64 = 80;

#[cfg(target_os = "windows")]
pub(crate) mod win32_dwm {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::Backdrop;

    pub const DWMWA_USE_HOSTBACKDROPBRUSH: u32 = 17;
    pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    pub const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

    pub const DWMSBT_NONE: u32 = 1;
    pub const DWMSBT_MAINWINDOW: u32 = 2;
    pub const DWMSBT_TRANSIENTWINDOW: u32 = 3;
    pub const DWMSBT_TABBEDWINDOW: u32 = 4;

    const SPI_GETHIGHCONTRAST: u32 = 0x0042;
    const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;

    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        lpsz_default_scheme: *mut u16,
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSysColor(index: i32) -> u32;
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut c_void,
            f_win_ini: u32,
        ) -> i32;
    }

    pub(super) fn system_color(index: i32) -> gpui::Hsla {
        // COLORREF is 0x00bbggrr.
        let [r, g, b, _] = unsafe { GetSysColor(index) }.to_le_bytes();
        super::rgb_bytes(r, g, b)
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    struct UxThemeMenuFns {
        set_preferred_app_mode: Option<SetPreferredAppModeFn>,
        flush_menu_themes: Option<FlushMenuThemesFn>,
    }

    fn uxtheme_menu_fns() -> &'static UxThemeMenuFns {
        static FNS: OnceLock<UxThemeMenuFns> = OnceLock::new();
        FNS.get_or_init(|| unsafe {
            let name: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
            let ux = LoadLibraryW(name.as_ptr());
            if ux.is_null() {
                return UxThemeMenuFns {
                    set_preferred_app_mode: None,
                    flush_menu_themes: None,
                };
            }
            let set = GetProcAddress(ux, 135usize as *const u8);
            let flush = GetProcAddress(ux, 136usize as *const u8);
            UxThemeMenuFns {
                set_preferred_app_mode: if set.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*const c_void, SetPreferredAppModeFn>(
                        set,
                    ))
                },
                flush_menu_themes: if flush.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*const c_void, FlushMenuThemesFn>(
                        flush,
                    ))
                },
            }
        })
    }

    /// Configures Win32 native popup/system menu theming via `uxtheme.dll` ordinals
    /// `SetPreferredAppMode` (135) and `FlushMenuThemes` (136) on Windows 10 1903+.
    /// `PreferredAppMode`: 0 = Default, 2 = ForceDark, 3 = ForceLight.
    pub fn apply_menu_theme(dark: bool) {
        use std::sync::atomic::{AtomicI32, Ordering};
        if os_build() < 18362 {
            return;
        }
        let mode = if is_high_contrast() {
            0
        } else if dark {
            2
        } else {
            3
        };
        static LAST_MODE: AtomicI32 = AtomicI32::new(-1);
        if LAST_MODE.swap(mode, Ordering::Relaxed) == mode {
            return;
        }
        let fns = uxtheme_menu_fns();
        unsafe {
            if let Some(set) = fns.set_preferred_app_mode {
                set(mode);
            }
            if let Some(flush) = fns.flush_menu_themes {
                flush();
            }
        }
    }

    pub fn hwnd_of(window: &Window) -> Option<isize> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
            _ => None,
        }
    }

    pub fn os_build() -> u32 {
        static BUILD: OnceLock<u32> = OnceLock::new();
        *BUILD.get_or_init(|| unsafe {
            let mut vi: OsVersionInfoW = std::mem::zeroed();
            vi.dw_os_version_info_size = std::mem::size_of::<OsVersionInfoW>() as u32;
            let ntdll_name: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
            let nt = GetModuleHandleW(ntdll_name.as_ptr());
            if !nt.is_null() {
                let proc = GetProcAddress(nt, b"RtlGetVersion\0".as_ptr());
                if !proc.is_null() {
                    let rtl_get_version: unsafe extern "system" fn(*mut OsVersionInfoW) -> i32 =
                        std::mem::transmute(proc);
                    rtl_get_version(&mut vi);
                }
            }
            if vi.dw_build_number != 0 {
                vi.dw_build_number
            } else {
                1
            }
        })
    }

    pub fn os_supports_backdrop() -> bool {
        os_build() >= 22621
    }

    pub fn is_high_contrast() -> bool {
        unsafe {
            let mut hc = HighContrastW {
                cb_size: std::mem::size_of::<HighContrastW>() as u32,
                dw_flags: 0,
                lpsz_default_scheme: std::ptr::null_mut(),
            };
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cb_size,
                &mut hc as *mut HighContrastW as *mut c_void,
                0,
            ) != 0
                && (hc.dw_flags & HCF_HIGHCONTRASTON) != 0
        }
    }

    pub fn apply_dark_mode(window: &Window, dark: bool) {
        use std::collections::HashMap;
        use std::sync::Mutex;
        apply_menu_theme(dark);
        let Some(hwnd) = hwnd_of(window) else {
            return;
        };
        let enabled: i32 = if dark && !is_high_contrast() { 1 } else { 0 };
        static APPLIED: OnceLock<Mutex<HashMap<isize, i32>>> = OnceLock::new();
        let cache = APPLIED.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut map) = cache.lock() {
            if map.get(&hwnd) == Some(&enabled) {
                return;
            }
            map.insert(hwnd, enabled);
        }
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &enabled as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    pub fn apply_dwm_backdrop(window: &Window, backdrop: Backdrop) {
        let _ = request_backdrop(window, backdrop);
    }
    pub(crate) fn request_backdrop(window: &Window, backdrop: Backdrop) -> Option<i32> {
        let hwnd = hwnd_of(window)?;
        let eff = if is_high_contrast() || !os_supports_backdrop() {
            Backdrop::None
        } else {
            backdrop
        };
        let bd: u32 = match eff {
            Backdrop::None => DWMSBT_NONE,
            Backdrop::Mica => DWMSBT_MAINWINDOW,
            Backdrop::MicaAlt => DWMSBT_TABBEDWINDOW,
            Backdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
        };
        let host_backdrop: i32 = if eff != Backdrop::None { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                &host_backdrop as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            Some(DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &bd as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            ))
        }
    }
}

impl Backdrop {
    /// Whether the current OS supports Windows 11 22H2+ DWM system backdrops.
    pub fn os_supported() -> bool {
        #[cfg(target_os = "windows")]
        {
            win32_dwm::os_supports_backdrop()
        }
        #[cfg(not(target_os = "windows"))]
        {
            true
        }
    }

    /// Clamps unsupported backdrops to `Backdrop::None` matching `flux_window_setbackdrop`.
    pub fn clamp_supported(self) -> Self {
        if self != Backdrop::None && !Self::os_supported() {
            Backdrop::None
        } else {
            self
        }
    }

    pub fn to_gpui(self) -> WindowBackgroundAppearance {
        match self.clamp_supported() {
            Backdrop::None => WindowBackgroundAppearance::Opaque,
            // Use `MicaBackdrop` for Acrylic as well so GPUI clears the DXGI swapchain to
            // alpha 0 without activating legacy Win10 `SetWindowCompositionAttribute(..., 4)`,
            // then `apply_dwm_backdrop` sets Windows 11 `DWMSBT_TRANSIENTWINDOW`.
            Backdrop::Mica | Backdrop::Acrylic => WindowBackgroundAppearance::MicaBackdrop,
            Backdrop::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
        }
    }

    /// Immediately applies both GPUI's clear mode and Windows 11 DWM `DWMWA_SYSTEMBACKDROP_TYPE`.
    pub fn apply(self, window: &Window) {
        let clamped = self.clamp_supported();
        window.set_background_appearance(clamped.to_gpui());
        #[cfg(target_os = "windows")]
        win32_dwm::apply_dwm_backdrop(window, clamped);
    }

    pub fn label(self) -> &'static str {
        match self {
            Backdrop::None => "None (Solid)",
            Backdrop::Mica => "Mica",
            Backdrop::MicaAlt => "Mica Alt",
            Backdrop::Acrylic => "Acrylic",
        }
    }

    /// Exact short name from `vendor/fluxent/examples/gallery_decl/pages/shell/materials.c`.
    pub fn short_label(self) -> &'static str {
        match self {
            Backdrop::None => "None",
            Backdrop::Mica => "Mica",
            Backdrop::MicaAlt => "Mica Alt",
            Backdrop::Acrylic => "Acrylic",
        }
    }

    /// Exact DWM constant name from `vendor/fluxent/examples/gallery_decl/pages/shell/materials.c`.
    pub fn dwm_name(self) -> &'static str {
        match self {
            Backdrop::None => "DWMSBT_NONE",
            Backdrop::Mica => "DWMSBT_MAINWINDOW",
            Backdrop::MicaAlt => "DWMSBT_TABBEDWINDOW",
            Backdrop::Acrylic => "DWMSBT_TRANSIENTWINDOW",
        }
    }

    /// Exact description from `vendor/fluxent/examples/gallery_decl/pages/shell/materials.c`.
    pub fn description(self) -> &'static str {
        match self {
            Backdrop::None => {
                "No material: the window paints solid_background and is fully opaque."
            }
            Backdrop::Mica => "Mica: the desktop wallpaper is blurred behind the window.",
            Backdrop::MicaAlt => "Mica Alt (Tabbed): Mica with a stronger tint, for tabbed shells.",
            Backdrop::Acrylic => "Acrylic: a live blur of whatever sits behind the window.",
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

/// System brushes used by the Toolkit's HighContrast resource dictionaries.
#[derive(Clone, Copy)]
pub(crate) struct ContrastColors {
    pub face: Hsla,
    pub text: Hsla,
    pub highlight: Hsla,
    pub highlight_text: Hsla,
    pub disabled: Hsla,
}

impl ContrastColors {
    pub fn system() -> Option<Self> {
        #[cfg(target_os = "windows")]
        if win32_dwm::is_high_contrast() {
            use win32_dwm::system_color;
            return Some(Self {
                face: system_color(15), // COLOR_BTNFACE
                text: system_color(18), // COLOR_BTNTEXT
                highlight: system_color(13),
                highlight_text: system_color(14),
                disabled: system_color(17), // COLOR_GRAYTEXT
            });
        }
        None
    }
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
    /// Mirrors C `flux_window.c`'s two-phase backdrop transition: when `true`, `window_bg()`
    /// paints fully transparent so the DWM backdrop shows through; during the 80ms transition
    /// between `None` and a material, this lags or leads DWM to avoid transparent-window flicker.
    pub surface_transparent: bool,
    backdrop_gen: u64,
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
        let backdrop = Backdrop::Mica.clamp_supported();
        let mut theme = Self {
            mode,
            system_dark,
            backdrop,
            surface_transparent: backdrop != Backdrop::None,
            backdrop_gen: 0,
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

    /// Background fill for the root window: fully transparent whenever a DWM system backdrop
    /// (Mica, Mica Alt, Acrylic) is active and ready; opaque `solid_background` otherwise.
    /// Matches `vendor/fluxent`'s transparent client area rule.
    pub fn window_bg(&self) -> Hsla {
        if self.surface_transparent {
            rgba_bytes(0, 0, 0, 0)
        } else {
            self.colors.solid_background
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
        let changed = theme.system_dark != is_dark;
        if changed {
            theme.system_dark = is_dark;
            theme.rebuild();
        }
        let resolved_dark = theme.is_dark();
        #[cfg(target_os = "windows")]
        win32_dwm::apply_dark_mode(window, resolved_dark);
    }

    pub fn set_mode(mode: ThemeMode, cx: &mut App) {
        let resolved_dark = {
            let theme = Self::global_mut(cx);
            theme.mode = mode;
            theme.rebuild();
            theme.is_dark()
        };
        #[cfg(target_os = "windows")]
        win32_dwm::apply_menu_theme(resolved_dark);
    }

    /// Switches [`ThemeMode`] and triggers a full-window circular ripple transition expanding
    /// from `origin` whenever the resolved light/dark appearance actually changes.
    ///
    /// While a previous ripple is still running the request is ignored and `false` is returned,
    /// so repeated clicks cannot restart the sweep from a half-revealed frame.
    pub fn set_mode_with_ripple(
        mode: ThemeMode,
        origin: Point<Pixels>,
        window: &Window,
        cx: &mut App,
    ) -> bool {
        if crate::controls::theme_ripple::theme_ripple_running(cx) {
            return false;
        }
        let (was_dark, next_dark, accent) = {
            let theme = Self::global(cx);
            let was = theme.is_dark();
            let next = match mode {
                ThemeMode::Light => false,
                ThemeMode::Dark => true,
                ThemeMode::System => theme.system_dark,
            };
            (was, next, theme.colors.accent_default)
        };
        if was_dark != next_dark {
            crate::controls::theme_ripple::start_theme_ripple(
                origin, next_dark, accent, window, cx,
            );
        }
        Self::set_mode(mode, cx);
        #[cfg(target_os = "windows")]
        win32_dwm::apply_dark_mode(window, next_dark);
        true
    }

    /// Immediately configures the initial window backdrop before first presentation.
    pub fn set_backdrop_initial(backdrop: Backdrop, window: &Window, cx: &mut App) {
        let clamped = backdrop.clamp_supported();
        let resolved_dark = {
            let theme = Self::global_mut(cx);
            theme.backdrop = clamped;
            theme.surface_transparent = clamped != Backdrop::None;
            theme.backdrop_gen = theme.backdrop_gen.wrapping_add(1);
            theme.is_dark()
        };
        clamped.apply(window);
        #[cfg(target_os = "windows")]
        win32_dwm::apply_dark_mode(window, resolved_dark);
    }

    /// Applies a backdrop material using C `flux_window_setbackdrop`'s exact two-phase
    /// 80ms transition (`vendor/fluxent/src/window/flux_window.c:1182-1204`) so the window
    /// never flashes transparent without a DWM backdrop underneath.
    pub fn set_backdrop(backdrop: Backdrop, window: &mut Window, cx: &mut App) {
        let target = backdrop.clamp_supported();
        let (was_material, now_material, generation, resolved_dark) = {
            let theme = Self::global_mut(cx);
            let was = theme.surface_transparent;
            let now = target != Backdrop::None;
            theme.backdrop = target;
            theme.backdrop_gen = theme.backdrop_gen.wrapping_add(1);
            (was, now, theme.backdrop_gen, theme.is_dark())
        };

        if was_material == now_material {
            Self::global_mut(cx).surface_transparent = now_material;
            target.apply(window);
            #[cfg(target_os = "windows")]
            win32_dwm::apply_dark_mode(window, resolved_dark);
            window.refresh();
            return;
        }

        if now_material {
            // None -> Material: apply DWM backdrop FIRST while keeping the surface opaque,
            // then flip the surface transparent after 80ms.
            #[cfg(target_os = "windows")]
            {
                win32_dwm::apply_dark_mode(window, resolved_dark);
                win32_dwm::apply_dwm_backdrop(window, target);
            }
            window.refresh();
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(BACKDROP_SWITCH_DELAY_MS))
                        .await;
                    let _ = cx.update(|window, cx| {
                        let theme = Self::global_mut(cx);
                        if theme.backdrop_gen != generation {
                            return;
                        }
                        theme.surface_transparent = true;
                        let dark = theme.is_dark();
                        let bd = theme.backdrop;
                        bd.apply(window);
                        #[cfg(target_os = "windows")]
                        win32_dwm::apply_dark_mode(window, dark);
                        window.refresh();
                    });
                })
                .detach();
        } else {
            // Material -> None: turn the surface opaque FIRST, then drop DWM backdrop after 80ms.
            Self::global_mut(cx).surface_transparent = false;
            window.refresh();
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(BACKDROP_SWITCH_DELAY_MS))
                        .await;
                    let _ = cx.update(|window, cx| {
                        let theme = Self::global_mut(cx);
                        if theme.backdrop_gen != generation {
                            return;
                        }
                        let dark = theme.is_dark();
                        Backdrop::None.apply(window);
                        #[cfg(target_os = "windows")]
                        win32_dwm::apply_dark_mode(window, dark);
                        window.refresh();
                    });
                })
                .detach();
        }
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

    #[test]
    fn backdrop_metadata_and_surface_transparency_match_fluxent() {
        let expected = [
            (Backdrop::None, "None", "DWMSBT_NONE"),
            (Backdrop::Mica, "Mica", "DWMSBT_MAINWINDOW"),
            (Backdrop::MicaAlt, "Mica Alt", "DWMSBT_TABBEDWINDOW"),
            (Backdrop::Acrylic, "Acrylic", "DWMSBT_TRANSIENTWINDOW"),
        ];
        for (i, (bd, short, dwm)) in expected.into_iter().enumerate() {
            assert_eq!(bd.index(), i);
            assert_eq!(Backdrop::from_index(i), bd);
            assert_eq!(bd.short_label(), short);
            assert_eq!(bd.dwm_name(), dwm);
            assert!(!bd.description().is_empty());
        }

        let mut theme = FluentTheme::new(ThemeMode::Dark, true);
        theme.surface_transparent = false;
        assert_eq!(theme.window_bg(), theme.colors.solid_background);
        theme.surface_transparent = true;
        assert_eq!(theme.window_bg().a, 0.0);
    }
}
