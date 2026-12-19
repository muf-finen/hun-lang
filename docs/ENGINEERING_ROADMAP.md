# HUN engineering roadmap after the 2026-12-19 audit

This is the execution plan for Phase 5 of the owner's mandate. It orders the work from `docs/PROJECT_AUDIT.md` (finding IDs A-01 to A-37) by safety impact. It does not replace `ROADMAP.md`, which keeps the product roadmap and the approved issue order; when Phase 5A is done, its results go into `ROADMAP.md` and this file records what was done.

## Status (2026-12-19)

Batch 1 (no change to what valid programs mean, plus D77) is merged into `main` on the owner's word, each PR green on CI first:

| PR | Steps | Findings closed |
|---|---|---|
| #104 | 5A-1 | A-05 |
| #105 | 5A-7 | A-25; A-01 now traps at `guard` instead of moving the motor (the gate hole stays open, 5A-6) |
| #101 | 5A-8 | A-09 |
| #102 | 5B-4 (part), 5B-7, 5B-8 (part) | A-13 (incomplete sessions are named), A-23, A-27 to A-31 |
| #103 | Q-2, Q-3, Q-7 | A-19, A-20, A-32 (except SHA pinning) |
| #100 | 5B-1, 5B-2 | A-11, A-12 (D77 approved by the owner) |

Batch 2 (changes to what programs mean, each with a DECISIONS entry the owner approved) is merged the same way:

| PR | Steps | Findings closed |
|---|---|---|
| #106 | 5A-2 | A-04, A-06, A-07 (D78) |
| #107 | 5A-3 | A-03 (D79) |
| #108 | 5A-4 | A-02 (D80) |
| #109 | 5A-5 | A-08 (D81); updates one frozen test in `tests/m5_diff.rs`, with the owner's yes |
| #110 | 5A-6 | A-01, A-10, A-14, A-26 (D82); updates one test in `tests/guard_runtime_unit.rs`, with the owner's yes |
| #111 | (found during batch 2) | `--fmt` dropped parentheses that change meaning |

Still open: 5B-3, 5B-5, 5B-6, Q-1, Q-4 to Q-6, Q-8, Q-9, A-15, A-16, A-17, and all of 5P and 5W. From D82: `present(<bare sensor>)` still reads the sensor in `think`, `main` and a `fn`, and a `let` may shadow a joint or sensor name (FE-12).

## Rules for every item

- One finding, one branch, one PR. Failing test first, raw first-run output saved, smallest fix, gate, docs updated in the same PR (AGENTS.md loop).
- A fix that makes a valid program invalid, or changes what a valid program does, needs a DECISIONS entry and the owner's yes before merge (invariant 8). Those items are marked **Decision**.
- Nothing is pushed, merged, tagged, released or deployed without the owner's yes. A merge to `main` that touches `docs/**` redeploys the website.
- Every claim on the website or README must point at a test or a command.

## Phase 5A: safety correctness (P0)

Do these before cutting 0.11.0. They are ordered so that each fix makes the next one easier to test.

| Step | Findings | Change | Decision needed | Test that proves it |
|---|---|---|---|---|
| 5A-1 | A-05 | A trap stops evaluation: `to_int` failure, i32 overflow and integer divide-by-zero return `Err`/`Missing` like fuel exhaustion already does, so no `guard`/`set` runs after a trap. Same in `codegen.rs`. | No (it only removes behaviour no valid program can rely on: commands after HOLD) | `hold: zero` + trapping `to_int` inside `guard`: motor equals the HOLD line, in interpreter, typed API and compiled binary |
| 5A-2 | A-04, A-06, A-07 | Mixing two different AI origins fails closed (reject) in `checker.rs:1651`, `codegen.rs:437` and the SetMotor origin write; a same-value re-set keeps the origin. | **Decision**: `a - b` of two AI joints becomes a reject. Programs that do this today run "ok" | three probes become rejects; add a `diff_fuzz.py` generator with two AI joints and an origin oracle |
| 5A-3 | A-03 | `!` either becomes a real `Not` node with a bool check, or a compile error. | **Decision**: recommend a real `Not` (authors expect it); any program using `!` today changes meaning, and none in the repo does | `!present(sense f)` takes the right branch; `!1.0rad` is a compile error |
| 5A-4 | A-02 | Duplicate `fn` names are a compile error. | **Decision**: programs with duplicate fns become invalid | duplicate-fn probe: compile error naming both lines |
| 5A-5 | A-08 | A second `reflex` is a compile error (or all reflexes run in declaration order). | **Decision**: recommend compile error now, since SPEC has no ordering rule for several reflexes | two-reflex probe: compile error |
| 5A-6 | A-01, A-10, A-14, A-26 | One scoped symbol table shared by HIR lowering and the effect walk: block scopes, one type per name per scope, a name bound only in a branch is not visible after it, bare sensor and proposal names are `Missing`, conditions must be bool. | **Decision**: each rule can reject programs that compile today. Bundle as one SPEC revision | every A-01/A-10/A-14/A-26 probe; plus a parity test that the AST checker and HIR agree on the whole corpus until the AST checker is deleted |
| 5A-7 | A-25 | Run-time unit check in `guard` as defence in depth (unit carried on `Val::F`). | No | wrong-unit value at run time traps, even if the gate missed it |
| 5A-8 | A-09 | ROS 2 client drops names not in `bridge.joints`/sensor map and refuses `\n`, `;`, `=` and `,` in names before writing a protocol line. Bridge refuses a line with more than one request. | No | injection probe (`ros_inject.py`) as a test in `integrations/ros2/tests` |

After 5A: release **0.11.0** with D72, D73, D75, D76 and the 5A decisions. That is the owner's call (tag and release).

## Phase 5B: robustness and honest docs (P1)

| Step | Findings | Change | Decision needed |
|---|---|---|---|
| 5B-1 | A-11 | Depth limit on `parse_unary` and on binary chains; cache child types in `lower_expr` so lowering is linear. | No |
| 5B-2 | A-12 | `catch_unwind` around `hun_session_open` and `hun_session_close`; `open` returns NULL instead of aborting. | No |
| 5B-3 | A-21 | Mark the pointer-taking `ffi` functions `unsafe extern "C"` (or make the module private and re-export only for C). | **Decision**: breaks Rust callers of `hun_interp::ffi::*` (the bridge tests); C callers are unaffected |
| 5B-4 | A-13 | Replay reports a session with no `close` record and a file that ends mid-session; docs say plainly that a hash chain cannot show lost tail records. | No |
| 5B-5 | A-15, A-16 | `rad/s` rate limits and infinite joint limits become compile errors. | **Decision**: both reject programs valid today (frozen tests use the `rad/s` spelling, so those tests need the owner's yes too) |
| 5B-6 | A-17 | Decide and document whether a trapping round's earlier sets stand; report `Commanded` or roll back accordingly. | **Decision** |
| 5B-7 | A-23, A-27, A-29, A-30 | `for` bounds checked against i32; C ABI rejects every non-finite spelling; fallback JSON has all keys; replay sleep bounded; CLI handles non-UTF-8 args and `-inf`. | No |
| 5B-8 | A-24, A-25, A-31, A-13 | Fix SAFETY_CONTRACT S1, S3, S19, N14; INTERFACES §7, §8, §9.2; SECURITY.md supported versions; `--fmt` escapes. Add every open 5A/5B item to KNOWN_ISSUES the day it is confirmed, not after the fix. | No |

## Phase 5Q: quality system (runs alongside 5A and 5B)

| Step | Findings | Change | Decision needed |
|---|---|---|---|
| Q-1 | A-18 | Fix `mutation_smoke.py` (copy the whole repo, stop counting a manifest error as a kill, portable cargo path, update stale patterns), or replace it with `cargo-mutants`. | `cargo-mutants` is a new dev tool: owner's yes |
| Q-2 | A-19 | CI runs `fuzz-smoke.py --grammar` with an oracle that checks outcome kinds, not only "no crash". | No |
| Q-3 | A-20 | Windows CI runs `gate_suites.py` (exact kind and exit code) and asserts the file counts; or runs `gate.cmd` itself. | No |
| Q-4 | A-22 | Add a second, independent oracle for the safety rules: a small reference model of `guard`, origin and hold written from SPEC (Python, std only) and compared on generated programs. Differential tests stay, but stop being described as proof of correctness. | No |
| Q-5 | A-33 | `cargo fmt` once in a dedicated PR (about 1,100 hunks, no logic change), then `cargo fmt --check` and `cargo clippy -D warnings` in the gate. | No, but it is a large diff: merge it when no other PR is open |
| Q-6 | A-35 | Coverage report in CI with `cargo-llvm-cov` (report only). | New dev tool: owner's yes |
| Q-7 | A-32 | Pin actions by SHA, add `permissions: contents: read` to `ci.yml`, narrow `release.yml` write access to the publish job, pin `mujoco` and `pillow`. | No |
| Q-8 | A-36 | Find the real MSRV (build on 1.82 and up in one CI job) and set `rust-version` to it. | No |
| Q-9 | A-37, A-34 | Make suite descriptions match the rule that rejects them; compare `stdout` or drop the stale field; make the overrun tests tolerant of fast machines. Suite files are frozen. | **Decision**: editing frozen files needs the owner |

## Phase 5P: GitHub presentation

| Step | Change | Who |
|---|---|---|
| P-1 | README rewritten for the safety-runtime positioning: what HUN is in one sentence, the trust boundary diagram, a 5-minute quick start (download, run `pick.hun`, see an AI value rejected), the typed API and C ABI examples, a status table with Implemented / Experimental / Planned / Not implemented, links to docs. Claims only with a linked test. Close or supersede PR #47. | Claude, PR |
| P-2 | Issue templates as GitHub issue forms (bug with version, OS, program and command; safety report that points to private reporting; feature request); PR template with the gate checklist. | Claude, PR |
| P-3 | SECURITY.md updated; private vulnerability reporting turned on. | Claude for the file; **owner** for the setting |
| P-4 | Description, topics (`ai-safety`, `ros2`, `robot-safety`, `safety-critical`, `c-abi`), social preview image. | **Owner** (repo settings; this environment cannot change them) |
| P-5 | Release notes from the CHANGELOG section in the release workflow, so the generic body never overwrites them. | Claude, PR; the next release is the owner's |
| P-6 | Close stale PR #47 and rebase or close #43. | **Owner's** yes for each |

No badges for coverage, downloads or benchmarks until a real source exists for each.

## Phase 5W: website

See `docs/DESIGN_SYSTEM.md` for tokens and components.

| Step | Change | Decision needed |
|---|---|---|
| W-1 | Move the site into `site/` (or keep `docs/` but stop publishing raw Markdown): Pages uploads only the built site. | **Decision**: changes the Pages source path; the public URL stays the same |
| W-2 | Small std-only Python generator (`scripts/site.py`) that renders the repo's Markdown (SPEC, AUTHOR_GUIDE, SAFETY_CONTRACT, INTERFACES, BENCHMARKS, KNOWN_ISSUES) into pages with the shared header, footer and tokens. Reason: hand-copied docs drift; one source keeps the site in step with the repo, and `check_docs.py` already checks the Markdown. | **Decision**: adds a build step to the Pages workflow (no new dependency) |
| W-3 | Pages: Home, Get started, Guides (author guide, ROS 2, C ABI, typed API), Reference (language spec, safety contract, interfaces), Evidence (benchmarks, guard comparison, fault injection, known issues), Status, Changelog. Shared navigation and footer on every page; sitemap, robots.txt, 404. | No |
| W-4 | Apply the violet design system to the site, README hero, social preview and diagrams in one pass so nothing is left on the old cyan. | **Decision**: the logo's accent colour changes |
| W-5 | Verify: link check, keyboard pass, contrast check, 360/768/1280 px screenshots, Lighthouse-style budget (no web fonts over 120 KB total, no JS needed to read any page). | `webapp-testing` skill install: owner's yes |
| W-6 | Deploy = merge to `main`. | **Owner's** yes |

Playground: not now. A browser playground needs the interpreter compiled to WebAssembly, which is a new build target and a new trust surface. It is worth a separate decision after 5A, when the language rules are stable.

## Phase 6 and 7: verification and final review

- Full gate on Linux, Windows CI and the weekly macOS arm64 job; every 5A probe as a passing regression test; mutation run on the guard and origin code.
- Independent review by a fresh reviewer session of the whole 5A diff against SPEC, with disagreements settled by a test.
- The four docs here are updated with what was fixed, the test that proves it, and what is still open.

## Order and size

| Order | Track | Size | Needs before start |
|---|---|---|---|
| 1 | 5A-1, 5A-7, 5A-8, 5B-1, 5B-2, 5B-7, Q-2, Q-3, Q-7 | small, no decisions | owner's yes to push branches and open PRs |
| 2 | 5A-2 to 5A-6 | medium to large, one SPEC revision | owner's decisions listed above |
| 3 | 5B-8, P-1, P-2, P-3 | medium, docs | after order 2, so docs describe the fixed rules |
| 4 | 0.11.0 release | small | owner tags and releases |
| 5 | Q-1, Q-4, Q-5, Q-6, Q-8 | medium | owner's yes on new dev tools |
| 6 | W-1 to W-6 | large | owner's decisions on W-1, W-2, W-4 |
