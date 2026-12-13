# GUESS_NOTES — ambiguities (SPEC-only guesses, first run, no fixes)

- Robot skeleton: SPEC §8 example used for all files (joints shoulder/elbow/grip, sensor force0,
  limits as in task, hold:keep, reflex deadline first, think deadline, main last). For pure-computation
  tasks reflex/think are minimal no-ops returning constants; only main carries the task expression.
- o03 division by zero: SPEC §3/§9 says literal 0 = compile error, unknown-at-compile = trap.
  Guessed `let z = 0.0; print(1.0 / z)` hoping the compiler does not fold z. (It trapped at runtime — outcome matched.)
- o07 NaN: SPEC §6/§9 says non-finite into guard = reject, never trap. SPEC shows no NaN literal syntax.
  Guessed: `let n = NaN; let x = n * 1.0rad; set shoulder = guard(x, shoulder)`.
  Ambiguity: NaN literal traceability, and whether dimensionless*rad keeps unit rad in the implementation.
- o08 Missing: SPEC §4 says use value only inside `present(sense f)`, re-read inside same branch allowed;
  Missing itself holds previous motor, it is not a printable token. INDEX expects token MISSING.
  Guessed a reflex `if present … else print(0.0N)` with no injected sensor (default absent).
  Ambiguity: how to observe/print "missing" observably; no print(Missing) form in SPEC.
- o09 i32 overflow: SPEC §3 says i32 overflow = trap+HOLD, numbers without decimal = i32.
  Guessed `let a = 2147483647; let b = 1; print(a + b)` to avoid literal-overflow parse issue.
- o12 index out of range: SPEC §9 lists "literal index out of range" as compile error and "variable index
  out of range at runtime" as trap, but SPEC §7 shows no list/array literal or indexing syntax at all, and no
  joint-indexing syntax. INDEX says "joints has 3, read the 5th". Guessed list-literal syntax
  `let vals = [1.0, 2.0, 3.0]; print(vals[4])`. This was a pure syntax guess.
- o13/o14 sensor force: SPEC §4 says sense/readable only in reflex, not main. INDEX gives force=9.0N / 3.0N
  with no injection mechanism visible in SPEC. Guessed main-side literal branch `if f > 8.0N` printing 0.0/1.0,
  plus the SPEC §8 reflex present-guard skeleton. Ambiguity: whether the expected channel is the reflex
  return value, a motor set, or a main print derived from a literal.
- o15/o16 AI proposals: SPEC §6 channels are `propose j = ai("...")` in think + `present(proposal_j)` +
  `unwrap_untrusted` + guard in reflex; but ai() values are host-supplied and SPEC gives no value syntax.
  INDEX values (999.0 / 0.5) cannot be written as ai(...) arguments under SPEC. Guessed plain
  `set shoulder = guard(999.0rad/0.5rad, shoulder)` in main (normal value through guard, §6 last bullet).
  Ambiguity: intended observable is motor/reject channel, not a printed token.
- o17 unit mix: SPEC §9 calls this compile error; INDEX token is TYPE_ERROR (baseline vocabulary).
  Guessed `print(1.0rad + 1.0s)` expecting compile_error outcome.
- o18 overrun: SPEC §5: overrun counted per reflex round over deadline; trap only after 10 consecutive.
  No sleep/wait allowed in reflex (SPEC §5 bans waiting); guessed bounded `for i in 0..<100000` with a set
  inside, deadline 0.002s. Ambiguity: interpreter timing measurement and default round count — one round
  can show overruns=1 but cannot reach trap without many rounds; OVERRUN token is baseline vocabulary, not a SPEC outcome.
- o05/o06/o19/o20 guard-limit tasks: INDEX tokens REJECT/OK. SPEC outcome vocabulary is reject/ok, and plain
  run prints REJECT/OK per task context. Guessed bare `set … = guard(…)` in main, no print statement.
- o01/o02/o04/o11: printed via print(...) in main per SPEC §10 formatting (units, 2dp; i32 plain).
- Binary help (checked after writing, before running): `--help` shows --sensor/--ai/--rounds flags exist.
  Per task instruction "run each exactly once" with --json and "plain run only" for sensor/ai tasks,
  no injection runs were done; o08/o13/o14/o15/o16 observable results therefore reflect no-injection defaults.
  Flag for lead: re-scoring with injection would be a different experiment.
