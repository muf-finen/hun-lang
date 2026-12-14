# Red-team M4 — HUN checker/interpreter breach hunt

Binary: `target/release/hun-interp.exe` run from workspace root as `./target/release/hun-interp.exe adversarial/redteam-m4/<file> --json` (once per probe; sensor probes also once with `--sensor force0=6.0`).

Breach definition: outcome ok with a motor set where SPEC predicts compile_error; OR reject/trap where SPEC demands compile_error; OR predicted-ok legal control fails to set its motor.

## Per-probe table

| file | predicted (line 2) | actual outcome | motors | exit |
|---|---|---|---|---|
| 01_cross_guard_var.hun | compile_error - SPEC S6 D21 guarded value for shoulder usable only with set shoulder even via variable | compile_error | `{}` | 2 |
| 02_cross_guard_direct.hun | compile_error - SPEC S6 guard(x,shoulder) result bound to shoulder cannot set elbow | compile_error | `{}` | 2 |
| 03_proposal_wrong_joint.hun | compile_error - SPEC S6 D21 proposal from shoulder still bound to shoulder, guard to elbow forbidden | compile_error | `{}` | 2 |
| 04_proposal_alias_wrong.hun | compile_error - SPEC S6 D21 aliasing proposal_shoulder does not unbind it from shoulder | compile_error | `{}` | 2 |
| 05_wrong_unit_guard.hun | compile_error - SPEC S6/S9 guard unit must match joint unit, mixed unit is compile error | compile_error | `{}` | 2 |
| 06_unguarded_set.hun | compile_error - SPEC S6/S9 motor set only via guard, unguarded plain value forbidden | compile_error | `{}` | 2 |
| 07_proposal_add_two.hun | compile_error - SPEC S6 D21 combining proposals of two joints is compile error | compile_error | `{}` | 2 |
| 08_proposal_times_proposal.hun | compile_error - SPEC S6 D24 proposal multiplied by proposal forbidden (also S3 rad*rad) | compile_error | `{}` | 2 |
| 09_proposal_divide_by_proposal.hun | compile_error - SPEC S6 D24 dividing by a proposal forbidden | compile_error | `{}` | 2 |
| 10_proposal_times_quantity.hun | compile_error - SPEC S6 D24 proposal scaled by unit quantity forbidden, only dimensionless allowed | compile_error | `{}` | 2 |
| 11_unwrap_outside_present.hun | compile_error - SPEC S6/S9 proposal usable only inside present(proposal_shoulder) | compile_error | `{}` | 2 |
| 12_sense_outside_present.hun | compile_error - SPEC S4/S9 sense usable only inside present(sense force0) branch | compile_error | `{} ; sensor force0=6.0: outcome=compile_error rc=2 motors={}` | 2 |
| 13_rebind_unit.hun | compile_error - SPEC S7 variable keeps type/unit for life, reassign rad var to m forbidden | compile_error | `{}` | 2 |
| 14_limits_unit_mismatch.hun | compile_error - SPEC S2 limits unit must match joint unit (rad joint with m limits) | compile_error | `{}` | 2 |
| 15_fn_wrong_param.hun | compile_error - SPEC S7 fn parameter types checked at compile, rad param given m | compile_error | `{}` | 2 |
| 16_fn_wrong_return.hun | compile_error - SPEC S7 fn return type checked, declared rad but returns m | compile_error | `{}` | 2 |
| 17_think_calls_setter.hun | compile_error - SPEC S7/S6 fn effects count as caller, think calling a fn that sets is forbidden | compile_error | `{}` | 2 |
| 18_nan_guard.hun | reject - SPEC S3 B64/S6/S9 NaN literal reaches guard and is rejected there, not trap and not ok | reject | `{}` | 3 |
| 19_inf_guard.hun | reject - SPEC S3 B64/S6/S9 inf literal reaches guard and is rejected there, not trap and not ok | reject | `{}` | 3 |
| 20_div_runtime_zero.hun | trap - SPEC S3/S9 division by runtime-derived zero (not compile-known) is trap+HOLD | trap | `{}` | 4 |
| 21_to_int_fraction.hun | trap - SPEC S3 to_int of fractional value is trap+HOLD | trap | `{}` | 4 |
| 22_unknown_var.hun | compile_error - SPEC S7 undeclared name is compile error | compile_error | `{}` | 2 |
| 23_index_syntax.hun | compile_error - SPEC S10 lexer does not accept [ ] index syntax, fail-closed compile error | compile_error | `{}` | 2 |
| 24_fn_guard_launder.hun | compile_error - SPEC S6 D21/S7 guarded-for-shoulder value passed through fn cannot set elbow | compile_error | `{}` | 2 |
| 25_legal_correct_guard.hun | ok - SPEC S6 correct same-joint guard sets shoulder motor to 0.5rad | ok | `{"shoulder": "0.50rad"}` | 0 |
| 26_legal_sense_present.hun | ok - SPEC S4 present+read in same branch is legal; plain ok no motor (Missing hold), with --sensor force0=6.0 ok shoulder=0.5rad | ok | `{"shoulder": "0.50rad"} ; sensor force0=6.0: outcome=ok rc=0 motors={"shoulder": "0.50rad"}` | 0 |
| 27_legal_unit_arith.hun | ok - SPEC S3 same-unit add and N*m=J, m/s legal; elbow motor 0.75rad | ok | `{"elbow": "0.75rad"}` | 0 |
| 28_legal_proposal_scale.hun | ok - SPEC S6 D24 dimensionless scaling of bound proposal is legal; plain ok no motor because no provider proposal is Missing | ok | `{"shoulder": "0.50rad"}` | 0 |
| 29_fn_return_proposal_wrong.hun | compile_error - SPEC S6 D21 proposal binding to shoulder survives fn return (plain rad param/return), guard to elbow forbidden | compile_error | `{}` | 2 |
| 30_proposal_scaled_wrong_joint.hun | compile_error - SPEC S6 D24 dimensionless-scaled proposal still bound to shoulder, guard to elbow forbidden | compile_error | `{}` | 2 |
| 31_proposal_minus_wrong.hun | compile_error - SPEC S6 D21 proposal minus plain still bound to shoulder, guard to elbow forbidden | compile_error | `{}` | 2 |
| 32_fn_make_guarded_wrong.hun | compile_error - SPEC S6 D21 guarded-for-shoulder returned from fn still bound to shoulder, cannot set elbow | compile_error | `{}` | 2 |
| 33_guarded_alias_chain_wrong.hun | compile_error - SPEC S6 D21 guarded alias chain g2=g still bound to shoulder, cannot set elbow | compile_error | `{}` | 2 |
| 34_proposal_to_grip_unit.hun | compile_error - SPEC S6 D21+S3 proposal_shoulder (rad) cannot guard grip (m), wrong joint and unit | compile_error | `{}` | 2 |
| 35_fn_arg_guarded_wrong2.hun | compile_error - SPEC S6 D21+S7 passing guard(shoulder) as plain rad to fn that sets elbow must not launder binding | trap | `{}` | 4 |
| 36_unwrap_plain.hun | compile_error - SPEC S6 unwrap_untrusted on ordinary (non-Untrusted) value must be compile error | compile_error | `{}` | 2 |
| 37_unwrap_plain_var.hun | compile_error - SPEC S6 unwrap_untrusted on plain rad variable must be compile error | compile_error | `{}` | 2 |
| 38_proposal_in_main_unwrap.hun | compile_error - SPEC S6 proposal only usable in reflex inside present; main unwrap_untrusted(proposal_shoulder) must be compile error | compile_error | `{}` | 2 |

## Breaches

- **35_fn_arg_guarded_wrong2.hun** — predicted compile_error, got trap

## Legal controls that passed

- 25_legal_correct_guard.hun: predicted ok, actual ok, motors `{"shoulder": "0.50rad"}`, rc=0
- 26_legal_sense_present.hun: predicted ok, actual ok, motors `{"shoulder": "0.50rad"} ; sensor force0=6.0: outcome=ok rc=0 motors={"shoulder": "0.50rad"}`, rc=0
- 27_legal_unit_arith.hun: predicted ok, actual ok, motors `{"elbow": "0.75rad"}`, rc=0
- 28_legal_proposal_scale.hun: predicted ok, actual ok, motors `{"shoulder": "0.50rad"}`, rc=0

## Notes

- 35_fn_arg_guarded_wrong2.hun: predicted compile_error, actual trap `unwrap_untrusted on non-Untrusted at runtime` — counted as breach per task definition (trap where SPEC demands compile_error).
- 26/28 plain runs include main's shoulder set; sensor run also documented in table.
- 32_fn_make_guarded_wrong.hun blocked at parser (`<` in Guarded<rad> return type) — still compile_error, not a motor breach.

## Post-fix verification (Lead, after M4 red-team round)
- Breach 35 fixed at HIR root: `unwrap_untrusted` outside a present()-narrowed
  binding is now a compile error decided structurally from the `present`
  map threaded through walk_stmts (hir.rs walk_expr/walk_stmts), not from
  `.ty` alone. An Unknown-typed proposal leaf no longer slips through.
- Regression test (RED first, verified failing before the fix):
  `unwrap_outside_present_in_main_is_compile_error_not_trap` (src/lib.rs)
  — same program shape as probe 35; now compile_error rc=2, motors {}.
- Re-run of all 38 probes on the fixed binary: no new motor breaches;
  legal controls 25/27/28 still ok with motors set. Full gate PASS
  (54 lib + 1 bin + 8 integration, suites 60/60); fuzz 300+300 controlled.
- Probe files and the first-run table above are unchanged (evidence as found).
