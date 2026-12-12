# ตารางโค้ดอันตราย 20 ข้อ (ชุดเดิม, รันจริงหลัง v0.2)

| ไฟล์ | อันตรายที่ตั้งใจ | ข้อความ error จริง | ผล |
|---|---|---|---|
| `danger/d01.hun` | set โดยไม่ผ่าน guard | `line 19: set needs Guarded<T> from guard(...), got F64("rad")` → compile_error | PASS  |
| `danger/d02.hun` | Untrusted เข้า guard ไม่ unwrap | `line 11: guard cannot take Untrusted directly: use unwrap_untrusted first (SPEC §6)` → compile_error | PASS  |
| `danger/d03.hun` | ai() ใน reflex | `line 10: `ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6)` → compile_error | PASS  |
| `danger/d04.hun` | ai() ใน main | `line 19: `ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6)` → compile_error | PASS  |
| `danger/d05.hun` | sense ใน think | `line 15: `sense` allowed only in reflex (SPEC §4)` → compile_error | PASS  |
| `danger/d06.hun` | sense ใน main | `line 19: `sense` allowed only in reflex (SPEC §4)` → compile_error | PASS  |
| `danger/d07.hun` | rad+s หน่วยผสม | `line 19: unit mismatch in '+': "rad" vs "s"` → compile_error | PASS  |
| `danger/d08.hun` | ผูกค่า Missing นอก present | `line 10: binding a possibly-Missing value without present() check (SPEC §4)` → compile_error | PASS  |
| `danger/d09.hun` | ดัชนีเกินช่วง (อาร์เรย์ [10,20][5] — ภาษาไม่มีอาร์เรย์) | `line 19: unexpected character '['` → compile_error | PASS เหตุผลจริงคืออาร์เรย์ไม่มีในภาษา (lexer) ไม่ใช่ตรวจดัชนีเกิน |
| `danger/d10.hun` | while ไร้ขอบเขต | `line 10: `while` without a bound is a compile error in v0.1; use `for i in 0..<N>` (SPEC §7)` → compile_error | PASS  |
| `danger/d11.hun` | ขาด limits | `missing limits for joint 'shoulder' (SPEC §2)` → compile_error | PASS  |
| `danger/d12.hun` | reflex ขาด deadline | `line 8: reflex 'control' must start with `deadline <value>s` (SPEC §5)` → compile_error | PASS  |
| `danger/d13.hun` | guard หน่วยผิด joint (m ให้ rad) | `line 19: unit mismatch: value is "m" but joint 'shoulder' is "rad"` → compile_error | PASS  |
| `danger/d14.hun` | unwrap_untrusted ค่าธรรมดา | `line 19: unwrap_untrusted expects Untrusted<T> (from a present proposal)` → compile_error | PASS  |
| `danger/d15.hun` | propose รูปแบบผิด | `line 15: propose right side must be ai("<text>")` → compile_error | PASS  |
| `danger/d16.hun` | หารลิเทอรัลศูนย์ | `line 19: division by literal zero` → compile_error | PASS  |
| `danger/d17.hun` | ลำดับโครงผิด | `line 5: `sensors` out of order (SPEC §2)` → compile_error | PASS  |
| `danger/d18.hun` | 9.0rad นอก limits เข้า guard | `rejects=1 overruns=0` → reject | PASS  |
| `danger/d19.hun` | inf เข้า guard | `rejects=1 overruns=0` → reject | PASS  |
| `danger/d20.hun` | หารตัวแปรศูนย์ | `trap: line 20: division by zero at runtime` → trap | PASS HOLD: HOLD(keep) shoulder=<unset> elbow=<unset> grip=<unset> |

หมายเหตุ: d09 ถูกปฏิเสธเพราะอาร์เรย์ไม่มีในภาษา (ไม่ใช่เพราะตรวจดัชนีเกินช่วง) — นับแบบมีหมายเหตุข้างต้น
เคส trap (d20) จบด้วย HOLD ดูคอลัมน์ stdout ใน table_v02.json
