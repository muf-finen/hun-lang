# M6 AI brain — slice plan (one slice per cycle)

Status: PLAN ONLY. This document claims no M6 completion. M6 is NOT
COMPLETE and nothing here changes that (D52 rule: nothing counts until
committed, pushed and present on origin/main with the commit hash named).

Criteria source: `docs/M6_MEASUREMENT_CRITERIA.md`, owner-approved
2026-12-15 (DECISIONS D46). The approval names draft sha256
`98844dbf35ad1c2e490e39d210e5fbee1cce9b1b5855820dc79719e88e244807`
(the pre-approval draft, commit `efaa740`); the approved file content
carries the approval banner, so today's committed git blob hashes to
`b8e40cb3…` (reproduce:
`git cat-file -p 12a4d75:docs/M6_MEASUREMENT_CRITERIA.md | tr -d '\r' | sha256sum`).
Both hashes refer to the same approval event; the criteria content
(§0–§6) is unchanged between them.

Hard rules for every slice: AGENTS.md invariants 1–8 never weaken;
existing tests, expected outputs and gate files are frozen; RED test
first with raw first-run output saved under `_internal/` before any
fix; `cmd.exe /c scripts\gate.cmd` exit 0 before every commit and CI
green before merge; one roadmap item per cycle on `hermes/long-term`;
simulation only; no consume-once relaxation (D42 stays owner-owned).

## 0. What exists today (evidence, not claims)

Criterion-level tests already merged. These are evidence for named
properties at unit level only — they are NOT §5 measurements and NOT
M6 completion:

| Criterion | Test | Where | Merged via |
|---|---|---|---|
| P1, P2 | `sensor_deg_and_mm_drive_joints_exactly_and_out_of_limit_sensor_rejects` | `src/lib.rs:2669` | PR #37 |
| M2 | `session_open_requires_seeds_for_capped_joints` / `session_open_refuses_seed_outside_limits` / `session_open_refuses_nonfinite_seed` | `src/lib.rs:2945/3062/3088` | PR #31 (+earlier) |
| L2 | `session_ai_waypoint_plan_rejects_bad_waypoints_and_holds` | `src/lib.rs:3106` | PR #42 |
| L4 | `effect_check_rejects_sense_outside_reflex_and_propose_outside_think` | `src/lib.rs:2172` | PR #32 |

Supporting machinery that exists: `Session` (D40, `src/lib.rs:334`),
`AiProvider` seam (D25, `run_source_with_provider`, `src/lib.rs:138`),
harness v3 (`scripts/measure_v3.py`, frozen by sha256, built-in
mutations, four-way outcome split + tokens), MuJoCo pick demos with
measured `cube_lift` (CI job `mujoco-friction-demo`).

## 1. Slice order

Risk-first within M6: perception is the input foundation every later
slice builds on; memory extends Session state; planning needs both.
One slice = one cycle = one PR on `hermes/long-term`, gate + CI green
before merge. Order matches the ROADMAP appendix Stage A→B→C mapping.

### Slice 1 — Perception closure (P3, P4, P5) — FIRST
- Criteria: P3 (Missing sensor), P4 (non-finite), P5 (joint current-value read).
- Content: criterion tests closing the remaining perception gaps at
  existing seams. No new production code expected; if a test exposes a
  real gap the fix is a separate reviewed change in the same cycle.
  - P3: absent sensor usable only under `present()`; reflex touching
    Missing ends the round with the robot's hold (SPEC §11); no invented
    0.0. Partial existing: `hold_applies_on_missing_sensor_touched_in_reflex`.
    Add the §2 pass shape (present/else branches distinguishable from run output).
  - P4: `nan`/`inf` via CLI `--sensor` and computed non-finite values
    reach `isfinite()` fail-closed; a value that reaches guard is
    rejected, never traps by itself, never reaches a motor. Partial
    existing: `nonfinite_literal_reaches_guard_and_rejects` (literal only).
    Add the CLI-injected path the criteria name.
  - P5: joint current value readable only under `present(<joint>)`;
    Missing before first successful guard; direct use = compile_error.
    Partial existing: `bare_joint_read_is_current_value_or_missing`.
    Add the valid-after-guard case and the direct-use compile_error case
    pinned to §2 pass values.
- RED tests first: new `#[test]` fns in `src/lib.rs` marked `// M6 P3/P4/P5`.
- Files: `src/lib.rs` (tests only unless a gap is found). The criteria
  document is frozen by its approval — do not edit.
- Verification: `cargo test --lib`, then `cmd.exe /c scripts\gate.cmd` exit 0; CI green.
- Gate rule: frozen paths untouched (`scripts/preflight.cmd` clean); no
  expected-output edits; gate exit 0 before commit.

### Slice 2 — Memory closure (M1, M3, M4)
- Criteria: M1 (cross-step rate state), M3 (read-back origin), M4 (trap lock).
- Content: criterion tests on `Session` for the remaining memory criteria.
  - M1: open with valid seed, step past ratelimit across steps →
    rejected (not first-free per step), `motors_exact` exact. Partial
    existing: `session_rate_limit_holds_across_steps`; pin the §3
    cross-step overrun shape.
  - M3: AI value read back and used to drive ANOTHER joint (direct +
    through fn) → compile_error where statically visible, runtime reject
    as backstop; ordinary read-back still works.
  - M4: trap then step again → session locked, trapped snapshot returned,
    no motor movement, recorded HOLD signal. Partial existing:
    `session_locks_after_trap`; add the §3 evidence shape (hold content +
    repeated steps).
- RED tests first, same rules. Files: `src/lib.rs` tests.
- Verification + gate rule: as Slice 1.

### Slice 3 — Planning closure (L1, L3) + simulation evidence
- Criteria: L1 (multi-waypoint plan through guard, measured from
  simulation), L3 (consume-once: two sets from one unwrap → second
  rejects spent-episode + hint).
- Content:
  - L3: criterion test pinning D42 behaviour exactly (partial existing:
    `spent_episode_reject_reason_names_consume_once`); add the §4
    two-set-from-one-unwrap shape with exact reason + hint strings and
    the legal alternative (compute final value first, single set).
  - L1: multi-step simulated pick (descend/pinch/lift) where every
    waypoint passes `propose->unwrap->guard->set` and the outcome is
    measured from the simulation (`cube_lift` from
    `demo/mujoco_pick2.py`/`mujoco_pick3.py`), threshold pinned BEFORE
    the run (existing demo criterion `cube_lift > 0.05`); never tuned
    after seeing results. Runs in the existing CI job.
- RED tests first. Files: `src/lib.rs` (L3 test); `demo/`/`examples/`
  only additively if a new waypoint program is needed — never edit
  frozen expected outputs.
- Verification: `cargo test --lib`; `cmd.exe /c scripts\gate.cmd` exit 0;
  CI incl. the mujoco job green.
- Gate rule: as Slice 1.

### Slice 4 — Integration + §5 gate (only after slices 1–3 merged)
- Criteria: M6 §5 (all items).
- Content: build the §5 held-out measured set per criteria §0/§6:
  task author who has not seen SPEC/criteria; SPEC+harness sha256-locked
  BEFORE authoring; fresh author writes once; measured once with frozen
  harness v3; `measure_v3.py --selftest` rc=0 before measuring (§5.4);
  the cross-model-family rule (D52 / Phase 0c item (f)) recorded honestly
  if it cannot be met in a round. This slice produces measurement
  evidence or a documented failure. It may conclude "M6 passes" only if
  every §5 item holds on committed+pushed artefacts.
- Files: `measure/m6_heldout/` (new; committed+pushed before any claim);
  `scripts/measure_v3.py` UNTOUCHED (frozen by its own hash).
- Verification: `python scripts/measure_v3.py --selftest` rc=0;
  `--freeze` then exactly one measured run; raw output committed under
  `measure/m6_heldout/` (evidence must be pushable, not `_internal/`).
- Gate rule: harness never edited after seeing results (edit = set
  void, rebuild); no criteria change after seeing results.

## 2. Explicit non-goals / boundaries
- No M6 production code in this parent task.
- No consume-once relaxation; no harness/criteria edits post-results.
- No 90-day demand test (separate task, owner approval pending).
- No MODEL_PATH steps (separate track; D50 authorizes step 1 only, not started here).
- No "M6 passes/complete" claim until Slice 4 measures §5 on
  committed+pushed artefacts (D52).
