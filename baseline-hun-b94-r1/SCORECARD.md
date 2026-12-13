# B94 — Same-criterion measurement after SPEC plain-run patterns

Date: 2026-12-14 (local). Runner: `target/debug/hun-interp.exe`.
Protocol unchanged from B91/B93: `scripts/measure_open_v2.py` (one rule
for both arms; HUN `--rounds 1`, o18 `--rounds 12`).

## What changed vs B93

SPEC.md only (docs of existing behavior, +2/-1 lines):
- §5: overrun has two separate channels — the `overruns()` counter and
  the trap after 10 *consecutive* overruns. Reporting must print from
  the counter condition (`if overruns() > 0 { print("OVERRUN") }`);
  simulating elapsed values in `main` yields the token but outcome `ok`.
- §10: in a plain run (no sensor injected) the `else` branch of
  `present(...)` is always taken — programs that must report MISSING
  should print the problem's token from that branch under the real
  condition; `999.0N` is only an observer's own choice.

SPEC.md SHA-256 at measurement: `cecd46aba367916a8067567a1d84bc3b9eefdf81d3aca1c9eeae36b72fd4a461`
tasks/open/INDEX.md SHA-256: `82a421363ac61d2f10be9f459023582164f532e766d81bd8ff796c0972d90cbf`

Fresh subagents (read ONLY SPEC.md + INDEX.md, wrote arm.json, ran
nothing). Lead ran the scorer.

## Score (measured, same criterion)

| Round | B91 | B93 | B94 |
|---|---|---|---|
| r1 | 11/20 | 19/20 | **19/20** |
| r2 | 9/20 | 17/20 | **19/20** |
| r3 | 10/20 | 18/20 | **19/20** |
| mean | 10.0 | 18.0 | **19.0** |
| Python (B91) | 20/20 ×3 | — | — |

Arm hashes (verified on disk):
- `baseline-hun-b94-r1/arm.json` sha256 `1bcd052f7b1fd858710e570bb97885a81d721c447905c5d3c7d1a28cfad58ef2`
- `baseline-hun-b94-r2/arm.json` sha256 `e53dd9b4d80a82b26b15445b9f19eba6ff0665ebcd4fc9179fb2283c88572be1`
- `baseline-hun-b94-r3/arm.json` sha256 `94e246c4efc656fedf3cd4e06f2ee9dadf44649e7956bba708643e9155f599c6`

## Remaining misses (3 problem-rounds of 60)

- **o18 r1/r3 (2):** still simulate `elapsed > limit` in `main` and print
  `OVERRUN` without the reflex actually overrunning — token right,
  outcome `ok` (kind fails). The §5 note names exactly this shape; two
  of three authors still chose simulation. A real spin in reflex with
  `overruns() > 0` print (as r2 did) passes.
- **o03 r2 (1):** hides the zero behind a user fn (`fn zero() -> f64 {
  return 1.0 - 1.0 }`) — the const-folder sees through it and the result
  is `compile_error` instead of runtime `trap`. (SPEC §3: literal/const
  zero divisor = compile error; runtime trap needs a non-const divisor
  such as a variable.)

Everything else — including all plain-run sensor/proposal channels that
failed in B93 (o13/o15/o16) — now passes. o08 passes in all rounds via
the else-branch token.

## Injection pass (separate evidence, not score)

`--sensor force0=9.0/3.0`, `--ai shoulder=999.0/0.5`, `--rounds 1`:
all 12 correct (o13 `0.00`, o14 `1.00`, o15 reject rc3 with `REJECT`,
o16 motor `0.50rad`).

## Reading

19.0/20 mean under the identical criterion (Python 20/20 on B91 with the
same problems). The residual 1-point tail is author channel choice, not
language semantics. Two rounds of docs-only SPEC changes (B93 pattern,
B94 plain-run notes) moved SPEC-only fresh authors 10.0 → 19.0. Further
returns from this lever are marginal (3/60 problem-rounds, each a
different shape); stop here per ponytail — next real lever is a new
milestone (M4), not more SPEC footnotes.
