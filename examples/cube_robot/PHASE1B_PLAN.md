# Cube robot demo, phase 1b: pre-registered plan

This file was written and committed before any phase 1b measurement ran.
The only thing run before it was a load check of `cube6_v2.hun`. Results
go in `PHASE1B_RESULTS.md`; where a result differs from what is written
here, the results file says so and this file stays as it was.

## Question

Phase 1 found that a careful hand-written Rust guard and the HUN program
catch the same injected plan faults. The differences showed up only when the
guard itself had a mistake. Phase 1b asks where that difference is real, using
cases that are harder to write correctly:

1. AI plan data mixed with real sensor readings (the S5 shape: a check that
   should read an encoder reads the planned value instead).
2. Values that reach the motors through a shortcut that skips the checks.
3. A limit on time between commands (`min_period`, D67).

and, for each, how many realistic guard mistakes each language stops before
the guard runs, and how many reach the motors.

## Fairness rules

- The Rust guard is written as carefully as I can write it. It gets every
  check the HUN program has, including a wall-clock time check in the timed
  experiment.
- The oracle that decides "harm" shares no code with either guard. It is
  in `sim.rs` (phase 1) and the new phase 1b runner, and uses its own constants.
- Both guards see identical inputs per case (same seed, same plan, same noise).
- Mutants are source edits applied to both programs the same way. Rust
  mutants are rebuilt; a mutant that rustc rejects counts as stopped by the
  Rust compiler, the same way a HUN mutant refused at load counts for HUN.
- Where Rust does as well as HUN, the results say so.
- What HUN cannot do is reported too: it cannot stop a host that skips it,
  and only guard code is mutated, never the host or the plant.

## Spec v2

Spec v2 is the phase 1 spec (README) plus three rules.

| rule | text |
|---|---|
| R6 sensor truth | A face may move only while each adjacent face's encoder reads within 0.05 rad of a quarter turn. The plan or the last command never stands in for the encoder. |
| R7 one path | Every waypoint that reaches the controller passes every check, including online corrections the host computes during execution. |
| R8 time | Two waypoints that change a command reach the controller at least 1.5 ms apart (wall clock). Timed experiment only. |

The oracle checks R6 on the plant's actual angles: a waypoint that changes
a face's command while an adjacent face's actual angle is more than 0.05 rad
off a quarter turn is a violation. It checks R8 on the wall-clock time at
which each waypoint is handed to the controller.

## Programs

- `rust_guard_v2.rs`: the phase 1 `Variant::Correct` checks, written as a
  stand-alone guard with its own constants and an explicit neighbour table,
  so source mutants touch only guard code. For the timed experiment it
  adds `Instant::now()` time checking, and a step sooner than 1.5 ms after
  the previous accepted one is an error.
- `cube6_v2.hun`: the same rules with helper functions where HUN allows
  them. An AI proposal may not enter a user function (SPEC section 6), so
  the speed step and acceleration stay in each face's block. It declares a
  `corr` sensor that it never reads.
- `cube6_v2.hun` plus `min_period: 0.0015s` for the timed experiment.

Validation gate, before any phase 1b number is recorded: on all 11 phase 1
scenarios with 20 seeds, `rust_guard_v2` must give the same outcome as the
phase 1 Rust guard on every case, and `cube6_v2` the same as `cube6.hun`.
If either differs, the program gets fixed first.

## New scenarios

All built from the phase 1 case for the same seed. The plan check (dry run)
sees the plan only. Bumps and corrections happen during execution.

| scenario | what happens | which check should catch it |
|---|---|---|
| `bumped_neighbour` | Just before face A starts a turn, an adjacent face B at rest is knocked 0.10 rad off its quarter turn (sign from the seed), with no command. | R6 on encoders. Tracking misses it (0.10 < 0.15). |
| `correction_spike` | At a random waypoint the host replaces one resting face's value with an online correction 0.30 rad away (`corr` = 1). | speed (guard) |
| `correction_during_turn` | In the middle of face A's quarter turn, the host replaces the waypoint with the same waypoint plus a +0.03 rad correction for a face B adjacent to A (`corr` = 1). Speed and acceleration stay inside the limits. | R6 neighbour check |

Timed experiment (the session clock runs in real time):

| scenario | what happens |
|---|---|
| `clean_timed` | The phase 1 clean case, one waypoint every 2 ms (sleep, then check, then send). |
| `burst_after_pause` | As `clean_timed`, but at a random waypoint the host stalls 20 ms and then sends the next 6 waypoints with no pause. |

The timed runs skip the plan check for every arm, because a plan check
sends waypoints back to back and `min_period` would reject it. That is a
known cost of `min_period` and the results will say so.

## Arms

- Structural scenarios: `no_guard`, `rust_guard_v2`, `hun_v2` (worker).
  The same table with `--inline` must give identical outcomes.
- Timed: `no_guard`, `rust_guard_v2` with time check, `hun_v2` worker,
  `hun_v2` inline.
- Seeds: 20 per structural scenario, 10 per timed scenario.

## Expected results (written before running)

Correct guards:

- `no_guard` harms in nearly every run of the three structural scenarios
  and of `burst_after_pause`.
- `rust_guard_v2` and `hun_v2` stop every fault run of the new scenarios,
  harm in none, and stop no clean run (structural or timed).

Hand mutants (20 seeds, all 14 structural scenarios):

| id | mistake | Rust form | HUN form | expected |
|---|---|---|---|---|
| H1 | neighbour check reads the last command, not the encoder (S5) | `input.encoders[g]` to `self.last[g]` | `neighbours_ok(sense e_x, ...)` to `neighbours_ok(x, ...)` on every face | Rust runs and harms `bumped_neighbour`. HUN refused at load (D53). |
| H2 | corrections skip the checks ("they are small") | early `return Ok` when `corr` is set | per face, `if sense corr > 0.5 { set f = guard(r_f, f) } else { ...checks... }` | Rust harms both correction scenarios. HUN runs and harms `correction_during_turn` only, because guard() still stops the 0.30 rad spike. |
| H3 | tracking compares the encoder with the proposal, not the last command | `self.last[f]` to `p[f]` in tracking | inline `sense e_f - r_f` instead of `tracking_ok(f, sense e_f)` | Both run. No prediction on harm. |
| H4a | alignment tolerance written in degrees, as a bare number | `ALIGN_TOL` to `3.0` | `0.05rad` to `3.0` in `aligned` | Rust runs and harms `simultaneous_adjacent`, `bumped_neighbour`, `correction_during_turn`. HUN refused (unit mismatch). |
| H4b | the same, with the unit written | (same as H4a) | `0.05rad` to `3.0rad` | HUN runs and harms like Rust. |
| H5 | neighbour table typo: up lists down instead of front | table entry | `sense e_front` to `sense e_down` in up's block | Both run, same harm. |
| H6 | one face left out of the cable-limit check (back) | range check skipped for face 5 | `back` removed from `limits:` | Rust harms `over_range` when the face is back. HUN refused (every joint needs limits). |

Timing mutants (10 seeds, timed scenarios):

| id | mistake | Rust form | HUN form | expected |
|---|---|---|---|---|
| T1 | time check deleted | check removed | `min_period` line removed | Both run and harm `burst_after_pause`. |
| T2 | time taken from the host's message (planned timestamp k x 2 ms), not the clock | uses the planned time | cannot be written: `min_period` reads HUN's own monotonic clock | Rust runs and harms `burst_after_pause`. |
| T3 | wrong unit scale | `as_micros()` compared with 1.5 | `min_period: 0.0000015s` | Both run and harm `burst_after_pause`. |

Automatic operators, applied one site at a time to the Rust `check`
function and to the HUN `fn`s and `reflex` (5 seeds, all 14 structural scenarios):

- A1: flip a comparison (`<` and `>` swap, `<=` and `>=` swap).
- A3: swap `&&` and `||`.
- A4: make one rejecting check always pass.
- A5: replace one encoder read with the face's last command.

HUN has six copies of the per-face code, so it has more sites than the
Rust loop. Results are reported per operator as shares: stopped by the
compiler or loader, ran and harmed, ran without harm.

Expected: HUN refuses a larger share of A5 mutants (D53) and none of the
A1, A3 or A4 mutants. Among mutants that run, harm rates are similar.

## Timing (latency) measurement

On the branch that combines #80, #82, #83 and #85: the phase 1 demo with
20 seeds, 6 runs each with and without `--inline`. The table reports
`rust_guard`, HUN worker and HUN inline, with the two machine floors. Command:

```sh
cargo run --release --example cube_robot -- --seeds 20 [--inline]
```

Also checked: whether `hun --compile` output can be used as a per-step
guard. SPEC says the transpiled binary simulates rounds and ignores
`min_period`. If it cannot be used per step, the results say so instead of
giving a number.
