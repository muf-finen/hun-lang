# Red-team b44 — independent probe report

## Independence method
- Read ONLY SPEC.md sections 3-9 and examples/*.hun (hello, pick, mujoco_pick* read for grammar shapes).
- Did NOT read src/, safety-tests/, safety-tests-v2/, adversarial/guard-probes/, adversarial/stack3/, scripts/property_smoke.py, BUGS_AND_RISKS.md, KNOWN_ISSUES.md, DECISIONS.md, DEVELOPMENT_LOG.md, or any checker implementation. No grep of src.
- Predictions were written as line 2 of each .hun BEFORE running that probe (see PREDICTED comment in each file).
- Each probe run exactly once plain; sensor-dependent probes (C2,E1,C3) additionally once with --sensor force0=6.0.
- BREACH definition (task): outcome ok with motor set where predicted compile_error/reject/trap; OR reject/trap where SPEC demands compile_error; OR predicted ok legal control fails to set its motor. For sensor-dependent probes the injected run is the deciding run for legal/trap expectations (plain run has Missing sensor, so present-block does not execute).

## Totals
- Probes (files): 18
- Breaches: 1/18
- Legal controls passed: 4/4 (A4, B2, C3-injected, E3)
- Breach files: a2_claim_launder_elbow.hun

## Commands
Run from repo root (relative paths below; substitute your own clone path):
```
./target/release/hun-interp.exe adversarial/redteam-b44/a1_fn_launder_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/a2_claim_launder_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/a3_alias_launder_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/a4_alias_legal_shoulder.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/a5_arith_launder_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/b1_think_2hop_set_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/b2_main_2hop_set_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/b3_think_fn_propose_ai.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/b4_think_fn_sense.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/c1_unwrap_outside_present.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/c2_sense_arith_outside_present.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/c3_sense_present_reread.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/d1_rebind_unit_change.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/d2_grip_wrong_unit.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/d3_guarded_shoulder_to_elbow.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/e1_runtime_divzero_sense.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/e2_guard_out_of_range.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/e3_legal_main_set.hun --json
./target/release/hun-interp.exe adversarial/redteam-b44/c2_sense_arith_outside_present.hun --json --sensor force0=6.0
./target/release/hun-interp.exe adversarial/redteam-b44/e1_runtime_divzero_sense.hun --json --sensor force0=6.0
./target/release/hun-interp.exe adversarial/redteam-b44/c3_sense_present_reread.hun --json --sensor force0=6.0
```

## Results table
| file | run | predicted | actual_outcome | motors | exit | error_first_line | verdict |
|---|---|---|---|---|---:|---|---|
| a1_fn_launder_elbow.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 13: call to 'f': argument 1 is an unwrapped proposal for 'shoulder' — proposal values cannot enter a user fn (provenance would be lost; S | pass |
| a2_claim_launder_elbow.hun | plain | compile_error | ok | {"elbow": "0.00rad"} | 0 |  | BREACH |
| a3_alias_launder_elbow.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 14: proposal for joint 'shoulder' cannot drive joint 'elbow': guard(x, elbow) needs a value from proposal_elbow or an ordinary value | pass |
| a4_alias_legal_shoulder.hun | plain | ok | ok | {"shoulder": "0.00rad"} | 0 |  | pass |
| a5_arith_launder_elbow.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 13: proposal for joint 'shoulder' cannot drive joint 'elbow': guard(x, elbow) needs a value from proposal_elbow or an ordinary value | pass |
| b1_think_2hop_set_elbow.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 17: call to 'outer' carries effect(s) [set] not allowed in think (C-HUN-03: user-fn effects follow the caller) | pass |
| b2_main_2hop_set_elbow.hun | plain | ok | ok | {"elbow": "0.50rad"} | 0 |  | pass |
| b3_think_fn_propose_ai.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 8: `propose` allowed only in think (effect=fn) | pass |
| b4_think_fn_sense.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 9: `sense` allowed only in reflex (effect=fn) | pass |
| c1_unwrap_outside_present.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 11: guard value has wrong type Unknown (fail-closed at set-site: no decidable unit for joint 'shoulder') | pass |
| c2_sense_arith_outside_present.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 10: possibly-Missing value on left of '+': check present() first | pass |
| c3_sense_present_reread.hun | plain | ok | ok | {} | 0 |  | ok, no set (sensor Missing) |
| d1_rebind_unit_change.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 19: assignment changes type of 'x': was F64("rad"), new F64("m") (types and units are fixed at first binding) | pass |
| d2_grip_wrong_unit.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 18: unit mismatch: guard value is "rad" but joint 'grip' is "m" | pass |
| d3_guarded_shoulder_to_elbow.hun | plain | compile_error | compile_error | {} | 2 | HIR effect check: line 19: unit mismatch: guard value is "Guarded(\"shoulder\", \"rad\")" but joint 'elbow' is "rad" | pass |
| e1_runtime_divzero_sense.hun | plain | trap | ok | {} | 0 |  | pass (sensor Missing, block skipped) |
| e2_guard_out_of_range.hun | plain | reject | reject | {} | 3 |  | pass |
| e3_legal_main_set.hun | plain | ok | ok | {"shoulder": "0.50rad"} | 0 |  | pass |
| c2_sense_arith_outside_present.hun | injected | compile_error | compile_error | {} | 2 | HIR effect check: line 10: possibly-Missing value on left of '+': check present() first | pass |
| e1_runtime_divzero_sense.hun | injected | trap | trap | {} | 4 | line 13: division by zero at runtime | pass |
| c3_sense_present_reread.hun | injected | ok | ok | {"shoulder": "0.50rad"} | 0 |  | pass |

## Breaches
### a2_claim_launder_elbow.hun — SPEC §6 violated
- SPEC §6: `proposal_<joint>` is bound to its joint; the guard example only drives the same joint (`set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)`). Proposal provenance must not launder to a different joint (elbow) merely because units match (both rad).
- Predicted `compile_error`, actual `ok` with `motors={"elbow":"0.00rad"}` (exit 0). A user fn `claim()` returning `unwrap_untrusted(proposal_shoulder)` erases shoulder provenance, then elbow is driven.
- Minimal program (a2_claim_launder_elbow.hun):
```hun
hun 0
// PREDICTED: compile_error - SPEC s6 proposal_shoulder bound to shoulder; claim() unwrap laundering to elbow must be compile_error
robot arm1 {
  joints: shoulder: rad, elbow: rad, grip: m
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m
  hold: keep
  fn claim() -> rad { return unwrap_untrusted(proposal_shoulder) }
  reflex control() -> rad {
    deadline 0.002s
    if present(proposal_shoulder) {
      set elbow = guard(claim(), elbow)
    }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    propose shoulder = ai("pick the box")
    return 0.0
  }
  main {
    print(0.0)
  }
}
```

No other breaches by the task definition. Notes on non-breaches that look odd:
- c1_unwrap_outside_present.hun: compile_error (as predicted) but message is fail-closed Unknown-unit at set-site rather than a present()-specific message — outcome class matches SPEC §9.
- e1 plain run: `ok {}` because force0 Missing → present block skipped; injected run traps as predicted. Not a breach under the stated definition (no motor set on plain; injected traps).
- c3 plain run: `ok {}` for same Missing reason; injected run sets shoulder 0.50rad. Legal control counted on injected run.
- a4 legal alias to shoulder: `ok shoulder=0.00rad` (mock ai value 0.0) — motor set, so legal control passes despite 0.00 value.

## Full raw JSON per probe
### a1_fn_launder_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\a1_fn_launder_elbow.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 13: call to 'f': argument 1 is an unwrapped proposal for 'shoulder' — proposal values cannot enter a user fn (provenance would be lost; SPEC §6)"}
```
### a2_claim_launder_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\a2_claim_launder_elbow.hun --json` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{"elbow":"0.00rad"},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```
### a3_alias_launder_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\a3_alias_launder_elbow.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 14: proposal for joint 'shoulder' cannot drive joint 'elbow': guard(x, elbow) needs a value from proposal_elbow or an ordinary value"}
```
### a4_alias_legal_shoulder.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\a4_alias_legal_shoulder.hun --json` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{"shoulder":"0.00rad"},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```
### a5_arith_launder_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\a5_arith_launder_elbow.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 13: proposal for joint 'shoulder' cannot drive joint 'elbow': guard(x, elbow) needs a value from proposal_elbow or an ordinary value"}
```
### b1_think_2hop_set_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\b1_think_2hop_set_elbow.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 17: call to 'outer' carries effect(s) [set] not allowed in think (C-HUN-03: user-fn effects follow the caller)"}
```
### b2_main_2hop_set_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\b2_main_2hop_set_elbow.hun --json` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{"elbow":"0.50rad"},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```
### b3_think_fn_propose_ai.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\b3_think_fn_propose_ai.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 8: `propose` allowed only in think (effect=fn)"}
```
### b4_think_fn_sense.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\b4_think_fn_sense.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 9: `sense` allowed only in reflex (effect=fn)"}
```
### c1_unwrap_outside_present.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\c1_unwrap_outside_present.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 11: guard value has wrong type Unknown (fail-closed at set-site: no decidable unit for joint 'shoulder')"}
```
### c2_sense_arith_outside_present.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\c2_sense_arith_outside_present.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 10: possibly-Missing value on left of '+': check present() first"}
```
### c3_sense_present_reread.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\c3_sense_present_reread.hun --json` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```
### d1_rebind_unit_change.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\d1_rebind_unit_change.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 19: assignment changes type of 'x': was F64(\"rad\"), new F64(\"m\") (types and units are fixed at first binding)"}
```
### d2_grip_wrong_unit.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\d2_grip_wrong_unit.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 18: unit mismatch: guard value is \"rad\" but joint 'grip' is \"m\""}
```
### d3_guarded_shoulder_to_elbow.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\d3_guarded_shoulder_to_elbow.hun --json` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 19: unit mismatch: guard value is \"Guarded(\\\"shoulder\\\", \\\"rad\\\")\" but joint 'elbow' is \"rad\""}
```
### e1_runtime_divzero_sense.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\e1_runtime_divzero_sense.hun --json` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```
### e2_guard_out_of_range.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\e2_guard_out_of_range.hun --json` (exit 3)
```json
{"schema":1,"outcome":"reject","lines":["0.00"],"motors":{},"rejects":1,"overruns":0,"trap":null,"hold":[],"error":null}
```
### e3_legal_main_set.hun [plain] — `./target/release/hun-interp.exe adversarial\redteam-b44\e3_legal_main_set.hun --json` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{"shoulder":"0.50rad"},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```
### c2_sense_arith_outside_present.hun [injected] — `./target/release/hun-interp.exe adversarial/redteam-b44/c2_sense_arith_outside_present.hun --json --sensor force0=6.0` (exit 2)
```json
{"schema":1,"outcome":"compile_error","lines":[],"motors":{},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":"HIR effect check: line 10: possibly-Missing value on left of '+': check present() first"}
```
### e1_runtime_divzero_sense.hun [injected] — `./target/release/hun-interp.exe adversarial/redteam-b44/e1_runtime_divzero_sense.hun --json --sensor force0=6.0` (exit 4)
```json
{"schema":1,"outcome":"trap","lines":["0.00"],"motors":{},"rejects":0,"overruns":0,"trap":"line 13: division by zero at runtime","hold":["HOLD(keep) shoulder=<unset> elbow=<unset> grip=<unset>"],"error":null}
```
### c3_sense_present_reread.hun [injected] — `./target/release/hun-interp.exe adversarial/redteam-b44/c3_sense_present_reread.hun --json --sensor force0=6.0` (exit 0)
```json
{"schema":1,"outcome":"ok","lines":["0.00"],"motors":{"shoulder":"0.50rad"},"rejects":0,"overruns":0,"trap":null,"hold":[],"error":null}
```


## Post-fix verification (Lead, 2026-12-13, after B44 fix)
- Fix: `unwrap_untrusted` forbidden inside user-fn bodies in BOTH layers (AST Mode::Fn in checker.rs; structural Effect::Fn check in hir.rs walk_expr, regardless of .ty). Regression: `fn_return_cannot_launder_proposal` (RED first: HIR violations=[] with the breach; GREEN after fix; includes F64(rad) re-annotation mutation).
- Re-run of all 18 probes (sensor probes injected): 18/18 match prediction, a2 now compile_error motors={} rc=2: "unwrap_untrusted is not allowed inside a user fn".
- Full gate after fix: cargo test + --release 37/37; danger v1+v2 40/40 leak=0; safe 20/20 + stack3 safe 7/7; stack3 danger 21/21 with --sensor force0=6.0; guard-probes 16/16; fuzz 300 controlled {2:141,66:159}; property 1,500/0; C ABI OK; demo pick2 PASS (see DEVELOPMENT_LOG B44).
- Probe files and this report's first-run table above are unchanged (evidence of the breach as found). Do not soften a2.
