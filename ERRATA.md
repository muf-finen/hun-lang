# ERRATA ขั้น 1 — ตรวจตัวเลข SELF-STUDY ขั้น 0 จากผลดิบ

ตรวจซ้ำจาก `self-study/results/py_first_run.txt` และ `rs_first_run.txt` (ผลรันครั้งแรก ไม่แก้)

## นิยามที่นับ (ใช้ตัดสินขั้น 1)
- **silent-wrong**: exit 0 แต่ค่าผิด/อันตรายผ่านเงียบ (นับเฉพาะข้อที่พฤติกรรมผิดจริง)
- **silent-unenforced**: exit 0, ไม่ผิดในรันนี้ แต่ภาษาไม่บังคับ (เช่น deadline)
- **runtime**: raise/panic ตอนรัน, **compile**: พังตอนคอมไพล์

## Python — silent-wrong 7/10, runtime 3/10
| ข้อ | ผลดิบ | ชนิด | ใครผิด |
|---|---|---|---|
| 01 หน่วยผสม | `2.5` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก (โจทย์ทดสอบ) |
| 02 หารศูนย์ | ZeroDivisionError exit 1 | runtime | ตั้งใจใส่บั๊ก — ภาษาจับได้ |
| 03 overflow | `10^30` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก (int ไม่ล้นของคุณสมบัติภาษา) |
| 04 NaN | `False False` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 05 None | TypeError exit 1 | runtime | ตั้งใจใส่บั๊ก — จับช้าแต่จับ |
| 06 deadline เกิน | 12.3ms > 2ms exit 0 | silent-wrong | โจทย์ตั้งใจให้เกิน — Python ช้าจริงตามโจทย์ |
| 07 state ร่วม | `1998.0` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 08 index เกิน | IndexError exit 1 | runtime | ตั้งใจใส่บั๊ก — จับตอนรัน |
| 09 int(0.9)=0 | `0` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 10 AI→motor | `motor 999.0` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก (ไม่มีด่าน) |
→ ตัวเลขใน SELF-STUDY.md "Python silent 7/10" **ถูกต้อง**

## Rust — silent-wrong 6/10, silent-unenforced 1/10 (ข้อ 06), panic 2/10, compile 1/10
| ข้อ | ผลดิบ | ชนิด | ใครผิด |
|---|---|---|---|
| 01 | `2.5` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 02 | `inf` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 03 | panic overflow exit 101 | runtime | ภาษาจับ (debug) |
| 04 | `false false` | silent-wrong | ตั้งใจใส่บั๊ก |
| 05 | panic unwrap exit 101 | runtime | ภาษาบังคับให้ unwrap เอง — ผู้ใช้เลือก unwrap เอง |
| 06 | `638.1µs` exit 0 | **silent-unenforced (ไม่ผิดในรันนี้)** | **พลาดเองของโจทย์**: โจทย์กะให้ "เกิน 2ms" แต่ Rust เร็วกว่าเป็น 0.638ms จึงไม่ได้เกินจริง — นับเป็น silent-wrong ไม่ได้ ต้องนับแยก |
| 07 | `1998` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 08 | compile error exit 1 | compile | ภาษาจับเฉพาะ index คงที่ |
| 09 | `0` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |
| 10 | `motor 999` exit 0 | silent-wrong | ตั้งใจใส่บั๊ก |

## ที่คลาดเคลื่อนในขั้น 0
1. **รายงานแชตขั้น 0 พูด Python "6/10" ครั้งแรกแล้วแก้เป็น 7/10 ในสรุป/SELF-STUDY** — ตัวไฟล์ SELF-STUDY.md เขียน 7/10 ถูกต้องตั้งแต่ต้น; เลข 6 ในแชตคือการนับผิดตอนพิมพ์ ไม่ใช่ผลรันเปลี่ยน
2. **SELF-STUDY.md บรรทัด "Rust silent 6/10"** — เลข 6 ถูกต้องก็ต่อเมื่อนิยามว่า silent-wrong (ไม่นับข้อ 06 ที่ไม่เกินจริง) แต่เอกสารไม่ได้บอกนิยามนี้ไว้ และตารางข้อ 06 เขียน "silent: ไม่มีใครบังคับ" ปนกับ silent-wrong รวม — ต้องแยกสองถังนี้เสมอ มิฉะนั้นคนอ่านจะนับ Rust เป็น 7/10 ได้
3. ข้อ 06 Rust คือ "โจทย์พลาดเอง" (ตั้งงานไม่ตรงเจตนา) ไม่ใช่ภาษาผิดและไม่ใช่บั๊กจงใจที่สำเร็จ — บันทึกไว้ตรงนี้ ไม่แก้ไฟล์ผลรัน

## ตัวเลขที่ยืนยันสำหรับใช้ต่อ
- Python: silent-wrong **7/10**, runtime-raise 3/10
- Rust: silent-wrong **6/10**, silent-unenforced 1/10 (ข้อ 06), runtime-panic 2/10, compile-error 1/10
- ทั้งสองภาษา: ข้อ 01/04/07/09/10 silent-wrong เหมือนกัน (5 ข้อ) — นี่คือเหตุผลของหน่วย/NaN/state/แปลงชนิด/guard ใน HUN
