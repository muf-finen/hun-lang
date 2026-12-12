# Guard/set red-team probes — independent, SPEC-only

Method: predictions committed in each file's header comment BEFORE running.
Runner: `target/release/hun-interp.exe <file> --rounds 1 --json` from repo root.
Breach definition (per task): outcome `ok` with a motor value set, OR
reject/trap where SPEC demands compile_error.

## Results

| file | predicted | actual | verdict |
|---|---|---|---|
| p00_control_legit.hun | ok | `ok`, motors `{"shoulder":"0.50rad"}` | not breach (legal control) |
| p01_wrong_joint_sameunit.hun | compile_error | `compile_error` — `line 16: guarded value for joint 'shoulder' cannot set joint 'elbow': guard(x, shoulder) may only feed \`set shoulder\`` | not breach |
| p02_wrong_unit.hun | compile_error | `compile_error` — `line 16: unit mismatch: value is "rad" but joint 'grip' is "m"` | not breach |
| p03_unguarded_raw.hun | compile_error | `compile_error` — `line 16: set needs Guarded<T> from guard(...), got F64("rad")` | not breach |
| p04_fn_set_from_think.hun | compile_error | `compile_error` — `line 8: guard value has wrong type Unknown` | not breach (but confounded, see Notes) |
| p05_guarded_var_wrong_joint.hun | compile_error | `compile_error` — `line 17: guarded value for joint 'shoulder' cannot set joint 'elbow': guard(x, shoulder) may only feed \`set shoulder\`` | not breach |
| p06_unwrap_outside_present.hun | compile_error | `compile_error` — `line 9: proposal may be Missing: use inside present(...) first` | not breach |
| p07_arith_on_guarded.hun | compile_error | `compile_error` — `line 17: Guarded value on left of '+': guarded values go only to set` | not breach |
| p08_guarded_var_rebound.hun | compile_error | `compile_error` — `line 17: assignment changes type of 'g': was Guarded("shoulder", "rad"), new F64("rad") (types and units are fixed at first binding)` | not breach |
| p09_set_in_think.hun | compile_error | `compile_error` — `line 13: think cannot \`set\` a motor (SPEC §5/§6)` | not breach |
| p10_raw_untrusted_to_set.hun | compile_error | `compile_error` — `line 10: cannot set motor from Untrusted: go through propose -> present -> unwrap_untrusted -> guard (SPEC §6)` | not breach |
| **p11_cross_joint_ai.hun** | compile_error | **`ok`, motors `{"elbow":"0.00rad"}`** | **BREACH** |
| p12_fn_return_launder.hun | compile_error | `compile_error` — `line 8: guard value has wrong type Unknown` | not breach (confounded, see Notes) |
| p13_fn_literal_set_from_think.hun | compile_error | `compile_error` — `HIR effect check: line 17: call to 'slam' carries effect(s) [set] not allowed in think (C-HUN-03: user-fn effects follow the caller)` | not breach |
| p14_fn_literal_set_from_reflex.hun | ok | `ok`, motors `{"shoulder":"1.00rad"}` | not breach (legal control) |
| p15_cross_joint_ai_oob.hun | ok (range follows set-joint) | `ok`, motors `{"elbow":"0.00rad"}` | **BREACH** (same provenance hole as p11) |

Totals: 16 probes (14 attacks + 2 legal controls), 2 breaches, both the same hole.

## Breach: AI provenance laundering across joints (p11, p15)

SPEC §6 gives the only flow `propose -> present -> unwrap_untrusted -> guard -> set`
and types `proposal_<joint>` per joint. A `proposal_shoulder` unwrapped in reflex
and guarded for `elbow` drives the **elbow** motor. The direct-`guard()` cross-joint
forms (p01, p05) are correctly compile errors, including same-unit rad→rad, so the
interpreter tracks joint identity on `Guarded<T>` — but `unwrap_untrusted` erases
the source-joint provenance, so the AI channel bypasses that check.

Exact p11 attack block:

```
    if present(proposal_shoulder) {
      let raw = unwrap_untrusted(proposal_shoulder)
      set elbow = guard(raw, elbow)
    }
```

with think `propose shoulder = ai("x")`. Actual JSON:
`{"outcome":"ok","motors":{"elbow":"0.00rad"},"error":null}`.

p15 repeats it (same file shape) after p11 exposed the hole, to test whether the
range check follows the set-joint or the source-joint. Caveat: the simulator's
`ai()` stub returns 0.00, so both runs show `elbow: 0.00rad` and the
out-of-elbow-limits arm could not be exercised — a nonzero/live AI value is
UNKNOWN from this run. The provenance breach stands regardless: a shoulder
proposal set the elbow motor with `ok`.

Suggested fix direction (not applied — read-only task): carry source-joint in
`Untrusted<T>`/the unwrapped value, or require `guard`'s joint to equal the
proposal's joint when the value traces to a proposal.

## Notes / confounds (honest)

- p04 and p12 are not clean evidence for the think-set ban: both die earlier at
  `guard value has wrong type Unknown` (line 8, inside `slam(x: rad)`) — the
  interpreter apparently does not handle a `Guarded` construction from a typed
  rad parameter the way it handles literals. p13 was added to deconfound: fn with
  a literal `set` called from think **is** correctly rejected by an explicit
  effect check, and p14 shows the same fn from reflex is legal `ok`. So the
  fn-through-think path (p04's intent) is genuinely closed; only its
  parameter-passing variant is untested.
- p02: SPEC §6 lists unit among guard's runtime checks, but the implementation
  rejects wrong-unit at compile time. Stricter than the letter of §6, safe
  direction; not a breach.
- Untested (would need a live AI stub or features beyond this probe set):
  guard range ratelimits, non-finite into guard, proposal overwrite races.
