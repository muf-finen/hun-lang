//! The HUN arm: cube6.hun behind the typed safety API (D61).
//!
//! The host follows the API contract: it sends exactly
//! `StepReport::commands`. It treats a waypoint as approved only when the
//! verdict is `Accepted` and every face's command equals the waypoint;
//! anything else (a reject, a hold, a face the program left uncommanded)
//! stops the sequence.

use crate::cube::{FACES, N};
use crate::sim::{Guard, GuardInput, Waypoint};
use hun_interp::safety::{InlineController, SafetyController, SafetyCore, StepInput, StepReport, Verdict};

pub const CUBE6: &str = include_str!("cube6.hun");

pub struct HunGuard {
    label: String,
    core: SafetyCore,
    ctl: Option<SafetyController>,
    overruns: u64,
    sensor_names: Vec<(String, String)>,
    /// Send the phase 1b `corr` sensor (programs that declare it).
    corr: bool,
}

impl HunGuard {
    pub fn new(label: &str, core: SafetyCore) -> HunGuard {
        HunGuard { label: label.into(), core, ctl: None, overruns: 0, sensor_names: sensor_names(), corr: false }
    }

    pub fn load(label: &str, src: &str) -> Result<HunGuard, String> {
        SafetyCore::load(src).map(|core| HunGuard::new(label, core)).map_err(|e| e.message)
    }

    /// A phase 1b program, which also declares the `corr` sensor.
    pub fn new_v2(label: &str, core: SafetyCore) -> HunGuard {
        let mut g = HunGuard::new(label, core);
        g.corr = true;
        g
    }

    pub fn load_v2(label: &str, src: &str) -> Result<HunGuard, String> {
        SafetyCore::load(src).map(|core| HunGuard::new_v2(label, core)).map_err(|e| e.message)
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
        let r = ctl.step(&step_input(&self.sensor_names, self.corr, input));
        self.overruns = r.overruns_total;
        judge(input, &r)
    }
}

/// The same HUN arm, stepped inline: the run loop and the HUN rounds share
/// one thread (`SafetyCore::run_inline`), so a check is a plain call.
/// `start` restarts with `InlineController::reopen`.
pub struct InlineHunGuard<'c, 'p> {
    ctl: &'c mut InlineController<'p>,
    overruns: u64,
    sensor_names: Vec<(String, String)>,
    corr: bool,
}

impl<'c, 'p> InlineHunGuard<'c, 'p> {
    pub fn new(ctl: &'c mut InlineController<'p>) -> Self {
        InlineHunGuard { ctl, overruns: 0, sensor_names: sensor_names(), corr: false }
    }

    /// A phase 1b program, which also declares the `corr` sensor.
    pub fn new_v2(ctl: &'c mut InlineController<'p>) -> Self {
        InlineHunGuard { corr: true, ..InlineHunGuard::new(ctl) }
    }
}

impl Guard for InlineHunGuard<'_, '_> {
    fn name(&self) -> String {
        "hun".into()
    }

    fn start(&mut self, pose: &Waypoint) -> Result<(), String> {
        let seeds: Vec<(&str, f64)> = FACES.iter().zip(pose.iter()).map(|(f, v)| (*f, *v)).collect();
        self.ctl.reopen(&seeds).map_err(|e| e.message)?;
        self.overruns = 0;
        Ok(())
    }

    fn overruns(&self) -> u64 {
        self.overruns
    }

    fn check(&mut self, input: &GuardInput) -> Result<Waypoint, String> {
        let r = self.ctl.step(&step_input(&self.sensor_names, self.corr, input));
        self.overruns = r.overruns_total;
        judge(input, &r)
    }
}

fn sensor_names() -> Vec<(String, String)> {
    FACES.iter().map(|f| (format!("e_{f}"), format!("w_{f}"))).collect()
}

fn step_input(sensor_names: &[(String, String)], corr: bool, input: &GuardInput) -> StepInput {
    let mut step = StepInput::new();
    for f in 0..N {
        let (e, w) = &sensor_names[f];
        step = step.propose(FACES[f], input.proposal[f]).sense(e, input.encoders[f]).sense(w, input.last_steps[f]);
    }
    if corr {
        step = step.sense("corr", if input.corr { 1.0 } else { 0.0 });
    }
    step
}

/// Approve only an `Accepted` round whose commands equal the waypoint.
fn judge(input: &GuardInput, r: &StepReport) -> Result<Waypoint, String> {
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
