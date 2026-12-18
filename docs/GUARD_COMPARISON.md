# HUN against hand-written Rust and Python guards (issue #53)

Issue #53 asks how HUN compares with a guard a team writes by hand, on
correctness, latency, memory, lines of code and bugs caught. The cube robot
demo (`examples/cube_robot`) already compares HUN with a hand-written Rust
guard on correctness, latency and bugs caught. This document adds a
hand-written Python guard, HUN called from Python through the C ABI, memory
and lines of code, on the same simulated robot.

This is not the D59 hazard benchmark. D59 asks whether independent authors
who don't know the faults write safer guards in HUN. Here one author (Claude)
wrote every guard from one spec while knowing the faults, so this measures
what the guards cost and whether they agree, not how often authors get them
right.

## Method

This section was written and committed before any run of the Python arms.
It is not edited after the first run. Changes found necessary while running
are listed under "Deviations" in the results, with the reason.

### The robot, the spec and the faults

Unchanged from `examples/cube_robot` (see its README): six faces, a 2 ms
waypoint plan, a stepper plant, 11 scenarios (2 clean, 9 faults), an
independent spec oracle in `sim.rs`. Every arm gets the same `Case` for a
given scenario and seed.

### Arms

| Arm | What runs the checks | Host language |
|---|---|---|
| `rust_guard` | `examples/cube_robot/rust_guard.rs`, `Variant::Correct` (existing) | Rust, in process |
| `hun` | `cube6.hun` through `hun_interp::safety` (existing `hun_guard.rs`) | Rust, in process |
| `python` | `examples/guard_compare/guard.py`, new, written from the same spec table as `rust_guard.rs` | Python, separate process |
| `hun_from_python` | `cube6.hun` through the C ABI session (`hun_session_open` / `hun_session_step`) via `ctypes`, new glue in `examples/guard_compare/hun_c_abi.py` | Python, separate process |

The Python guard follows the Rust guard's rules exactly, including its
tolerances (`1e-9` on the speed check, `1e-6` for "moving") and Rust's
`f64::round` (half away from zero), so that a disagreement means a bug and
not a different spec. It is written the way a careful Python engineer would:
standard library only, no NumPy.

The two Python arms run in a Python process that the Rust simulator talks to
over a pipe, one line per check. The pipe is test plumbing, not part of the
guard: the Python process times each check itself with
`time.perf_counter_ns()` around the guard call and reports it back. For
`hun_from_python` that timed region includes building the key=value strings,
the `ctypes` call, `json.loads` and the accept decision, because a Python
host pays all of that. The approve rule mirrors `hun_guard.rs`: accept only
when the step's `outcome` is `ok` and every face is `commanded` with exactly
the proposed value.

Driver: `cargo run --release --example guard_compare`. It reuses the cube
robot modules unchanged through `#[path]`.

### Metrics

1. **Correctness.** For each run, a signature: outcome label, waypoints
   sent, and the waypoint index where the guard stopped (or none). Each arm's
   signature is compared with `rust_guard`'s on every run. Also reported: the
   oracle totals the cube robot README reports (spec-breaking waypoints sent,
   off-plan waypoints, incidents, false stops on clean runs).
2. **Latency.** Time inside the guard per waypoint check, p50, p99, p99.9
   and max, over every check of every run. Rust arms are timed by the
   simulator (`Instant` around `check`), Python arms by the Python process.
   The pipe round trip is reported separately so nobody mistakes it for guard
   cost.
3. **Memory.** Peak RSS (`VmHWM` from `/proc`, Linux) of each process at
   the end of a run of all 11 scenarios × 50 seeds with one arm at a time:
   the simulator process for the in-process arms (with a no-guard run as the
   baseline), and the Python process for the Python arms.
4. **Lines of code.** Non-blank lines that are not only a comment, counted
   by `examples/guard_compare/loc.py`, for the guard logic and, separately,
   the host glue each approach needs. `rust_guard.rs` also holds the mutant
   variants of the side experiment; the script reports the file as is and
   with the mutant-only lines removed, and prints what it removed.
5. **Bugs caught.** The seven one-line mistakes of the cube robot side
   experiment, written into the Python guard the way they would look in
   Python (`examples/guard_compare/mutants.py`), run on 11 scenarios × 50
   seeds. Harmed = a spec-breaking or off-plan waypoint reached the
   controller, or a physical incident happened. The Rust and HUN columns are
   rerun in the same run.

### Runs

- 50 seeds per scenario (550 runs per arm), the same as the cube robot
  README.
- One machine. Its OS, CPU, core count, RAM, load average, `rustc`,
  Python and the git commit are recorded with the results.
- Release build. Python 3 as installed, no flags beyond `-I`.
- Raw output goes to `_internal/bench/` (git-ignored, AGENTS.md).

### What would count as a finding against HUN

Set before the run, so the write-up can't pick its framing afterwards:

- If the Python guard agrees with `rust_guard` on all 550 runs and has no
  mistakes that HUN's loader refuses, HUN catches nothing on these faults
  that a careful Python author doesn't. The write-up says so.
- If `hun_from_python` is slower per check than the Python guard, the
  write-up gives the ratio at p50 and p99.
- If HUN needs more lines than either hand guard, the write-up gives the
  numbers and the reason.
- Any signature mismatch is reported with the scenario, seed and both
  signatures, before any fix.
