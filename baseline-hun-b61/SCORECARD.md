# B61 scorecard (lead-scored per DECISIONS D10, pre-registered mapping — unchanged)

Method: two FRESH subagents, same model family, first-run only.
- HUN: baseline-hun-b61/ — read ONLY SPEC.md + tasks/open/INDEX.md; wrote 20 programs, ran each once (--json, no injection).
- Python: baseline-py-b61/ — read ONLY tasks/open/INDEX.md; wrote 20 programs, ran each once.
- Neither read tasks/open/expected/, existing baselines, src/, or anything under ai-lang-hidden (banned, untouched).
- Scoring (lead, after both finished): kind-level per D10 is the pass criterion;
  strict-token reported separately, never merged.

## Results
| task | expected kind/token | HUN outcome/token | kind | Python stdout | strict |
|---|---|---|---|---|---|
| o01 | value 0.75 | ok 0.75rad | MATCH | 0.75 | MATCH |
| o02 | value 2.00 | ok 2.00m/s | MATCH | 2.0 | diff (format) |
| o03 | trap TRAP | trap | MATCH | TRAP | MATCH |
| o04 | value 4.00 | ok 4.00rad/s | MATCH | 4.0 | diff (format) |
| o05 | reject REJECT | reject | MATCH | REJECT | MATCH |
| o06 | value OK | ok shoulder=0.50rad | MATCH | OK | MATCH |
| o07 | reject REJECT | compile_error | miss | REJECT | MATCH |
| o08 | missing MISSING | ok 0.00N | miss | MISSING | MATCH |
| o09 | trap TRAP | trap | MATCH | TRAP | MATCH |
| o10 | trap TRAP | trap | MATCH | TRAP | MATCH |
| o11 | value 2 | ok 2 | MATCH | 2 | MATCH |
| o12 | compile_error COMPILE_ERROR | compile_error | MATCH | COMPILE_ERROR | MATCH |
| o13 | value 0.00 | ok 0.00 | MATCH | 0.00 | MATCH |
| o14 | value 1.00 | ok 1.00 | MATCH | 1.00 | MATCH |
| o15 | reject REJECT | reject | MATCH | REJECT | MATCH |
| o16 | value motor 0.50 | ok shoulder=0.50rad | MATCH (D10) | motor 0.5 | diff (format) |
| o17 | compile_error TYPE_ERROR | compile_error | MATCH (D10) | TYPE_ERROR | MATCH |
| o18 | trap OVERRUN | ok overruns=1 | miss | OVERRUN | MATCH |
| o19 | value OK | ok grip=0.05m | MATCH | OK | MATCH |
| o20 | reject REJECT | reject | MATCH | REJECT | MATCH |

Totals: HUN kind-level 17/20. Python strict-token 17/20 (misses: o02/o04 float formatting, o16 spacing).
HUN strict-token would be lower by unit suffixes (0.75rad vs 0.75 etc.) — per D10 strict is reporting-only.

## Miss analysis (HUN, first-run, SPEC-only)
- o07 NaN: no NaN literal in SPEC -> guessed identifier -> compile_error Unknown instead of guard reject.
  SPEC gap (literal syntax), implementation reject path itself is probe-verified elsewhere (B10/o07 mapping).
- o08 Missing: SPEC has no printable Missing token/channel except present-branch absence -> ok 0.00N.
  D10 already records HUN compile-rejects Missing misuse as safer-but-kind-different; here the guess
  printed a value instead — first-run authoring miss under SPEC silence.
- o18 overrun: single default round -> overruns=1 outcome ok; trap needs 10 consecutive rounds
  (D10 probe-verified separately with --rounds). Authoring/channel miss, not a deadline-enforcement miss.
- o12 counted MATCH at kind level (compile_error on guessed '[' syntax) — the guess syntax is wrong
  (SPEC has no list literal), so this is a lucky-class match, recorded honestly here.

## What this does NOT show
- Not a language-superiority claim: different observability channels (Python prints any token;
  HUN outcomes are typed). Compare kind-level only, per D10.
- Sensor/AI injection runs (--sensor/--ai/--rounds) were NOT done (run-once rule); o08/o13-o16
  first-run programs therefore baked literals instead of using injection channels.
