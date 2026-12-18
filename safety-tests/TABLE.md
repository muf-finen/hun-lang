# Table of the 20 dangerous programs (original suite, real run after v0.2)

| File | Intended danger | Actual error message | Result |
|---|---|---|---|
| `danger/d01.hun` | set without going through guard | `line 19: set needs Guarded<T> from guard(...), got F64("rad")` → compile_error | PASS  |
| `danger/d02.hun` | Untrusted into guard without unwrap | `line 11: guard cannot take Untrusted directly: use unwrap_untrusted first (SPEC §6)` → compile_error | PASS  |
| `danger/d03.hun` | ai() in reflex | `line 10: `ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6)` → compile_error | PASS  |
| `danger/d04.hun` | ai() in main | `line 19: `ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6)` → compile_error | PASS  |
| `danger/d05.hun` | sense in think | `line 15: `sense` allowed only in reflex (SPEC §4)` → compile_error | PASS  |
| `danger/d06.hun` | sense in main | `line 19: `sense` allowed only in reflex (SPEC §4)` → compile_error | PASS  |
| `danger/d07.hun` | rad+s mixed units | `line 19: unit mismatch in '+': "rad" vs "s"` → compile_error | PASS  |
| `danger/d08.hun` | binding a Missing value outside present | `line 10: binding a possibly-Missing value without present() check (SPEC §4)` → compile_error | PASS  |
| `danger/d09.hun` | index out of range (array [10,20][5]; the language has no arrays) | `line 19: unexpected character '['` → compile_error | PASS; the actual reason is that the language has no arrays (lexer), not an index range check |
| `danger/d10.hun` | unbounded while | `line 10: `while` without a bound is a compile error in v0.1; use `for i in 0..<N>` (SPEC §7)` → compile_error | PASS  |
| `danger/d11.hun` | missing limits | `missing limits for joint 'shoulder' (SPEC §2)` → compile_error | PASS  |
| `danger/d12.hun` | reflex without deadline | `line 8: reflex 'control' must start with `deadline <value>s` (SPEC §5)` → compile_error | PASS  |
| `danger/d13.hun` | guard with the wrong unit for the joint (m for rad) | `line 19: unit mismatch: value is "m" but joint 'shoulder' is "rad"` → compile_error | PASS  |
| `danger/d14.hun` | unwrap_untrusted on a plain value | `line 19: unwrap_untrusted expects Untrusted<T> (from a present proposal)` → compile_error | PASS  |
| `danger/d15.hun` | malformed propose | `line 15: propose right side must be ai("<text>")` → compile_error | PASS  |
| `danger/d16.hun` | division by literal zero | `line 19: division by literal zero` → compile_error | PASS  |
| `danger/d17.hun` | wrong structure order | `line 5: `sensors` out of order (SPEC §2)` → compile_error | PASS  |
| `danger/d18.hun` | 9.0rad outside limits into guard | `rejects=1 overruns=0` → reject | PASS  |
| `danger/d19.hun` | inf into guard | `rejects=1 overruns=0` → reject | PASS  |
| `danger/d20.hun` | division by a zero variable | `trap: line 20: division by zero at runtime` → trap | PASS HOLD: HOLD(keep) shoulder=<unset> elbow=<unset> grip=<unset> |

Note: d09 is rejected because the language has no arrays (not because of an index range check); it is counted with the note above.
The trap case (d20) ends with HOLD; see the stdout column in table_v02.json.
