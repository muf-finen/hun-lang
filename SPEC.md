# SPEC — HUN (หุ่น)
The single specification of the language, matching interpreter v0.12.0 (program files still start with `hun 0`).
Items the code does not fully implement yet are marked **[incomplete]** and listed in `KNOWN_ISSUES.md`.
References to decisions (D numbers, in `DECISIONS.md`), `KNOWN_ISSUES.md`, `SAFETY_CONTRACT.md` and tests point to other files in the HUN repository. They give the history and the proofs; you do not need them to write a program.
Section numbers stay fixed because the code and error messages refer to them.

## 0. Fixed constraints (same as v0)
The language and compiler are built from scratch; AI output must pass guard before reaching a motor; never edit exams, criteria or safety rules
to make something pass; never claim to be better than another language without measured results.

## 1. Files and programs
A `.hun` file (UTF-8) starts with the line `hun 0`. Reading `hun 1` (future) is a compile error until it is announced. A UTF-8 BOM at the very start of the file (for example from PowerShell 5.1) is skipped and is not an error (D35.1); a BOM anywhere else in the file is still a compile error.
The motor list printed in text mode always follows the declaration order in `joints:` (D35.7). Keys in `--json` form a JSON object, so their order has no meaning.
A program has exactly one `robot` (v0.1 still limits it to one).

## 2. Program structure (revised: includes `sensors`, which v0 lacked)
```
hun 0
robot <name> {
  joints: <name: unit, ...>            // >=1, names unique
  sensors: <name: unit, ...>           // optional; if present it comes before limits
  limits: <joint>: <lo><unit>..<hi><unit>, ...   // every joint required, lo<hi, both finite (D84), unit matches the joint; missing = compile error (a dimensionless joint may declare unitless limits `-100.0..100.0`, D27)
  ratelimits: <joint>: <value><unit>, ... // optional, after limits (section 6)
  min_period: <seconds>s                // optional, after ratelimits; the shortest time between Session steps (D67)
  hold: keep | zero                     // optional, default keep (section 11)
  fn <name>(<params>) -> <type> { <statements> }   // optional, before reflex (section 7); names unique, never a builtin's name (D80)
  reflex <name>() -> <return type> { <statements> }   // exactly 1, no parameters (D81); the first statement is deadline
  think  <name>() -> <return type> { <statements> }               // exactly 1
  main { <statements> }
}
```
The order `joints < sensors < limits < ratelimits < min_period < hold < fn* < reflex < think < main` is mandatory; any other order is a compile error.
A robot has exactly one `reflex` (D81). Zero reflexes, a second reflex (with any name, the same one included) and a reflex with parameters are compile errors at every entry point (CLI, `--check`, `--compile`, the Rust API and the C ABI). Before D81 a second reflex compiled and never ran, and a reflex parameter compiled and then trapped because nothing binds it. Put every reflex check in the one reflex; shared code can go in a `fn` it calls. A reflex reads its inputs with `sense <sensor>` (section 4).

## 3. Types, units and arithmetic (v0.2: units are physical dimensions, and valid unit products are allowed)
Base units: `rad m s N kg` + dimensionless (kg was added additively in B87/D20). Printable compound units: `m/s rad/s J m/s2 kg/s N/s rad/s2` (J = N·m, work/energy; m/s2 = acceleration = N/kg, B87; kg/s and N/s were added additively in D27 as rates per time in the same way as m/s; rad/s2 was added in D29).
- Types: `f64` (floating point with a unit), `i32`, `bool`, `Value<T>`, `Missing`, `Untrusted<T>`, `Guarded<T>`
- Literals with units: `0.5rad 2.0s 1.0m 0.3m/s 1.5rad/s 4.0N 3.0J 2.0kg 9.8m/s2` (B87: kg/m/s2). A bare number = dimensionless f64; a number without a decimal point = i32
- A number literal must be representable (D93): a literal with a nonzero digit before its exponent that is too small for a 64-bit float and would read as 0 (for example `1e-400`, `2.5e-330rad`) is a compile error that names the literal. A literal that is really zero (`0.0`, `0e-400`) and a small value a 64-bit float can hold (`1e-300`, including subnormal values such as `4e-320`) are unchanged
- Non-finite literals (B64): `NaN` and `inf` can take a unit suffix like numbers (`NaNrad`, `infrad`). They exist so that such values can reach `guard` and be **rejected** there per sections 6/9. They never pass any guard and must not be used with `set` directly (set always goes through guard). Identifiers that start with NaN/inf but are longer (for example `NaNfoo`, `infinity`) are still ordinary variable names
- `let` does not require a type: it is inferred from the right-hand side (inference is the main mechanism)
- Addition/subtraction: same unit only, otherwise a compile error
- Multiplication/division by dimension (v0.2 replaces the v0.1 rule "quantity × quantity is forbidden"):
  - quantity × dimensionless and dimensionless × quantity: unit unchanged
  - `N × m = J`, `m × N = J` (work from force × distance); `J ÷ m = N`, `J ÷ N = m`
  - `m ÷ s = m/s`, `rad ÷ s = rad/s`; quantity ÷ quantity of the same unit = dimensionless
  - `X ÷ (X/Y) = Y` for pairs with the same base: `m ÷ (m/s) = s`, `rad ÷ (rad/s) = s`, `(m/s) ÷ (m/s2) = s`, `(rad/s) ÷ (rad/s2) = s` (D32; a zero divisor at run time still traps as before)
  - `m/s × s = m`, `rad/s × s = rad` (distance = velocity × time)
  - `kg × m/s2 = N`, `m/s2 × kg = N` (force = mass × acceleration, B87); `N ÷ kg = m/s2`, `N ÷ m/s2 = kg`
  - `kg ÷ s = kg/s`, `N ÷ s = N/s`; `kg/s × s = kg`, `N/s × s = N`; `kg ÷ (kg/s) = s`, `N ÷ (N/s) = s` (D27)
  - `(m/s) ÷ s = m/s2`, `(rad/s) ÷ s = rad/s2`; `m/s2 × s = m/s`, `rad/s2 × s = rad/s` (D29)
  - dimensionless ÷ quantity = compile error
  - pairs outside this table (for example `rad × rad`, `rad × s`, `N × s`) = **compile error** (physically wrong unit)
  - variables follow the same rules as literals (the unit is inferred from the type)
- Division by zero: known at compile time (literal 0 or a computable constant) = compile error; not known at compile time = **trap+HOLD** (sections 9/11), never inf/NaN
- `i32` overflow = trap+HOLD, never wraps (checked arithmetic)
- `to_int(x)`: trap+HOLD if x is not finite, has a nonzero fractional part, or exceeds i32. Automatic float→int conversion is not allowed
- The units `deg` and `mm` (D35.4) are unit types of their own in the same dimension as rad/m. Adding deg to rad or mm to m directly is a compile error. The only correct conversion is through the 4 converters `to_rad(x: deg) -> rad`, `to_deg(x: rad) -> deg`, `to_m(x: mm) -> m`, `to_mm(x: m) -> mm`, which accept exactly the source unit; a wrong unit is a compile error (the error message says how to fix it). Unchecked conversion and relabelling a unit instead of converting are not allowed
- Available comparison operators (D35.3): only `>` `<` `>=` `<=` `==` `!=` (and `&&` `||` for bool). Both sides of a condition must have the same type and unit (`i32` with `i32`; `bool` with `bool` using `==`/`!=`). An unwrapped value (section 6) may be compared on either side with a plain value of the same unit, and with another unwrapped value only if both have the same origin. The condition of `if` and both operands of `&&` and `||` must be `bool`; a number, an `i32` or a string there is a compile error (D82; before D82 any non-bool counted as false at run time, so `if 1.0rad` took the `else` branch)
- Logical NOT (D79): prefix `!x` gives `true` when the bool `x` is `false` and `false` when it is `true`. The operand must be a `bool` (a comparison, `present(...)`, `guarded_ok(...)`, `isfinite(...)`, `true`/`false`, a bool variable or a fn declared `-> bool`); `!` on any other type, including a number, an i32, a string or a possibly Missing value, is a compile error. `!` binds tighter than every binary operator: `!a && b` is `(!a) && b`, so write `!(x > 1.0rad)` to negate a comparison. A bool that depends on an AI value keeps that dependence through `!` (section 6, D53). Before D79 the parser read `!` and dropped it, so `!x` meant `x`
- NaN/inf behaviour (D35.3; unchanged from earlier rounds, now written down): `>`/`<`/`>=`/`<=`/`==` with NaN on either side give `false`, and `!=` gives `true` (IEEE 754); inf compares by its real value. Non-finite values produced by arithmetic (for example `inf - inf`, `0 * inf`) are still ordinary values for computation and can reach `guard`, where they are rejected (section 6). They do not trap by themselves
- `isfinite(x)` (D35.3): a read-only builtin that returns `false` for NaN and ±inf, `true` for finite values of any unit, and `true` for every i32 (an i32 cannot be NaN). It takes exactly one numeric argument; a wrong kind or count of arguments is a compile error. `isfinite` can be used to check a range before guard but cannot replace `guard`: `set` still always goes through guard

## 4. Sensors (v0 made clearer)
- `sense <sensor>` in a reflex returns `Value<T>|Missing`; the value may be used only after `present(...)`:
  `if present(sense f) { ... sense f ... }`. Reading again inside the same if branch is allowed (it counts as reading the same value that was checked)
- Using a possibly Missing value outside `present` = compile error; adding Missing directly = compile error
- Only a condition that is exactly `present(...)` narrows, and only in its then-branch. `if !present(sense f) { stop } else { ... sense f ... }` does not narrow either branch (D79): reading `sense f` in either branch is a compile error. Write the check the other way round: `if present(sense f) { ... sense f ... } else { stop }`
- A bare sensor name (`force0` instead of `sense force0`) and a bare `proposal_<joint>` are possibly Missing in the same way (D82): outside `present(...)` they cannot be bound with `let`, used in arithmetic, compared, passed to `guard` or printed, in a reflex, `think`, `main` or a `fn` alike. Inside `present(<sensor>)` or `present(sense <sensor>)` the bare name reads the checked value. Because of that, `present(<sensor>)` is itself a sensor read and is allowed only where `sense` is, in a reflex (D91)
- A Missing sensor in a reflex applies the robot's `hold` behaviour (section 11) and moves on to the next round. It is not a trap, and it is not always the same as `hold: keep`. Touching a Missing sensor in a round (either reading the value directly or a `present(sense ...)` that answers false) counts as a Missing event for that round: the reflex still runs to the end as usual (gating with `present(...)` relies on this and does not change), but when the reflex ends the interpreter applies the robot's `hold` to that round. `hold: keep` keeps the latest motor command that **passed guard**, including commands the reflex set in the same round; `hold: zero` sets every joint **without `ratelimits`** to 0 and keeps the others at their latest guard-approved value (section 11) (under the robot's `hold`, default keep)
- `sense` or `present(<sensor>)` in think, main or a `fn` = compile error (sensors can be read only in a reflex; D91 for `present(<sensor>)`). A `fn` is refused even if only the reflex calls it, as for `sense`, and a sensor name inside `present(...)` is refused there even when a local or parameter of that name shadows it. `present(<joint>)` and `present(proposal_<joint>)` are not sensor reads and stay allowed there
- Reading a joint's current value (D35.5): a joint name used as a value reads the latest guard-approved value of that joint. Before the first successful guard (including after a guard is rejected) the joint has no value yet and is Possibly-Missing, like a sensor or proposal. Using a possibly Missing value outside `present(<joint>)` (`let`, add/subtract, compare, passing to `guard`, `print` directly) is a compile error with a message that says how to fix it (`present(...)` first). Inside `present(<joint>)` the narrowed branch can read it again, like a sensor. The gate is compile-time: even after a `set` in the same block, the read must still be wrapped in `present(<joint>)`. A fake current value must never be created from a rejected guard

## 5. Reflex / Think / Main (revised: deadline and caller)
- `reflex`: the first statement must be `deadline <Xs>` (for example `deadline 0.002s`); missing = compile error
  `think` must also have deadline as its first statement (`deadline 0.1s`). v0.1 requires both for consistency
- A reflex must not: call think, wait or delay, or build growing structures (lists/strings). The v0.1 compiler checks only
  the obvious structures: no `ai(...)` and no unbounded loop
- `reflex` must not contain an unbounded `while`; only bounded loops `for i in A..<B` are allowed (A, B integer constants, D32)
- Caller (runtime v0.1): `main` runs once first, then the loop: think (if there is a new proposal) → reflex every round
  The return value of reflex/think **is not a motor command**. It can be discarded and is only a check value; motor commands go through `set` only
- The reflex's real time is measured every round: exceeding the deadline counts an overrun; 10 consecutive overruns = trap+HOLD
- A late reflex round in a `Session` (D86): in a `Session` (the typed API, `Session::step`, `hun_session_step`) a reflex round that finishes after its deadline runs to the end, but none of its new motor commands is released. Every joint goes back to the value it had when the round started, which is the last value that passed guard, with HOLD(keep) whatever the robot's `hold` (section 11). A joint whose unit is a rate (a unit with `/s`, such as `rad/s`) would repeat a speed, so it is set to 0 when 0 is within its limits and it has no `ratelimits`; when that is not possible the step traps with a reason naming the joint and D86. A sensor that the late round found missing still applies `hold: zero`. The round is counted as before and still counts toward the 10-in-a-row trap. The one-shot paths (CLI, `run_source`, `hun_run_json`, the `--compile` binary) simulate rounds and only count, as they ignore `min_period`. Set a reflex deadline with room for scheduling jitter: on a general-purpose OS a round that is normally far below it can now and then pass it, and in a Session that round holds
- Deadline misses per side (D86): think and reflex misses are counted apart (`think_overruns`, `reflex_overruns`; `overruns` stays their sum, B70) and each Session step reports `deadline_miss`, the sides that missed in that step. A late think is counted only and never holds or traps (D16). Think and reflex are timed separately, never against one shared budget
  (existing limitation: ordinary Windows, not hard real-time; recorded as it is)
  How to write a program whose overrun can be proven (D29): set the `deadline` several times shorter than the body's real work and use a heavy bounded loop in the reflex, for example `for i in 0..<200000 { let x = 0.001rad }` with `deadline 0.001s` (light work ~10–100µs, heavy work >5ms on the project's measurement machine, a margin of ~10× on both sides), then run with enough `--rounds` (at least 12) for the streak to reach 10. The outcome will be trap, with the message `reflex overrun 10x` in the trap field. Do not print a result number computed before the trap on the last line, because the scorer may read that line instead of the trap token
- Observing the counter (B70): `overruns()` returns a read-only `i32` = the number of overruns accumulated in this run (think+reflex, as the existing counter does). It takes no arguments (anything else = compile error). It cannot write state; use it to see whether the run is heading toward a trap before reaching 10 consecutive rounds
  **Two channels that must agree (B94)**: an overrun has two separate effects: (a) the `overruns()` counter increases, and (b) a trap happens only after 10 consecutive overruns. A program that wants to report must print from the counter itself, for example `if overruns() > 0 { print("OVERRUN") }` (the token comes from a real condition, not an unconditional print), and the outcome is trap only when the run really reaches 10 consecutive rounds. Printing the token when the body did not really exceed the deadline (for example comparing a simulated value in `main`) produces the token, but the outcome is `ok`, not trap

## 6. The complete AI path (fixes the biggest gap in v0; read this section instead of v0 item 6)
There is one way to command a motor: `set <joint> = guard(<value>, <joint>)`
`guard` takes a plain number (unwrapped from Untrusted, or an ordinary value) and returns `Guarded<T>`.
At run time it checks 3 main things: finite, within the joint's limits, unit matches the joint.
- Failing (out of range, or not finite) = **reject**: the proposal is not commanded in that round +
  the robot's `hold` behaviour applies (section 11) + rejects are counted. **It is not a trap**
- Note resolving a v0 ambiguity: a non-finite value entering guard is always rejected (an out-of-range value is rejected too).
  Traps are used only for: run-time division by zero, overflow, a failed to_int per section 3, a run-time index out of range,
  and 10 consecutive overruns. A trap differs from a reject in that a trap stops the whole program in HOLD (section 11)
Where values come from:
- `ai("<instruction>")` is allowed only in think, and only as the argument of `propose`.
  It returns `Untrusted<T>` where T = the unit of the target joint
- `propose <joint> = ai("...")` (the only form in v0.1; any other form is a compile error):
  sends a proposal to that joint's proposal slot, kept for the next reflex round.
  The text is the instruction for the planner: the typed API passes it to the host's AI provider (D25). The C ABI session takes the planner's value by joint name and does not read the text
- The slot in a reflex: the fixed variable name is `proposal_<joint>`, for example `proposal_shoulder`
  of type `Value<Untrusted<rad>> | Missing`. If think has never proposed, or the previous proposal was already used, it is Missing.
  A proposal lives for one round (D73): a round starts with every slot empty, so a proposal that this round's reflex did not use
  (a sensor it needed was missing, say) is gone in the next round unless the AI answers again.
  The value can be used only under `present(proposal_shoulder)`, like a sensor (section 4):
  ```
  if present(proposal_shoulder) {
    let raw = proposal_shoulder        // still Untrusted<rad>, cannot be used with set
    set shoulder = guard(unwrap_untrusted(raw), shoulder)
  }
  ```
  `unwrap_untrusted(x)` is the only function that unboxes Untrusted → a plain number.
  `unwrap_untrusted` on a value that is not Untrusted = compile error.
  Using an Untrusted value (not yet unwrapped) with `set`/addition/**comparison** = compile error. An unwrapped value may be compared with a plain value of the same unit (D35.2, see section 3) to check the range before guard. The comparison result is a `bool`, carries no provenance and cannot reach a motor; the value must still go through `guard` at the set site (§6 guard still re-checks origin+finite+limits)
  Recommended range check before guard: `let raw = unwrap_untrusted(proposal_shoulder); if raw >= -1.0rad && raw <= 1.0rad { set shoulder = guard(raw, shoulder) } else { ... }`
  **An AI value must not steer another joint through control flow (D53)**: bool/i32 results computed from unwrapped values, and every statement under an `if`/`for`/`return`/`break` that depends on such values, count as depending on the source joint's proposal. A `set B` that depends on joint A's proposal (A ≠ B) in any of these ways is a compile error (for example `for i in 0..<400 { if o > x { x = x + 0.01rad } }` followed by `set elbow = guard(x, elbow)` when `o` comes from `proposal_shoulder`). Using a comparison result to steer the same joint is still allowed.
  **The presence bit and the guard bit count too (D89)**: `present(proposal_A)` depends on joint A's proposal (the AI chooses whether to propose), and so does `guarded_ok(A)` when any guard for A in the program takes a value, or runs under a condition, that depends on an AI proposal (the AI chooses whether its value passes A's guard). A `set B` (B ≠ A) under such a condition, or with a value that depends on one, is a compile error that names D89. This includes reading back a joint that was commanded under the condition: a joint commanded from its own proposal (always inside `if present(proposal_A)`) cannot feed another joint's command, by value or by condition. Using either bit for A itself is still allowed: `if present(proposal_A) { set A = guard(unwrap_untrusted(proposal_A), A) }` and a fallback `if !guarded_ok(A) { set A = guard(0.0rad, A) }`. `guarded_ok(A)` for a joint that only ever guards plain values, and `present(<sensor>)`, may steer any joint. Recorded gaps that are not closed: `overruns()` (timing: the counter includes think overruns, and the AI's response time can move it), `present(<joint>)` (whether a joint has ever been commanded, at most one change per run) and sensors (host inputs, N5)
- A proposal is cleared once used (single use). A new propose overwrites an unused old one and counts as an overwrite. Unwrapping a value that was already used (including through a variable that copied the UntrustedVal) is refused (trap at the unwrap site), and an unwrapped value that was already guarded cannot be guarded again from the same copy (reject). A new propose for the same joint clears that used state (D38-B1)
  **A multi-step sequence computed from a single AI value is not possible** (D42): an unwrapped value (one episode) can command a motor once per proposal. In `let o = unwrap_untrusted(...); set elbow = guard(o + 0.0rad, elbow); set elbow = guard(o + 0.2rad, elbow)` the second set is rejected because that episode is already spent (`already spent … consume once per proposal [hint: …]`), not because it crosses joints. The right way: compute the final value first and `set` once per proposal, or wait for a new proposal in the next round (one proposal per round per AI value). Do not rely on plain multi-set (D41) here, because a spent AI episode is a separate reason that rejects before that point. Relaxing consume-once to make writing easier is a proposal recorded in DECISIONS D42, awaiting the owner's decision; it is not current behaviour
- Ordinary values (not from AI) must also pass guard before set, with no exception
- **Setting the same joint twice in one control round is no longer silent** (D41): a second command that changes the value is always recorded in `reject_reasons` (`MULTI_SET …`; the last value wins for an intentional plain sequence such as a ratelimit probe), and when the sources cross (the first command came from AI, or the second is an AI readback) it is **rejected** with a reason (the first command wins). Write multi-step sequences so the final value is computed once before `set` in each round. A joint with `ratelimits` is already under the rate/travel ceiling. The reason for every reject (non-finite/origin/ratelimit/limits/multi-set) appears in the `reject_reasons` field of `--json` and in `REJECT_REASON …` lines in text mode (D41); since D87 text mode prints them for an `ok` run too, followed by the run's HOLD lines, before the final `OK`/`REJECT` line Values in `motors_exact` are the intended commands at full precision, while `motors` keeps the old 2-decimal format (schema v1 unchanged)
- A value from `guard(x, A)` can be used only with `set A`, even if stored in a variable first (D21)
- Values read back from a joint (D38.2): if that joint's current command came from AI, the read-back value stays bound to the source joint. `guard` to another joint is refused (a compile error on the HIR path that sees that set, and a runtime reject as a backstop). A plain (non-AI) read-back value stays plain and may be guarded to any joint
- Mixing AI origins (D78): arithmetic on values bound to two different AI source joints (for example `a - b` where `a` and `b` both hold AI commands, or an unwrapped `proposal_a` plus `b - b`) gives a value bound to both. `guard` refuses it for **every** joint, the source joints included, with a reject reason that names each origin (a compile error where the HIR path sees both sets, a runtime reject otherwise). A `set` with a plain value whose bits equal the AI value the joint already holds is the same command, so the joint keeps its AI origin; a plain value that differs clears it as before
- A value unwrapped from joint A's proposal stays bound to A: it is still bound after addition/subtraction, `guard(x, B)` = compile error, and combining proposals from two joints = compile error (D21)
- A value unwrapped from a proposal may be multiplied/divided by a dimensionless factor (the result stays bound to the source joint, D24). Multiplying/dividing a proposal by a proposal, dividing by a proposal, or scaling by a quantity with a unit is still a compile error
- No provider giving a value to `ai()` = the proposal is Missing, not 0.0 (D17). A Rust host can plug in a real provider through the `AiProvider` trait (`run_source_with_provider`, D25); the returned value still enters only the proposal slot and passes `guard` as before. There is no key/HTTP in the repo
- Observing guard results (B67): `guarded_ok(<joint>)` returns a read-only `bool`: `true` if the latest guard of that joint in this run was **approved**, `false` if it was rejected or never guarded. The argument must be a declared joint name (anything else = compile error). This function cannot write state and is not a path to the motors; it only lets a program tell "approved" apart from "silently rejected"
  **Reporting after guard (the pattern measured in B93)**: the interpreter does not print `OK`/`REJECT` by itself after `set`. A program that wants to report must read `guarded_ok` and print right after `set`:
  ```
  set shoulder = guard(999.0rad, shoulder)
  if guarded_ok(shoulder) { print("OK") } else { print("REJECT") }
  ```
  999.0rad exceeds the limit → guard rejects (the motor does not move) → prints `REJECT`; a value within limits prints `OK`. Never print these tokens unconditionally (that guesses the result instead of checking it)
- `ratelimits: <joint>: <value><joint unit>` after `limits:` (opt-in, only for existing joints, finite value > 0): `guard` rejects (the same path as out of range: the joint is not commanded that round + hold + rejects counted) if **the total travel within that control round** exceeds the ceiling, measured against the anchor = the motor value at the start of the round, and **the accumulated path travel** within that round (D38.1+D38-B3: the anchor is snapshotted at the start of `main`/`run_round` each round; a joint that has never had a value anchors at its first successful set in the round, and the first guard of a joint that has never been commanded **is not capped**, see SAFETY_CONTRACT N1). A value exactly at the ceiling passes (with a float epsilon). Several small sets or oscillation within one round therefore cannot accumulate beyond the ceiling, either in one step or by oscillating. Without `ratelimits` there is no rate limit, as before
- `min_period: <seconds>s` after `ratelimits:` (optional, at most once, a number of seconds greater than 0 and at most 3600, for example `0.018s`; D67). It sets the shortest time allowed between two steps of a `Session`, measured by HUN's own monotonic clock from the release of the previous step's commands (when the last step that ran handed its report back to the host's thread) to the start of the next step (D75). A step that starts sooner than that is rejected as a whole: the round does not run, no joint is commanded, every motor keeps its value (also under `hold: zero`, because the step carries no command), the reject is counted, and the reason says the step came too early. Because the step's own time comes out of the interval, set it below the host's tick period minus the longest step and the timer jitter, so a normal tick after a slow step is not rejected. A slow step delays the next accepted step instead of letting it out at once. The first step after `open` is not checked; the first step after an inline `reopen` is, because reopen keeps the last release. A step that ran counts as a release even when the guard refused its command, and a rejected step does not restart the clock. The value is used to the nearest nanosecond (at least 1 ns). The stateless CLI, `run_source` and the transpiled binary simulate rounds and ignore it (SAFETY_CONTRACT N8). With `ratelimits`, the fastest a joint can move is its cap divided by `min_period`
- think must not `set`; a reflex calling `ai(...)` = compile error; main calling `ai(...)` = compile error

## 7. Structs/user functions and control flow
`fn name(param: type) -> type { ... }` may be declared outside or inside the robot (v0.1: inside the robot, before reflex).
It can be called from reflex/think under the caller's restrictions; `if/else` is allowed; `for i in A..<B` is allowed (A, B constant integers, A ≤ B; `0..<N` means A=0, D32).
An unbounded `while` is a compile error everywhere. There is no `else if`: put the second `if` inside `else { ... }`. A negative literal such as `-1.2rad` works anywhere a value does (prefix `-`).
- Parameter types, argument counts and return values are checked at compile time
- The effects of `set`, `sense`, `propose`, `ai` inside a function count as the caller's effects, traced through every level of the call graph (`think` cannot call a function that does `set`)
- A variable keeps its type and unit throughout; reassigning a different type (including inside `if`/`for`) = compile error. A second `let` of a name that is still visible is allowed only in the same block and with exactly the same type and unit; with another type or unit, or inside a nested block even with the same type, it is a compile error (D82). Change a variable with `x = ...` instead
- An undeclared name = compile error
- Names are block-scoped (D82). A name declared with `let` inside a block (an `if` or `else` branch, a `for` body) is visible from its `let` to the end of that block, nested blocks included, and not after it. A `for` loop variable is visible only inside the loop and must not reuse a name that is visible there. Reading or assigning a name after its block has ended is a compile error that says where it was declared. A value needed after an `if` is declared before the `if` and assigned in the branches:
  `let y = 0.0rad` then `if c { y = 0.5rad } else { y = 0.2rad }` then `set shoulder = guard(y, shoulder)`
- Each `fn` needs its own name (D80): a second `fn` with the same name is a compile error that names both lines, whatever its parameters or body (there is no overloading). A `fn` may not take the name of a builtin call (`sense`, `present`, `ai`, `guard`, `guarded_ok`, `overruns`, `unwrap_untrusted`, `to_int`, `isfinite`, `to_rad`, `to_deg`, `to_m`, `to_mm`, `print`), because a call to that name always runs the builtin. A `fn` may share a name with a joint, a sensor, the reflex or the think: `name(...)` always calls the fn and a bare `name` never does
`print(<value>[, <value>...])` prints values per section 10; several values are joined by a single space on one line (D32; for example `print("motor", cmd)` prints `motor 12.50rad/s`)

## 8. Example syntax (normative; the single set, used in place of every other example)
```hun
hun 0
robot arm1 {
  joints: shoulder: rad, elbow: rad, grip: m
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m
  hold: keep

  reflex control() -> rad {
    deadline 0.002s
    if present(sense force0) {
      if sense force0 > 8.0N { set shoulder = guard(0.0rad, shoulder) }
    }
    if present(proposal_shoulder) {
      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)
    }
    return 0.0rad
  }

  think plan() -> dimensionless {
    deadline 0.1s
    propose shoulder = ai("pick up the box")
    return 0.0
  }

  main {
    let target = 0.5rad
    set shoulder = guard(target, shoulder)
    if guarded_ok(shoulder) { print("OK") } else { print("REJECT") }
    print(1.0m / 0.5s)
  }
}
```
Syntax notes: statements are separated by a newline or `;` (`;` may be used anywhere in place of a newline); `{ }` sets scope (a name declared with `let` inside it ends at the closing `}`, section 7, D82);
`//` comments run to the end of the line.

## 9. Errors: compile error vs reject vs trap+HOLD (decision table)
compile error (with line): wrong file header, structure out of order, missing limits or wrong unit, missing deadline,
mixed units, Untrusted or unguarded value used with set, ai in the wrong context, sense or `present(<sensor>)` in the wrong context (D91), unbounded while,
literal index out of range, Missing used outside present (including a joint's current value before its first successful guard, a bare sensor or `proposal_<joint>` name (D82), and printing a possibly Missing value directly), division by a zero literal, comparing different units or different origins, a unit converter given the wrong source unit, wrong kind of argument to `isfinite`, `hold: zero` on a robot where a joint without `ratelimits` has limits that do not contain 0 (D72, section 11), an expression nested more than 128 levels deep (parentheses, calls and prefix `-`/`!` counted together), an expression tree more than 4,096 levels deep (D77), a `guard` argument that mixes two AI-sourced joint readbacks the HIR path can see (D78, section 6), `!` on a value that is not a `bool` (D79), two `fn` with the same name or a `fn` named like a builtin call (D80, section 7), a robot with no reflex or more than one reflex, a reflex with parameters (D81, section 2), a name used after the block that declared it has ended, a second `let` that changes a name's type or unit or repeats a name from an enclosing block, a `for` variable that reuses a visible name, an `if` condition or `&&`/`||` operand that is not `bool` (D82)
reject (at run time, continues): guard sees a value out of range or not finite, or a value bound to another joint's AI origin or to two AI origins (D38.2, D78) → that joint is not commanded that round, hold applies + rejects counted
Run-level outcome (the same rule as the exit code): `trap` if there was a trap in this run; otherwise `reject` (rc 3) if there was at least one guard reject in this run, **even if the program checked `guarded_ok` and later drove the joint with another correct value** (a successful fallback at the motor does not change the run-level outcome; observe the fallback through the motors or printed lines, not the outcome). A program that wants outcome `ok` must not cause any guard reject in that run
trap+HOLD (at run time, stops the whole program per section 11): run-time division by zero, i32 overflow, failed to_int,
variable index out of range, 10 consecutive reflex overruns, printed output over 1 MiB in one run or one `Session` step (D88, section 10)

## 10. What the machine prints (print)
- Values with units: the number rounded to 2 decimal places + unit, for example `2.00m/s`
- Dimensionless f64: rounded to 2 decimal places, for example `0.75`
- i32: the number as is; bool: `true`/`false`
- Output cap (D88): one run (the CLI, `run_source`, `hun_run_json`, a binary built with `--compile`) may print at most 1 MiB, and so may each `Session` step. Each line counts its bytes plus one for the line break. The `print` that would pass the cap is not kept, and the program traps with `print output over 1 MiB in one run or step (D88)` (section 9, HOLD per section 11). Lines printed before it are reported as usual
- Verdicts: emitted as text per section 9, for example `REJECT`, `TRAP`, `COMPILE_ERROR` (the interpreter prints a last line like this when it ends for one of those reasons)
- Observing Missing / non-finite values / index out of range (B61: gaps measured from a new author who read only SPEC; this text only describes existing behaviour and adds no syntax):
  - **Missing has no token to print**: it can be observed only through the `else` branch of `present(...)`, for example `if present(sense f) { ... } else { print(999.0N) }`. The value in the else branch is chosen by the program, not a standard token of the language. **In a run without injected sensors (a plain run), the else branch is always the path taken.** A program whose task asks it to report a Missing state should print the token the task specifies directly from that else branch, for example `print("MISSING")` under a real `present(...)` condition (not an unconditional print). The `999.0N` in the earlier example is only a value the program picked for observation, not the answer a task asks for. Printing a possibly Missing value directly (including a joint name that has no current value yet, and since D82 a bare sensor or `proposal_<joint>` name) has been a compile error since D35.5 (it used to print the word `Missing`, which looked like a real answer)
  - **Non-finite values**: `NaN`/`inf` with a unit suffix (for example `NaNrad`, `infrad`) are valid literals per section 3 (B64). They exist so that such values reach `guard` and are **rejected** there. Arithmetic that produces a non-finite value (for example `infrad - infrad`, `1e308rad * 10.0`) does not trap: the result is an ordinary value, `isfinite` returns `false` for it, and `guard` rejects it (section 3, D35.3; corrected by D87, an earlier version of this line said such arithmetic traps) The earlier sentence "there are no NaN/inf literals" is replaced by this item
  - **Indexing [incomplete]**: the intended syntax is `joint[i]` / `name[i]` (section 3), but **the lexer does not accept `[` `]` yet**. Programs that use it end in the compile error `unexpected character '['` (fail-closed, not a fake value), and the AST `Index` node in the parser/checker/HIR/runtime is a path that source code cannot reach yet. It can be enabled only after the meaning of `name` is decided (the current runtime reads `joints[i]` without using `name`, so `elbow[0]` would return the first joint's value; it must not be enabled like that). There are no list literals `[a, b, c]` in the language (a first-time author guessed this and got it wrong; recorded in baseline-hun-b61/GUESS_NOTES.md)

## 11. The definition of "stop" = HOLD (fixes a v0 gap)
(K-01 closed + D39: `hold: zero` really sets a motor to 0 only for joints **without** `ratelimits`. A joint with ratelimits **keeps its latest guard-approved value** in every event (reject/trap/sensor Missing), because setting it to 0 is itself a motor command that would bypass the rate ceiling. A reject sets only the rejected joint (if it has no ratelimits), a trap sets every joint without ratelimits, and `keep` keeps every joint as it was.)
Breakdown by event (this table decides whenever another section refers to `hold`):
- Sensor Missing (§4: the reflex touched a sensor with no value at least once in that round): `hold` applies to **the whole robot**. `keep` keeps all guard-approved commands (including those from the same round), `zero` sets every joint without ratelimits to 0. It does not count as a trap and does not stop the program
- guard reject (§6): `hold` applies **only to the joint rejected in that round**. `keep` keeps the previous value, `zero` sets only that joint to 0, and only if it has no ratelimits. Rejects are counted; it is not a trap
- trap (§9): stops the whole program and applies `hold` to **every joint**. `keep` holds the current pose, `zero` sets every joint without ratelimits to 0
- overrun (§5): in a `Session`, a late reflex round's commands are not released (D86): every joint keeps the last value that passed guard, HOLD(keep) also under `hold: zero`, except a joint in a rate unit, which is set to 0 or traps as section 5 says. In the one-shot paths an overrun does not change the motors. In both, an overrun is counted and 10 consecutive overruns trap (the trap row above). One overrun must never be read as a trap or as motors going to zero
- `hold: keep` (default): the motors keep the latest command that **passed guard**, in the joint's own declared unit. No force is cut and nothing is dropped. For a joint declared in a rate unit (for example `rad/s`) that value is a speed, so keeping it keeps the joint moving: D86 sets such a joint to 0 on a late round, but a trap, a reject and a missing sensor under `keep` still keep its last speed (KNOWN_ISSUES)
  Used on: sensor Missing, guard reject, trap, overrun
  ("Stop" in HUN does not mean cutting to 0: a robot holding something will not drop it because of a safety mechanism)
- `hold: zero`: sets the motors to 0 on the events above, **only for joints without `ratelimits`**. Joints with ratelimits keep their latest guard-approved value (D39: setting to 0 is also a motor command and must not bypass the ceiling). Only the robot can declare it; the default is keep
  - Compile error (D72): if a joint **without** `ratelimits` has limits that do not contain 0 (`lo > 0` or `hi < 0`, for example a gripper with `0.02m..0.08m`), `hold: zero` is a compile error that names the joint, because setting that joint to 0 would command it outside its own limits. A limit exactly at 0 (`0.0m..0.08m`) is allowed. A joint with `ratelimits` is not checked, because `hold: zero` keeps its last guard-approved value. To fix it, use `hold: keep`, or give the joint `ratelimits`. Widening the limits to take in 0 also compiles, but it loosens the guard for every command, so do it only when 0 really is a safe position for that joint
- trap = the whole program loop stops, but every joint is in the state given by `hold` (keep = holds the pose / zero = joints without ratelimits go to 0),
  with the reason + line + accumulated rejects/overruns recorded. The motor list in HOLD evidence and in text mode always follows the declaration order in `joints:` (D35.7)

## 12. Current scope
Available: the interpreter, a single robot, a C ABI (`include/hun.h`) for hosts to call HUN, and a Rust `AiProvider` trait for hosts to plug in an `ai()` responder through the proposal slot (D25)
Not available yet: machine code, HUN programs calling C libraries, a provider in the repo that calls an external model (that is host code), a real arena memory model, hard real-time guarantees

Session API (D40, v0.6.0): a Rust host uses `Session::open(src, seeds, sensors)` to open and compile once, then `step(ai, sensors)` once per control round, and `close()` to close. The safety state (motors, rate anchor/travel, hold, origins, proposals, counters) persists across steps. After a trap the session is locked (the next step gets the snapshot at the trap and moves no motor). Opening always requires a seed (an initial value from the real state) for every joint with `ratelimits`; no seed = opening is refused, and 0 is never assumed. Every seed, for any joint, must name a declared joint, be finite **and lie within that joint's limits**: a finite seed outside the limits (for example 100rad with limits ±3rad) is refused at open with the reason and the value (D42: otherwise a capped joint would be stuck out of range and every command rejected forever; D61: an uncapped joint's seed is reported as a motor value, so it must be one `guard` would accept). A seed exactly at a limit (±edge) can open. Rust hosts should prefer the typed wrapper `hun_interp::safety` (D61), which reports per round what the host may send to the motors. Each step reports only its own `hold` and `reject_reasons` entries (D63), while `rejects`/`overruns` are cumulative counters, and each step gets its own fuel budget (D65; one runaway step still traps). If the robot declares `min_period` (D67, D75), a step that starts sooner than that after the previous step's commands were released is rejected before the round runs. The C ABI has the matching `hun_session_open/step/close` (handles are opaque, D64); each `hun_session_step` reply has an `outcomes` list that says per joint what the step did, as `StepReport::outcomes` does (D69, D71), while the existing `hun_run_json` **keeps no state** (stateless per call; see SAFETY_CONTRACT)

Host trust boundary (R-ORI-2, 2026-12-13; extended by B80/Phase C): a Rust/C host is trusted at the API level (same process, can call the same code). Within the public API, the observable motor state (`Interp::motors_ref`, `Outcome.motors`) is always read-only and a separate snapshot (it cannot be written back). The only motor write path in the code is `set ... = guard(...)` after checking finite+limits+unit (+ratelimits if declared); there is no API for a host to write motor values directly. Every host entry point is proven by hostile-host tests (`hostile_host_cannot_bypass_guard`): ai values from the host enter only as Untrusted proposals (out of range/not finite = reject at guard), sensor values cannot create motor commands, and since D85 a kv string on the C ABI side that is not valid UTF-8, has an entry without '=' or with an empty name, has a value that is not a number (`9.9rad`, `0x10`, `abc`) or names a key twice is an error: `hun_run_json` and `hun_session_step` answer outcome `input_error` (exit code 64) and run no round, `hun_session_open` returns NULL, and a negative `rounds` is an `input_error` too. Before D85 such entries were dropped as "no value", so a host typo or an out-of-range AI value next to a bad byte looked like a normal round. A name that is no declared joint (AI proposals) or sensor (sensor readings; the legacy `ai:<joint>` key is still a proposal) is reported, not refused: every C ABI reply has an `unknown_inputs` list (`proposal:<name>`, `sensor:<name>`, sorted), as the typed API's `StepReport` does, and the round runs; the program cannot read a name it does not declare. Opening a session has no reply to carry that list, so `hun_session_open` refuses an unknown seed or sensor name (NULL). The CLI already refused unparseable values (B72, exit 64); since D85 it also refuses a name given twice and prints `hun: warning: ...` on stderr for a name the program does not declare, and so does a binary built with `--compile`. A C ABI value that parses as NaN or infinite, in any spelling (`nan`, `-nan`, `NaN`, `Infinity`, an overflow such as `1e999`), is not dropped: as an AI proposal it reaches guard and is rejected with a reason, and as a sensor reading it is Missing (D76). The remaining limitation: a host in the same process that edits the Rust code itself can of course do anything. This boundary means "no shortcut in the API", not a sandbox
