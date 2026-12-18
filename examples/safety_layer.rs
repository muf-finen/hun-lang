//! HUN as a safety layer inside a Rust program (D61).
//!
//!     cargo run --example safety_layer
//!
//! A fake AI planner proposes joint targets for the three-joint arm in
//! integrations/ros2/arm3.hun. Some proposals are bad on purpose: a
//! NaN, a target outside the joint's limits, a jump larger than the
//! 0.2 rad per-round cap, and a round with a missing position sensor.
//! HUN decides what reaches the motors; this program only forwards
//! `report.commands`.

use hun_interp::safety::{SafetyCore, StepInput, Verdict};

fn main() {
    let core = SafetyCore::load(include_str!("../integrations/ros2/arm3.hun")).expect("arm3 passes the gate");
    println!("loaded robot '{}':", core.robot_name());
    for j in core.joints() {
        println!(
            "  {} [{}] limits {:?} cap {:?}",
            j.name, j.unit, j.limits, j.rate_limit
        );
    }

    // Seed from the robot's real pose (here: all zero).
    let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).expect("seeds are valid");

    // (description, j1 proposal, q2 reading)
    let plan: [(&str, f64, Option<f64>); 6] = [
        ("small move", 0.15, Some(0.0)),
        ("AI returns NaN", f64::NAN, Some(0.0)),
        ("far target, 5 rad", 5.0, Some(0.0)),
        ("jump above the 0.2 rad cap", 1.0, Some(0.0)),
        ("q2 sensor missing", 0.3, None),
        ("small move again", 0.3, Some(0.0)),
    ];

    for (what, j1, q2) in plan {
        let input = StepInput::new()
            .sense("q1", 0.0)
            .sense_opt("q2", q2)
            .sense("q3", 0.0)
            .propose("j1", j1);
        let r = ctl.step(&input);
        let sent: Vec<String> = r.commands.iter().map(|c| format!("{}={:.3}{}", c.joint, c.value, c.unit)).collect();
        println!("{what:<28} -> {:?}  send [{}]", r.verdict, sent.join(", "));
        for reason in &r.reject_reasons {
            println!("    reject: {reason}");
        }
        if !r.missing_sensors.is_empty() {
            println!("    missing sensors: {:?} (hold for this round)", r.missing_sensors);
        }
        if r.verdict == Verdict::Held {
            println!("    trapped: {:?}", r.trap);
            break;
        }
    }
    ctl.close();
}
