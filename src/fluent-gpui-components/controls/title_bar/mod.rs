use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea, canvas, div, px,
};

use crate::controls::animated_icon::AnimatedIconSource;
use crate::controls::interaction::{control_hover_press, focus_ring_overlay, measure_text_w};
use crate::controls::tooltip::with_tooltip;
use crate::icon::font_icon;
use crate::motion::{ANIM_FAST_SECS, Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes, rgba_bytes};

type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

// Exact WinUI 3 / `vendor/fluxent` TitleBar metrics
// (`vendor/fluxent/src/controls/data/flux_title_bar_data.h:13-27`).
pub const TB_HEIGHT: f32 = 32.0;
pub const TB_TALL_HEIGHT: f32 = 48.0;
pub const TB_BTN_W: f32 = 40.0;
pub const TB_BTN_MARGIN: f32 = 2.0;
pub const TB_ICON: f32 = 16.0;
pub const TB_ICON_GAP: f32 = 16.0;
pub const TB_TEXT_SIZE: f32 = 12.0;
pub const TB_TITLE_MARGIN: f32 = 8.0;
pub const TB_SUBTITLE_MARGIN: f32 = 16.0;
pub const TB_CAPTION_W: f32 = 46.0;
pub const TB_RIGHT_DRAG_RESERVE: f32 = 48.0;
pub(crate) const TB_TRAILING_MARGIN: f32 = 8.0;

/// Height of a [`TitleBar`]. The three variants are peers: pass one to [`TitleBar::height`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarHeight {
    /// OS caption at the window DPI. Physical size is the Win32 non-client top
    /// (`SM_CYCAPTION + SM_CYFRAME + SM_CXPADDEDBORDER`).
    System,
    /// WinUI compact title bar, [`TB_HEIGHT`] (32px).
    Compact,
    /// WinUI tall title bar, [`TB_TALL_HEIGHT`] (48px).
    Tall,
}

/// Chooses a title-bar height. An explicit mode wins over header slots.
/// `None` is the fluxent rule: [`TB_TALL_HEIGHT`] when any slot is present, otherwise [`TB_HEIGHT`].
pub fn resolve_title_bar_height(
    mode: Option<TitleBarHeight>,
    has_slots: bool,
    system_height: f32,
) -> f32 {
    match mode {
        Some(TitleBarHeight::System) => system_height,
        Some(TitleBarHeight::Compact) => TB_HEIGHT,
        Some(TitleBarHeight::Tall) => TB_TALL_HEIGHT,
        None => {
            if has_slots {
                TB_TALL_HEIGHT
            } else {
                TB_HEIGHT
            }
        }
    }
}

/// Logical pixels for a Win32 caption whose physical metrics were read at `dpi`.
pub fn system_caption_dip(cy_caption: i32, cy_frame: i32, padded_border: i32, dpi: u32) -> f32 {
    let dpi = dpi.max(1) as f32;
    let physical = cy_caption
        .saturating_add(cy_frame)
        .saturating_add(padded_border)
        .max(0) as f32;
    physical * 96.0 / dpi
}

/// OS caption height in logical pixels for `window`. Non-Windows returns [`TB_HEIGHT`].
pub fn system_caption_height(window: &Window) -> f32 {
    #[cfg(target_os = "windows")]
    {
        let dpi = window_dpi(window);
        let (caption, frame, pad) = caption_metrics(dpi);
        let height = system_caption_dip(caption, frame, pad, dpi);
        if height > 0.0 { height } else { TB_HEIGHT }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        TB_HEIGHT
    }
}

#[cfg(target_os = "windows")]
const SM_CYCAPTION: i32 = 4;
#[cfg(target_os = "windows")]
const SM_CYFRAME: i32 = 33;
#[cfg(target_os = "windows")]
const SM_CXPADDEDBORDER: i32 = 92;

#[cfg(target_os = "windows")]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn GetSystemMetricsForDpi(n_index: i32, dpi: u32) -> i32;
}

#[cfg(target_os = "windows")]
fn window_dpi(window: &Window) -> u32 {
    if let Some(hwnd) = crate::theme::win32_dwm::hwnd_of(window) {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi > 0 {
            return dpi;
        }
    }
    (window.scale_factor() * 96.0).round().max(1.0) as u32
}

#[cfg(target_os = "windows")]
fn caption_metrics(dpi: u32) -> (i32, i32, i32) {
    unsafe {
        (
            GetSystemMetricsForDpi(SM_CYCAPTION, dpi),
            GetSystemMetricsForDpi(SM_CYFRAME, dpi),
            GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi),
        )
    }
}

struct TitleBarState {
    back_focus: FocusHandle,
    back_was_focused: bool,
    back_keyboard_focus: bool,
    pane_focus: FocusHandle,
    pane_was_focused: bool,
    pane_keyboard_focus: bool,
    #[cfg(target_os = "windows")]
    right_drag_down: bool,
    refresh_requested: bool,
    bar_width: f32,
    left_slot_w: f32,
    center_slot_w: f32,
    right_slot_w: f32,
    trailing_slot_w: f32,
}

impl TitleBarState {
    fn new(cx: &mut App) -> Self {
        Self {
            back_focus: cx.focus_handle(),
            back_was_focused: false,
            back_keyboard_focus: false,
            pane_focus: cx.focus_handle(),
            pane_was_focused: false,
            pane_keyboard_focus: false,
            #[cfg(target_os = "windows")]
            right_drag_down: false,
            refresh_requested: true,
            bar_width: 0.,
            left_slot_w: 0.0,
            center_slot_w: 0.0,
            right_slot_w: 0.0,
            trailing_slot_w: 0.0,
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_system_menu {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui::{App, Pixels, Point as GpuiPoint, Window};

    use crate::theme::ActiveFluentTheme;
    use crate::theme::win32_dwm::{apply_menu_theme, hwnd_of};

    const GWL_STYLE: i32 = -16;
    const WS_THICKFRAME: u32 = 0x0004_0000;
    const WS_MINIMIZEBOX: u32 = 0x0002_0000;
    const WS_MAXIMIZEBOX: u32 = 0x0001_0000;

    const SC_SIZE: u32 = 0xF000;
    const SC_MOVE: u32 = 0xF010;
    const SC_MINIMIZE: u32 = 0xF020;
    const SC_MAXIMIZE: u32 = 0xF030;
    const SC_CLOSE: u32 = 0xF060;
    const SC_RESTORE: u32 = 0xF120;

    const MF_BYCOMMAND: u32 = 0x0000_0000;
    const MF_ENABLED: u32 = 0x0000_0000;
    const MF_GRAYED: u32 = 0x0000_0001;

    const SM_MENUDROPALIGNMENT: i32 = 40;
    const TPM_LEFTALIGN: u32 = 0x0000;
    const TPM_RIGHTALIGN: u32 = 0x0008;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_RETURNCMD: u32 = 0x0100;

    const WM_NULL: u32 = 0x0000;
    const WM_SYSCOMMAND: u32 = 0x0112;

    static MENU_OPEN: AtomicBool = AtomicBool::new(false);

    struct MenuOpenGuard;

    impl Drop for MenuOpenGuard {
        fn drop(&mut self) {
            MENU_OPEN.store(false, Ordering::Release);
        }
    }

    #[repr(C)]
    struct WinPoint {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMenu(hwnd: isize, b_revert: i32) -> *mut c_void;
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn EnableMenuItem(h_menu: *mut c_void, u_id_enable_item: u32, u_enable: u32) -> i32;
        fn SetMenuDefaultItem(h_menu: *mut c_void, u_item: u32, f_by_pos: u32) -> i32;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn TrackPopupMenu(
            h_menu: *mut c_void,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            hwnd: isize,
            prc_rect: *const c_void,
        ) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn GetCursorPos(lp_point: *mut WinPoint) -> i32;
        fn ClientToScreen(hwnd: isize, lp_point: *mut WinPoint) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
    }

    fn set_menu_item_enabled(menu: *mut c_void, cmd: u32, enabled: bool) {
        let flags = MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED };
        unsafe {
            EnableMenuItem(menu, cmd, flags);
        }
    }

    /// Mirrors `window_open_system_menu` in `vendor/fluxent/src/window/flux_window.c:850-867`.
    fn open_system_menu_blocking(hwnd: isize, x: i32, y: i32, dark: bool) {
        apply_menu_theme(dark);
        unsafe {
            let menu = GetSystemMenu(hwnd, 0);
            if menu.is_null() {
                return;
            }
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let zoomed = IsZoomed(hwnd) != 0;
            let iconic = IsIconic(hwnd) != 0;
            let normal = !zoomed && !iconic;

            set_menu_item_enabled(menu, SC_RESTORE, !normal);
            set_menu_item_enabled(menu, SC_MOVE, normal);
            set_menu_item_enabled(menu, SC_SIZE, normal && (style & WS_THICKFRAME) != 0);
            set_menu_item_enabled(menu, SC_MINIMIZE, !iconic && (style & WS_MINIMIZEBOX) != 0);
            set_menu_item_enabled(menu, SC_MAXIMIZE, !zoomed && (style & WS_MAXIMIZEBOX) != 0);
            set_menu_item_enabled(menu, SC_CLOSE, true);
            SetMenuDefaultItem(menu, SC_CLOSE, 0);

            let align = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 {
                TPM_RIGHTALIGN
            } else {
                TPM_LEFTALIGN
            };
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | align,
                x,
                y,
                0,
                hwnd,
                ptr::null(),
            ) as u32;
            if cmd != 0 {
                PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
            } else {
                PostMessageW(hwnd, WM_NULL, 0, 0);
            }
        }
    }

    /// Schedules opening the native Win32 system menu from a spawned main-thread task so
    /// zero GPUI `App`/`Window` borrows are active while `TrackPopupMenu` pumps nested messages.
    pub fn show_at_cursor(window: &mut Window, cx: &mut App, fallback_logical: GpuiPoint<Pixels>) {
        let Some(hwnd) = hwnd_of(window) else {
            return;
        };
        if MENU_OPEN.swap(true, Ordering::AcqRel) {
            return;
        }
        let guard = MenuOpenGuard;
        let mut pt = WinPoint { x: 0, y: 0 };
        let have_pos = unsafe { GetCursorPos(&mut pt) != 0 };
        if !have_pos {
            let scale = window.scale_factor();
            pt = WinPoint {
                x: (f32::from(fallback_logical.x) * scale).round() as i32,
                y: (f32::from(fallback_logical.y) * scale).round() as i32,
            };
            unsafe {
                ClientToScreen(hwnd, &mut pt);
            }
        }
        let dark = cx.fluent_theme().is_dark();
        window
            .spawn(cx, async move |_| {
                let _guard = guard;
                open_system_menu_blocking(hwnd, pt.x, pt.y, dark);
            })
            .detach();
    }
}

fn apply_drag_area(el: Div, integrated: bool, key: u64) -> Div {
    if !integrated {
        return el;
    }
    let el = el.window_control_area(WindowControlArea::Drag);
    #[cfg(target_os = "windows")]
    {
        el.on_mouse_down(MouseButton::Right, move |_: &MouseDownEvent, _w, cx| {
            TitleBarStore::with_state(key, cx, |st| {
                st.right_drag_down = true;
            });
            cx.stop_propagation();
        })
        .on_mouse_up(MouseButton::Right, move |ev: &MouseUpEvent, window, cx| {
            let was_down = TitleBarStore::with_state(key, cx, |st| {
                let down = st.right_drag_down;
                st.right_drag_down = false;
                down
            });
            if was_down {
                cx.stop_propagation();
                win32_system_menu::show_at_cursor(window, cx, ev.position);
            }
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = key;
        el
    }
}

#[derive(Default)]
struct TitleBarStore {
    states: HashMap<u64, TitleBarState>,
}

impl Global for TitleBarStore {}

impl TitleBarStore {
    fn with_state<R>(key: u64, cx: &mut App, f: impl FnOnce(&mut TitleBarState) -> R) -> R {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let st = TitleBarState::new(cx);
            cx.global_mut::<Self>().states.insert(key, st);
        }
        let st = cx.global_mut::<Self>().states.get_mut(&key).unwrap();
        f(st)
    }
}

/// Exact gap after `left_header` before the app icon/title matching
/// `vendor/fluxent/src/controls/data/flux_title_bar_data.h:112`.
#[inline]
pub fn titlebar_leading_content_gap(show_back: bool, show_pane_toggle: bool) -> f32 {
    if show_back == show_pane_toggle {
        14.0
    } else {
        2.0
    }
}

/// Computes whether the title/subtitle should collapse into compact mode when a center
/// content slot is present, matching `titlebar_layout_slots` (`flux_title_bar.c:333-339`).
#[inline]
pub fn titlebar_should_compact_text(
    bar_width: f32,
    title_x: f32,
    right_header_x: f32,
    text_extent: f32,
    center_width: f32,
    has_center_slot: bool,
) -> bool {
    if !has_center_slot || bar_width <= 0.0 || center_width <= 0.0 {
        return false;
    }
    let free_w = (right_header_x - title_x).max(0.0);
    center_width + text_extent >= free_w
}

fn step_tb_colors(
    bg_key: u64,
    fg_key: u64,
    target_bg: gpui::Hsla,
    target_fg: gpui::Hsla,
    window: &Window,
    cx: &mut App,
) -> (gpui::Hsla, gpui::Hsla) {
    let bg = FluentAnimator::step_color(
        bg_key,
        target_bg,
        ANIM_FAST_SECS,
        Easing::OutCubic,
        window,
        cx,
    );
    let fg = FluentAnimator::step_color(
        fg_key,
        target_fg,
        ANIM_FAST_SECS,
        Easing::OutCubic,
        window,
        cx,
    );
    (bg, fg)
}

fn width_observer(key: u64, slot: u8, refresh: bool) -> AnyElement {
    if !refresh {
        return div().absolute().into_any_element();
    }
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let w = f32::from(bounds.size.width);
                    TitleBarStore::with_state(key, cx, |st| {
                        let current = match slot {
                            0 => &mut st.bar_width,
                            1 => &mut st.left_slot_w,
                            2 => &mut st.center_slot_w,
                            3 => &mut st.right_slot_w,
                            _ => &mut st.trailing_slot_w,
                        };
                        // The subtitle may need to reflow without a window resize.
                        if (*current - w).abs() > 0.01 {
                            *current = w;
                            window.request_animation_frame();
                        }
                    });
                },
                |_, _, _, _| {},
            )
            .size_full(),
        )
        .into_any_element()
}

/// WinUI 3 custom `TitleBar` ported 1-to-1 from `vendor/fluxent`
/// (`flux_title_bar_data.h`, `flux_title_bar.c`, `flux_title_bar_record.c`).
///
/// Features:
/// - Height is [`TitleBarHeight`]: `System` (OS caption), `Compact` (32px), or `Tall` (48px).
///   When omitted, `48px` if any header/content slot is present, otherwise `32px`.
/// - `40px` wide nav buttons (Back + Pane toggle) with smooth Fluent hover/press transitions,
///   tooltips (`"Back"`, `"Toggle Navigation"`), and keyboard-only focus rings.
/// - Three custom content slots: `left_header`, `content` (`center`), and `right_header` (`trailing`),
///   with automatic `compact_text` collapsing when space is constrained.
/// - Optional window integration (`integrate_window(true)`): draggable caption area
///   (`WindowControlArea::Drag`) and `46px` Windows caption buttons (Min, Max/Restore with Snap
///   Layouts, Close with `#C42B1C` red hover and white glyph).
/// - Inactive window visual dimming (`text_tertiary` & `0.5` icon opacity). A button in the
///   trailing slot grays the same way when it calls `Button::dim_when_window_inactive`.
#[derive(IntoElement)]
pub struct TitleBar {
    settings: Option<crate::TemplateSettingsHandle<TitleBarTemplateSettings>>,
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    icon: Option<SharedString>,
    height: Option<TitleBarHeight>,
    show_back: bool,
    back_disabled: bool,
    show_pane_toggle: bool,
    integrate_window: bool,
    auto_refresh: bool,
    left_header_slot: Option<AnyElement>,
    center_slot: Option<AnyElement>,
    right_header_slot: Option<AnyElement>,
    trailing_slot: Option<AnyElement>,
    on_back: Option<Callback>,
    on_pane_toggle: Option<Callback>,
}

impl TitleBar {
    /// Publish the computed template values for the mounted control.
    pub fn template_settings(
        mut self,
        handle: crate::TemplateSettingsHandle<TitleBarTemplateSettings>,
    ) -> Self {
        self.settings = Some(handle);
        self
    }

    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            settings: None,
            id: id.into(),
            title: title.into(),
            subtitle: None,
            icon: None,
            height: None,
            show_back: false,
            back_disabled: false,
            show_pane_toggle: false,
            integrate_window: true,
            auto_refresh: true,
            left_header_slot: None,
            center_slot: None,
            right_header_slot: None,
            trailing_slot: None,
            on_back: None,
            on_pane_toggle: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Set the bar to [`TitleBarHeight::System`], [`TitleBarHeight::Compact`], or
    /// [`TitleBarHeight::Tall`]. Overrides the automatic slot height.
    pub fn height(mut self, height: TitleBarHeight) -> Self {
        self.height = Some(height);
        self
    }

    /// Force [`TitleBarHeight::Tall`] (`48px`) or [`TitleBarHeight::Compact`] (`32px`).
    /// When omitted, matches C `flux_titlebar_frame`: `48px` whenever any slot is present,
    /// `32px` otherwise.
    pub fn tall(self, tall: bool) -> Self {
        self.height(if tall {
            TitleBarHeight::Tall
        } else {
            TitleBarHeight::Compact
        })
    }

    pub fn show_back(mut self, show: bool) -> Self {
        self.show_back = show;
        self
    }

    pub fn back_disabled(mut self, disabled: bool) -> Self {
        self.back_disabled = disabled;
        self
    }

    pub fn show_pane_toggle(mut self, show: bool) -> Self {
        self.show_pane_toggle = show;
        self
    }

    /// Automatic slot measurements determine the leading and trailing drag spacers.
    pub fn auto_refresh_drag_regions(mut self, enabled: bool) -> Self {
        self.auto_refresh = enabled;
        self
    }
    pub fn recompute_drag_regions(id: impl Into<ElementId>, w: &mut Window, cx: &mut App) {
        TitleBarStore::with_state(anim_key(&id.into()), cx, |st| st.refresh_requested = true);
        w.refresh();
    }
    pub fn drag_region(el: Div, drag: bool) -> Div {
        if drag {
            el.window_control_area(WindowControlArea::Drag)
        } else {
            el.occlude()
        }
    }
    /// Opt into window integration (drag region and system caption buttons).
    pub fn integrate_window(mut self, integrate: bool) -> Self {
        self.integrate_window = integrate;
        self
    }

    /// Alias for [`TitleBar::integrate_window`].
    pub fn show_window_controls(mut self, show: bool) -> Self {
        self.integrate_window = show;
        self
    }

    /// Left header slot (`XTK_TITLE_BAR_SLOT_LEFT_HEADER`), placed right after Back/Pane buttons.
    pub fn left_header(mut self, el: impl IntoElement) -> Self {
        self.left_header_slot = Some(el.into_any_element());
        self
    }

    /// Center content slot (`XTK_TITLE_BAR_SLOT_CONTENT`), centered in the available title-bar band.
    pub fn content(mut self, el: impl IntoElement) -> Self {
        self.center_slot = Some(el.into_any_element());
        self
    }

    /// Alias for [`TitleBar::content`].
    pub fn center(mut self, el: impl IntoElement) -> Self {
        self.center_slot = Some(el.into_any_element());
        self
    }

    /// Right header slot (`XTK_TITLE_BAR_SLOT_RIGHT_HEADER`), placed `48px` left of the caption buttons.
    pub fn right_header(mut self, el: impl IntoElement) -> Self {
        self.right_header_slot = Some(el.into_any_element());
        self
    }

    /// Trailing slot placed adjacent to the caption buttons with a compact `8px` right margin.
    ///
    /// Custom content keeps its own colors. A button in this slot should call
    /// [`crate::Button::dim_when_window_inactive`] so its idle glyph uses `text_tertiary`
    /// while the window is inactive, matching the caption buttons.
    pub fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing_slot = Some(el.into_any_element());
        self
    }

    pub fn on_back(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.show_back = true;
        self.on_back = Some(Rc::new(f));
        self
    }

    pub fn on_pane_toggle(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.show_pane_toggle = true;
        self.on_pane_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let has_left = self.left_header_slot.is_some();
        let has_center = self.center_slot.is_some();
        let has_right = self.right_header_slot.is_some();
        let has_trailing = self.trailing_slot.is_some();
        let has_slots = has_left || has_center || has_right || has_trailing;
        let height =
            resolve_title_bar_height(self.height, has_slots, system_caption_height(window));
        let btn_h = (height - 2.0 * TB_BTN_MARGIN).max(0.0);
        let inactive = !window.is_window_active();
        let maximized = window.is_maximized();
        let integrated = self.integrate_window;

        let id_str = self.id.to_string();
        let key = anim_key(&self.id);

        let refresh =
            TitleBarStore::with_state(key, cx, |st| std::mem::take(&mut st.refresh_requested))
                || self.auto_refresh;
        // Read focus handles, keyboard-only focus flags, and previous frame slot widths
        let (
            back_fh,
            show_back_focus,
            pane_fh,
            show_pane_focus,
            bar_width,
            left_slot_w,
            center_slot_w,
            right_slot_w,
            trailing_slot_w,
        ) = TitleBarStore::with_state(key, cx, |st| {
            let back_focused = st.back_focus.is_focused(window);
            if back_focused && !st.back_was_focused {
                st.back_keyboard_focus = window.last_input_was_keyboard();
            } else if !back_focused {
                st.back_keyboard_focus = false;
            }
            st.back_was_focused = back_focused;

            let pane_focused = st.pane_focus.is_focused(window);
            if pane_focused && !st.pane_was_focused {
                st.pane_keyboard_focus = window.last_input_was_keyboard();
            } else if !pane_focused {
                st.pane_keyboard_focus = false;
            }
            st.pane_was_focused = pane_focused;

            (
                st.back_focus.clone(),
                back_focused && st.back_keyboard_focus && !inactive,
                st.pane_focus.clone(),
                pane_focused && st.pane_keyboard_focus && !inactive,
                st.bar_width,
                st.left_slot_w,
                st.center_slot_w,
                st.right_slot_w,
                st.trailing_slot_w,
            )
        });

        // Compute `compact_text` matching `titlebar_layout_slots` (`flux_title_bar.c:325-349`)
        let title_w = measure_text_w(window, &self.title, TB_TEXT_SIZE, FontWeight::NORMAL);
        let subtitle_w = self
            .subtitle
            .as_deref()
            .map(|s| measure_text_w(window, s, TB_TEXT_SIZE, FontWeight::NORMAL))
            .unwrap_or(0.0);
        let text_extent = (if title_w > 0.0 {
            title_w + TB_TITLE_MARGIN
        } else {
            0.0
        }) + (if subtitle_w > 0.0 {
            subtitle_w + TB_SUBTITLE_MARGIN
        } else {
            0.0
        });
        let has_icon = self.icon.as_deref().is_some_and(|i| !i.is_empty());
        let mut x = if integrated { 0.0 } else { 2.0 };
        if self.show_back {
            x += TB_BTN_W + 2.0 * TB_BTN_MARGIN;
        }
        if self.show_pane_toggle {
            x += TB_BTN_W + 2.0 * TB_BTN_MARGIN;
        }
        x += if has_left { left_slot_w } else { 0.0 }
            + titlebar_leading_content_gap(self.show_back, self.show_pane_toggle);
        if has_icon {
            x += TB_ICON + TB_ICON_GAP;
        }
        let title_x = x;
        let caption_w = if integrated { 3.0 * TB_CAPTION_W } else { 0.0 };
        let trailing_extent = if has_trailing {
            trailing_slot_w + TB_TRAILING_MARGIN
        } else {
            0.0
        };
        let right_header_extent = if has_right {
            right_slot_w + TB_RIGHT_DRAG_RESERVE
        } else {
            0.0
        };
        let right_header_x = bar_width - caption_w - trailing_extent - right_header_extent;
        let subtitle_fits = bar_width <= 0.0 || title_x + text_extent <= right_header_x;
        let compact_text = titlebar_should_compact_text(
            bar_width,
            title_x,
            right_header_x,
            text_extent,
            center_slot_w,
            has_center,
        );

        if let Some(settings) = self.settings {
            settings.publish(
                key,
                TitleBarTemplateSettings {
                    icon_element: self.icon.clone().filter(|s| !s.is_empty()),
                    compact_text,
                    subtitle_fits,
                    bar_width,
                    content_width: center_slot_w,
                    caption_width: caption_w,
                },
                window,
            );
        }
        let transparent = rgba_bytes(0, 0, 0, 0);

        // Leading cluster: `[leading_inset] [Back] [Pane] [left_header] [gap] [icon] [title+subtitle]`
        let mut left = div()
            .h_full()
            .flex()
            .items_center()
            .min_w(px(0.0))
            .pl(px(if integrated { 0.0 } else { 2.0 }));

        if self.show_back {
            let back_id = ElementId::Name(format!("{id_str}-back").into());
            let back_key = anim_key(&back_id);
            let enabled = !self.back_disabled;
            let (hovered, pressed) = if enabled {
                control_hover_press(back_key, cx)
            } else {
                (false, false)
            };
            let target_bg = if !enabled {
                colors.ctrl_fill_disabled
            } else if pressed {
                colors.subtle_fill_tertiary
            } else if hovered {
                colors.subtle_fill_secondary
            } else {
                transparent
            };
            let target_fg = if !enabled {
                colors.text_disabled
            } else if pressed {
                colors.text_secondary
            } else if hovered {
                colors.text_primary
            } else if inactive {
                colors.text_tertiary
            } else {
                colors.text_primary
            };
            let fg_key = anim_key(&ElementId::Name(format!("{id_str}-back-fg").into()));
            let (anim_bg, anim_fg) =
                step_tb_colors(back_key, fg_key, target_bg, target_fg, window, cx);

            let mut back_btn = div()
                .id(back_id)
                .relative()
                .mx(px(TB_BTN_MARGIN))
                .my(px(TB_BTN_MARGIN))
                .w(px(TB_BTN_W))
                .h(px(btn_h))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(anim_bg)
                .flex()
                .items_center()
                .justify_center();
            if enabled {
                back_btn = AnimatedIconSource::Back
                    .button(back_btn, anim_fg, window, cx)
                    .track_focus(&back_fh.clone().tab_stop(enabled))
                    .on_hover(move |&h, w, cx| {
                        FluentAnimator::set_hovered(back_key, h, w, cx);
                    })
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                        FluentAnimator::set_pressed(back_key, true, w, cx);
                        TitleBarStore::with_state(key, cx, |st| {
                            st.back_keyboard_focus = false;
                            st.back_was_focused = true;
                        });
                    })
                    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(back_key, false, w, cx);
                        TitleBarStore::with_state(key, cx, |st| {
                            st.back_keyboard_focus = false;
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                        FluentAnimator::set_pressed(back_key, false, w, cx);
                    })
                    .role(gpui::Role::Button)
                    .aria_label("Back");
                if let Some(cb) = self.on_back {
                    back_btn = back_btn.on_click(move |_, w, cx| cb(w, cx));
                }
                if show_back_focus {
                    back_btn = back_btn.child(focus_ring_overlay(
                        metrics::CORNER_RADIUS,
                        0.0,
                        colors.focus_stroke_outer,
                        colors.focus_stroke_inner,
                    ));
                }
                left = left.child(with_tooltip(format!("{id_str}-back-tt"), back_btn, "Back"));
            } else {
                left = left.child(back_btn.child(AnimatedIconSource::Back.disabled(anim_fg)));
            }
        }

        if self.show_pane_toggle {
            let pane_id = ElementId::Name(format!("{id_str}-pane").into());
            let pane_key = anim_key(&pane_id);
            let (hovered, pressed) = control_hover_press(pane_key, cx);
            let target_bg = if pressed {
                colors.subtle_fill_tertiary
            } else if hovered {
                colors.subtle_fill_secondary
            } else {
                transparent
            };
            let target_fg = if pressed {
                colors.text_secondary
            } else if hovered {
                colors.text_primary
            } else if inactive {
                colors.text_tertiary
            } else {
                colors.text_primary
            };
            let fg_key = anim_key(&ElementId::Name(format!("{id_str}-pane-fg").into()));
            let (anim_bg, anim_fg) =
                step_tb_colors(pane_key, fg_key, target_bg, target_fg, window, cx);

            let mut pane_btn = div()
                .id(pane_id)
                .relative()
                .mx(px(TB_BTN_MARGIN))
                .my(px(TB_BTN_MARGIN))
                .w(px(TB_BTN_W))
                .h(px(btn_h))
                .rounded(px(metrics::CORNER_RADIUS))
                .bg(anim_bg)
                .flex()
                .items_center()
                .justify_center()
                .track_focus(&pane_fh.clone().tab_stop(true))
                .on_hover(move |&h, w, cx| {
                    FluentAnimator::set_hovered(pane_key, h, w, cx);
                })
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, w, cx| {
                    FluentAnimator::set_pressed(pane_key, true, w, cx);
                    TitleBarStore::with_state(key, cx, |st| {
                        st.pane_keyboard_focus = false;
                        st.pane_was_focused = true;
                    });
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(pane_key, false, w, cx);
                    TitleBarStore::with_state(key, cx, |st| {
                        st.pane_keyboard_focus = false;
                    });
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                    FluentAnimator::set_pressed(pane_key, false, w, cx);
                })
                .role(gpui::Role::Button)
                .aria_label("Navigation");
            pane_btn = AnimatedIconSource::Menu.button(pane_btn, anim_fg, window, cx);

            if let Some(cb) = self.on_pane_toggle {
                pane_btn = pane_btn.on_click(move |_, w, cx| cb(w, cx));
            }
            if show_pane_focus {
                pane_btn = pane_btn.child(focus_ring_overlay(
                    metrics::CORNER_RADIUS,
                    0.0,
                    colors.focus_stroke_outer,
                    colors.focus_stroke_inner,
                ));
            }
            left = left.child(with_tooltip(
                format!("{id_str}-pane-tt"),
                pane_btn,
                "Toggle Navigation",
            ));
        }

        if let Some(left_hdr) = self.left_header_slot {
            left = left.child(
                div()
                    .relative()
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(width_observer(key, 1, refresh))
                    .child(left_hdr),
            );
        }

        // Exact WinUI 3 / fluxent gap (`14px` if back == toggle, `2px` otherwise) + icon + title
        let leading_gap = titlebar_leading_content_gap(self.show_back, self.show_pane_toggle);
        let mut brand = apply_drag_area(
            div()
                .h_full()
                .flex()
                .items_center()
                .pl(px(leading_gap))
                .overflow_hidden(),
            integrated,
            key,
        );

        if let Some(icon) = self.icon.filter(|i| !i.is_empty()) {
            brand = brand.child(
                div()
                    .w(px(TB_ICON))
                    .h(px(TB_ICON))
                    .mr(px(TB_ICON_GAP))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(if inactive { 0.5 } else { 1.0 })
                    .child(font_icon(icon).size(TB_ICON).color(colors.text_primary)),
            );
        }

        if !compact_text {
            let title_ink = if inactive {
                colors.text_tertiary
            } else {
                colors.text_primary
            };
            let subtitle_ink = if inactive {
                colors.text_tertiary
            } else {
                colors.text_secondary
            };
            let mut text_row = div().flex().items_center().overflow_hidden().child(
                div()
                    .text_size(px(TB_TEXT_SIZE))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(title_ink)
                    .truncate()
                    .child(self.title),
            );
            if let Some(sub) = self.subtitle.filter(|s| subtitle_fits && !s.is_empty()) {
                text_row = text_row.child(
                    div()
                        .ml(px(TB_TITLE_MARGIN))
                        .mr(px(TB_SUBTITLE_MARGIN))
                        .text_size(px(TB_TEXT_SIZE))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(subtitle_ink)
                        .truncate()
                        .child(sub),
                );
            } else {
                text_row = text_row.mr(px(TB_TITLE_MARGIN));
            }
            brand = brand.child(text_row);
        }
        left = left.child(brand);

        // Center content slot & drag spacers (leave the slot itself clickable, drag empty space)
        let make_drag_spacer =
            |integrated: bool| apply_drag_area(div().flex_1().h_full(), integrated, key);
        let mut center = div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden();
        if let Some(slot) = self.center_slot {
            if !compact_text {
                center = center.child(make_drag_spacer(integrated));
            }
            center = center.child(
                div()
                    .relative()
                    .max_w_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(width_observer(key, 2, refresh))
                    .child(slot),
            );
            let mut trailing_spacer = make_drag_spacer(integrated);
            if compact_text {
                trailing_spacer = trailing_spacer.min_w(px(16.0));
            }
            center = center.child(trailing_spacer);
        } else {
            center = center.child(make_drag_spacer(integrated));
        }

        // Right cluster: `[right_header] [48px drag reserve] [trailing] [8px margin]`
        let mut right = div().h_full().flex().items_center().flex_shrink_0();
        if let Some(right_hdr) = self.right_header_slot {
            right = right.child(
                div()
                    .relative()
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(width_observer(key, 3, refresh))
                    .child(right_hdr),
            );
            let reserve = apply_drag_area(
                div().w(px(TB_RIGHT_DRAG_RESERVE)).h_full().flex_shrink_0(),
                integrated,
                key,
            );
            right = right.child(reserve);
        }
        if let Some(trailing) = self.trailing_slot {
            right = right.child(
                div()
                    .relative()
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(width_observer(key, 4, refresh))
                    .child(trailing),
            );
            let gap = apply_drag_area(
                div().w(px(TB_TRAILING_MARGIN)).h_full().flex_shrink_0(),
                integrated,
                key,
            );
            right = right.child(gap);
        }

        // Only application content may shrink or clip. Reserve the caption hit targets
        // in the current layout, even before the first slot measurements arrive.
        let content = div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .child(left)
            .child(center)
            .child(right);
        let mut root = div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(height))
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(width_observer(key, 0, refresh))
            .child(content);

        if integrated {
            let idle_cap_fg = if inactive {
                colors.text_tertiary
            } else {
                colors.text_primary
            };

            // Minimize caption button (`flux_title_bar_record.c:85-120`)
            let min_id = ElementId::Name(format!("{id_str}-min").into());
            let min_key = anim_key(&min_id);
            let (min_h, min_p) = control_hover_press(min_key, cx);
            let min_bg = if min_p {
                colors.subtle_fill_tertiary
            } else if min_h {
                colors.subtle_fill_secondary
            } else {
                transparent
            };
            let min_fg = if min_h || min_p {
                colors.text_primary
            } else {
                idle_cap_fg
            };
            let min_fg_key = anim_key(&ElementId::Name(format!("{id_str}-min-fg").into()));
            let (min_anim_bg, min_anim_fg) =
                step_tb_colors(min_key, min_fg_key, min_bg, min_fg, window, cx);
            // Caption rects are the full title-bar height (`flux_titlebar_layout`: `b->h`).
            // Min/Close are wrapped in a tooltip host with indefinite height, so `h_full()`
            // resolves to the glyph line box (~11.5px) instead of the bar.
            let min_btn = div()
                .id(min_id)
                .w(px(TB_CAPTION_W))
                .h(px(height))
                .bg(min_anim_bg)
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(WindowControlArea::Min)
                .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(min_key, h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(min_key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(min_key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(min_key, false, w, cx);
                })
                .on_click(|_, window, _| window.minimize_window())
                .child(font_icon("ChromeMinimize").size(10.0).color(min_anim_fg));

            // Maximize / Restore caption button — NO tooltip (`titlebar_tooltip_at` returns NULL
            // so Windows 11 Snap Layouts flyout over `HTMAXBUTTON` is never covered).
            let max_id = ElementId::Name(format!("{id_str}-max").into());
            let max_key = anim_key(&max_id);
            let (max_h, max_p) = control_hover_press(max_key, cx);
            let max_bg = if max_p {
                colors.subtle_fill_tertiary
            } else if max_h {
                colors.subtle_fill_secondary
            } else {
                transparent
            };
            let max_fg = if max_h || max_p {
                colors.text_primary
            } else {
                idle_cap_fg
            };
            let max_fg_key = anim_key(&ElementId::Name(format!("{id_str}-max-fg").into()));
            let (max_anim_bg, max_anim_fg) =
                step_tb_colors(max_key, max_fg_key, max_bg, max_fg, window, cx);
            let max_glyph = if maximized {
                "ChromeRestore"
            } else {
                "ChromeMaximize"
            };
            let max_btn = div()
                .id(max_id)
                .w(px(TB_CAPTION_W))
                .h(px(height))
                .bg(max_anim_bg)
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(WindowControlArea::Max)
                .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(max_key, h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(max_key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(max_key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(max_key, false, w, cx);
                })
                .on_click(|_, window, _| window.zoom_window())
                .child(font_icon(max_glyph).size(10.0).color(max_anim_fg));

            // Close caption button: `#C42B1C` hover, `#C42B1CE0` pressed, pure white glyph
            let close_id = ElementId::Name(format!("{id_str}-close").into());
            let close_key = anim_key(&close_id);
            let (cls_h, cls_p) = control_hover_press(close_key, cx);
            let cls_bg = if cls_p {
                rgba_bytes(0xc4, 0x2b, 0x1c, 0xe0)
            } else if cls_h {
                rgb_bytes(0xc4, 0x2b, 0x1c)
            } else {
                transparent
            };
            let cls_fg = if cls_h || cls_p {
                rgb_bytes(255, 255, 255)
            } else {
                idle_cap_fg
            };
            let cls_fg_key = anim_key(&ElementId::Name(format!("{id_str}-close-fg").into()));
            let (cls_anim_bg, cls_anim_fg) =
                step_tb_colors(close_key, cls_fg_key, cls_bg, cls_fg, window, cx);
            let close_btn = div()
                .id(close_id)
                .w(px(TB_CAPTION_W))
                .h(px(height))
                .bg(cls_anim_bg)
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(WindowControlArea::Close)
                .on_hover(move |&h, w, cx| FluentAnimator::set_hovered(close_key, h, w, cx))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(close_key, true, w, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(close_key, false, w, cx);
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, cx| {
                    FluentAnimator::set_pressed(close_key, false, w, cx);
                })
                .on_click(|_, window, _| window.remove_window())
                .child(font_icon("ChromeClose").size(10.0).color(cls_anim_fg));

            let captions = div()
                .w(px(caption_w))
                .h_full()
                .flex()
                .flex_shrink_0()
                .items_center()
                .child(with_tooltip(
                    format!("{id_str}-min-tt"),
                    min_btn,
                    "Minimize",
                ))
                .child(max_btn)
                .child(with_tooltip(
                    format!("{id_str}-close-tt"),
                    close_btn,
                    "Close",
                ));
            root = root.child(captions);
        }

        #[cfg(target_os = "windows")]
        let root = if integrated {
            root.on_mouse_up(MouseButton::Right, move |_: &MouseUpEvent, _w, cx| {
                TitleBarStore::with_state(key, cx, |st| {
                    st.right_drag_down = false;
                });
            })
            .on_mouse_up_out(MouseButton::Right, move |_: &MouseUpEvent, _w, cx| {
                TitleBarStore::with_state(key, cx, |st| {
                    st.right_drag_down = false;
                });
            })
        } else {
            root
        };

        root
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TitleBarTemplateSettings {
    pub icon_element: Option<SharedString>,
    pub compact_text: bool,
    pub subtitle_fits: bool,
    pub bar_width: f32,
    pub content_width: f32,
    pub caption_width: f32,
}
pub fn title_bar(id: impl Into<ElementId>, title: impl Into<SharedString>) -> TitleBar {
    TitleBar::new(id, title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_title_bar_height_keeps_an_explicit_mode() {
        assert_eq!(resolve_title_bar_height(None, false, 29.0), TB_HEIGHT);
        assert_eq!(resolve_title_bar_height(None, true, 29.0), TB_TALL_HEIGHT);
        assert_eq!(
            resolve_title_bar_height(Some(TitleBarHeight::Compact), true, 29.0),
            TB_HEIGHT
        );
        assert_eq!(
            resolve_title_bar_height(Some(TitleBarHeight::Tall), false, 29.0),
            TB_TALL_HEIGHT
        );
        assert_eq!(
            resolve_title_bar_height(Some(TitleBarHeight::System), true, 29.0),
            29.0
        );
    }

    #[test]
    fn system_caption_dip_converts_non_client_top() {
        assert!((system_caption_dip(21, 4, 4, 96) - 29.0).abs() < 0.001);
        assert!((system_caption_dip(26, 4, 5, 120) - 28.0).abs() < 0.001);
        assert!((system_caption_dip(41, 5, 8, 192) - 27.0).abs() < 0.001);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn live_caption_metrics_match_dip_conversion() {
        let dpi = 120;
        let (caption, frame, pad) = caption_metrics(dpi);
        let height = system_caption_dip(caption, frame, pad, dpi);
        let physical = (caption + frame + pad) as f32;
        assert!(caption > 0);
        assert!((height - physical * 96.0 / dpi as f32).abs() < 0.001);
        assert!(height > 8.0);
    }

    #[test]
    fn titlebar_metrics_match_fluxent() {
        assert_eq!(TB_HEIGHT, 32.0);
        assert_eq!(TB_TALL_HEIGHT, 48.0);
        assert_eq!(TB_BTN_W, 40.0);
        assert_eq!(TB_BTN_MARGIN, 2.0);
        assert_eq!(TB_ICON, 16.0);
        assert_eq!(TB_TEXT_SIZE, 12.0);
        assert_eq!(TB_TITLE_MARGIN, 8.0);
        assert_eq!(TB_SUBTITLE_MARGIN, 16.0);
        assert_eq!(TB_CAPTION_W, 46.0);
        assert_eq!(TB_RIGHT_DRAG_RESERVE, 48.0);
    }

    #[test]
    fn leading_content_gap_matches_flux_titlebar_layout() {
        assert_eq!(titlebar_leading_content_gap(false, false), 14.0);
        assert_eq!(titlebar_leading_content_gap(true, true), 14.0);
        assert_eq!(titlebar_leading_content_gap(true, false), 2.0);
        assert_eq!(titlebar_leading_content_gap(false, true), 2.0);
    }

    #[test]
    fn compact_text_collapses_when_center_and_title_exceed_free_width() {
        assert!(!titlebar_should_compact_text(
            800.0, 120.0, 650.0, 180.0, 140.0, true
        ));
        assert!(titlebar_should_compact_text(
            400.0, 120.0, 320.0, 180.0, 140.0, true
        ));
        assert!(!titlebar_should_compact_text(
            400.0, 120.0, 320.0, 180.0, 140.0, false
        ));
    }
}
