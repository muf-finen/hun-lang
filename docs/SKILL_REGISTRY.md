# Skill registry

Status 2026-12-19. **Nothing was installed in this session.** Two reasons, both for the owner to settle:
1. `AGENTS.md` says "Never: editing your own config, skills or memory", which conflicts with the task's install step.
2. I did not research third-party skills (no source, maintainer or maintenance review has been done), so I have no evidence to select any. Choosing by name alone would repeat what the task warns against.

## Already available in this session (listed by the harness; sources not reviewed)
| Skill | Likely use for HUN | Overlap notes |
|---|---|---|
| `superpowers:test-driven-development`, `systematic-debugging`, `verification-before-completion`, `requesting-code-review` | matches AGENTS.md loop (failing test first, evidence before claims) | overlaps with `mattpocock-skills:tdd` and `diagnosing-bugs`; use one set |
| `mattpocock-skills:tdd`, `diagnosing-bugs`, `code-review`, `codebase-design`, `domain-modeling` | same as above; `domain-modeling` fits DECISIONS.md | duplicate of superpowers set |
| `code-review`, `security-review`, `simplify` (built in) | review passes on diffs | none |
| `frontend-design:frontend-design` | site work, after the design decision | none |
| `humanizer:humanizer` | prose pass on README text | none |
| `anthropic-skills:*` (docx, pdf, xlsx, ...) | not relevant to HUN | skip |

## Advisor model
No `/Advisor` command or Opus setting is visible to me, and this session runs Sonnet 5.5. I cannot verify or configure an Advisor-on-Opus setup from here, so it is **unconfigured and unverified**. Architecture reviews should wait for you to confirm it, rather than falling back to Sonnet silently.

## Candidates to research (no claims yet)
Rust and compiler review, fuzzing/property testing, accessibility auditing, GitHub Actions hardening, link checking. For each: original repo and maintainer, last commit date, full read of its instructions, conflict check against the table above. Status for all: not researched.
