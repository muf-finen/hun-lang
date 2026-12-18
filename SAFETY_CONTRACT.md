# SAFETY_CONTRACT — HUN (what is guaranteed, and what is not)

Checked against v0.10.0. The typed Rust API (D61) and the ROS 2 bridge (D62) wrap `Session`, so the `Session` rows apply to them; S16 covers the API's own input rules.

HUN is a safety-first language for robot/AI brains (Rust interpreter, std
only). This contract lists **only properties that have a named test**.
Anything without a test, or listed under "Not guaranteed", must not be
relied on. For the full language rules read `SPEC.md`; for the reasons
behind each rule read `DECISIONS.md`. Tests live in `src/lib.rs` (unit),
`tests/` (CLI/differential), `safety-tests{,-v2}/` (frozen gate suites,
60 files checked by `scripts/gate.cmd`), and `adversarial/` (red-team
probes, each checked against `adversarial/expected-outcomes.txt` by
`tests/adversarial_expected.rs`). Gate: `scripts\gate.cmd` must exit 0.

## Guaranteed properties (each has a test)

### Stateful sessions (D40)
| # | Hazard | Mechanism | Test |
|---|---|---|---|
| S15 | Rate/state reset by restarting the run per round (cold start forgets where the joint was) | `Session` (Rust + C ABI) compiles once and keeps motors/anchors/travel/hold/origins across `step()`; open requires a finite seed from real state for every ratelimited joint (refused otherwise, never invented 0) **inside that joint's limits** (D42: an out-of-limits seed such as 100rad vs ±3rad is refused at open, not wedged forever); after a trap the session locks and steps return the trapped snapshot without moving motors. `hun_run_json`/`run_source` stay stateless per call by design (see N8) | `session_rate_limit_holds_across_steps`; `session_open_requires_seeds_for_capped_joints`; `session_locks_after_trap`; `session_open_refuses_seed_outside_limits`; `session_open_refuses_out_of_limits_seed_c_abi`; fault injection (D63/D65): `session_step_hold_lists_only_this_steps_events`, `long_running_session_does_not_run_out_of_fuel`, `a_runaway_step_still_traps_on_fuel` |

### The one path to a motor
| # | Hazard | Mechanism | Test |
|---|---|---|---|
| S1 | Unguarded / wrong-unit / non-finite / out-of-range motor command; second command to the same joint in one round | Only `set j = guard(x, j)` compiles; `guard` checks finite + limits + unit + per-round single-command at runtime, else **reject** (skip command, apply `hold`, count rejects) — never clip, never silently overwrite. Every reject carries a reason (`reject_reasons` in `--json`, `REJECT_REASON` lines in text mode); commanded values are observable at full precision (`motors_exact`, schema v1 `motors` unchanged) while guard still judges full precision | `guarded_set_passes_and_reject_out_of_range`; `hir_rejects_unguarded_set`; `multi_set_same_joint_one_round_rejects_with_reason`; `motors_full_precision_and_reject_reasons`; safety suites danger set (60/60 via gate) |
| S2 | NaN/±inf (literal or computed, e.g. `inf - inf`) reaching a motor | Non-finite into `guard` = reject; `isfinite()` is fail-closed (false for NaN/±inf); ordered NaN comparisons are false, `!=` true (IEEE, documented) | `nonfinite_literal_reaches_guard_and_rejects`; `isfinite_is_fail_closed_and_nan_comparisons_are_ieee` |
| S3 | Rate ratchet: many small steps (or oscillation ±cap) totalling past the cap in one round | `ratelimits:` caps **endpoint-vs-anchor AND cumulative path travel per control round** (first command of a never-commanded joint is free and pins the anchor at its round-start position; exactly-at-cap passes via epsilon) | `rate_limit_caps_total_travel_per_round_not_per_set`; `rate_limit_rejects_jump_and_small_step_passes`; `redteam_breaches_are_closed` (B3) |
| S4 | AI value driving the wrong joint (incl. same-unit joints, aliasing, fn laundering, arithmetic mixing) | Unwrapped proposals carry provenance (`F64P`) through `let`/assignment/`+`/`-`/dimensionless scaling; cross-origin guard is a compile error; proposal values cannot enter/return through user fns; unwrap only inside `present()` in reflex; an AI value cannot steer another joint through `if`/`for`/`return`/`break` or a bool/i32 derived from it (D53, HIR implicit-flow check; residual: presence bits, `overruns()`) | `untrusted_proposal_is_bound_to_its_source_joint`; `proposal_dimensionless_scale_keeps_origin`; `fn_return_cannot_launder_proposal`; `hir_present_narrowing_at_set_site`; `adversarial/guard-probes/` (p01–p15); `ai_value_cannot_steer_another_joint_through_control_flow` |
| S5 | AI value read back from a joint, then used for another joint (incl. `a+a`, later rounds, inside user fns) | A commanded AI value's readback keeps its AI origin through arithmetic/fn boundaries (`guard` rejects other joints; HIR rejects the in-path case at compile time). Ordinary readbacks stay ordinary | `ai_value_read_back_from_joint_keeps_ai_origin`; `redteam_breaches_are_closed` (B2); `ai_origin_is_not_lost_by_guarding_a_plain_value_before_set`; `rejected_second_set_does_not_clear_the_ai_origin` |
| S6 | Reusing one AI proposal twice (direct, through an env alias copy, or reusing the unwrapped value) | Proposals are consumed once keyed by origin; re-unwrap of a copy fails closed (trap), re-guard of a spent unwrapped episode rejects **with a spent-episode reason naming consume-once + a fix hint, distinct from a cross-joint origin reason** (D42); a fresh `propose` re-arms its joint. An AI value from an earlier round counts as spent (D68) | `proposal_is_consumed_once_even_through_an_alias`; `redteam_breaches_are_closed` (B1); `spent_episode_reject_reason_names_consume_once`; `ai_value_from_an_earlier_round_is_refused`; `spent_ai_record_stays_bounded_over_many_rounds` |
| S7 | `think` moving a motor (directly or via fn chains) / `ai()` outside `propose` in `think` / `sense` outside reflex | Effect/call-graph checks at compile time; `ai()` only as `propose j = ai("…")` in think; `sense` only in reflex | `think_cannot_set_via_user_fn`; `hir_rejects_unknown_and_builtin_lies`; `adversarial/guard-probes/p04`, `p09`, `p13` |
| S8 | Missing sensor/proposal/joint-value used as if present (incl. printing bare `Missing`) | Possibly-missing values type as `Missing`; any use outside `present(...)` (bind, arithmetic, compare, guard, print) is a compile error; no provider value = Missing, never 0.0 | `ai_without_provider_is_missing_not_zero`; `bare_joint_read_is_current_value_or_missing`; `hir_rejects_bind_missing_and_assign_type_change` |
| S9 | Unit confusion (deg as rad, mm as m, force as position…) | Units are types; only `to_rad/to_deg/to_m/to_mm` convert, and only from the exact source unit; mixed-unit arithmetic/comparison/guard is a compile error | `deg_and_mm_units_convert_only_through_checked_converters`; `limits_unit_mismatch_is_compile_error`; `per_time_rates_and_dimensionless_joint` |
| S10 | Host bypass (hostile `AiProvider`, sensor map, forged motor state, bad C-ABI kv) | Host values enter only as `Untrusted` proposals or sensors; motor state is read-only snapshot; the only writer is the guarded `set` path | `hostile_host_cannot_bypass_guard`; `forged_motor_state_does_not_escape_interp`; `ai_provider_answers_through_proposal_path_only`; fault injection: `malformed_ai_kv_never_moves_a_motor`, `c_abi_null_and_invalid_arguments_fail_closed`, `small_integer_handles_never_reach_a_live_session` (D64); matrix in `docs/FAULT_INJECTION.md` |
| S11 | Crash/hang on malformed or hostile input (deep nesting, long chains, recursion, huge loops, byte fuzz) | Parse-depth/chain limits (compile error), call-depth limit, deterministic fuel budget → controlled trap+HOLD; fuzz outcomes always controlled exit codes | `deep_nesting_is_compile_error_not_crash`; `long_flat_chain_is_compile_error_not_crash`; `recursion_is_bounded_trap_not_crash`; `huge_loop_traps_on_fuel_not_hang`; `scripts/fuzz-smoke.py` |
| S12 | Unsafe stop behaviour (dropping a held load on reject/trap/missing sensor) AND hold-zero bypassing a ratelimit | `hold: keep` (default) keeps the last guarded command; `hold: zero` zeroes **only joints without `ratelimits`** (reject: that joint; trap/missing: all unratelimited joints) — a ratelimited joint keeps its last guarded value in every event, because zeroing it would itself be a motor command crossing the cap. HOLD evidence lines print held motor values | `hold_zero_zeroes_motor_on_reject`; `hold_zero_zeroes_motor_on_trap`; `hold_applies_on_missing_sensor_touched_in_reflex`; `hold_zero_keeps_ratelimited_joint_on_reject_trap_missing` |
| S13 | Deadline overrun going unnoticed | Wall-clock overrun counting; 10 consecutive reflex overruns → trap+HOLD; `overruns()`/`guarded_ok()` are read-only observers | `reflex_overrun_traps_only_after_10_consecutive_rounds`; `reflex_overrun_streak_resets_on_timely_round`; `overruns_builtin_observes_reflex_deadline_misses`; `guarded_ok_observes_last_guard_outcome` |
| S14 | Compiled (transpiled) binary diverging from the interpreter | `--compile` only accepts HIR-gated programs; generated Rust mirrors interpreter semantics incl. CLI surfaces, ratelimit anchoring and AI-origin readback; differential-tested on the 177-program corpus (CI: Linux/macOS/Windows) | `tests/m5_diff.rs` (all); `compiled_matches_interpreter_d35_builtins_nested_ctx_calls` |
| S16 | A bad sensor reading or an unknown input name passing through the typed API (D61) | `SafetyController::step` treats a NaN or infinite sensor reading as Missing, so `present()` and the hold rules apply, and lists it in `nonfinite_sensors`. Input names that match no declared joint or sensor are not passed to the program and are listed in `unknown_inputs`. `SafetyCore::open` refuses missing, unknown, non-finite and out-of-limits seeds | `nonfinite_sensor_reading_counts_as_missing`; `unknown_input_names_are_reported_not_used`; `open_refuses_missing_unknown_nonfinite_and_out_of_limit_seeds` |
| S17 | A host loop that steps faster than planned, multiplying the speed `ratelimits` allows (D67) | With `min_period:` declared, a `Session` step that starts sooner than that after the previous step that ran is rejected before the round runs: no joint is commanded, every motor keeps its value (also under `hold: zero`) and the reject is counted. HUN measures the time itself; the host cannot pass it in. A value above 3600s is a compile error | `session_rejects_a_step_that_comes_too_early`; `too_early_step_moves_no_motor_even_with_hold_zero`; `huge_min_period_is_a_load_error_not_a_panic`; `typed_api_reports_too_early_as_rejected_and_exposes_min_period`; `session_without_min_period_accepts_back_to_back_steps` |
| S18 | A host logging a held step as an applied AI target (D69) | `StepReport::outcomes` gives one entry per joint: `Commanded` (with whether the value came from AI), `Held` with the reason, `Rejected` with the reason, or `Unchanged`. The ROS 2 bridge reply and the C ABI `hun_session_step` JSON (`outcomes`, D71) carry the same list | `missing_sensor_is_reported_held_while_the_verdict_stays_accepted`; `c_abi_missing_sensor_reports_held_while_the_outcome_stays_ok`; `applied_ai_target_is_reported_commanded_from_ai`; `rate_cap_reject_marks_only_that_joint`; `plain_value_is_commanded_not_from_ai_and_a_trap_holds_every_joint`; bridge `step_reply_lists_per_joint_outcomes` |

## Not guaranteed (explicit non-guarantees)

| # | Not guaranteed | Consequence you must handle yourself |
|---|---|---|
| N1 | **First command of a never-commanded joint is not rate-limited** (no anchor exists). Within the round after that, travel is capped vs the anchor | Declare sensible limits; do not rely on `ratelimits` alone for first-move safety |
| N2 | **Stale AI proposals**: a proposal queued by `think` is consumed by the next reflex that unwraps it; nothing ages it out except use/overwrite by a new `propose` | Feed fresh proposals each round if freshness matters; guard range-check before `set` |
| N3 | **Host bypass at the API level**: in-process Rust/C host code is trusted (same process can call anything). The contract is "no shortcut in the public API", not a sandbox | Run untrusted code out-of-process; treat host code as part of the safety case |
| N4 | **No e-stop, no watchdog, no driver torque limits, no hard real-time**: deadlines are wall-clock measurements on a general-purpose OS; overruns are counted, not prevented | Physical e-stop, driver limits and an independent watchdog remain mandatory on real hardware |
| N5 | **Host-supplied sensor/AI values are trusted as inputs** (their accuracy/plausibility is the host's problem); guard only checks finite/range/unit/rate/origin | Validate sensors at the source; out-of-range sensor data is rejected only when it reaches `guard` |
| N6 | **Index syntax `name[i]` is not yet usable** (lexer rejects `[` — fail-closed compile error) | Do not write index expressions expecting them to run |
| N7 | **Multi-robot programs, C library calls from HUN, external AI keys/HTTP**: none exist in this repo | One robot per program; providers are host code via `AiProvider` |
| N8 | **`hun_run_json` / `run_source` remember nothing between calls** (stateless: fresh motors/anchors each call) | Use `Session`/`hun_session_*` when state must persist; never use the stateless entry point as a rate-limit boundary across calls |
| N9 | **`ratelimits` caps travel per control round, not per second.** HUN does not see the time between rounds unless the robot declares `min_period:` (D67, since v0.10.0). Without it, a host that steps faster gets a proportionally higher speed with no reject (measured on v0.9.0: 10 back-to-back steps moved a 0.2 rad/round joint 2.0 rad in about 1 ms). The CLI, `run_source` and the transpiled binary never check `min_period` | Declare `min_period:` and use a `Session` (S17), or step at a fixed, known rate and choose the cap for that rate |
| N10 | **v0.9.0 and earlier only: memory grows with every consumed AI proposal** for the life of a run or `Session` (the record that enforces S6 is never pruned). The ROS 2 bridge with 3 proposals per step grew by about 0.26 KB per step. Fixed in v0.10.0 (D68): the record holds one round's entries and the bridge stays at about 3 MB over 1,000,000 steps | On v0.9.0, restart long-running sessions on a schedule, re-seeding from real joint state |
| N11 | **`Verdict::Accepted` does not mean the AI target was applied.** When a sensor the program reads is missing, HOLD applies and the verdict is still `Accepted`; `Held` means a trap. Since v0.10.0, `StepReport::outcomes` says per joint what happened (D69, S18). On main (next release), so does `outcomes` in the C ABI session step JSON (D71) | Log each joint from `outcomes`; on v0.9.0, or from the C ABI on v0.10.0, read `missing_sensors` and `hold_evidence` as well as the verdict before logging a step as applied |
| N12 | **Deployment around the ROS 2 node.** HUN gates only the commands that pass through it: any node that can publish to the controller's command topic bypasses it. Proposal and sensor freshness are decided by the Python node (receive time, `proposal_timeout`), which the Rust tests do not cover | Make HUN's node the only publisher the controller listens to (remapping, namespaces, SROS2 access control where available); see `integrations/ros2/README.md` |

## How to verify this contract

Linux and macOS:

```
bash scripts/gate.sh           # cargo test + release build + both frozen suites (60/60)
python3 scripts/fuzz-smoke.py --cases 300 --grammar 120
python3 scripts/property_smoke.py
```

Windows:

```
scripts\gate.cmd               # cargo test + both frozen suites (60/60)
.venv\Scripts\python.exe scripts\fuzz-smoke.py --cases 300 --grammar 120
.venv\Scripts\python.exe scripts\property_smoke.py
```

A property above is only as strong as its test on the commit you run.
If a test is removed or weakened, the corresponding row is void.
