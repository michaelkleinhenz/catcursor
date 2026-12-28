//! Renders one frame of every animation: cargo run --example preview -- OUT.png [seconds]

use catcursor::canvas::{pt, Painter};
use catcursor::cat::{paint_frame, Action, Coat, Context, Frame};
use std::f64::consts::{PI, TAU};
use tiny_skia::{Color, Pixmap};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "preview.png".into());
    let now: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1.75);
    const CELL: f64 = 174.0;
    use Action::*;
    let actions = [Walk, Run, LeftPaw, RightPaw, BothPaws, Drag, Roll, Meow, Loading, Purr, Fall, Sleep];
    let mut picture = Pixmap::new(900, 696).expect("the size is valid");
    picture.fill(Color::from_rgba8(235, 235, 232, 255));
    for (block, coat) in [Coat::Black, Coat::Orange].into_iter().enumerate() {
        for (i, action) in actions.into_iter().enumerate() {
            let duration = action.duration();
            let t = match duration {
                _ if action == Sleep => now + 3.0,
                Some(d) => (now % d.max(1.2)).min(d),
                None => now,
            };
            let ctx = Context {
                phase: now * TAU * if action == Run { 2.5 } else { 5.0 / 3.0 },
                roll: now * TAU * 5.0 / 3.0,
                heading: PI * 0.75,
                clock: now,
                age: t,
                volume: 0.5 + 0.4 * (now * 3.5).sin(),
                german: block == 1,
                loading: false,
            };
            let x = (i % 6) as f64 * 150.0 + 45.0;
            let y = (block * 2 + i / 6) as f64 * CELL + 129.0;
            let frame = Frame { pose: action.pose(t, &ctx), heading: ctx.heading, action, t, ctx };
            let mut target = picture.as_mut();
            paint_frame(&mut Painter::new(&mut target, pt(x, y), 50.0), &frame, coat);
        }
    }
    picture.save_png(out).expect("the picture can be written");
}
