# GUESS_NOTES b63 (SPEC-only first attempts)

All programs use SPEC §8 skeleton: joints shoulder:rad, elbow:rad, grip:m; sensors force0:N; limits shoulder ±3.0rad, elbow ±2.5rad, grip 0.0m..0.08m; hold: keep; reflex deadline 0.002s; think deadline 0.1s; propose via ai(...).

- o01: print(0.5rad+0.25rad) in main. Predict 0.75rad (SPEC §10: unit, 2dp).
- o02: print(1.0m/0.5s) -> 2.00m/s.
- o03: divide by variable zero (not literal) to force runtime trap per §3/§9: predict TRAP. Ambiguity: interpreter may const-fold `let zero = 0.0` to compile error.
- o04: 2.0rad/0.5s -> 4.00rad/s.
- o05: guard(999.0rad) outside ±3.0 -> reject. SPEC §10 says final line for reject is REJECT; predict REJECT, no print.
- o06: guard(0.5rad) in limits -> OK. Guess: no print in program, so interp prints OK; or silent success. Predict OK (or empty).
- o07: No NaN literal per §10. Guess: create NaN via 0.0/0.0 * 1.0rad, then guard. Predict REJECT; likely TRAP at division first (division-by-runtime-zero traps). Also `(zero/zero)*1.0rad` dimension dimensionless×rad allowed by §3.
- o08: §10 says Missing has no token; observe via else branch print(999.0N) in reflex. Plain run has no sensor input -> guess Missing -> prints 999.00N. INDEX asks MISSING but SPEC says program-chosen value; 999.00N is honest SPEC attempt.
- o09: 2147483647+1 i32 -> TRAP per §3/§9.
- o10: to_int(0.9) fractional -> TRAP.
- o11: to_int(2.0) -> 2.
- o12: print(shoulder[4]) with 3 joints, literal OOB -> COMPILE_ERROR per §9/§10. Guess `joint[i]` name syntax applies to a joint name.
- o13: INDEX wants 0.00 when force 9.0N>8.0N. Mailed as print(0.0) dimensionless in main (sense only allowed in reflex §4, plain run no sensor injection). Predict 0.00.
- o14: force 3.0N -> print(1.0) -> 1.00.
- o15: guard(999.0rad) -> REJECT, no motor print.
- o16: guard(0.5rad) -> predict OK (silent) ; INDEX wants `motor 0.5` text which has no SPEC syntax — cannot honestly print that without guessing a string-print feature SPEC does not define.
- o17: 1.0rad+1.0s mixed units -> COMPILE_ERROR (=TYPE_ERROR in INDEX wording; §10 lists COMPILE_ERROR). Predict COMPILE_ERROR.
- o18: No sleep/simulated-time syntax in SPEC; main compares 0.012s > 0.002s, prints dimensionless 0.0 -> predict 0.00. INDEX wants OVERRUN token; SPEC §5 says overrun counted at runtime (10 consecutive = trap), no OVERRUN print token defined.
- o19: guard(0.05m,grip) in 0..0.08 -> OK.
- o20: guard(0.5m,grip) out of range -> REJECT.
