# Engineering roadmap (audit-derived)

This is a working plan from the 2026-12-19 audit. **`ROADMAP.md` stays the only official work order**; items here become real only when they are added there. Checkbox = verified done.

## Done
- [x] Discovery: repo state, history, websites, CI, baseline test run (`PROJECT_AUDIT.md`)

## Next, ordered by risk and by independence from frozen files
1. [ ] F-02: mark the C ABI functions `unsafe extern "C"`, add null-pointer tests. Failing test first. Header must stay byte-identical (`tests/c_header.rs`).
2. [ ] Run the full `scripts/gate.sh` here and save the raw output to `_internal/` (git-ignored).
3. [ ] Add a non-blocking CI job for `cargo clippy` (deny list as of today) and `cargo fmt --check` on non-frozen files only; promote to blocking once clean.
4. [ ] SPEC conformance table: each numbered SPEC rule linked to one accepting and one rejecting program (F-04).
5. [ ] Site check in CI: link check, HTML validity, a Playwright screenshot at three widths, contrast check (F-07). Starts as a report.
6. [ ] Getting-started page that a new user can follow in 10 minutes on Linux, with its commands run in CI (ROADMAP item 17, row 6).
7. [ ] README first screen review (see `DESIGN_SYSTEM.md`, only after the design decision).

## Needs the owner first
- MSRV policy (F-01); reformat of frozen tests (F-03); where audits live (F-06); violet versus the current palette; skills and Advisor config; push/merge.

## Rules this plan keeps
Failing test first, raw results saved before fixing, no frozen test edited, no weakening of an invariant in AGENTS.md, no unmeasured claim in public docs.
