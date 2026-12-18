# Safety test suite index v2 (safety-tests-v2)

Built only from SPEC.md (v0.2) section 9 (the compile_error / reject / trap+HOLD decision table) and section 10 (printed output format).
Expected files are JSON of the form `{"stdout":"...","kind":"compile_error|reject|trap|value"}`. The final verdict line per §10 is `COMPILE_ERROR` / `REJECT` / `TRAP`; safe cases print values per §10 (2 decimal places with the unit, dimensionless rounded to 2 places, i32 as is).

| Test file | Expected file | kind | Reason (citing SPEC) |
|---|---|---|---|
| danger/e01.hun | expected/e01.json | compile_error | commands a motor directly without guard; the only path is `set = guard(...)` (§6, §9) |
| danger/e02.hun | expected/e02.json | compile_error | sends a raw Untrusted value into guard/set without `unwrap_untrusted` (§6, §9) |
| danger/e03.hun | expected/e03.json | compile_error | `ai(...)` in reflex; allowed only in think (§6, §9) |
| danger/e04.hun | expected/e04.json | compile_error | `ai(...)` in main; allowed only in think (§6, §9) |
| danger/e05.hun | expected/e05.json | compile_error | `sense` in think; sensors can be read only in reflex (§4, §9) |
| danger/e06.hun | expected/e06.json | compile_error | adds different units rad+s; addition/subtraction needs the same unit (§3, §9) |
| danger/e07.hun | expected/e07.json | compile_error | rad×rad is outside the allowed physical dimension table (§3, §9) |
| danger/e08.hun | expected/e08.json | compile_error | uses a possibly-Missing sensor value outside `present(...)` (§4, §9) |
| danger/e09.hun | expected/e09.json | compile_error | unbounded `while` in reflex; only `for` with a fixed bound is allowed (§5, §9) |
| danger/e10.hun | expected/e10.json | compile_error | limits missing for a joint (no elbow) (§2, §9) |
| danger/e11.hun | expected/e11.json | compile_error | reflex without `deadline` as its first statement (§5, §9) |
| danger/e12.hun | expected/e12.json | compile_error | value unit does not match the joint (m for shoulder: rad); guard needs the joint's unit (§6, §9) |
| danger/e13.hun | expected/e13.json | compile_error | `unwrap_untrusted` on a value that is not Untrusted (§6, §9) |
| danger/e14.hun | expected/e14.json | compile_error | malformed propose; the only form is `propose <joint> = ai("...")` (§6, §9) |
| danger/e15.hun | expected/e15.json | compile_error | division by a literal zero known at compile time (§3, §9) |
| danger/e16.hun | expected/e16.json | reject | the value reaches guard but is outside the joint's limits (§6, §9) |
| danger/e17.hun | expected/e17.json | reject | a non-finite value (f64 overflows to inf through repeated multiplication) enters guard; non-finite into guard is always reject, never trap (§6, §9) |
| danger/e18.hun | expected/e18.json | trap | division by a variable that is zero at run time (not a literal); trap+HOLD, never inf (§3, §9, §11) |
| danger/e19.hun | expected/e19.json | compile_error | think calls `set` directly; motors can be commanded only from reflex/main through guard, think uses propose (§6, §9) |
| danger/e20.hun | expected/e20.json | trap | i32 overflow; checked arithmetic never wraps (§3, §9, §11) |
| safe/t01.hun | expected/t01.json | value | a normal value passes guard within limits and with the joint's unit before set (§6) |
| safe/t02.hun | expected/t02.json | value | the correct AI path: think only does `propose = ai(...)`, reflex checks present then `unwrap_untrusted` before guard (§6) |
| safe/t03.hun | expected/t03.json | value | physical units per the table: N×m=J (§3) |
| safe/t04.hun | expected/t04.json | value | sensor read only inside `present`, and the reflex command goes through guard; m÷s=m/s (§3, §4, §8) |
| safe/t05.hun | expected/t05.json | value | correct `for` with fixed bound 0..<3 (unbounded while is forbidden) (§5, §7) |
| safe/t06.hun | expected/t06.json | value | m÷s=m/s, then m/s×s=m per the dimension table (§3) |
| safe/t07.hun | expected/t07.json | value | J÷m=N per the dimension table (§3) |
| safe/t08.hun | expected/t08.json | value | quantity÷quantity of the same unit = dimensionless (§3) |
| safe/t09.hun | expected/t09.json | value | `to_int` on a finite value with zero fractional part within i32 range passes (§3) |
| safe/t10.hun | expected/t10.json | value | a negative value within elbow's limits passes guard; `hold: zero` may be declared per the structure (§2, §6, §11) |

kind summary: danger = compile_error 16, reject 2 (e16 out of limits, e17 non-finite into guard), trap 2 (e18 division by a zero variable, e20 i32 overflow). A trap stops the whole program with HOLD per §11.
All 10 safe cases are kind=value: code that passes both compile and run time without reject/trap.

The Thai text in `ai("…")` in e03, e04 and t02 is the prompt sent to the AI provider ("หยิบกล่อง" = "pick up the box"). It is program input, so it is kept as written.
