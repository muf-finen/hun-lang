//! The cube robot demo's HUN arm in inline mode (`cube_robot --inline`):
//! every scenario must end exactly as it does through the worker
//! controller. New test file, appended under the owner's approval for
//! append-only new tests in tests/.

// The example's modules are shared with this test; not every item is used here.
#![allow(dead_code)]

#[path = "../examples/cube_robot/cube.rs"]
mod cube;
#[path = "../examples/cube_robot/experiment.rs"]
mod experiment;
#[path = "../examples/cube_robot/hun_guard.rs"]
mod hun_guard;
#[path = "../examples/cube_robot/rust_guard.rs"]
mod rust_guard;
#[path = "../examples/cube_robot/sim.rs"]
mod sim;

use hun_guard::{HunGuard, InlineHunGuard, CUBE6};
use hun_interp::safety::SafetyCore;
use sim::{build_case, run, Guard, RunResult, Scenario};

/// `src` with a 10 s reflex deadline instead of 20 ms. A session drops the
/// commands of a late round (D86), so on a busy machine one round that the OS
/// held up for 20 ms ended a scenario early and failed these tests. What a
/// late round does is tested in tests/session_overrun_hold.rs.
fn without_deadline_pressure(src: &str) -> String {
    assert_eq!(src.matches("deadline 0.02s").count(), 1, "the program's reflex deadline changed");
    src.replace("deadline 0.02s", "deadline 10.0s")
}

fn summary(r: &RunResult) -> String {
    format!(
        "{} sent={} bad={} off_plan={} lost={} checks={}",
        r.outcome.label(),
        r.sent,
        r.bad_sent,
        r.off_plan,
        r.lost_steps,
        r.check_times.len()
    )
}

#[test]
fn inline_hun_arm_ends_every_scenario_like_the_worker_arm() {
    let core = SafetyCore::load(&without_deadline_pressure(CUBE6)).expect("cube6.hun passes the gate");
    let zero: Vec<(&str, f64)> = cube::FACES.iter().map(|f| (*f, 0.0)).collect();
    for &scenario in &Scenario::ALL {
        let case = build_case(scenario, 1);
        let mut worker = HunGuard::new("hun", core.clone());
        let by_worker = run(&case, Some(&mut worker as &mut dyn Guard));
        let by_inline = core
            .run_inline(&zero, |ctl| {
                let mut g = InlineHunGuard::new(ctl);
                run(&case, Some(&mut g as &mut dyn Guard))
            })
            .expect("run_inline");
        assert_eq!(summary(&by_worker), summary(&by_inline), "{}", scenario.name());
    }
}
