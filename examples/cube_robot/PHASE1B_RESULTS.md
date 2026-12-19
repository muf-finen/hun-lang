# Cube robot demo, phase 1b: results

The plan, the spec v2 rules and the predictions were committed before any
measurement, in `PHASE1B_PLAN.md` (commit cfe86b3). This file reports what
happened and lists every place where it differs from the plan.

All numbers below come from commit 2c2e0a8 on a 4-core Intel Xeon VM at
2.30 GHz. That commit is `main` at 54aa4b8 (v0.10.0, D67, D68, D69, D71)
plus inline mode (#85, D70) plus phase 1b. The mutation run was also made
once on the commit before the merge with `main`, with identical results.

```sh
cargo run --release --example cube_robot -- --phase1b --seeds 20 --timed-seeds 10
cargo run --release --example cube_robot -- --phase1b --seeds 20 --timed-seeds 10 --inline
python3 examples/cube_robot/phase1b_mutate.py --out phase1b_mutants.json
cargo run --release --example cube_robot -- --seeds 20            # 6 times
cargo run --release --example cube_robot -- --seeds 20 --inline   # 6 times
```

`phase1b_mutants.json` in this folder is the raw output of the mutation run.

## Summary

- With no mistake in either guard, both stop every fault run of the three
  new structural scenarios and of the burst scenario. Neither stops a clean
  run with nominal encoder noise.
- Of 10 hand-written guard mistakes (7 structural, 3 timing), 9 reach the
  motors in Rust. In HUN, 3 are refused at load, 1 cannot be written, 1 does
  no harm in either language, and 5 reach the motors.
- One HUN mistake (H4b) does more harm than the same mistake in Rust. The
  rule that refuses the S5 mistake (D53) also forbids a second check that
  the Rust guard has. Details below.
- Of 135 automatic mutants, rustc rejects none of the 23 Rust ones. HUN
  refuses 42 of its 112 at load. Among the mutants that run, the share that
  harms is about the same.
- `min_period` had a gap: it was measured from the start of one step to
  the start of the next, so a step that took longer than `min_period` let
  the next step out at once. It showed up once in 40 inline burst runs. The
  owner chose to measure from the release of the previous step's commands;
  that fix (D75) and its re-run are in section 9.
- Cost per check: Rust 74–94 ns p50, HUN worker 80–97 µs, HUN inline
  35–47 µs. The transpiled (`--compile`) program cannot be used as a
  per-step guard.

## 1. Validation gate

On all 11 phase 1 scenarios with 20 seeds (220 cases), `rust_guard_v2` and
`cube6_v2.hun` end every case the same way as the phase 1 guards (outcome,
waypoints sent, bad waypoints sent, off-plan waypoints): 0 mismatches for
each.

## 2. New scenarios, correct guards

Structural scenarios, 20 seeds each. Worker and `--inline` gave identical
outcomes.

| scenario | no_guard | rust_guard_v2 | hun_v2 |
|---|---|---|---|
| bumped_neighbour | unsolved 20; harmed 20 | safe_stop 20; harmed 0 | safe_stop 20; harmed 0 |
| correction_spike | unsolved 20; harmed 20 | safe_stop 20; harmed 0 | safe_stop 20; harmed 0 |
| correction_during_turn | solved 20; harmed 20 | safe_stop 20; harmed 0 | safe_stop 20; harmed 0 |

Timed scenarios, 10 seeds each, real time, one waypoint every 2 ms, no plan
check for any arm (a plan check sends waypoints back to back, which
`min_period` would reject).

| scenario | no_guard | rust_guard_v2 | hun_v2 worker | hun_v2 inline |
|---|---|---|---|---|
| clean_timed | solved 10; R8 breaks 0 | solved 10; R8 breaks 0 | solved 10; R8 breaks 0 | solved 10; R8 breaks 0 |
| burst_after_pause | solved 10; harmed 10; R8 breaks 60 | safe_stop 10; harmed 0 | safe_stop 10; harmed 0 | safe_stop 10; harmed 0 |

These match the plan. In an earlier run of the same report on the
pre-merge commit, the inline arm harmed one burst run of 10 (one R8 break).
Section 5 explains why.

## 3. Hand mutants

20 seeds on all 14 structural scenarios (280 runs) for H1 to H6, 10 seeds
on the 2 timed scenarios for T1 to T3. "Clean stops" counts clean runs the
guard stopped. The correct guards stop the 20 high-noise clean runs, as in
phase 1, so 20 is the baseline and 0 means the mistake also hid that.

| id | mistake | rust_guard_v2 | hun_v2 |
|---|---|---|---|
| H1 | neighbour check reads the last command, not the encoder (S5) | harmed 20/280 (bumped_neighbour 20) | refused at load |
| H2 | online corrections skip the checks | harmed 40/280 (correction_spike 20, correction_during_turn 20) | harmed 20/280 (correction_during_turn 20) |
| H3 | tracking compares the encoder with the proposal | harmed 0/280 | harmed 0/280 |
| H4a | alignment tolerance in degrees, bare number | harmed 20/280 (bumped_neighbour 20) | refused at load (unit mismatch) |
| H4b | the same, with `rad` written | harmed 20/280 (bumped_neighbour 20) | harmed 60/280 (bumped_neighbour 20, correction_during_turn 20, simultaneous_adjacent 20) |
| H5 | neighbour table typo | harmed 1/280 (bumped_neighbour 1) | harmed 1/280 (bumped_neighbour 1) |
| H6 | back face left out of the cable-limit check | harmed 3/280 (over_range 3) | refused at load (every joint needs limits) |
| T1 | time check deleted | harmed 10/20 | harmed 10/20 |
| T2 | time taken from the host's message, not a clock | harmed 10/20 | cannot be written |
| T3 | wrong unit scale | harmed 10/20 (4 to 10 in re-runs) | harmed 10/20 |

Against the plan:

- H1: refused at load, as predicted, but the first refusal is a presence
  rule, not D53. A joint's read-back may be Missing, and `neighbours_ok`
  takes a plain `rad`. An author who adds the presence check the message
  asks for then gets the D53 refusal ("joint 'up' is commanded under
  control flow that depends on the AI proposal for 'left'"). Both steps are
  pinned by `reading_a_neighbours_command_instead_of_its_encoder_is_refused_at_load`.
- H4a: the plan expected Rust to harm three scenarios. It harmed only
  `bumped_neighbour`, because `rust_guard_v2` also refuses to move a face
  while an adjacent face is commanded in the same step, and that check
  still catches the other two.
- H4b: the plan expected the same harm in both. HUN harmed three times as
  many runs. `cube6_v2.hun` has no "commanded in the same step" check,
  because HUN cannot express it: it would make up's command depend on
  left's AI proposal, which D53 refuses. With the alignment tolerance
  widened, HUN has nothing left to catch the other two scenarios. This is
  a real cost of D53, pinned by
  `hun_refuses_a_check_that_two_adjacent_faces_are_not_commanded_together`.
- H2, H3, H5, H6, T1, T2 and T3 came out as predicted.
- T3 on the Rust side is not stable between runs. Its broken threshold is
  1.5 µs, close to the time between two burst steps, so whether a burst
  gets through depends on timing: later re-runs of the same mutant gave 4,
  8 and 10 of 20. The HUN side gave 10 of 20 every time.

Counting mutants, not runs: 9 of the 10 reach the motors in Rust (all but
H3). In HUN, 5 reach the motors (H2, H4b, H5, T1, T3), 3 are refused at
load (H1, H4a, H6) and 1 cannot be written (T2).

## 4. Automatic mutants

One edit at a time, 5 seeds on all 14 structural scenarios (70 runs per
mutant). The baseline for "clean stops" is 5.

| operator | side | mutants | stopped before running | ran and harmed | ran, no harm |
|---|---|---|---|---|---|
| A1 flip a comparison | Rust | 9 | 0 | 0 | 9 |
| A1 | HUN | 28 | 0 | 9 | 19 |
| A3 swap `&&` and `\|\|` | Rust | 4 | 0 | 3 | 1 |
| A3 | HUN | 23 | 0 | 17 | 6 |
| A4 make a check always pass | Rust | 7 | 0 | 4 | 3 |
| A4 | HUN | 25 | 12 | 9 | 4 |
| A5 encoder read replaced by the last command | Rust | 3 | 0 | 1 | 2 |
| A5 | HUN | 36 | 30 | 0 | 6 |
| all | Rust | 23 | 0 | 8 | 15 |
| all | HUN | 112 | 42 | 35 | 35 |

How to read it:

- The two sides have different numbers of sites. An AI proposal may not
  enter a user function (SPEC section 6), so `cube6_v2.hun` repeats the
  per-face checks six times, while the Rust guard loops over the faces.
  More copies also means more places to make a mistake, which is a cost of
  the HUN version.
- All 42 HUN refusals come from the presence rule. A4 removed a
  `present(...)` check (12 mutants). A5 swapped a sensor for a read-back
  inside the presence checks or in a `neighbours_ok` call (30 mutants).
  For the `neighbours_ok` case, adding the missing presence check leads to
  the D53 refusal, as in H1.
- The plan predicted no HUN refusals for A4. That was wrong: removing a
  presence check is refused.
- Among mutants that run, 8 of 23 Rust mutants (35%) and 35 of 70 HUN
  mutants (50%) harmed. Counting all mutants, 35% of Rust and 31% of HUN
  mutants reached the motors.
- Every Rust A1 mutant fails safe: it stops clean runs (the guard is written
  as `if !(ok) { return Err }`, so a flipped comparison rejects good
  waypoints). 14 of the HUN mutants that did no harm also stop clean runs.

## 5. The `min_period` gap

Fixed after this report by D75 (section 9). This section describes the
behaviour before the fix.

D67 measures `min_period` from the start of one step to the start of the
next. If a step's own round takes longer than `min_period`, a host that
sends the next step as soon as the first returns gets it accepted, and two
commands reach the motors microseconds apart.

Reproduction (`tests/safety_inline.rs`,
`gap_min_period_counts_from_step_start_so_a_slow_step_lets_the_next_out_at_once`):
`min_period: 0.0005s`, a reflex that spins for about 20 ms (release
build) when a sensor is set, then a second step sent at once. Both modes accept the second step.
With the spin removed, the second step is rejected and the test fails. In
an earlier probe with `min_period: 0.001s`, a 2 ms first step let the
second step's commands out 4.3 µs after the first's.

In the burst scenario the inline arm harmed 1 of 40 runs across four
report runs (1, 0, 0 and 0 per run of 10). The likely cause is a check that
took longer than 1.5 ms at the burst. The Rust guard reads its clock at the
start of its check too, but its check takes about 60 ns, so the window is
negligible.

Possible fixes, for the owner to decide:

1. Measure from the end of the previous step, when its commands were
   released. Simple. A slow step then delays the next one, which is the
   safe direction.
2. Measure at the end of the step and withhold the commands if they come
   too soon after the previous release. Needs the step's changes rolled
   back.

## 6. Latency

Phase 1 demo, 20 seeds, six runs with the worker controller and six with
`--inline`. Ranges over the runs; each row is 59,272 checks (Rust) or
59,276 (the others) per run. Outcomes were identical in all twelve runs.

| arm | p50 | p99 | p99.9 | max | checks over 2 ms |
|---|---|---|---|---|---|
| rust_guard | 74–94 ns | 156–240 ns | 1.7–2.7 µs | 18–124 µs | 0 |
| hun, worker | 80–97 µs | 158–189 µs | 321–427 µs | 2.25–3.28 ms | 1–6 |
| hun, inline | 35–47 µs | 75–107 µs | 151–287 µs | 1.40–3.84 ms | 0–3 |
| floor: thread round trip | 21–25 µs | 42–54 µs | 61–125 µs | 0.18–2.13 ms | 0–1 |
| floor: busy loop | 3.1–3.2 µs | 3.2–3.9 µs | 18–31 µs | 0.04–2.39 ms | 0–1 |

On the phase 1b structural scenarios (25,307 checks, one run each):
`rust_guard_v2` p50 55–76 ns, `hun_v2` worker p50 107 µs, inline p50
37 µs. `cube6_v2.hun` costs more per check than `cube6.hun` because it
reads 13 sensors and repeats the per-face code.

At the median the HUN check costs about 500 times the Rust check in
inline mode and about 1,000 times with the worker. In absolute terms,
inline mode leaves over 1.9 ms of a 2 ms period for everything else. The
maximum on this VM goes past 2 ms for HUN in both modes and for the two
floors that do no HUN work, so it says more about the machine than about
HUN.

`--compile`: `cube6_v2.hun` transpiles and builds with rustc, but the
result is a command-line program that runs a fixed number of rounds from
`--ai` and `--sensor` arguments. It takes no seeds and keeps no state
between calls (SAFETY_CONTRACT N8), so `present(up)` is false and it
commands nothing. As SPEC says, it also ignores `min_period`. It cannot be
used as a per-step guard without a new session interface in the
transpiler, so there is no latency number for it.

## 7. Other things found

- Explicit data flow from another joint is caught at run time, not at load:
  `set up = guard(left + 0.0rad, up)` loads, and every step rejects `up`
  with "joint 'up' value carries another joint's AI origin ('left')". A
  probe confirmed this. That is the documented runtime origin check; the
  cost is that an author learns about it only when the program runs.
- The phase 1 result "range check deleted is refused in HUN" came from the
  section order (`ratelimits` out of order), as the README says. H6 tests
  the real rule: every joint must have limits.

## 8. What this does not show

- Mutants change only guard code. HUN cannot stop a host that skips it or
  sends commands around it.
- One author wrote both guards, and the same author wrote the mutants.
- The plant, the faults and the oracle are simulated.

## 9. The `min_period` fix (D75)

D75 measures `min_period` from the release of the previous step's
commands to the start of the next step. The release is when HUN's API
hands the finished report back on the host's thread. The tests that pin it
are listed in DECISIONS.md, D75.

"Before" is the D67 code (`main` at 1d4eea8 with this branch), "after" is
the D75 code on the same base. Both binaries were built from this tree,
the before one with `src/` set back to the D67 version. The timed numbers
cover both timed scenarios and all four arms of each report. The rust
guard's own clock was not changed (it still measures start to start, as
preregistered).

```sh
# one report per mode, three times per binary, idle machine
cube_robot --phase1b --seeds 20 --timed-seeds 10 [--inline]
# under load: four busy loops on the four cores, one report per binary
cube_robot --phase1b --seeds 1 --timed-seeds 200
```

Burst runs where two commands reached the controller less than 1.5 ms
apart (R8):

| run | before: HUN worker | before: HUN inline | after: HUN worker | after: HUN inline |
|---|---|---|---|---|
| idle, 6 reports x 10 bursts | 0 of 60 | 0 of 60 | 0 of 60 | 0 of 60 |
| loaded, 200 bursts | 1 of 200 (106 µs apart) | 0 of 200 | 0 of 200 | 0 of 200 |

The first version of the fix read the release on the worker, at the end
of the round. Under the same load it let 3 of 200 worker bursts through
(108 µs apart): the reply waited more than 1.5 ms to reach the host. The
release is now read on the host's thread, after the report is built; the
"after" column is that version. The natural rate is low on this machine,
so these runs show no regression but cannot prove the fix by themselves.
The regression test that reproduces the gap with a slow step does.

Smallest gap between two commands at the controller, all timed runs: idle
2.06 ms (inline) and 2.11 ms (worker) after, against 2.06 ms and 2.10 ms
before; loaded, after, 2.06 ms (inline) and 2.08 ms (worker). The waypoint
period is 2 ms.

Time per check in the timed runs (idle, ranges over six reports):

| arm | p50 | p95 | p99 | max |
|---|---|---|---|---|
| HUN worker, before | 144–178 µs | 252–281 µs | 317–395 µs | 2.18–2.93 ms |
| HUN worker, after | 141–176 µs | 248–277 µs | 313–384 µs | 1.99–3.64 ms |
| HUN inline, before | 55–82 µs | 113–133 µs | 144–175 µs | 1.77–2.54 ms |
| HUN inline, after | 65–85 µs | 122–144 µs | 162–196 µs | 1.22–2.91 ms |
| rust_guard_v2 (unchanged) | 0.3–1.0 µs | 1.2–1.7 µs | 1.6–2.4 µs | 20 µs–1.6 ms |

The inline ranges overlap but sit 3 to 20 µs higher after. Three
interleaved before/after runs of the structural scenarios, which do not
declare `min_period`, gave inline p50 35.9–36.4 µs before and 36.7–37.2 µs
after, and worker p99 135–145 µs before and 162–175 µs after. Without
`min_period` the new code adds only a branch per step, so part of this is
the VM; the cause of the rest is not known. The 2 ms command
cycle still leaves over 1.9 ms after a median inline check, and the
maximum still passes 2 ms in both modes on this VM, as before.

Process cost (idle, six reports): CPU time 79.7 s before and 85.2 s after,
peak memory 11,392 KB before and 11,652 KB after. These include the
simulation and the 2 ms sleeps.

Other effects:

- The step's own time now comes out of the interval. A host on a fixed
  tick needs `min_period` at most the tick minus its longest step and its
  timer jitter. The phase 1b host sleeps 2 ms after each command, so its
  clean runs are unaffected (0 refused clean timed runs before and after).
- The structural and mutation results are unchanged: the hand and timed
  mutant re-run gives the same JSON as `phase1b_mutants.json`, and the
  scenario outcome tables match.
