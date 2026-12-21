# HUN against hand-written Rust and Python guards (issue #53)

[All documents](README.md)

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

## Results

From `cargo run --release --example guard_compare -- --seeds 50` at commit
042b1fa, on a Linux 6.18 VM with an Intel Xeon at 2.30 GHz, 4 logical CPUs
and 16 GB RAM, rustc 1.100.1, Python 3.13.18. Load average 1.4 at the start
of the run. Lines of code from `python3 -I examples/guard_compare/loc.py`.

### Correctness

| | rust_guard | hun | python | hun_from_python |
|---|---:|---:|---:|---:|
| runs whose signature differs from `rust_guard` (of 550) | 0 | 13 | 0 | 33 |
| fault runs stopped by the guard (of 450) | 400 | 400 | 400 | 381 |
| runs ending in a physical incident | 0 | 0 | 0 | 0 |
| spec-breaking waypoints that reached the controller | 0 | 0 | 0 | 0 |
| waypoints sent that differ from the plan | 0 | 0 | 0 | 0 |
| clean runs stopped by the guard (of 100) | 50 | 50 | 50 | 50 |

Without a guard, the same 550 runs had 234 physical incidents and sent 1,033
spec-breaking waypoints.

The Python guard matched the Rust guard on every run, down to the waypoint
where it stopped.

The 13 `hun` mismatches are all `simultaneous_adjacent`. HUN refuses the
same plans but one waypoint later, because the HUN program checks a moving
face's neighbours with sensor readings instead of the neighbours'
proposals (D53 forbids an AI value for one joint from steering a check on
another). The cube robot README already describes this. No waypoint moves
in those runs.

`hun_from_python` has those 13 and 20 more, all in `encoder_dropout`. In 19
of them it let the plan run to the end with an encoder reading missing; in
the 20th it stopped two waypoints later than the Rust guard. The Python glue
passes a missing reading as `e_up=nan`. The C ABI hands NaN to the program
as a present value, so `present(sense e_up)` is true, and the program's
tracking check `t_up > 0.15rad || t_up < -0.15rad` is false for NaN, so the
waypoint passes. The typed API that the `hun` arm uses treats a non-finite
reading as Missing (D61, SAFETY_CONTRACT S16), so there the face goes
uncommanded and the host stops. None of the 19 runs harmed the simulated
robot, but in each of them HUN approved waypoints while it had no reading
from one encoder. The gap is in `KNOWN_ISSUES.md`. It is a difference
between HUN's own entry points, and a hand-written guard that tests
`isfinite` first, as both hand guards here do, doesn't have it.

Update, 2026-12-19 (D76): the C ABI and the CLI now treat a NaN or infinite
sensor reading as Missing. Rerun of the correctness part on that branch
(`cargo run --release --example guard_compare -- --seeds 50 --no-mutants
--no-memory`): `hun_from_python` ends all 50 `encoder_dropout` runs in
`safe_stop`, and differs from `rust_guard` in 13 runs, all
`simultaneous_adjacent`, the same 13 as the `hun` arm. The tables above are
the preregistered run on `11762c5` and are left as they were.

### Time inside the guard per waypoint check

| arm | checks | p50 | p99 | p99.9 | max |
|---|---:|---:|---:|---:|---:|
| rust_guard | 147,508 | 71 ns | 128 ns | 274 ns | 41 µs |
| python | 147,508 | 9.9 µs | 24.7 µs | 41.8 µs | 805 µs |
| hun (typed API, from Rust) | 147,521 | 109 µs | 204 µs | 422 µs | 3.36 ms |
| hun_from_python (C ABI) | 150,221 | 159 µs | 318 µs | 515 µs | 12.0 ms |

Across the four full runs made (see Deviations), the p50 ranged from 71 to
114 ns for `rust_guard`, 9.9 to 11.9 µs for `python`, 89 to 109 µs for
`hun` and 157 to 166 µs for `hun_from_python`. The arms check different numbers of waypoints because a guard that stops
later checks more: `hun_from_python` checked 2,713 more than the Rust and
Python guards, almost all of them after an encoder dropout it let through.

The pipe between the simulator and the Python process added about 38 µs
(`python`) and 54 µs (`hun_from_python`) at p50 on top of the guard time.
That is test plumbing and is not counted above.

### Memory

Peak RSS (`VmHWM`), one arm per process, 550 runs, median of three runs of
`guard_compare --only <arm> --seeds 50` at the commit that fixed the memory
mode (see Deviations):

| arm | simulator process | Python process |
|---|---:|---:|
| no guard | 2,752 KiB | |
| rust_guard | 2,880 KiB | |
| hun | 4,172 KiB | |
| python | 2,964 KiB | 9,716 KiB |
| hun_from_python | 2,956 KiB | 13,812 KiB |

In process, HUN with this program costs about 1.3 MiB more than the Rust
guard, which costs about 0.1 MiB over no guard. From Python, loading the
HUN library and holding a session costs about 4 MiB more than the Python
guard. The three runs of each arm were within 0.1 MiB of each other.

### Lines of code

Non-blank lines that are not only comments or docstrings:

| what | lines |
|---|---:|
| HUN program `cube6.hun` | 208 |
| Rust guard, mistake-only code removed | 74 |
| Rust guard file as shipped, with the seven mistake variants | 108 |
| Python guard `guard.py` | 73 |
| glue to call HUN from Rust (`hun_guard.rs`) | 84 |
| glue to call HUN from Python (`hun_c_abi.py`) | 64 |

`guard.py` has five one-rule hook methods (10 lines) so that each mistake in
`mutants.py` can replace one rule; a version without them would be slightly
shorter. Neither hand guard needs glue: the host calls `check()` directly.

### Bugs caught: the same one-line mistake in each guard

Harmed = a spec-breaking or off-plan waypoint reached the controller, or a
physical incident happened, out of 550 runs.

| mistake | rust_guard | python | hun |
|---|---|---|---|
| the up face skips the guard | runs; harmed 19 | runs; harmed 19 | refused at load |
| the up waypoint drives the right face | runs; harmed 0 | runs; harmed 0 | refused at load |
| range (cable limit) check deleted | runs; harmed 19 | runs; harmed 19 | refused at load |
| speed check deleted | runs; harmed 50 | runs; harmed 50 | runs; harmed 50 |
| range check written so NaN passes | runs; harmed 0 | runs; harmed 0 | can't be written |
| speed check ignores negative steps | runs; harmed 22 | runs; harmed 22 | can't be written |
| neighbour check reads the face's own encoder | runs; harmed 0 | runs; harmed 0 | runs; harmed 0 |

Python behaves exactly like Rust here. None of the seven mistakes raises an
error or a warning in either language, and each harms the same runs. The
cube robot README explains the HUN column and why two mistakes show 0 harm
in the hand guards.

## Where HUN loses

- Lines of code. `cube6.hun` is 208 lines against 74 (Rust) and 73
  (Python). HUN has no arrays and no loop over joints, so each of the six
  faces repeats the same 25-line block, and the 12 `present()` checks on
  the sensors nest 12 levels deep. Calling HUN also needs 64 to 84 lines of glue.
- Speed. Per check, HUN through the typed API is about 1,500 times slower
  than the Rust guard at p50 and about 11 times slower than the Python
  guard. From Python through the C ABI it is about 16 times slower than the
  Python guard at p50 and 13 times at p99. Its slowest checks (3.4 ms and
  12 ms) are longer than the 2 ms waypoint period; the hand guards stayed
  under 1 ms. This run doesn't split HUN's time between interpretation,
  the worker-thread hop of a session, and (for the C ABI) string building
  and JSON. `docs/BENCHMARKS.md` puts the session hop alone at about 25 to
  40 µs.
- Memory: about 1.3 MiB more than the Rust guard in process, and about
  4 MiB more than the Python guard from Python.
- Correctness from Python. Through the C ABI, HUN approved waypoints with
  an encoder reading missing in 19 of 50 `encoder_dropout` runs. Both hand
  guards and HUN's typed API stopped all 50. Since D76 the C ABI stops all
  50 too (update under Correctness).
- Catching faults. With a correct guard, HUN stopped nothing that the
  hand-written Python or Rust guard missed. Its advantage on this robot is
  only in the side experiment: three of seven authoring mistakes don't load
  and two can't be written, where the same mistakes in Python and Rust run
  without a warning.

## Deviations from the method

- The memory runs measured more than the arm at first. The first full run
  counted the simulator's stored timing samples (no guard 3.8 MiB,
  `rust_guard` and `hun` 6.0 MiB). After that was fixed, every arm still
  loaded `cube6.hun` and kept a per-run record, which hid HUN's own cost
  (the fourth full run showed 4.0 MiB for both `rust_guard` and `hun`). A
  review of this branch caught it. Now only the `hun` arm loads the program
  and memory runs keep no records. The memory table above is from the fixed
  code; the other tables did not change.
- After the first full run, the report gained an outcome table per scenario
  and a mismatch list per scenario, and one table was moved. The guards,
  the simulator and the measured regions did not change. The correctness
  and bugs-caught numbers were identical in all four full runs; the tables
  above come from the fourth.

## Reproduce

```
mkdir -p _internal/bench
cargo build --release
cargo run --release --example guard_compare -- --seeds 50 > _internal/bench/guard-compare.md 2> _internal/bench/guard-compare.err
python3 -I examples/guard_compare/loc.py
```

`_internal/` is git-ignored, so the raw output stays out of the repository.
Every mismatch is listed in the `.err` file. The memory table needs Linux
(`/proc`); elsewhere it prints n/a.
