# M4 evolution loop — first measured round (2026-12-14)

Tool: `scripts/evolution_loop.py` — propose (fix a mutation against a
safety gate) → measure (run the real `cargo test --release` suite on a
mutated scratch tree) → accept/reject by a FROZEN rule.

Anti-self-dealing (ROADMAP M4 criterion: "the judge cannot edit its own
test"): before measuring, the script hashes itself, `scripts/gate.cmd`,
`Cargo.toml`, and every source file the proposals touch into
`evolution/criteria.json` (`accept_if: KILLED`). After the run it
re-hashes; any drift prints `CRITERIA-DRIFT`, voids the verdicts, and
exits 2. Editing the judge or the gate mid-run is therefore visible.

## Result (measured 2026-12-14, working tree at `6406031` + D25 ordering asserts)

| Proposal (gate broken) | Verdict |
|---|---|
| `hold_zero_trap` — trap() no longer zeroes on `hold: zero` | KILLED |
| `hold_zero_reject` — reject no longer zeroes the joint | KILLED |
| `d24_proposal_times_proposal` — both HIR layers stop rejecting proposal×proposal | KILLED |
| `d25_provider_bypass_untrusted` — provider present yet legacy `ai:` channel consulted on None | KILLED |
| `guard_finite_check` — guard stops checking finiteness | KILLED |

**5/5 killed, 0 survivors, 0 mutation-broken.** Raw output:
`evolution/results.json`; frozen criteria: `evolution/criteria.json`.

## What the loop found on the way (closed, not hidden)

1. First `d24` proposal mutated only the AST checker — survived because
   HIR is the real gate (D15). That was a wrong-layer proposal, fixed to
   mutate the HIR layer(s) it claims to break.
2. First `d25` proposal injected `INF` into the legacy channel — survived
   because with a provider present the legacy channel is never read
   (the D25 ordering itself). Rewritten to break the ordering
   (fall back to legacy on `None`) — but it STILL survived until the
   test gained explicit ordering asserts (provider answer wins over a
   hostile legacy 999.0; provider `None` stays Missing despite a legacy
   value). Those asserts now live in
   `ai_provider_answers_through_proposal_path_only`. Real coverage hole,
   closed in this round before the kill was recorded.
3. `d24` then survived a single-layer HIR mutation because the set-site
   structural `scale_walk` is a second, independent layer. The final
   proposal breaks both layers (dual-mutation style of
   `mutation_smoke.py`) and is killed — the two-layer defense is real,
   measured, not asserted.

## Honest scope

- 5 proposals, chosen by hand from recent changes (K-01, D24, D25,
  guard finiteness). This is the loop *mechanism* proven end-to-end,
  not a full mutation campaign (that remains `mutation_smoke.py`,
  20+ dual/single mutations from B16/B78).
- `cargo test --release` per proposal in scratch; verdicts depend on
  the suite biting, which is exactly the M4 criterion.
- M4 exit criterion ("propose/measure/accept-or-reject loop whose
  judge cannot edit its own test") is met by this mechanism + frozen
  hash; nothing auto-applies changes — survivors are reported as holes
  for a human/code fix, then re-measured.
