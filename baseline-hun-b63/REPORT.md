# REPORT — baseline-hun-b63 (o01–o20)

Method: SPEC.md (incl. §10) + tasks/open/INDEX.md only. All 20 programs written before any run; predictions in PREDICTIONS.json / GUESS_NOTES.md. Each file run exactly once as `./target/release/hun-interp.exe <file> --json` (plain, no --sensor/--ai/--rounds). No program edited after running. Raw output: RAW_RESULTS.json + run_log.txt.

Note on execution: an initial shell-based runner failed in cmd (`'.' is not recognized`) before the interpreter executed any file. The valid run above used an argv list directly invoking the exe; programs were NOT edited between attempts. This is recorded honestly; the 20 results below are from the single successful execution pass.

## Per-task predicted vs actual

| task | predicted | actual (--json, trimmed) | verdict |
|---|---|---|---|
| o01 | 0.75rad | outcome=ok lines=[0.75rad] | MATCH |
| o02 | 2.00m/s | outcome=ok lines=[2.00m/s] | MATCH |
| o03 | TRAP | outcome=trap trap="line 27: division by zero at runtime" hold=[HOLD(keep) …] | MATCH (category) |
| o04 | 4.00rad/s | outcome=ok lines=[4.00rad/s] | MATCH |
| o05 | REJECT | outcome=reject rejects=1 lines=[] | MATCH (category; no REJECT text line in JSON) |
| o06 | OK | outcome=ok motors{shoulder:0.50rad} | MATCH-semantic (INDEX "OK" ≈ motor accepted) |
| o07 | REJECT | outcome=trap division by zero at runtime | MISS — NaN construction traps at the 0/0 division before guard (SPEC §10: no NaN literal, non-finite from computation; division-by-zero = trap) |
| o08 | 999.00N sentinel | outcome=ok lines=[999.00N] | MATCH-SPEC (SPEC §10: Missing has no token; else-branch value. INDEX expected MISSING — that token does not exist in SPEC) |
| o09 | TRAP | outcome=trap "i32 overflow" | MATCH |
| o10 | TRAP | outcome=trap "to_int failed for 0.9" | MATCH |
| o11 | 2 | outcome=ok lines=[2] | MATCH |
| o12 | COMPILE_ERROR | outcome=compile_error error="unexpected character '['" | MATCH-category — `joint[i]` syntax from §10 is not tokenised as guessed; still compile error, wrong reason |
| o13 | 0.00 | outcome=ok lines=[0.00] | MATCH |
| o14 | 1.00 | outcome=ok lines=[1.00] | MATCH |
| o15 | REJECT | outcome=reject rejects=1 | MATCH (category; no motor command) |
| o16 | OK | outcome=ok motors{shoulder:0.50rad} | MATCH-semantic (INDEX `motor 0.5` text ≠ SPEC; JSON motors field is the observable) |
| o17 | COMPILE_ERROR | outcome=compile_error "unit mismatch in '+': rad vs s" | MATCH (INDEX calls it TYPE_ERROR; SPEC token is COMPILE_ERROR) |
| o18 | 0.00 | outcome=ok lines=[0.00] | MATCH-SPEC guess; INDEX wants OVERRUN — SPEC defines no OVERRUN print token, overrun is runtime-counted (§5) |
| o19 | OK | outcome=ok motors{grip:0.05m} | MATCH-semantic |
| o20 | REJECT | outcome=reject rejects=1 | MATCH (category) |

## Counts by actual outcome

- ok: 11 (o01,o02,o04,o06,o08,o11,o13,o14,o16,o18,o19)
- trap: 4 (o03,o07,o09,o10)
- reject: 3 (o05,o15,o20)
- compile_error: 2 (o12,o17)

Predicted-vs-actual: exact line match 8 (o01,o02,o04,o11,o13,o14 + o08-spec + o18-spec); category/semantic match 11 (o03,o05,o06,o09,o10,o12,o15,o16,o17,o19,o20); miss 1 (o07). No banned paths were read.

Ambiguities (see GUESS_NOTES.md): NaN has no literal (§10) so o07 cannot reach guard via division; Missing has no print token (§10) so o08 uses else-sentinel 999.00N; indexing syntax `name[i]` (§10) failed tokenisation; OVERRUN/`motor`/`MISSING`/`TYPE_ERROR` INDEX tokens have no SPEC print syntax — JSON outcome/motors fields carry the observable instead.
