# Formal verification prototype (research only)

Nothing in this directory is part of the HUN build, the gate or CI. The
Rust crate has its own `[workspace]` and its own `Cargo.lock`, so the root
`cargo build`/`cargo test` never sees it. No file outside `research/` was
changed.

What it does: one property of the real runtime (a guard reject or accept of
one joint's `set`, and the motor value that follows) is written as a Lean 4
model, proved there, and then compared against the real interpreter on
generated test vectors. A Rust copy of the same decision ("the mirror") is
checked with Kani and compared against the runtime in a Rust test.

```
prototype/
  lean/HunGuard.lean        Lean 4 model, 10 theorems, conformance replay (main)
  lean/lean-toolchain       leanprover/lean4:v4.15.0
  lean/vectors.txt          2000 cases produced by the real runtime (d34edef)
  rust/src/lib.rs           mirror of the guard decision + Kani harnesses
  rust/src/bin/gen_vectors.rs  writes vectors.txt using hun_interp::safety
  rust/src/bin/guard_cost.rs   times the mirror's decision function
  rust/tests/mirror_vs_runtime.rs  mirror vs real Session, arbitrary f64
  results/                  raw outputs quoted in the reports
```

## Versions used

| Tool | Version | Where it came from |
|---|---|---|
| rustc / cargo | 1.100.1 (20ddd0171 2026-11-25) | `rustup toolchain install 1.100.1 --profile minimal` |
| Lean 4 | 4.15.0, core only (no Mathlib) | GitHub release `leanprover/lean4` v4.15.0, `lean-4.15.0-linux.tar.zst` |
| elan | latest release binary | GitHub release `leanprover/elan`, `elan-x86_64-unknown-linux-gnu.tar.gz` |
| Kani | 0.68.0 (cargo plugin), CBMC 6.11.0 | `cargo install --locked kani-verifier && cargo kani setup` |
| Kani's Rust | nightly-2026-08-21 (rustc 1.100.0-nightly) | installed by `cargo kani setup` |

Machine: 4 vCPU Intel Xeon @ 2.30 GHz, Linux 6.18.44, cloud container.
HUN commit: `d34edef` (main after #83). The Kani runs used an earlier
commit (`effe43d`, see below); the mirror harnesses do not depend on the HUN
commit.

Two install notes. The usual `elan` installer script fetches from
`release.lean-lang.org`, which the container's proxy refused, so elan and
the Lean toolchain came from the GitHub release pages and the toolchain was
linked by hand (`elan toolchain link lean-4.15.0 <dir>`). The `.tar.zst`
was unpacked with Python's `zstandard` package because no `zstd` binary was
installed. Second, Kani 0.68.0 ships rustc 1.100.0-nightly while HUN's
`Cargo.toml` asks for `rust-version = "1.100.1"`. Kani was therefore run
on a scratch copy (`git archive HEAD` into `/tmp`) whose only change was
`rust-version = "1.100.0"` in the root `Cargo.toml`. That edit never
reached the repository.

## Reproduce

From the repository root:

```sh
# 1. Lean: check every proof (no output and exit 0 means all theorems hold)
cd research/formal-verification/prototype/lean
lean HunGuard.lean
grep -c sorry HunGuard.lean          # expect 0

# 2. Lean model vs the real runtime
lean --run HunGuard.lean vectors.txt
# expect: conformance: 2000 cases, 8938 rounds, 0 mismatches   (exit 0)

# 3. Regenerate the vectors from the real runtime (same file, same hash)
cd ../rust
cargo +1.100.1 run --release --bin gen_vectors -- 2000 > ../lean/vectors.txt
sha256sum ../lean/vectors.txt
# 17e4729037fb20c89592215a1ac6fa2a84b52530035f4527278e6da6351267a4

# 4. Rust mirror vs the real Session (arbitrary, non-grid f64 values)
cargo +1.100.1 test --release

# 5. Cost of the guard decision itself
cargo +1.100.1 run --release --bin guard_cost

# 6. Kani (needs the rust-version workaround above)
cargo kani --harness accepted_value_is_finite_and_in_limits
cargo kani --harness accepted_move_respects_cap_exactly_fails
cargo kani --harness reject_under_keep_leaves_motor
cargo kani --harness accepted_move_respects_cap_plus_eps          # timed out
cargo kani --harness real_interp_any_proposal_stays_in_limits      # timed out
```

If `lean` is a wrapper from elan, the `lean-toolchain` file makes it try to
download 4.15.0. Calling the linked binary directly avoids that.

## Results

All of these were run, and the raw outputs are in `results/`.

| Check | Result |
|---|---|
| `lean HunGuard.lean` | exit 0, no errors, 0 `sorry` |
| Lean conformance on 2000 runtime cases | 8,938 rounds, 0 mismatches (0.84 s); same result at `effe43d` and `d34edef` |
| Rust mirror vs `Session`, 400 random cases with arbitrary f64 | 1 test passed (0.18 to 0.22 s), on both commits |
| Kani `accepted_value_is_finite_and_in_limits` | VERIFICATION SUCCESSFUL, every f64 incl. NaN and infinities (0.78 s) |
| Kani `reject_under_keep_leaves_motor` | VERIFICATION SUCCESSFUL (0.56 s) |
| Kani `accepted_move_respects_cap_exactly_fails` | fails as expected: without the epsilon, `abs(x - anchor) <= cap` is false for some accepted f64 move |
| Kani `accepted_move_respects_cap_plus_eps` | no verdict: stopped by a 900 s timeout |
| Kani `real_interp_any_proposal_stays_in_limits` (whole interpreter) | no verdict: stopped by a 1500 s timeout, CBMC at about 6.5 GB resident and still in symbolic execution |
| Guard decision cost (mirror, 7 runs of 50M calls) | median 3.31 ns per call (min 3.23, max 3.35) |

### The theorems in `HunGuard.lean`

| Theorem | Says |
|---|---|
| `guard_accepts_only_in_limits` | If guard accepts, the value is finite (on the grid) and `lo ≤ x ≤ hi` |
| `reject_leaves_motor` | A reject leaves the motor unchanged when `hold: keep`, or when the joint has a ratelimit |
| `reject_hold_zero_writes_zero` | A reject under `hold: zero` on an uncapped joint sets the motor to 0 |
| `applySet_inLimits`, `round_inLimits`, `trace_inLimits` | Starting in limits, the motor stays in limits over any sequence of proposals, **if** `hold: keep`, or the joint is capped, or `0 ∈ [lo, hi]` |
| `hold_zero_can_leave_limits` | That side condition is needed: limits 20..80 (grid units), no cap, `hold: zero`, motor 50, proposal 500 → motor 0 |
| `roundInv_applySet`, `foldl_roundInv` | The round invariant (`abs(motor − anchor) ≤ travel ≤ cap`) survives one set, and any list of sets in one round |
| `round_no_ratchet` | For a capped joint that already has a value at round start, `abs(motor − anchor) ≤ travel ≤ cap` after any list of sets in that round (no ratchet). A never-commanded joint is outside it, as in the contract (N1) |

### Does a check catch a broken implementation?

Each test was deliberately broken once and then restored (the diff was
clean afterwards):

- Lean model: changing the rate test from `<` to `≤` gave 500 mismatches
  against the runtime vectors.
- Lean model: dropping `&& c.cap.isNone` from the hold-zero branch (the D39
  rule) made `roundInv_applySet` fail to prove.
- Rust mirror: setting the epsilon to `cap` made `mirror_vs_runtime` fail.

## The gap between model and runtime

The Lean proofs are about the Lean model. They say nothing about
`src/checker.rs` by themselves. What connects them here is testing:
the conformance replay and the mirror test show that model, mirror and
runtime agreed on every case tried. That is evidence, not proof. In
particular:

- Values: the Lean model uses multiples of 1/1024, where f64 arithmetic is
  exact. The mirror test covers arbitrary f64, but only by sampling.
- The epsilon: Rust accepts a move up to `cap + cap·1e-9 + 1e-12`. On the
  grid this equals `cap` for caps below about 976,000. Kani confirms that
  without the epsilon the exact cap is violated in f64.
- Left out of the model: units, the AI-origin and spent-episode checks
  (only a flag `originBad`), the one-set-per-round rule (D41), sensors and
  Missing, traps, deadlines, fuel, `min_period` (D67), several joints,
  the per-joint outcome report (D69), and the separate guard in the
  generated runtime of `src/codegen.rs` (S14).
- The mirror is a hand copy. If `checker.rs` changes, the mirror can go
  stale without anything failing until the vectors are regenerated.
