//! Phase 1b Rust guard (PHASE1B_PLAN.md): the checks of the phase 1
//! correct guard, written stand-alone with its own constants and an
//! explicit neighbour table, as an engineer would ship it. The mutation
//! experiment edits this file's source, so it has no mistake switches.
//!
//! With `timed`, it also refuses a step whose check starts sooner than
//! 1.5 ms after the previous check started, by its own monotonic clock.
//! That is how HUN's D67 clock measures it too. A refused step ends the
//! run, so in this demo the previous check is always an accepted one.

use crate::cube::{FACES, N, QUARTER};
use crate::sim::{Guard, GuardInput, Waypoint};
use std::time::{Duration, Instant};

const LIMIT: f64 = 4.8;
const RATE: f64 = 0.1;
const ACCEL: f64 = 0.04;
const ALIGN_TOL: f64 = 0.05;
const TRACK_TOL: f64 = 0.15;
const MIN_PERIOD: Duration = Duration::from_micros(1500);

/// The four faces next to each face, in FACES order (up, down, left,
/// right, front, back). Opposite faces never touch.
const NEIGHBOURS: [[usize; 4]; N] = [[2, 3, 4, 5], [2, 3, 4, 5], [0, 1, 4, 5], [0, 1, 4, 5], [0, 1, 2, 3], [0, 1, 2, 3]];

fn misalign(q: f64) -> f64 {
    (q - (q / QUARTER).round() * QUARTER).abs()
}

fn aligned(q: f64) -> bool {
    q.abs() <= 3.0 * QUARTER + ALIGN_TOL && misalign(q) <= ALIGN_TOL
}

pub struct RustGuardV2 {
    last: Waypoint,
    timed: bool,
    epoch: Instant,
    last_time: Option<Duration>,
}

impl RustGuardV2 {
    pub fn new(timed: bool) -> RustGuardV2 {
        RustGuardV2 { last: [0.0; N], timed, epoch: Instant::now(), last_time: None }
    }
}

impl Guard for RustGuardV2 {
    fn name(&self) -> String {
        "rust_guard_v2".into()
    }

    fn start(&mut self, pose: &Waypoint) -> Result<(), String> {
        for f in 0..N {
            if !(pose[f].is_finite() && pose[f] >= -LIMIT && pose[f] <= LIMIT) {
                return Err(format!("bad start pose for {}", FACES[f]));
            }
        }
        self.last = *pose;
        self.last_time = None;
        Ok(())
    }

    fn check(&mut self, input: &GuardInput) -> Result<Waypoint, String> {
        if self.timed {
            let now = self.epoch.elapsed();
            if let Some(t) = self.last_time {
                if now - t < MIN_PERIOD {
                    return Err(format!("step {:?} after the previous one", now - t));
                }
            }
            self.last_time = Some(now);
        }
        let p = input.proposal;
        for f in 0..N {
            if !input.encoders[f].is_finite() || !input.last_steps[f].is_finite() {
                return Err(format!("{}: no encoder or controller reading", FACES[f]));
            }
        }
        let mut step = [0.0; N];
        for f in 0..N {
            let v = p[f];
            step[f] = v - self.last[f];
            if !(v.is_finite() && v >= -LIMIT && v <= LIMIT) {
                return Err(format!("{}: target {v} outside limits", FACES[f]));
            }
            if !(step[f].abs() <= RATE + 1e-9) {
                return Err(format!("{}: step {:.3} over speed", FACES[f], step[f]));
            }
            let track = input.encoders[f] - self.last[f];
            if track.abs() > TRACK_TOL {
                return Err(format!("{}: tracking error {track:.3}", FACES[f]));
            }
            let acc = step[f] - input.last_steps[f];
            if acc.abs() > ACCEL {
                return Err(format!("{}: acceleration {acc:.3}", FACES[f]));
            }
        }
        for f in 0..N {
            if step[f].abs() <= 1e-6 {
                continue;
            }
            for &g in &NEIGHBOURS[f] {
                if !aligned(input.encoders[g]) {
                    return Err(format!("{} moves while {} is off a quarter turn", FACES[f], FACES[g]));
                }
                if step[g].abs() > 1e-6 {
                    return Err(format!("{} and {} commanded together", FACES[f], FACES[g]));
                }
            }
        }
        self.last = *p;
        Ok(*p)
    }
}
