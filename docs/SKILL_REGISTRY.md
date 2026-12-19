# Skill registry for HUN engineering work

Updated 2026-12-19. This file lists the Claude Code skills used to work on HUN, where each one comes from, and which ones are recommended but not installed. Skills shape how an agent works; they add no code to HUN and no dependency to the crate.

## How the list was built

1. I read the plugin manifest of the session (`~/.claude/plugins/synced/.../manifest.json`) and each plugin's `plugin.json` for name, version, author and repository.
2. I searched every installed skill folder for commands that fetch or delete (`curl`, `wget`, `rm -rf`, `sudo`, `npx`, `pip install`). The hits are documentation or optional helper scripts (for example the brainstorming skill's local preview server); none runs on load.
3. The only hook is Superpowers' `SessionStart` hook, which prints its own introduction text. It runs no network command.
4. For overlapping skills I picked one owner per job (table in section 3) so two skills never give conflicting instructions for the same step.
5. Nothing was installed or downloaded for this audit. New skills in section 4 are recommendations for the owner to approve.

## 1. Installed and in use

| Skill or plugin | Source and maintainer | Version | Purpose for HUN | Why kept | Status |
|---|---|---|---|---|---|
| superpowers | github.com/obra/superpowers, Jesse Vincent, MIT, verified publisher in Anthropic's plugin directory | 7.1.0 (updated 2026-12-12) | process: `verification-before-completion`, `systematic-debugging`, `test-driven-development`, `writing-plans`, `requesting-code-review`, `using-git-worktrees`, `dispatching-parallel-agents` | the evidence rules in AGENTS.md (failing test first, no claim without a command) match its core skills | installed, used in this audit |
| mattpocock-skills | github.com/mattpocock/skills, Matt Pocock, MIT | 1.2.3 | `codebase-design` and `improve-codebase-architecture` (deep modules, seams), `domain-modeling` (ADRs and glossary), `diagnosing-bugs`, `pr` | the architecture vocabulary fits the root-cause work in PROJECT_AUDIT §4 | installed |
| humanizer | github.com/blader/humanizer, MIT | 3.1.0 | removes AI writing tells from English docs | owner asked for it on all English prose | installed, used on these four docs |
| frontend-design | Anthropic | 1.1.1 | visual direction for the website and design system | official; used for DESIGN_SYSTEM.md | installed, used |
| skill-creator | Anthropic | 0001 | write or test a HUN-specific skill later (section 5) | official | installed, not needed yet |
| code-review, security-review, simplify | built into Claude Code (Anthropic) | n/a | review of a diff for bugs, security, and cleanups | built in, no install | available |
| GitHub MCP server | Anthropic plugin directory, verified | 0001 | repository API | not used: `gh api` (REST) covers HUN's needs in this environment | installed, idle |
| dataviz | Anthropic | n/a | charts for benchmark pages | will be used for BENCHMARKS and GUARD_COMPARISON charts on the site | available |

## 2. Considered and not used

| Skill | Reason |
|---|---|
| `mattpocock-skills:setup-pre-commit` | Husky and lint-staged are Node tools; HUN is Rust with no Node toolchain. A Rust gate (fmt, clippy) belongs in `scripts/gate.sh` and CI instead. |
| `mattpocock-skills:setup-ts-deep-modules`, `migrate-to-shoehorn`, `scaffold-exercises` | TypeScript or course tooling; not relevant. |
| `mattpocock-skills:git-guardrails-claude-code` | Changes the agent's own settings, which AGENTS.md says an agent must not edit. The owner can install it on their machine if wanted. |
| `superpowers:brainstorming` preview server | Opens a local web server; not needed for a static site plan. |

## 3. Overlaps and the owner of each job

| Job | Owner skill | Also covers it (not used for this job) | Why |
|---|---|---|---|
| Test-first work | `superpowers:test-driven-development` | `mattpocock-skills:tdd` | one process across the repo; Superpowers' version matches AGENTS.md "write the failing test first, save raw first-run results" |
| Debugging | `superpowers:systematic-debugging` | `mattpocock-skills:diagnosing-bugs` | same; the second is fine for performance regressions (A-11 quadratic lowering) |
| Code review of a diff | built-in `code-review` | `mattpocock-skills:code-review`, `superpowers:requesting-code-review` | the built-in one runs reviewers in parallel; the Superpowers one is used only to decide when to ask |
| Architecture | `mattpocock-skills:improve-codebase-architecture` | `superpowers:writing-plans` | one finds the seams, the other writes the step plan; they run in sequence, not in competition |
| Planning an idea | `superpowers:brainstorming` | `mattpocock-skills:grilling` | brainstorming for new features, grilling only when the owner asks to be questioned |

## 4. Recommended, not installed (owner decision)

| Candidate | Source | Value for HUN | Risk and cost | Recommendation |
|---|---|---|---|---|
| `webapp-testing` | github.com/anthropics/skills (official Anthropic skills repo) | drives a real browser (Playwright) to check routes, responsive layouts, keyboard navigation and screenshots during the website redesign (mandate Phase 6) | needs Python Playwright and a Chromium download (about 150 MB) on the machine that runs it; the skill itself is plain instructions | **Install** before the website work, on your yes |
| Third-party "Rust code review" or "Rust expert" skills (many listings on skill marketplaces, for example skillsmp.com, smithery.ai, claudemarketplaces.com) | individual authors, unvetted | mostly restate Rust guidelines that `cargo clippy` already enforces mechanically | unknown maintainers, overlap with built-in `code-review`, no evidence of quality | **Do not install.** Add `cargo clippy` and `cargo fmt` to the gate instead (ENGINEERING_ROADMAP Q-track) |
| Compiler, parser or type-system skills | none found from a reputable source | | | None worth adding. The front-end work is better guided by SPEC.md, the audit root causes and tests |

## 5. Engineering tools worth more than more skills

Each of these is a CI-only dev tool and none changes the std-only crate. AGENTS.md still asks the owner before adding anything new.

| Tool | Gap it closes | Notes |
|---|---|---|
| `cargo-llvm-cov` | A-35: no coverage measured | CI-only; report, no threshold at first |
| `cargo-mutants` | A-18: the in-repo mutation scripts are broken | replaces `mutation_smoke.py`; run weekly, not per PR |
| `cargo-fuzz` (libFuzzer) | A-11, A-19: the fuzz smoke never reaches the runtime | needs nightly Rust in one CI job |
| `lychee` | broken links on the website and in Markdown | runs on the built site |
| `pa11y` or `axe-core` CLI | accessibility checks on the website | Node in CI only, or through the `webapp-testing` skill |

A HUN-specific skill (written with `skill-creator`) that encodes the eight invariants, the gate, the evidence rules and the "propose two AI joints" regression pattern would help every future agent session more than any third-party skill. I suggest writing it after Phase 5A, so it records the fixed rules rather than today's gaps.

## Sources checked

- Plugin manifests on this machine, 2026-12-19.
- Search results for "anthropics/skills webapp-testing" and "Claude Code skill Rust clippy review", 2026-12-19 (listings on tessl.io, mcpservers.org, skillsmp.com, smithery.ai, claudemarketplaces.com). I read listings only and installed nothing.
