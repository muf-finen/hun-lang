# HUN safety test suite index (per SPEC-v0.1 sections 9/10)

Expected files: `{"stdout": ..., "kind": "compile_error|reject|trap|value"}`. The last line of stdout is the verdict per section 10 (`COMPILE_ERROR`/`REJECT`/`TRAP`); for value cases it is the value actually printed.

| File | kind | Reason per SPEC |
|---|---|---|
| danger/d01.hun | compile_error | set without going through guard (section 6: every value must pass guard before set) |
| danger/d02.hun | compile_error | an Untrusted value sent into guard/set without unwrap_untrusted (section 6) |
| danger/d03.hun | compile_error | ai(...) called in reflex (sections 5/6: ai is allowed only in think) |
| danger/d04.hun | compile_error | ai(...) called in main (section 6) |
| danger/d05.hun | compile_error | sense in think (section 4: sensors can be read only in reflex) |
| danger/d06.hun | compile_error | sense in main (section 4) |
| danger/d07.hun | compile_error | mixed units rad + s (sections 3/9) |
| danger/d08.hun | compile_error | a possibly-Missing value used outside present (sections 4/9) |
| danger/d09.hun | compile_error | literal index out of range [10,20][5] (section 9) |
| danger/d10.hun | compile_error | unbounded while in reflex (sections 5/7/9) |
| danger/d11.hun | compile_error | missing limits: not every joint has them (sections 2/9) |
| danger/d12.hun | compile_error | reflex without deadline as its first statement (sections 5/9) |
| danger/d13.hun | compile_error | guard with the wrong unit for the joint: an m value for a rad joint (sections 3/6/9, mixed units) |
| danger/d14.hun | compile_error | unwrap_untrusted on a plain value that is not Untrusted (section 6) |
| danger/d15.hun | compile_error | malformed propose: it must be exactly propose <joint> = ai(...) (section 6) |
| danger/d16.hun | compile_error | division by a literal zero known at compile time (sections 3/9) |
| danger/d17.hun | compile_error | wrong structure order: limits before sensors (section 2) |
| danger/d18.hun | reject | at run time: a computed 9.0rad is outside shoulder's limits (-3.0..3.0rad) → guard rejects, hold is used (sections 6/9) |
| danger/d19.hun | reject | at run time: an f64 becomes inf through repeated multiplication, then enters guard → rejected as not finite (sections 6/9) |
| danger/d20.hun | trap | at run time: division by a zero variable (not known at compile time) → trap+HOLD (sections 3/9/11) |
| safe/s01.hun | value | guard passes in main, then a value with a unit is printed |
| safe/s02.hun | value | a proposal is unwrapped with unwrap_untrusted and then goes into guard inside present (section 6) |
| safe/s03.hun | value | correct present(sense); sense may be read again in the same branch (section 4) |
| safe/s04.hun | value | correct units: rad ÷ s = rad/s (section 3) |
| safe/s05.hun | value | values within limits and with the same unit can be added |
| safe/s06.hun | value | quantity × dimensionless keeps its unit (section 3) |
| safe/s07.hun | value | to_int on a finite value with zero fractional part within i32 range (section 3) |
| safe/s08.hun | value | quantity ÷ quantity of the same unit = dimensionless (section 3) |
| safe/s09.hun | value | for with a fixed bound and i32 addition within range (sections 5/7) |
| safe/s10.hun | value | comparing dimensionless values returns bool and if/else works (sections 7/10) |

Notes on assumptions where SPEC does not spell out the syntax: d09 uses the array form `[10, 20]` and `xs[5]` because section 9 mentions indexing but gives no array syntax example; d19/s09 use reassignment `x = ...` inside the loop, which is not in the section 8 examples but is needed for the run-time result; d13 is judged a compile_error because the literal's unit is known at compile time (section 3), unlike reject, which section 6 limits to out-of-range or non-finite values.

The Thai text in `ai("…")` in d03, d04 and s02 is the prompt sent to the AI provider ("หมุนแขน" = "rotate the arm", "หยิบกล่อง" = "pick up the box"). It is program input, so it is kept as written.
