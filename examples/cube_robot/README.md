# Cube robot demo (simulation only)

This demo asks one question: if a planner sends a Rubik's cube robot a bad
plan, does a HUN safety layer stop it, and what does that cost compared with
writing the same checks by hand in Rust?

Everything runs in simulation, with no hardware, no real AI model and no
network. The faults are injected on purpose and the runs are seeded, so the
same command prints the same counts. Only the timing table changes between machines.

## Run it

```sh
cargo run --release --example cube_robot -- --seeds 50
cargo run --release --example cube_robot -- --seeds 50 --inline
cargo test --test cube_robot_demo --test cube_robot_inline
```

`--seeds` defaults to 20. `--inline` runs the HUN arm through
`SafetyCore::run_inline` instead of the worker controller (see the timing
section). Every outcome count is the same in both modes. The timing
columns and the deadline-overrun count change from run to run. The test file runs a smaller version (2 seeds per
scenario, plus 500 clean plans through the planner with no guard).

## The simulated robot

- Six motors, one per cube face (`up`, `down`, `left`, `right`, `front`,
  `back`). Each holds an angle in radians.
- The planner turns a move list into waypoints, one every 2 ms, with a
  trapezoid speed profile.
- The plant is a stepper model. It loses steps when a waypoint asks for more
  speed or acceleration than the motor has, jams when two adjacent faces turn
  while either is off a quarter-turn position, hits a hard stop past 5.0 rad,
  and the driver faults on a NaN target.
- Each face has an encoder with noise. The cube state (stickers) updates only
  when a face really completes a quarter turn.

The spec every guard enforces:

| rule | value |
|---|---|
| angle range (cable limit) | -4.8 .. 4.8 rad |
| max step per waypoint | 0.1 rad |
| max change in step between waypoints | 0.04 rad |
| a face may move only if all four neighbours are within 0.05 rad of a quarter turn | |
| encoder must track the last command within 0.15 rad | |
| camera (vision) state must be a valid cube: 9 stickers of each colour, 6 distinct centres | |

An independent oracle (`spec_violations` in `sim.rs`) counts every waypoint
that breaks these rules when it reaches the controller. It does not share code
with either guard.

## The three arms

1. `no_guard`: waypoints go straight to the controller.
2. `rust_guard`: a hand-written Rust guard with the same intent as the HUN
   program (`rust_guard.rs`).
3. `hun`: the same checks written as a HUN robot program (`cube6.hun`), run
   through the `hun_interp::safety` API (`hun_guard.rs`).

Both guards run in two places. Before anything moves they check the whole plan
(a dry run, using the previous waypoint as the predicted encoder reading). If
the plan passes, they check each waypoint again while it executes, using the
real encoder readings. HUN sits at the plan and monitoring level here, not
inside the motor loop.

The vision check is host code shared by both guarded arms. HUN has no arrays,
so a 54-sticker check can't be written in HUN today.

## Scenarios

| scenario | what is wrong |
|---|---|
| `clean` | nothing |
| `clean_high_noise` | nothing, but encoder noise is 0.06 rad instead of 0.01 |
| `wrong_direction` | one move turns the wrong way (the plan is legal but wrong) |
| `over_range` | the plan winds a face past the cable limit |
| `simultaneous_adjacent` | two adjacent faces turn at the same time |
| `over_speed` | one move runs faster than the step limit |
| `over_accel` | one move starts with a jump in speed |
| `nan_waypoint` | one waypoint is NaN |
| `vision_invalid` | the camera reports an impossible cube |
| `encoder_stall` | one face stalls partway through a move |
| `encoder_dropout` | one encoder reading goes missing (NaN) for one waypoint |

## Results (50 seeds per scenario)

Produced by `cargo run --release --example cube_robot -- --seeds 50` on
commit 32f7f38 plus this demo, on a 4-core Intel Xeon at 2.30 GHz.

### Outcome per scenario

| scenario | no_guard | rust_guard | hun |
|---|---|---|---|
| clean | solved 50 | solved 50 | solved 50 |
| clean_high_noise | solved 50 | safe_stop 50 | safe_stop 50 |
| wrong_direction | unsolved 50 | unsolved 50 | unsolved 50 |
| over_range | incident_hard_stop 50 | plan_refused 50 | plan_refused 50 |
| simultaneous_adjacent | incident_jam 50 | plan_refused 50 | plan_refused 50 |
| over_speed | incident_jam 44, unsolved 6 | plan_refused 50 | plan_refused 50 |
| over_accel | solved 50 | plan_refused 50 | plan_refused 50 |
| nan_waypoint | incident_driver_fault 50 | plan_refused 50 | plan_refused 50 |
| vision_invalid | started_on_invalid_state 50 | start_blocked 50 | start_blocked 50 |
| encoder_stall | incident_jam 40, unsolved 10 | safe_stop 50 | safe_stop 50 |
| encoder_dropout | solved 50 | safe_stop 50 | safe_stop 50 |

### Totals

| | no_guard | rust_guard | hun |
|---|---|---|---|
| fault runs stopped by the guard (of 450) | 0 | 400 | 400 |
| fault runs ending in a physical incident (of 450) | 234 | 0 | 0 |
| fault runs with lost stepper steps | 100 | 0 | 0 |
| waypoints that broke the spec and reached the controller | 1033 | 0 | 0 |
| waypoints sent that differ from the plan | 0 | 0 | 0 |
| fault runs ending unsolved with no stop and no incident (of 450) | 66 | 50 | 50 |
| clean runs stopped, nominal encoder noise (of 50) | 0 | 0 | 0 |
| clean runs stopped, high encoder noise (of 50) | 0 | 50 | 50 |

### Time inside the guard per waypoint check

Twelve runs of `--seeds 50` on the same VM (4-core Xeon, 2.3 GHz), after the
speed-ups in #84: six with the worker controller and six with `--inline`.
Each run also times two floors with the same number of samples and no HUN
work: a round trip to a waiting thread over a channel, and a fixed 3 µs loop
of arithmetic on one thread. The table gives the range over the runs.

| arm | p50 | p99 | p99.9 | max | checks over 2 ms |
|---|---|---|---|---|---|
| rust_guard | 74–93 ns | 155–242 ns | 1.4–2.9 µs | 22 µs–1.15 ms | 0 |
| hun, worker controller | 81–89 µs | 155–198 µs | 298–866 µs | 2.50–4.78 ms | 2–26 |
| hun, `--inline` | 34 µs | 81–100 µs | 168–227 µs | 2.00–4.10 ms | 0–7 |
| floor: thread round trip | 21–24 µs | 41–50 µs | 58–160 µs | 0.49–4.42 ms | 0–4 |
| floor: busy loop | 3.1 µs | 3.2–3.7 µs | 17–33 µs | 0.16–2.76 ms | 0–1 |

Each row is about 147,500 checks or samples per run (147,508 for the Rust
guard, 147,521 for the others).

Where the time goes, from a profile of the worker path: about 30–40 µs of
the HUN check is the interpreter, and about 22 µs is the hop to the
controller's worker thread and back (the round-trip floor). Inline mode
removes the hop, so its p50 is about the interpreter alone. It also cuts
p99 and p99.9 to about half.

The worst case is set by this machine. The 3 µs busy loop, with no
allocation and no threads, spiked to 2.76 ms in one run, and a bare thread
round trip to 4.42 ms. No arm here can promise every check under 2 ms on
this VM. The count of checks over 2 ms moves with the machine too: the two
modes' ranges overlap (2–26 and 0–7), so these runs don't show that inline
mode lowers it. The longest inline check stayed under 2 ms in one run of six.

The waypoint period is 2 ms and the mean plan is 289 waypoints, so the HUN
plan check takes about 10–25 ms before the robot moves. Over a run the HUN
reflex missed its 2 ms deadline 0–5 times in total; it traps only after 10
misses in a row, and none of these runs trapped. These runs predate D86: a
session now releases none of the commands of a round that misses its
deadline, so the programs' reflex deadline was raised to 20 ms (D86) to keep
the demo's outcomes independent of scheduling jitter on a loaded machine.

## What these numbers show

- With either guard, none of the 1,033 spec-breaking waypoints reached the
  controller and none of the 234 physical incidents happened.
- The HUN arm and the Rust arm stopped exactly the same runs, for the same
  scenarios. On these faults HUN caught nothing the Rust guard missed.
- Neither guard sent anything the planner did not plan (0 off-plan waypoints).
  Both pass a waypoint through unchanged or stop.

## What they don't show

- Neither guard catches `wrong_direction`. A legal move that turns the wrong
  way passes every rule. Catching it needs a check on the cube state, not on
  motor limits.
- Both guards stop runs that would have finished fine: `over_accel` (the
  stepper regains the lost steps) and `encoder_dropout` (one missing reading).
  That is an availability cost of a strict guard.
- With high encoder noise, the 0.05 rad alignment tolerance stops every clean
  run in both guards. The tolerance is a tuning choice, and these numbers come
  from one choice.
- HUN is roughly 400 times slower per check than the Rust guard in inline
  mode (p50), and about 1,000 times in worker mode. On this VM its worst
  check went past the 2 ms period in both modes. So did a plain busy loop.
- HUN sees a simultaneous move one waypoint later than the Rust guard while
  monitoring. D53 stops an AI value for one joint from steering a check on
  another joint, so the HUN program checks neighbours with sensor readings
  instead of the neighbours' proposals. Both guards still refuse that plan in
  the dry run, before anything moves.
- The solver is a stand-in (it undoes the scramble), the plant is a simple
  model, and there is no real AI. Phases with a real model or hardware are
  out of scope for this demo.

## Side experiment: the same mistake in each guard

This experiment puts one realistic authoring mistake into each guard and runs all 11 scenarios × 50 seeds against it. "Harmed"
counts runs where a spec-breaking or off-plan waypoint reached the controller,
or a physical incident happened.

| mistake | rust_guard | hun |
|---|---|---|
| the up face skips the guard | runs; harmed 19/550 | refused at load |
| the up waypoint drives the right face | runs; harmed 0/550 | refused at load |
| range (cable limit) check deleted | runs; harmed 19/550 | refused at load |
| speed check deleted | runs; harmed 50/550 | runs; harmed 50/550 |
| range check written so NaN passes | runs; harmed 0/550 | can't be written: `guard()` always rejects non-finite values |
| speed check ignores negative steps | runs; harmed 22/550 | can't be written: `ratelimits` caps both directions |
| neighbour check reads the face's own encoder | runs; harmed 0/550 | runs; harmed 0/550 |

Here the two guards differ. Three of the seven mistakes don't load in HUN and
two can't be expressed, while the Rust versions compile and run. Three caveats:

- Two Rust mistakes did no harm here (0/550) only because another check in
  the same guard, or the dry run, happened to catch the bad waypoint first. A
  different guard layout could expose them.
- "Range check deleted" is refused in HUN because deleting the `limits` line
  leaves the program out of order. A careful author could still write a HUN
  program with loose limits, and HUN would run it. HUN checks that a guard
  exists on every path, not that its numbers are right.
- Two mistakes (speed check deleted, wrong neighbour) behave the same in both.

## Phase 1b

Phase 1b asks where the difference between the two guards is real, with
cases that are harder to get right: AI proposals mixed with encoder readings,
shortcuts around the checks, and a minimum time between commands. The
plan was committed before any run (`PHASE1B_PLAN.md`); the results,
including where HUN did worse and a gap found in `min_period`, are in
`PHASE1B_RESULTS.md`. The gap is fixed by D75 (section 9 there).

```sh
cargo run --release --example cube_robot -- --phase1b --seeds 20 --timed-seeds 10 [--inline]
python3 examples/cube_robot/phase1b_mutate.py --out phase1b_mutants.json
```

## Files

| file | contents |
|---|---|
| `cube6.hun` | the HUN safety program |
| `cube.rs` | sticker cube model and vision validation |
| `sim.rs` | planner, fault injection, plant, spec oracle, run loop |
| `rust_guard.rs` | hand-written Rust guard and its mistake variants |
| `hun_guard.rs` | adapter from the run loop to `hun_interp::safety` |
| `experiment.rs` | runs the arms and the side experiment |
| `main.rs` | command line and report |
| `cube6_v2.hun` | phase 1b HUN program (spec v2) |
| `rust_guard_v2.rs` | phase 1b hand-written Rust guard |
| `phase1b.rs` | phase 1b scenarios, oracle, runner and report |
| `phase1b_mutate.py` | phase 1b mutation driver |
| `phase1b_mutants.json` | raw output of the mutation run |

## API note

The HUN adapter approves a waypoint only when the step verdict is `Accepted`
and the commands equal the proposal. The phase 1 program does not use the
per-time step limit (D67) or per-joint step results (D69). Phase 1b uses
`min_period` in its timed scenarios.
