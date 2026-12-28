//! Recognises shaking from pointer movement.

const WINDOW: f64 = 0.75; // seconds
const MIN_SWING: f64 = 18.0; // distance between two turning points
const HARD_SPEED: f64 = 1700.0; // per second

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shake {
    Gentle,
    Hard,
}

struct Turn {
    time: f64,
    travel: f64,
    took: f64,
}

#[derive(Default)]
struct Axis {
    sign: f64,
    travel: f64,
    since: f64,
    turns: Vec<Turn>,
}

#[derive(Default)]
pub struct ShakeDetector {
    axes: [Axis; 2],
    started: Option<f64>,
    quiet_until: f64,
}

impl ShakeDetector {
    pub fn feed(&mut self, now: f64, dx: f64, dy: f64) -> Option<Shake> {
        if now < self.quiet_until {
            return None;
        }
        for (axis, d) in self.axes.iter_mut().zip([dx, dy]) {
            if d != 0.0 {
                if d.signum() != axis.sign {
                    if axis.travel >= MIN_SWING {
                        let took = (now - axis.since).max(0.008);
                        axis.turns.push(Turn { time: now, travel: axis.travel, took });
                    }
                    axis.sign = d.signum();
                    axis.travel = 0.0;
                    axis.since = now;
                }
                axis.travel += d.abs();
            }
            axis.turns.retain(|t| now - t.time < WINDOW);
        }

        let [a, b] = &self.axes;
        let turns = if b.turns.len() > a.turns.len() { &b.turns } else { &a.turns };
        if turns.len() < 4 {
            self.started = None;
            return None;
        }
        let started = *self.started.get_or_insert(now);
        let travel: f64 = turns.iter().map(|t| t.travel).sum();
        let took: f64 = turns.iter().map(|t| t.took).sum();
        let result = if turns.len() >= 5 && travel / took > HARD_SPEED {
            Shake::Hard
        } else if now - started > 0.45 {
            Shake::Gentle
        } else {
            return None;
        };
        *self = ShakeDetector { quiet_until: now + 1.5, ..Default::default() };
        Some(result)
    }
}
