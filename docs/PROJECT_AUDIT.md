# HUN project audit

Started 2026-12-19, on branch `claude/zealous-hypatia-5w1ftc` from `main` at `3cb213e` (v0.10.0).
Status: **Phase 1 (discovery) done, Phase 3 (audit) in progress.** Nothing here claims HUN is production-ready, fast or secure.
Finding classes: Confirmed defect, Confirmed improvement, Potential risk, Unverified assumption, Missing evidence.

## What HUN is today (from the repo)
- Rust interpreter, std only, 10,919 lines in `src/` (`wc -l src/*.rs`): lexer 195, parser 733, checker 1785, hir 1961, codegen 885 (`.hun` to Rust), safety (typed host API) 629, ffi (C ABI) 471, lib (runtime) 3908, main (CLI) 352.
- Version 0.10.0, dual `MIT OR Apache-2.0` from this release (D66). Alpha, simulation only.
- One website: `docs/index.html` (single page, no build step), deployed by `.github/workflows/pages.yml` to https://muf-finen.github.io/hun-lang/ (repo `homepage` setting matches). No other site, demo host or frontend was found in the repo, README links or workflows. GitHub Discussions are enabled.
- Open work order lives in `ROADMAP.md`; open gaps in `KNOWN_ISSUES.md`. Both are detailed and self-critical; this audit does not restate them.

## Baseline evidence (commands run in this session)
| Check | Command | Result |
|---|---|---|
| Unit and integration tests | `cargo test --release --ignore-rust-version` | every binary shown passed (19 result lines, 0 failed; output was cut at 40 lines, so doc-tests and later binaries are NOT confirmed) |
| Docs vs code consistency | `python3 scripts/check_docs.py` | PASS (version 0.10.0) |
| Formatting | `cargo fmt --check` | **fails**: 1100 diff hunks across `src/`, `tests/`, `examples/`, `benches/` |
| Lints | `cargo clippy --release --ignore-rust-version --all-targets` | **10 deny-level errors** plus warnings (see F-02) |
| Full gate (`scripts/gate.sh`) | not yet run here | UNKNOWN in this container |

## Findings
| ID | Class | Finding | Evidence | Proposed action |
|---|---|---|---|---|
| F-01 | Confirmed improvement | `Cargo.toml` pins `rust-version = "1.100.1"`. A stock stable 1.97.0 toolchain refuses to build (`error: rustc 1.97.0 is not supported`) unless `--ignore-rust-version` is passed. The pin matches the release toolchain (D51-era workflows), so it may be deliberate, but it also blocks any contributor on an older toolchain, and nothing in README or CONTRIBUTING says so. | `cargo test --release` (fails), same with `--ignore-rust-version` (passes) | Owner decision: lower the MSRV to what the code needs (measure it), or document 1.100.1 as the floor in README and CONTRIBUTING. |
| F-02 | Potential risk | `src/ffi.rs` exports `pub extern "C" fn` taking raw pointers (`hun_run_json`, `hun_free_string`, `hun_session_open`, `hun_session_step`, `hun_exit_code_for_outcome`) that dereference them without being `unsafe fn`. Clippy denies this (`not_unsafe_ptr_arg_deref`). From C it does not matter; from Rust code linking the rlib, safe code could pass a dangling pointer. Null is checked for the optional arguments; whether every pointer is null-checked on every path is UNVERIFIED. | `cargo clippy --release --ignore-rust-version --lib` | Mark them `pub unsafe extern "C" fn` (ABI unchanged), add a null-pointer test per entry point. Touches `tests/c_header.rs` expectations only if the header changes; it should not. |
| F-03 | Confirmed improvement | `rustfmt` has never been applied and CI does not run it or clippy. 1100 hunks; a reformat would also rewrite frozen test files. | `cargo fmt --check` | Needs owner approval because AGENTS.md freezes existing tests. Option: add `rustfmt.toml` and a non-blocking CI job first. |
| F-04 | Missing evidence | The parser and checker are tested against the repo's own examples and a 110-program adversarial corpus with expected outcomes (`tests/adversarial_expected.rs`), plus `scripts/diff_fuzz.py` (interpreter vs compiled output) and `property_smoke.py`. There is no independent reference implementation of SPEC, so these show self-consistency, not conformance. | files named | Say so in SAFETY_CONTRACT; a spec-derived conformance table (each SPEC rule number mapped to one accept and one reject program) would be the next evidence step. |
| F-05 | Missing evidence | Performance claims: `docs/BENCHMARKS.md` and `docs/GUARD_COMPARISON.md` exist and label their own limits. Not re-run here. | | Re-run `cargo bench --bench hun_bench` on a quiet machine before quoting any number. |
| F-06 | Confirmed improvement | `docs/` is the Pages artifact root, so every Markdown file placed there is published at the site root. AGENTS.md says audits and session notes go to `_internal/`. This file and its three siblings were placed in `docs/` because the task named those paths. | `.github/workflows/pages.yml` (`path: docs`) | Owner decides: keep public, or move to `_internal/`. |
| F-07 | Unverified assumption | The site claims accessible contrast and responsive layout. It has a skip link, `:focus-visible`, reduced-motion handling and an `aria-label`ed nav, which is good. Contrast ratios and mobile rendering were not measured yet. | `docs/index.html` | Measure with Playwright screenshots at 375/768/1280 and an axe or manual contrast check. |
| F-08 | Confirmed improvement | `KNOWN_ISSUES.md` lists hosts that skip the NaN-as-Missing rule (`run_source`/`Session` in Rust). This is documented and pinned by frozen tests, so it is not a defect, but it is the largest open safety surface in the typed-versus-untyped host split. | `KNOWN_ISSUES.md` | Already tracked (D76); no new action. |

## Not yet audited
Lexer, parser and checker line-by-line review; runtime semantics against SPEC sections; `codegen.rs` against the interpreter beyond the existing diff fuzz; CI workflows other than names; `scripts/`; dependency audit (the crate has no dependencies, `Cargo.lock` has only the root package); security review of the ROS 2 bridge and installers. Each needs its own pass; none is claimed.

## Decisions pending with the owner
1. Design direction: the request names electric violet; the live site uses a semantic palette (cyan = guard, amber = AI, red = reject). See `DESIGN_SYSTEM.md`.
2. Installing skills and setting an Advisor model: AGENTS.md says "Never: editing your own config, skills or memory". See `SKILL_REGISTRY.md`.
3. F-01, F-03 and F-06 above.
4. Push and merge: the task says not to push without authorization.
