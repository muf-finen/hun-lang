# B68 scorecard — round 5 (after B64 NaN/inf literals + B67 guarded_ok existed in SPEC, unused by author)

Provenance (declared because it differs from B61/B63): three dispatches failed for
infrastructure reasons (one ended before writing; one landed in a Linux sandbox with no
workspace access — both recorded in DEVELOPMENT_LOG B68). The working round gave the fresh
subagent goals + a verbatim SPEC extract with NO filesystem access; its first reply was
truncated in the transcript, so it re-sent all 20 programs as one-line sources, which the
lead wrote to disk verbatim and ran. Authorship = subagent; transcription + execution +
scoring = lead. Injected channels were used ONLY where the author stated them
(o13 --sensor force0=9.0N, o14 --sensor force0=3.0N, o15 --ai shoulder=999.0, o16 --ai shoulder=0.5).

## Totals
- B68 kind-level (D10): 18/20. Misses: o08 (missing kind — by D10 definition a compile_error
  here, from declaration order in the one-line source, is still a miss) and o18 (ok in one
  round; trap needs 10 consecutive overrun rounds). o14 counts as kind MATCH (value->ok)
  but its printed token is wrong (0.00 instead of the task's 1.00: the injected sensor
  run still took the absent/else path in this transcription) — recorded as measured; the
  strict-token miss is NOT hidden by the kind match.
- Correction note: an earlier draft of this file said 17/20 with o14 as a miss; the lead's
  scoring script (outcome vs expected kind, D10) computes 18/20. This file follows the script.
- o16 now has SEMANTIC evidence: motors={shoulder: 0.50rad} with print 0.50rad.
- o07 reject again confirmed with the B64 literal path (author wrote guard(NaNrad,...) directly).

## Comparison across rounds (kind-level)
B61 17/20 (miss o07 o08 o18) | B63 17/20 (same) | B65 plain 17/20 (o08 o15 o18; o07 closed)
B65 injected pass 18/20 (separate experiment, o08 o18 only) | B68 18/20 (o08 o18 misses;
  o14 kind-match with wrong token 0.00 vs 1.00 — strict miss, not hidden)
The headline 17 is stable while the miss set rotates with authoring/protocol choices;
the only defect that repeated every round until fixed was o07, now closed.
