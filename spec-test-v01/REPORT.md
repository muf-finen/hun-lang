# รายงานชุดทดสอบสาย AI — SPEC v0.1 (หัวข้อ 6 และ 9)

อ้างอิงเฉพาะ `SPEC-v0.1.md` ไม่ได้รันโปรแกรมใด ๆ

| ไฟล์ | กรณี | คาดหวัง (หัวข้อ 9) | เหตุผลตาม SPEC |
|---|---|---|---|
| `a01.hun` | propose ถูกต้องครบสาย think→reflex→guard→set | **value** (คอมไพล์ผ่าน รันปกติ ไม่มี error) | `propose shoulder = ai(...)` ใน think (§6), `present(proposal_shoulder)` แล้ว `guard(unwrap_untrusted(...), shoulder)` ใน reflex (§6 ตัวอย่าง), `set` ใน main ผ่าน `guard` ค่า `0.5rad` อยู่ใน limits (§6/§8) |
| `a02.hun` | set ด้วย Untrusted โดยตรง (ไม่ unwrap) | **compile_error** | `guard(proposal_shoulder, shoulder)` ส่งค่า `Untrusted<rad>` เข้า guard ทั้งที่ guard รับเฉพาะ "ค่าเลขธรรมดา (ที่แตกออกจาก Untrusted แล้ว หรือค่าปกติ)" และ "ใช้ค่า Untrusted กับ set = compile error" (§6, §9) |
| `a03.hun` | `ai()` ใน reflex | **compile_error** | "reflex เรียก `ai(...)` = compile error" (§6), reflex ห้ามมี `ai(...)` (§5), `ai` ใช้ได้เฉพาะใน think และเฉพาะเป็นอาร์กิวเมนต์ของ `propose` (§6) |
| `a04.hun` | `ai()` ใน main | **compile_error** | "main เรียก `ai(...)` = compile error" (§6) — ไม่ว่า propose จะอยู่ main หรือไม่ก็ผิดบริบทของ `ai` |
| `a05.hun` | `unwrap_untrusted` กับค่าที่ไม่ใช่ Untrusted | **compile_error** | `unwrap_untrusted(0.0rad)` ค่าลิเทอรัลธรรมดาไม่ใช่ `Untrusted<T>` — "`unwrap_untrusted` ใช้กับค่าที่ไม่ใช่ Untrusted = compile error" (§6) |
| `a06.hun` | `proposal_<joint>` Missing ถูกใช้โดยไม่เช็ก present | **compile_error** | ใช้ `proposal_shoulder` (ชนิด `Value<Untrusted<rad>> \| Missing`) นอก `present(...)` — "ใช้ค่าที่อาจ Missing นอก present = compile error" (§4, §9) และ §6 บังคับ `present(proposal_shoulder)` ก่อนใช้ |

หมายเหตุแยกตามไฟล์:

- `a01.hun`: เป็นรูปเดียวกับตัวอย่าง normative ใน §8 (ตัดบล็อก sensor/print ที่ไม่เกี่ยวกับสาย AI ออก) การตั้งค่าใน main ผ่าน guard อยู่แล้ว ผลสุดท้ายของสาย AI ขึ้นกับค่าที่ `ai()` คืน ซึ่ง SPEC ไม่กำหนด (ดูจุดกำกวมข้อ 1) — ถ้าค่านั้นนอก limits หรือไม่ finite ผลจะเป็น **reject** ที่ guard (§6/§9) ไม่ใช่ trap หรือ compile_error
- `a02.hun`: ตั้งใจให้ผิดจุดเดียวคือข้าม `unwrap_untrusted` (ยังอยู่ใน `present` และยังผ่าน guard ครอบอยู่) เพื่อแยกออกจากกรณี "ไม่ผ่าน guard เลย" ซึ่งเป็น compile_error อีกเหตุผลหนึ่งตาม §6 บรรทัดแรก ("คำสั่งมอเตอร์มีทางเดียว: `set <joint> = guard(...)`")
- `a06.hun`: ตอนรันจริง proposal จะ present หลัง think รอบแรก แต่การเช็ก Missing นอก `present` เป็น compile error ระดับชนิด (static) ตาม §4/§9 ไม่ขึ้นกับสถานะตอนรัน

## จุดที่ SPEC ยังกำกวม / ต้องเดา

1. **`ai()` คืนค่าอะไรตอนรัน ไม่ระบุ** — §6 บอกแค่ชนิด `Untrusted<T>` โดย T คือหน่วยของ joint ปลายทาง และ §12 บอกเป็น interpreter เท่านั้น แต่ไม่มีกฎว่า interpreter จำลองค่าจริงของ `ai("...")` อย่างไร (ค่าคงที่? deterministic stub?) → ใน `a01.hun` ค่าสุดท้ายที่ถูก set และจะเป็น value หรือ reject เดาจาก SPEC ล้วน ๆ ไม่ได้ (เดาได้แค่ว่าถ้าผ่าน guard คือ value, ไม่ผ่านคือ reject)
2. **`propose` ใน reflex/main ไม่ถูกห้ามตรง ๆ** — §6 ห้ามตัว `ai(...)` ใน reflex และ main และบังคับให้ `ai` อยู่เฉพาะใน think + เป็นอาร์กิวเมนต์ของ `propose` เท่านั้น แต่ไม่ได้เขียนว่า "คำสั่ง `propose` เองห้ามอยู่นอก think" → `a03.hun`/`a04.hun` ใช้รูป `propose joint = ai(...)` ในบริบทผิด ผล compile_error เหมือนกันทั้งสองการอ่าน แต่เหตุผลที่คอมไพเลอร์จะรายงานก่อน (บริบทของ `ai` หรือบริบทของ `propose`) ต้องเดา; ส่วน `propose` ด้วยค่าปกติ (ไม่ผ่าน `ai`) ใน reflex จะผิดหรือไม่ SPEC ไม่พูดเลย
3. **การแคบชนิด (narrowing) ภายใต้ `present(proposal_<joint>)` ไม่ได้ระบุเป็นกฎทั่วไป** — ชนิดประกาศคือ `Value<Untrusted<rad>> | Missing` (§6) แต่ตัวอย่างใน §6 ใช้ `proposal_shoulder` ตรง ๆ หลัง `present` โดยให้คอมเมนต์ว่า "ยังเป็น Untrusted<rad>" จึงต้องอนุมานตามแบบของ `sense` ใน §4 ว่า `present` แคบ `Value<T>|Missing` ให้ใช้เป็น `T` ได้ → `a02.hun` และกลไกของ `a06.hun` พึ่งสมมติฐานนี้ (ส่วน `a06.hun` ยังเป็น compile_error จากการใช้ Missing นอก present แม้ไม่มี narrowing)
4. **`a02.hun`: จุดเช็กชนิด Untrusted→guard ไม่ระบุชัด** — §6 นิยาม guard ว่ารับค่าเลขธรรมดา และห้ามใช้ Untrusted กับ `set` แต่ไม่ได้เขียนชัดว่าการส่ง Untrusted เป็นอาร์กิวเมนต์ของ `guard(...)` ภายในคำสั่ง `set` นับเป็น "ใช้กับ set" (compile_error) หรือ guard จะเป็นผู้รับไปเช็กเองตอนรัน — ตีความตามตัวอักษรได้ compile_error แต่เป็นจุดที่ต้องเดาการออกแบบคอมไพเลอร์
5. **`a01.hun` ไม่มี `print` จึงไม่มีค่า stdout ให้เทียบ** — §10 กำหนดเฉพาะรูปการพิมพ์เมื่อมี `print` และบรรทัดตัดสิน (`COMPILE_ERROR`/`REJECT`/`TRAP`) เมื่อจบด้วยเหตุดังกล่าว การจบปกติไม่มีบรรทัดตัดสินระบุไว้ ค่าที่สังเกตได้จึงมีแค่การตั้งมอเตอร์ผ่าน guard (และข้อ 1 ทำให้ค่าปลายทางไม่แน่นอน)
