# Changelog

All notable changes to HUN. Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning before 1.0 is `0.x.y` (SPEC versions are tracked separately in `SPEC*.md`).

## [Unreleased]

### Changed (pictures only)
- The MuJoCo pick storyboard (`demo/pick2_sheet.png`) is redrawn with MuJoCo's
  own physically based renderer: machine parts, materials, shadows, a closer
  camera, contact points and the tip path. No new dependency, and no change to
  the demo's physics model, the guard or any motor value. The picture is drawn
  after the run, on a separate model that only receives joint positions. Parts
  that are drawn only (base plate, column, fork, joint covers, hubs, collars,
  bolts, gripper housing, finger carriers) are labelled so: they are not in the
  physics, and HUN does not check them for collisions.
- The cube heights on that sheet are now 0.184 m and 0.240 m, before 0.168 m
  and 0.230 m. This is not an effect of the new drawing. The old picture
  predates three changes to the demo: stiffer contacts (`6065a01`), softer
  motor gains (`a7107f6`) and motor values read exactly instead of to 2
  decimals (`2f47604`). `demo/README.md` has the height after each.
- `demo/render_pick2.py` runs again. It still called a helper that
  `demo/mujoco_pick2.py` lost when it moved to one session (D40).

### Added
- `demo/render_keepout.py` and `demo/keepout_sheet.png`: the `examples/keepout`
  arm, with a swing HUN refuses at the post and a detour it accepts. The arm
  comes from the URDF, the zones from the policy file and each decision from a
  HUN session. The pedestal under the arm is drawn only. It is not in the URDF
  or the policy, so HUN does not check the arm against it and would accept a
  move into it; the picture says so. It does not show collision safety for a
  whole cell.
- `demo/README.md`: how to set up and redraw the pictures, and what in them is
  not checked. `demo/test_sim_visuals.py` and `demo/test_sim_pictures.py`
  compare what the renderer is given with the simulation and with HUN's
  answers. They need MuJoCo but no GPU, because the graphics backend is
  replaced. CI runs them on Windows and fails if one is skipped. CI does not
  draw the pictures; `demo/README.md` says where drawing works.
  `demo/tamper_check.py` breaks the drawing code on purpose to test the tests.

### Changed (breaking: a host must send a speed command every round)
- A speed command lasts one round (D103). In a `Session` (the typed API,
  `Session`, the C ABI session, the slot API and hosts built on them), a joint
  in a rate unit (`rad/s`, `m/s` and the other `/s` units) whose round released
  no command for it is set to 0 (a joint that never had a value is not given
  one by this rule), whatever the cause: no proposal, a missing
  sensor, a skipped `set`, a rejected command, a late round, a trap or a
  keep-out refusal. **A host that sends a speed only when it changes now gets 0
  after one round.** When this rule does the stopping, the report adds
  `HOLD(speed) set to 0: ...` and shows a joint not already held or rejected as
  `Held`; the verdict does not change.
- A speed joint that could not be set to 0 no longer loads in a session, and
  `policy check` and `policy compile` refuse it: 0 is outside its limits, or its
  `ratelimits` cap is too small for one step to 0 from the limit farther from 0
  (limits `-0.5..3.0` need a cap of at least 3.0). A large enough cap is
  accepted. To fix a refused joint, use limits that contain 0, and raise the cap
  to the value the message names, or remove it and limit acceleration in the drive.
- What this does not do: HUN commands 0, it never stops the robot itself. If
  the host stops calling `step`, nothing is sent, so the drive needs its own
  command timeout. An internal panic in a session step reports a trap with no
  motor values, and in the slot API it unwinds into the host; either way the
  host must stop the drive itself. A call that runs no round leaves the speed:
  a step refused as too early (`min_period`), a C ABI `input_error` or trap
  reply to a bad handle, the slot API's `Err(InputShapeError)` and the ROS 2
  bridge's `error` reply. Treat it as "no command was sent" and stop the drive
  if it repeats. A new or reopened session does not know that a speed joint is
  moving: stop the drive first, or seed every speed joint with its actual speed
  (SAFETY_CONTRACT N17). A speed from `main` or a seed stands until the first round.
  When `main`'s arm move is refused for keep-out, everything `main` commanded is
  discarded, a speed or a stop alike, so only the seed stands. For an
  acceleration joint, 0 means "stop accelerating". Stopping one wheel can turn a
  two-wheeled base. One-shot runs (CLI, `run_source`, `hun_run_json`,
  `--compile`) do not change.
- Programs with no speed joint report as before. Four existing tests changed
  with the owner's approval.

### Added
- A fast path for policy programs (D100). A program that is exactly what
  `hun-interp policy compile` writes now runs on a table checker instead of
  the interpreter, with no worker thread and no heap allocation per round.
  `Session`, the typed API (`SafetyCore::open` and `run_inline`) and the C ABI
  session take it on their own; every report, JSON included, is the engine's
  byte for byte, and any other program runs on the engine as before. Measured
  with `examples/policy_latency.rs` on a 6-joint policy
  (`measure/latency/arm6.toml`), p50 per check: typed API 4.4-4.8 µs, against
  10.5-10.6 µs (engine, inline) and 60.9-66.1 µs (engine, worker thread).
  Method and raw tables: `measure/latency/README.md`. Through the C
  ABI from Python, `pick_arm` went from 55.7-58.2 µs to 6.5 µs, with the same
  20,000 replies.
- `hun_interp::fastpolicy`: a slot API for hosts that need a check in
  nanoseconds. `FastPolicy::recognize` takes the program,
  `FastController::step` takes one slot per joint and per sensor, and
  `render` gives the engine's `StepReport` when text is wanted. p50 149 ns on
  the same 6-joint policy (a hand-written Rust guard: 59-65 ns).
- `SafetyCore::reference_engine`, `Session::open_reference` and
  `uses_fast_path`: run a policy program on the engine, the reference, and see
  which path a controller takes.
- Parity tests for the fast path (`src/fastpolicy_parity.rs`,
  `ffi::fast_path_parity`), run by `cargo test` and so by the gate and CI:
  every report of every path must equal the engine's, late rounds (D86) and
  their traps included. The hook that makes a round late exists only in the
  crate's own test build.
- Keep-out zones (D102). A policy file can name the robot's URDF (pinned by
  its sha256), the size of the arm's body and boxes the arm must not enter
  or leave (`[workspace]`, `[keep_out.<name>]`, `[keep_in]`). After every
  round HUN checks the whole move between the last released pose and the
  new one, and releases none of the round's commands if the body would come
  within the tracking margin of a zone. The guarantee is about the model;
  SPEC section 13 says what must hold for a real robot. See
  `examples/keepout/` and `measure/keepout/` (an independent reference
  evaluator and its results). The check has a work budget of 40,000 units
  (kinematics and collision tests, not a time); `hun-interp policy check`
  prints each joint's reach and the longest allowed move in work units.
  A policy with zones never runs on the policy fast path.
- `docs/README.md`, an index of every document, and section links at the top
  of the longer ones.
- `assets/README.md`, which describes the visual system, and
  `scripts/build_assets.py`, which builds the light and dark versions of the
  logo, banner and diagrams from `assets/src/`.

### Changed
- The README, the website and the visual identity are redesigned. The
  language, the engine, the CLI and the C ABI do not change. Yellow now marks
  an untrusted value, blue a guarded one and red a stop, each with its own
  shape.
- The website follows the reader's light or dark setting, works on a phone,
  steps through the recorded output of the policy demo, and has a section on
  policy files. The caption of the MuJoCo frames now says that they were
  recorded in weld mode.
- The README and the website show the missed target of the D2 hazard
  benchmark ahead of the other results.
- The interpreter copies less while it runs. A value's unit is a static
  string, joint names and AI origins are shared instead of copied, and
  variables borrow their names from the program. Decisions, outputs and error
  messages do not change. Measured with the D1 cube robot latency harness, a
  scratch harness that is not in the repository, run twice as
  `D1_ARMS=rust_guard,hun,hun_inline <harness> --seeds 20 --reps 3` (59,276
  checks per rep): an in-process step (`run_inline`) went from a p50 of
  39.5-52.4 µs to 27.6-37.7 µs, and from 934 to 163 heap allocations per
  check. A step through the worker thread, which the C ABI uses, went from
  86.6-108.4 µs to 82.3-92.2 µs, because handing the step to the worker takes
  most of that time.

### Changed (breaking for a program that used the spelling)
- A `ratelimits` cap written with a time unit, such as `a: 2.0rad/s` on a
  `rad` joint, is now a compile error (D98, audit A-15). It compiled before and
  meant 2.0 rad per round, not per second, so someone could believe the joint
  was capped per second. The message says the cap is per round in the joint's
  own unit, shows the per-round spelling (`a: 2rad`) and points to
  `min_period:` for how often rounds run. A joint whose own unit is a speed
  (`w: rad/s`) still takes its cap in `rad/s`. None of the 284 `.hun` files in
  the repo used the spelling.

### Changed (breaking for Rust hosts that call `run_source` or `Session`)
- A NaN or infinite sensor reading is now Missing in Rust `run_source` and
  `Session` too (D101), as it already was in the typed API (D61), the C ABI,
  the CLI and `--compile` binaries (D76). Before, these two passed it to the
  program as a present reading. A program written as "stop if the stop input
  is above 0.5, else move" then moved the joint when that input was NaN or
  -inf, through these two entry points only. Now the program sees the sensor
  as Missing and its hold rule applies. What a Rust host calling them sees
  change: a step that guarded such a reading directly reports `ok` with a
  `HOLD(...) (missing sensor)` line instead of `reject`, and `rejects` no
  longer counts it; `to_int` of such a reading no longer traps (and no longer
  locks a session). No motor moves where it did not move before. AI
  proposals are unchanged: a non-finite proposal still reaches `guard` and is
  rejected. Four frozen tests in `tests/fault_injection.rs` changed with the
  owner's approval (two renamed); every motor check in them is unchanged.
- New test `tests/entry_point_diff.rs` runs eight entry points (`run_source`,
  `hun_run_json`, the CLI, the `--compile` binary, `Session`, the typed API in
  worker and inline mode, the C ABI session) side by side on 76
  scenario-steps and 9 open cases, and fails on any difference outside three
  documented ones. It also checks that a NaN, +inf or -inf emergency-stop
  input moves nothing on any of the eight.

### Fixed
- A round that traps no longer releases its new commands (D99, audit A-17).
  Before, a joint set earlier in that round was reported `Held`, but
  `StepReport::commands`, `motors_exact` and the HOLD line carried the new
  value, and under `hold: keep` it stood. Now every joint first goes back to
  its value from before the round and then `hold` applies, on every path: the
  typed API, `Session`, the C ABI, `run_source`, the CLI and the `--compile`
  binary. A trap in `main` keeps none of `main`'s commands. Commands of
  earlier rounds still stand.
- `scripts/mutation_smoke.py` and `scripts/evolution_loop.py` reported
  `KILLED` for every mutation they could apply since `benches/` was added on 2026-12-18
  (audit A-18): their scratch copy left that folder out, cargo could not
  build it, and the failure was counted as a caught mutation. Both now copy
  the whole repo, void the run when the unmutated copy does not pass, name
  the test that caught each mutation, and count a kill only when that test
  fails twice. Five patterns that no longer matched the source are updated.
  Measured on 2026-12-22: 5/5 proposals and 20/25 mutations killed; the five
  survivors are explained in `evolution/README.md`.
- The three cube robot tests (`tests/cube_robot_*.rs`) failed now and then on
  a busy machine: a reflex round that took longer than the program's 20 ms
  deadline released no commands (D86), and the scenario ended early. The
  tests now run the same programs with a 10 s reflex deadline. The example
  programs and the engine do not change.

## [0.13.0] - 2026-12-21
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety. MINOR bump for a new CLI command, `hun-interp policy`
(D97). The language, the engine and the C ABI (`include/hun.h`) do not
change; `SPEC.md` has corrected and clearer wording only (see Fixed). Of the
284 tracked `.hun` programs, run with default inputs and `--json`, none
changes outcome kind or exit code between v0.12.0 and v0.13.0. The one
change a user can see outside the new command: a program file named `policy`
must now be run as `./policy` (see Added). The policy file adds deployment
properties (one engine for every host language, no Python on the host,
errors with the line in the policy file), not measured extra safety (D95,
D97).

### Added
- The pre-registration of the D3 hazard benchmark with outside authors
  (`docs/D3_OUTSIDE_AUTHORS_PREREG.md`, D96) and its tooling in
  `measure/hazard/d3/`: a third arm for the policy file of D95, author kits
  with a check tool, counterbalanced assignment and a scorer for three arms.
  The task set stays private until every author has finished. Authors take
  part as unpaid volunteers.
- `docs/QUICKSTART.md`, a 10-minute guide to the policy file of D95 (#60),
  with a Python and a C++ example that enforce `examples/policy/pick_arm.toml`
  through the C ABI and print a result per joint (#59).
  `tests/policy_examples.rs` runs both examples and the guide's commands.
  No change to the language or the engine.
- `hun-interp policy check <file.toml>` and `hun-interp policy compile
  <file.toml> -o <out.hun>` (D97): the policy-file compiler of D95 is now part
  of the binary and needs no Python. It writes the same bytes as the Python
  prototype and reports mistakes with the line in the policy file. It also
  refuses keys it does not know, such as a misspelt `ratelimit`, which the
  prototype ignores. The quickstart and both examples use it. `policy` as the
  first argument is now a command: run a program in a file of that name as
  `./policy`.

### Fixed
- SPEC sections 4 and 11 said `hold: zero` sets every joint to 0; it sets
  only joints without `ratelimits` (D39), which is what the engine does.
  SPEC and AUTHOR_GUIDE also say that there is no `else if`, that negative
  literals work, what the text in `ai("...")` is for, and fix two smaller
  slips. No behaviour changed.

## [0.12.0] - 2026-12-20
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety. MINOR bump with breaking changes, each with a
DECISIONS entry the owner approved (AGENTS.md invariant 8). Program files
still start with `hun 0`. Most of this release comes from the two audits of
v0.11.0 (D84 to D94). It also records the D2 run of the hazard benchmark
(D83) and the owner's choice of a policy file as the first form of the
pivot that followed (D95); neither changes the language or the runtime.

Breaking: a program or host that does one of these worked on v0.11.0 and
now fails to compile, rejects, traps or behaves differently:
- runs a `Session` whose reflex misses its deadline (D86, the late round's
  commands are dropped and every joint holds);
- writes a nonzero number literal too small for a 64-bit float, such as
  `1e-400rad` (D93, compile error);
- declares a `limits` row with an infinite or overflowing bound (D84,
  compile error);
- sends host input the C ABI or the CLI cannot read, or a name twice
  (D85, outcome `input_error`, exit 64, or NULL from `hun_session_open`);
- uses `present(<sensor>)` with a bare sensor name outside the reflex
  (D91, compile error);
- commands one joint under a condition on, or with a value that depends
  on, another joint's `present(proposal_<j>)` or `guarded_ok(<j>)` bit
  (D89, compile error);
- prints more than 1 MiB in one run or one `Session` step (D88, trap);
- parses the CLI's text output: an `ok` or `reject` run can now print
  `REJECT_REASON` and HOLD lines before its last line (D87).

Of the 284 tracked `.hun` programs, run with default inputs and `--json`,
one changes outcome kind or exit code between v0.11.0 and v0.12.0:
`examples/i32_div_overflow.hun`, added with the H-07 fix, ends `ok` on
v0.11.0 and traps on v0.12.0, as SPEC section 3 says it should.
Existing tests changed only with the owner's yes: for D85, D86, D89, D92
and D94 (each named in its DECISIONS entry), to keep temporary files under
the build directory (#113, #114), and for a closed-pipe race in a bridge
test (#138).

### Breaking changes in detail
- In a `Session` (typed API, `Session::step`, `hun_session_step`), a reflex
  round that misses its deadline releases none of its commands (D86). Every
  joint keeps the last value that passed guard (HOLD(keep), also under
  `hold: zero`); a joint in a rate unit such as `rad/s` is set to 0 when 0 is
  within its limits and it has no ratelimit, otherwise the step traps.
  Before, the late round's commands were applied. The one-shot paths only
  count, as before. Reports gain `think_overruns`, `reflex_overruns` and
  `deadline_miss` (Outcome, StepReport, C ABI JSON).
- A number literal that is not zero but is too small for a 64-bit float,
  such as `1e-400rad`, is a compile error (D93). Before, it became 0 without
  a word, so `guard(1e-400rad, a)` commanded 0rad with outcome `ok`.
- A `limits` row with an infinite bound, written as `inf` or reached by
  overflow such as `1e309rad`, is a compile error (D84). Before, it
  compiled and `guard` accepted every finite value for that joint. Found
  by both audits of v0.11.0 (F01, F-04).
- Host inputs that cannot be read are an error, not silence (D85). Through
  the C ABI, a kv string that is not valid UTF-8, an entry without `=` or
  with an empty name, a value that is not a number (`9.9rad`, `0x10`), a
  name given twice and a negative `rounds` now give outcome `input_error`
  (exit code 64) and run no round; `hun_session_open` returns NULL for the
  same faults in seeds or sensors, and for a seed or sensor name the
  program does not declare. Before, each was dropped, so
  `shoulder=9.9,\xff=1` came back `ok` with no reject. The CLI and binaries
  built with `--compile` now refuse a name given twice (exit 64). Found by
  the v0.11.0 audit (F06, F07, F16).
- `present(<sensor>)` with a bare sensor name is allowed only where
  `sense` is: in the reflex (D91). In `think`, `main` or a `fn` it is now a
  compile error naming the line and D91. Before, it compiled and the
  sensor's value could be read, compared and printed inside that branch,
  although SPEC section 4 allows sensor reads only in a reflex. A `fn` is
  refused even if only the reflex calls it, and a sensor name is refused
  even when a local or parameter of that name shadows it.
  `present(<joint>)` and `present(proposal_<joint>)` are unchanged. No
  tracked `.hun` file changes outcome. Found by the audit (H-09).
- `present(proposal_<j>)` and `guarded_ok(<j>)` can no longer steer
  another joint (D89, audit H-10). A `set` of joint B under a condition on
  joint A's presence or guard bit, or with a value that depends on one, is
  a compile error; this includes reading back a joint commanded under
  `present(proposal_<j>)` into another joint's command. Before, the AI
  could steer B by one bit per round by proposing or not, or by proposing
  outside A's limits. Using the bits for A itself still works. None of the
  280 tracked `.hun` files changes outcome.

### Added
- The D2 run of the hazard benchmark (D83): `docs/D2_HAZARD_RESULTS.md`,
  with its method fixed beforehand in `docs/D2_HAZARD_PREREG.md` and the
  tooling in `measure/hazard/d2/`. HUN cut dangerous commands by 28%
  against Python with a small guard library, below the 50% bar the owner
  set, and the per-program rates overlap. The authors were AI models only.
  The owner accepted the result and chose to pivot toward a library or a
  policy file.
- A policy-file prototype for that pivot (D95), in `measure/policy/`: a
  TOML file names joints, units, limits, rate caps, sensors and the hold
  policy, and HUN's unchanged engine enforces it through the C ABI. It has
  the same meaning as the guard library, so it adds deployment properties
  (one engine for every host language, fail-closed inputs, the HOLD and
  trap rules), not measured extra safety. It is not part of the
  `hun-interp` binary.
- Printed output is capped at 1 MiB per run and per `Session` step (D88).
  A program that prints more traps with HOLD; before, a print loop could
  grow the host's memory until it ran out, which aborts a C ABI host.
- The safety suites now check why each dangerous program fails, not only
  the outcome and exit code (D90). `tests/suite_reasons.rs` checks every
  program in `safety-tests/danger`, `safety-tests-v2/danger` and
  `adversarial/redteam-m4` against a key phrase in
  `safety-tests/expected-reasons.txt`. Programs that stop at another rule
  than documented are marked there. New corrected programs in
  `safety-tests/corrected/` reach the rule that `redteam-m4/24`,
  `redteam-m4/32`, `d05` and `d14` were written for; those four stopped at
  a parser error or another rule. `safety-tests/TABLE.md` now gives the
  real reason for d05 and d14.
- Every C ABI reply has an `unknown_inputs` list: the `ai_kv` and
  `sensor_kv` names the program does not declare, as the typed API's
  `StepReport::unknown_inputs` lists them. The CLI and compiled binaries
  print `hun: warning: ...` on stderr for such a name. The round still
  runs (D85).
- `--check --json` ends its object with `"check_only":true`, so a consumer
  can tell a program that was only validated from one that ran and set
  nothing. `outcome` stays `ok` and the exit code stays 0. No other output
  has the field. Binaries built with `--compile` print the same object.

### Changed
- CI pins every GitHub Action to a commit SHA and builds with Rust 1.100.1,
  the version in `Cargo.toml` (H-15). `scripts/check_action_pins.py`
  fails on an unpinned action.
- Text mode now prints what `--json` reports (D87): an `ok` run prints its
  `REJECT_REASON` lines (`MULTI_SET`) and its HOLD lines (a missing sensor),
  and a `reject` run prints its HOLD lines, all before the final `OK` or
  `REJECT`. The `--compile` binary prints the same. `--json` is unchanged.
- Docs (D87): SAFETY_CONTRACT S1, the README and the website no longer say
  that a second command to a joint in one round is always rejected (it is
  recorded as `MULTI_SET` and the last one wins, unless the sources cross)
  or that only the reflex sets motors (`main` and `fn`s can; `think` never
  can). SPEC section 10 no longer says that arithmetic producing a non-finite
  value traps; it does not, and `guard` rejects the value.
- A source file that is not valid UTF-8 still exits 66, but the message
  now names the first bad byte and its line: `cannot read f.hun: not valid
  UTF-8 at byte 6 (line 2); HUN source files must be UTF-8`.
- A panic inside the CLI still exits 101; the CLI now prints one plain line
  saying so after the panic message, instead of a second panic message.
- `cargo clippy` passes with `-D warnings`, and CI runs it in the
  `gate-linux` job (D92, audit H-16). Library, binary, bench and example
  code is fixed or carries a local allow with its reason; 13 lints that
  fire only in frozen test code are allowed for test targets in the CI
  command. No behaviour, output or public API changes.
- The C ABI's pointer rules are written down (D92): each `extern "C"`
  function in `src/ffi.rs` has a `# Safety` section, and `include/hun.h`
  has one block that states them for every function (NULL handling,
  NUL-terminated strings valid for the call, free a returned string once,
  session handles never dereferenced). The functions stay safe to call
  from Rust, so their signatures do not change.

### Fixed
- Docs only (H-19): the `demo/mujoco_pick2.py` docstring no longer says the
  default is weld (it is friction); the README now has the weld/friction
  note the release body points to; `include/hun.h` says that freeing a
  returned string twice is undefined behaviour.
- `demo/mujoco_pick2.py` drives the simulator from `motors_exact`, not the
  2-decimal `motors` text (H-12). It strips exactly the joint's declared unit
  and stops on a mismatch or a missing value. Before, a regex that kept
  digits turned `0.50rad/s2` into 0.502, and 0.078 m (approved by `guard`)
  was read as `0.08m`. The parser is `demo/hun_motors.py`, tested by
  `demo/test_hun_motors.py` in CI.
- Run-time `/` traps with `unit algebra not supported: <u>/<v>` when the
  quotient's unit is not in the table (H-08). Before, it kept the
  numerator's unit, so `1.0rad / 1.0m` reached `guard` as an angle. Only a
  program that skips the compile gate reaches it: all 280 tracked `.hun`
  files and 324 audit probes give the same output before and after.
  `--compile` is not changed here.
- The `--compile` runtime now traps `unit algebra not supported: <u>/<v>` on
  an unsupported unit quotient, as the interpreter does (H-08, SAFETY_CONTRACT
  S14). The HIR gate already rejects such quotients in source, so no valid
  program reached the old fall-through; this closes the gap defensively.
  Tested against the interpreter's table in
  `tests/compiled_unit_quotient_trap.rs`. All 280 tracked `.hun` files give
  the same interpreted and compiled output before and after.
- The `--compile` binary now traps with HOLD after 10 consecutive reflex
  overruns, as the interpreter does (SPEC section 5, D94). Before, it only
  counted overruns: a compiled reflex that overran every round ended `ok`
  where the interpreter trapped. Found on the arm64 CI runner under Rust
  1.100.1. The trap reason is identical in both engines.
- `--compile` writes deadlines as float literals, so a whole-number
  deadline such as `deadline 1.0s` no longer produces Rust that rustc
  refuses (D94).
- C ABI (H-11): a panic caught inside `hun_run_json` after the program
  passed the compile gate is now reported as outcome `trap` (exit code 4),
  with no motor. Before, every caught panic came back as `compile_error`,
  so a run that failed looked like a program that never compiled. A panic
  before the gate passes is still `compile_error`.
- C ABI (H-11): once a panic has left a session's lock poisoned, every
  later `hun_session_step` on that handle returns a trap and does not run
  the program again. Before, the next step reused the session as if
  nothing had happened. No input is known that causes such a panic; the
  unit tests in `src/ffi.rs` poison the lock directly.
- The interpreter now traps `i32 overflow` on `i32::MIN / -1` (H-07). It used to
  return 2147483648 and end `ok`, while the `--compile` binary trapped. SPEC section 3
  says i32 overflow is trap + HOLD, so the interpreter was wrong. Pinned by
  `tests/i32_div_overflow.rs` and the new corpus program `examples/i32_div_overflow.hun`.

## [0.11.0] - 2026-12-19
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety. MINOR bump with breaking language changes, each with a
DECISIONS entry the owner approved (AGENTS.md invariant 8). Program files
still start with `hun 0`. Most of this release comes from the 2026-12-19
audit; it also carries the #53 guard comparison, the bridge audit log (#58)
and inline mode (D70).

Breaking: a program or host that does one of these worked on v0.10.0 and
now fails to compile, rejects, or behaves differently:
- uses `hold: zero` on a joint without `ratelimits` whose limits do not
  contain 0 (D72, compile error);
- relies on an AI proposal staying queued through rounds that did not use
  it (D73, it is now Missing there);
- runs a fixed-tick host with `min_period:` just under the tick (D75);
- sends a NaN or infinite sensor reading through the C ABI or the CLI
  (D76, it is now Missing);
- nests prefix operators or expressions past the new limits (D77);
- guards a value that mixes two AI origins (D78, reject);
- uses prefix `!` (D79, it is now a logical NOT on a bool);
- declares two `fn` with one name, or a `fn` named like a builtin (D80);
- declares more than one `reflex`, or a reflex with parameters (D81);
- reads a `let` name after its block ends, changes a name's type with a
  second `let`, uses a non-bool `if` condition or `&&`/`||` operand, or
  reads a bare sensor or `proposal_<joint>` name outside `present(...)`
  (D82).

None of the `.hun` programs in the repo, the safety suites or the examples
changed outcome. Two tests that pinned the old behaviour were updated with
the owner's yes: the multi-reflex test in `tests/m5_diff.rs` (D81) and the
leaked-name control in `tests/guard_runtime_unit.rs` (D82).

### Changed
- **Breaking: a value that mixes two different AI origins drives no joint
  (D78, audit A-04, A-06, A-07).** Before, arithmetic on the readbacks of
  two AI-commanded joints (`a - b`) gave a plain value, so
  `set c = guard(a - b, c)` moved a joint no AI value was proposed for, and
  `unwrap_untrusted(proposal_a) + (b - b)` guarded `a` as plain, after which
  `a` could drive any joint. Now the mix carries both origins and `guard`
  rejects it for every joint, the source joints included, with a reason
  that names both (`value mixes the AI origins of joints 'a' and 'b'`). When
  the HIR path sees both AI sets (same block), it is a compile error instead.
  Also, a `set` with a plain value whose bits equal the AI value the joint
  already holds now keeps the joint's AI origin; before, it cleared it, so
  a loop that guessed the value could copy an AI target to another joint.
  Programs that change: only those that guard such a mix (they now reject
  or fail to compile) and those that re-set a joint to its AI value's exact
  bits and then guard its readback for another joint (now rejected). No
  `.hun` file in the repo, the examples or the safety suites changes
  outcome. The `--compile` binary does the same.
- **Breaking: prefix `!` is a logical NOT (D79, audit A-03).** Before, the
  parser read `!` and dropped it, so `!x` meant `x`: `if !present(sense f)
  { stop }` stopped on every good reading and never on a missing one, and
  an interlock written `if !(sense force > 5.0N) { move }` moved only when
  the force was above 5 N. Now `!` negates a bool, and `!` on anything
  else (`!1.0rad`, `!0`, a possibly Missing value) is a compile error.
  `!present(x)` does not let the program read `x` in either branch. The
  programs that change are exactly those that use `!` (not `!=`): one whose
  operand is a bool now takes the other branch or prints the other value,
  and one whose operand is not a bool no longer compiles. No `.hun` file,
  example or test in the repo used `!`; all 182 `.hun` files give the same
  `--check`, run and `--fmt` result as before. `--fmt` prints `!`, and
  `--compile` builds the same NOT. `scripts/diff_fuzz.py` adds 40 programs
  that use `!` (`--not-cases`) and two D53 shapes that steer through it;
  the programs it made before for a given seed are unchanged.
- **Breaking: each `fn` needs its own name (D80).** A program that declares
  two `fn` with the same name, or a `fn` named like a builtin call (`sense`,
  `present`, `ai`, `guard`, `guarded_ok`, `overruns`, `unwrap_untrusted`,
  `to_int`, `isfinite`, `to_rad`, `to_deg`, `to_m`, `to_mm`, `print`), no
  longer compiles; the error names the line of each declaration. Before, the
  effect check read the last of two same-named fns and the interpreter ran
  the first, so `think` could set a motor through a fn (audit A-02), and a
  fn named like a builtin never ran. Programs with unique fn names, and fns
  named like a joint, sensor, reflex or think, are unchanged.
- **Breaking: a robot with more than one `reflex`, or a reflex with
  parameters, no longer compiles (D81).** Before, only the first reflex ran:
  every later reflex compiled, passed `--check` and `--compile`, and never
  executed, so a safety stop written in it did nothing. A reflex parameter
  compiled and trapped as soon as the reflex read it, because nothing binds
  it. Now both are compile errors (`only one reflex is supported`,
  `must not have parameters`) in the CLI, `--check`, `--compile`,
  `run_source`, `Session::open`, `SafetyCore::load` and the C ABI. Programs
  with exactly one reflex and no reflex parameters are unchanged; no `.hun`
  file in the repo changed outcome. To migrate, merge the reflex bodies into
  one reflex and read inputs with `sense(...)`.
- **Breaking: names are block-scoped, keep one type, conditions are bool, and
  bare sensor and proposal names are possibly Missing (D82).** These programs
  compiled before and are now compile errors: a name declared with `let`
  inside an `if`/`else` branch or a `for` body and used or assigned after it
  (before, the gate typed it from the branch lowered last, so
  `if true { let y = 2.0m } else { let y = 0.5rad }` passed as rad and sent a
  metre value to a rad joint, audit A-01); a second `let` that changes a
  name's type or unit, or that repeats a name from an enclosing block (the
  interpreter and the `--compile` binary printed different values for it); a
  `for` variable that reuses a visible name; an `if` condition or an
  `&&`/`||` operand that is not `bool` (a non-bool counted as false); a bare
  sensor name or `proposal_<joint>` read, compared, bound or printed outside
  `present(...)` (it could be read in `main`, `think` and a `fn`, and printed
  `Missing`). A same-block re-`let` with the same type still compiles. No
  program, example or doc block in the repo changes outcome. The run-time unit
  check in `guard` (A-25) stays as a backstop.
- **`min_period:` counts from the release of the previous step's commands
  (D75).** Before, it ran from the start of one step to the start of the
  next, so a step slower than `min_period` let the next step through at
  once (found by the cube robot demo, phase 1b). Now the next step must
  start at least `min_period` after the previous step that ran handed its
  report back to the host's thread, so a slow step, or a reply that waits
  to reach the host, delays the next one. The step's own time now
  comes out of the interval: a host on a fixed tick needs `min_period` below
  the tick minus its longest step and its timer jitter. A `min_period` just
  under the tick that worked before can now refuse a tick after a slow step.
  The too-early reason says "after the previous step's commands were
  released". `InlineController::reopen` keeps the last release, so the
  first step after it waits for `min_period` too.
- **A NaN or infinite sensor reading is Missing through the C ABI and the
  CLI (D76).** `hun_run_json`, `hun_session_step`, `--sensor s=nan` (or `inf`)
  and binaries built with `--compile` now drop a non-finite sensor reading, so
  `present(sense s)` is false and the hold policy applies, as the typed API
  already did (D61). Before, the program got NaN as a present reading, and a
  range check written with `>` and `<` let it through: in the #53 guard
  comparison HUN approved waypoints over the C ABI with an encoder reading
  missing in 19 of 50 runs. Now it stops all 50. A step where that NaN used
  to reach `guard` and be rejected is now `ok` with a missing-sensor hold.
  AI proposals, including `--ai j=nan`, are unchanged and still rejected by
  `guard`. `run_source` and `Session` in Rust are unchanged (`KNOWN_ISSUES.md`).

- **`hold: zero` is a compile error when it would command a joint outside
  its limits (D72).** If a joint without `ratelimits` has limits that do
  not contain 0 (for example a gripper with `0.02m..0.08m`), `hold: zero`
  no longer compiles, and the error names the joint. Before, a reject,
  trap or missing sensor set that joint to 0, outside its limits, and the
  typed API's `StepReport::commands` told the host to send it. Limits
  that reach 0 at an edge, joints with `ratelimits` and `hold: keep` are
  unchanged. A program with this configuration fails to compile after
  upgrading: use `hold: keep`, or give the joint `ratelimits`.

- **An AI proposal now lives for one round (D73).** Every round starts
  with every proposal slot empty. Before, a proposal that the reflex did
  not use stayed queued: with the ROS 2 demo's arm3 program, a target sent
  in a step with a sensor missing was held, then applied in a later step
  that had every sensor and no new target for that joint, even 100 steps
  later. It still passed `guard`, but the AI had stopped sending it. A
  program whose AI answers every round sees no difference. A program that
  relied on a proposal waiting through rounds it was not used in now sees
  Missing there. Applies to the CLI, the transpiled binary, `Session`, the
  typed API, the C ABI and the bridge.
- **A `for` bound outside the i32 range is a compile error.** SPEC section 3
  says integers are i32, but `for i in A..<B` stored its bounds as u32.
  `for i in 4294967294..<4294967298` wrapped: a release build skipped the
  loop without a word and a debug build panicked, and
  `for i in 3000000000..<3000000002` gave a loop variable outside i32. A
  bound above 2147483647 now gives the same "i32 literal out of range"
  compile error as any other integer literal. Only programs whose bounds
  were already outside the SPEC's i32 range are refused.
- **Every non-finite spelling of a C ABI AI proposal is rejected.**
  `hun_run_json` and `hun_session_step` used to drop an AI proposal written
  `NaN`, `-nan`, `Infinity` or `1e999`, so the step came back `ok` with the
  joint `unchanged`; only `nan`, `inf` and `-inf` reached `guard`. glibc's
  `printf("%f")` writes `-nan`, so a C host lost the reject. Every value
  Rust's f64 parser reads as NaN or infinite now reaches `guard` and is
  rejected with a reason, like `nan`. As a sensor reading it is Missing
  (D76), as before. Text that is not a number (`abc`, `0x10`) is still
  dropped, and finite values and seeds are unchanged.
- **The CLI takes `-inf`.** `--sensor s=-inf` is Missing and `--ai j=-inf`
  is rejected by `guard`, like `inf`; before, both were usage errors (exit
  64) although the C ABI accepts `-inf`. `NaN` and `1e999` are still usage
  errors in the CLI. Binaries built with `--compile` do the same.
- **CI checks are stricter (audit Q-2, Q-3, Q-7).** `scripts/fuzz-smoke.py`
  now counts cases by outcome kind (ok, reject, trap, compile_error, usage,
  unreadable) and takes `--min-ran N`, which fails the run when fewer than N
  cases ran a program. The Linux gate job runs 300 byte cases plus 200
  grammar cases with `--min-ran 1`; the 300 byte cases alone ran no program
  (171 not UTF-8, 129 compile errors). The Windows job now runs
  `scripts/gate_suites.py` (expected outcome kind and exit code, as in
  `gate.cmd`), checks that each suite folder has its 20 or 10 files, counts
  a dangerous file as refused only on exit code 2, 3 or 4 (not on a panic or
  an unreadable file), and runs `cargo test --no-fail-fast`, printing the
  full log when it fails. `ci.yml` and `release.yml` give the token read
  access only; the release job alone can write. `mujoco` and `pillow` are
  pinned to the versions CI already used (4.2.0, 13.0.0).

- **Deep expressions are compile errors at two new places (audit A-11).**
  Each prefix `-` or `!` now counts toward the nesting limit of 128, as a
  parenthesis does, and one expression tree may be at most 4,096 levels
  deep (an operator chain adds one level per operand). Before, 100,000
  prefix `-` or `!` overflowed the stack, and 120 nested parentheses that
  each held a 500-operand chain overflowed it after 93 s, although both
  limits allowed them. A program that nests more than 128 prefix operators
  and parentheses together, or builds a tree deeper than 4,096 levels, no
  longer compiles. The error reads `expression nesting too deep (limit
  128)` or `expression tree too deep (limit 4096 levels)`.

### Added
- **Inline mode: the host loop and the HUN rounds can share one thread
  (D70).** `SafetyCore::run_inline(seeds, body)` opens a session on one
  64 MiB thread and runs the host's control loop inside `body` with an
  `InlineController`, so a step no longer crosses to a worker thread. It
  steps through the same session code as worker mode and reports the same
  `StepReport` fields; a panic inside a step locks the session with a trap
  in both modes. In the cube robot demo the median check went from 81 to
  89 µs to 34 µs on one VM; the longest checks still pass 2 ms there in
  both modes (`DECISIONS.md` D70). Opt-in, additive API.
- **HUN against hand-written Rust and Python guards (#53).**
  `cargo run --release --example guard_compare` runs the cube robot
  simulation through a hand-written Python guard and through HUN called
  from Python over the C ABI, next to the existing Rust guard and HUN typed
  API arms, and reports per-run agreement, time per check, peak RSS and the
  same seven one-line mistakes in each guard. `examples/guard_compare/loc.py`
  counts lines. Method (written before the first run) and results, including
  where HUN loses, are in `docs/GUARD_COMPARISON.md`. The comparison found
  that the C ABI passes a NaN sensor reading to the program as present; it
  is listed in `KNOWN_ISSUES.md`.
- **An audit log and a replay tool in the ROS 2 bridge (#58, D74).**
  `hun-ros2-bridge --audit-log run.jsonl arm3.hun` appends one JSON line
  per request: the exact inputs, an optional source label (a third
  `;`-separated field of `step`), monotonic and wall-clock times, and the
  reply the host got, word for word, so the verdict, each joint's outcome
  with its reason and the commands are all there. Each record carries the
  SHA-256 of the line before it. The record is written and flushed before
  the reply goes out; if that fails, the bridge sends an `error` instead
  and exits with code 3, so no command leaves without its record.
  `hun-ros2-bridge --replay arm3.hun run.jsonl` checks the chain, reruns
  every step and lists the steps whose verdict, per-joint outcome or
  commands differ, so a log can also be replayed against a changed program.
  The log is off unless asked for. It added about 10 µs per step at p50
  and wrote 769 bytes per step in our measurement. `run_demo.py
  --audit-log`, and the node's `audit_log` and `ai_source` parameters,
  pass it through.
- **The C ABI session step reports per joint what it did (D71).**
  `hun_session_step` JSON has an `outcomes` list in the same shape as the
  ROS 2 bridge's reply (`{"joint":"j1","outcome":"held","reason":"missing
  sensor"}`), so a C host can see that a missing sensor held the joints
  while `outcome` stayed `"ok"`. A new key in schema v1; nothing else in
  the JSON changes, and `hun_run_json` does not change. Treat an outcome
  kind you do not know as not commanded.
- **The gate now checks that every `adversarial/` program still gets its
  expected outcome (#54).** Before, the 110 red-team programs were only
  used to check that the interpreter and the compiled binary agree, so a
  change that made both accept a dangerous program would have passed.
  `tests/adversarial_expected.rs` runs each program twice, plain and with a
  sensor value and AI proposals, and compares the outcome kind, the exit
  code and the reason (or, for a legal control, its motor values) with the
  new `adversarial/expected-outcomes.txt`. The manifest must list every
  program and must agree with the predictions already frozen in the repo.
  It runs in `cargo test`, so in both gate scripts and every CI job. All
  110 programs get their expected outcome; none of the dangerous ones runs.
- **Fault campaigns for the typed API and the ROS 2 bridge (#54).**
  `tests/safety_api_faults.rs` and the bridge's `tests/bridge_faults.rs`
  send seeded streams of hostile steps and malformed lines with the arm3
  program and check every command. `scripts/diff_fuzz.py` also generates
  the D69 shape (AI and plain values guarded, then set on different
  joints) and checks that an AI value never drives another joint; it
  catches the v0.9.0 S5 bug, which the older oracles did not.

### Fixed
- **`--fmt` keeps the parentheses that change an expression's meaning.**
  It printed every operator without parentheses, so `(1 + 2) * 3` came
  back as `1 + 2 * 3`, `a - (b - c)` as `a - b - c` and `-(a + b)` as
  `-a + b`; running a formatted program could command a different motor
  value. It now adds parentheses wherever precedence or left-to-right
  grouping needs them, prefix `!` included. `tests/fmt_parens.rs` re-parses formatted
  output, including 2,000 random expressions, and checks that the tree is
  unchanged.
- **A trap no longer lets the statement it happened in command a motor
  (audit A-05).** `to_int` on a value that is not a whole i32, i32
  overflow and integer division by zero trapped but returned 0, so the
  `guard`/`set` around them still ran after HOLD: with `hold: zero` the
  HOLD line said `a=0.00rad` while the motor was sent 2.5rad, and the
  typed API locked the session on that value. Now they return Missing,
  as fuel exhaustion and the call-depth limit already did, and `guard`
  and `set` do nothing once the program has trapped, in the interpreter
  and in binaries built with `--compile`. The reported motors always
  match the HOLD line. No guard after a trap counts a reject any more.
- **`guard` checks the value's unit at run time (audit A-25), so a value
  in the wrong unit never reaches a motor (A-01).** SAFETY_CONTRACT S1 said
  it did, but `guard` dropped the unit and only the compile gate checked
  it. The gate has a hole: a `let` inside an `if` leaks out of its branch
  with the type of the other branch, so `if true { let y = 2.0m } else
  { let y = 0.5rad }` then `set shoulder = guard(y, shoulder)` sent
  2.00rad to a joint measured in radians. Now a unit that does not match
  the joint's traps the program (HOLD applies, nothing is commanded),
  because a mismatch means the gate missed something. The interpreter and
  binaries built with `--compile` both check it. No valid program changes:
  across the repo's tests, safety suites, adversarial and example
  programs, 150 `diff_fuzz` and 300 grammar-fuzz programs, no `guard` ever
  saw a unit other than its joint's. Closing the gate hole itself
  (scoped names) is a separate change that needs the owner's decision.
- **An AI could add requests to the ROS 2 bridge through a JointState
  name (audit A-09).** `hun_bridge_client.py` wrote every name from
  `/hun/ai_proposal` into the bridge's line protocol as it came. A name
  holding a line ending sent a second request: in the audit's reproducer it
  forged the three sensor readings, so a joint moved while sensor `q2` was
  missing and should have held, and every later reply was matched to the
  wrong request. An injected `close` stopped the bridge. The client now
  keeps an AI proposal only for a joint named in the bridge's `ready` line
  and drops any other name (counted in `SafetyLoop.dropped_proposal_names`,
  logged as a count by the node). `HunBridge.step` raises `BridgeError` and
  sends nothing for a name outside `A-Z a-z 0-9 _` or a bad source label,
  and `SafetyLoop` refuses such names in `joint_to_sensor` and in `source`.
  The bridge itself is unchanged: it already treats one line as one request
  and reports names that are not joints in `unknown_inputs`.
- **A deep run of prefix operators crashed the host (audit A-11).** 100,000
  `-` took minutes to check and then ended the CLI with a stack overflow
  (exit 134) and a C ABI host with SIGSEGV; 400,000 `!` crashed at once.
  Both are now a compile error (exit 2) in well under a second, through the
  CLI, `run_source`, `Session::open` and the C ABI.
- **Checking a deep expression took time quadratic in its depth.** HIR
  lowering re-typed every subtree from every node: a 16,000-deep chain of
  `-` took 7 s to `--check`. Lowering now types each node once and gives
  the same HIR (checked on every `.hun` file in the repo and the audit
  probes). `src/hir_lower_tests.rs` counts the calls.
- **`hun_session_open` and `hun_session_close` could abort the host
  (audit A-12).** They did not catch panics, so when a session's worker
  thread could not start (an address-space or thread limit) the panic hit
  the `extern "C"` boundary and the process aborted. `hun_session_open`
  now returns NULL and `hun_session_close` returns, as `hun_run_json` and
  `hun_session_step` already did. `tests/ffi_panic_safety.rs` triggers the
  real failure under `RLIMIT_AS` on Linux.
- **The `hold: zero` missing-sensor line said every joint was zeroed.**
  Rate-limited joints keep their value under `hold: zero` (D39), but the
  line read `HOLD(zero) (missing sensor)` for them too. It now names both
  groups, for example `HOLD(zero) (missing sensor) zeroed wrist; kept
  shoulder (ratelimits, D39)`. A robot without rate-limited joints logs the
  same text as before. The motor values were already right.
- **The ROS 2 bridge exited silently on a request line that was not valid
  UTF-8.** It now answers that line with an error and keeps reading.
- **The ROS 2 bridge took about 20 seconds to answer one line with 150,000
  names.** The duplicate-name check compared every pair; it now uses a set.
- **The ROS 2 bridge exited with status 0 when reading stdin failed.** A
  read error now goes to stderr and the bridge exits with status 1, so a
  host can tell it from a clean end of input.
- **The C ABI error reply for a dead session handle had fewer keys.** A
  NULL, unknown or closed handle passed to `hun_session_step` now gets
  `motors_exact`, `reject_reasons` and `outcomes` like a live reply, and
  its message is JSON-escaped (D71).
- **`include/hun.h` declared the session functions outside `extern "C"`.**
  `hun_session_open`, `hun_session_step` and `hun_session_close` sat after
  the include guard, so a C++ program that included the header looked for
  C++-mangled names the library does not export, and including the header
  twice repeated them. They are now inside the guard and the `extern "C"`
  block. `tests/c_header.rs` compiles the header as C++ and as C.
- **`--replay` said "chain ok" when a session's last records, or a whole
  session, were missing.** The SHA-256 chain cannot show either. The replay
  now names every session with no `close` record as incomplete, in a line
  of its own and in the summary (`1 incomplete session`). That alone keeps
  exit code 0, because a host that ends without `close` leaves the same
  picture. A session removed whole still leaves no trace; SAFETY_CONTRACT
  S19/N14, KNOWN_ISSUES and `audit.rs` now say so.
- **A paced `--replay` slept for whatever `t_mono_ns` said.** A forged
  `1e300` hung it, and a real hour of idle time took an hour to replay. Each
  wait is now at most the program's `min_period`, which gives the same
  verdict as any longer wait, and the steps after a long gap keep their
  logged spacing.
- **`--replay` counted printed steps again in "... and N more differing
  steps"** when the open differed. The count is now only what was not shown.
- **The CLI panicked (exit 101) on an argument that is not UTF-8.** It is now
  a usage error, exit 64; binaries built with `--compile` do the same. A bad
  `--rounds` value no longer says it expects "nan/inf".
- **The `hun_run_json` fallback reply had fewer keys.** For a NULL source,
  invalid UTF-8 or a caught panic it now has `motors_exact` and
  `reject_reasons` like every other reply.
- **`examples/c_abi_consumer.py` never freed the strings it got.** It now
  reads each reply with `ctypes.string_at` and releases it with
  `hun_free_string`, as a C host must.

## [0.10.0] - 2026-12-18
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety. MINOR bump: new syntax (`min_period:`, D67) and a
new field in the typed API (D69). Programs that do not use `min_period:`
behave as before; program files still start with `hun 0`. One change
breaks a host at compile time: `StepReport` is now `#[non_exhaustive]`,
so a host that built a `StepReport` value itself must stop doing so.
This release fixes an S5 bug present in v0.9.0 and earlier (see Fixed).

### Added
- **`min_period:` lets HUN time session steps itself (D67).** A robot may
  declare `min_period: 0.018s` after `ratelimits:` (at most 3600s). In a
  `Session` (the typed API, the C ABI session functions and the ROS 2
  bridge), a step that starts sooner than that after the previous step that
  ran is rejected: the round does not run, no joint is commanded, every
  motor keeps its value (also under `hold: zero`) and the reject is
  counted. With it, the fastest a joint can move is its cap
  divided by `min_period`, however fast the host loops (SAFETY_CONTRACT
  S17, N9). `SafetyCore::min_period()` returns the declared value. The CLI
  and compiled binaries ignore it. Programs without it behave as before.
- **`StepReport::outcomes` says per joint what each step did (D69).** Each
  declared joint gets `Commanded { from_ai }`, `Held { reason }`,
  `Rejected { reason }` or `Unchanged`, so a hold for a missing sensor is
  no longer read as an applied AI target from an `Accepted` verdict
  (SAFETY_CONTRACT S18, N11). The ROS 2 bridge's `step` reply has the same
  list as `outcomes`. `Verdict` does not change. `StepReport` and
  `JointOutcome` are now `#[non_exhaustive]`: a host that built a
  `StepReport` value itself no longer compiles, and later fields will not
  break hosts again.
- **Cube robot demo, `examples/cube_robot` (simulation).** A six-face cube
  robot with 11 seeded fault scenarios runs the same faults through no
  guard, a hand-written Rust guard with the same intent, and a HUN program
  through `hun_interp::safety`, and reports what each lets through. No
  hardware, no AI calls, no new dependency.
- **Docs check in the gate.** `scripts/check_docs.py` (run by
  `scripts/gate_extra.py` and CI) fails when README, the website, ROADMAP,
  KNOWN_ISSUES or SAFETY_CONTRACT name another version than `Cargo.toml`,
  or claim more tests than `cargo test` lists.

### Changed
- **License: MIT OR Apache-2.0 (D66).** From this release HUN is dual
  licensed, as most Rust projects are: users pick either license. `LICENSE`
  is now `LICENSE-MIT` (same text, same copyright line) next to a new
  `LICENSE-APACHE`, and both crates declare `license = "MIT OR Apache-2.0"`.
  Releases up to and including v0.9.0 stay MIT only.
- **A typed safety step goes to the session worker once, not twice.**
  `SafetyController::step` now gets the round and the exact motor map in
  one message and skips string formatting the typed API never reads; a
  user fn call no longer clones the fn body. Results are the same
  (`tests/safety_step_commands.rs`); see `docs/BENCHMARKS.md` for times.

### Fixed
- **An AI value could drive another joint after a second `guard` (S5).**
  Since D38.2 `guard` marked a joint as AI-driven when the guard ran, not
  when `set` applied the value. Guarding a plain value for the same joint
  after an AI one, or a second `set` that was rejected, cleared the mark
  while the joint still held the AI value. The joint then read back as
  plain, and that value could pass `guard` for another joint. Now the mark
  travels with the value and `set` applies it, in both the interpreter and
  compiled binaries. Found in code review of D69.
- **Memory no longer grows with every consumed AI proposal (D68).** The
  record that enforces consume-once (SAFETY_CONTRACT S6) is emptied at the
  start of each round, and any AI value from an earlier round counts as
  spent. No program can carry one across rounds, so behaviour is
  unchanged. The ROS 2 bridge with 3 proposals per step now stays at about
  3 MB over 1,000,000 steps (it reached 108 MB at 400,000 steps on v0.9.0),
  and 100,000 rounds of `mujoco_pick3` peak at 2.9 MiB instead of 34.6 MiB,
  the same as `arm3_sensor`, which has no AI.

## [0.9.0] - 2026-12-18
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety. MINOR bump: a new Rust API (D61), and C ABI and
Session behaviour changes a host can observe (D61, D63, D64, D65). No HUN
program changes meaning; program files still start with `hun 0`.

### Changes a host can observe
- **Every Session seed is checked against its joint's limits (D61).** Before,
  only rate-limited joints were checked. A seed must now name a declared
  joint, be finite and lie inside its limits, or it is refused at `Session::open` / `hun_session_open`, with the reason.
- **`hold` and `reject_reasons` of a Session step cover that step only
  (D63).** A host that wants the whole history must keep its own log. The
  `rejects` and `overruns` counters stay cumulative.
- **C ABI session handles are opaque values (D64).** They are no longer
  small integers; treat them as opaque pointers, as `include/hun.h` says.
- **A Session gets a fresh fuel budget every step (D65).** Long sessions no
  longer trap after a fixed amount of work; a runaway step still traps. The
  CLI and `run_source` keep one budget per run.

### Added
- **Typed Rust library API, `hun_interp::safety` (D61).** `SafetyCore::load`
  runs the compile gate and lists the program's joints, limits, rate caps,
  sensors and hold policy. `SafetyController::step` takes AI proposals and
  sensor readings and returns a `Verdict` (`Accepted`, `Rejected`, `Held`)
  plus the exact motor commands the host may send. A NaN or infinite sensor
  reading counts as Missing in this API. Example: `cargo run --example
  safety_layer`.
- **ROS 2 safety node demo (D62), in `integrations/ros2/`.** A small bridge
  binary (`hun-ros2-bridge`, its own crate) serves the D61 API over stdin
  and stdout. An rclpy node puts HUN between an AI planner and a simulated
  3-joint arm. `python3 integrations/ros2/python/run_demo.py --check` runs
  the same loop without ROS and checks that NaN, out-of-range and over-cap
  targets and missing or NaN sensors never move the arm unsafely. The ROS 2
  steps for Humble and Jazzy are documented but were not run here.
- `tests/fault_injection.rs` (issue #55): 24 tests feeding sessions sensor
  dropouts, NaN/Inf, stale and flipped values, overruns, malformed AI input
  and C ABI misuse. Fault matrix and findings in `docs/FAULT_INJECTION.md`.
- `benches/hun_bench.rs` and `scripts/bench.py` (issue #53): std-only,
  reproducible benchmarks that record the machine they ran on. Results and
  their limits in `docs/BENCHMARKS.md`.

### Fixed
- `Session::open` (and `hun_session_open`) accepted a seed outside the
  limits of a joint without `ratelimits`, then reported it as a motor value
  that never passed `guard`. Every seed must now name a declared joint, be
  finite and lie inside the joint's limits (D61).
- `Session::open` parsed on the host thread and could overflow a 512 KiB
  stack at the documented expression limit; the gate now runs on the
  interpreter's 64 MiB worker, as `run_source` already did (D61).
- **Session steps report only their own HOLD events and reject reasons
  (D63).** `hold` used to list every HOLD since the session opened, and
  `reject_reasons` kept stale entries; per-step cost grew with session age.
  Counters (`rejects`, `overruns`) are still cumulative.
- **C ABI handles are no longer small integers (D64).** The first session's
  handle was `0x1`, so a host passing `1` by mistake stepped or closed a
  real session. Handles are now masked with a per-process key.
- **Long sessions no longer run out of fuel (D65).** Fuel was counted over
  a session's whole life, so every session trapped after a fixed amount of
  work. Each step now gets its own budget; a runaway step still traps. The
  CLI and `run_source` are unchanged.

### Changed
- **README, website and brand assets (presentation only; no language,
  test or gate change).** New mark (two rails joined only by a valve: the
  guard), wordmark, hero banner, social preview and diagrams
  (`assets/diagrams/trust-boundary.svg` replaces `safety-pipeline.svg`).
  Colors carry meaning across all of them: amber = Untrusted AI value,
  cyan = guarded path, red = reject. README rewritten around verified
  v0.8.0 output; stale example outputs and test counts corrected (103
  tests at `e946c61`). `docs/index.html` rebuilt as a dependency-free
  single page; GitHub Pages serves only `docs/`, so the diagrams it uses
  are copied into `docs/assets/` and must be re-copied when the originals change.

## [0.8.0] - 2026-12-18
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety. MINOR bump because of the D53 language change below.

### Breaking changes (language semantics, D53; approved by the owner 2026-12-18)
- **An AI value can no longer steer another joint through control flow.**
  A comparison on an unwrapped proposal yields a plain `bool` (D35.2),
  and `if`/`for` could launder it: `for i in 0..<400 { if o > x { x = x +
  0.01rad } }` copied the shoulder proposal onto elbow to 0.01rad with
  outcome ok. The HIR compile gate now tracks implicit AI origins
  (conditions, bools/counters derived from AI values, early
  `return`/`break`, user-fn calls, joint readbacks across rounds) and
  rejects `set B` that depends on joint A's proposal. Same-joint range
  checks still compile. Residual channels documented: `present`,
  `guarded_ok`, `overruns()`. Every `.hun` file in the repo keeps its
  `--check` verdict. Test: `ai_value_cannot_steer_another_joint_through_control_flow`.
  A program that used one joint's AI value to steer another no longer
  compiles. The file header stays `hun 0`: such a program already broke
  invariant 3 (DECISIONS D53).

### Added
- **`scripts/gate.sh` and `scripts/preflight.sh` (D56):** the project gate
  and the frozen-file guard for Linux/macOS, with the same checks and pass
  rule as the Windows-only `scripts/gate.cmd` and `scripts/preflight.cmd`
  (which stay frozen and unchanged). New CI job `gate-linux` runs the gate
  on ubuntu-latest; the Windows `safety-gates` job is unchanged.
- **macOS arm64 evidence (D58).** New workflow
  `.github/workflows/macos-arm64.yml` (weekly and on demand) cross-builds
  arm64 and universal binaries on macos-15-intel and runs the gate, the
  test suite, `m5_diff` and the differential fuzz natively on an arm64
  runner. `release.yml` is unchanged: release assets are still
  macOS x86-64.

### Fixed
- **A trap inside a user fn keeps its own reason and line (D57).** When
  `to_int`, i32 overflow or a runtime division by zero trapped inside a fn
  called from an expression (`guard(f(x), j)`, `f(x) + 0.0rad`, `f(x) >
  ...`), the follow-on error from the caller replaced the trap reason
  (`guard received non-numeric value` instead of `line 7: to_int failed
  for 0.5`). Outcome, exit code, motors and HOLD were already right; the
  trap evidence now names the first cause, in the interpreter and in
  compiled binaries alike. Test: `trap_inside_fn_keeps_its_own_reason_in_any_expression`.
- **`--compile` builds nested i32 arithmetic (D57).** `(0 - (2 + n))`
  transpiled to two nested `&mut ctx` borrows and rustc refused it
  (E0499). Operands are now bound first. Test: `compiled_nested_i32_arithmetic_builds`.
- **Wider differential fuzz (`scripts/diff_fuzz.py`).** The generator now
  also emits i32 arithmetic, runtime division, `to_int`, `isfinite`, `||`,
  `==`/`!=`, unit products, `to_rad`, joint read-backs, `guarded_ok`,
  multi-value `print`, `hold: zero` and `ratelimits`; both bugs above came
  from its first run.
- **`return` nested inside `if`/`for` in a user fn now returns (D54).**
  The interpreter only honoured a top-level `return` in a fn body; a
  nested one evaluated its value, dropped it, and execution fell through
  to the following statements, including `set` (a motor command the
  program meant to skip still ran). `fn pick(b: bool) -> rad { if b {
  return 1.0rad } return 0.0rad }` gave `pick(true) = 0.00rad`. The
  transpiled binary (`--compile`) already returned correctly, so the two
  engines silently diverged (S14). Programs that never return from
  inside a block are unaffected (top-level returns keep the same code
  path and fuel accounting). Tests: `nested_return_in_user_fn_returns_and_stops`,
  `compiled_matches_interpreter_nested_fn_return`.
- **`--compile` now accepts programs that reassign a fn parameter (D55).**
  The interpreter treats a parameter as an ordinary variable (SPEC
  section 7), so `fn clamp1(x: rad) -> rad { if x > 1.0rad { x = 1.0rad }
  return x }` runs, but the generated Rust bound parameters immutably:
  `--compile` exited 0 and rustc then failed with E0594. Parameters are
  now emitted `mut`. Found by a differential fuzzer (interpreter vs
  compiled binary on generated programs with user fns). Test:
  `compiled_matches_interpreter_fn_param_assign`.

## [0.7.0] - 2026-12-17
Alpha (0.x): interpreter and simulation evidence only; not hard real-time,
not hardware safety.

### Safety / Security
- **C ABI: no use-after-free when a session is stepped and closed from
  two threads (PR #36).** `hun_session_step` used to drop the registry
  lock and then dereference a raw session pointer that a concurrent
  `hun_session_close` could free. Sessions are now reference-counted
  (`Arc<Mutex<Session>>`): a step that is already running completes,
  later steps on the closed handle trap (`unknown or closed session
  handle`). Proven with Miri (Undefined Behavior at `Box::from_raw`
  before, clean after). Two raw-pointer `unsafe` blocks removed; no new
  `unsafe`.
- **Threading contract documented** in `include/hun.h`: calls on one
  handle may come from any thread and are serialized internally.
  This is a C ABI behaviour guarantee, hence the minor version bump.

### Tests (evidence for existing behaviour; no behaviour change)
- M6 M2: `Session::open` refuses NaN/±inf seeds (Rust + C ABI) (PR #31).
- M6 L4: `sense` outside reflex and `propose` outside think are
  compile errors, directly and through user-fn chains (PR #32).
- M6 P1/P2: deg/mm sensors drive joints at full precision
  (`motors_exact`); an out-of-limit converted sensor value rejects only
  that joint (PR #37).

### Docs / project
- MODEL_PATH criteria approved with corrected tolerances (D50, PR #30).
- LICENSE restored to the canonical MIT text so GitHub detects it (PR #34).
- README stale claims fixed; `docs/RELEASING.md`, release-notes
  template and `CODE_OF_CONDUCT.md` added (PRs #33, #35).

## [0.6.2] - 2026-12-15
- **Reject reasons now name the true mechanism (D42).** Re-guarding an
  already-spent unwrapped AI value against its OWN joint (one proposal
  used for two `set`s of the same joint) is now rejected as
  `already spent … consume once per proposal [hint: …]` instead of the
  misleading `carries another joint's AI origin`. The cross-joint
  reason is unchanged (now naming the source joint + hint). Behaviour
  is otherwise identical: first command wins, and one proposal still
  commands once — compute the final value before the single `set`, or
  wait for the next round's proposal (SPEC §6, AUTHOR_GUIDE §8b).
  The consume-once rule itself is unchanged.
- **`Session::open` refuses out-of-limits seeds (D42).** A finite seed
  for a ratelimited joint must lie inside that joint's `limits:`
  (boundary inclusive); e.g. seed 100rad against ±3rad limits now
  fails at open with the joint, value and limits named, instead of
  opening a session whose every later command rejects. Applies to
  `Session::open` and the C ABI `hun_session_open` (NULL handle).
- **Cargo.lock version hygiene (D42).** `Cargo.lock` now always states
  the same `hun-interp` version as `Cargo.toml` (v0.6.1 shipped a stale
  0.4.4 lock); `scripts\gate.cmd`, CI and the release gate fail if they
  disagree.

## [0.6.1] - 2026-12-15
- Observability (DECISIONS D41): `--json` gains `motors_exact`
  (full-precision commanded values, e.g. `0.0527m`; schema-v1
  `motors` stays 2dp) and `reject_reasons` (one reason per guard
  reject, also `REJECT_REASON` lines in text mode). Guard/limits
  always judge full precision; compiled binaries match.
- Same-joint re-command in one round is never silent: recorded as
  `MULTI_SET …` for deliberate plain sequences, and rejected
  (first command wins) when the source crosses (AI vs plain).
- Proposal-through-fn errors now carry a `[hint:]` with the inline
  fix. No existing test/expected/gate files changed in meaning.

## [0.6.0] - 2026-12-15
- Session API (DECISIONS D40): `Session::open/step/close` in Rust and
  `hun_session_open/step/close` in the C ABI compile a program once
  and keep safety state (motors, per-round rate anchors + path
  travel, hold, origins, proposals, counters) across steps. Opening
  requires a finite seed from real state for every ratelimited
  joint (refused otherwise). After a trap the session locks.
  `hun_run_json`/`run_source` are unchanged and remain stateless per
  call (documented in SAFETY_CONTRACT N8). MuJoCo demo now drives one
  session end-to-end and reports step-time p50/p99/max (measured
  wall-clock, not a real-time guarantee).
- Includes D39 (hold:zero ratelimit carve-out) already released in
  v0.5.1.

## [0.5.1] - 2026-12-15
- Security fix (behavior change, DECISIONS D39): under `hold: zero`,
  a joint with `ratelimits` now KEEPS its last guarded value on
  guard-reject, trap and missing-sensor events instead of being
  zeroed. Zeroing was itself a motor command that bypassed the rate
  cap (e.g. capped at 0.1rad, reject after 2.0rad jumped the joint
  straight to 0). Joints without `ratelimits` still zero under
  `hold: zero`. Interpreter and transpiled binaries mirror this.
  **Note: v0.5.0 and earlier could bypass rate limits through this
  hold path** — upgrade if you rely on `ratelimits` + `hold: zero`.
- Includes D38 guard fixes and D36/D37 codegen/gate work already on
  main since v0.5.0 (per-round path-travel ratelimit, AI-readback
  provenance, consume-once copies).

## [0.5.0] - 2026-12-14
- Author-first-run fixes (DECISIONS D35; folds in the CI-only v0.4.2
  evidence): lexer accepts a leading
  UTF-8 BOM; unwrapped proposals may be compared against same-unit
  values (range-check before guard) with fix hints in the error;
  SPEC now states the comparison operators and NaN/inf semantics and
  the fail-closed `isfinite(x)` probe; checked `deg`/`mm` units with
  `to_rad`/`to_deg`/`to_m`/`to_mm` as the only conversions; bare joint
  reads are current-value-or-Missing (`present(<joint>)`, bare use is
  a compile error); new `AUTHOR_GUIDE.md` (examples machine-tested);
  motor listings in joint declaration order everywhere; new
  `--json` measurement harness `scripts/measure_v2.py` with frozen
  hashes, per-task injection tables, anti-vacuous validation and
  mutation self-tests. Blind single-shot measurement (10 fresh tasks,
  21 injected cases, same author/model both arms): HUN 10/10
  (silent 0, caught 0, 870 tokens) = Python 10/10 (silent 0, caught 0,
  3890 tokens) — raw numbers only, no superiority claim.

## [0.4.4] - 2026-12-14
- M5 slice 1 CLI surfaces: compiled binaries now match the
  interpreter command-line contract — `--version` tracks Cargo.toml
  (embedded at transpile time), `--help` mirrors the interpreter,
  `--check` validates without executing, `--fmt` reprints without
  executing, unreadable program path exits 66, bad flag values and
  no-args exit 64. Differential test:
  `compiled_matches_interpreter_cli_surfaces`. Contract note: a
  compiled binary is specialised to its source program (which passed
  the HIR gate at `--compile` time); `--check` on it validates that
  embedded program, it does not re-gate arbitrary argv files.

## [0.4.3] - 2026-12-14
- M5 slice 1: text-mode differential. Compiled binaries now proven
  byte-identical to the interpreter in default human-readable mode
  too (lines, decision token, stderr summary, exit code), not only
  `--json`. One documented divergence: the ok-with-no-prints motor
  listing order (interpreter iterates a HashMap; compiled binaries
  print in joint declaration order) — sets of lines are identical.
  Test: `compiled_matches_interpreter_in_text_mode`.

## [0.4.2] - 2026-12-14
- CI evidence (no interpreter/codegen change): additive
  `m5-differential-linux` and `m5-differential-macos` jobs run the
  full transpiler differential (177 programs + CLI args) with the
  runner rustc, so generated code is execution-proven off Windows
  (Linux + macOS) under DECISIONS D34. Existing CI criteria unchanged.

## [0.4.1] - 2026-12-14
- M5 slice 1 hardening: differential corpus widened from 67 to 177
  programs (adds adversarial/guard-probes, hun-poc, poc-userfn,
  redteam-b44, redteam-m4, stack3) plus exact CI CLI-argument forms
  (`--rounds/--ai/--sensor`). Found and fixed at the root: user-fn
  bodies containing `set` (closure return-type mismatch), trap
  mid-block must stop later statements (motors must not move after
  a trap), and NaN/inf literals must lower as `Val::F`, not bare f64.

## [0.4.0] - 2026-12-14
- M5 slice 1 (D34): `--compile <out.rs>` transpiles a HIR-gated program
  to self-contained Rust (std only, no LLVM); `rustc -O` output is
  byte-identical in `--json` outcome to the interpreter on all 67
  corpus programs (examples + safety-tests + safety-tests-v2,
  including reject/trap/compile_error agreement). Differential test:
  `tests/m5_diff.rs`. Also fixes the m4 red-team breach 35 follow-up
  surface in codegen (unwrap outside present() stays compile_error)
  and mirrors multi-reflex first-only semantics exactly.
- Interpreter unchanged; AST checker/HIR gate not removed.

## [0.3.7] - 2026-12-14
- Public-release hygiene: README/docs/numbers reconciled with the measured
  state (D33 M3 result stated as a tie with Python on AI-authored problems
  in language scope, not as superiority); release workflow now runs
  `cargo test` + `scripts/gate_suites.py` on Linux with the Rust version
  pinned to `rust-version` in `Cargo.toml` before building any asset
  (a red gate publishes nothing); personal machine path removed from
  `adversarial/redteam-b44/REPORT.md`.
- Includes `hermes/long-term` work since v0.3.6 (D26–D33): sensor-Missing
  hold semantics, `kg/s`/`N/s` rates + dimensionless joints, `m/s2`/`rad/s2`
  quotients, multi-arg `print`, `for A..<B`, lexer `rad/s2` fix,
  `X/(X/Y)` quotients, runtime-error traps, and removal of tracked
  `baseline-*` raw outputs from the repo root (they live in `_internal/`).

## [0.3.6] - 2026-12-13
- M4 evolution loop (`scripts/evolution_loop.py`): propose a gate-breaking
  mutation → measure with the real test suite on a scratch tree →
  accept/reject by a rule frozen (SHA-256) before the run; judge drift
  voids verdicts. First round: 5/5 proposals killed, 0 survivors
  (`evolution/README.md`). Also added D25 ordering asserts the loop
  exposed (legacychannel closed while a provider is present).
- Host `AiProvider` seam (D25, ROADMAP #4): Rust hosts can plug a real
  answerer for `ai("...")` via `checker::AiProvider` +
  `run_source_with_provider`. The interpreter consults it once per
  executed `propose`, and the answer still enters ONLY as an
  `UntrustedVal` proposal (present → unwrap → guard decides); `None`
  means Missing (D17). With a provider present the legacy `ai:<joint>`
  channel is not consulted; without one, behavior is unchanged (CLI and
  C ABI untouched). No HTTP/LLM/key in this repo — a real model backend
  is host code. Test: `ai_provider_answers_through_proposal_path_only`.
- K-02/D24: an unwrapped proposal value may now be scaled by a
  dimensionless factor (`*`/`/`) while keeping its origin joint
  (`F64P(unit, origin)`) — mirror of the D21 `+`/`-` provenance carry in
  the AST checker, HIR `binop_violations`, HIR `ty_of`, and a structural
  walk at the HIR set-site (`scale_walk` + `var_origins` alias tracking)
  so a mislabelled plain claim on a proposal operand is still rejected.
  Proposal×proposal, dividing by a proposal, and scaling by a physical
  quantity remain `compile_error`. Test:
  `proposal_dimensionless_scale_keeps_origin` (incl. HIR mutation).
  Additive only: previously-valid programs are unaffected; programs that
  were `compile_error` for scaling a proposal now run through `guard`
  as usual.
- Repository cleanup: internal logs, audits and experiment outputs are no longer published; `hun-poc/`, `poc-userfn/` moved under `adversarial/`; `fuzz-smoke.py` moved to `scripts/`.
- Docs: SPEC matches the interpreter and marks what is incomplete; new known issue K-01 (`hold: zero` is ignored).

## [0.3.2] - 2026-12-13

### Fixed
- `print(unknownvar)` was a silent `ok` with an empty line; HIR now rejects
  undeclared variable names fail-closed with `compile_error` (rc=2) (B74).
- B72 CLI test moved to `tests/cli_numeric.rs`: cargo only sets
  `CARGO_BIN_EXE_*` for integration tests, so CI had been red on fresh
  checkouts since B72 while local runs stayed green; CI green again (B75).

### Changed
- SPEC consolidation: `SPEC-v0.md`/`v0.1`/`v0.2` archived to `docs/archive/`
  (content untouched); `SPEC.md` is the single canonical spec (B76).
- Fresh-authoring round 7 measured with `scripts/measure_open.py`:
  HUN kind-level 18/20, Python strict 17/20 (different criteria, D10) (B73).

### Known limitations (unchanged)
- Same as 0.3.1: workspace r < ~0.23 m out of reach (fail-closed STOP),
  `ai()` still a harness stub (fail-closed, D17).

## [0.3.1] - 2026-12-13

### Fixed
- `ai()` stub no longer invents 0.0: a proposal with no provider value is
  Missing (motor does not move) instead of a silent 0.00 rad that looked
  like a real AI answer (DECISIONS D17).
- `--version` / `--help` now take the version from Cargo.toml
  (`env!("CARGO_PKG_VERSION")`) instead of a hardcoded 0.2.0, with a
  regression test that re-reads Cargo.toml so it cannot drift again.
- Release `.sha256` files now name the artifact bare (no `dist/` prefix),
  so `sha256sum -c` works next to the downloaded file.

### Added
- `scripts/gate.cmd` project gate (owner-confirmed release condition):
  sets project-local CARGO_HOME/RUSTUP_HOME, then requires `cargo test`
  to pass AND both safety suites (60 files) to match `expected/*.json`
  outcome kind + exit code. Gate result is recorded in release notes.

### Known limitations (unchanged)
- Same as 0.3.0: workspace r < ~0.23 m out of reach (fail-closed STOP),
  servo gains 2x not swept, `ai()` still a harness stub (now fail-closed).

## [0.3.0] - 2026-12-13

### Added
- Independent spec-only red-team suite `adversarial/redteam-b44/` (18 probes
  with pre-registered predictions); found and closed a real breach:
  user-fn return laundering of AI proposals (`fn claim() -> rad { return
  unwrap_untrusted(proposal_x) }` driving another joint) — now rejected in
  both the AST checker and the HIR gate (B44).
- Property harness extended to invariant I11 covering that shape
  (1,500 structured random programs, 0 violations — `scripts/property_smoke.py`).
- pick3 (base rotation + 3D IK) friction demo passing across the measured
  workspace: 13/13 positions, weld 13/13, every waypoint through the HUN
  guard (`demo/mujoco_pick3.py`, `scripts/mujoco_pick3_seeds.py`).
- Adaptive via/lift heights for near-base targets (elbow-angle analytic
  boundary) and stiffer shoulder/elbow servos (2x gains, disclosed in the
  demo docstring) — measured, not tuned to the pass criterion
  (lift > 0.05 m unchanged).

### Changed
- Typed-HIR remains the sole compile gate (since B23/D15); think-overrun
  policy decided for v0: counted, never traps (D16).

### Known limitations (measured, not hidden)
- Workspace r < ~0.23 m is out of reach at grasp height (elbow needs
  > 2.40 rad) — fail-closed STOP, by design.
- Servo gains are a single-probe choice (2x), not swept.
- `ai()` is still a harness stub (injected values / 0.0), not an LLM.

## [0.3.3] - 2026-12-13

### Added
- `--fmt` CLI mode: reprints a parsed program in canonical form without
  executing it (round-trip verified on the full example/safety corpus) (B84).
- `--check` CLI mode: validates parse+HIR gate only and never executes the
  program (exit 0 `CHECK OK` / exit 2 `COMPILE_ERROR`, `--json` compatible) (B82).

### Changed
- Compile-error messages now carry a one-line fix hint for the common rules
  (guard unit mismatch, missing deadline, unguarded set, unknown name/call);
  outcome and exit codes unchanged (B83).

### Fixed
- C ABI `parse_kv` no longer turns garbage values into a silent 0.0
  (mirrors the CLI B72 fail-closed behavior) (B80).

## [Unreleased]

### Fixed (2026-12-14, 2)
- **Runtime errors were silently discarded** — a run that hit a decidable-only-at-runtime
  defect printed part of its output and still reported `ok` / rc=0, violating
  AGENTS invariant 7 ("anything unclear fails closed: compile error, reject or trap").
  Reachable example: `if present(proposal_j) { ... unwrap_untrusted(proposal_j) ... unwrap_untrusted(proposal_j) ... }`
  — the second unwrap finds the proposal already consumed (§6 use-once) and raised an
  interpreter error that `run_main` / `run_round` dropped with `let _ =`. Those drivers
  now convert the error into a controlled trap+HOLD (`runtime error in <mode>: line N: ...`),
  so the CLI prints `TRAP` (rc=4) with HOLD evidence instead of a truncated `OK`.
  Regression test: `runtime_error_traps_instead_of_silently_truncating` (RED: outcome `ok`,
  lines `["1","FIRST"]`; GREEN: `trap`, rc=4, motor held at the last guarded value).
  Safety suites unchanged (60/60) — no corpus program depended on the swallow.


- **Proposal use-once was bypassable through an alias** (SPEC §6: "A proposal is cleared once used (single use)").
  `unwrap_untrusted` cleared the queue entry only when its argument was
  spelled `proposal_<joint>`; the SPEC's own example form
  (`let raw = proposal_shoulder` → `unwrap_untrusted(raw)`) left the
  proposal queued, so `present(proposal_j)` stayed true after the joint
  had been commanded and the same answer could drive the joint again.
  The runtime now consumes by the value's **origin joint** (the `sj`
  field of `UntrustedVal`), which covers both spellings. Regression test:
  `proposal_is_consumed_once_even_through_an_alias` (RED first: alias
  path printed `STILL_PRESENT`, direct path `CONSUMED`). Gate on the
  fix: 48 lib + 1 bin + 7 integration, safety suites 60/60.
- **`Token.col` was a file offset, not a column** (B86 regression).
  `line_start` was never advanced at `\n`, so every `line:col` in a
  parse error after line 1 reported the character position in the whole
  file. One-line root-cause fix plus unit test
  `lexer::tests::column_is_per_line_not_file_offset` (RED: expected 3,
  got 19). HIR-gate errors remain line-only (documented limitation).
- Compiler warnings cleared (build now warning-free): unused
  `check_program` imports (lib/bin), unused `HExprKind` import in a test,
  unreachable match arm in `hir::effect_violations`, dead nested fn
  `unwrap_leaf_origin` (superseded by `scale_walk::leaf_origin`), and a
  doc comment on `thread_local!` that rustdoc cannot attach.

### Added (B87, 2026-12-13)
- New base unit `kg` (mass) and derived `m/s2` (acceleration) with F=ma
  dimension rules (`kg*m/s2 = N`, `N/kg = m/s2`); purely additive, existing
  programs unchanged (DECISIONS D20).


### Added (B86, 2026-12-13)
- Parse-error messages now carry `line:col` (1-based column from the token
  stream); HIR-gate errors remain line-only until AST nodes carry columns.


### Added (B82–B84, 2026-12-13)

### Fixed (B73–B76, 2026-12-13, branch hermes/long-term)
- HIR now rejects undeclared variable names fail-closed: `print(unknownvar)`
  was a silent `ok` with an empty line (B74).
- B72 CLI test moved to `tests/cli_numeric.rs`: cargo only sets
  `CARGO_BIN_EXE_*` for integration tests, so CI had been red on fresh
  checkouts since B72 while local runs stayed green; CI green again (B75).

### Changed (B73–B76)
- SPEC consolidation: `SPEC-v0.md`/`v0.1`/`v0.2` archived to `docs/archive/`
  (content untouched); `SPEC.md` is the single canonical spec (B76).
- Fresh-authoring round 7 measured with `scripts/measure_open.py`:
  HUN kind-level 18/20, Python strict 17/20 (different criteria, D10) (B73).

### Changed (B23–B31, 2026-12-13, branch hermes/long-term)
- Typed-HIR is now the sole compile gate (AST checker removed from the
  pipeline, code kept for differential/rollback — DECISIONS D15).
  Evidence: dual-layer mutation 5/5 killed, no-AST experiment 0 leaks,
  differential green multiple rounds.
- CI now also triggers on `hermes/long-term` (was main-only).
- MuJoCo: multi-position measured (friction 5/5, median +0.066 m);
  Y-axis negative control (friction 0/4 off-plane — planar arm);
  pick3 base-rotation demo in progress (trajectory not yet passing).
- Property harness: 1,200 structured random programs, 0 invariant
  violations (`scripts/property_smoke.py`).


### Known limitations (measured, not hidden)
- Friction grasp is parameter-sensitive (grip 0.02 + ramped lift measured
  twice at +0.066 m; stronger pinch squeezes the cube out). Weld mode
  (+0.184 m) remains the robust default; both are disclosed in
  `demo/mujoco_pick2.py`.
- GitHub Pages needs a one-time manual enable (Settings → Pages → GitHub
  Actions); the workflow token cannot create the site. See README
  "Documentation & deployment".

## [0.2.0] - 2026-12-12

### Added
- Multi-platform release workflow (Windows/Linux/macOS x86-64 binaries + SHA-256).
- GitHub Pages docs site source (`docs/index.html`) + Pages workflow.
- MuJoCo demo slice 2: vertical IK descent, symmetric tendon pinch, weld
  grasp lift (+0.236 m measured), with storyboard render (`demo/pick2_sheet.png`,
  regenerable via `demo/render_pick2.py`).

### Changed
- README: demo picture, deployment section.

## [0.1.0] - 2026-12-12

### Added
- HUN language v0.2: lexer, parser, unit/safety checker, interpreter (Rust, std only).
- Safety-first core: units as types, `guard()` as the only motor path,
  `Untrusted<T>` AI proposals, HOLD-on-stop, reflex/think split.
- Two independent safety suites (dangerous 20 rejected, safe 10 accepted each).
- MuJoCo bridge slice 1 (`demo/mujoco_pick.py`).
- CI safety gates on GitHub Actions. MIT license.

## B75/B76 (2026-12-13)

- B75: moved the B72 CLI tests to tests/cli_numeric.rs (integration test), because cargo sets CARGO_BIN_EXE only there. CI had been red on a fresh checkout since B72 while local runs were green; CI is now green (run 49111321834)
- B76: SPEC consolidation: SPEC-v0/v0.1/v0.2 moved to docs/archive/ (git mv, content unchanged); SPEC.md is the single canonical version

## B73/B74 (2026-12-13)

- B73: repeated fresh-authoring measurement, round 7, through scripts/measure_open.py: HUN kind-level 18/20, Python strict 17/20 (different criteria levels per D10, so they cannot be compared directly). Raw results in baseline-hun-b73/ + baseline-py-b73/. HUN misses were o08 (missing has no kind, D10) and o18 (1 round does not reach the trap; a separate run with --rounds 12 really traps). Semantic evidence by injection: o15 reject rc=3, o16 motors {shoulder: 0.50rad} as expected
- B74: fixed the bug where print(unknownvar) silently gave ok (recorded since B64): HIR walk_expr checks for undeclared Var names -> compile_error rc=2; RED test undeclared_variable_is_compile_error_not_silent_ok; cargo test 42/42 in both debug and release, gate 60/60
