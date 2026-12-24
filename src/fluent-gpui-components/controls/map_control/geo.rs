//! Web Mercator projection. Keep world coordinates in f64. Only local
//! screen-space distances are converted to GPUI f32 logical pixels.
use gpui::{Bounds, Pixels, Point, Size, point, px, size};

const LIMIT: f64 = 85.0511287798066;
pub const MAP_TILE_SIZE: f64 = 512.;
fn wrap(x: f64) -> f64 {
    (x + 180.).rem_euclid(360.) - 180.
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GeoPoint {
    pub latitude: f64,
    pub longitude: f64,
}
impl GeoPoint {
    pub fn new(latitude: f64, longitude: f64) -> Self {
        Self {
            latitude: if latitude.is_finite() {
                latitude.clamp(-LIMIT, LIMIT)
            } else {
                0.
            },
            longitude: if longitude.is_finite() {
                wrap(longitude)
            } else {
                0.
            },
        }
    }
    fn world(self) -> (f64, f64) {
        let p = Self::new(self.latitude, self.longitude);
        (
            0.5 + p.longitude / 360.,
            0.5 - p.latitude.to_radians().tan().asinh() / std::f64::consts::TAU,
        )
    }
    fn at(x: f64, y: f64) -> Self {
        Self::new(
            ((0.5 - y.clamp(0., 1.)) * std::f64::consts::TAU)
                .sinh()
                .atan()
                .to_degrees(),
            (x - 0.5) * 360.,
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapCamera {
    pub center: GeoPoint,
    pub zoom_level: f64,
}
impl Default for MapCamera {
    fn default() -> Self {
        Self::new(GeoPoint::default(), 2.)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapTile {
    pub x: u32,
    pub y: u32,
    pub zoom: u8,
    pub bounds: Bounds<Pixels>,
}
impl MapCamera {
    pub fn new(center: GeoPoint, zoom_level: f64) -> Self {
        Self {
            center: GeoPoint::new(center.latitude, center.longitude),
            zoom_level: if zoom_level.is_finite() {
                zoom_level.clamp(0., 22.)
            } else {
                2.
            },
        }
    }
    fn scale(self) -> f64 {
        MAP_TILE_SIZE * 2_f64.powf(self.zoom_level.clamp(0., 22.))
    }
    pub fn project(self, location: GeoPoint, area: Size<Pixels>) -> Point<Pixels> {
        let (cx, cy) = self.center.world();
        let (x, y) = location.world();
        let s = self.scale();
        let dx = (x - cx + 0.5).rem_euclid(1.) - 0.5;
        point(
            area.width * 0.5 + px((dx * s) as f32),
            area.height * 0.5 + px(((y - cy) * s) as f32),
        )
    }
    pub fn unproject(self, p: Point<Pixels>, area: Size<Pixels>) -> GeoPoint {
        let (cx, cy) = self.center.world();
        let s = self.scale();
        GeoPoint::at(
            cx + f32::from(p.x - area.width * 0.5) as f64 / s,
            cy + f32::from(p.y - area.height * 0.5) as f64 / s,
        )
    }
    /// Translate displayed content by a logical-pixel vector.
    pub fn pan_by(self, delta: Point<Pixels>) -> Self {
        let (cx, cy) = self.center.world();
        let s = self.scale();
        Self::new(
            GeoPoint::at(
                cx - f32::from(delta.x) as f64 / s,
                cy - f32::from(delta.y) as f64 / s,
            ),
            self.zoom_level,
        )
    }
    pub fn zoom_at(self, zoom: f64, anchor: Point<Pixels>, area: Size<Pixels>) -> Self {
        let target = self.unproject(anchor, area);
        Self::new(target, zoom).pan_by(anchor - point(area.width * 0.5, area.height * 0.5))
    }
    /// XYZ tiles, wrapping at the antimeridian. Fractional zoom scales
    /// the integer-level tiles in place.
    pub fn tiles(self, area: Size<Pixels>) -> Vec<MapTile> {
        let width = f32::from(area.width) as f64;
        let height = f32::from(area.height) as f64;
        if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
            return vec![];
        }
        let level = self.zoom_level.floor().clamp(0., 22.) as u8;
        let count = 1_i64 << level;
        let (cx, cy) = self.center.world();
        let step = self.scale() / count as f64;
        let left = cx * count as f64 - width * 0.5 / step;
        let top = cy * count as f64 - height * 0.5 / step;
        let mut tiles = vec![];
        for y in (top.floor() as i64).max(0)..((top + height / step).ceil() as i64).min(count) {
            for x in left.floor() as i64..(left + width / step).ceil() as i64 {
                let origin = point(
                    px(((x as f64 - left) * step) as f32),
                    px(((y as f64 - top) * step) as f32),
                );
                tiles.push(MapTile {
                    x: x.rem_euclid(count) as u32,
                    y: y as u32,
                    zoom: level,
                    bounds: Bounds::new(origin, size(px(step as f32), px(step as f32))),
                });
            }
        }
        tiles
    }
}
