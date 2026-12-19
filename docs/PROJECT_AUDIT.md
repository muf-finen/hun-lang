# HUN project audit, 2026-12-19

Scope: the whole repository at `main` 629a6f4 (after PRs #85, #94 and #98), plus the public website and GitHub presentation.
Method: four parallel reviews (front end, runtime, host interfaces, quality system) on 3cb213e, each required to give a reproducer for every confirmed defect. I re-ran A-01 to A-08, A-13, A-14 and A-16 myself on 629a6f4 and got the same results. A-09 I confirmed by reading the code path (`hun_bridge_client.py:145-147` stores every proposal name unfiltered). The other items come from the reviewers' runs on 3cb213e; the only change between the two commits is PR #94 (cube robot demo and D75 `min_period`).
Status: Phase 3 of the owner's mandate (audit only). Nothing here is fixed yet. Fixes that change which programs are valid need the owner's decision first (AGENTS.md invariant 8).

This audit does not repeat items already in `KNOWN_ISSUES.md` or the v0.9.0 audit (draft PR #77). Everything below is new or shows that a documented claim is wrong.

## 1. What HUN is today

HUN is a small language and a Rust runtime (std only, no dependencies) that sits between an AI planner and robot motors. A program declares joints, units, limits and rate limits. An AI value is `Untrusted` and reaches a motor only through `guard()`, which checks that it is finite, inside the joint's limits and inside the rate cap. Since 2026-12-18 the project is positioned as an "AI-to-Robot Safety Runtime": the typed Rust API (`hun_interp::safety`), the C ABI (`include/hun.h`), the JSON line bridge and the ROS 2 node are the products, and the language itself is not being grown.

Size: about 10,700 lines of Rust in `src/`, 249 passing Rust tests in the gate run on 629a6f4 (171 at v0.10.0), 60 frozen safety-suite programs, 110 adversarial programs, 75 DECISIONS entries (D1 to D76), 24 GitHub releases (latest v0.10.0, 2026-12-18).

## 2. What works (verified)

| Property | Evidence |
|---|---|
| The gate passes on Linux | `bash scripts/gate.sh` on 629a6f4: see section 7 |
| Limits are enforced on every path the reviewers tried | inclusive bounds, `-0.0`, subnormals, values one ULP outside: runtime review §1 |
| `guard()` rejects non-finite commands everywhere | typed API, C ABI, CLI, compiled binary |
| Single-origin AI values cannot drive another joint | control probe: `set c = guard(a, c)` with `a` from AI gives `REJECT ... carries another joint's AI origin ('a')` |
| The typed API is deterministic | two runs of arm3, 5,000 seeded steps with random missing sensors and NaN proposals, bit-identical |
| C ABI handles fail closed | forged, stale, reused and double-closed handles; 8 threads x 200 steps on one handle; 600,000 mutated programs with no panic and valid JSON every time |
| `hun.h` matches the exported symbols | `nm -D` shows exactly the 6 functions; a C program using all of them builds with `-Wall -Wextra` |
| The bridge survives malformed input | malformed, duplicate-key and non-UTF-8 lines; JSON depth capped at 64 |
| The audit log is written before the reply is sent | `handle_bytes` -> `record()` -> `write_all` + `flush` before `main.rs` writes the reply |
| A failing test fails Windows CI | jobs 155470617838 and 155444194023 both ended with exit code 1 on a test failure |

## 3. Findings by severity

Classes, as the mandate asks: **Defect** = confirmed defect, **Improvement** = confirmed improvement, **Risk** = potential risk, **Assumption** = unverified assumption, **Evidence** = missing evidence.
Severity: **Critical** = a motor-reaching break of an AGENTS.md invariant. Every Critical item is still bounded by the target joint's own limits and rate cap; none lets a value outside limits reach a motor.

### Critical

| ID | Class | Finding | Invariant | Reproducer and result on 629a6f4 |
|---|---|---|---|---|
| A-01 | Defect | A value in the wrong unit reaches a motor. HIR lowering keeps one flat type environment per body, so a `let` inside an `if` leaks out with the type of the last branch lowered, and nothing at run time checks units (`hir.rs:1837-1840`, `checker.rs:1408`). | 5, 1 | `main { if true { let y = 2.0m } else { let y = 0.5rad }  set shoulder = guard(y, shoulder) }` gives `shoulder=2rad`, `OK`, rc 0 |
| A-02 | Defect | Two `fn` with the same name: the effect summary checks the last one, the interpreter runs the first, so `think` sets a motor (`hir.rs:334-335`, `checker.rs:1594`). | 4 | first `fn f` sets shoulder, second is empty, `think` calls `f()`: output `MAIN THINK SET-FROM-F`, `OK` |
| A-03 | Defect | Prefix `!` is parsed and thrown away (`parser.rs:346-352`). `if !present(sense f) { stop }` runs on every good reading and never on a missing one. | 7 | with no sensor given, `if !present(sense force0) {SAFE-STOP} else {SENSOR-OK}` prints `SENSOR-OK` |
| A-04 | Defect | Mixing the readbacks of two AI-commanded joints drops the AI origin (`checker.rs:1651-1662`, same rule in `codegen.rs:437`). | 2, 3 | `a`, `b` from their own proposals, then `set c = guard(a - b, c)`: `C_MOVED_BY_AI`, `OK`, `c=0.75rad`; the typed API reports `c Commanded{from_ai:false}` |

### High

| ID | Class | Finding | Evidence |
|---|---|---|---|
| A-05 | Defect | After a trap, the rest of the statement still runs. `to_int` failure, i32 overflow and integer division by zero call `trap()` but return `0`, and the enclosing `guard`/`set` then commands the motor. `hold: zero` is overridden and the HOLD line contradicts the motor value. | `p5z.hun --sensor k=1e12 --json`: `"outcome":"trap","motors":{"a":"2.50rad"},"hold":["HOLD(zero) a=0.00rad"]` |
| A-06 | Defect | `unwrap_untrusted(proposal_a) + (b - b)` with `b` AI-commanded is guarded as a plain value, so `a` reads back plain next round and drives any joint. Consume-once is skipped too. | `p2_launder_plain.hun --ai a=1.0 --ai b=0.25 --rounds 2`: `C_FOLLOWS_A` twice, `c=1.00rad` |
| A-07 | Defect | A second `set` of a bit-identical plain value clears a joint's AI origin. A loop that guesses values copies an AI target to another joint. | `p6_same_value_clear.hun --ai a=1.37 --json`: `"motors":{"a":"1.37rad","c":"1.37rad"}` |
| A-08 | Defect | Only the first `reflex` ever runs (`checker.rs:1118`, mirrored at `codegen.rs:789`). SPEC §2 says `reflex*`. A second "safety stop" reflex compiles and never executes. | `F4_second_reflex.hun --rounds 2 --sensor f=9`: `a=0.9rad`, the reflex's print never appears |
| A-09 | Defect | ROS 2 client: AI-controlled `JointState` names are written into the bridge protocol unfiltered (`hun_bridge_client.py:43, 98, 145-147`). A name with `\n` injects a whole `step` line with forged sensors, bypasses the missing-sensor hold, shifts every later reply by one, and can inject `close`. The audit log records the forged sensors as real. | `ros_inject.py`: with q2 stale, published `[0.15, 0, 0]` and `missing=[]` |

### Medium

| ID | Class | Finding | Evidence |
|---|---|---|---|
| A-10 | Defect | A bare sensor name or bare `proposal_j` is typed `Unknown` in HIR, not `Missing`. Sensors can be read in `main`, `think` and `fn` (SPEC §4 says compile error); `print` still shows `Missing` (the D35.5 regression); comparing an Untrusted value compiles and then traps. The retired AST checker rejects all of these, and no test checks that the two checkers agree. | `F5_bare_sensor_main.hun`: `CHECK OK`, then `trap: runtime type error for '>': Missing` |
| A-11 | Defect | Deep unary chains overflow the host stack (abort, rc 134 in the CLI, SIGSEGV through `hun_run_json`). `parse_unary` has no depth count, and lowering is quadratic in expression depth. This contradicts the comment at `ffi.rs:13-15` that a HUN program can never take the host down. | `-`x16,000: 7 s to check; `-`x100,000 through `hun_run_json`: rc 139 |
| A-12 | Defect | `hun_session_open` and `hun_session_close` are not inside `catch_unwind`. When the worker thread cannot be spawned, `open` aborts the host. | `ffi_panic_probe.py` with an address-space limit: rc 134 |
| A-13 | Defect (doc) | `--replay` reports `chain ok` and exits 0 when the last records of a session, or whole sessions, are deleted. SAFETY_CONTRACT S19, N14, KNOWN_ISSUES, `audit.rs` and the README say the chain detects removed lines. | `sed '7,9d'`, `head -9`, `tail -n +10` on a 2-session log: each gives `chain ok`, rc 0 |
| A-14 | Defect | Conditions are not type-checked. `if 1.0rad`, `if 0` and `1.0rad && 2.0m` compile, and any non-bool counts as false. | `if_nonbool_cond.hun` |
| A-15 | Defect | `ratelimits: j: 2.0rad/s` is accepted and means 2.0 rad per round. With `min_period: 0.001s` one step moved a joint 2 rad. SPEC §6 does not list the spelling and D67 says per-second caps are not implemented. | `ratelimit_rad_s_big.hun` |
| A-16 | Defect | Joint limits accept infinite bounds (`-1e309rad..1e309rad`), so a joint can have no limit. An infinite rate limit is correctly refused. | `guard(50.0rad)` gives `ok`, motor 50.00rad |
| A-17 | Defect | In a step that changes a joint and then traps, the joint is reported `Held` but `commands` carries the new value and `from_ai` is lost. SPEC §11 does not say whether a trapping round's sets stand. Needs an owner decision. | typed-API probe `[trap keep step2]` |
| A-18 | Defect | `mutation_smoke.py` and `evolution_loop.py` report KILLED even with no mutation: they do not copy `benches/`, so cargo cannot read the manifest and every failure counts as a kill. | quality review repro A; with a fixed harness, 5 of 5 gate mutations were really caught |
| A-19 | Improvement | The CI fuzz smoke runs no program: of 300 cases, 171 are invalid UTF-8 and 129 are compile errors. `--grammar` mode is never run in CI and the oracle is "no crash". | quality review §5 |
| A-20 | Improvement | The Windows CI "reference gate" only checks rc != 0 for danger files, so a panic (101) or unreadable file (66) passes, and an empty folder passes. `gate.cmd` and the exact `gate_suites.py` check run in no Windows job. | `ci.yml:36-38` |
| A-21 | Defect | The public `extern "C"` functions in `pub mod ffi` are safe Rust functions that dereference raw pointers. Safe Rust can cause a segfault. It also makes `cargo clippy` fail (10 deny-by-default errors). | `hun_free_string(0x10 as *mut _)` from a `#![forbid(unsafe_code)]` crate: rc 139 |
| A-22 | Risk | The differential tests are not independent. `--compile` runs the same parser, HIR lowering and effect checker before it generates code, and the generated runtime is a hand-written mirror. A-01 to A-08 reproduce identically in the compiled binary, so `m5_diff` and `diff_fuzz.py` prove agreement, not correctness. | `main.rs:223-243`, `codegen.rs:46, 55` |

### Low

| ID | Class | Finding |
|---|---|---|
| A-23 | Defect | `for` bounds near `u32::MAX` wrap: the release build skips the loop, the debug build panics (rc 101); the loop variable can exceed the i32 range. |
| A-24 | Defect (doc) | SAFETY_CONTRACT S3 promises a cap on path travel within a round, but travel is counted when `guard` runs, not when `set` runs. Only the end-of-round value reaches the motor, so there is no physical effect; the wording overstates the property. |
| A-25 | Defect (doc) | SAFETY_CONTRACT S1 says `guard` checks the unit at run time. It does not (`checker.rs:1408` drops it). |
| A-26 | Defect | Names bound only inside a branch or loop pass the compile gate and trap at run time; a second `let` can change a variable's type and unit; a sensor can share a joint's name; reflexes with parameters compile; a newline does not end an expression (`let a = 1.0rad` then `-0.5rad` on the next line gives 0.5rad). |
| A-27 | Defect | C ABI key/value input silently drops `NaN`, `-nan`, `Infinity` and `1e999` with outcome `ok`; only `nan`, `inf`, `-inf` are rejected. glibc writes `-nan`. |
| A-28 | Defect | `examples/c_abi_consumer.py` (run in CI) never calls `hun_free_string`, despite its docstring. |
| A-29 | Defect | The `hun_run_json` fallback JSON lacks `motors_exact` and `reject_reasons`; `hun_session_open` returns NULL with no reason. |
| A-30 | Defect | A forged `t_mono_ns` makes `--replay` sleep without bound; its "and N more" count is wrong. CLI panics (rc 101) on a non-UTF-8 argument; `-inf` exits 64 although `--help` says `nan/inf`. |
| A-31 | Defect (doc) | `docs/INTERFACES.md` is stale on D73 (proposal lifetime) and D71 (`outcomes`); `SECURITY.md` lists "v0.5.0+" as supported; `--fmt` doubles backslashes so a reformatted program prints different text. |
| A-32 | Risk | GitHub Actions are pinned by tag, not SHA; `release.yml` gives `contents: write` to every job; `ci.yml` has no `permissions:` block; `pip install mujoco pillow` is unpinned. |
| A-33 | Improvement | No lint or format gate: about 1,100 `cargo fmt` hunks and 50+ clippy warnings. |
| A-34 | Risk | Overrun tests depend on wall-clock speed (`lib.rs:1365-1381`, `m5_diff.rs:552`); `c_header.rs` passes silently on Windows without a gcc-style compiler. |
| A-35 | Evidence | No coverage is measured anywhere. By grep, 105 of 155 diagnostic messages are never checked by any test. `SafetyCore::from_file` and `StepInput::propose_opt` have no callers. |
| A-36 | Evidence | The real MSRV is unknown. `Cargo.toml` says `rust-version = "1.100.1"` (the newest stable), so any older toolchain is refused before it compiles. The newest std API the code uses is `is_none_or` (Rust 1.82). |
| A-37 | Risk | Some suite files are rejected for a different reason than their description says (d05, d06, d09, e05, adversarial 24 and 32), and the `stdout` field in 27 of 60 `expected/*.json` files is stale and never compared. |

## 4. Root causes

Most of the Critical and High items come from three design gaps, not from many separate bugs.

1. **Four scoping and type models disagree.** The retired AST checker (`checker.rs` `Ctx`), HIR lowering (`hir::lower`, flat env, last binding wins, `Unknown` as a wildcard), HIR's block-restored side maps (`walk_stmts`) and the interpreter (flat env, no units). A-01, A-10, A-26 and the branch-`let` path to A-04/A-06 sit in the gaps. One scoped symbol table shared by the gate and the interpreter would close most of them.
2. **Run-time AI-origin tracking fails open.** HIR types a joint readback as plain `F64` (`hir.rs:1879`), so the run-time `FJ` tag is the only defence for invariant 3, and it turns "two different origins" into "no origin" (A-04, A-06) and lets a same-value set erase the origin (A-07). Mixing origins should fail closed in all three places.
3. **A trap does not stop evaluation.** Four builtins return a placeholder `0` after calling `trap()` (A-05). Fuel and call depth already return `Missing`; these should too.

## 5. What the tests prove, and what they don't

| Suite | Proves | Does not prove |
|---|---|---|
| `src/lib.rs` unit tests (106) | single-origin S4/S5, consume-once, holds on reject/trap/missing sensor, rate cap with set after guard, Session lock, `min_period` | two AI origins in one expression; writes after a trap; duplicate fns; `!`; a second reflex; branch-scoped `let` |
| `tests/safety_api*.rs`, `safety_inline.rs` | typed API equals Session; input filtering; inline equals worker | hostile program shapes (all use arm3-style programs) |
| `tests/m5_diff.rs`, `scripts/diff_fuzz.py` | interpreter equals compiled binary | correctness when both share a bug (A-22); the generator never uses `!`, duplicate fns, two reflexes, shadowing or two AI joints |
| `adversarial/` (110) and `safety-tests*/` (60) | each keeps its predicted outcome kind and exit code | the shapes above; some files test a different rule than their name (A-37) |
| `tests/fault_injection.rs` | hostile host inputs, NaN, malformed key/value, handle abuse | hostile programs |
| `scripts/fuzz-smoke.py` (CI) | no crash on byte mutations | anything past the parser (A-19) |
| mutation scripts | nothing today (A-18) | |

## 6. Website and public assets inventory

| Asset | Where it comes from | State |
|---|---|---|
| Website `https://muf-finen.github.io/hun-lang/` | `docs/index.html` (one 35 KB page, inline CSS, one small script), deployed by `.github/workflows/pages.yml` on every push to `main` that touches `docs/**` | Last deploy succeeded on 156c930 (2026-12-19 03:06 UTC). I could not open the live page: this environment's network does not allow that host. Has skip link, focus styles, reduced-motion rule, Open Graph and Twitter meta, canonical URL. No sitemap, no robots.txt, no 404 page. |
| Other files published with the site | everything in `docs/`, including 13 Markdown files and `docs/assets/` | Pages uploads `docs/` as-is with no build step, so the Markdown files are served as raw text at public URLs. Several (Android RFCs, M6 plans) describe the pre-pivot direction. |
| README | `README.md` (17.7 KB) | Accurate about alpha status and limits, but makes two claims that A-01 and A-02 contradict: "Units are types" (lines 23, 81) and "`think` may only propose" (line 84). The "chain shows removed lines" claim that A-13 contradicts is in SAFETY_CONTRACT and KNOWN_ISSUES, not the README. |
| Brand assets | `assets/logo/`, `assets/banners/` (hero, social preview), `assets/diagrams/` | Cyan (#3FD6E8) and amber on #0E1116. Social preview PNG exists; whether it is set in repo settings I could not check (API path not allowed). |
| Repo description and topics | GitHub settings | Description still says "a safety-first programming language for robot/AI brains", not the safety-runtime positioning. Topics: 8, no `ai-safety` or `ros2`. GitHub detects the license as Apache-2.0 only. Only the owner can change these. |
| Community files | `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `.github/ISSUE_TEMPLATE/` (2 Markdown templates), `pull_request_template.md`, `RELEASE_TEMPLATE.md` | Present. Templates are free-text Markdown, not issue forms. `SECURITY.md` is stale (A-31). Private vulnerability reporting is off. Discussions is on. |
| Open PRs | #94 merged today; open: #89 (Lean research, draft, do not touch), #77 (v0.9.0 audit docs, draft), #70 (hazard oracle, draft), #47 (older README rewrite, stale), #43 (D52 record correction, needs rebase) | #47 and #43 overlap with this work and should be closed or rebased. |

No other HUN website, docs portal, demo or frontend exists: no `CNAME`, no other Pages workflow, no deploy config, and the README and site link only to the GitHub Pages URL.

## 7. Gate and test results

```
$ git log --oneline -1
629a6f4 Merge pull request #94 from muf-finen/claude/cube-robot-phase1b
$ bash scripts/gate.sh
GATE: cargo = cargo 1.100.1 (3acc79c0c 2026-11-05)
...
GATE SUITES PASS
GATE PASS: cargo test + both safety suites match expected
exit=0     (21 test binaries, 249 passed, 0 failed)
```

Earlier run on 156c930: `GATE PASS`, 1 m 3 s. Quality review on 3cb213e: `cargo test` 220 passed, 0 failed, 0 ignored. `cargo clippy --all-targets` fails (A-21). `cargo fmt --check`: about 1,100 hunks.

## 8. Model configuration (mandate section 1)

Checked with `get_session` on 2026-12-19: this session runs `claude-opus-5-5` for all work. There is no separate Sonnet main model and no `/advisor` model configured here, and this session cannot change that setting. The owner can set it in a Claude Code session on their own machine. Until then, every review in this audit was done on Opus, so nothing critical was silently moved to a smaller model.

## 9. Where the reproducers are

The `.hun` reproducers and probe scripts for A-01 to A-09 are saved with this audit in `/mnt/project-files/hun-lang/audit-2026-12-19/probes/` (outside the repo). They should become failing tests, one per fix, before any code changes (AGENTS.md: write the failing test first).
