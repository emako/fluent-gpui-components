//! Logical-pixel strokes with persistent IDs. History shares immutable
//! samples, so undo snapshots do not copy every sample in a long stroke.
use super::{InkDrawingAttributes, InkToolbarTool};
use gpui::{Bounds, Pixels, point, px};
use std::{collections::BTreeSet, fmt::Write, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkPoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
}
impl InkPoint {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y, pressure: 1. }
    }
    pub fn pressure(mut self, value: f32) -> Self {
        self.pressure = value.clamp(0., 1.);
        self
    }
    pub(super) fn valid(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.pressure.is_finite()
    }
    pub(super) fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
    fn distance_to_segment(self, a: Self, b: Self) -> f32 {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx * dx + dy * dy;
        if length <= f32::EPSILON {
            return self.distance(a);
        }
        let t = (((self.x - a.x) * dx + (self.y - a.y) * dy) / length).clamp(0., 1.);
        self.distance(Self::new(a.x + t * dx, a.y + t * dy))
    }
}
fn cross(a: InkPoint, b: InkPoint, c: InkPoint) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}
fn intersects(a: InkPoint, b: InkPoint, c: InkPoint, d: InkPoint, radius: f32) -> bool {
    // Check crossing segments as well as end caps. Sparse mouse movements
    // must not skip strokes between two input samples.
    (cross(a, b, c) * cross(a, b, d) < 0. && cross(c, d, a) * cross(c, d, b) < 0.)
        || a.distance_to_segment(c, d) <= radius
        || b.distance_to_segment(c, d) <= radius
        || c.distance_to_segment(a, b) <= radius
        || d.distance_to_segment(a, b) <= radius
}
fn segments(points: &[InkPoint]) -> impl Iterator<Item = (InkPoint, InkPoint)> + '_ {
    points
        .iter()
        .enumerate()
        .map(|(i, &p)| (points[i.saturating_sub(1)], p))
}

#[derive(Clone, Debug)]
pub struct InkStroke {
    id: u64,
    samples: Rc<[InkPoint]>,
    pub attributes: InkDrawingAttributes,
}
impl InkStroke {
    /// Invalid coordinates, empty strokes and eraser marks are never stored.
    pub fn new(
        points: impl IntoIterator<Item = InkPoint>,
        style: InkDrawingAttributes,
    ) -> Option<Self> {
        let samples = points.into_iter().collect::<Vec<_>>();
        if samples.is_empty()
            || !style.width.is_finite()
            || style.width <= 0.
            || style.tool == InkToolbarTool::Eraser
            || samples.iter().any(|p| !p.valid())
        {
            return None;
        }
        Some(Self {
            id: 0,
            samples: samples.into(),
            attributes: style,
        })
    }
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn points(&self) -> &[InkPoint] {
        &self.samples
    }
    pub fn bounding_rect(&self) -> Bounds<Pixels> {
        let first = self.samples[0];
        let (mut x, mut y, mut right, mut bottom) = (first.x, first.y, first.x, first.y);
        for p in self.samples.iter().copied() {
            x = x.min(p.x);
            y = y.min(p.y);
            right = right.max(p.x);
            bottom = bottom.max(p.y);
        }
        let radius = self.attributes.width * 0.5;
        Bounds::from_corners(
            point(px(x - radius), px(y - radius)),
            point(px(right + radius), px(bottom + radius)),
        )
    }
    fn hit(&self, path: &[InkPoint], radius: f32) -> bool {
        let r = radius.max(0.) + self.attributes.width * 0.5;
        segments(path).any(|(a, b)| segments(&self.samples).any(|(c, d)| intersects(a, b, c, d, r)))
    }
}

#[derive(Clone, Default)]
struct Snapshot {
    strokes: Vec<InkStroke>,
    selected: BTreeSet<u64>,
}

#[derive(Default)]
pub struct InkStrokeContainer {
    current: Snapshot,
    past: Vec<Snapshot>,
    future: Vec<Snapshot>,
    next: u64,
}
impl InkStrokeContainer {
    pub fn from_strokes(strokes: impl IntoIterator<Item = InkStroke>) -> Self {
        let mut doc = Self::default();
        doc.add_strokes(strokes);
        doc.past.clear();
        doc
    }
    pub fn get_strokes(&self) -> &[InkStroke] {
        &self.current.strokes
    }
    pub fn get_stroke_by_id(&self, id: u64) -> Option<&InkStroke> {
        self.current.strokes.iter().find(|s| s.id == id)
    }
    pub fn bounding_rect(&self) -> Option<Bounds<Pixels>> {
        self.current
            .strokes
            .iter()
            .map(InkStroke::bounding_rect)
            .reduce(|a, b| a.union(&b))
    }
    pub fn is_selected(&self, id: u64) -> bool {
        self.current.selected.contains(&id)
    }
    pub fn selected(&self) -> Vec<u64> {
        self.current.selected.iter().copied().collect()
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    fn checkpoint(&mut self) {
        if self.past.len() >= 128 {
            self.past.remove(0);
        }
        self.past.push(self.current.clone());
        self.future.clear();
    }
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.past.pop() else {
            return false;
        };
        self.future
            .push(std::mem::replace(&mut self.current, snapshot));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.future.pop() else {
            return false;
        };
        self.past
            .push(std::mem::replace(&mut self.current, snapshot));
        true
    }
    pub fn add_stroke(&mut self, stroke: InkStroke) -> u64 {
        self.add_strokes([stroke])[0]
    }
    pub fn add_strokes(&mut self, strokes: impl IntoIterator<Item = InkStroke>) -> Vec<u64> {
        let mut ids = vec![];
        for mut stroke in strokes {
            if ids.is_empty() {
                self.checkpoint();
                self.current.selected.clear()
            }
            self.next = self.next.wrapping_add(1).max(1);
            stroke.id = self.next;
            ids.push(self.next);
            self.current.strokes.push(stroke);
        }
        ids
    }
    pub fn clear(&mut self) -> Vec<InkStroke> {
        if self.current.strokes.is_empty() {
            return vec![];
        }
        self.checkpoint();
        std::mem::take(&mut self.current).strokes
    }
    pub fn select_with_line(&mut self, from: InkPoint, to: InkPoint) -> Vec<u64> {
        self.select_with_polyline(&[from, to])
    }
    pub fn select_with_polyline(&mut self, path: &[InkPoint]) -> Vec<u64> {
        self.current.selected = self
            .current
            .strokes
            .iter()
            .filter(|s| s.hit(path, 0.))
            .map(|s| s.id)
            .collect();
        self.selected()
    }
    pub fn move_selected(&mut self, dx: f32, dy: f32) {
        if self.current.selected.is_empty()
            || !dx.is_finite()
            || !dy.is_finite()
            || (dx == 0. && dy == 0.)
        {
            return;
        }
        self.checkpoint();
        for stroke in &mut self.current.strokes {
            if self.current.selected.contains(&stroke.id) {
                for p in Rc::make_mut(&mut stroke.samples) {
                    p.x += dx;
                    p.y += dy
                }
            }
        }
    }
    fn remove(&mut self, ids: &BTreeSet<u64>) -> Vec<InkStroke> {
        if ids.is_empty() {
            return vec![];
        }
        self.checkpoint();
        self.current.selected.retain(|i| !ids.contains(i));
        let (erased, kept) = std::mem::take(&mut self.current.strokes)
            .into_iter()
            .partition(|s| ids.contains(&s.id));
        self.current.strokes = kept;
        erased
    }
    pub fn delete_selected(&mut self) -> Vec<InkStroke> {
        self.remove(&self.current.selected.clone())
    }
    pub fn erase_path(&mut self, path: &[InkPoint], radius: f32) -> Vec<InkStroke> {
        let ids = self
            .current
            .strokes
            .iter()
            .filter(|s| s.hit(path, radius))
            .map(|s| s.id)
            .collect();
        self.remove(&ids)
    }
    /// Portable SVG export. Pencil pressure is approximated per segment.
    pub fn to_svg(&self, width: f32, height: f32) -> String {
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" stroke-linecap="round" stroke-linejoin="round" fill="none">"##,
            width.max(0.),
            height.max(0.)
        );
        for stroke in self.get_strokes() {
            let brush = stroke.attributes.color().to_rgb();
            let (r, g, b) = (
                (brush.r * 255.).round() as u8,
                (brush.g * 255.).round() as u8,
                (brush.b * 255.).round() as u8,
            );
            let _ = write!(
                &mut svg,
                r##"<g stroke="#{r:02x}{g:02x}{b:02x}" opacity="{}">"##,
                brush.a
            );
            for (a, b) in segments(stroke.points()) {
                let thickness = stroke.attributes.thickness(b);
                let _ = write!(
                    &mut svg,
                    r##"<path stroke-width="{thickness}" d="M{} {}L{} {}"/>"##,
                    a.x, a.y, b.x, b.y
                );
            }
            svg.push_str("</g>");
        }
        svg.push_str("</svg>");
        svg
    }
}
