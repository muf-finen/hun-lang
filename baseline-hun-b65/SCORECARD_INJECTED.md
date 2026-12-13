# B65 — injected-channel pass (separate experiment, does NOT revise the B65 score)

All previous rounds (B61/B63/B65) ran plain only. This pass re-runs the SAME B65 programs
with `--sensor` / `--ai` to exercise the channels no fresh author had used. Sources are
unchanged; only the invocation differs.

| program | invocation | rc | outcome | lines | motors | verdict vs task |
|---|---|---|---|---|---|---|
| o08 | --sensor force=6.0 | 2 | compile_error | [] | {} | still blocked by the authoring bug (`sensors:` written before `joints:`) — injection cannot help |
| o08 | plain | 2 | compile_error | [] | {} | same |
| o13 | --sensor force=9.0N | 0 | ok | 0, true, 0.00 | {} | program ignores the channel (literal compare); task token 0.00 matches |
| o15 | --ai shoulder=999.0 | 3 | **reject** | 0, true, **1.00** | {} | KIND MATCH (reject, no motor) — but the program printed `1.00` anyway |
| o16 | --ai shoulder=0.5 | 0 | ok | 0, true, 0.50 | **shoulder=0.50rad** | MATCH **with** semantic evidence this time |

## Injected-channel totals (same 20 programs, D10 kinds)
18/20 — misses are o08 and o18, both authoring bugs already present in the plain run
(o08: declaration order; o18: `acc + i` dimensionless-f64 + i32), not language gaps.

## Two findings worth recording
1. **o16 is now proven end-to-end**: the proposal channel really does reach
   `guard(unwrap_untrusted(proposal_shoulder), shoulder)` and command `0.50rad`.
   Earlier rounds' "kind match" for o16 had no motor — this pass supplies it.
2. **New usability gap (not a safety hole):** a HUN program cannot observe whether its own
   `guard` rejected. In o15 the author printed `1.00` unconditionally after
   `set shoulder = guard(...)`, so a rejected command still looked "approved" to the
   program's own output. The motor correctly stayed unset (rejects=1, motors={}), so safety
   held — but the program had no way to tell. Candidate language feature (a way to observe
   the last guard outcome), which per project rules needs its own RED test + gate + DECISIONS
   entry before it exists.

## Not measured
- o18 with `--rounds N`: impossible against these sources (compile error first).
- Hidden set (banned).
