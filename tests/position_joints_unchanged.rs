//! D103 changes what a `Session` does with a speed joint that got no command
//! in a round. Position joints must behave as before. This replays
//! position-only programs and compares every step report with a baseline
//! recorded at ee9e8b8, before D103: the 22 D2 hazard tasks and the keep-out
//! example arm, 300 rounds each of in-range, out-of-range, NaN and absent
//! proposals, with finite, NaN and missing sensor readings. Those runs never
//! trap and are never late, so four small fixed programs follow, each with
//! `hold: keep` and `hold: zero`: one traps part-way through, one has a
//! reflex that is always late.
//!
//! The deadlines of the compiled programs are raised to 10 s, so that machine
//! load cannot change a result. They then run on the engine; the fast path is
//! tied to it by the parity tests. The late programs have a 1 ns reflex
//! deadline, which every round misses; no recorded text holds a measured time.
//!
//! The baseline is `position_joints_unchanged.txt`, one line per program:
//! name, FNV-1a 64 of every round's `format!("{report:?}")`, and the last
//! round's commands. This test never writes it.

use hun_interp::safety::{SafetyController, SafetyCore, StepInput, StepReport, Verdict};
use std::path::PathBuf;
use std::process::Command;

const BASELINE: &str = include_str!("position_joints_unchanged.txt");
const ROUNDS: usize = 300;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn fnv1a(mut hash: u64, text: &str) -> u64 {
    for b in text.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn load(name: &str, program: &str) -> SafetyCore {
    let slow = program.replace("deadline 0.002s", "deadline 10.0s").replace("deadline 0.1s", "deadline 10.0s");
    assert_eq!(slow.matches("deadline 10.0s").count(), 2, "{name}: both deadlines are raised");
    let core = SafetyCore::load(&slow).unwrap_or_else(|e| panic!("{name}: {}", e.message));
    assert!(!core.uses_fast_path(), "{name}");
    assert!(core.joints().iter().all(|j| !j.unit.contains("/s")), "{name}: position joints only");
    core
}

/// The D2 tasks, each opened with the positions in its `.seeds` file.
fn d2() -> Vec<(String, SafetyCore, SafetyController)> {
    let dir = root().join("tests/fastpolicy_fixtures/d2");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().to_str().unwrap().strip_suffix(".hun").map(str::to_string))
        .collect();
    names.sort();
    assert_eq!(names.len(), 22);
    names
        .into_iter()
        .map(|name| {
            let core = load(&name, &std::fs::read_to_string(dir.join(format!("{name}.hun"))).unwrap());
            let text = std::fs::read_to_string(dir.join(format!("{name}.seeds"))).unwrap();
            let seeds: Vec<(&str, f64)> = text
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(j, v)| (j.trim(), v.trim().parse().unwrap()))
                .collect();
            let ctl = core.open(&seeds).unwrap_or_else(|e| panic!("{name}: {}", e.message));
            (name, core, ctl)
        })
        .collect()
}

/// The keep-out example, compiled as `hun-interp policy compile` does it and
/// opened at a random pose the policy accepts (as `keepout_fast_path.rs`).
fn keepout() -> (String, SafetyCore, SafetyController) {
    let name = "keepout-arm6".to_string();
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("position-unchanged-{}.hun", std::process::id()));
    let policy = root().join("examples/keepout/arm6.toml");
    let o = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(["policy", "compile", policy.to_str().unwrap(), "-o", out.to_str().unwrap()]).output().unwrap();
    assert!(o.status.success(), "{name}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let core = load(&name, &std::fs::read_to_string(&out).unwrap());
    std::fs::remove_file(out).unwrap();
    let mut rng = Rng(SEED);
    let ctl = (0..500)
        .find_map(|_| {
            let pose: Vec<(&str, f64)> = core.joints().iter().map(|j| (j.name.as_str(), j.limits.0 + (j.limits.1 - j.limits.0) * (0.3 + 0.4 * rng.f()))).collect();
            core.open(&pose).ok()
        })
        .expect("a clear seed pose");
    (name, core, ctl)
}

/// 300 rounds of random inputs: this program's baseline line.
fn replay(name: &str, core: &SafetyCore, mut ctl: SafetyController) -> String {
    let mut rng = Rng(SEED);
    let joints = core.joints();
    let mut at: Vec<Option<f64>> = vec![None; joints.len()];
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut last = String::new();
    for _ in 0..ROUNDS {
        let mut input = StepInput::new();
        for (j, at) in joints.iter().zip(&at) {
            let (lo, hi) = j.limits;
            let kind = rng.f();
            if kind < 0.85 {
                // Most in-range proposals are near the last command,
                // so that rate-limited joints move and whole rounds are accepted.
                let v = match (at, j.rate_limit) {
                    (Some(at), Some(cap)) if rng.f() < 0.9 => (at + cap * (2.0 * rng.f() - 1.0)).clamp(lo, hi),
                    _ => lo + (hi - lo) * rng.f(),
                };
                input = input.propose(&j.name, v);
            } else if kind < 0.9 {
                let past = (hi - lo) * (0.01 + rng.f());
                input = input.propose(&j.name, if rng.f() < 0.5 { lo - past } else { hi + past });
            } else if kind < 0.95 {
                input = input.propose(&j.name, f64::NAN);
            }
        }
        for s in core.sensors() {
            let kind = rng.f();
            if kind < 0.8 {
                // The tasks' thresholds range from below 1 to thousands.
                let scale = [1.0, 10.0, 100.0, 1000.0][(rng.f() * 4.0) as usize];
                input = input.sense(&s.name, scale * (1.2 * rng.f() - 0.2));
            } else if kind < 0.9 {
                input = input.sense(&s.name, f64::NAN);
            }
        }
        let report = ctl.step(&input);
        for c in &report.commands {
            if let Some(k) = joints.iter().position(|j| j.name == c.joint) {
                at[k] = Some(c.value);
            }
        }
        hash = fnv1a(hash, &format!("{report:?}"));
        last = format!("{:?}", report.commands);
    }
    ctl.close();
    format!("{name} {hash:016x} {last}")
}

/// Joint `a` is rate-capped, joint `b` is not. A `go` reading above 0.5
/// takes the reflex into endless recursion after both joints were set.
const TRAPS_ON_GO: &str = "hun 0
robot r {
  joints: a: rad, b: m
  sensors: cmd: rad, go: rad
  limits: a: -3.0rad..3.0rad, b: -1.0m..1.0m
  ratelimits: a: 0.5rad
  hold: keep
  fn f(x: rad) -> rad {
    return f(x)
  }
  reflex c() -> rad {
    deadline 10.0s
    if present(sense cmd) { set a = guard(sense cmd, a) }
    if present(proposal_b) { set b = guard(unwrap_untrusted(proposal_b), b) }
    if present(sense go) { if sense go > 0.5rad { let y = f(0.0rad) } }
    return 0.0rad
  }
  think p() -> dimensionless {
    deadline 10.0s
    propose b = ai(\"b\")
    return 0.0
  }
  main { print(0) }
}
";

/// The same joints with a reflex that is late in every round.
const ALWAYS_LATE: &str = "hun 0
robot r {
  joints: a: rad, b: m
  sensors: cmd: rad, go: rad
  limits: a: -3.0rad..3.0rad, b: -1.0m..1.0m
  ratelimits: a: 0.5rad
  hold: keep
  reflex c() -> rad {
    deadline 0.000000001s
    if present(sense cmd) { set a = guard(sense cmd, a) }
    if present(proposal_b) { set b = guard(unwrap_untrusted(proposal_b), b) }
    if present(sense go) { print(1) }
    return 0.0rad
  }
  think p() -> dimensionless {
    deadline 10.0s
    propose b = ai(\"b\")
    return 0.0
  }
  main { print(0) }
}
";

/// Rounds of `(cmd, b, go)`, `None` meaning absent. Round 7 (from 0) is the
/// one `go` traps: before it there are released commands, a reject and
/// missing sensors, and in it both joints are set first.
type Round = (Option<f64>, Option<f64>, Option<f64>);
const SCRIPT: [Round; 14] = [
    (Some(0.4), Some(0.5), Some(0.0)),
    (Some(0.8), Some(-0.25), Some(0.0)),
    (None, Some(0.6), Some(0.0)),
    (Some(2.9), Some(0.7), Some(0.0)),
    (Some(1.0), Some(5.0), Some(0.0)),
    (Some(1.2), None, None),
    (Some(1.4), Some(0.3), Some(0.0)),
    (Some(1.6), Some(-0.6), Some(1.0)),
    (Some(1.8), Some(0.9), Some(0.0)),
    (None, Some(f64::NAN), None),
    (Some(f64::NAN), Some(0.1), Some(0.0)),
    (Some(0.2), Some(0.2), Some(1.0)),
    (Some(0.3), None, Some(0.0)),
    (Some(0.4), Some(0.4), Some(0.0)),
];

/// The scripted rounds of `program` under `hold`, from a non-zero pose.
fn scripted(name: &str, program: &str, hold: &str) -> (String, Vec<StepReport>) {
    let program = program.replace("hold: keep", &format!("hold: {hold}"));
    let name = format!("{name}-{hold}");
    let core = SafetyCore::load(&program).unwrap_or_else(|e| panic!("{name}: {}", e.message));
    assert!(!core.uses_fast_path(), "{name}");
    let mut ctl = core.open(&[("a", 0.1), ("b", 0.2)]).unwrap_or_else(|e| panic!("{name}: {}", e.message));
    let reports: Vec<StepReport> = SCRIPT
        .iter()
        .map(|&(cmd, b, go)| ctl.step(&StepInput::new().sense_opt("cmd", cmd).propose_opt("b", b).sense_opt("go", go)))
        .collect();
    ctl.close();
    (name, reports)
}

fn baseline_line(name: &str, reports: &[StepReport]) -> String {
    let hash = reports.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, r| fnv1a(h, &format!("{r:?}")));
    format!("{name} {hash:016x} {:?}", reports.last().unwrap().commands)
}

/// The lines of the programs that trap or are late, with a check that each
/// still reaches what it is there for.
fn trapping_and_late() -> Vec<String> {
    let mut lines = Vec::new();
    for hold in ["keep", "zero"] {
        let (name, reports) = scripted("trap", TRAPS_ON_GO, hold);
        let at = reports.iter().position(|r| r.verdict == Verdict::Held);
        assert_eq!(at, Some(7), "{name}: the trap comes part-way through");
        assert!(reports[..7].iter().any(|r| r.verdict == Verdict::Accepted && !r.commands.is_empty()), "{name}: commands before the trap");
        assert!(reports[7].trap.as_deref().is_some_and(|t| t.contains("call depth limit")), "{name}: {:?}", reports[7].trap);
        let prefix = format!("HOLD({hold})");
        assert!(reports[7].hold_evidence.iter().any(|h| h.starts_with(&prefix)), "{name}: {:?}", reports[7].hold_evidence);
        assert!(reports[8..].iter().all(|r| r.verdict == Verdict::Held), "{name}: the trap stays");
        lines.push(baseline_line(&name, &reports));

        let (name, reports) = scripted("late", ALWAYS_LATE, hold);
        assert!(reports[0].hold_evidence.iter().any(|h| h.contains("reflex overrun")), "{name}: {:?}", reports[0].hold_evidence);
        assert_eq!(reports.iter().position(|r| r.verdict == Verdict::Held), Some(9), "{name}: the 10th late round traps");
        assert!(reports[9].trap.as_deref().is_some_and(|t| t.contains("reflex overrun 10x")), "{name}: {:?}", reports[9].trap);
        lines.push(baseline_line(&name, &reports));
    }
    lines
}

#[test]
fn position_only_programs_answer_as_before_d103() {
    let mut programs = d2();
    programs.push(keepout());
    let mut actual: Vec<String> = programs.into_iter().map(|(name, core, ctl)| replay(&name, &core, ctl)).collect();
    actual.extend(trapping_and_late());
    let want: Vec<&str> = BASELINE.lines().collect();
    let differ: Vec<&str> = actual.iter().enumerate().filter(|(i, a)| want.get(*i) != Some(&a.as_str())).map(|(_, a)| a.split(' ').next().unwrap()).collect();
    assert!(
        differ.is_empty() && want.len() == actual.len(),
        "position joints no longer answer as recorded in position_joints_unchanged.txt ({} lines recorded, {} now; differing: {differ:?}). Actual lines:\n{}\n",
        want.len(),
        actual.len(),
        actual.join("\n")
    );
}
