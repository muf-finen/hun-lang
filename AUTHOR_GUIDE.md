# AUTHOR_GUIDE — a guide for HUN authors (read it together with SPEC.md)

This guide shows how to write programs that compile and run correctly on the first try. It is not the language specification.
The specification that decides everything is `SPEC.md`. If this guide and SPEC disagree, SPEC wins; please tell the project owner.

Every example in this guide is run through the real binary by `tests/author_guide_examples.rs`
(examples in a ` ```hun ` block are extracted and run automatically with `--json` and the flags given under the example).

## 1. Running programs and CLI flags

```
hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json] [--check] [--fmt] [--compile OUT.rs]
hun --help | --version
```

exit code: `0` = ok, `2` = compile_error, `3` = at least one reject in this run, `4` = trap, `64` = wrong usage, `66` = cannot read the file (missing, or not valid UTF-8), `101` = the interpreter panicked (a bug unless stdout was closed early; please report it)

| Flag | Meaning | Example |
|---|---|---|
| `--rounds N` | number of think→reflex rounds after `main` (default 1; `0` = run main only) | `--rounds 3` |
| `--sensor NAME=VALUE` | sensor NAME has the value VALUE (a bare number without a unit); repeatable. `nan`, `inf` and `-inf` are accepted and mean the reading is missing (D76) | `--sensor force0=9.5` |
| `--ai JOINT=VALUE` | an AI proposal for that joint (a bare number; repeating the same JOINT = the last one wins). `nan`, `inf` and `-inf` are accepted and are rejected by `guard` | `--ai shoulder=0.5` |
| `--json` | print one line of JSON, schema v1, instead of text (same exit code) | `--json` |
| `--check` | check only (parse + HIR gate) without running; pass prints `CHECK OK` rc 0, fail prints `COMPILE_ERROR` rc 2; with `--json`, a pass is outcome `ok` with a last field `"check_only":true` | `--check` |
| `--fmt` | reprint the program in the standard format; does not run, no gate beyond parsing | `--fmt` |
| `--compile OUT.rs` | translate to Rust (std only) and write OUT.rs; a program outside the slice = compile_error rc 2 | `--compile out.rs` |
| `--help`, `-h` / `--version`, `-V` | print help/version and exit | |

A bad value for `--sensor`/`--ai`/`--rounds` (no `=`, empty value, letters mixed in, `1e999`) is always a **usage error, rc 64**.
Values are never dropped silently: a value that disappears silently cannot be told apart from "sensor has no value" (Missing), which is dangerous.

JSON (schema v1) fields: `outcome` (`ok|reject|trap|compile_error`), `lines` (lines printed with `print`), `motors` (joint → `"0.50rad"`), `rejects`, `overruns`, `trap` (message or null), `hold` (HOLD evidence), `error` (compile error message or null), and, only from a passing `--check`, `check_only` (`true`: the program was validated, not run)

Text mode (no `--json`): prints `lines`, then a last line `OK`/`REJECT`/`TRAP`/`COMPILE_ERROR`.
If the program prints nothing and ends ok, the motor state is printed instead, always in the order declared in `joints:` (D35.7).

Files must be UTF-8 with `hun 0` on the first line. A file with a BOM (for example saved by PowerShell 5.1) is accepted (D35.1).

## 2. The correct motor command path (learn it by heart)

There is one way to command a motor: `set <joint> = guard(<value>, <joint>)`. Ordinary values and AI values always go through guard, with no exception.

AI values follow this path only: `propose` (in think) → `present(proposal_<joint>)` → `unwrap_untrusted` → (compare/range check allowed) → `guard` → `set`

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    if present(proposal_shoulder) {
      let raw = unwrap_untrusted(proposal_shoulder)
      if raw >= -1.0rad && raw <= 1.0rad {
        set shoulder = guard(raw, shoulder)
      } else { print("OUT_OF_RANGE") }
    } else { print("NO_PROPOSAL") }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    propose shoulder = ai("pick up the box")
    return 0.0
  }
  main { print(0) }
}
```
RUN: --ai shoulder=0.5

Running with `--ai shoulder=0.5 --json` gives outcome `ok` and `motors.shoulder = "0.50rad"`; `--ai shoulder=2.0` gives `OUT_OF_RANGE` and the motor does not move (the program checks the range itself before guard; comparing a proposal with a plain value like this is allowed since D35.2).

The rules people get wrong most often on this path:
- `guard(999.0rad, shoulder)` does not clip: guard **rejects** (the motor does not move that round, except that a speed joint in a `Session` is set to 0 + rejects are counted + the run-level outcome is reject even if a correct fallback value is set later). A program that wants outcome `ok` must not cause any reject (SPEC §9)
- A value unwrapped from joint A's proposal cannot be used with `set B`, **even with the same unit** (compile error). Provenance is bound to the source joint (SPEC §6/D21)
- `unwrap_untrusted` outside `present(...)` is a compile error (not a trap), and it cannot be used inside a user fn at all
- A possibly Missing value (sensor, proposal, or a joint's current value) can be used only inside a `present(...)` branch
- Command a speed joint (a unit with `/s`, such as `rad/s`) in every round: once it has a value, a `Session` sets it to 0 in a round that releases no command for it (D103, SPEC §5). Give it limits that contain 0, and if it has a `ratelimits` cap, make that at least its farther limit (at least 3.0 for `-0.5..3.0`), or a `Session` refuses to load the program. The `RUN:` examples here are one-shot runs, which do not apply this

## 3. Sensors and possibly Missing values

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    if present(sense force0) {
      if sense force0 > 8.0N { set shoulder = guard(0.0rad, shoulder) }
    } else { print("NO_SENSOR") }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main { print(0) }
}
```
RUN: --sensor force0=9.0

Running with `--sensor force0=9.0 --json` gives outcome `ok`; without the sensor you get the `NO_SENSOR` branch (not a trap, not a fake 0.0).

- `sense <sensor>` can be read only in a reflex, and its value can be used only inside a `present(sense ...)` branch (reading again in the same branch is fine)
- A possibly Missing value cannot be used directly with `let`/`+`/comparison/`guard`/`print`; each of these is a compile error (D35.5)
- A Missing sensor that the reflex touched in a round: the reflex runs to the end, then the robot's `hold` applies to that round (SPEC §4/§11)

## 4. Reading a joint's current value

A joint name reads as the joint's latest guard-approved value (0 for a speed joint that a `Session` set to 0, D103), but before the first successful guard the joint has no value (Missing). Use it only under `present(<joint>)`. The gate is compile-time: even after a `set` in the same block, the read must still be wrapped in `present(<joint>)` (like a sensor).

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    set shoulder = guard(0.5rad, shoulder)
    if present(shoulder) { print(shoulder) } else { print("UNSET") }
  }
}
```
RUN:

Running it (no flags besides the usual `--json`) prints `0.50rad`. Remove the `set` and it prints `UNSET`; a rejected guard does not create a current value either.

## 5. Units and checked unit conversion

Base units: `rad m s N kg` + dimensionless; compound units: `m/s rad/s J m/s2 kg/s N/s rad/s2` (the multiply/divide table is in SPEC §3).
Addition/subtraction need the same unit; multiplication/division follow physical dimensions only (for example `m/s × s = m`, `N × m = J`). Pairs outside the table = compile error.

Common robot tasks:
- Degrees→rad: write the literal `90.0deg` or declare a sensor/joint in deg, then convert with `to_rad(...)` only
- mm→m: `150.0mm` → `to_m(...)`. The other directions are `to_deg(...)` (rad→deg) and `to_mm(...)` (m→mm)
- `deg` and `rad` are different types: adding them directly is a compile error. Convert first; never relabel the unit
- Rate×time: `1.5rad/s * 2.0s` = `3.00rad` works directly from the table, no conversion needed

```hun
hun 0
robot arm1 {
  joints: shoulder: rad, grip: m
  sensors: extdeg: deg, extmm: mm
  limits: shoulder: -3.14159rad..3.14159rad, grip: 0.0m..0.08m
  reflex control() -> rad {
    deadline 0.002s
    if present(sense extdeg) { set shoulder = guard(to_rad(sense extdeg), shoulder) }
    if present(sense extmm) { print(to_m(sense extmm)) }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    print(to_rad(180.0deg), to_m(150.0mm), 1.5rad/s * 2.0s)
  }
}
```
RUN: --sensor extdeg=90

`--json` (no sensor) gives lines = `["3.14rad 0.15m 3.00rad"]`; with `--sensor extdeg=90` it gives `motors.shoulder = "1.57rad"`

A converter accepts exactly its source unit (`to_rad` takes deg only). A wrong unit is a compile error with a hint on how to fix it.

## 6. NaN / inf and `isfinite(...)`

- The literals `NaNrad`, `infrad` (unit suffix like a number) exist so that such values reach `guard` and are **rejected** there
- Non-finite values produced by arithmetic also flow to guard and are rejected the same way; they do not trap (traps are for run-time division by zero, overflow, a failed `to_int`, and 10 consecutive overruns)
- Comparisons with NaN follow IEEE: `> < >= <= ==` with NaN are all `false`, `!=` is `true`. Think carefully before writing safety logic that depends on comparing with NaN
- `isfinite(x)` returns false for NaN and ±inf, true for finite values of any unit and for every i32. It can be used as a check before guard but **cannot replace guard**: `set` still always goes through guard
- It works on an unwrapped AI value too: `let raw = unwrap_untrusted(proposal_wrist)` then `if isfinite(raw) { ... }` checks the planner's value before any range check

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    let n = NaNrad
    print(isfinite(n), isfinite(1.0rad), n > 1.0rad, n != 1.0rad)
    set shoulder = guard(n + 1.0rad, shoulder)
    if guarded_ok(shoulder) { print("MOTOR") } else { print("NOP") }
  }
}
```
RUN:

It prints lines = `["false true false true", "NOP"]` with outcome `reject` (guard refuses NaN), and the motor does not move.

## 7. Comparison operators

The operators are `>` `<` `>=` `<=` `==` `!=` (and `&&` `||` and prefix `!` for bool), and there are no others.
`!` takes only a bool and binds tighter than every other operator, so negate a comparison with parentheses: `!(sense f > 5.0N)`. `!present(x)` does not let you read `x` in either branch; to read it, write `if present(x) { ... } else { ... }` (D79).
Both sides of a condition must have the same type and unit. An unwrapped value can be compared with a plain value of the same unit on either side (`raw > 0.5rad` and `0.5rad < raw`), and a proposal can be compared with another proposal only from the same joint.

## 8. Common errors (real messages from the binary)

| Symptom | Example message | Fix |
|---|---|---|
| Comparing different units/joints | `comparison '>' needs matching types, got F64P("rad", "shoulder") and F64("m") [hint: convert with to_rad/to_m/to_deg/to_mm ...]` | convert with a converter so the units match before comparing; a proposal can only be compared with values of its own joint |
| Using a possibly Missing value directly | `possibly-Missing value on left of '+': check present() first` / `before first guard`; for print: `cannot print a possibly-Missing value: check present(...) first` | wrap it in `if present(...) { ... }` |
| `set` without guard | `set needs Guarded<T> from guard(...), got ... [hint: route the value through guard(...)]` | `set <joint> = guard(<value>, <joint>)` |
| guard with the wrong unit | `unit mismatch: value is "m" but joint 'shoulder' is "rad" [hint: fix the value to carry unit rad ...]` | fix the value's unit or convert with `to_rad`/`to_m` |
| Missing deadline | `must start with deadline ... [hint: add deadline 0.002s ...]` | the first statement in reflex/think is `deadline 0.002s` |
| Two reflexes, or a reflex with parameters | `robot has 2 reflexes; only one reflex is supported (SPEC §2, D81)` / `reflex 'c' must not have parameters (SPEC §2, D81)` | put every reflex check in one reflex (shared code can go in a `fn` it calls) and read inputs with `sense <sensor>` |
| Unknown name | `unknown variable 'x' [hint: declare it with let ...]` | declare it with `let` before use, or fix the spelling |
| Calling an unknown function | `unknown call 'x' [hint: call only declared fns/builtins ...]` | use a known builtin or declare a `fn` |
| Program exceeds the limit at guard | outcome `reject`, not an error: check with `guarded_ok(<joint>)` after `set` | check the range before guard (proposals can be compared now) or accept the reject + `hold` |

The correct way to report a guard result (print from a real condition, never an unconditional token):

```hun
set shoulder = guard(999.0rad, shoulder)
if guarded_ok(shoulder) { print("OK") } else { print("REJECT") }
```
(These two lines are statements, not a full program. A runnable example is in SPEC §6.)

## 8b. Setting the same joint twice in one round (D41)

Within one control round (`main` counts as round 0), setting the same joint again with a different value
is always recorded in `reject_reasons` (a `MULTI_SET …` line); it is no longer silent.
An intentional plain sequence (for example a ratelimit probe) keeps the old behaviour: the last value wins.
If the sources cross (the first command came from AI, or the second is an AI read-back value), the second command
is rejected and the first one wins. If you need a multi-step sequence, compute the final value first
and `set` once per round (or spread the steps over several rounds).
The reason for every reject is in the `reject_reasons` field of `--json`, or in `REJECT_REASON …` lines
in text mode. The full-precision motor value is in the `motors_exact` field (for example `0.0527m`),
while `motors` always keeps the old 2-decimal format.
AI values cannot be passed through a user function (provenance would be lost). The error message has a `[hint:]` telling you to inline
the scaling at the guard site, for example `guard(raw * 2.0, joint)` instead of calling a `fn` to scale the value.

### One proposal can command a motor once (D42)

```hun
set elbow = guard(o + 0.0rad, elbow)
set elbow = guard(o + 0.2rad, elbow)   // wrong: o is the same AI value that was already commanded
```

Once a value from `unwrap_untrusted` has commanded a motor through a successful guard,
it cannot be guarded again, even for the same joint with a different value. The second one is
rejected with the reason `already spent … consume once per proposal [hint: …]`
in `reject_reasons` (not a message about another joint). The right way: compute the final
value first and `set` once from that proposal, or wait for a new proposal
in the next round before commanding the next step (one proposal per round). Plain sequences that do not come from AI
can still use multi-set (§8b above) as before.

## 9. The minimal correct program structure

`hun 0` → `robot <name> { joints: ... [sensors: ...] limits: ... [ratelimits: ...] [hold: keep|zero] [fn ...] reflex ... think ... main }`
This order is mandatory; any other order is a compile error. A robot has exactly one `reflex`, and it takes no parameters (D81). limits must cover every joint with the joint's unit; the first statement of reflex/think is deadline;
an unbounded `while` is not allowed; use `for i in A..<B` (bounds are constant integers).
