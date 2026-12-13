# B65 scorecard — round 4 after B62 (SPEC §10 docs) + B64 (NaN/inf literals)

Method (differs from B61/B63 and is declared as such): two prior dispatches failed for
infrastructure reasons (one ended before writing; one landed in a Linux sandbox with no
access to this Windows workspace). Final round: a FRESH subagent was given the task list
(INDEX.md, o01-o20) and a verbatim SPEC extract, with no filesystem access and no
permission to read expected/baselines/src/ai-lang-hidden. It authored all 20 programs and
returned sources + per-task predictions + a GUESSES list. The lead wrote the returned
sources verbatim to disk and ran each exactly once (`--json`, plain, no injection).
Authorship = subagent; execution + scoring = lead. Sources were not edited.

## Totals
- B65 kind-level (D10): 17/20
- B61: 17/20, B63: 17/20 — same headline number, DIFFERENT composition.

## What changed (measured)
- o07 (NaN into guard) now MATCHES: reject, rc=3, motor untouched. The B64 `NaN:`/`inf`
  literal is what made this reachable; the author used `let x = NaNrad; guard(x, ...)` and
  the guard rejected it exactly as SPEC §6/§9 requires. -> the one genuine language gap is closed.
- o16 kind-matches only nominally: outcome ok, but motors={} because no `--ai` value was
  injected, so no motor was ever commanded or printed. Recorded as a kind match WITHOUT the
  semantic evidence; do not read it as "AI path verified".
- New misses appeared, both AUTHORING errors, not language gaps:
  - o08: author wrote `sensors:` before `joints:` -> compile_error (SPEC §2 fixed order).
    The language behaved correctly; the guess violated a rule stated in the SPEC.
  - o18: author wrote `acc + i` (dimensionless f64 + i32) -> compile_error (SPEC §3 requires
    matching types). Overrun observability (the B63 complaint) was never reached this round.
- o15 miss: no `--ai` injection, so `present(proposal_shoulder)` is false and nothing is
  proposed/guarded -> outcome ok where the task expected reject.

## Honest reading
17/20 in three rounds with different miss sets means the score is dominated by authoring
choices and protocol (injection, sensor ordering, iteration-loop typing), not by a stable
list of language defects. The only defect that repeated across rounds (o07) is now fixed and
verified end-to-end. Remaining misses o08/o18/o15 are reproducible authoring mistakes, and
o08/o18 are each contradicted by a line that already exists in the SPEC.

## Not measured
- Any run with `--sensor` / `--ai` / `--rounds` (all rounds so far are plain runs), so the
  injected AI/sensor path has never been exercised by a fresh author.
- Hidden set (banned).
