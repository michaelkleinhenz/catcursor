//! Decides what the cat does and where it stands. The counterpart in the GNOME
//! extension is `extension.js`. Positions grow to the right and down.

use crate::canvas::{pt, Painter, Point};
use crate::cat::{self, Action, Context, Frame, Pose};
use crate::gestures::{Shake, ShakeDetector};
use crate::leash::{Leash, Rect};
use crate::settings::Settings;
use std::f64::consts::{PI, TAU};
use tiny_skia::PixmapMut;

const SIT_AFTER: f64 = 4.0; // seconds without pointer activity
const SLEEP_AFTER: f64 = 4.0; // seconds of lying down
const WALK_AROUND: f64 = 5.0; // radians per second around the pointer
const LOADING_LIMIT: f64 = 15.0; // in case an app never reports it is ready
const MEOW: f64 = 0.9;

/// Milliseconds between two steps while something happens, and at rest.
pub const LIVE_INTERVAL: u32 = 16;
pub const CALM_INTERVAL: u32 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// What the system reports for one step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub pointer: Point,
    /// Left, right, middle.
    pub held: [bool; 3],
    /// A press since the last step, even if the button is up again.
    pub pressed: Option<Button>,
    /// Scrolled since the last step; positive is down.
    pub scroll: Option<f64>,
    /// The screen the pointer is on.
    pub monitor: Option<Rect>,
    /// System volume from 0 to 1, if known.
    pub volume: Option<f64>,
    /// An app is starting.
    pub loading: bool,
}

/// Size of the picture around the front of the cat, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub origin: (i32, i32),
}

pub struct Engine {
    pub settings: Settings,
    /// Size of one logical pixel in the coordinates used for positions.
    pub scale: f64,
    pub german: bool,

    now: f64,
    input: Input,
    action: Action,
    since: f64,
    held_at: f64, // when the held button was last seen down
    pressed: Button,
    dragged: f64,
    ran_off: f64,
    last_active: f64,
    last_move: f64,
    last_draw: f64,
    live_until: f64,
    scroll_until: f64,
    scroll_direction: f64,
    meow_until: f64,
    loading_since: Option<f64>,
    volume: f64,
    stretch_later: bool,

    speed: f64,
    track: Point, // recent movement, for the heading
    heading: f64,
    heading_goal: f64,
    phase: f64,
    roll: f64,
    pose: Option<Pose>,
    shake: ShakeDetector,
    leash: Leash,
}

fn blend(dt: f64, rate: f64) -> f64 {
    1.0 - (-dt * rate).exp()
}

/// The turn from one angle to another, the short way round.
fn turn_between(from: f64, to: f64) -> f64 {
    let d = to - from;
    d.sin().atan2(d.cos())
}

impl Engine {
    pub fn new(settings: Settings, now: f64, pointer: Point) -> Self {
        Engine {
            settings,
            scale: 1.0,
            german: false,
            now,
            input: Input { pointer, ..Default::default() },
            action: Action::Idle,
            since: now,
            held_at: f64::MIN,
            pressed: Button::Left,
            dragged: 0.0,
            ran_off: 0.0,
            last_active: now,
            last_move: f64::MIN,
            last_draw: f64::MIN,
            live_until: now + 0.6,
            scroll_until: f64::MIN,
            scroll_direction: 1.0,
            meow_until: f64::MIN,
            loading_since: None,
            volume: 0.5,
            stretch_later: false,
            speed: 0.0,
            track: Point::default(),
            heading: PI * 0.75,
            heading_goal: PI * 0.75,
            phase: 0.0,
            roll: 0.0,
            pose: None,
            shake: ShakeDetector::default(),
            leash: Leash::default(),
        }
    }

    pub fn action(&self) -> Action {
        self.action
    }

    /// Advances the cat. Returns whether the picture changed.
    pub fn step(&mut self, now: f64, input: Input) -> bool {
        let dt = (now - self.now).clamp(0.001, 0.1);
        self.now = now;
        let (dx, dy) = (input.pointer.x - self.input.pointer.x, input.pointer.y - self.input.pointer.y);
        let moved = dx != 0.0 || dy != 0.0;
        let old = std::mem::replace(&mut self.input, input);
        let held = input.held.contains(&true);
        let released = old.held.iter().zip(input.held).any(|(&was, is)| was && !is);

        self.follow_movement(dx, dy, dt);
        if let Some(direction) = input.scroll {
            if direction != 0.0 {
                self.scroll_direction = direction.signum();
            }
            self.scroll_until = now + 0.38;
        }
        let scrolling = now < self.scroll_until;
        if moved || held || released || scrolling || input.pressed.is_some() {
            self.last_active = now;
        }
        if let Some(volume) = input.volume {
            // The first value only tells where the volume stands.
            if old.volume.is_some() && (volume - self.volume).abs() > 0.002 {
                self.meow_until = now + MEOW;
            }
            self.volume = volume;
        }
        self.loading_since = input.loading.then(|| self.loading_since.unwrap_or(now));

        self.decide(dx, dy, held, scrolling);
        self.keep_distance(dt);
        self.turn(dt);

        // Advance the walk and roll cycles.
        let stride = self.speed / self.unit();
        self.phase += dt * TAU * if self.action == Action::Run {
            (1.6 + stride * 0.05).min(3.4)
        } else {
            (0.8 + stride * 0.35).min(2.8)
        };
        if self.action == Action::Roll {
            if scrolling {
                self.roll += dt * 11.0 * self.scroll_direction;
            } else {
                self.finish_roll(dt);
            }
        }

        let busy = now < self.meow_until || self.is_loading();
        if moved || !self.action.is_resting() || busy {
            self.live_until = self.live_until.max(now + 0.6);
        }
        let wait = match self.action {
            a if a.is_resting() => 0.06,
            Action::Idle | Action::Loading => 0.03,
            _ => 0.012,
        };
        let redraw = now - self.last_draw >= wait;
        if redraw {
            self.advance_pose();
        }
        redraw
    }

    /// Milliseconds until the next step is due.
    pub fn interval(&self) -> u32 {
        if self.now < self.live_until { LIVE_INTERVAL } else { CALM_INTERVAL }
    }

    fn unit(&self) -> f64 {
        self.settings.size * self.scale / cat::HEIGHT
    }

    fn follow_movement(&mut self, dx: f64, dy: f64, dt: f64) {
        let distance = dx.hypot(dy);
        self.speed += (distance / dt - self.speed) * blend(dt, 14.0);
        if distance == 0.0 {
            return;
        }
        self.last_move = self.now;
        let keep = (-distance / (14.0 * self.scale)).exp();
        self.track = pt(self.track.x * keep + dx, self.track.y * keep + dy);
        if self.track.x.hypot(self.track.y) > 7.0 * self.scale {
            self.heading_goal = self.track.y.atan2(self.track.x);
        }
    }

    fn enter(&mut self, action: Action) {
        self.action = action;
        self.since = self.now;
        if let Some(pose) = &mut self.pose {
            // Forget full turns so that nothing unwinds while blending.
            pose.yaw -= (pose.yaw / TAU).round() * TAU;
            pose.pitch -= (pose.pitch / TAU).round() * TAU;
        }
    }

    fn decide(&mut self, dx: f64, dy: f64, held: bool, scrolling: bool) {
        let (now, action) = (self.now, self.action);
        let age = now - self.since;
        let distance = dx.hypot(dy);

        if !held && self.settings.react_to_shake {
            if let Some(shake) = self.shake.feed(now, dx / self.scale, dy / self.scale) {
                self.ran_off = 0.0;
                self.enter(if shake == Shake::Hard { Action::Fall } else { Action::Purr });
                return;
            }
        }
        if let Some(button) = self.input.pressed {
            self.pressed = button;
            self.dragged = 0.0;
            self.enter(match button {
                Button::Left => Action::LeftPaw,
                Button::Right => Action::RightPaw,
                Button::Middle => Action::BothPaws,
            });
            return;
        }
        if held {
            self.dragged += distance;
            if self.dragged > 10.0 * self.scale && action != Action::Drag {
                self.enter(Action::Drag);
            }
            return;
        }

        match action {
            Action::Purr | Action::Fall => {
                // Moving on purpose ends the show early.
                if age > 1.3 {
                    self.ran_off += distance;
                }
                if age < action.duration().unwrap_or(0.0) && self.ran_off < 160.0 * self.scale {
                    return;
                }
                self.last_active = now;
            }
            Action::LeftPaw | Action::RightPaw | Action::BothPaws => {
                if self.animation_time() < action.duration().unwrap_or(0.0) {
                    return;
                }
            }
            Action::Wake if age < 0.9 && self.speed < 60.0 * self.scale => return,
            Action::Roll => return, // ends itself in finish_roll()
            _ => {}
        }

        let quiet = now - self.last_active;
        let rest = self.settings.rest_delay;
        let next = if scrolling {
            self.roll = 0.0;
            Action::Roll
        } else if now - self.last_move < 0.09 {
            self.stretch_later |= matches!(action, Action::Lie | Action::Sleep);
            let threshold = if action == Action::Run { 650.0 } else { 950.0 };
            if self.speed / self.scale > threshold { Action::Run } else { Action::Walk }
        } else if now < self.meow_until {
            Action::Meow
        } else if self.is_loading() {
            Action::Loading
        } else if std::mem::take(&mut self.stretch_later) {
            Action::Wake
        } else if quiet > rest + SLEEP_AFTER {
            Action::Sleep
        } else if quiet > rest {
            Action::Lie
        } else if quiet > SIT_AFTER {
            Action::Sit
        } else {
            Action::Idle
        };
        if next != action {
            self.enter(next);
        }
    }

    fn is_loading(&self) -> bool {
        self.loading_since.is_some_and(|since| self.now - since < LOADING_LIMIT)
    }

    fn finish_roll(&mut self, dt: f64) {
        let turns = self.roll / TAU;
        let goal = TAU * if self.scroll_direction > 0.0 { (turns - 0.05).ceil() } else { (turns + 0.05).floor() };
        let step = dt * 11.0;
        if (goal - self.roll).abs() <= step {
            self.roll = 0.0;
            self.enter(Action::Idle);
        } else {
            self.roll += (goal - self.roll).signum() * step;
        }
    }

    fn turn(&mut self, dt: f64) {
        if !matches!(self.action, Action::Purr | Action::Fall | Action::Roll) {
            self.heading += turn_between(self.heading, self.heading_goal) * blend(dt, 13.0);
        }
    }

    /// While a button is down, its animation waits at the pressed pose.
    fn animation_time(&mut self) -> f64 {
        let age = self.now - self.since;
        let Some(hold) = self.action.hold() else { return age };
        if self.input.held[self.pressed as usize] && age >= hold {
            self.held_at = self.now;
            return hold;
        }
        if self.held_at > self.since { hold + (self.now - self.held_at) } else { age }
    }

    fn advance_pose(&mut self) {
        let dt = (self.now - self.last_draw).clamp(0.001, 0.12);
        self.last_draw = self.now;
        let frame = self.frame();
        let rate = match self.action {
            Action::LeftPaw => 40.0,
            Action::RightPaw | Action::BothPaws => 32.0,
            Action::Fall => 34.0,
            Action::Walk | Action::Run | Action::Roll => 26.0,
            _ => 11.0,
        };
        let goal = self.action.pose(frame.t, &frame.ctx);
        self.pose = Some(self.pose.map_or(goal, |pose| pose.mix(&goal, blend(dt, rate))));
    }

    fn frame(&mut self) -> Frame {
        let t = self.animation_time();
        let ctx = Context {
            phase: self.phase,
            roll: self.roll,
            heading: self.heading,
            clock: self.now % 1000.0,
            age: self.now - self.since,
            volume: self.volume,
            german: self.german,
            loading: self.is_loading(),
        };
        let pose = self.pose.unwrap_or_else(|| self.action.pose(t, &ctx));
        Frame { pose, heading: self.heading, action: self.action, t, ctx }
    }

    /* ---- position ---- */

    /// Where the front of the cat belongs for this pointer position. Without a
    /// distance that is the pointer itself. With one, the cat's body is towed
    /// around, and it is free to turn on the spot.
    pub fn place(&mut self, pointer: Point) -> Point {
        if self.settings.distance <= 0.0 {
            return pointer;
        }
        self.leash.follow(pointer, self.leash_length());
        let (front, unit) = (cat::hotspot_offset(self.heading), self.unit());
        pt(
            self.leash.cat.x + (front.x - cat::BODY.x) * unit,
            self.leash.cat.y + (front.y - cat::BODY.y) * unit,
        )
    }

    /// The middle of the cat's body, for tests.
    pub fn body(&self) -> Point {
        self.leash.cat
    }

    /// From the pointer to the middle of the cat; the setting counts to its fur.
    pub fn leash_length(&self) -> f64 {
        self.settings.distance * self.scale + cat::BODY_RADIUS * self.unit()
    }

    fn keep_distance(&mut self, dt: f64) {
        let Some(monitor) = self.input.monitor.filter(|_| self.settings.distance > 0.0) else { return };
        let (pointer, length) = (self.input.pointer, self.leash_length());
        let bounds = monitor.shrunk(cat::BODY_RADIUS * self.unit());
        if let Some(direction) = self.leash.stay_inside(pointer, length, bounds, WALK_AROUND * dt) {
            self.last_move = self.now;
            self.live_until = self.now + 0.6;
            self.speed = self.speed.max(WALK_AROUND * length);
            self.heading_goal = direction;
        } else if self.now - self.last_move > 0.3 {
            // At rest, the cat watches the pointer.
            let cat = self.leash.cat;
            self.heading_goal = (pointer.y - cat.y).atan2(pointer.x - cat.x);
        }
    }

    /* ---- picture ---- */

    /// The size of the picture at `density` pixels per position unit.
    pub fn canvas(&self, density: f64) -> Canvas {
        let unit = self.unit() * density;
        let side = (cat::EXTENT_SIDE * unit).ceil();
        let up = (cat::EXTENT_UP * unit).ceil();
        Canvas {
            width: 2 * side as u32,
            height: (up + (cat::EXTENT_DOWN * unit).ceil()) as u32,
            origin: (side as i32, up as i32),
        }
    }

    pub fn paint(&mut self, to: &mut PixmapMut, density: f64) {
        let origin = self.canvas(density).origin;
        let frame = self.frame();
        let mut painter = Painter::new(to, pt(origin.0 as f64, origin.1 as f64), self.unit() * density);
        cat::paint_frame(&mut painter, &frame, self.settings.coat);
    }

    /// Half the width of the square marker picture.
    pub fn hotspot_size(&self) -> i32 {
        (cat::HOTSPOT_RADIUS * self.unit()).ceil() as i32 + 1
    }

    pub fn paint_hotspot(&self, to: &mut PixmapMut) {
        let middle = self.hotspot_size() as f64;
        cat::paint_hotspot(&mut Painter::new(to, pt(middle, middle), self.unit()));
    }
}
