//! Draws the cat. It is a tiny 3D skeleton of spheres and capsules, projected
//! onto the screen, so it can face any direction and any two poses can be
//! blended. The counterpart in the GNOME extension is `cat.js`.
//!
//! Local axes: x = forward, y = the side that faces the viewer when the cat
//! looks right, z = up.

use crate::canvas::{pt, Painter, Point, Rgb, Shape};
use std::f64::consts::{PI, TAU};

const CAMERA: f64 = 0.46; // elevation in radians

/// The standing cat as a circle around its body, seen from its own origin.
pub const BODY: Point = pt(0.0, -0.55);
pub const BODY_RADIUS: f64 = 0.75;

/// Room needed around the hotspot, in units.
pub const EXTENT_SIDE: f64 = 2.35;
pub const EXTENT_UP: f64 = 2.45;
pub const EXTENT_DOWN: f64 = 2.05;

/// The standing cat is this many units tall.
pub const HEIGHT: f64 = 1.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coat {
    Black,
    Orange,
}

struct Colours {
    fur: Rgb,
    rim: Rgb,
    ear: Rgb,
    nose: Rgb,
    eye: Rgb,
    pupil: Rgb,
    line: Rgb,
    stripe: Option<Rgb>,
}

const BLACK: Colours = Colours {
    fur: [0.075, 0.07, 0.09],
    rim: [0.27, 0.255, 0.32],
    ear: [0.36, 0.26, 0.32],
    nose: [0.62, 0.42, 0.47],
    eye: [0.96, 0.75, 0.25],
    pupil: [0.06, 0.05, 0.07],
    line: [0.96, 0.75, 0.25],
    stripe: None,
};

const ORANGE: Colours = Colours {
    fur: [0.94, 0.56, 0.2],
    rim: [0.76, 0.38, 0.1],
    ear: [0.98, 0.76, 0.62],
    nose: [0.8, 0.36, 0.3],
    eye: [0.2, 0.13, 0.1],
    pupil: [1.0, 1.0, 1.0],
    line: [0.25, 0.14, 0.08],
    stripe: Some([0.77, 0.37, 0.09]),
};

const GOLD: Rgb = [0.93, 0.71, 0.2];
const INK: Rgb = [0.12, 0.11, 0.14];
const PAPER: Rgb = [1.0, 1.0, 0.985];

/* ------------------------------------------------------------------ poses */

macro_rules! pose {
    ($($field:ident),* $(,)?) => {
        /// Every pose is a flat set of numbers, so blending is a plain lerp.
        #[derive(Clone, Copy, Debug)]
        pub struct Pose { $(pub $field: f64),* }

        impl Pose {
            pub fn mix(&self, other: &Pose, k: f64) -> Pose {
                Pose { $($field: self.$field + (other.$field - self.$field) * k),* }
            }
        }
    };
}

pose! {
    hx, hz, cx, cz, dx, dz, // hips, chest, head
    head_yaw, head_pitch, head_tilt,
    flx, fly, flz, frx, fry, frz, blx, bly, blz, brx, bry, brz, // paws
    tail_up, tail_curl, tail_sway, tail_drop,
    eyes, happy, dizzy, mouth, ear_back,
    yaw, pitch, roll, lift, ball,
}

const STAND: Pose = Pose {
    hx: -0.25, hz: 0.44, cx: 0.19, cz: 0.45, dx: 0.36, dz: 0.86,
    head_yaw: 0.0, head_pitch: 0.0, head_tilt: 0.0,
    flx: 0.24, fly: 0.12, flz: 0.0, frx: 0.24, fry: -0.12, frz: 0.0,
    blx: -0.28, bly: 0.13, blz: 0.0, brx: -0.28, bry: -0.13, brz: 0.0,
    tail_up: 0.75, tail_curl: 0.13, tail_sway: 0.0, tail_drop: 0.0,
    eyes: 1.0, happy: 0.0, dizzy: 0.0, mouth: 0.0, ear_back: 0.0,
    yaw: 0.0, pitch: 0.0, roll: 0.0, lift: 0.0, ball: 0.0,
};

const SIT: Pose = Pose {
    hx: -0.17, hz: 0.25, cx: 0.0, cz: 0.5, dx: 0.1, dz: 0.94,
    flx: 0.13, fly: 0.08, frx: 0.13, fry: -0.08,
    blx: 0.03, bly: 0.2, brx: 0.03, bry: -0.2,
    tail_up: -0.12, tail_curl: 0.045, tail_sway: 0.075, tail_drop: 0.2,
    ..STAND
};

const LIE: Pose = Pose {
    hx: -0.24, hz: 0.22, cx: 0.14, cz: 0.21, dx: 0.33, dz: 0.4,
    flx: 0.38, fly: 0.13, frx: 0.38, fry: -0.13,
    blx: -0.1, bly: 0.2, brx: -0.1, bry: -0.2,
    tail_up: -0.3, tail_curl: 0.0, tail_sway: 0.3,
    ..STAND
};

const STRETCH: Pose = Pose {
    hx: -0.27, hz: 0.5, cx: 0.17, cz: 0.23, dx: 0.4, dz: 0.45,
    flx: 0.62, fly: 0.13, frx: 0.62, fry: -0.13,
    tail_up: 1.25, tail_curl: 0.05,
    ..STAND
};

const REAR: Pose = Pose {
    hx: -0.12, hz: 0.33, cx: -0.02, cz: 0.68, dx: 0.06, dz: 1.1,
    flx: 0.24, fly: 0.42, flz: 0.86, frx: 0.24, fry: -0.42, frz: 0.86,
    blx: -0.06, brx: -0.06, tail_up: -0.1, tail_curl: 0.12,
    ..STAND
};

const BACK: Pose = Pose {
    roll: PI, hz: 0.36, cz: 0.36, dx: 0.5, dz: 0.4,
    flx: 0.26, frx: 0.2, blx: -0.2, brx: -0.28,
    flz: -0.17, frz: -0.13, blz: -0.15, brz: -0.17,
    tail_up: 0.0, tail_curl: 0.0, dizzy: 1.0,
    ..STAND
};

const BALL: Pose = Pose {
    ball: 1.0, hx: -0.1, hz: 0.28, cx: 0.06, cz: 0.3, dx: 0.14, dz: 0.36,
    flx: 0.16, fly: 0.1, flz: 0.16, frx: 0.16, fry: -0.1, frz: 0.16,
    blx: 0.02, bly: 0.12, blz: 0.08, brx: 0.02, bry: -0.12, brz: 0.08,
    tail_up: -1.2, tail_curl: -0.42, ear_back: 0.7,
    ..STAND
};

pub fn smooth(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// Rises over [a, b], stays, falls over [c, d].
fn bump(t: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    smooth((t - a) / (b - a)) * (1.0 - smooth((t - c) / (d - c)))
}

fn breathe(p: &mut Pose, t: f64, amount: f64) {
    p.cz += amount * (t * 2.6).sin();
    p.dz += amount * 1.6 * (t * 2.6 - 0.4).sin();
}

/// Eyes stay open except for a quick blink every few seconds.
fn blink(t: f64) -> f64 {
    1.0 - bump(t % 3.7, 3.4, 3.47, 3.5, 3.6)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    Walk,
    Run,
    Sit,
    Loading,
    Lie,
    Sleep,
    Wake,
    LeftPaw,
    RightPaw,
    BothPaws,
    Drag,
    Meow,
    Purr,
    Fall,
    Roll,
}

/// Values that some animations need besides their age.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    pub phase: f64,   // walk cycle
    pub roll: f64,    // roll angle
    pub heading: f64, // direction of travel
    pub clock: f64,   // free-running time
    pub age: f64,     // like the animation time, but never held back
    pub volume: f64,
    pub german: bool,
    pub loading: bool,
}

impl Action {
    /// How long one-shot actions last, in seconds.
    pub fn duration(self) -> Option<f64> {
        Some(match self {
            Action::LeftPaw => 0.42,
            Action::RightPaw => 0.55,
            Action::BothPaws => 0.62,
            Action::Purr => 2.6,
            Action::Fall => 3.6,
            Action::Wake => 0.9,
            _ => return None,
        })
    }

    /// Where the animation waits while the mouse button is held down.
    pub fn hold(self) -> Option<f64> {
        Some(match self {
            Action::LeftPaw => 0.22,
            Action::RightPaw => 0.25,
            Action::BothPaws => 0.2,
            _ => return None,
        })
    }

    pub fn is_resting(self) -> bool {
        matches!(self, Action::Sit | Action::Lie | Action::Sleep)
    }

    pub fn pose(self, t: f64, ctx: &Context) -> Pose {
        let mut p = STAND;
        match self {
            Action::Idle => {
                p.eyes = blink(t);
                breathe(&mut p, t, 0.012);
                p.tail_sway = 0.07 * (t * 1.9).sin();
                p.head_yaw = 0.35 * (t * 0.7).sin() * smooth(t - 1.0);
            }
            Action::Walk => {
                let w = ctx.phase;
                let step = |x: &mut f64, z: &mut f64, off: f64| {
                    *x += 0.15 * (w + off).cos();
                    *z = 0.13 * (-(w + off).sin()).max(0.0);
                };
                step(&mut p.flx, &mut p.flz, 0.0);
                step(&mut p.brx, &mut p.brz, 0.4);
                step(&mut p.frx, &mut p.frz, PI);
                step(&mut p.blx, &mut p.blz, PI + 0.4);
                p.hz += 0.02 * (2.0 * w).cos();
                p.cz -= 0.02 * (2.0 * w).cos();
                p.dz += 0.018 * (2.0 * w).sin();
                p.tail_sway = 0.06 * w.sin();
            }
            Action::Run => return gallop(ctx.phase),
            Action::Sit => {
                p = SIT;
                p.eyes = blink(t);
                breathe(&mut p, t, 0.012);
                p.tail_sway += 0.05 * (t * 1.6).sin();
                p.head_yaw = 0.3 * (t * 0.8).sin();
            }
            Action::Loading => {
                p = SIT;
                p.eyes = blink(t);
                p.tail_sway += 0.055 * (t * 4.5).sin();
                p.head_tilt = 0.16 * (t * 2.2).sin();
            }
            Action::Lie => {
                p = LIE;
                p.eyes = 0.55;
                breathe(&mut p, t, 0.012);
            }
            Action::Sleep => {
                p = Pose { eyes: 0.0, dz: 0.31, dx: 0.3, flx: 0.24, frx: 0.24, tail_sway: 0.36, ..LIE };
                breathe(&mut p, t * 0.7, 0.02);
            }
            Action::Wake => {
                p = STAND.mix(&STRETCH, bump(t, 0.0, 0.3, 0.55, 0.9));
                p.eyes = smooth(t / 0.4);
                p.mouth = 0.7 * bump(t, 0.12, 0.3, 0.45, 0.65);
            }
            Action::LeftPaw => {
                let up = bump(t, 0.0, 0.08, 0.1, 0.19);
                let down = bump(t, 0.1, 0.19, 0.26, 0.42);
                p.flx += 0.22 * up + 0.38 * down;
                p.flz = 0.62 * up + 0.02 * down;
                p.fly += 0.1 * up - 0.06 * down;
                p.dz -= 0.14 * down;
                p.dx += 0.09 * down;
                p.cz -= 0.08 * down;
                p.head_tilt = 0.12 * up;
            }
            Action::RightPaw => {
                let wave = bump(t, 0.0, 0.12, 0.36, 0.55);
                p.hz -= 0.06 * wave;
                p.cz += 0.07 * wave;
                p.dz += 0.05 * wave;
                p.cx -= 0.05 * wave;
                p.frx += 0.26 * wave;
                p.fry -= 0.26 * wave;
                p.frz = wave * (0.74 + 0.09 * (ctx.clock * 20.0).sin());
                p.head_tilt = 0.22 * wave;
            }
            Action::BothPaws => {
                let up = bump(t, 0.0, 0.14, 0.24, 0.36);
                let down = bump(t, 0.25, 0.37, 0.42, 0.62);
                let landed = Pose { dz: 0.5, flx: 0.5, frx: 0.5, ..STRETCH };
                p = STAND.mix(&REAR, up).mix(&landed, down);
                p.lift = 0.12 * bump(t, 0.0, 0.1, 0.12, 0.26);
            }
            Action::Drag => {
                p = STRETCH;
                p.tail_sway = 0.12 * (t * 5.0).sin();
                p.hz += 0.02 * (t * 8.0).sin();
            }
            Action::Meow => {
                p.mouth = 0.6 + 0.4 * (t * 11.0).sin();
                p.head_pitch = 0.34;
                p.dz += 0.05;
                p.cz += 0.03;
                p.eyes = 0.85;
                p.tail_up = 1.05;
                p.tail_sway = 0.05 * (t * 6.0).sin();
            }
            Action::Purr => {
                p.happy = 1.0;
                p.yaw = TAU * smooth((t - 0.15) / 2.2);
                let w = (t * 11.0).sin();
                p.flz = 0.08 * w.max(0.0);
                p.brz = p.flz;
                p.frz = 0.08 * (-w).max(0.0);
                p.blz = p.frz;
                p.hx += 0.007 * (t * 70.0).sin();
                p.cx += 0.007 * (t * 70.0).sin();
                p.head_tilt = 0.14 * (t * 5.0).sin();
                p.tail_up = 1.2;
                p.tail_curl = 0.02;
                p.tail_sway = 0.08 * (t * 7.0).sin();
            }
            Action::Fall => {
                // Chase the tail, topple over, lie there seeing stars, get up
                // again. It ends up lying across the screen, so the paws stick
                // up visibly.
                let h = ctx.heading;
                let side = if h.cos() > 0.0 { 0.12 } else { PI - 0.12 } - h.sin().atan2(h.cos());
                if t < 1.15 {
                    p = gallop(t * 26.0);
                    p.yaw = (3.0 * TAU + side) * smooth(t / 1.15);
                    p.tail_sway = 0.25;
                    p.head_yaw = 0.5;
                    p.dizzy = smooth(t - 0.4);
                    return p;
                }
                let down = smooth((t - 1.15) / 0.28) * (1.0 - smooth((t - 3.0) / 0.35));
                p = STAND.mix(&BACK, down);
                p.yaw = 3.0 * TAU + side * (1.0 - smooth((t - 3.0) / 0.5));
                p.dizzy = 1.0 - smooth((t - 3.1) / 0.2);
                p.lift = 0.16 * bump(t, 1.15, 1.26, 1.28, 1.43);
                let twitch = 0.05 * down;
                p.flx += twitch * (t * 9.0).sin();
                p.frx -= twitch * (t * 9.0 + 1.0).sin();
                p.blx += twitch * (t * 8.0 + 2.0).sin();
                p.brx -= twitch * (t * 8.0).sin();
            }
            Action::Roll => {
                p = BALL;
                p.pitch = ctx.roll;
            }
        }
        p
    }
}

fn gallop(w: f64) -> Pose {
    let (s, c) = w.sin_cos();
    let (s2, c2) = (w - 0.5).sin_cos();
    Pose {
        cx: 0.25 + 0.05 * c, hx: -0.27 - 0.05 * c,
        cz: 0.45 + 0.06 * s, hz: 0.46 - 0.05 * s,
        dx: 0.5 + 0.04 * c, dz: 0.76 + 0.05 * s,
        flx: 0.27 + 0.34 * c, frx: 0.27 + 0.34 * c2,
        flz: 0.17 * s.max(0.0) + 0.04, frz: 0.17 * s2.max(0.0) + 0.04,
        blx: -0.3 - 0.34 * c, brx: -0.3 - 0.34 * c2,
        blz: 0.17 * (-s).max(0.0) + 0.04, brz: 0.17 * (-s2).max(0.0) + 0.04,
        lift: 0.06 + 0.06 * c,
        tail_up: 0.3 + 0.12 * s, tail_curl: 0.03, ear_back: 0.35,
        ..STAND
    }
}

/* ------------------------------------------------------------- projection */

/// Where the hotspot sits relative to the cat's own origin on the ground. It is
/// always the foremost point in the walking direction (paws when it comes
/// towards you, ear tips when it walks away), so the cat never hides the target.
pub fn hotspot_offset(heading: f64) -> Point {
    let away = (1.0 - heading.sin()) / 2.0;
    pt(heading.cos() * 0.74, heading.sin().max(0.0) * 0.34 - 1.28 * away.powf(1.75))
}

type V3 = (f64, f64, f64);

/// A projected point; `d` grows towards the viewer.
#[derive(Clone, Copy)]
struct Seen {
    p: Point,
    d: f64,
}

#[derive(Clone, Copy)]
struct Projector {
    yaw: (f64, f64),
    pitch: (f64, f64),
    roll: (f64, f64),
    lift: f64,
}

impl Projector {
    fn new(pose: &Pose, heading: f64) -> Self {
        Projector {
            yaw: (heading + pose.yaw).sin_cos(),
            pitch: pose.pitch.sin_cos(),
            roll: pose.roll.sin_cos(),
            lift: pose.lift,
        }
    }

    fn on_floor(pose: &Pose, heading: f64) -> Self {
        Self::new(&Pose { pitch: 0.0, roll: 0.0, lift: 0.0, ..*pose }, heading)
    }

    fn turn(&self, (x, y, z): V3) -> V3 {
        let (s, c) = self.roll;
        let (y, z) = (y * c - z * s, y * s + z * c);
        let (s, c) = self.pitch;
        let (x, z) = (x * c + z * s, -x * s + z * c);
        let (s, c) = self.yaw;
        (x * c - y * s, x * s + y * c, z)
    }

    fn see((x, y, z): V3) -> Seen {
        let (s, c) = CAMERA.sin_cos();
        Seen { p: pt(x, y * s - z * c), d: y * c + z * s }
    }

    fn dir(&self, v: V3) -> f64 {
        Self::see(self.turn(v)).d
    }

    fn at(&self, x: f64, y: f64, z: f64) -> Seen {
        const PIVOT: f64 = 0.3;
        let (x, y, z) = self.turn((x, y, z - PIVOT));
        Self::see((x, y, z + PIVOT + self.lift))
    }
}

/// Places points given in head coordinates.
struct HeadSpace<'a> {
    space: &'a Projector,
    pose: &'a Pose,
}

impl HeadSpace<'_> {
    fn spin(&self, (x, y, z): V3) -> V3 {
        let (s, c) = self.pose.head_tilt.sin_cos();
        let (y, z) = (y * c - z * s, y * s + z * c);
        let (s, c) = self.pose.head_pitch.sin_cos();
        let (x, z) = (x * c - z * s, x * s + z * c);
        let (s, c) = self.pose.head_yaw.sin_cos();
        (x * c - y * s, x * s + y * c, z)
    }

    fn at(&self, x: f64, y: f64, z: f64) -> Seen {
        let (x, y, z) = self.spin((x, y, z));
        self.space.at(self.pose.dx + x, y, self.pose.dz + z)
    }

    fn facing(&self, v: V3) -> f64 {
        self.space.dir(self.spin(v))
    }
}

/* --------------------------------------------------------------- the body */

#[derive(Clone, Copy)]
struct Capsule {
    a: Point,
    b: Point,
    ra: f64,
    rb: f64,
}

fn cap(a: Seen, b: Seen, ra: f64, rb: f64) -> Capsule {
    Capsule { a: a.p, b: b.p, ra, rb }
}

/// A small three-sided pyramid, so an ear keeps its shape in profile.
struct Ear {
    base: [Point; 3],
    tip: Point,
    inner: [Point; 3],
}

impl Ear {
    fn shape(&self) -> Shape {
        let [a, b, c] = self.base;
        let tip = self.tip;
        [(a, b), (b, c), (c, a)].into_iter().fold(Shape::new(), |shape, (p, q)| {
            // Same winding for every face, otherwise overlaps would cancel out.
            let flip = (q.x - p.x) * (tip.y - p.y) < (q.y - p.y) * (tip.x - p.x);
            shape.polyline(&if flip { [q, p, tip] } else { [p, q, tip] }, true)
        })
    }
}

enum Detail {
    Body,
    Leg,
    Tail,
    Neck,
    Head,
}

struct Part {
    detail: Detail,
    depth: f64,
    shapes: Vec<Capsule>,
    rim: f64,
    joint: Option<Capsule>, // covered again, so only the free end keeps a rim
}

struct Cat<'a> {
    pose: &'a Pose,
    space: Projector,
    colours: &'static Colours,
    parts: Vec<Part>,
    tail: Vec<Seen>,
    ears: [Ear; 2],
    ears_behind: bool,
    ground: (Point, Point),
}

const TAIL_LINKS: usize = 10;

fn tail_radius(i: usize) -> f64 {
    0.068 - 0.026 * i as f64 / TAIL_LINKS as f64
}

impl<'a> Cat<'a> {
    fn build(pose: &'a Pose, heading: f64, coat: Coat) -> Self {
        let space = Projector::new(pose, heading);
        let floor = Projector::on_floor(pose, heading);
        let head_space = HeadSpace { space: &space, pose };
        let mut parts = Vec::with_capacity(8);

        let hip = space.at(pose.hx, 0.0, pose.hz);
        let chest = space.at(pose.cx, 0.0, pose.cz);
        let mut shapes = vec![cap(hip, chest, 0.235, 0.215)];
        if pose.ball > 0.02 {
            let c = space.at(0.02, 0.0, 0.3);
            shapes.push(cap(c, c, 0.33 * pose.ball, 0.33 * pose.ball));
        }
        parts.push(Part { detail: Detail::Body, depth: (hip.d + chest.d) / 2.0, shapes, rim: 0.0, joint: None });

        let (front, back) = ((pose.cx + 0.02, pose.cz - 0.06, 0.105), (pose.hx - 0.01, pose.hz - 0.04, 0.15));
        for ((sx, sz, haunch), side, (fx, fy, fz)) in [
            (front, 0.1, (pose.flx, pose.fly, pose.flz)),
            (front, -0.1, (pose.frx, pose.fry, pose.frz)),
            (back, 0.1, (pose.blx, pose.bly, pose.blz)),
            (back, -0.1, (pose.brx, pose.bry, pose.brz)),
        ] {
            let joint = space.at(sx, side, sz);
            let paw = space.at(fx, fy, fz + 0.075);
            let toe = space.at(fx + 0.07, fy, fz + 0.07);
            parts.push(Part {
                detail: Detail::Leg,
                depth: (joint.d + paw.d) / 2.0 + 0.02,
                shapes: vec![cap(joint, paw, haunch, 0.082), cap(paw, toe, 0.082, 0.075)],
                rim: 0.016,
                joint: Some(cap(joint, joint, haunch + 0.018, haunch + 0.018)),
            });
        }

        // The tail starts at the rump and never sinks into the floor.
        let mut tail = Vec::with_capacity(TAIL_LINKS + 1);
        let (mut x, mut y, mut z) = (pose.hx - 0.17, 0.0, pose.hz + 0.08 - pose.tail_drop);
        let (mut up, mut side) = (pose.tail_up, 0.0_f64);
        for _ in 0..=TAIL_LINKS {
            tail.push(space.at(x, y, if pose.roll > 1.0 { z } else { z.max(0.06) }));
            up += pose.tail_curl;
            side += pose.tail_sway;
            x -= 0.088 * up.cos() * side.cos();
            y += 0.088 * up.cos() * side.sin() + 0.03 * side.sin() * up.sin().abs();
            z += 0.088 * up.sin();
        }
        parts.push(Part {
            detail: Detail::Tail,
            depth: tail.iter().map(|s| s.d).sum::<f64>() / tail.len() as f64,
            shapes: (0..TAIL_LINKS)
                .map(|i| cap(tail[i], tail[i + 1], tail_radius(i), tail_radius(i + 1)))
                .collect(),
            rim: 0.014,
            joint: None,
        });

        let head = head_space.at(0.0, 0.0, 0.0);
        parts.push(Part {
            detail: Detail::Neck,
            depth: (head.d + chest.d) / 2.0 - 0.03,
            shapes: vec![cap(chest, head_space.at(-0.03, 0.0, -0.06), 0.2, 0.17)],
            rim: 0.0,
            joint: None,
        });
        let muzzle = head_space.at(0.185, 0.0, -0.095);
        parts.push(Part {
            detail: Detail::Head,
            depth: head.d + 0.04,
            shapes: vec![
                cap(head_space.at(0.0, -0.075, 0.0), head_space.at(0.0, 0.075, 0.0), 0.235, 0.235),
                cap(muzzle, muzzle, 0.12, 0.12),
            ],
            rim: 0.018,
            joint: None,
        });
        parts.sort_by(|a, b| a.depth.total_cmp(&b.depth));

        let (fold, flat) = (0.14 * pose.ear_back, 0.13 * pose.ear_back);
        let ears = [-1.0, 1.0].map(|s| {
            let at = |x, y, z| head_space.at(x, y, z).p;
            Ear {
                base: [at(0.03, s * 0.07, 0.17), at(0.05, s * 0.235, 0.07), at(-0.13, s * 0.17, 0.13)],
                tip: at(-0.03 - fold, s * (0.215 + fold * 0.6), 0.42 - flat),
                inner: [
                    at(0.06, s * 0.12, 0.19),
                    at(0.07, s * 0.205, 0.13),
                    at(-fold, s * (0.205 + fold * 0.6), 0.35 - flat),
                ],
            }
        });

        Cat {
            ears_behind: head_space.facing((1.0, 0.0, 0.1)) > 0.0,
            ground: (floor.at(pose.hx, 0.0, 0.0).p, floor.at(pose.cx, 0.0, 0.0).p),
            pose,
            space,
            colours: match coat {
                Coat::Black => &BLACK,
                Coat::Orange => &ORANGE,
            },
            parts,
            tail,
            ears,
        }
    }

    fn head(&self) -> HeadSpace<'_> {
        HeadSpace { space: &self.space, pose: self.pose }
    }

    fn paint(&self, to: &mut Painter) {
        self.paint_shadow(to);
        // First the whole silhouette, enlarged, as a light outline.
        for part in &self.parts {
            self.paint_part(to, part, 0.052, PAPER);
        }
        for part in &self.parts {
            if part.rim > 0.0 {
                self.paint_part(to, part, part.rim, self.colours.rim);
            }
            let is_head = matches!(part.detail, Detail::Head);
            if is_head && self.ears_behind {
                self.paint_ears(to);
            }
            for c in part.shapes.iter().chain(&part.joint) {
                to.fill(Shape::new().capsule(c.a, c.b, c.ra, c.rb), self.colours.fur, 1.0);
            }
            if is_head && !self.ears_behind {
                self.paint_ears(to);
            }
            match part.detail {
                Detail::Body => self.paint_body_stripes(to),
                Detail::Tail => self.paint_tail_rings(to),
                Detail::Head => self.paint_face(to),
                Detail::Leg | Detail::Neck => {}
            }
        }
    }

    fn paint_shadow(&self, to: &mut Painter) {
        let flat = CAMERA.sin() + 0.05;
        let (a, b) = self.ground;
        for i in 0..5 {
            let r = (0.36 - i as f64 * 0.055) * (1.0 + self.pose.lift);
            to.with(pt(0.0, 0.0), (1.0, flat), 0.0, |to| {
                let shape = Shape::new().capsule(
                    pt(a.x + 0.07, a.y / flat + 0.02), pt(b.x + 0.07, b.y / flat + 0.02), r, r);
                to.fill(shape, [0.0; 3], 0.045);
            });
        }
    }

    fn paint_part(&self, to: &mut Painter, part: &Part, grow: f64, colour: Rgb) {
        for c in &part.shapes {
            to.fill(Shape::new().capsule(c.a, c.b, c.ra + grow, c.rb + grow), colour, 1.0);
        }
        if matches!(part.detail, Detail::Head) {
            for ear in &self.ears {
                to.fill_and_stroke(ear.shape(), colour, colour, 1.0, 0.05 + 2.0 * grow, false);
            }
        }
    }

    fn paint_ears(&self, to: &mut Painter) {
        let fur = self.colours.fur;
        for ear in &self.ears {
            to.fill_and_stroke(ear.shape(), fur, fur, 1.0, 0.05, false);
            if self.ears_behind {
                to.fill(Shape::new().polyline(&ear.inner, true), self.colours.ear, 1.0);
            }
        }
    }

    fn paint_body_stripes(&self, to: &mut Painter) {
        let Some(stripe) = self.colours.stripe else { return };
        let p = self.pose;
        for s in [-0.1, 0.24, 0.58, 0.92] {
            let (x, z) = (p.hx + (p.cx - p.hx) * s, p.hz + (p.cz - p.hz) * s);
            for side in [-1.0, 1.0] {
                let points: Vec<Point> = (0..=6)
                    .map(|i| (0.12 + i as f64 * 0.2).sin_cos())
                    .filter(|&(sin, cos)| self.space.dir((0.0, side * sin, cos)) > 0.02)
                    .map(|(sin, cos)| self.space.at(x, side * sin * 0.22, z + cos * 0.22).p)
                    .collect();
                if points.len() > 1 {
                    to.stroke(Shape::new().polyline(&points, false), stripe, 1.0, 0.05);
                }
            }
        }
    }

    fn paint_tail_rings(&self, to: &mut Painter) {
        let Some(stripe) = self.colours.stripe else { return };
        for i in [3, 5, 7, 9] {
            let (a, b) = (self.tail[i].p, self.tail[i + 1].p);
            let r = tail_radius(i);
            to.fill(Shape::new().capsule(a, pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), r, r), stripe, 1.0);
        }
    }

    fn paint_face(&self, to: &mut Painter) {
        let head = self.head();
        let colours = self.colours;
        if let Some(stripe) = colours.stripe {
            for s in [-1.0, 0.0, 1.0] {
                let points: Vec<Point> = (0..=4)
                    .map(|i| (0.75 + i as f64 * 0.17).sin_cos()) // from forehead to crown
                    .filter(|&(sin, cos)| head.facing((cos, s * 0.35, sin)) > 0.05)
                    .map(|(sin, cos)| head.at(cos * 0.235, s * 0.095, sin * 0.235).p)
                    .collect();
                if points.len() > 1 {
                    to.stroke(Shape::new().polyline(&points, false), stripe, 1.0, 0.045);
                }
            }
        }
        for side in [-1.0, 1.0] {
            self.paint_eye(to, &head, side);
        }

        if head.facing((1.0, 0.0, 0.0)) <= -0.12 {
            return;
        }
        let mouth = self.pose.mouth;
        if mouth > 0.08 {
            let points: Vec<Point> = (0..14)
                .map(|i| (i as f64 / 14.0 * TAU).sin_cos())
                .map(|(sin, cos)| {
                    head.at(0.275, 0.05 * cos, -0.14 - 0.03 * mouth + (0.02 + 0.05 * mouth) * sin).p
                })
                .collect();
            to.fill(Shape::new().polyline(&points, true), [0.86, 0.32, 0.38], 1.0);
        }
        let nose = [
            head.at(0.285, -0.028, -0.045).p,
            head.at(0.285, 0.028, -0.045).p,
            head.at(0.292, 0.0, -0.08).p,
        ];
        to.fill_and_stroke(Shape::new().polyline(&nose, true), colours.nose, colours.nose, 1.0, 0.012, false);
    }

    fn paint_eye(&self, to: &mut Painter, head: &HeadSpace, s: f64) {
        const R: f64 = 0.243;
        let (az, el) = (0.5_f64, 0.07_f64);
        let n = (el.cos() * az.cos(), s * el.cos() * az.sin(), el.sin());
        if head.facing(n) < 0.06 {
            return;
        }
        let c = (n.0 * R, n.1 * R + s * 0.02, n.2 * R);
        let u = (-s * az.sin(), az.cos()); // sideways on the face
        let v = (-el.sin() * az.cos(), -s * el.sin() * az.sin(), el.cos());
        let on_face = |a: f64, b: f64| {
            head.at(c.0 + u.0 * a + v.0 * b, c.1 + u.1 * a + v.1 * b, c.2 + v.2 * b).p
        };
        let oval = |ru: f64, rv: f64, a: f64, b: f64| {
            let points: Vec<Point> = (0..18)
                .map(|i| (i as f64 / 18.0 * TAU).sin_cos())
                .map(|(sin, cos)| on_face(a + ru * cos, b + rv * sin))
                .collect();
            Shape::new().polyline(&points, true)
        };

        let (pose, colours) = (self.pose, self.colours);
        if pose.dizzy > 0.5 {
            let spiral: Vec<Point> = (0..=22)
                .map(|i| i as f64 / 22.0)
                .map(|k| on_face(0.075 * k * (k * TAU * 1.8).cos(), 0.075 * k * (k * TAU * 1.8).sin()))
                .collect();
            to.stroke(Shape::new().polyline(&spiral, false), colours.line, 1.0, 0.024);
        } else if pose.happy > 0.5 || pose.eyes < 0.2 {
            // Happy eyes arch up, sleeping eyes sag down.
            let arch = if pose.happy > 0.5 { 0.05 } else { -0.035 };
            let points: Vec<Point> = (0..=8)
                .map(|i| -1.0 + i as f64 / 4.0)
                .map(|a| on_face(a * 0.066, arch * (1.0 - a * a) - arch / 2.0))
                .collect();
            to.stroke(Shape::new().polyline(&points, false), colours.line, 1.0, 0.032);
        } else {
            to.fill(oval(0.066, 0.074 * pose.eyes, 0.0, 0.0), colours.eye, 1.0);
            let pupil = if colours.stripe.is_some() {
                oval(0.022, 0.024 * pose.eyes, -0.018, 0.026)
            } else {
                oval(0.026, 0.058 * pose.eyes, 0.0, 0.0)
            };
            to.fill(pupil, colours.pupil, 1.0);
        }
    }
}

/* ---------------------------------------------------------------- effects */

fn paint_effects(to: &mut Painter, action: Action, t: f64, cat: &Cat, hot: Point, ctx: &Context) {
    let head = cat.head().at(0.0, 0.0, 0.0).p;
    match action {
        Action::LeftPaw | Action::RightPaw | Action::BothPaws => {
            let (start, age, count) = match action {
                Action::LeftPaw => (0.15, ctx.age, 7),
                Action::RightPaw => (0.06, ctx.age, 7),
                _ => (0.34, t, 10),
            };
            let k = (age - start) / 0.24;
            if k <= 0.0 || k >= 1.0 {
                return;
            }
            let (r0, r1) = (0.13 + 0.14 * k, 0.13 + 0.14 * k + 0.1 * (1.0 - k));
            let colour = if action == Action::RightPaw { GOLD } else { INK };
            for (width, colour) in [(0.075, PAPER), (0.036, colour)] {
                let rays = (0..count).fold(Shape::new(), |shape, i| {
                    let (sin, cos) = (i as f64 / count as f64 * TAU + 0.3).sin_cos();
                    shape.polyline(
                        &[pt(hot.x + r0 * cos, hot.y + r0 * sin), pt(hot.x + r1 * cos, hot.y + r1 * sin)], false)
                });
                to.stroke(rays, colour, 1.0 - k * k, width);
            }
        }
        Action::Purr => {
            for i in 0..4 {
                let age = t * 0.75 + i as f64 * 0.27;
                if age < 1.0 && i > 1 {
                    continue;
                }
                let k = age % 1.0;
                let side = if i % 2 == 1 { 0.36 } else { -0.36 };
                heart(to, pt(head.x + side + 0.06 * (k * 7.0 + i as f64).sin(), head.y - 0.12 - 0.5 * k),
                    0.085 * smooth(k * 5.0), 1.0 - smooth((k - 0.6) / 0.4));
            }
            for middle in [0.0, PI] {
                for i in 0..2 {
                    let r = 0.62 + i as f64 * 0.09 + 0.015 * (t * 50.0).sin();
                    let arc = Shape::new().arc(pt(0.0, -0.38), r, middle - 0.24, middle + 0.24);
                    to.stroke(arc, [0.5, 0.5, 0.53], 0.75, 0.028);
                }
            }
        }
        Action::Fall if t > 1.35 && t < 3.15 => {
            for i in 0..4 {
                let (sin, cos) = (t * 4.2 + i as f64 * TAU / 4.0).sin_cos();
                star(to, pt(head.x + 0.34 * cos, head.y - 0.4 + 0.11 * sin), 0.075, t * 2.0 + i as f64);
            }
        }
        Action::Sleep => {
            for i in 0..2 {
                let age = t * 0.38 + i as f64 * 0.5;
                if age < 0.5 {
                    continue;
                }
                let k = age % 1.0;
                let (x, y, s) = (head.x + 0.2 + 0.18 * k, head.y - 0.45 - 0.5 * k, 0.09 + 0.09 * k);
                for (width, colour) in [(0.1, PAPER), (0.045, INK)] {
                    let z = [pt(x, y), pt(x + s, y), pt(x, y + s), pt(x + s, y + s)];
                    to.stroke(Shape::new().polyline(&z, false), colour, bump(k, 0.0, 0.2, 0.65, 1.0), width);
                }
            }
        }
        Action::Loading => {
            let top = cat.head().at(0.0, 0.0, 0.3).p;
            for (grow, outline) in [(0.022, true), (0.0, false)] {
                for i in 0..8 {
                    let (sin, cos) = (i as f64 / 8.0 * TAU).sin_cos();
                    let age = ((t * 11.0).floor() - i as f64).rem_euclid(8.0) / 7.0;
                    let faded = [0, 1, 2].map(|c| GOLD[c] + ([0.86, 0.85, 0.82][c] - GOLD[c]) * age);
                    let centre = pt(top.x + 0.13 * cos, top.y - 0.3 + 0.13 * sin);
                    to.fill(Shape::new().circle(centre, 0.032 + grow), if outline { PAPER } else { faded }, 1.0);
                }
            }
        }
        Action::Meow => {
            let s = (0.62 + 0.55 * ctx.volume) * smooth(t / 0.12);
            if s > 0.05 {
                to.with(pt(head.x, head.y - 0.5), (s, s), 0.0, |to| bubble(to, if ctx.german { "MIAU!" } else { "MEOW!" }));
            }
        }
        _ => {}
    }
}

fn heart(to: &mut Painter, c: Point, s: f64, alpha: f64) {
    let shape = Shape::new()
        .polyline(&[pt(c.x, c.y + s * 0.9)], false)
        .cubic(pt(c.x - s * 1.5, c.y - s * 0.1), pt(c.x - s * 0.7, c.y - s * 1.1), pt(c.x, c.y - s * 0.35))
        .cubic(pt(c.x + s * 0.7, c.y - s * 1.1), pt(c.x + s * 1.5, c.y - s * 0.1), pt(c.x, c.y + s * 0.9))
        .close();
    to.fill_and_stroke(shape, [0.93, 0.36, 0.42], PAPER, alpha, 0.05, true);
}

fn star(to: &mut Painter, c: Point, size: f64, spin: f64) {
    let points: Vec<Point> = (0..10)
        .map(|i| {
            let r = if i % 2 == 1 { size * 0.45 } else { size };
            let (sin, cos) = (spin + i as f64 * PI / 5.0).sin_cos();
            pt(c.x + r * cos, c.y + r * sin)
        })
        .collect();
    to.fill_and_stroke(Shape::new().polyline(&points, true), GOLD, PAPER, 1.0, 0.04, true);
}

/// The few letters a cat needs, as strokes in a box of height 1.
fn letter(c: char) -> (f64, &'static [&'static [(f64, f64)]]) {
    match c {
        'M' => (0.85, &[&[(0.0, 1.0), (0.05, 0.0), (0.425, 0.65), (0.8, 0.0), (0.85, 1.0)]]),
        'E' => (0.55, &[&[(0.55, 0.0), (0.0, 0.0), (0.0, 1.0), (0.55, 1.0)], &[(0.0, 0.5), (0.45, 0.5)]]),
        'O' => (0.75, &[&[(0.375, 0.0), (0.1, 0.12), (0.0, 0.5), (0.1, 0.88), (0.375, 1.0), (0.65, 0.88),
            (0.75, 0.5), (0.65, 0.12), (0.375, 0.0)]]),
        'W' => (1.05, &[&[(0.0, 0.0), (0.27, 1.0), (0.525, 0.3), (0.78, 1.0), (1.05, 0.0)]]),
        'I' => (0.0, &[&[(0.0, 0.0), (0.0, 1.0)]]),
        'A' => (0.75, &[&[(0.0, 1.0), (0.375, 0.0), (0.75, 1.0)], &[(0.14, 0.66), (0.61, 0.66)]]),
        'U' => (0.7, &[&[(0.0, 0.0), (0.0, 0.7), (0.12, 0.92), (0.35, 1.0), (0.58, 0.92), (0.7, 0.7), (0.7, 0.0)]]),
        _ => (0.0, &[&[(0.0, 0.0), (0.0, 0.62)], &[(0.0, 0.98), (0.0, 1.0)]]),
    }
}

fn bubble(to: &mut Painter, word: &str) {
    const SIZE: f64 = 0.17;
    const GAP: f64 = 0.36;
    for (centre, r) in [(pt(0.02, 0.07), 0.035), (pt(0.0, -0.03), 0.055)] {
        to.fill_and_stroke(Shape::new().circle(centre, r), PAPER, INK, 1.0, 0.025, false);
    }
    let width = SIZE * (word.chars().map(|c| letter(c).0 + GAP).sum::<f64>() - GAP);
    let (rx, ry) = (width / 2.0 + 0.16, 0.2);
    let oval: Vec<Point> = (0..48)
        .map(|i| (i as f64 / 48.0 * TAU).sin_cos())
        .map(|(sin, cos)| pt(rx * cos, -0.3 + ry * sin))
        .collect();
    to.fill_and_stroke(Shape::new().polyline(&oval, true), PAPER, INK, 1.0, 0.035, false);

    to.with(pt(0.0, -0.3), (1.0, 1.0), -0.04, |to| {
        let mut x = -width / 2.0;
        for c in word.chars() {
            let (advance, strokes) = letter(c);
            for stroke in strokes {
                let points: Vec<Point> =
                    stroke.iter().map(|&(u, v)| pt(x + u * SIZE, (v - 0.5) * SIZE)).collect();
                to.stroke(Shape::new().polyline(&points, false), INK, 1.0, 0.042);
            }
            x += (advance + GAP) * SIZE;
        }
    });
}

/// Radius of the marker that `paint_hotspot` draws, in units.
pub const HOTSPOT_RADIUS: f64 = 0.062;

/// A small ring that marks the exact click position.
pub fn paint_hotspot(to: &mut Painter) {
    for (r, colour) in [(HOTSPOT_RADIUS, PAPER), (0.04, INK), (0.02, GOLD)] {
        to.fill(Shape::new().circle(pt(0.0, 0.0), r), colour, 1.0);
    }
}

/// Everything needed to paint one frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub pose: Pose,
    pub heading: f64,
    pub action: Action,
    pub t: f64,
    pub ctx: Context,
}

/// Paints one complete frame. The painter's origin is the front of the cat (see
/// `hotspot_offset`).
pub fn paint_frame(to: &mut Painter, frame: &Frame, coat: Coat) {
    let off = hotspot_offset(frame.heading);
    to.with(pt(-off.x, -off.y), (1.0, 1.0), 0.0, |to| {
        let cat = Cat::build(&frame.pose, frame.heading, coat);
        cat.paint(to);
        paint_effects(to, frame.action, frame.t, &cat, off, &frame.ctx);
        if frame.ctx.loading && frame.action != Action::Loading {
            paint_effects(to, Action::Loading, frame.ctx.clock, &cat, off, &frame.ctx);
        }
    });
}

/// The sitting cat on its own, for the tray and the app icon.
pub fn icon(size: u32, coat: Coat) -> tiny_skia::Pixmap {
    let mut picture = tiny_skia::Pixmap::new(size, size).expect("icon sizes are valid");
    let heading = 0.62 * PI;
    let mut pose = Action::Sit.pose(0.0, &Context::default());
    pose.tail_sway = 0.2;
    let scale = size as f64 / 1.5;
    let mut target = picture.as_mut();
    let mut painter = Painter::new(&mut target, pt(size as f64 * 0.42, size as f64 * 0.87), scale);
    Cat::build(&pose, heading, coat).paint(&mut painter);
    picture
}
