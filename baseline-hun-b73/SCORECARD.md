# B73 SCORECARD

Method: fresh subagents (same model), HUN arm read SPEC+INDEX only, Python arm read INDEX only; wrote arm.json to disk directly, ran nothing. Lead scored with scripts/measure_open.py (plain, --rounds 1) per D10.

## Scores (plain protocol)
- HUN kind-level: 18/20 — miss o08 (kind "missing" does not exist in HUN per D10; author printed "MISSING" from else branch, outcome ok), o18 (ok in 1 round, overruns=0; separate --rounds 12 run on the same program traps rc=4 overruns=10, so channel/protocol miss, not a language gap).
- Python strict stdout: 17/20 — misses are decimal formatting (o02 2.0 vs 2.00, o04 4.0 vs 4.00, o16 motor 0.5 vs 0.50). Strict vs kind-level are different criteria under D10; do not read as a head-to-head superiority number.

## Semantic evidence (separate injected pass, does not change the score)
- o13 --sensor force0=9.0 -> ok 0.00; o14 force0=3.0 -> 1.00 (author hardcodes 3.0N in else — kind match, logic caveat recorded)
- o15 --ai shoulder=999.0 -> reject rc=3 rejects=2 motors={}
- o16 --ai shoulder=0.5 -> ok motors={shoulder: 0.50rad} (real proposal->guard evidence; plain run prints "motor 0.5" from guarded_ok on the main-path guard, motors empty there)
- o07 reject via NaNrad re-confirmed (B64 fix holds).

## Series
B61 17 | B63 17 | B65 plain 17 (injected 18 separate) | B68 18 | B71 18 | B73 18
