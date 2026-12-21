# Benchmarks (issue #53)

[All documents](README.md)

These are measurements on one machine of the code released as HUN 0.9.0. They were first labelled 0.8.0 because they were taken before the version number was bumped; the code already contained the D63 to D65 Session changes. A rerun on the v0.9.0 commit on a different, shared machine gave the same order of numbers (Session step medians 33, 44 and 46 µs). A rerun on the v0.10.0 release commit, on a third shared machine (4 vCPU), also gave the same order: Session step medians 32, 43 and 44 µs, C ABI step medians 34, 43 and 43 µs. A rerun on the v0.11.0 release commit (`scripts/bench.py`, a shared 4 vCPU cloud VM) gave Session step medians 33, 46 and 46 µs and C ABI step medians 39, 52 and 51 µs, the same order again; the full output is not checked in. A rerun for v0.12.0 on `7561d2d` (the v0.12.0 code before the version bump; same kind of VM, built with Rust 1.97 because 1.100.1 was not installed there) gave Session step medians 36, 43 and 46 µs and C ABI step medians 46, 59 and 55 µs, the same order again; the full output is not checked in. They say how much time
and memory the interpreter, the Session API and the C ABI take for three
example programs. They are not real-time guarantees. HUN measures deadlines
on the wall clock of a general-purpose OS and counts overruns; it does not
prevent them (SAFETY_CONTRACT N4).

## How to reproduce

From the repo root, with Rust 1.100.1 or newer (`rust-version` in `Cargo.toml`) and Python 3:

```
python3 scripts/bench.py            # full run, writes _internal/bench/bench-<utc>.json
python3 scripts/bench.py --quick    # smaller samples
cargo bench --bench hun_bench       # in-process part only, prints a table
```

`scripts/bench.py` builds the release binary, runs the in-process harness
(`benches/hun_bench.rs`, std only, no new dependency) and then times the
shipped binary as a separate process. The JSON it writes records the OS,
CPU, core count, memory, CPU governor, Python, rustc, cargo, `hun --version`,
git commit, whether the tree was dirty, and the load average at the end.

Compare numbers only between runs on the same machine. Every table below
comes from one full run:

```
python3 scripts/bench.py --out _internal/bench/bench-full.json
```

Machine: Linux 6.18 x86_64 VM, Intel Xeon @ 2.30 GHz, 4 logical CPUs,
16 GB RAM, CPU governor unknown, rustc 1.100.1, Python 3.13. Load average at
the end of the run was 2.5 (1 min) and 4.5 (5 min), so the machine was not
idle. Treat the tail columns (p99.9, max) as what a busy shared VM does, not
as a property of HUN.

## Programs

| Program | What it is |
|---|---|
| `pick` | `examples/pick.hun`: 2 joints, one AI proposal per round |
| `mujoco_pick3` | `examples/mujoco_pick3.hun`: 4 joints, AI proposals for each, a force sensor |
| `arm3_sensor` | `benches/programs/arm3_sensor.hun`: 3 rate-limited joints driven by sensors through a user fn, plus a 16-step loop in the reflex |

## In-process timings (`benches/hun_bench.rs`)

Each row is one sample per call, in microseconds. "round" is one control
round (`think` then `reflex`) on the interpreter object directly, with no
thread hop. "session_step" is the same round through `Session::step`
(worker thread plus channel). "c_abi_step" adds string parsing and JSON
output through `hun_session_step`. "run_source_1round" is the stateless
call (`run_source`, what `hun_run_json` does): parse, check, `main`, one
round, on a freshly spawned 64 MiB thread.

| Case | Samples | p50 | p99 | p99.9 | max |
|---|---:|---:|---:|---:|---:|
| round/pick | 200,000 | 0.98 | 1.33 | 15.1 | 880 |
| round/mujoco_pick3 | 200,000 | 3.16 | 7.20 | 38.1 | 6,773 |
| round/arm3_sensor | 200,000 | 5.53 | 13.4 | 42.5 | 250 |
| session_step/pick | 100,000 | 27.4 | 53.2 | 137 | 5,400 |
| session_step/mujoco_pick3 | 100,000 | 42.3 | 77.2 | 112 | 23,839 |
| session_step/arm3_sensor | 100,000 | 44.0 | 78.6 | 132 | 1,627 |
| c_abi_step/pick | 50,000 | 32.3 | 65.4 | 231 | 3,130 |
| c_abi_step/mujoco_pick3 | 50,000 | 55.4 | 94.2 | 147 | 10,827 |
| c_abi_step/arm3_sensor | 50,000 | 49.5 | 77.7 | 106 | 2,209 |
| gate/pick (parse + check) | 5,000 | 29.1 | 67.8 | 253 | 2,516 |
| gate/mujoco_pick3 | 5,000 | 62.1 | 89.8 | 111 | 138 |
| gate/arm3_sensor | 5,000 | 79.6 | 203 | 258 | 287 |
| session_open_close/pick | 2,000 | 140 | 239 | 415 | 580 |
| session_open_close/mujoco_pick3 | 2,000 | 198 | 332 | 614 | 2,386 |
| session_open_close/arm3_sensor | 2,000 | 229 | 403 | 2,063 | 2,819 |
| run_source_1round/pick | 2,000 | 128 | 290 | 1,832 | 3,024 |
| run_source_1round/mujoco_pick3 | 2,000 | 187 | 465 | 1,931 | 3,395 |
| run_source_1round/arm3_sensor | 2,000 | 273 | 510 | 2,659 | 2,750 |
| thread/spawn_join_64mib | 2,000 | 59.7 | 146 | 423 | 533 |
| thread/spawn_join_default | 2,000 | 40.1 | 165 | 400 | 435 |
| timer/empty | 200,000 | 0.02 | 0.03 | 0.04 | 647 |

During the 200,000 direct rounds, `mujoco_pick3` counted 9 reflex
overruns (its reflex deadline is 2 ms; the max sample above is 6.8 ms).
`pick` and `arm3_sensor` counted none. All three stayed alive.

A bare interpreter object has one fuel budget for its whole life (that is
the one-shot `--rounds N` contract), so the harness runs the 200,000 rounds
in 10 blocks of 20,000, each on a fresh interpreter. `Session` refuels for
every step (D65) and runs as one long session.

### Long session under sensor dropout

`session_dropout/pick` runs one `Session` for 50,000 steps with no sensor
or AI input at all, so every step takes the hold path. It reports p50 per
block of 10,000 steps to show whether the cost grows:

| Steps | p50 (µs) | p99 (µs) |
|---|---:|---:|
| 0 to 10,000 | 35.5 | 67.7 |
| 10,000 to 20,000 | 34.5 | 65.4 |
| 20,000 to 30,000 | 34.0 | 67.9 |
| 30,000 to 40,000 | 32.0 | 60.8 |
| 40,000 to 50,000 | 32.0 | 62.7 |

Before D63 this case grew from about 98 µs to about 420 µs p50 over 10,000
steps, because every step cloned the whole HOLD log since the session
opened. The raw first run is not in git (`_internal/`, per AGENTS.md).

## Process-level timings (the `hun-interp` binary)

Median of 30 runs for single calls, 3 runs for the long run. A long run is
`hun-interp <file> --rounds 100000` with inputs that keep every round on
the normal path. Per-round cost is (long run − one-round run) / 99,999.
"Compiled" is `hun-interp --compile` then `rustc -O`, run the same way.

| Program | `--check` | 1 round | per round, interpreter | `rustc -O` | per round, compiled | speedup | peak RSS, 100k rounds (interp / compiled) |
|---|---:|---:|---:|---:|---:|---:|---:|
| pick | 1.65 ms | 1.59 ms | 1.63 µs | 0.68 s | 1.36 µs | 1.2× | 10.7 MiB / 10.1 MiB |
| mujoco_pick3 | 1.60 ms | 1.60 ms | 5.94 µs | 0.61 s | 3.17 µs | 1.9× | 34.6 MiB / 34.0 MiB |
| arm3_sensor | 1.80 ms | 1.64 ms | 5.56 µs | 0.86 s | 1.82 µs | 3.0× | 2.9 MiB / 2.2 MiB |

Peak RSS is VmHWM of the child, sampled from `/proc` (Linux only).

## What the numbers show

- One control round on the interpreter costs about 1 to 6 µs for these
  programs. That is far below the 2 ms reflex deadlines they declare.
- Most of the cost of a `Session` step is the thread hop, not the round:
  about 27 to 44 µs p50 per step against 1 to 6 µs for the round itself.
  The C ABI adds a few µs more for parsing and JSON.
- The stateless entry point (`run_source`, `hun_run_json`) costs 130 to
  270 µs per call, mostly parse, check and spawning a 64 MiB thread. Use a
  `Session` for a control loop; it also keeps rate limits between steps,
  which the stateless call does not (N8).
- Spawning a thread with a 64 MiB stack costs about 60 µs p50 here. The
  "about 1.6 s" in DECISIONS (the D14 note) is the whole debug test suite,
  not one spawn.
- Transpiling to Rust buys 1.2× to 3× per round. For these programs the
  interpreter is not the bottleneck, so `--compile` matters more as the
  second implementation in the differential tests (S14) than for speed.

## Where HUN does badly

- Tail latency. p99.9 and max are 10 to 1,000 times the median, on
  every path. On this loaded VM a `Session` step once took 23.8 ms. HUN
  counts overruns and traps after 10 in a row (S13); it does not bound the
  tail. Nothing here supports a hard real-time claim.
- Memory grows with consumed AI proposals. Peak RSS of a long run grows
  with the number of AI proposals the program consumes: 10.7 MiB for `pick`
  and 34.6 MiB for `mujoco_pick3` after 100,000 rounds, while `arm3_sensor`
  (no AI) stays at 2.9 MiB. The interpreter keeps one entry per consumed
  proposal so a proposal can never be used twice, and never drops them. The
  compiled binary does the same. A long-lived `Session` with an AI provider
  grows the same way. This is v0.9.0 and earlier only: fixed in v0.10.0
  (D68), where 100,000 rounds of `mujoco_pick3` peak at 2.9 MiB in
  the interpreter and 2.3 MiB compiled, the same as `arm3_sensor`.
- Session overhead. The worker thread and channel cost about 25 to
  40 µs per step. That is fine at 1 kHz and too much for a 20 kHz loop.
- The one-shot fuel budget is per run. `hun-interp --rounds N` and
  `run_source` share one fuel budget across all N rounds. `arm3_sensor`
  traps on fuel a little past 100,000 rounds in one CLI run. A `Session`
  is not affected (D65).

## The bridge's audit log (D74)

`python3 integrations/ros2/python/bench_audit_log.py` (after
`cargo build --release --manifest-path integrations/ros2/hun_bridge/Cargo.toml`)
times 20,000 closed-loop steps of the release bridge on `arm3.hun` from
Python, without and with `--audit-log`, so the numbers include the pipe
and Python. On a 4-vCPU Linux container, three runs, log in `/tmp`:

| | p50 | p99 | p99.9 |
|---|---:|---:|---:|
| no log | 93.8 to 94.6 µs | 154 to 193 µs | 373 to 562 µs |
| audit log | 103.2 to 105.3 µs | 197 to 213 µs | 584 to 618 µs |

The log adds 9 to 12 µs per step at p50 and writes 769 bytes per step. A
slower disk adds more; the write is flushed on every step.

## Against hand-written guards

[GUARD_COMPARISON.md](GUARD_COMPARISON.md) runs the cube robot simulation
(`examples/cube_robot`) through a hand-written Rust guard, a hand-written
Python guard, HUN from Rust (typed API) and HUN from Python (C ABI), 550
runs each, and compares agreement, time per check, peak RSS, lines of code
and the same seven authoring mistakes. In short: per check at p50, 71 ns
(Rust), 9.9 µs (Python), 109 µs (HUN, typed API) and 159 µs (HUN from
Python); `cube6.hun` is 208 lines against 73 to 74 for the hand guards; the
Python guard agreed with the Rust guard on every run; HUN stopped nothing
that the hand guards missed, but refused or couldn't express five of the
seven mistakes that both hand guards run without a warning.

## Not measured

- Real hardware, a real-time kernel, or CPU isolation.
- The ROS 2 bridge (D62) without its audit log, and the typed Rust API (D61), on top of `Session`.
- Windows and macOS. CI runs the gate there but not this script.
- Programs much larger than the examples.
