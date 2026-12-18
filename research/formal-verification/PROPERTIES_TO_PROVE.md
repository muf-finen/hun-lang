# Properties to prove

Phase 3. Five candidate properties, chosen because each is a safety claim
HUN already makes in `SAFETY_CONTRACT.md` and each lives in code small
enough to model. For each one: where it is in the code, the statement, what
was actually done, and what stays outside any proof.

Status words used below:

- **Proved (model)**: a Lean theorem about the Lean model, checked by Lean's
  kernel. Not a statement about the Rust code.
- **Model-checked (mirror)**: Kani proved it for every input of the
  hand-copied Rust mirror in `prototype/rust/src/lib.rs`. Not a statement
  about `src/checker.rs`.
- **Conformance-tested**: model or mirror agreed with the real runtime on
  every generated case. Evidence, not proof.

Notation: one joint with limits `[lo, hi]`, optional rate cap `cap > 0`,
hold policy `keep` or `zero`. State `s = (motor, anchor, travel)`, where
`motor` and `anchor` may be absent. A proposal `v` is a finite number or
non-finite (NaN, ±inf).

---

## P1. Guard accepts only finite values inside the limits

**Code.** `src/checker.rs`, the `"guard"` builtin (line 1350 at `d34edef`)
and `Stmt::SetMotor` (line 1130). Contract rows S1, S2.

**Statement.** If `guard(v, j)` accepts, then `v` is finite and
`lo ≤ v ≤ hi`.

**Assumptions.** The limits passed the load-time check (`lo < hi`, both
finite; `checker.rs` line 712).

**Modelled.** Finite/non-finite, the limits test, the rate test, and the
AI-origin check as a boolean input.

**Done.**
- Proved (model): `guard_accepts_only_in_limits` in `HunGuard.lean`.
- Model-checked (mirror): Kani `accepted_value_is_finite_and_in_limits`,
  for every f64 including NaN, infinities and subnormals. 0.78 s.
- Conformance-tested: 8,938 rounds, 0 mismatches.

**Outside the proof.** The unit check (compile time, and a runtime
comparison of unit strings), the copy of guard in the transpiler runtime
(`codegen.rs` line 145), and everything the host does with the value.

---

## P2. A reject does not move the motor, except where `hold: zero` says so

**Code.** The reject sentinel (`checker.rs` line 1436), `SetMotor`'s skip,
and `apply_hold_zero` (line 56). Contract S1, S12, D39.

**Statement.** If guard rejects, the motor value after the set is the value
before it, unless the policy is `hold: zero` and the joint has no
`ratelimits`, in which case it is 0.

**Done.**
- Proved (model): `reject_leaves_motor` and
  `reject_hold_zero_writes_zero`.
- Model-checked (mirror): Kani `reject_under_keep_leaves_motor`. 0.56 s.
- Conformance-tested: as P1.
- Mutation: removing the "no ratelimit" condition from the model's
  hold-zero branch makes `roundInv_applySet` fail to prove. The D39 rule is
  what the no-ratchet proof (P4) depends on.

**Outside the proof.** `hold` on a trap or a missing sensor (those zero
every uncapped joint at once), `min_period` rejects (D67, which hold every
motor), and several joints.

---

## P3. Every motor value stays inside the joint's limits

**Code.** As P1 and P2, over a whole run. Contract S1 and the wording of
`scripts/property_smoke.py` I1.

**Statement as people read it.** For every round of every run, every motor
value `m` satisfies `lo ≤ m ≤ hi`.

**This statement is false for the current runtime.** Under `hold: zero`, a
reject on a joint with no `ratelimits` sets it to 0, and the checker does
not require `0 ∈ [lo, hi]`. Reproduction and details are in
`ARCHITECTURE_AUDIT.md` §4.

**Statement that holds.** Starting with every motor in limits (or absent),
every motor stays in limits for any sequence of proposals, **provided**
`hold` is `keep`, or the joint has `ratelimits`, or `lo ≤ 0 ≤ hi`.

**Done.**
- Proved (model): `applySet_inLimits`, `round_inLimits`,
  `trace_inLimits` (any number of rounds, any inputs) with exactly that side
  condition.
- Proved (model): `hold_zero_can_leave_limits`, a concrete counterexample
  showing the side condition cannot be dropped.
- Conformance-tested: the runtime produced a motor outside limits in 227 of
  2,000 cases; every one is the excluded configuration, and the model
  predicted every one.

**Decision needed (owner).** Either make the checker refuse `hold: zero`
when `0 ∉ [lo, hi]` for an uncapped joint (then P3 holds unconditionally),
or keep the behaviour and rewrite I1, SPEC §12's D61 sentence and the
`StepReport::commands` doc. The first is a language change and needs a
DECISIONS entry.

---

## P4. No rate ratchet within one round

**Code.** `anchor_rates` (`checker.rs` line 1025), the rate test inside
guard, `rate_eps` (line 47). Contract S3, N1.

**Statement.** For a joint with cap `c` that has a value at the start of a
round, after any sequence of guarded sets in that round,
`|motor − anchor| ≤ travel ≤ c + ε(c)`, where `anchor` is the value at round
start, `travel` is the summed length of accepted steps, and
`ε(c) = |c|·1e-9 + 1e-12`.

**Assumptions.** The joint already has a value (the first command to a
never-commanded joint is free by design, contract N1).

**Modelled.** Integer values on a 1/1024 grid, where f64 arithmetic is
exact and `ε` vanishes for `c` below about 976,000 in the joint's unit.

**Done.**
- Proved (model): `roundInv_applySet`, `foldl_roundInv`,
  `round_no_ratchet`, with `ε = 0` on the grid.
- Model-checked (mirror): Kani `accepted_move_respects_cap_exactly_fails`
  confirms that **without** `ε` an accepted f64 move can exceed `c`. So the
  epsilon is what makes "exactly at the cap" pass, and the f64 statement
  must include it.
- Not finished: Kani `accepted_move_respects_cap_plus_eps` (the f64
  statement with `ε`) ran out of its 900 s budget with no verdict. Float
  subtraction and absolute value make this a hard SAT problem; a bounded
  input range or an SMT back end might finish, but that was not tried.
- Conformance-tested: 8,938 rounds on the grid, 400 cases with arbitrary
  f64 in the Rust mirror test.

**Outside the proof.** Rounds versus time: the cap is per round, not per
second, unless `min_period` is declared and a `Session` is used (N9, S17).
f64 values off the grid are tested, not proved.

---

## P5. An AI value drives only its own joint, once

**Code.** Compile time: `hir.rs` (provenance and implicit-flow checks,
D53). Run time: the origin and spent-episode checks in guard
(`checker.rs` around line 1356), the `fj_round_base` bound (D68).
Contract S4, S5, S6.

**Statement.** A value that came from `propose j = ai(…)` reaches a motor
only through `guard(·, j)`, at most once, and only in the round it was
unwrapped.

**Done.** Not modelled. The Lean model treats "origin bad" as an input flag
and proves only that a bad origin leads to a reject.

**What a proof would need.** A model of the HUN type and effect system
(values carrying an origin through `let`, arithmetic, user functions and
control flow), a typing judgement, and a soundness theorem in the usual
progress-and-preservation style. That is a language-semantics project of
several person-months, not a prototype. The runtime half (origin tags on
values, a spent set) is small and could be modelled like P1–P4.

**Outside the proof.** Presence bits and `overruns()` (the residual
channels listed in S4 and KNOWN_ISSUES), and the host's `AiProvider`
(trusted, N3).

---

## Not chosen, and why

- **Stale sensor data.** HUN has no notion of sensor age. The runtime
  stores sensor values without timestamps, and the contract says host
  sensor values are trusted (N5). There is nothing to prove until the
  language defines staleness. This needs a design decision first.
- **Deadlines and timing.** Wall-clock on a general-purpose OS (N4). Not
  provable at this level.
- **Transpiler equals interpreter (S14).** Provable in principle (a
  compiler-correctness proof), but it would need formal semantics for both
  HUN and the generated Rust. Far larger than everything above.

## How the model is tied to the code

The Lean model was written by reading `src/checker.rs`; it is not generated
from it. Three things connect them:

1. `prototype/rust/src/bin/gen_vectors.rs` runs the **real** runtime
   through `hun_interp::safety` on random one-joint programs (random limits,
   some excluding 0, optional cap, optional `hold: zero`, 1–8 rounds of NaN,
   infinities, out-of-range, exactly-at-cap and random proposals) and
   records each round's verdict and motor value.
2. `HunGuard.lean`'s `main` replays those vectors through the model and
   fails on any difference.
3. `prototype/rust/tests/mirror_vs_runtime.rs` runs the Rust mirror against
   the real `Session` with arbitrary f64 values (not on the grid).

Mutation checks show these comparisons notice a wrong model: changing one
`<` to `≤` gave 500 mismatches.

This is a test-based link. To turn it into a proof about the Rust code, the
guard decision would need to be a pure Rust function that the interpreter
calls (instead of inline code over its hash maps). Kani could then check
that function directly, and the Lean model could be checked against it with
Aeneas or kept as a specification. See `FINAL_RESEARCH_REPORT.md`.
