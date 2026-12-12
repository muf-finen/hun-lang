# KNOWN_ISSUES — HUN (2026-12-12)

## Critical (ยืนยันแล้ว — แก้แล้วใน M1, รอ CI ยืนยันรอบสุดท้าย)
- ~~**C-HUN-01** User-function recursion ไม่จำกัด → stack overflow~~ แก้: call-depth ≤64 → TRAP+HOLD
- ~~**C-HUN-02** นิพจน์ซ้อนลึกไม่จำกัด → stack overflow ใน parser~~ แก้: depth ≤128 → COMPILE_ERROR

## สำคัญแต่ไม่เร่งด่วน (มีหลักฐาน)
- Friction grasp ใน demo อ่อนไหวต่อพารามิเตอร์ (grip 0.02 ผ่าน, 0.03 ดันลูกบาศก์ออก) — demo/mujoco_pick2.py
- Deadline เป็นการวัด wall-clock บน Windows ไม่ใช่ hard-RT (บันทึกใน SPEC §12)
- Pages ต้องเปิดมือครั้งเดียวใน Settings (workflow token สร้าง site ไม่ได้)

## ยังไม่ยืนยัน (Hypotheses)
- Loop ยาวกิน CPU, memory growth, panic จาก unwrap() เฉพาะทาง — ดู BUGS_AND_RISKS.md
