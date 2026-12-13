# KNOWN_ISSUES — HUN

อัปเดต 2026-12-13 (v0.3.3) เฉพาะข้อที่ยังเปิดอยู่ ข้อที่ปิดแล้วดู `CHANGELOG.md`

## ความปลอดภัย
- **K-01 `hold: zero` ไม่มีผล** มอเตอร์คงค่าเดิมทั้งตอน reject และ trap โดย log ของ trap กลับเขียนว่า `HOLD(zero)`
  ทำซ้ำ: ประกาศ `hold: zero`, `set a = guard(0.5rad, a)` แล้วให้เกิด reject หรือหารด้วยศูนย์ ค่า `a` ยังเป็น `0.50rad`
  จนกว่าจะแก้ ให้โฮสต์ตัดแรงเองเมื่อ outcome ไม่ใช่ `ok`

## ข้อจำกัดของภาษา
- **K-02** ค่าที่ unwrap จากข้อเสนอ AI คูณหรือหารไม่ได้ แม้คูณกับตัวเลขเปล่า (fail-closed)
- Deadline เป็นการวัด wall-clock ไม่ใช่ hard real-time
- `ai()` ยังไม่มี provider จริง ค่ามาจากโฮสต์เท่านั้น
- โฮสต์ใน process เดียวกันถือว่าเชื่อถือได้ HUN ไม่ใช่ sandbox

## Demo
- การหยิบแบบ friction ไวต่อพารามิเตอร์ (`demo/mujoco_pick2.py`)
