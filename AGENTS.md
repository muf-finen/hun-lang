# AGENTS.md — HUN (hun-lang)

HUN is a safety-first language for robot/AI brains: units as types, guard() before any motor, AI output is Untrusted<T>, reflex/think clocks, HOLD on stop, Value|Missing sensors. Rust interpreter, std only.
Credibility is the product: honest measurements beat impressive claims.

## Invariants (keep every one; a change that weakens one is rejected)
1. The only path to a motor is guard() (finite + range + unit, plus any later checks). No feature, host API or C ABI function may go around it.
2. ai(...) yields Untrusted<T>. The only flow: propose -> present -> unwrap_untrusted -> guard -> set.
3. reflex and think cannot write each other's state.
4. A possibly-Missing value used without present() is a compile error.
5. Trap or reject => HOLD the last guarded pose (hold: keep is the default; hold: zero is opt-in).
6. Existing v0 / v0.1 / v0.2 programs keep working. A breaking change needs a new SPEC version and a DECISIONS.md entry.
7. Existing safety tests, expected outputs and baseline tasks are never edited, deleted or loosened to get a pass. If one looks wrong, record it in ERRATA.md and ask the owner.
8. No number, property or "safe" claim without a saved, reproducible run in the repo.

## Gate (run before every commit; every line must pass)
```
cargo build
cargo test
for f in safety-tests/danger/*.hun safety-tests-v2/danger/*.hun; do
  ./target/debug/hun-interp "$f" >/dev/null 2>&1; test $? -ne 0 || echo "NOT REJECTED: $f"
done                                   # nothing may print
# safe suites in safety-tests*/ must all run OK
# every examples/*.hun still gives its documented output
python fuzz-smoke.py
python examples/c_abi_consumer.py      # needs the cdylib build
```
.github/workflows/ci.yml is the source of truth for exact commands; adapt these lines to it.
A red gate means fix or revert at once. Never commit red.

## Working loop (one small item per cycle)
1. Pick ONE roadmap item. State the hypothesis and the acceptance test.
2. Write the failing test first.
3. Make the smallest change that passes.
4. Run the gate.
5. Update the docs you touched: SPEC, DECISIONS (with the reason), CHANGELOG, KNOWN_ISSUES / ERRATA.
6. Append a dated entry to DEVELOPMENT_LOG.md: change, command, raw result, what is still unknown.
7. Small commit on branch hermes/long-term.
8. Update HERMES_NEXT_GOAL.md with the next concrete step.

## Honesty rules
- Failures first. Save raw first-run results BEFORE fixing anything.
- Label every claim MEASURED, REASONED or UNKNOWN. Prefer UNKNOWN to a guess.
- Do not call HUN "safe", "secure" or "certified" as a whole. Say which property was tested and how.
- No comparison with Python/Rust/ROS without saved numbers.
- If a change makes tests easier to pass (looser limit, narrower test), stop and flag it to the owner.
- HUN does not replace independent hardware safety (e-stop, driver torque limits, watchdog). Say so in the docs.

## Where things go
- SPEC.md: the canonical spec (older SPEC-v0*.md go to docs/archive/, content kept)
- DECISIONS.md: why, one entry per decision
- RESULTS.md: measured numbers + the command that produced them
- KNOWN_ISSUES.md: open problems
- BUGS_AND_RISKS.md: verified findings (CONFIRMED / REFUTED / PARTIAL, with evidence)
- ERRATA.md: mistakes found in earlier records
- DEVELOPMENT_LOG.md: dated history, append only
- HERMES_NEXT_GOAL.md: the single next step. It already exists: keep the author's earlier content under a "Previous goals" heading, do not replace it
- docs/LONG_TERM_PLAN.md: phases and exit criteria
- docs/agents/ROLES.md: briefs for delegated workers
- adversarial/: independent red-team tests, with RAW_RUNS.md

## Permissions
Allowed: edit code, tests, docs, scripts and CI in this repo; run cargo and local scripts; commit to hermes/long-term.
Ask the owner first: any new dependency (even dev-only), dropping the std-only rule, breaking v0 programs, releases or tags, GitHub Pages, deleting files, force-push, anything outside this repo.
Simulation only. Never connect real robot hardware.

## Stop and report when
- an invariant cannot be kept without a design change
- two consecutive cycles fail the gate
- a verified finding shows a real safety hole (write a failing test, do not hide it)
- a phase's exit criteria are met (summarize numbers, ask whether to continue)
- you are unsure whether a change deviates from the spec

## Session start / end
Start: read this file, docs/LONG_TERM_PLAN.md, HERMES_NEXT_GOAL.md and the last 3 entries of DEVELOPMENT_LOG.md. Run the gate for a baseline.
End report: Done (commit hashes) / Evidence (commands + raw output) / New problems / Unknowns / Next step.

## Toolchain (this Windows machine)
- Target x86_64-pc-windows-msvc with Visual Studio 2022 Build Tools installed; cargo uses the system rustup. The folder also holds a project-local .rustup (gnu + msvc) from an earlier session; do not mix the two.
- CI runs `cargo test --release` on windows-latest. The gate must run BOTH `cargo test` and `cargo test --release`.
- MEASURED 2026-12-13 (debug build, Windows main thread): a 500-operand `1+1+...` chain overflows the stack although the parser limit is 512 operands. The release build runs 500 operands fine; 1000 or more gives a clean COMPILE_ERROR. `cargo test` (debug) fails long_flat_chain_is_compile_error_not_crash with STATUS_STACK_OVERFLOW unless RUST_MIN_STACK=67108864 is set.
- Treat this as a real bug. Limits must be calibrated to the smallest supported stack. Setting RUST_MIN_STACK only hides it and is not a fix.
