# HUN long-term plan

Rules live in AGENTS.md. This file holds the order of work. Do a phase only after the previous phase's exit criteria are met, unless the owner says otherwise.

## Orientation (first session only, before any code change)
1. Read: README, SPEC.md (canonical), DECISIONS, BUGS_AND_RISKS, KNOWN_ISSUES, ERRATA, TECHNICAL_AUDIT, SECURITY_AND_SAFETY_AUDIT, ARCHITECTURE_REVIEW, TODO, DEVELOPMENT_ROADMAP, then src/.
2. Run the full gate and record the baseline in RESULTS.md.
3. Consolidate specs: choose one canonical SPEC.md, move SPEC-v0.md / v0.1 / v0.2 to docs/archive/ (keep the content). [Done B76: moved to docs/archive/, SPEC.md canonical.]
4. Check each outside observation below against the real SPEC and source. Mark each CONFIRMED / REFUTED / PARTIAL with evidence in BUGS_AND_RISKS.md. These came from a README-only review, so none is assumed true.
   - a. guard() seems to check finite + range + unit. Are there rate / jerk / velocity / torque limits? Can a value jump across the whole limit range in one step?
   - b. How are `deadline` values enforced: runtime trap, static analysis, or only declared? Does an overrun trigger HOLD?
   - c. Is there any workspace / keep-out zone or human-proximity concept?
   - d. Can an embedding host (Rust lib, C ABI include/hun.h) reach a motor without guard()?
   - e. Who wrote the 20+10 safety tests (twice)? Were they written by the same author or agent that designed the checker? How many distinct failure classes do they cover?
   - f. Is a NaN / inf / -0.0 / denormal / overflow path to `set` possible through unit arithmetic, division or conversion?
5. Turn the verified findings into a prioritized list in DEVELOPMENT_ROADMAP.md, then start Phase A.

## Phase A: close verified safety gaps
- Rate-of-change (velocity / jerk) limits per joint, checked in guard, HOLD on violation.
- Explicit, testable deadline handling (overrun -> trap -> HOLD). State honestly that an interpreter is not hard real-time.
- Workspace / keep-out limits if they fit the unit system.
- Numeric edge cases: NaN, inf, overflow, division by zero, sensor period zero, unit conversion.
- Exit: every gap has a failing test first, a fix, and a recorded result.

## Phase B: stronger evidence
- Property-based tests asserting the invariants on random programs (ask before adding a dependency).
- Turn fuzz-smoke.py into a grammar-aware + mutation fuzzer; keep every crash as a regression file.
- Mutation testing of the checker: deliberately break a check, confirm a test fails.
- Independent adversarial suite in adversarial/, written by the red-team role (see docs/agents/ROLES.md). Save the raw first-run result in adversarial/RAW_RUNS.md before any fix. Report the real pass rate even if it is low.
- Exit: numbers in RESULTS.md with commands to reproduce.

## Phase C: host boundary and integration
- Specify a motor-driver interface where guard() is enforced inside the runtime, not by the host. Add tests where a hostile host tries to go around it.
- Document the hardware watchdog / external e-stop contract.
- MuJoCo: keep the weld grasp disclosed; make friction-only grasp the default once it is reliable over N seeded runs; report the success rate with seeds.
- Exit: a SPEC section on the trust boundary and passing host-bypass tests.

## Phase D: language and tooling
- Better errors with line/column and a fix hint; a formatter; a --check mode.
- More physics units and joint types without breaking v0 programs.
- Codegen without LLVM (direct x86-64 or Cranelift) only after an ADR in DECISIONS.md and owner approval. Semantics must match the interpreter (differential tests on all examples and the fuzz corpus).
- C interop through the same guard path.
- Exit: differential tests green.

## Phase E: project health
- Real releases (v0.1.0 onward) with SHA-256 files; CI gates match the README claims.
- Short, non-contradictory docs: one SPEC, one RESULTS, one KNOWN_ISSUES.
- A CHANGELOG entry for every user-visible change.

## Metrics to track in RESULTS.md (date + commit + command each time)
| Metric | Why |
|---|---|
| dangerous suites rejected / total (author suites) | regression guard |
| adversarial suite rejected / total (independent) | the honest number |
| mutation score of the checker | do the tests really bite |
| fuzz executions without panic or unguarded motor write | robustness |
| MuJoCo pick success over N seeded runs, weld vs friction | demo honesty |
