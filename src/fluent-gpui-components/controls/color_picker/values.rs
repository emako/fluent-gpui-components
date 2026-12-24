use crate::rgba_bytes;
use gpui::{Hsla, Rgba, hsla};

/// Hue in degrees. Saturation and value in percent. Alpha in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HsvColor {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: f32,
}
impl From<Hsla> for HsvColor {
    fn from(c: Hsla) -> Self {
        let v = c.l + c.s * c.l.min(1. - c.l);
        Self {
            h: c.h * 360.,
            s: if v <= 0. { 0. } else { 200. * (1. - c.l / v) },
            v: v * 100.,
            a: c.a,
        }
    }
}
impl From<HsvColor> for Hsla {
    fn from(c: HsvColor) -> Self {
        let v = c.v.clamp(0., 100.) / 100.;
        let l = v * (1. - c.s.clamp(0., 100.) / 200.);
        let s = if l <= 0. || l >= 1. {
            0.
        } else {
            (v - l) / l.min(1. - l)
        };
        hsla(
            c.h.rem_euclid(360.) / 360.,
            s.clamp(0., 1.),
            l,
            c.a.clamp(0., 1.),
        )
    }
}

pub fn format_color_hex(color: Hsla, alpha: bool) -> String {
    let c: Rgba = color.into();
    let byte = |v: f32| (v * 255.).round() as u8;
    let rgb = format!("{:02X}{:02X}{:02X}", byte(c.r), byte(c.g), byte(c.b));
    if alpha {
        format!("#{:02X}{rgb}", byte(c.a))
    } else {
        format!("#{rgb}")
    }
}
pub fn parse_color_hex(input: &str, alpha: bool) -> Option<Hsla> {
    let input = input.trim();
    let raw = input.strip_prefix('#').unwrap_or(input);
    if !(raw.len() == 6 || alpha && raw.len() == 8) || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(raw, 16).ok()?;
    Some(rgba_bytes(
        (n >> 16) as u8,
        (n >> 8) as u8,
        n as u8,
        if raw.len() == 6 { 255 } else { (n >> 24) as u8 },
    ))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorSpectrumShape {
    #[default]
    Box,
    Ring,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorSpectrumComponents {
    HueValue,
    ValueHue,
    #[default]
    HueSaturation,
    SaturationHue,
    SaturationValue,
    ValueSaturation,
}
impl ColorSpectrumComponents {
    pub(super) fn axes(self) -> [usize; 3] {
        use ColorSpectrumComponents::*;
        match self {
            HueValue => [0, 2, 1],
            ValueHue => [2, 0, 1],
            HueSaturation => [0, 1, 2],
            SaturationHue => [1, 0, 2],
            SaturationValue => [1, 2, 0],
            ValueSaturation => [2, 1, 0],
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            lo: [0.; 3],
            hi: [359., 100., 100.],
        }
    }
}
impl Limits {
    pub fn clamp(self, c: Hsla) -> Hsla {
        let HsvColor { h, s, v, a } = c.into();
        // The last integer hue bucket includes shades between 359 and 360.
        let top = if self.hi[0] == 359. && self.lo[0] < 359. {
            360.
        } else {
            self.hi[0]
        };
        if (self.lo[0]..=top).contains(&h)
            && (self.lo[1]..=self.hi[1]).contains(&s)
            && (self.lo[2]..=self.hi[2]).contains(&v)
        {
            return c;
        }
        HsvColor {
            h: h.clamp(self.lo[0], top),
            s: s.clamp(self.lo[1], self.hi[1]),
            v: v.clamp(self.lo[2], self.hi[2]),
            a,
        }
        .into()
    }
    pub fn at(self, c: Hsla, axes: [usize; 3], x: f32, y: f32) -> Hsla {
        let HsvColor { h, s, v, a } = c.into();
        let mut hsv = [h, s, v];
        for (axis, t) in [(axes[0], x), (axes[1], y)] {
            hsv[axis] = self.lo[axis] + (self.hi[axis] - self.lo[axis]) * t.clamp(0., 1.);
        }
        HsvColor {
            h: hsv[0],
            s: hsv[1],
            v: hsv[2],
            a,
        }
        .into()
    }
}
