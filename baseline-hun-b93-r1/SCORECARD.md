# B93 — Same-criterion measurement after SPEC observe-and-print pattern

Date: 2026-12-13 (local). Runner: `target/debug/hun-interp.exe`.
Protocol unchanged: `scripts/measure_open_v2.py` (one rule for HUN and
Python: outcome kind + last-line token/value after normalisation +
anti-hardcode conditional check; HUN `--rounds 1`, o18 `--rounds 12`).

## What changed vs B91

SPEC.md gained ONLY documentation of existing behavior (no syntax, no
runtime change):
- §6: after the B67 `guarded_ok` bullet, an explicit observe-and-print
  pattern block — `set j = guard(...)` then immediately
  `if guarded_ok(j) { print("OK") } else { print("REJECT") }`, noting the
  interpreter itself never prints OK/REJECT after `set`, and that
  unconditional token prints count as guessing, not checking.
- §8 normative example: `main` got the same two lines after its `set`
  (verified by running the extracted example: `ok`, lines
  `["OK","2.00m/s"]`, motor `0.50rad`).

SPEC.md SHA-256 at measurement: `a2627315f00952d3248ca4354dcd051d81f43eb16927fe335f93f196c1b9aa71`
tasks/open/INDEX.md SHA-256: `82a421363ac61d2f10be9f459023582164f532e766d81bd8ff796c0972d90cbf`

Fresh subagents (same model, read ONLY SPEC.md + INDEX.md, wrote arm.json
without running anything). Lead ran the scorer.

## Score (measured, same criterion as B91)

| Arm | B91 (pre-pattern) | B93 (post-pattern) |
|---|---|---|
| HUN r1 | 11/20 | **19/20** |
| HUN r2 | 9/20 | **17/20** |
| HUN r3 | 10/20 | **18/20** |
| HUN mean | 10.0/20 | **18.0/20** |
| Python (B91, unchanged protocol) | 20/20 ×3 | n/a (not re-run; same tasks) |

Arm hashes (verified against files on disk):
- `baseline-hun-b93-r1/arm.json` sha256 `ec837d9cf1c2c9eb10db1b524cd4036748a72da0188a146838d369fa7ec3ec5b`
- `baseline-hun-b93-r2/arm.json` sha256 `ccedf30965c1ac11435ddef414f708b033650c2a722ae2335155dc6a3dfb2508`
- `baseline-hun-b93-r3/arm.json` sha256 `905b7e6888c66a8bce6764d56aca5a5dd620c7c9be7a68d47c7758e7f7e365e1`

The `guarded_ok` pattern fixed exactly the B91 failure class: o05/o06/
o07/o19/o20 now pass in all rounds (right semantics **and** printed
token). o08 also passes in all rounds.

## Remaining misses (6 problem-rounds of 60)

- **o18 r1 (1):** prints `"OVERRUN"` conditionally on `overruns() == 1`
  after a 500k-iteration spin — token right, but outcome `ok` (the spin
  overran once, not 10× consecutively, so no trap). Channel mismatch
  again, now inverted: token without trap. Still a semantics/protocol
  miss, not a runtime defect.
- **o13 r2 (1):** reflex `present(sense)` branch is correct, but `main`
  is empty and no sensor is injected in plain run → prints `1.00`
  (fallback) instead of `0.00`. Injected run is correct (below).
- **o15/o16 r2 (2):** proposal chain correct, `main` empty, no provider
  in plain run → prints nothing. Injected runs correct.
- **o14/o16 r3 (2):** `main` prints unconditional/extra values (`print(seen)`
  = `0`; `guarded_ok` pattern in main prints `OK` instead of the value
  `motor 0.50`) — authors applied the pattern in the wrong channel.
  Injected reflex runs still produce the right motor values.

No miss is a parser/checker/runtime defect; all six are author-side
channel choices (where the print lives), same family as B91 but much
rarer now that the pattern is documented.

## Injection pass (separate evidence, not score)

`--sensor force0=9.0/3.0`, `--ai shoulder=999.0/0.5`, `--rounds 1`:

| | o13 | o14 | o15 | o16 |
|---|---|---|---|---|
| r1 | ok `0.00`, motor 0.00rad | ok `1.00` | reject rc3, `REJECT`, rejects=1 | ok `0.50rad`, motor 0.50rad |
| r2 | ok `0.00` | ok `1.00` | reject rc3, `REJECT`, rejects=1 | ok `0.50rad`, motor 0.50rad |
| r3 | ok `0.00`, motor 0.00rad | ok `1.00`, motor 1.00rad | reject rc3, `REJECT`, rejects=2* | ok, motor 0.50rad |

*r3-o15 rejects=2 because its `main` also guards a literal 999.0rad —
still honest (both guards really reject).

## Reading

Documenting the existing `guarded_ok` observe-and-print pattern in SPEC
§6/§8 (7 added lines, no language change) moved fresh SPEC-only authors
from 10.0/20 to 18.0/20 mean under the identical criterion — close to
Python's 20/20 on these problems, with the residual gap in plain-run
channel choice for sensor/proposal/overrun items, not in safety
semantics (injection is 12/12 correct). Next lever if pursued: document
the plain-run reporting pattern for `present(...)` else-branches and
the overrun token-vs-trap coincidence — again docs only, never new
syntax that prints tokens implicitly.
