use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use gpui::{
    App, Bounds, Corners, FillOptions, Global, Hsla, IntoElement, ParentElement, PathBuilder,
    PathStyle, Pixels, Point, RenderImage, RenderOnce, Styled, Window, canvas, div, point, px,
    size,
};
use image::{Frame, RgbaImage};
use smallvec::SmallVec;

use crate::motion::{FluentAnimator, cubic_bezier, lerp_color};
use crate::theme::rgb_bytes;

/// Tile edge length in physical pixels for incremental circular cutout updates.
const TILE_SIZE_PX: u32 = 256;
/// Expanding diameter speed in logical pixels per second (matching `LightDarkModeSwitchAnimation`'s `3500`).
const RIPPLE_DIAMETER_SPEED_PX_PER_SEC: f64 = 3500.0;
const MIN_RIPPLE_DURATION_SECS: f64 = 0.38;
const MAX_RIPPLE_DURATION_SECS: f64 = 0.78;
const FALLBACK_CIRCLE_SEGMENTS: usize = 96;

struct SnapshotTile {
    px_x: u32,
    px_y: u32,
    px_w: u32,
    px_h: u32,
    /// Original straight-BGRA bytes with alpha = 255.
    bgra: Vec<u8>,
    /// Cached unmasked GPU texture for tiles completely outside the expanding circle.
    full_image: Option<Arc<RenderImage>>,
}

struct CapturedSnapshot {
    phys_w: u32,
    phys_h: u32,
    tiles: Vec<SnapshotTile>,
}

impl CapturedSnapshot {
    fn from_bgra(phys_w: u32, phys_h: u32, full_bgra: &[u8]) -> Self {
        let mut tiles = Vec::new();
        let stride = (phys_w as usize) * 4;

        let mut ty = 0;
        while ty < phys_h {
            let th = TILE_SIZE_PX.min(phys_h - ty);
            let mut tx = 0;
            while tx < phys_w {
                let tw = TILE_SIZE_PX.min(phys_w - tx);
                let mut bgra = Vec::with_capacity((tw as usize) * (th as usize) * 4);
                let row_bytes = (tw as usize) * 4;
                let x_off = (tx as usize) * 4;
                for row in 0..th {
                    let src_start = ((ty + row) as usize) * stride + x_off;
                    bgra.extend_from_slice(&full_bgra[src_start..src_start + row_bytes]);
                }
                tiles.push(SnapshotTile {
                    px_x: tx,
                    px_y: ty,
                    px_w: tw,
                    px_h: th,
                    bgra,
                    full_image: None,
                });
                tx += TILE_SIZE_PX;
            }
            ty += TILE_SIZE_PX;
        }

        Self {
            phys_w,
            phys_h,
            tiles,
        }
    }

    fn drain_cached_images(&mut self, out: &mut Vec<Arc<RenderImage>>) {
        for tile in &mut self.tiles {
            if let Some(img) = tile.full_image.take() {
                out.push(img);
            }
        }
    }
}

fn make_render_image(w: u32, h: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let rgba = RgbaImage::from_raw(w, h, bgra)?;
    let frame = Frame::new(rgba);
    Some(Arc::new(RenderImage::new(SmallVec::from_elem(frame, 1))))
}

/// Captures the current window client area directly from the desktop compositor (including DWM
/// Mica/Acrylic backdrop) into a top-down 32-bit BGRA buffer.
#[cfg(target_os = "windows")]
fn capture_window_client_bgra(window: &Window) -> Option<CapturedSnapshot> {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use crate::theme::win32_dwm::hwnd_of;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct WinPoint {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const SRCCOPY: u32 = 0x00CC0020;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetClientRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn ClientToScreen(hwnd: isize, lp_point: *mut WinPoint) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: isize,
            offset: u32,
        ) -> isize;
        fn SelectObject(hdc: isize, h: isize) -> isize;
        fn DeleteObject(ho: isize) -> i32;
        fn BitBlt(
            hdc: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: isize,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
    }

    let hwnd = hwnd_of(window)?;

    unsafe {
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return None;
        }

        let mut origin = WinPoint { x: 0, y: 0 };
        if ClientToScreen(hwnd, &mut origin) == 0 {
            return None;
        }

        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            return None;
        }

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc == 0 {
            ReleaseDC(0, screen_dc);
            return None;
        }

        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: width,
                // Negative height requests a top-down DIB matching GPUI's Y-down coordinates.
                bi_height: -height,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };

        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(0, screen_dc);
            return None;
        }

        let old_obj = SelectObject(mem_dc, dib);
        let ok = BitBlt(
            mem_dc, 0, 0, width, height, screen_dc, origin.x, origin.y, SRCCOPY,
        );

        let snapshot = if ok != 0 {
            let byte_len = (width as usize) * (height as usize) * 4;
            let src = std::slice::from_raw_parts(bits as *const u8, byte_len);
            let mut bgra = src.to_vec();
            // Ensure opaque alpha; desktop BitBlt may leave the unused X byte as 0.
            for px in bgra.chunks_exact_mut(4) {
                px[3] = 255;
            }
            Some(CapturedSnapshot::from_bgra(
                width as u32,
                height as u32,
                &bgra,
            ))
        } else {
            None
        };

        SelectObject(mem_dc, old_obj);
        DeleteObject(dib);
        DeleteDC(mem_dc);
        ReleaseDC(0, screen_dc);

        snapshot
    }
}

#[cfg(not(target_os = "windows"))]
fn capture_window_client_bgra(_window: &Window) -> Option<CapturedSnapshot> {
    None
}

struct ActiveThemeRipple {
    origin: Point<Pixels>,
    start_time: f64,
    duration: f64,
    to_dark: bool,
    accent: Hsla,
    snapshot: Option<CapturedSnapshot>,
}

/// Global state managing the active full-window circular theme transition and GPU texture cleanup.
#[derive(Default)]
pub(crate) struct ThemeRippleHost {
    active: Option<ActiveThemeRipple>,
    /// Temporary edge-cutout textures from the previous frame to release on the next paint.
    prev_edge_images: Vec<Arc<RenderImage>>,
    /// Retired cached textures queued for `window.drop_image(...)`.
    pending_drops: Vec<Arc<RenderImage>>,
}

impl Global for ThemeRippleHost {}

impl ThemeRippleHost {
    fn ensure_global(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }

    fn flush_drops(&mut self, window: &mut Window) {
        for img in self.prev_edge_images.drain(..) {
            let _ = window.drop_image(img);
        }
        for img in self.pending_drops.drain(..) {
            let _ = window.drop_image(img);
        }
    }
}

/// Whether a theme ripple is still sweeping across the window.
pub(crate) fn theme_ripple_running(cx: &App) -> bool {
    let Some(active) = cx
        .try_global::<ThemeRippleHost>()
        .and_then(|h| h.active.as_ref())
    else {
        return false;
    };
    FluentAnimator::global(cx).animations_enabled()
        && FluentAnimator::global(cx).now() - active.start_time < active.duration
}

/// Captures the pre-switch window frame and starts a full-window circular ripple transition
/// expanding from `origin` (matching `SlimeNull/LightDarkModeSwitchAnimation`).
pub(crate) fn start_theme_ripple(
    origin: Point<Pixels>,
    to_dark: bool,
    accent: Hsla,
    window: &Window,
    cx: &mut App,
) {
    let animate = FluentAnimator::global(cx).animations_enabled();
    if !animate {
        let host = ThemeRippleHost::ensure_global(cx);
        if let Some(mut prev) = host.active.take() {
            if let Some(snap) = prev.snapshot.as_mut() {
                snap.drain_cached_images(&mut host.pending_drops);
            }
        }
        return;
    }

    let snapshot = capture_window_client_bgra(window);
    let viewport = window.viewport_size();
    let w = f32::from(viewport.width).max(1.0);
    let h = f32::from(viewport.height).max(1.0);
    let ox = f32::from(origin.x).clamp(0.0, w);
    let oy = f32::from(origin.y).clamp(0.0, h);
    let max_r = max_corner_distance(ox, oy, 0.0, 0.0, w, h);
    let duration = ((max_r as f64 * 2.0) / RIPPLE_DIAMETER_SPEED_PX_PER_SEC)
        .clamp(MIN_RIPPLE_DURATION_SECS, MAX_RIPPLE_DURATION_SECS);
    let now = FluentAnimator::global(cx).now();

    let host = ThemeRippleHost::ensure_global(cx);
    if let Some(mut prev) = host.active.take() {
        if let Some(snap) = prev.snapshot.as_mut() {
            snap.drain_cached_images(&mut host.pending_drops);
        }
    }
    host.active = Some(ActiveThemeRipple {
        origin,
        start_time: now,
        duration,
        to_dark,
        accent,
        snapshot,
    });
    FluentAnimator::schedule_frame(window, cx);
}

fn max_corner_distance(ox: f32, oy: f32, left: f32, top: f32, right: f32, bottom: f32) -> f32 {
    let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
    corners
        .into_iter()
        .map(|(x, y)| (x - ox).hypot(y - oy))
        .fold(0.0_f32, f32::max)
}

fn circle_points(cx: f32, cy: f32, radius: f32, segments: usize) -> Vec<Point<Pixels>> {
    let mut pts = Vec::with_capacity(segments);
    for i in 0..segments {
        let angle = (i as f32 / segments as f32) * TAU;
        pts.push(point(
            px(cx + radius * angle.cos()),
            px(cy + radius * angle.sin()),
        ));
    }
    pts
}

/// Sine EaseOut (`sin(t * π/2)`), matching `new SineEase() { EasingMode = EasingMode.EaseOut }`.
fn sine_ease_out(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * FRAC_PI_2).sin()
}

/// Masks out pixels inside the circle `(phys_ox, phys_oy, phys_r)` with a 1.5px antialiased edge.
fn build_cutout_tile_image(
    tile: &SnapshotTile,
    phys_ox: f32,
    phys_oy: f32,
    phys_r: f32,
) -> Option<Arc<RenderImage>> {
    let mut buf = tile.bgra.clone();
    let aa_half = 0.75_f32;
    let r_inner = (phys_r - aa_half).max(0.0);
    let r_outer = phys_r + aa_half;
    let r_inner_sq = r_inner * r_inner;
    let r_outer_sq = r_outer * r_outer;
    let aa_span = (r_outer - r_inner).max(0.001);

    let tw = tile.px_w as usize;
    let th = tile.px_h as usize;
    let base_x = tile.px_x as f32 + 0.5 - phys_ox;
    let base_y = tile.px_y as f32 + 0.5 - phys_oy;

    for row in 0..th {
        let dy = base_y + row as f32;
        let dy_sq = dy * dy;
        let row_off = row * tw * 4;
        if dy_sq >= r_outer_sq {
            continue;
        }
        for col in 0..tw {
            let dx = base_x + col as f32;
            let d_sq = dx * dx + dy_sq;
            if d_sq <= r_inner_sq {
                buf[row_off + col * 4 + 3] = 0;
            } else if d_sq < r_outer_sq {
                let alpha = ((d_sq.sqrt() - r_inner) / aa_span).clamp(0.0, 1.0);
                buf[row_off + col * 4 + 3] = (alpha * 255.0).round() as u8;
            }
        }
    }

    make_render_image(tile.px_w, tile.px_h, buf)
}

/// Full-window non-interactive overlay that renders the circular ripple transition triggered by
/// [`crate::FluentTheme::set_mode_with_ripple`].
///
/// Inside the expanding circle, the newly themed live UI is revealed; outside the circle, the
/// captured pre-switch window frame remains intact until swept away by the wave.
///
/// Mount this as the last child of a `.relative()` root window container so it paints above
/// all window content without intercepting pointer input.
#[derive(IntoElement)]
pub struct ThemeRippleOverlay;

/// Creates a [`ThemeRippleOverlay`] element.
pub fn theme_ripple_overlay() -> ThemeRippleOverlay {
    ThemeRippleOverlay
}

impl RenderOnce for ThemeRippleOverlay {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let needs_paint = cx
            .try_global::<ThemeRippleHost>()
            .map(|h| {
                h.active.is_some() || !h.prev_edge_images.is_empty() || !h.pending_drops.is_empty()
            })
            .unwrap_or(false);

        if !needs_paint {
            return div();
        }

        div().absolute().inset_0().child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, cx| {
                    let now = FluentAnimator::global(cx).now();
                    let animate = FluentAnimator::global(cx).animations_enabled();

                    let host = ThemeRippleHost::ensure_global(cx);
                    host.flush_drops(window);

                    let Some(active) = host.active.as_mut() else {
                        return;
                    };

                    let raw_t = ((now - active.start_time) / active.duration.max(0.001)) as f32;
                    if !animate || raw_t >= 1.0 {
                        if let Some(mut finished) = host.active.take() {
                            if let Some(snap) = finished.snapshot.as_mut() {
                                snap.drain_cached_images(&mut host.pending_drops);
                            }
                        }
                        host.flush_drops(window);
                        return;
                    }

                    let left = f32::from(bounds.left());
                    let top = f32::from(bounds.top());
                    let right = f32::from(bounds.right());
                    let bottom = f32::from(bounds.bottom());
                    let logical_w = right - left;
                    let logical_h = bottom - top;
                    if logical_w <= 0.0 || logical_h <= 0.0 {
                        return;
                    }

                    let ox = f32::from(active.origin.x).clamp(left, right);
                    let oy = f32::from(active.origin.y).clamp(top, bottom);
                    let max_r = max_corner_distance(ox, oy, left, top, right, bottom) + 4.0;
                    let progress = sine_ease_out(raw_t);
                    let radius = (max_r * progress).max(0.0);

                    if let Some(snap) = active.snapshot.as_mut() {
                        let scale_x = snap.phys_w as f32 / logical_w;
                        let scale_y = snap.phys_h as f32 / logical_h;
                        let phys_ox = (ox - left) * scale_x;
                        let phys_oy = (oy - top) * scale_y;
                        let phys_r = radius * scale_x.max(scale_y);
                        let r_in_sq = (phys_r - 1.5).max(0.0).powi(2);
                        let r_out_sq = (phys_r + 1.5).powi(2);

                        let mut new_edge_images = Vec::new();

                        for tile in &mut snap.tiles {
                            let x0 = tile.px_x as f32;
                            let y0 = tile.px_y as f32;
                            let x1 = (tile.px_x + tile.px_w) as f32;
                            let y1 = (tile.px_y + tile.px_h) as f32;

                            // Farthest corner from circle center.
                            let far_dx = (phys_ox - x0).abs().max((phys_ox - x1).abs());
                            let far_dy = (phys_oy - y0).abs().max((phys_oy - y1).abs());
                            let max_dist_sq = far_dx * far_dx + far_dy * far_dy;

                            // Completely inside the expanding circle -> skip painting and free cached tile.
                            if max_dist_sq <= r_in_sq {
                                if let Some(img) = tile.full_image.take() {
                                    let _ = window.drop_image(img);
                                }
                                continue;
                            }

                            // Nearest point in tile rect to circle center.
                            let near_x = phys_ox.clamp(x0, x1);
                            let near_y = phys_oy.clamp(y0, y1);
                            let near_dx = phys_ox - near_x;
                            let near_dy = phys_oy - near_y;
                            let min_dist_sq = near_dx * near_dx + near_dy * near_dy;

                            let lx0 = left + x0 / scale_x;
                            let ly0 = top + y0 / scale_y;
                            let lx1 = left + x1 / scale_x;
                            let ly1 = top + y1 / scale_y;
                            let tile_bounds = Bounds::new(
                                point(px(lx0), px(ly0)),
                                size(px(lx1 - lx0), px(ly1 - ly0)),
                            );

                            if min_dist_sq >= r_out_sq {
                                // Completely outside the circle -> paint cached static tile with zero CPU work.
                                let img = tile.full_image.get_or_insert_with(|| {
                                    make_render_image(tile.px_w, tile.px_h, tile.bgra.clone())
                                        .expect("valid tile dimensions")
                                });
                                let _ = window.paint_image(
                                    tile_bounds,
                                    tile_bounds,
                                    Corners::default(),
                                    img.clone(),
                                    0,
                                    false,
                                );
                            } else {
                                // Intersected by the expanding circle boundary -> circular cutout tile.
                                if let Some(img) = tile.full_image.take() {
                                    let _ = window.drop_image(img);
                                }
                                if let Some(edge_img) =
                                    build_cutout_tile_image(tile, phys_ox, phys_oy, phys_r)
                                {
                                    let _ = window.paint_image(
                                        tile_bounds,
                                        tile_bounds,
                                        Corners::default(),
                                        edge_img.clone(),
                                        0,
                                        false,
                                    );
                                    new_edge_images.push(edge_img);
                                }
                            }
                        }

                        host.prev_edge_images = new_edge_images;
                    } else {
                        // Fallback vector veil when OS capture is unavailable.
                        let fallback_r =
                            (max_r * cubic_bezier(0.22, 1.0, 0.36, 1.0, raw_t)).max(1.0);
                        let fade = (1.0 - raw_t).clamp(0.0, 1.0);
                        let outer_alpha = 0.62 * fade.powf(1.35);
                        if outer_alpha > 0.004 {
                            let mut veil = if active.to_dark {
                                rgb_bytes(245, 246, 250)
                            } else {
                                rgb_bytes(16, 18, 24)
                            };
                            veil.a = outer_alpha;

                            let mut pb = PathBuilder::fill()
                                .with_style(PathStyle::Fill(FillOptions::even_odd()));
                            let pad = 2.0;
                            pb.add_polygon(
                                &[
                                    point(px(left - pad), px(top - pad)),
                                    point(px(right + pad), px(top - pad)),
                                    point(px(right + pad), px(bottom + pad)),
                                    point(px(left - pad), px(bottom + pad)),
                                ],
                                true,
                            );
                            if fallback_r >= 2.0 {
                                let hole =
                                    circle_points(ox, oy, fallback_r, FALLBACK_CIRCLE_SEGMENTS);
                                pb.add_polygon(&hole, true);
                            }
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, veil);
                            }
                        }
                        let mut ring_col = lerp_color(
                            active.accent,
                            if active.to_dark {
                                rgb_bytes(140, 196, 255)
                            } else {
                                rgb_bytes(255, 255, 255)
                            },
                            0.25,
                        );
                        ring_col.a = 0.5 * fade;
                        let mut pb = PathBuilder::stroke(px(2.0));
                        pb.add_polygon(
                            &circle_points(ox, oy, fallback_r, FALLBACK_CIRCLE_SEGMENTS),
                            true,
                        );
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, ring_col);
                        }
                    }

                    FluentAnimator::schedule_frame(window, cx);
                },
            )
            .size_full(),
        )
    }
}
