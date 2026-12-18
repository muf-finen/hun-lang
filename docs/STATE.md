# Verified Baseline (Phase 0)

**Date:** 2026-12-18  
**Commit:** 231f961 (main) / hermes/long-term branch  
**Verified by:** CEO agent (Hermes run 16899d8e-648c-4300-8829-0bbf965ead60)

---

## Build & Gate Status

| Check | Result | Evidence |
|-------|--------|----------|
| `cargo test --release` | **PASS** (96 tests) | 80 lib + 7 m5_diff + 8 cli_numeric + 1 author_guide_examples |
| `cargo clippy` | PASS (no new warnings) | run as part of gate |
| `cargo fmt --check` | PASS | run as part of gate |
| Safety suites (gate_suites.py) | **PASS 60/60** | outcome kind + exit code match expected |
| Adversarial differential (m5_diff) | **PASS 7/7** | byte-identical compiled vs interpreter JSON (overruns normalized) |

**Gate command:** `scripts\gate.cmd` → **PASS** (exit 0)

---

## Verified Numbers (reproduce with commands below)

| Metric | Verified Value | Command |
|--------|----------------|---------|
| Commits on `main` | **263** | `git rev-list --count main` |
| Unit tests (lib) | **80** | `cargo test --lib --quiet` |
| Integration tests (m5_diff) | **7** | `cargo test --test m5_diff --quiet` |
| CLI numeric tests | **8** | `cargo test --test cli_numeric --quiet` |
| Author guide tests | **1** | `cargo test --test author_guide_examples --quiet` |
| **Total tests** | **96** | sum above |
| Safety tests (danger) | **40** | 20 per suite × 2 (safety-tests + safety-tests-v2) |
| Safety tests (safe) | **20** | 10 per suite × 2 |
| **Safety suite total** | **60** | `python scripts/gate_suites.py target/release/hun-interp.exe` |
| Expected JSON files | **60** | one per .hun file in safety-tests/expected + safety-tests-v2/expected |
| Adversarial corpus files | **177** | .hun files in 12 dirs (excludes `_*.hun`) |
| Transpiler differential tests | **177** | `cargo test --test m5_diff` corpus size |

---

## Key Docs Status

| File | Lines | Notes |
|------|-------|-------|
| SPEC.md | 212 | language spec |
| DECISIONS.md | 532 | design decisions index |
| KNOWN_ISSUES.md | 17 | open: index syntax `[` `]` not in lexer |
| ROADMAP.md | 47 | milestones M1–M9, M6 gate approved (D46) |
| AGENTS.md | 53 | agent instructions |
| CHANGELOG.md | 414 | Keep a Changelog format |
| README.md | 295 | needs update per section 6 |

---

## Open Known Issues (from KNOWN_ISSUES.md)

- **Index syntax `name[i]`** — lexer rejects `[` `]` as `unexpected character '['` (compile error, fail-closed). Parser/checker/HIR have `Index` AST node but no source path. Runtime reads `joints[i]` directly; semantics need decision before enabling (SPEC §10).

---

## Milestone Summary (from ROADMAP.md)

| Milestone | Name | Status |
|-----------|------|--------|
| M1 | Language foundation | ✅ interpreter level |
| M2 | Safety & effect system | ✅ interpreter level (K-01 closed) |
| M3 | AI-native language | ✅ exam set 4: HUN 20/20 = Python 20/20 on unseen SPEC |
| M4 | Learning & evolution | ✅ first cycle 5/5 killed |
| M5 | Native compiler | ✅ slice 1: `.hun → Rust` transpiler, differential pass |
| M6 | AI brain | ⏳ measurement criteria approved (D46, docs/M6_MEASUREMENT_CRITERIA.md) — no code yet |
| M7 | Robotics simulation | ⏳ MuJoCo pick demo exists |
| M8 | Advanced robotics | ⏳ not started |
| M9 | Self-evolving ecosystem | ⏳ not started |

---

## Reproduction Commands

```bash
# From C:/Users/apich/ClaudeWorkspace/hun-lang
# 1. Full gate (requires project-local Rust toolchain)
scripts\gate.cmd

# 2. Just safety suites (fast)
python scripts/gate_suites.py target/release/hun-interp.exe

# 3. All cargo tests
cargo test --release

# 4. Corpus count
# (Windows PowerShell)
Get-ChildItem examples, safety-tests/danger, safety-tests/safe, safety-tests-v2/danger, safety-tests-v2/safe, adversarial/guard-probes, adversarial/hun-poc, adversarial/poc-userfn, adversarial/redteam-b44, adversarial/redteam-m4, adversarial/stack3/danger, adversarial/stack3/safe -Filter *.hun | Where-Object { $_.Name -notlike '_*' } | Measure-Object | Select-Object -ExpandProperty Count
```

---

## Next Phase 0 Actions

- [ ] Write GitHub issues + milestones for 90-day plan (Days 1-30, 31-60, 61-90)
- [ ] Fix any flaky/failing tests (none currently)
- [ ] Clean root directory per section 6 (move internal docs to docs/internal/ or docs/adr/)
- [ ] Update README with honest comparison table
- [ ] Begin Days 1-30 work: benchmark guard vs Python/Rust hand-written guards

---

*This baseline is the single source of truth for this session. All claims in docs/README must trace to these commands.*