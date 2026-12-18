//! The comparison guard: the same checks as cube6.hun, written by hand
//! in plain Rust, the way a careful engineer would write them.
//!
//! `Variant::Correct` is the arm compared against HUN. The other
//! variants each carry one realistic one-line mistake. They exist for
//! the side experiment in the README ("what if the guard has a bug"):
//! all of them compile without a warning.

use crate::cube::{adjacent, FACES, N, QUARTER};
use crate::sim::{misalign, Guard, GuardInput, Waypoint, ACCEL, ALIGN_TOL, LIMIT, RATE, TRACK_TOL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Correct,
    /// No check at all for the `up` face: its waypoint is passed through.
    SkipChecksOnUp,
    /// Copy-paste: the `up` waypoint is written to the `right` face.
    WrongFace,
    /// The range (cable limit) check was deleted.
    NoRangeCheck,
    /// The speed check was deleted.
    NoSpeedCheck,
    /// Range check written as `v < lo || v > hi`: NaN compares false and passes.
    NanSlipsThrough,
    /// Speed check written as `step > RATE`, forgetting negative steps.
    OneSidedSpeed,
    /// Copy-paste: the neighbour check reads the moving face's own encoder.
    NeighbourTypo,
}

pub struct RustGuard {
    variant: Variant,
    last: Waypoint,
}

impl RustGuard {
    pub fn new(variant: Variant) -> RustGuard {
        RustGuard { variant, last: [0.0; N] }
    }
}

fn aligned(q: f64) -> bool {
    q.abs() <= 3.0 * QUARTER + ALIGN_TOL && misalign(q) <= ALIGN_TOL
}

impl Guard for RustGuard {
    fn name(&self) -> String {
        match self.variant {
            Variant::Correct => "rust_guard".into(),
            v => format!("rust_guard[{v:?}]"),
        }
    }

    fn start(&mut self, pose: &Waypoint) -> Result<(), String> {
        for f in 0..N {
            if !(pose[f].is_finite() && pose[f] >= -LIMIT && pose[f] <= LIMIT) {
                return Err(format!("bad start pose for {}", FACES[f]));
            }
        }
        self.last = *pose;
        Ok(())
    }

    fn check(&mut self, input: &GuardInput) -> Result<Waypoint, String> {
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
            if self.variant == Variant::SkipChecksOnUp && f == 0 {
                continue;
            }
            let in_range = match self.variant {
                Variant::NanSlipsThrough => !(v < -LIMIT || v > LIMIT),
                Variant::NoRangeCheck => true,
                _ => v.is_finite() && v >= -LIMIT && v <= LIMIT,
            };
            if !in_range {
                return Err(format!("{}: target {v} outside limits", FACES[f]));
            }
            let too_fast = match self.variant {
                Variant::NoSpeedCheck => false,
                Variant::OneSidedSpeed => step[f] > RATE + 1e-9,
                Variant::NanSlipsThrough => step[f].abs() > RATE + 1e-9,
                _ => !(step[f].abs() <= RATE + 1e-9),
            };
            if too_fast {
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
        let moving: Vec<usize> = (0..N).filter(|&f| step[f].abs() > 1e-6).collect();
        for &f in &moving {
            if self.variant == Variant::SkipChecksOnUp && f == 0 {
                continue;
            }
            for g in 0..N {
                if !adjacent(f, g) {
                    continue;
                }
                let neighbour = if self.variant == Variant::NeighbourTypo { input.encoders[f] } else { input.encoders[g] };
                if !aligned(neighbour) {
                    return Err(format!("{} moves while {} is off a quarter turn", FACES[f], FACES[g]));
                }
                if moving.contains(&g) {
                    return Err(format!("{} and {} commanded together", FACES[f], FACES[g]));
                }
            }
        }
        let mut cmd = *p;
        if self.variant == Variant::WrongFace {
            cmd[3] = p[0];
            cmd[0] = self.last[0];
        }
        self.last = cmd;
        Ok(cmd)
    }
}
