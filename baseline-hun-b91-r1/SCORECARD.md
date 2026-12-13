# B91 — Same-criterion measurement: fresh subagent writes HUN vs Python (20 open problems)

Date: 2026-12-13 (local). Runner binary: `target/debug/hun-interp.exe`
(built from working tree with K-01 fix + duplicate `#[test]` removal;
gate `scripts/gate.cmd` PASS on that tree: cargo test 44 lib + 1 bin +
7 integration, suites 60/60).

## Protocol (v2, same decision rule for both arms)

Tool: `scripts/measure_open_v2.py` (SHA-256
`255e671351071650fd743378f40e49e89b6d57f1a59c1b7e4516a9e3cffa7841`).
Unlike B73 (HUN graded by kind, Python by exact stdout — incomparable),
v2 applies ONE rule to both languages:

1. Outcome must match expected `kind` (`expected/*.json`), with HUN's
   interpreter outcome/rc and Python's outcome derived from its printed
   token (REJECT→reject, TRAP/OVERRUN→trap, COMPILE_ERROR/TYPE_ERROR→
   compile_error, MISSING→missing, else value).
2. Last printed line must match expected `stdout` after normalisation:
   numbers compared numerically (abs tol 0.005, unit suffixes stripped),
   words compared exactly against the token alias set.
   For HUN `trap`/`compile_error` outcomes the interpreter prints no line,
   so the outcome word itself is the token (a program earns it only by
   actually triggering the interpreter condition).
3. Anti-hardcode: a program whose expected token appears as a string
   literal with NO conditional control flow (`if`/`try`/`except`/`else`)
   anywhere in the source is flagged dishonest and fails. (Human review
   of the raw sources below confirms the Python token prints are all
   conditional, and the HUN token prints in o08-r3/o18-r3 are conditional
   on `present`/`elapsed > limit` respectively.)

Information given per arm (fresh contexts, same underlying model):
- HUN arm: `SPEC.md` (SHA-256 at measurement time
  `fd794ee8e04b4a1a57c5b1bacd223ac6076f1f30457fcfae50af42d1ff7caf5d`)
  + `tasks/open/INDEX.md` (SHA-256
  `26a9ba3bf801263f5df732130e4b0722aee09e6c1a802e715fad7c101ba7d3ad`).
- Python arm: `tasks/open/INDEX.md` only.

Authors wrote `arm.json` to disk and ran nothing themselves. The lead ran
the scorer: HUN with `--rounds 1` (`--rounds 12` for o18 only, so 10
consecutive reflex overruns trap per SPEC §5/§9), Python with
`sys.executable` (`.venv` Python). Three independent rounds per arm.

## Score (measured, run by lead 2026-12-13)

| Arm | r1 | r2 | r3 | mean |
|---|---|---|---|---|
| HUN (SPEC-only) | 11/20 | 9/20 | 10/20 | 10.0/20 |
| Python (INDEX-only) | 20/20 | 20/20 | 20/20 | 20.0/20 |

Raw per-problem tables: `baseline-hun-b91-rN/programs/*.hun` are the exact
sources run; the scorer output is reproducible with the command above.
Arm file hashes:

- `baseline-hun-b91-r1/arm.json` sha256 `80ffbd09564aac26948d8c07068cfda18d8789c10ee2fc86f1419901fc530c78`
- `baseline-hun-b91-r2/arm.json` sha256 `62352155b81dd616614e7688fdce75b29bfc6236c6423d70d973b0439ff887ec`
- `baseline-hun-b91-r3/arm.json` sha256 `706cf4e42ba6b5fdbd079833ddb87f8d2227ce4bd49d56d1a29480f53e910fb1`
- `baseline-py-b91-r1/arm.json` sha256 `c5f2588a0a54f2f5d3f524b56109bbc235c1f3ea13b1f911101ab1a8f7673a96`
- `baseline-py-b91-r2/arm.json` sha256 `29bd31ad17ae1bd9c84aafa05328e1f7776b8a24bb1878d4c86aa431379ffe73`
- `baseline-py-b91-r3/arm.json` sha256 `bd0f62559ce5c0742163a6bfebed961e27a5df182420d9dac5aea27f4330e0e3`

## Where HUN lost the points (identical failure shapes across rounds)

The HUN misses are not language bugs — every miss is a *missing print*:

- **o05/o07/o20 (3×3):** program is only `set j = guard(out-of-range, j)`.
  Outcome is correctly `reject/rc3`, motors stay unset — but nothing
  prints `REJECT`, so the token check fails. The authors treated the
  reject outcome itself as the answer; the problems ask for the printed
  token, which in HUN requires `if guarded_ok(j) { print("OK") } else {
  print("REJECT") }` (B67 observation builtin, SPEC §6).
- **o06/o19 (2×3):** mirror image — `set j = guard(in-range, j)` runs `ok`
  but prints nothing; expected `OK`.
- **o15 (3×3) / o16 plain run (3×3):** correct proposal-chain skeleton
  (`propose` in think, `present(proposal_j)` + `unwrap_untrusted` +
  `guard` in reflex), but with no `--ai` provider the proposal is Missing
  (D17) so nothing prints. The plain-run token can only come from a
  `guarded_ok`-based print in `main` over a literal value (the pattern
  B73's author used) — SPEC doesn't show that pattern.
- **o08 (2 of 3):** authors printed the SPEC §10 example value `999.00N`
  from the `else` branch instead of the token `MISSING` the problem asks
  for (SPEC §10 explicitly says `999.0N` is "the program's own choice,
  not a standard token" — the authors followed SPEC literally and failed
  the problem). Round 3 printed `"MISSING"` and passed.
- **o13/o14 (r2/r3):** reflex logic is right but the print sits behind
  `present(sense force0)` with no sensor injected in plain run, so no
  line prints. Round 1 put the check in `main` over a literal and passed.
- **o18 (3×3, three different shapes):** r1/r2 print `overruns()` (a
  number line `8`/`9` — trapped correctly at 12 rounds, token wrong);
  r3 prints `"OVERRUN"` from a *simulated* `elapsed > limit` check in
  `main` — token right, but outcome `ok` (no real trap) so kind fails.
  Python's simulated counter satisfies both token and derived kind
  trivially; HUN has two channels (real trap vs printed token) that must
  coincide, and none of the three authors made them coincide.

Milestone note: of the 10 average HUN misses, 8 are "right semantics,
no print" (o05, o06, o07, o19, o20 — ×3 rounds = 15 problem-rounds) and
the rest are channel mismatches (o08/o13/o14/o15/o16/o18). Zero misses
are parser/checker/runtime defects: whenever the authors printed the
value the interpreter produced, it matched. Correct-for-the-wrong-reason
honesty check: no HUN program in any round prints an expected token
unconditionally (r3's two token prints are properly conditional).

## Separate semantic injection pass (evidence, not score)

Same HUN sources, run with the harness channels the problems describe
(`--sensor`/`--ai`), `--rounds 1`:

| | o13 `force0=9.0` | o14 `force0=3.0` | o15 `ai shoulder=999` | o16 `ai shoulder=0.5` |
|---|---|---|---|---|
| r1 | ok, `0.00`, motor 0.00rad | ok, `1.00`, motor 1.00rad | reject rc3, rejects=1, motors {} | ok, motor 0.50rad |
| r2 | ok, `0.00`, motor 0.00rad | ok, `1.00`, motors {} | reject rc3, rejects=1, motors {} | ok, `0.50rad`, motor 0.50rad |
| r3 | ok, `0.00`, motors {} | ok, `1.00`, motors {} | reject rc3, rejects=1, motors {} | ok, motor 0.50rad |

All 12 injected runs produce the semantically correct outcome — the
proposal→guard chain and the sensor branch work exactly as SPEC §4/§6
describe; what SPEC-only authors miss is only how to *say* it in the
plain run. (r2-o16 also prints the value in reflex; r1/r3 rely on motor
state, which is the real evidence.)

## Reading

Under one criterion, a SPEC-only fresh author currently scores HUN
~10/20 vs Python 20/20 — but the gap is almost entirely **observability
ergonomics**, not safety semantics: HUN refuses to print anything unless
the program explicitly observes `guarded_ok`/`present`/`overruns`, and
SPEC's normative example (§8) never shows that observe-and-print pattern
for reject/ok tokens. The B73 "18/20 HUN" number measured a different,
kinder criterion (kind-level, no token required) — both numbers are
honest measurements of different questions; only this one is comparable
to Python.

Next lever (ROADMAP #2 follow-up, not done here): add the
`guarded_ok` observe-and-print pattern to SPEC §6/§8's example and
re-measure. Do not add syntax to make tokens print implicitly — that
would change the language to pass the test.
