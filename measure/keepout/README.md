# Keep-out zones: reference evaluator and scenarios (D102)

This folder checks HUN's keep-out check (SPEC section 13) against an
evaluator written apart from it, on purpose:

| | HUN (`src/keepout.rs`) | Reference (`ref_eval.py`) |
|---|---|---|
| URDF | own reader, in `hun-interp policy compile` | `xml.etree` |
| Kinematics | 3x3 rotations and offsets | 4x4 homogeneous matrices |
| Segment-to-box distance | piecewise quadratic, closed form | golden-section search on the convex squared distance |
| Swept move | samples from a travel bound, capsules grown by step/2 + track | adaptive bisection until no frame moves more than 0.2 mm between samples |

The reference is the oracle: it reports, for every move, the smallest
clearance between the body (capsules of `radius` around the link
segments) and any zone along the whole move. HUN must never accept a move
whose clearance is below `track` (soundness), and should refuse only moves
that come within step/2 + track of a zone (it says how cautious it is).

## Files

- `arms/`: three made-up test arms. None is a real robot description.
  `arm6` is the investigation's six-joint arm. `tilted` has rotated frames,
  a tilted axis, a prismatic slide, a continuous wrist, a fixed camera
  branch (it needs `tip`), joints in degrees and millimetres and a
  workspace in millimetres. `urlike` has UR-like proportions and frame
  conventions.
- `gen.py`: writes, per arm, `scenarios/<arm>/policy.toml`, `scenario.json`
  (the arm, body and zones for the reference) and `moves.txt`, seeded. 600 small random moves (up to 0.2 rad or 50 mm
  per joint) and 150 large ones (up to 1 rad or 200 mm, beyond the
  policies' rate caps, to stress the check) per arm, plus scenarios A and B
  of the investigation and a zero move on `arm6`. Thin zones (5 mm, 4 mm,
  2 mm) test the sampling.
- `scenarios/<arm>/edge-moves.txt`: edge moves, made by the harness: from a
  clear start and a random direction, the longest move HUN still accepts
  (40-step bisection). They are the accepted moves closest to a zone.
- `ref_eval.py`: the reference evaluator, `ref_eval.py <scenario.json> <moves file>`.
- `expected/<arm>.tsv`, `expected/<arm>-edge.tsv`: the reference's smallest
  clearance per move. `tests/keepout_reference.rs` checks HUN against them
  on every `cargo test`, without Python. `check_reference.py` recomputes
  them (`--quick` for the first 25 moves of each file).
- `compare.py`: HUN's verdicts (`results/<arm>-candidate.txt`) against the
  reference, with counts per kind of move.
- `bound_check.py`: measures how far each frame travels along a move against
  the travel bound the check samples with.
- `budget_bench.py`: times the check at the edge of its work budget, for
  1, 3 and 20 zones (`results/budget-bench.txt`). It prints the machine it
  ran on and the counted work units of each case. The times hold for that
  machine only; the budget itself is a count, not a time.
- `harness/`: a small Rust program on HUN's own check: `eval`, `edge`,
  `endpoints` (a naive end-poses-only checker, as a positive control),
  `bench` (one check) and `step` (a whole `Session` step through the typed
  API, worker and inline, with and without the zones).
- `results/`: raw outputs of the commands below.

## Commands

From this folder, with a release build of `hun-interp` in `../../target/release/`:

```
python3 -I gen.py
cd harness && cargo build --release && cd ..
H=harness/target/release/keepout-harness
for a in arm6 tilted urlike; do
  ../../target/release/hun-interp policy compile scenarios/$a/policy.toml -o results/$a.hun
  $H eval results/$a.hun scenarios/$a/moves.txt > results/$a-candidate.txt
  $H endpoints results/$a.hun scenarios/$a/moves.txt > results/$a-endpoints-only.txt
  $H bench results/$a.hun scenarios/$a/moves.txt 20 >> results/bench.txt
  python3 -I ref_eval.py scenarios/$a/scenario.json scenarios/$a/moves.txt > results/$a-reference.jsonl
  python3 -I ref_eval.py scenarios/$a/scenario.json scenarios/$a/edge-moves.txt > results/$a-edge-reference.jsonl
done
python3 -I compare.py > results/compare.txt
python3 -I compare.py --control > results/endpoints-only-control.txt
python3 -I bound_check.py > results/bound-check.txt
python3 -I check_reference.py --quick
python3 -I budget_bench.py $H results/arm6.hun > results/budget-bench.txt
```

To make new edge moves (they change when the check changes):
`$H edge results/<arm>.hun 150 7 0.08 > scenarios/<arm>/edge-moves.txt` and
`$H edge results/<arm>.hun 50 8 0.4 >> scenarios/<arm>/edge-moves.txt`, then
the edge line above and `python3 -I check_reference.py --write`.

## What it does not show

How the check behaves on real robots, real vendor URDFs or real
controllers. The arms are made up, and the guarantee is about the model
(SPEC section 13).
