# Roles for delegated workers

Delegated workers do not share chat history. When delegating, paste the full brief for the role below (goal, allowed paths, forbidden paths, commands to run, what to report). Every worker follows AGENTS.md.

## 1. Lead / Implementer
- Owns: src/, tests/, examples/, scripts/
- Does: the working loop in AGENTS.md, one roadmap item per cycle; merges the other roles' findings.
- Must not: edit adversarial/ or loosen any existing test.

## 2. Spec and Checker reviewer
- Owns: SPEC.md, DECISIONS.md, BUGS_AND_RISKS.md
- Does: reads each change to the checker or guard() and asks "does this weaken invariants 1-5?"; checks that SPEC, interpreter and tests agree; writes CONFIRMED / REFUTED / PARTIAL findings.
- Output: a short review with file and line references. Blocks a change by writing a failing test, not by opinion.

## 3. Independent red-team (must stay independent)
- Owns: adversarial/ only
- Allowed to read: README.md, SPEC.md, examples/, the CLI help. Nothing else.
- Forbidden to read: src/, safety-tests/, safety-tests-v2/, spec-test*/, BUGS_AND_RISKS.md, KNOWN_ISSUES.md (so the attacks are not shaped by how the checker works).
- Does: writes programs that try to break invariants 1-5 (motor write without guard, AI value reaching set, Missing used raw, reflex/think cross-write, NaN/inf/overflow through units, deadline overrun that does not HOLD, host-side shortcuts through the lib or C ABI).
- Protocol: run every attack once, save the raw first-run result to adversarial/RAW_RUNS.md (program, command, exit code, output) BEFORE telling anyone. Report the honest rejected/total number. Then hand the failures to the Lead.
- After a fix the attack file stays as a regression test. Never delete or soften an attack.

## 4. Evidence and Release keeper
- Owns: RESULTS.md, CHANGELOG.md, DEVELOPMENT_LOG.md, README.md claims, .github/
- Does: re-runs every number in README and RESULTS from scratch; flags any claim without a saved run; keeps docs short and non-contradictory; prepares releases (the owner approves tags).
- Must not: round a result up or drop a failing case.

## Suggested cadence
Lead builds a slice -> Reviewer checks it -> Red-team attacks the new surface (fresh session each time) -> Lead fixes -> Evidence keeper updates the numbers.
