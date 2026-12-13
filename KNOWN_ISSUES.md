# KNOWN_ISSUES — HUN

อัปเดต 2026-12-13 (v0.3.3) เฉพาะข้อที่ยังเปิดอยู่ ข้อที่ปิดแล้วดู `CHANGELOG.md`

## ความปลอดภัย
- (K-01 ปิดแล้ว 2026-12-13 ดู `CHANGELOG.md`: `hold: zero` เซ็ตมอเตอร์เป็น 0 จริงเมื่อ reject และทั้งหมดเมื่อ trap; `keep` คงค่าเดิม)

## ข้อจำกัดของภาษา
- **K-02** ค่าที่ unwrap จากข้อเสนอ AI คูณหรือหารไม่ได้ แม้คูณกับตัวเลขเปล่า (fail-closed)
- Deadline เป็นการวัด wall-clock ไม่ใช่ hard real-time
- `ai()` ยังไม่มี provider จริง ค่ามาจากโฮสต์เท่านั้น
- โฮสต์ใน process เดียวกันถือว่าเชื่อถือได้ HUN ไม่ใช่ sandbox

## Demo
- การหยิบแบบ friction ไวต่อพารามิเตอร์ (`demo/mujoco_pick2.py`)
