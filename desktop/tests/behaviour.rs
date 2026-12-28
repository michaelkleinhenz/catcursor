//! Plays pointer input to the engine and checks what the cat does.

use catcursor::canvas::{pt, Point};
use catcursor::cat::Action::{self, *};
use catcursor::engine::{Button, Engine, Input, CALM_INTERVAL, LIVE_INTERVAL};
use catcursor::leash::Rect;
use catcursor::settings::Settings;
use tiny_skia::Pixmap;

const SCREEN: Rect = Rect { left: 0.0, top: 0.0, right: 1280.0, bottom: 800.0 };

struct Session {
    engine: Engine,
    now: f64,
    input: Input,
    seen: Vec<Action>,
}

impl Session {
    fn new(change: impl FnOnce(&mut Settings)) -> Self {
        let mut settings = Settings::default();
        settings.distance = 0.0;
        change(&mut settings);
        let input = Input { pointer: pt(640.0, 400.0), monitor: Some(SCREEN), volume: Some(0.3), ..Default::default() };
        let mut s = Session { engine: Engine::new(settings, 0.0, input.pointer), now: 0.0, input, seen: vec![] };
        s.wait(0.2);
        s.seen.clear();
        s
    }

    fn step(&mut self, dt: f64) {
        self.now += dt;
        self.engine.place(self.input.pointer);
        self.engine.step(self.now, self.input);
        self.engine.place(self.input.pointer);
        self.input.pressed = None;
        self.input.scroll = None;
        if self.seen.last() != Some(&self.engine.action()) {
            self.seen.push(self.engine.action());
        }
    }

    fn wait(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end {
            self.step(self.engine.interval() as f64 / 1000.0);
        }
    }

    fn path(&mut self, points: impl IntoIterator<Item = Point>) {
        for p in points {
            self.input.pointer = p;
            self.step(0.016);
        }
    }

    fn click(&mut self, button: Button, seconds: f64) {
        self.input.pressed = Some(button);
        self.input.held[button as usize] = seconds > 0.0;
        self.step(0.016);
        self.wait(seconds);
        self.input.held = [false; 3];
        self.wait(1.0);
    }

    fn gap(&self) -> f64 {
        let (p, c) = (self.input.pointer, self.engine.body());
        (p.x - c.x).hypot(p.y - c.y) - self.engine.leash_length() + self.engine.settings.distance
    }
}

#[test]
fn walks_slowly_and_runs_fast() {
    let mut s = Session::new(|_| {});
    s.path((0..40).map(|i| pt(300.0 + i as f64 * 4.0, 400.0)));
    s.seen.clear();
    s.path((0..40).map(|i| pt(456.0 + i as f64 * 4.0, 400.0)));
    assert_eq!(s.seen, [Walk]);
    s.path((0..20).map(|i| pt(620.0 + i as f64 * 25.0, 400.0)));
    assert_eq!(s.engine.action(), Run);
}

#[test]
fn every_button_has_its_move() {
    for (button, action) in [(Button::Left, LeftPaw), (Button::Right, RightPaw), (Button::Middle, BothPaws)] {
        for seconds in [0.0, 0.06, 0.8] {
            let mut s = Session::new(|_| {});
            s.click(button, seconds);
            assert_eq!(s.seen, [action, Idle], "{button:?} held for {seconds} s");
        }
    }
}

#[test]
fn held_button_keeps_the_paw_down_and_dragging_stretches() {
    let mut s = Session::new(|_| {});
    s.input.pressed = Some(Button::Left);
    s.input.held[0] = true;
    s.wait(3.0);
    assert_eq!(s.seen, [LeftPaw]);
    s.path((0..20).map(|i| pt(640.0 - i as f64 * 4.0, 400.0)));
    assert_eq!(s.engine.action(), Drag);
}

#[test]
fn scrolling_rolls_until_upright() {
    for direction in [1.0, -1.0] {
        let mut s = Session::new(|_| {});
        for _ in 0..8 {
            s.input.scroll = Some(direction);
            s.wait(0.09);
        }
        assert_eq!(s.engine.action(), Roll);
        s.wait(1.5);
        assert_eq!(s.seen, [Roll, Idle]);
    }
}

#[test]
fn shaking_purrs_or_falls() {
    let mut s = Session::new(|_| {});
    s.path((0..75).map(|i| pt(640.0 + 45.0 * (i as f64 * 0.5).sin(), 400.0)));
    assert!(s.seen.contains(&Purr) && !s.seen.contains(&Fall), "{:?}", s.seen);

    let shake = |i: i32| pt(640.0 + 190.0 * (i as f64 * 0.75).sin(), 400.0);
    let mut s = Session::new(|_| {});
    s.path((0..45).map(shake));
    assert!(s.seen.contains(&Fall) && !s.seen.contains(&Purr), "{:?}", s.seen);

    let mut s = Session::new(|settings| settings.react_to_shake = false);
    s.path((0..45).map(shake));
    assert!(!s.seen.contains(&Fall) && !s.seen.contains(&Purr), "{:?}", s.seen);
}

#[test]
fn ordinary_waves_are_no_shake() {
    let mut s = Session::new(|_| {});
    s.path((0..150).map(|i| pt(200.0 + i as f64 * 3.0, 400.0 + 60.0 * (i as f64 / 9.0).sin())));
    assert!(!s.seen.contains(&Purr) && !s.seen.contains(&Fall), "{:?}", s.seen);
}

#[test]
fn volume_and_starting_apps() {
    let mut s = Session::new(|_| {});
    s.input.volume = Some(0.8);
    s.wait(1.5);
    assert_eq!(s.seen, [Meow, Idle]);
    s.seen.clear();
    s.input.loading = true;
    s.wait(1.0);
    assert_eq!(s.seen, [Loading]);
    s.wait(20.0); // an app that never reports it is ready
    assert_ne!(s.engine.action(), Loading);
}

#[test]
fn volume_wakes_a_sleeping_cat() {
    let mut s = Session::new(|settings| settings.rest_delay = 6.0);
    s.wait(12.0);
    s.seen.clear();
    s.input.volume = Some(0.9);
    s.wait(2.0);
    assert_eq!(s.seen, [Meow, Sleep]);
}

#[test]
fn rests_and_wakes_up() {
    let mut s = Session::new(|settings| settings.rest_delay = 6.0);
    s.wait(12.0);
    assert_eq!(s.seen, [Idle, Sit, Lie, Sleep]);
    assert_eq!(s.engine.interval(), CALM_INTERVAL);
    s.seen.clear();
    s.path([pt(641.0, 401.0), pt(644.0, 402.0)]);
    assert_eq!(s.engine.interval(), LIVE_INTERVAL);
    s.wait(1.6);
    assert_eq!(s.seen, [Walk, Wake, Idle]);
}

#[test]
fn keeps_its_distance_and_stays_on_screen() {
    let mut s = Session::new(|settings| settings.distance = 40.0);
    let corners = [pt(1.0, 1.0), pt(1279.0, 1.0), pt(1279.0, 799.0), pt(1.0, 799.0), pt(640.0, 400.0)];
    for corner in corners {
        let from = s.input.pointer;
        s.path((1..=50).map(|i| {
            let k = i as f64 / 50.0;
            pt(from.x + (corner.x - from.x) * k, from.y + (corner.y - from.y) * k)
        }));
        assert!((s.gap() - 40.0).abs() < 0.01, "gap {} at {corner:?}", s.gap());
        s.wait(1.5);
        assert!((s.gap() - 40.0).abs() < 0.01, "gap {} at {corner:?}", s.gap());
        assert!(SCREEN.shrunk(20.0).contains(s.engine.body()), "{:?} at {corner:?}", s.engine.body());
    }
}

#[test]
fn nothing_is_cut_off() {
    // Every animation in every direction must leave the border of its picture
    // untouched.
    let mut s = Session::new(|settings| settings.rest_delay = 5.0);
    let canvas = s.engine.canvas(1.0);
    let check = |s: &mut Session| {
        let mut picture = Pixmap::new(canvas.width, canvas.height).unwrap();
        s.engine.paint(&mut picture.as_mut(), 1.0);
        let (w, h) = (canvas.width as usize, canvas.height as usize);
        let clear = |x: usize, y: usize| picture.pixels()[y * w + x].alpha() == 0;
        assert!((0..w).all(|x| clear(x, 0) && clear(x, h - 1)), "{:?}", s.engine.action());
        assert!((0..h).all(|y| clear(0, y) && clear(w - 1, y)), "{:?}", s.engine.action());
    };
    for direction in 0..16 {
        let (sin, cos) = (direction as f64 * std::f64::consts::TAU / 16.0).sin_cos();
        for speed in [5.0, 24.0] {
            for i in 0..20 {
                s.path([pt(640.0 + cos * i as f64 * speed, 400.0 + sin * i as f64 * speed)]);
                check(&mut s);
            }
        }
        s.input.volume = Some(if direction % 2 == 0 { 1.0 } else { 0.1 });
        for _ in 0..400 {
            s.wait(0.03);
            check(&mut s);
        }
    }
}

#[test]
fn settings_survive_a_round_trip_and_damage() {
    let mut settings = Settings::parse("coat = orange\nsize=96\ndistance = 40\nreact_to_shake = false\n");
    assert_eq!((settings.size, settings.distance, settings.react_to_shake), (96.0, 40.0, false));
    assert_eq!(Settings::parse(&settings.to_text()), settings);
    settings = Settings::parse("size = NaN\ncoat = plaid\n\u{0}\nrest_delay = -5\nsize\n");
    assert_eq!(settings, Settings { rest_delay: 5.0, ..Settings::default() });
}
