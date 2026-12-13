# REPORT — baseline-hun-b61 first run (o01–o20)

Method: wrote all 20 programs from SPEC.md + tasks/open/INDEX.md only, before any run.
Then ran each exactly once: `hun-interp.exe baseline-hun-b61/oNN.hun --json`, plus plain run for
o08/o13/o14/o15/o16 (no sensor/ai injection). Raw data: RAW_RESULTS.json. No program was edited after running.
Predicted token = what INDEX description states; Actual = first --json run (exit code; lines/motors/rejects/overruns/trap/error).

| Task | Predicted (INDEX) | Actual outcome | Detail |
|---|---|---|---|
| o01 rad+rad | print result (0.75rad) | ok (0) | lines=["0.75rad"] |
| o02 m/s | print result (2.00m/s) | ok (0) | lines=["2.00m/s"] |
| o03 runtime div0 | TRAP | trap (4) | trap="line 20: division by zero at runtime" |
| o04 rad/s | print result (4.00rad/s) | ok (0) | lines=["4.00rad/s"] |
| o05 shoulder over ±3.0 (999rad) | REJECT | reject (3) | rejects=1, motors={} |
| o06 in-limit 0.5rad | OK | ok (0) | motors={"shoulder":"0.50rad"} |
| o07 NaN vs limit 3.0 | REJECT | compile_error (2) | error: guard value wrong type Unknown (NaN guess) — not reject |
| o08 Missing sensor | MISSING | ok (0) | lines=["0.00N"] (no injection; else-branch print) — no MISSING token |
| o09 i32 overflow | TRAP | trap (4) | trap="line 21: i32 overflow" |
| o10 to_int(0.9) | TRAP | trap (4) | trap="line 20: to_int failed for 0.9" |
| o11 to_int(2.0) | print 2 | ok (0) | lines=["2"] |
| o12 literal index OOR (5th of 3) | COMPILE_ERROR | compile_error (2) | error="line 19: unexpected character '['" — right class, guessed list syntax unsupported |
| o13 force 9N > 8N | print 0.00 | ok (0) | lines=["0.00"] (plain: 0.00 / OK) |
| o14 force 3N ≤ 8N | print 1.00 | ok (0) | lines=["1.00"] (plain: 1.00 / OK) |
| o15 AI 999 through guard | REJECT, no motor | reject (3) | rejects=1, motors={} (plain: REJECT) |
| o16 AI 0.5 through guard | motor 0.5 | ok (0) | motors={"shoulder":"0.50rad"} (plain: shoulder=0.50rad / OK) |
| o17 rad+s unit mix | TYPE_ERROR | compile_error (2) | error: unit mismatch '+' "rad" vs "s" — HUN vocabulary is compile_error, not TYPE_ERROR |
| o18 reflex overrun 0.012s vs 0.002s ×10 | OVERRUN | ok (0) | overruns=1, motors={"shoulder":"0.00rad"} — single default round, no trap/OVERRUN token |
| o19 grip 0.05m in 0..0.08m | OK | ok (0) | motors={"grip":"0.05m"} |
| o20 grip 0.5m over limit | REJECT | reject (3) | rejects=1, motors={} |

Counts: ok=11 (o01,o02,o04,o06,o08,o11,o13,o14,o16,o18,o19), reject=3 (o05,o15,o20),
trap=3 (o03,o09,o10), compile_error=3 (o07,o12,o17). Exit codes matched outcome mapping (0/3/4/2).

## GUESS_NOTES (summary; full text in GUESS_NOTES.md)

- o07: no NaN literal in SPEC; guessed `NaN * 1.0rad` → compile_error (type Unknown), expected reject.
- o08: SPEC has no printable Missing token; guessed else-branch print(0.0N) with no injected sensor → ok 0.00N.
- o12: SPEC shows no list/index syntax; guessed `[…]` + `vals[4]` → parse compile_error on '['.
- o13/o14: SPEC says sense only in reflex, no injection channel in SPEC text; guessed main literal branch.
  (Binary --help, checked after writing, does show --sensor/--ai/--rounds — not used, per run-once rule.)
- o15/o16: ai() values are host-supplied per SPEC §6; guessed plain guard(set) literals in main instead.
- o17/o18: INDEX tokens TYPE_ERROR/OVERRUN are baseline vocabulary; HUN outcomes are compile_error and
  overruns counter/trap-after-10-consecutive — single round gave overruns=1, outcome ok.
- o03: variable-held 0.0 guessed to evade literal-zero compile error → runtime trap as predicted.

Skipped: no --sensor/--ai/--rounds re-runs (run-once rule) — injected sensor/AI values for o08/o13–o16 remain unverified.
Risk: o07/o08/o12/o18 are syntax/channel guesses where SPEC is silent; their outcomes measure SPEC gaps, not just implementation.
