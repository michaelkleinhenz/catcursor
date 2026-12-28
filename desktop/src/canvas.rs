//! A thin layer over tiny-skia with the few drawing operations the cat needs.

use std::f64::consts::{FRAC_PI_2, TAU};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

pub type Rgb = [f64; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub const fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// Collects sub-paths; coordinates are in cat units.
#[derive(Default)]
pub struct Shape {
    builder: PathBuilder,
}

impl Shape {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn polyline(mut self, points: &[Point], close: bool) -> Self {
        for (i, p) in points.iter().enumerate() {
            if i == 0 {
                self.builder.move_to(p.x as f32, p.y as f32);
            } else {
                self.builder.line_to(p.x as f32, p.y as f32);
            }
        }
        if close {
            self.builder.close();
        }
        self
    }

    pub fn cubic(mut self, a: Point, b: Point, c: Point) -> Self {
        self.builder.cubic_to(
            a.x as f32, a.y as f32, b.x as f32, b.y as f32, c.x as f32, c.y as f32,
        );
        self
    }

    pub fn close(mut self) -> Self {
        self.builder.close();
        self
    }

    fn arc_to(&mut self, c: Point, r: f64, from: f64, to: f64, start_new: bool) {
        let at = |a: f64| pt(c.x + r * a.cos(), c.y + r * a.sin());
        let p = at(from);
        if start_new {
            self.builder.move_to(p.x as f32, p.y as f32);
        } else {
            self.builder.line_to(p.x as f32, p.y as f32);
        }
        let steps = ((to - from).abs() / FRAC_PI_2).ceil().max(1.0);
        let step = (to - from) / steps;
        let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
        for i in 0..steps as usize {
            let (a, b) = (from + i as f64 * step, from + (i + 1) as f64 * step);
            let (p, q) = (at(a), at(b));
            self.builder.cubic_to(
                (p.x - k * a.sin()) as f32, (p.y + k * a.cos()) as f32,
                (q.x + k * b.sin()) as f32, (q.y - k * b.cos()) as f32,
                q.x as f32, q.y as f32,
            );
        }
    }

    pub fn arc(mut self, c: Point, r: f64, from: f64, to: f64) -> Self {
        self.arc_to(c, r, from, to, true);
        self
    }

    pub fn circle(self, c: Point, r: f64) -> Self {
        self.arc(c, r, 0.0, TAU).close()
    }

    /// Two circles joined by their common tangents.
    pub fn capsule(mut self, a: Point, b: Point, ra: f64, rb: f64) -> Self {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let d = dx.hypot(dy);
        if d <= (ra - rb).abs() + 1e-4 {
            return self.circle(if ra > rb { a } else { b }, ra.max(rb));
        }
        let (direction, k) = (dy.atan2(dx), ((ra - rb) / d).acos());
        self.arc_to(a, ra, direction + k, direction - k + TAU, true);
        self.arc_to(b, rb, direction - k, direction + k, false);
        self.close()
    }

    fn finish(self) -> Option<Path> {
        self.builder.finish()
    }
}

/// Paints shapes into a pixel buffer through a stack-free transform.
pub struct Painter<'a, 'b> {
    pixmap: &'a mut PixmapMut<'b>,
    transform: Transform,
}

impl<'a, 'b> Painter<'a, 'b> {
    /// `origin` in pixels, `unit` pixels per cat unit.
    pub fn new(pixmap: &'a mut PixmapMut<'b>, origin: Point, unit: f64) -> Self {
        let transform = Transform::from_scale(unit as f32, unit as f32)
            .post_translate(origin.x as f32, origin.y as f32);
        Painter { pixmap, transform }
    }

    /// Runs `draw` with the origin moved, then scaled, then turned.
    pub fn with(&mut self, by: Point, scale: (f64, f64), turn: f64, draw: impl FnOnce(&mut Painter)) {
        let transform = self.transform
            .pre_translate(by.x as f32, by.y as f32)
            .pre_scale(scale.0 as f32, scale.1 as f32)
            .pre_concat(Transform::from_rotate(turn.to_degrees() as f32));
        draw(&mut Painter { pixmap: self.pixmap, transform });
    }

    pub fn fill(&mut self, shape: Shape, colour: Rgb, alpha: f64) {
        if let Some(path) = shape.finish() {
            self.fill_path(&path, colour, alpha);
        }
    }

    pub fn stroke(&mut self, shape: Shape, colour: Rgb, alpha: f64, width: f64) {
        if let Some(path) = shape.finish() {
            self.stroke_path(&path, colour, alpha, width);
        }
    }

    /// Fill and outline of the same shape; the outline goes below or on top.
    pub fn fill_and_stroke(&mut self, shape: Shape, fill: Rgb, line: Rgb, alpha: f64, width: f64, line_below: bool) {
        let Some(path) = shape.finish() else { return };
        if line_below {
            self.stroke_path(&path, line, alpha, width);
            self.fill_path(&path, fill, alpha);
        } else {
            self.fill_path(&path, fill, alpha);
            self.stroke_path(&path, line, alpha, width);
        }
    }

    fn fill_path(&mut self, path: &Path, colour: Rgb, alpha: f64) {
        self.pixmap.fill_path(path, &paint(colour, alpha), FillRule::Winding, self.transform, None);
    }

    fn stroke_path(&mut self, path: &Path, colour: Rgb, alpha: f64, width: f64) {
        let stroke = Stroke {
            width: width as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap.stroke_path(path, &paint(colour, alpha), &stroke, self.transform, None);
    }
}

fn paint(colour: Rgb, alpha: f64) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    paint.set_color_rgba8(byte(colour[0]), byte(colour[1]), byte(colour[2]), byte(alpha));
    paint
}
