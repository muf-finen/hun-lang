//! The HUN arm: cube6.hun behind the typed safety API (D61).
//!
//! The host follows the API contract: it sends exactly
//! `StepReport::commands`. It treats a waypoint as approved only when the
//! verdict is `Accepted` and every face's command equals the waypoint;
//! anything else (a reject, a hold, a face the program left uncommanded)
//! stops the sequence.

use crate::cube::{FACES, N};
use crate::sim::{Guard, GuardInput, Waypoint};
use hun_interp::safety::{SafetyController, SafetyCore, StepInput, Verdict};

pub const CUBE6: &str = include_str!("cube6.hun");

pub struct HunGuard {
    label: String,
    core: SafetyCore,
    ctl: Option<SafetyController>,
    overruns: u64,
    sensor_names: Vec<(String, String)>,
}

impl HunGuard {
    pub fn new(label: &str, core: SafetyCore) -> HunGuard {
        let sensor_names = FACES.iter().map(|f| (format!("e_{f}"), format!("w_{f}"))).collect();
        HunGuard { label: label.into(), core, ctl: None, overruns: 0, sensor_names }
    }

    pub fn load(label: &str, src: &str) -> Result<HunGuard, String> {
        SafetyCore::load(src).map(|core| HunGuard::new(label, core)).map_err(|e| e.message)
    }
}

impl Drop for HunGuard {
    fn drop(&mut self) {
        if let Some(c) = self.ctl.take() {
            c.close();
        }
    }
}

impl Guard for HunGuard {
    fn name(&self) -> String {
        self.label.clone()
    }

    fn start(&mut self, pose: &Waypoint) -> Result<(), String> {
        if let Some(c) = self.ctl.take() {
            c.close();
        }
        let seeds: Vec<(&str, f64)> = FACES.iter().zip(pose.iter()).map(|(f, v)| (*f, *v)).collect();
        self.ctl = Some(self.core.open(&seeds).map_err(|e| e.message)?);
        self.overruns = 0;
        Ok(())
    }

    fn overruns(&self) -> u64 {
        self.overruns
    }

    fn check(&mut self, input: &GuardInput) -> Result<Waypoint, String> {
        let ctl = self.ctl.as_mut().ok_or("controller not open")?;
        let mut step = StepInput::new();
        for f in 0..N {
            let (e, w) = &self.sensor_names[f];
            step = step.propose(FACES[f], input.proposal[f]).sense(e, input.encoders[f]).sense(w, input.last_steps[f]);
        }
        let r = ctl.step(&step);
        self.overruns = r.overruns_total;
        let why = || {
            let mut parts: Vec<String> = r.lines.clone();
            parts.extend(r.reject_reasons.iter().cloned());
            if !r.missing_sensors.is_empty() {
                parts.push(format!("missing sensors {:?}", r.missing_sensors));
            }
            if let Some(t) = &r.trap {
                parts.push(format!("trap: {t}"));
            }
            if parts.is_empty() {
                "a face was left uncommanded".to_string()
            } else {
                parts.join("; ")
            }
        };
        if r.verdict != Verdict::Accepted {
            return Err(why());
        }
        let mut cmd = [f64::NAN; N];
        for c in &r.commands {
            if let Some(f) = FACES.iter().position(|n| *n == c.joint) {
                cmd[f] = c.value;
            }
        }
        for f in 0..N {
            if !(cmd[f] == input.proposal[f]) {
                return Err(why());
            }
        }
        Ok(cmd)
    }
}
