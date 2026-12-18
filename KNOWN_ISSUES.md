# KNOWN_ISSUES — HUN

อัปเดต 2026-12-15 (v0.6.2) เฉพาะข้อที่ยังเปิดอยู่ ข้อที่ปิดแล้วดู `CHANGELOG.md`

## ความปลอดภัย
- (K-01 ปิดแล้ว 2026-12-13 ดู `CHANGELOG.md`: `hold: zero` เซ็ตมอเตอร์เป็น 0 จริงเมื่อ reject และทั้งหมดเมื่อ trap; `keep` คงค่าเดิม)

- ช่องข้อมูลที่ D53 บันทึกไว้ (branch `claude/implicit-flow-steering`, รออนุมัติ): ค่า AI ยังส่งผลต่อข้อต่ออื่นได้หนึ่งบิตต่อรอบผ่าน `present(..)`/`guarded_ok(..)` และผ่านเวลา (`overruns()`); การเทียบค่า AI เองถูกปิดแล้ว

## ข้อจำกัดของภาษา
- **ดัชนี `name[i]` ยังใช้ไม่ได้**: lexer ไม่รับ `[` `]` (compile error `unexpected character '['` — fail-closed). ชั้น parser/checker/HIR/runtime มี AST `Index` อยู่แล้ว แต่ยังไม่มีเส้นทางจากซอร์ส และ runtime ที่มีอยู่อ่าน `joints[i]` โดยไม่ใช้ `name` จึงต้องตัดสินความหมายก่อนเปิด (SPEC §10)
- (K-02 ปิดแล้ว 2026-12-13 ดู `DECISIONS.md` D24: ค่า AI สเกลด้วย dimensionless ได้และคง origin; proposal×proposal/หารด้วย proposal/สเกลด้วยหน่วยยัง compile error)
- อ่านค่าปัจจุบันของข้อต่อต้องครอบ `present(<joint>)` แม้ `set` ไปแล้วในบล็อกเดียวกัน (gate เป็น compile-time, D35.5) — รูปแบบที่ถูกอยู่ใน AUTHOR_GUIDE §4
- Deadline เป็นการวัด wall-clock ไม่ใช่ hard real-time
- (provider เชื่อมแล้ว 2026-12-13 ดู `DECISIONS.md` D25: trait `AiProvider` ให้โฮสต์เสียบผู้ตอบ `ai()` ผ่านช่อง proposal เท่านั้น ไม่มี key/HTTP ใน repo — โมเดลภายนอกจริงเป็นโค้ดโฮสต์)
- โฮสต์ใน process เดียวกันถือว่าเชื่อถือได้ HUN ไม่ใช่ sandbox

## Demo
- การหยิบแบบ friction ไวต่อพารามิเตอร์ (`demo/mujoco_pick2.py`)
