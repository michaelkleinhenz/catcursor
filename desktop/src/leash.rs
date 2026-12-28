//! Keeps the cat at a fixed distance from the pointer, like something towed on
//! a rigid rope: it trails behind and never jumps when the pointer turns.

use crate::canvas::{pt, Point};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

const STEP: f64 = PI / 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.left && p.x <= self.right && p.y >= self.top && p.y <= self.bottom
    }

    pub fn shrunk(&self, by: f64) -> Rect {
        Rect { left: self.left + by, top: self.top + by, right: self.right - by, bottom: self.bottom - by }
    }
}

pub struct Leash {
    pub cat: Point,
    angle: f64, // from the pointer to the cat
    started: bool,
}

impl Default for Leash {
    fn default() -> Self {
        Leash { cat: Point::default(), angle: FRAC_PI_4, started: false }
    }
}

impl Leash {
    /// Tows the cat along after the pointer has moved.
    pub fn follow(&mut self, pointer: Point, length: f64) {
        let (dx, dy) = (self.cat.x - pointer.x, self.cat.y - pointer.y);
        if self.started && dx.hypot(dy) > 0.5 {
            self.angle = dy.atan2(dx);
        }
        self.started = true;
        self.cat = at(pointer, length, self.angle);
    }

    /// Walks around the pointer if the cat is outside `bounds`. Returns the
    /// direction it walks in, or `None` if it can stay where it is.
    pub fn stay_inside(&mut self, pointer: Point, length: f64, bounds: Rect, max_turn: f64) -> Option<f64> {
        let inside = |angle: f64| bounds.contains(at(pointer, length, angle));
        if inside(self.angle) {
            return None;
        }
        let way = (1..=12)
            .flat_map(|i| [i as f64 * STEP, -(i as f64) * STEP])
            .find(|turn| inside(self.angle + turn))?;
        self.angle += way.signum() * way.abs().min(max_turn);
        self.cat = at(pointer, length, self.angle);
        Some(self.angle + way.signum() * FRAC_PI_2)
    }
}

fn at(pointer: Point, length: f64, angle: f64) -> Point {
    pt(pointer.x + angle.cos() * length, pointer.y + angle.sin() * length)
}
