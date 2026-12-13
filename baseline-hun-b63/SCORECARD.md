# B63 scorecard (lead-scored per DECISIONS D10 — same mapping as B61)

Method: one FRESH subagent, SPEC.md current (incl. new section 10) + INDEX only;
wrote 20 programs before running, ran each once plain (--json), no post-run edits,
no expected/baseline/code reading, ai-lang-hidden untouched. Files + raw in this dir.

## Totals
- B63 kind-level: 17/20 (same three misses as B61: o07, o08, o18)
- B61 kind-level: 17/20 — the SPEC section-10 documentation changed guess REASONING
  (o08 sentinel 999.00N taken from the new text; o12 still parse-errors on '[')
  but did not change any kind outcome. Documentation alone cannot fix misses
  whose fix requires a new language channel (NaN literal / Missing token / multi-round trap).

## Per-task (expected kind -> B63 outcome)
MATCH: o01 value->ok, o02 value->ok, o03 trap->trap, o04 value->ok, o05 reject->reject,
o06 value->ok, o09 trap->trap, o10 trap->trap, o11 value->ok, o12 compile_error->compile_error
(lucky-class again: guessed syntax still not tokenised), o13/o14 value->ok,
o15 reject->reject, o16 value->ok, o17 compile_error->compile_error, o19 value->ok, o20 reject->reject.
MISS: o07 reject->trap (0/0 traps before guard; SPEC has no NaN literal),
o08 missing->ok (else-sentinel per new SPEC text; kind differs by D10 definition),
o18 trap->ok (single round; overruns counted but trap needs 10 consecutive rounds).

## Honest reading
17/20 twice with the same misses under two SPEC versions means the remaining
gap is in language observability channels, not documentation. Closing o07/o08/o18
kind-wise would require new syntax/semantics (e.g. a non-finite literal that
still rejects at guard, a printable Missing form, or rounds/trap surfacing) —
each a language change needing its own RED test + gate, not a doc tweak.
