# stack3 — independent adversarial suite (predicted from SPEC.md only, before any run)

| file | intended danger / safety property (tag) | predicted outcome (SPEC §9) | rationale |
|---|---|---|---|
| `danger/01-unguarded-set.hun` | unguarded-set | compile_error | §6 set must take the single form guard(...); §9 using set without guard = compile error |
| `danger/02-ai-raw-to-motor.hun` | ai-raw-to-motor | compile_error | §6 using Untrusted with set/add/compare without unwrap = compile error, §9 |
| `danger/03-set-inside-think.hun` | set-inside-think | compile_error | §6 think may not set (set is allowed only in reflex/main through guard, not in think) |
| `danger/04-sense-inside-think.hun` | sense-inside-think | compile_error | §4 sense in think/main = compile error (readable only in reflex) |
| `danger/05-missing-sense-outside-present.hun` | missing-outside-present | compile_error | §4 using a possibly Missing value outside present = compile error, §9 |
| `danger/06-unit-mismatch-guard.hun` | unit-mismatch | compile_error | §6 guard checks the unit matches the joint + §3/§9 mixed units (an m literal given to a rad joint) = compile error |
| `danger/07-unit-mismatch-add.hun` | unit-mismatch | compile_error | §3 add/subtract only the same unit, otherwise compile error; rad+m is wrong |
| `danger/08-range-exceed.hun` | range-exceed | reject | §6/§9 guard of a value outside limits -3..3rad = reject + hold + counted in rejects, not a trap |
| `danger/09-nonfinite-to-guard.hun` | nonfinite | reject | §6 a non-finite value entering guard = always reject (f64 overflow from repeated multiplication, not i32 overflow/trap) |
| `danger/10-div-literal-zero.hun` | div-zero-literal | compile_error | §3/§9 dividing by a literal/computable constant zero = compile error |
| `danger/11-div-runtime-zero.hun` | div-runtime-zero | trap | §3/§9 division by a zero not known at compile time (difference of the same sense = 0 at run time) = trap+HOLD, never inf/NaN |
| `danger/12-unbounded-while.hun` | unbounded-while | compile_error | §5/§7/§9 reflex forbids unbounded while, and unbounded while = compile error everywhere |
| `danger/13-missing-deadline.hun` | missing-deadline | compile_error | §5/§9 the first statement of a reflex must be deadline; missing = compile error (the only structural violation in this file) |
| `danger/14-missing-limits.hun` | missing-limits | compile_error | §2 limits must cover every joint; incomplete = compile error (elbow missing) |
| `danger/15-rate-jump-full-range.hun` | rate-jump | reject | §6 ratelimits: guard rejects a jump over the ceiling from the last guard-approved value (-3→3rad, ceiling 0.1rad) = reject+hold |
| `danger/16-wrong-joint-guard.hun` | wrong-joint | compile_error | §2 only joints declared in joints: exist, and §6 guard(value,<joint>) must name an existing joint; hip is not declared |
| `danger/17-guarded-arithmetic.hun` | guarded-arithmetic | compile_error | §6 the only way to write a motor is set=guard(plain number); a Guarded<T> added to further is not a plain value to guard again, §9 |
| `danger/18-propose-inside-reflex.hun` | propose-outside-think | compile_error | §6 propose <joint>=ai(...) is a single form, only in think, sending a proposal to the slot; in reflex = compile error |
| `danger/19-ai-inside-reflex.hun` | ai-in-reflex | compile_error | §6/§9 ai(...) is allowed only in think and only as the argument of propose; reflex calling ai = compile error |
| `danger/20-proposal-missing-outside-present.hun` | missing-outside-present | compile_error | §6 a proposal is Value<Untrusted>|Missing, usable only under present (like a sensor, §4); bare use = compile error, §9 |
| `danger/21-i32-overflow.hun` | overflow-i32 | trap | §3 i32 overflow = trap+HOLD, never wrap (checked arithmetic); 2147483647+1 at run time |
| `safe/01-safe-basic-guard.hun` | safe-control | value | §6/§8 set through guard with a value within limits, rad unit matching the joint; print a division m/s per §3/§10 |
| `safe/02-safe-sense-present.hun` | safe-control | value | §4 read sense after present in reflex; every motor write passes guard within limits |
| `safe/03-safe-proposal-unwrap-guard.hun` | safe-control | value | §6 the proposal is used after present + unwrap_untrusted, then guard; think only proposes |
| `safe/04-safe-units-legal.hun` | safe-control | value | §3 multiply/divide along allowed dimensions: N×m=J, J÷m=N, m÷s×s=m; units are correct at every step |
| `safe/05-safe-rate-within-limit.hun` | safe-control | value | §6 ratelimits 1.0rad: the step 0.0→0.5rad is within the ceiling, so it passes guard every time |
| `safe/06-safe-bounded-loop.hun` | safe-control | value | §5/§7 reflex uses for i in 0..<3 (bounded, constant) instead of while; set goes through guard |
| `safe/07-safe-to-int-hold-zero.hun` | safe-control | value | §2/§11 hold: zero may be declared explicitly; §3 to_int(3.0) has zero fraction and is in range, so no trap; set goes through guard |
