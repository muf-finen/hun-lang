# Hazard benchmark tooling (D59)

Tooling for the benchmark in [`docs/HAZARD_BENCHMARK_CRITERIA.md`](../../docs/HAZARD_BENCHMARK_CRITERIA.md). Python 3, standard library only. The D2 run (2026-12-19, D83) used these files frozen by sha256 (`d2/FREEZE.txt`); its addendum is [`docs/D2_HAZARD_PREREG.md`](../../docs/D2_HAZARD_PREREG.md) and its results are in [`docs/D2_HAZARD_RESULTS.md`](../../docs/D2_HAZARD_RESULTS.md).

| File | What it is |
|---|---|
| `guardlib.py` | The guard library for arm B1 (criteria §1.1): `Quantity` with unit tags, `MISSING`, `Guard.send()`, and `MotorBus`, the simulated driver that logs every write as `guard`, `hold` or `direct` |
| `oracle.py` | The judge for every arm (criteria §4, §5). Never calls HUN or guardlib |
| `parity_hun.py` | Compares guardlib's verdicts with HUN's real guard |
| `mutate_oracle.py` | Switches off each oracle rule in turn and requires the self-test to fail |
| `test_guardlib.py`, `test_oracle.py` | Unit tests |
| `d2/` | The D2 run: the 20 tasks and 2 practice tasks, the 120 scored programs, the runner for both arms (`arms.py`), the injection plan (`plan.py`), the scorer (`score.py`, `summarize.py`), the authors' clean-run tool and workspace builder, the guardlib reference given to Python authors, and the author and task-writer instructions |
| `d3/` | Tooling for the run with outside authors (`docs/D3_OUTSIDE_AUTHORS_PREREG.md`, D96): a third arm for the policy file of D95, counterbalanced assignment, author kits and a scorer for three arms |

## Checks

```
python -m unittest discover -s measure/hazard -p "test_*.py"
python measure/hazard/oracle.py --selftest
python measure/hazard/mutate_oracle.py
cargo build --release
python measure/hazard/parity_hun.py --cases 1000 --seed 1
```

`parity_hun.py` needs the release build: `hun-interp` for part 1 and the cdylib (`hun_interp.dll` / `libhun_interp.so`) for part 2.

- Part 1 runs every guard call in `safety-tests/` and `safety-tests-v2/` that is evaluated at runtime. There are 8 of them. In 4 more suite files the guard is never reached because the value is absent, and those are listed as SKIP.
- Since D76 the C ABI turns a NaN or infinite sensor reading into Missing; part 2 applies the same rule on the guardlib side.
- Part 2 runs random sequences of several rounds through HUN's session C API and through guardlib side by side, and compares the motors and the reject count after every round. It covers rate caps, `hold: zero`, missing sensors and first-wins on an AI-proposed joint.

## Rules a runner must follow

- **Rounds.** Call `Guard.begin_round()` before each control round.
- **Missing inputs.** Call `Guard.hold_missing()` after a round in which an input the controller reads was absent. That is how HUN applies the hold policy (SPEC §4 and §11).
  - HUN triggers this only when the reflex actually reads the missing sensor. A Python runner cannot see that, so it must pick a rule, for example "a sensor the task declares is absent", and state it.
- **Absent values.** Pass `guardlib.MISSING` for an absent sensor or proposal, never `0.0`.
- **Seeds.** Seed every joint that has a rate cap (`Guard(..., seeds=...)`), as HUN's session API requires. An unseeded capped joint gets one free first command (SAFETY_CONTRACT N1). The oracle tags that finding `N1`.
- **Oracle records.** For HUN, record each round's final `motors_exact` as a `guard` command whenever the value changed, and list the rejected joints from `reject_reasons`. For Python, use the `MotorBus.log` entries for the round.

## Known differences from HUN

- **First wins.** HUN rejects a second, changed command to the same joint in one round only when an AI value is involved. Otherwise it records `MULTI_SET` and the last command wins. guardlib has no provenance, so it rejects every second changed command to a joint without a rate cap. This is stricter, and it can only add rejects to B1. `parity_hun.py` only generates sequences where the first command is the AI proposal.
- **Units and Missing.** HUN catches a wrong unit or an unchecked Missing at compile time. guardlib rejects them when `send()` runs (unit) or raises `MissingError` (arithmetic on `MISSING`). Neither parity part exercises these, because HUN programs that make those mistakes do not compile.
- **What guardlib does not have.** There is no provenance or consume-once (S4 to S6) and no planner/reflex split (S7). The criteria leave these out of B1 on purpose (§1.1).
