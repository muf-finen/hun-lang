# Policy check latency and fast-path parity (D100)

How the numbers in D100 were measured, and how to run every check again. All
commands run from the repo root with rustc 1.100.1. The machine used for the
numbers below: Linux 6.18, 4 cores (Intel Xeon), load average noted per run.
Times are wall clock, so a different or busier machine gives different times;
the parity counts do not depend on the machine except where a run says so.

| File | What it is |
|---|---|
| `arm6.toml` | A 6-joint policy (every joint in rad with a rate cap, each needing two of 12 sensors) used for the latency table |
| `cabi_latency.py` | Times `hun_session_step` from Python through `ctypes` and prints a SHA-256 of every reply, so two builds can be compared byte for byte |
| `../../examples/policy_latency.rs` | The latency harness: the same inputs go to every arm |

## 1. Latency of one check

```
cargo build --release
target/release/hun-interp policy compile measure/latency/arm6.toml -o arm6.hun
target/release/hun-interp policy compile examples/policy/pick_arm.toml -o pick_arm.hun
cargo run --release --example policy_latency -- arm6.hun --sessions 20 --rounds 5000 --reps 3
cargo run --release --example policy_latency -- pick_arm.hun --sessions 20 --rounds 5000 --reps 3
```

Each arm gets the same 20 sessions × 5,000 rounds of random proposals and
sensor readings (about a third of them rejected, some sensors missing or not
finite). The time per check includes building that arm's input from the
host's raw arrays and reading the verdict. A counting allocator reports heap
allocations per check. After each rep the harness checks that every arm ends
with the same motor values as `rust_guard`; all did, in every rep.

| Arm | What it runs |
|---|---|
| `rust_guard` | The same policy written by hand in Rust with fixed arrays: the floor |
| `fast` | `fastpolicy::FastController::step`, the slot API (slots in, codes out) |
| `fast_render` | `fast` plus `render()` to the engine's `StepReport` (strings) |
| `typed_inline` | `SafetyCore::run_inline`, which now takes the fast path |
| `typed_worker` | `SafetyCore::open`, which now takes the fast path |
| `engine_inline` | The engine through `SafetyCore::reference_engine().run_inline` (what `typed_inline` was before) |
| `engine_worker` | The engine through `reference_engine().open` (what `typed_worker` and the C ABI were before) |

`rejects` in the harness output counts rejected joints for `rust_guard` and
rejected checks (verdict `Rejected`) for the other arms, so the two columns
are not meant to match.

Results on this branch (3 reps each, p50 per check, range over reps; load
average 0.46 to 0.75):

| Arm | 6 joints p50 | 6 joints p99 | heap allocs per check | `pick_arm` p50 | `pick_arm` allocs |
|---|---:|---:|---:|---:|---:|
| rust_guard | 59–65 ns | 217–376 ns | 0 | 38 ns | 0 |
| fast (slot API) | 149 ns | 305–349 ns | 0 | 125 ns | 0 |
| fast_render | 1.0 µs | 1.6 µs | 26 | 485–488 ns | 12 |
| typed_inline | 4.4 µs | 6.8–7.6 µs | 89 | 1.6 µs | 37 |
| typed_worker | 4.7–4.8 µs | 7.8–8.3 µs | 96 | 1.7 µs | 41 |
| engine_inline | 10.5–10.6 µs | 28.3–28.8 µs | 156 | 4.3–4.4 µs | 71 |
| engine_worker | 60.9–66.1 µs | 88.5–93.9 µs | 186 | 47.7–49.3 µs | 86 |

One `Instant::now()` costs about 22 ns on this machine; the fast path reads
the clock three times per round (round start, after think, after reflex), so
about 66 ns of its 149 ns is the deadline checks, which are kept.

## 2. The C ABI from a host

```
python3 -I measure/latency/cabi_latency.py <main build>/libhun_interp.so pick_arm.hun 20000
python3 -I measure/latency/cabi_latency.py <this branch>/libhun_interp.so pick_arm.hun 20000
```

On the same machine, two runs each (load average 0.79): main `e8bc2d9` p50
58.2 µs and 55.7 µs, p99 85.7 µs and 85.4 µs; this branch p50 6.5 µs both
times, p99 19.3 µs and 17.2 µs. All four runs print the same replies hash
`2cb2754a5fd89eed`: the 20,000 JSON replies are byte for byte the same.

## 3. Parity with the engine

The parity tests are ordinary unit tests, so `cargo test` and the gate run
them on every CI run with a small default size. Bigger runs only change the
environment variables:

```
FASTPOLICY_CASES=2000 FASTPOLICY_POLICIES=300 FASTPOLICY_SEED=31 \
  cargo test --release --lib -- fastpolicy_parity fast_path_parity --nocapture --test-threads 1
```

| Variable | Default | Meaning |
|---|---|---|
| `FASTPOLICY_SEED` | 1 | Seed for the generated policies and inputs |
| `FASTPOLICY_CASES` | 200 | Base number of cases (short sessions) per policy; some tests use half or a quarter |
| `FASTPOLICY_POLICIES` | 60 | Generated policies (on top of the 22 D2 policies) |
| `FASTPOLICY_MUTANTS` | 300 | Mutated programs per D2 policy for the fallback test |
| `FASTPOLICY_TRIES` | 5 | Runs of a case that met a real (not forced) deadline miss before it is counted as not compared (section 5) |

Debug builds divide the defaults by 5.

What is compared, per step: the whole `StepReport` (verdict, outcome kind,
every joint event, every line of text, held and locked state) and the motor
values, between the engine (inline) and the fast path inline, in worker mode
and through the slot API (`render()`); and in `ffi::fast_path_parity` the C ABI
JSON reply and the raw `Session::step_with_events` result and motors. Inputs
include proposals in and out of range and over the rate cap, NaN and ±inf
values, missing and non-finite sensors, names the policy does not declare, the
legacy `ai:<joint>` proposal key, and late think and reflex rounds forced on
every path at the same round (the hook is `#[cfg(test)]` only), so D86 drops,
speed-joint stops and traps, the 10-in-a-row trap and D99 restores are
compared too. A forced panic inside a step must fail closed the same way on
both paths (D70). The panic message `thread 'hun-inline' panicked at
src/fastpolicy.rs` in the output is that test.

Results on main `86e44b4` (D101) plus this change, seeds 31, 32 and 33
(`FASTPOLICY_CASES=2000 FASTPOLICY_POLICIES=300`, release):

| Seed | D2 policies | generated (300 policies) | forced late rounds and traps | long sessions | worker mode | C ABI and raw `Session` | differ |
|---|---:|---:|---:|---:|---:|---:|---:|
| 31 | 197,248 | 1,949,840 | 958,076 | 23,308 | 115,252 | 13,200 | 0 |
| 32 | 198,396 | 1,951,866 | 960,286 | 22,516 | 116,242 | 13,200 | 0 |
| 33 | 197,762 | 1,949,500 | 959,910 | 22,707 | 115,970 | 13,200 | 0 |

Total: 9,738,879 steps of the typed and slot APIs and 39,600 C ABI steps,
0 differ. No case was cut short by a real deadline miss in these runs. (On
`e8bc2d9`, before D101, the same seeds gave 9,743,884 and 39,600 steps,
0 differ.)

Planted bugs (each applied alone, the parity tests run, the bug reverted):
13 in the checker and 6 in the session layer. 16 make a parity test fail.
The other 3 cannot change anything a report shows: checking all sensors after
the first missing one, a rate check on a capped joint with no value (seeds
make it unreachable), and a trapped session not keeping its locked report
(it rebuilds the same one).

## 4. Programs the fast path must not take

```
FASTPOLICY_MUTANTS=3000 FASTPOLICY_SEED=2 \
  cargo test --release --lib -- mutated_and_unsupported --nocapture
```

The test mutates each of the 22 D2 policies `FASTPOLICY_MUTANTS` times at
random: a character deleted, doubled or replaced, two lines swapped, a line
dropped or doubled, a digit changed, `hold: zero` and another spelling or
value of the reflex deadline, or a comment or `min_period:` inserted. It adds
three generated policies: 65 joints, 65 sensors (both over the fast path's
limit of 64) and 64 joints with 64 sensors (at the limit). Each program must be refused by both paths with the same
message, run on the engine (the fast path did not recognize it), or be taken
by the fast path and then match the engine step for step.

| Seed | Refused by both, same message | Run on the engine | Taken by the fast path | Steps compared | Differ |
|---|---:|---:|---:|---:|---:|
| 2 | 33,597 | 22,570 | 9,836 | 1,199,334 | 0 |
| 3 | 33,463 | 22,693 | 9,847 | 1,203,281 | 0 |

Total 132,006 programs, 2,402,615 steps, 0 differ (on `86e44b4` plus this
change; the split between the three outcomes moves a little with D101,
because a mutant's NaN readings now hold on both paths). Programs the fast path
does not take open on the engine's worker thread, so these runs also cover
the worker fallback. `ffi::fast_path_parity::worker_fallback_and_error_paths`
checks that path on its own: a program one comment away from a policy opens
on the worker thread through `Session` and the typed API, answers exactly as
the reference engine through the C ABI reply, `step_with_motors`, `motors`
and `step`, and stops its thread on `close` and on drop; and a panic inside a
fast `Session` step gives the locked trap "internal panic in a session step"
with no motor commanded, as the engine does (D70). Recognition is
byte-exact: the policy read back from the program must regenerate the same
text that `hun-interp policy compile` writes, so a fallback to the engine is
the default for anything else. The fast path never approximates a program.

## 5. Deadlines under CPU contention

The deadlines (think 0.1 s, reflex 0.002 s) are wall time, as in the engine.
To see what contention does, run the parity tests next to 8 busy loops on a
4-core machine:

```
for i in $(seq 8); do timeout 260 sh -c 'while :; do :; done' & done
sleep 20
FASTPOLICY_CASES=2000 FASTPOLICY_POLICIES=300 FASTPOLICY_SEED=41 \
  cargo test --release --lib -- fastpolicy_parity --nocapture --test-threads 1
# and again with FASTPOLICY_TRIES=1 to count misses per path
```

A real (not forced) deadline miss changes what one path does in that round,
so it is a timing difference, not a rule difference. The test tells the two
apart: when any path misses a deadline that was not forced, the case is run
again with the same inputs, up to `FASTPOLICY_TRIES` times (default 5), and
only then counted as "stopped by a real deadline miss" and not compared
further. A rule difference is any difference in a case where no path missed
a deadline it was not told to miss.

Two runs, both seed 41 on `86e44b4` plus this change, 8 busy loops on
4 cores, load average 8.8 to 8.9 while the tests ran (sampled every 25 s):

- Default, 5 tries: 3,249,722 steps compared, 0 rule differences, and no
  case missed on all 5 tries.
- `FASTPOLICY_TRIES=1`, which stops a case at its first real miss and so
  shows how often each path misses: 996 cases stopped. The engine inline
  missed in 916 of them, the fast path inline in 40 and the slot API in 40;
  neither worker mode missed. 3,216,026 steps compared outside those cases,
  0 rule differences. With one try, `parity_long_sessions` fails its own
  timing guard ("3 of 5 cases stopped by a real deadline miss; rerun on a
  quieter machine"); that guard stops a run that compared too little, and
  no step differed.

What this means in practice: the rules are the same, but the fast path
finishes long before 2 ms, so on a busy machine it misses the reflex deadline
far less often than the engine. It therefore drops fewer rounds under D86 and
reaches the 10-late-in-a-row trap less often. When it does miss, it does
exactly what the engine does on a miss. The default-size debug tests also
passed under 8 busy loops (13 tests, 0 cases stopped; on `e8bc2d9`).

## 6. What these numbers do not cover

- NaN and ±inf readings: since D101 a NaN or infinite sensor reading is
  Missing on every entry point, the raw Rust `Session` included. The fast
  path uses the engine's own rule (`is_sensor_reading`), and the parity
  tests feed the raw `Session` the unfiltered map, so any difference there
  fails them. The parity, fallback and contention runs in sections 3 to 5
  were made on `86e44b4` (D101) plus this change; the latency tables in
  sections 1 and 2 on `e8bc2d9`. A re-run on `86e44b4` plus this change,
  with other work on the machine (load average 2.6 to 6.8), gave in its
  first, quietest rep (6 joints, p50): slot API 149 ns, typed API 4.5 µs
  inline and 4.7 µs worker, engine 10.8 µs inline and 58.3 µs worker; its
  later reps ran up to about 40% slower on every arm. Through the C ABI
  from Python, main `86e44b4` gave 58.1 and 56.5 µs and this change 6.5 and
  9.3 µs, with the same replies hash `2cb2754a5fd89eed` on all four runs.
- Only the policy programs that `hun-interp policy compile` writes take the
  fast path. Every other program still runs on the engine at its old speed.
  That includes a compiled policy whose line endings were changed to CRLF,
  for example by a Git checkout on Windows with `core.autocrlf`: it is
  decided the same, on the engine. The fixtures in
  `tests/fastpolicy_fixtures/` are pinned to LF for that reason.
- One machine, Linux only for the timings. Windows and macOS run the parity
  tests in CI where CI runs on them; no timings were taken there.
