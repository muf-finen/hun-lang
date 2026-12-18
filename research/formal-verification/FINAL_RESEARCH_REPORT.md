# HUN formal verification and AI-assisted optimization: final report

Research only. No production code was changed. Everything quoted as a
result was run, at commit `d34edef` unless noted, with the commands in
`prototype/README.md`. Estimates are marked as estimates.

Companion documents: `ARCHITECTURE_AUDIT.md` (what the code is),
`PROPERTIES_TO_PROVE.md` (the five properties in detail),
`prototype/README.md` (how to reproduce every number here).

## Decision: CONDITIONAL GO

Use Lean for HUN, but only in a narrow role: as the precise specification
of the guard-and-hold rules, with proofs about that specification and an
automatic check that the real runtime matches it. Do not plan to prove the
interpreter, the transpiler or the type system in Lean now.

The conditions:

1. The guard decision has to become a pure Rust function that both the
   interpreter and the transpiler runtime call. Until then, no proof can
   reach the code that runs (see §4). This is a production refactor and
   needs the owner's approval.
2. The `hold: zero` question (§3) has to be decided, because the property
   people most expect, "motors stay inside limits", is false today in one
   configuration.
3. The Lean and Kani checks stay outside the required gate until they have
   run cleanly for a while; they must never slow down or block the normal
   build without a decision.

If condition 1 is refused, the recommendation drops to **NO-GO for proofs
about the implementation**, and Lean is worth keeping only as a written
specification with the conformance test.

## Answers to the seven questions

| Question | Answer | Evidence |
|---|---|---|
| 1. Can HUN formally prove meaningful safety properties? | Yes, for a model of one joint's guard and hold rules: in-limits acceptance, reject behaviour, limits over any trace (with a condition), no rate ratchet | 10 Lean theorems, 0 `sorry` |
| 2. Can the proofs be connected to actual execution? | Today only by testing: 8,938 rounds of real-runtime output matched the model exactly. A real proof link needs the refactor in condition 1 | conformance replay; Kani on the whole interpreter did not finish in 25 min |
| 3. Can AI help discover algorithms or proofs? | It helped here with proofs (all Lean proofs were written by an AI and checked by Lean's kernel) and with finding a property that fails. It did not discover any new algorithm. Published cases (§6) show AI writing kernel-checked proofs at large scale | this prototype; Alpöge's RH formalization; SymCrypt/Aeneas |
| 4. Can formal verification enable safer compiler optimization? | In principle, by proving a check redundant before removing it. For HUN today there is nothing worth removing: the guard costs 3.3 ns | §5 |
| 5. Can HUN become faster without weakening safety? | Yes, but the time is in the interpreter, the per-step thread hop and string-keyed maps, not in the safety checks. Those changes do not need proofs to stay safe; they need the existing tests | `session_step/pick` p50 38.88 µs vs guard 3.3 ns |
| 6. Is there a real advantage over alternatives? | A small one, in assurance and documentation, not in features: a stated, machine-checked rule set that a reviewer can read in one file, tied to the runtime by a test that fails on any change | §8 |
| 7. Is it worth the cost? | The narrow version is, at an estimated 1–2 weeks of work. A full verified implementation is not, at this stage of the project | §9 |

## 1. What HUN can do today

From `ARCHITECTURE_AUDIT.md`. HUN is a Rust interpreter (std only) with
one motor path, `set j = guard(x, j)`. The guard checks finite, limits,
unit, per-round rate and AI provenance, and on a reject applies `hold`.
Every safety claim in `SAFETY_CONTRACT.md` (S1–S18) is tested by named
tests. None is proved. The guard logic exists twice: in the interpreter
(`checker.rs`) and in the transpiler's runtime (`codegen.rs`), kept equal by
a differential test.

## 2. The approaches compared

The five strategies from the brief, judged against this code base.

| Strategy | What it would prove | Fit for HUN now | Verdict |
|---|---|---|---|
| A. Independent Lean environment | Nothing by itself; a place to keep models and proofs | Cheap: Lean core, one file, 1 s to check | Yes, as `research/` (done) |
| B. Formal semantics of HUN | Meaning of every HUN program; base for type soundness (P5) and transpiler correctness | Large: parser, types, units, effects, provenance. An estimate of several person-months | Not now |
| C. Lean proofs of runtime invariants | P1–P4 about a model of guard/hold | Small, done in the prototype | Yes |
| D. Verified compiler transformations | That the transpiler preserves meaning | Needs B for both source and target. CompCert shows it can be done for C, with parsing and linking still outside the proof; Alive2 shows that bounded translation validation, a cheaper form, finds real compiler bugs | Not now |
| E. Lean in CI | Proofs and conformance re-checked on every change | 1 s check + 0.85 s replay, but a 264 MB download (1.3 GB unpacked) | Later, as a separate non-blocking job |

Tools for the Rust side, so a proof can reach the real code:

| Tool | Kind | What it gives HUN | Cost seen or read |
|---|---|---|---|
| Kani (tried) | Bounded model checker (CBMC) | Proofs for every input of a small pure function, f64 included | Easy on the mirror (under 1 s per harness). The whole interpreter did not finish. Concurrency is out of scope, so `on_big_stack`'s thread is treated as sequential |
| Aeneas (not installed) | Safe Rust → pure Lean model | A Lean model generated from the real function, so the hand model could be proved equal to it | Supports a subset of safe Rust; no unsafe, no concurrency; Lean and HOL4 are its most mature back ends |
| Verus (not installed) | Rust with specs, SMT solver | Proofs written next to the code | "supports a subset of Rust", "under active development" |
| Creusot (not installed) | Rust → Why3 | Functional correctness with annotations | Needs OCaml/opam and Why3 |
| Prusti (not installed) | Rust specs via Viper | Same role as Verus/Creusot | Not assessed beyond the paper |
| Existing tests | Unit, property, fuzz, mutation | Already cover S1–S18 | Already paid for |

Kani is the right first tool for the implementation side because it needs
no annotations, it handles f64 exactly, and it already ran here. Aeneas is
the right second tool if the project later wants the Lean model and the
Rust function to be provably the same.

## 3. Prototype results

All run; raw output in `prototype/results/`.

| Check | Result |
|---|---|
| Lean model, 10 theorems | all proved, 0 `sorry`, 1.0 s |
| Lean model vs real runtime | 2,000 cases, 8,938 rounds, 0 mismatches, 0.85 s |
| Rust mirror vs real `Session`, arbitrary f64 | passes (400 cases, over 1,000 rounds) |
| Kani: accepted value finite and in limits (every f64) | verified, 0.78 s |
| Kani: reject under `hold: keep` leaves motor | verified, 0.56 s |
| Kani: exact cap without epsilon | fails, as expected: the epsilon is needed in f64 |
| Kani: cap plus epsilon | no verdict in 900 s |
| Kani: whole interpreter, one symbolic proposal | no verdict in 1,500 s, about 6.5 GB |
| Deliberate mistakes | `<`→`≤` in the model: 500 mismatches; dropping the D39 condition: proof fails; wrong epsilon in the mirror: test fails |

**Finding.** Under `hold: zero`, a rejected command on a joint without
`ratelimits` sets it to 0 even when 0 is outside its limits. The value is
reported in `StepReport::commands`, which the host is told to send to the
motors. Reproduced with a 10-line program (`ARCHITECTURE_AUDIT.md` §4) and
in 227 of the 2,000 generated cases. The code follows SPEC §11, but
`property_smoke.py` I1, SPEC §12's D61 sentence and the `safety.rs` docs
read as if it cannot happen. The Lean proof of "stays in limits" needs
exactly this case excluded, and a second theorem shows the exclusion cannot
be dropped. The owner decides between a compile-time error and a
documentation change.

## 4. What is proved, and about what

| Property | Model (Lean) | Mirror (Kani) | Real runtime |
|---|---|---|---|
| P1 accept ⇒ finite and in limits | proved | verified, all f64 | tested |
| P2 reject leaves motor (except hold zero) | proved | verified for `keep` | tested |
| P3 motor in limits over any trace | proved **with condition**; counterexample proved | not run | **false** without the condition (227 cases) |
| P4 no rate ratchet in a round | proved on the 1/1024 grid | exact cap fails; cap+ε no verdict | tested |
| P5 AI value drives only its joint, once | not modelled | not run | tested |

Nothing in the "real runtime" column is proved.
The Lean model is a hand-written description of `checker.rs`; the mirror is
a hand-written copy. Both agree with the runtime on every case tried, and
both would fail loudly on the mutations tried, but a change to `checker.rs`
that the vectors do not exercise would go unnoticed. The transpiler's copy
of guard is not covered at all by this work.

To close the gap for P1–P4:

1. Move the guard decision into one pure function, for example
   `fn guard_decision(cfg, state, value, origin_ok) -> Decision`, called by
   the interpreter and by the transpiler runtime. (Production refactor;
   needs approval and a DECISIONS entry.)
2. Run the Kani harnesses on that function instead of the mirror. The
   mirror results suggest each finishes in about a second; P4 with epsilon
   may need a bounded range.
3. Optionally, extract it with Aeneas and prove the Lean model equal to
   the extraction.

## 5. Verified performance optimization

The brief asked for a baseline, a change, the properties preserved, and a
before/after benchmark. The baseline was measured; no change was made, for
the reason below.

Baseline (`d34edef`, 4-vCPU cloud machine, `hun_bench`, p50):

| | Time |
|---|---|
| Guard decision alone (mirror) | 3.3 ns |
| One round, `pick` | 979 ns |
| One round, `arm3_sensor` | 3.97 µs |
| `Session::step`, `pick` | 38.88 µs |
| `Session::step`, `arm3_sensor` | 46.93 µs |

The guard is about 0.3% of the cheapest round and under 0.01% of a session
step. Making it faster, verified or not, cannot change any user-visible
number. So no "verified optimization" of the safety checks was attempted,
and no before/after numbers are given; inventing a speedup to fill the slot
would break the brief's own rule.

Where the time is, from the code and `KNOWN_ISSUES.md`: the hop to a 64 MiB
worker thread on every step, the AST-walking interpreter, and
`HashMap<String, _>` state. PR #85 (inline mode, open) targets that hop; its
description says that in the cube demo about 22 µs of the guard step's
~86 µs p50 was the trip to the worker thread and back (figures from that
PR, not re-measured here). These are ordinary engineering changes; the existing tests, the
differential fuzzer and the conformance vectors here are the right guard
for them.

Where proofs could matter for speed later: in the transpiler, a check that
is provably redundant (for example a limits check on a constant that the
compiler already knows is in range) could be removed. That needs strategy D
and a formal semantics, and the benefit would be nanoseconds per round.
Lean does not make HUN faster.

## 6. AI-assisted discovery: what counts as what

Five different things get called "AI proved it". They are not the same.

| Level | Meaning | Example |
|---|---|---|
| AI conjecture | A claim an AI proposes | "hold: zero might leave limits" before checking |
| Proof attempt | A proof script that has not been checked | Lean text before running `lean` |
| Machine-checked proof | A proof accepted by a trusted kernel | The 10 theorems here |
| Proof connected to the implementation | The checked statement is about the code that runs | Not reached here (needs §4 step 1) |
| Independently reviewed result | Others have checked statement, proof and its meaning | The RH case below, partly |

The Riemann Hypothesis case, from primary sources. Levent Alpöge released a
Lean formalization on 2026-11-20 and wrote that he produced it with Claude,
which "far outpaced me near the finish line" and suggested a key parameter
(remark.pdf). On 2026-11-21 the Lean FRO and the Mathlib Initiative stated
that they "certify that both the statement and the proof of the Riemann
Hypothesis are correct", after Lean's kernel, the `con-leche` and `con-ron`
checkers and several independent checkers accepted it, and after
`comparator` confirmed the theorem matches Mathlib's statement. Their
statement is about formal correctness; they say the community still has to
explain the ideas. It is a community statement, not a journal review. What
HUN can use from it is the method: an AI can produce large proofs, and the
trust in them comes from a small kernel and a statement that humans
checked.

Closer to HUN's kind of code: Microsoft and others used Aeneas to extract
16.7 KLOC of production Rust (SymCrypt post-quantum code) into Lean, and AI
agents wrote proofs checked by the kernel, a 237 KLOC Lean development
(arXiv 2609.15648). Another report describes a Rust-to-Lean pipeline in
which AI provers closed proofs that had been left as `sorry` in Plonky3
(arXiv 2605.30106).

In this research, the most useful thing the AI did was find that a
plausible property (P3) is false and pin down exactly when. AI-written
proofs make it cheap to state rules exactly, and a proof that will not go
through points at a real design question.

## 7. Independent validation (self-critique)

| Question | Answer |
|---|---|
| Could the proofs be irrelevant? | P1–P4 restate contract rows S1–S3/S12, so they are about claims HUN already makes. But they are about one joint, without units, traps, sensors or time |
| Could a compiler bug break them? | Yes. rustc, LLVM and the OS are trusted, and the Lean model says nothing about them |
| Could model and runtime diverge? | Yes. Agreement is tested, not proved (§4). Values off the 1/1024 grid are only sampled |
| Can the guard be bypassed? | Not through the public API, per S1/S10 tests. In-process host code is trusted (N3), and other ROS 2 publishers bypass HUN entirely (N12). No proof changes that |
| Sensors, hardware, concurrency? | Outside every boundary here (N4, N5). Kani treats threads as sequential |
| Are the numbers significant? | Benchmarks: one machine, 100,000–200,000 samples per case; the guard ratio holds by orders of magnitude, so its conclusion does not depend on noise. Conformance: 8,938 rounds is evidence of agreement, not a bound on disagreement |
| Would simpler Rust do the same? | Mostly. A pure `guard_decision` function plus Kani gives proofs about the real code without Lean. Lean adds a readable specification and proofs over unbounded traces (`trace_inLimits`, `round_no_ratchet`) that bounded model checking cannot give |

## 8. Comparison with other assurance methods

| Method | Strength | Limit for HUN |
|---|---|---|
| Rust's type system | Memory safety, no data races in safe code | Says nothing about limits, rates or provenance |
| Property tests and fuzzing (existing) | Cheap, run on the real code | Sample, not prove |
| Model checking (Kani) | Every input of a bounded function | Did not scale to the interpreter |
| SMT verifiers (Verus, Creusot, Prusti) | Proofs next to the code | Annotation cost; subsets of Rust |
| Lean model | Unbounded proofs, readable spec | About a model, unless tied by extraction |
| A hand-written guard in the robot's own code | No new language | Easy to get wrong in the ways HUN checks for; the rubik demo's comparison is the evidence there, not this report |

What HUN can uniquely offer: a small, fixed rule set (one motor path) that
is short enough to be stated and proved in a single file, tied to the
runtime by an automatic check. Most robot software cannot do that, because
the rules are scattered. That advantage exists only if the rules stay in
one place, which is why condition 1 matters.

## 9. Risks and cost

Costs below are estimates for one engineer who knows the code base.

| Item | Estimate | Risk |
|---|---|---|
| Extract `guard_decision` (P0) | 2–4 days incl. tests | Touches the safety core; must keep both copies equal |
| Kani job on that function (P1) | 1–2 days | Kani's toolchain lags HUN's `rust-version`; P4 may need bounded ranges |
| Lean check + conformance replay in CI (P1) | 1 day | 264 MB download per run unless cached |
| Keep the Lean model current | ongoing, small | Drift; mitigated by the replay failing on any mismatch |
| Aeneas extraction (P2) | 1–2 weeks | Subset limits; tool changes |
| HUN semantics and P5 soundness (P3) | months | Large; low return until the language settles |

## 10. Roadmap

| Priority | Item | Needs approval? |
|---|---|---|
| P0 | Decide `hold: zero` with `0 ∉ limits` (compile error or documented behaviour) | Yes, language behaviour |
| P0 | Extract the guard decision into one pure function used by interpreter and transpiler runtime | Yes, production refactor |
| P1 | Kani harnesses on the extracted function, in a separate CI job, not blocking at first | Yes, CI change |
| P1 | Lean proof check and conformance replay in the same job, vectors regenerated from the runtime each run | Yes, CI change |
| P2 | Aeneas extraction of `guard_decision`, prove model equals extraction | After P1 has run cleanly |
| P2 | Extend the model: several joints, trap/missing-sensor hold, `min_period` | No |
| P3 | Define sensor staleness in the language, then state and prove it | Yes, language design |
| P3 | Formal semantics for provenance (P5) and transpiler correctness | Not before the language is stable |

## 11. Assumptions and open questions

- The Lean model's correctness as a description of `checker.rs` rests on
  the conformance test, not on proof.
- The epsilon `|cap|·1e-9 + 1e-12` is treated as intended behaviour. Its
  exact effect for large caps or values far from zero is not analysed.
- Kani ran on a scratch copy with `rust-version` lowered to 1.100.0
  because Kani 0.68.0 ships rustc 1.100.0-nightly. The real build uses
  1.100.1. No difference is expected for this code, but it was not proved.
- Verus, Creusot, Prusti and Aeneas were not installed or run; their rows
  rest on their own documentation.
- Whether the owner wants `hold: zero` to mean "always 0" or "a safe stop
  inside limits" is open.

## Sources

- Lean FRO and Mathlib Initiative, joint statement on the Riemann
  Hypothesis proof, 2026-11-21:
  https://leanprover-community.github.io/blog/posts/riemann-hypothesis/
- L. Alpöge, remarks on the formalization: https://alpo.ge/remark.pdf
- S. Ho, C. Fournet, J. Protzenko, M. Naehrig et al., "Scaling
  Verification of Cryptographic Software with Aeneas, Rust, and Lean",
  arXiv 2609.15648: https://arxiv.org/abs/2609.15648
- N. Klaus, J. Conejero, P. Tolmach, "A Rust-to-Lean Verification Pipeline
  with AI Provers: An Experience Report", arXiv 2605.30106:
  https://arxiv.org/abs/2605.30106
- Aeneas: https://github.com/AeneasVerif/aeneas
- Kani, Rust feature support:
  https://model-checking.github.io/kani/rust-feature-support.html
- Verus: https://github.com/verus-lang/verus
- Creusot: https://github.com/creusot-rs/creusot
- V. Astrauskas, P. Müller, F. Poli, A. J. Summers, "Leveraging Rust Types
  for Modular Specification and Verification" (Prusti), OOPSLA 2019:
  https://www.cs.ubc.ca/~alexsumm/papers/AstrauskasMuellerPoliSummers19.pdf
- CompCert C, what is and is not verified: https://compcert.org/compcert-C.html
- N. Lopes, J. Lee, C.-K. Hur, Z. Liu, J. Regehr, "Alive2: Bounded
  Translation Validation for LLVM", PLDI 2021 (47 new bugs reported, 28
  fixed at the time): https://www-old.cs.utah.edu/~regehr/alive2-pldi21.pdf
