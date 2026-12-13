# B71 scorecard — round 6 (SPEC incl. §10 + NaN/inf literals + guarded_ok + overruns())

Provenance (declared): fresh subagent, no filesystem access; given INDEX (o01-o20) and a
verbatim SPEC extract (incl. NaN/inf literals, guarded_ok, overruns()). It returned sources
in compact one-line form (first reply truncated in transcript, re-sent compactly). Lead wrote
them verbatim to disk and ran each once. Injected channels used ONLY where the author stated
them (o13 --sensor force0=9.0N, o14 --sensor force0=3.0N, o15 --ai shoulder=999.0,
o16 --ai shoulder=0.5). No banned paths read (expected/baselines/src/adversarial/ai-lang-hidden untouched).

## Totals (D10 kind-level, script-computed)
B71: 18/20. Misses: o08 (missing kind — by-design per D10), o18 (ok in one round; trap
needs 10 consecutive overrun rounds with --rounds, author used none).
Strict-token notes (not hidden): o14 prints 0.00 instead of the task's 1.00 even though
the kind matches (see finding below). o16 now has semantic evidence again
(motors={shoulder: 0.50rad}). o07 reject again confirmed via NaNrad.

## New measured finding (CLI injection parsing, B71)
`--sensor force0=3.0N` silently DROPS the value (main.rs parse::<f64> fails -> no insert ->
sensor absent -> else branch prints 0.00). The correct form is a bare number
(`--sensor force0=3.0`, verified: prints 1.00). Same silent-drop pattern exists for
unparseable --ai values. This is a CLI observability gap (bad input looks like "sensor
missing"), recorded in DEVELOPMENT_LOG B71 as a follow-up candidate for fail-closed CLI
parsing (exit 64 with a clear message). NOT fixed in this measurement round, to keep the
authoring measurement uncontaminated.

## Comparison
B61 17/20 (o07,o08,o18) | B63 17/20 (same) | B65 plain 17/20 (o08,o15,o18) |
B65 injected 18/20 (separate pass) | B68 18/20 (o08,o18) | B71 18/20 (o08,o18)
Headline is stable at 17-18 across six rounds; the only defect that repeated until
fixed was o07 (closed in B64, re-confirmed here).

## Addendum (later same-session delivery, deleg_e3f89f32 completion re-notified)
The subagent's compact re-send arrived AFTER B71 was scored and matches the scored sources
in substance with small body differences (o08 predicted compile_error via unguarded sense
use; o18 loop body `let x = i + i` vs B71's `let x = i`; o13/o14 identical logic;
o12 identical `joints[5]`). B71 was scored on the lead's verbatim write-up of the FIRST
delivery; this addendum records the re-send for provenance only. No re-run was performed
and the B71 score (18/20, o14 strict miss disclosed) is unchanged.
