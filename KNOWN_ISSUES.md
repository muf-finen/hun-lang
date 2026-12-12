# KNOWN_ISSUES — HUN (2026-12-12)

## Critical (ยืนยันแล้ว — แก้แล้วใน M1, รอ CI ยืนยันรอบสุดท้าย)
- ~~**C-HUN-01** User-function recursion ไม่จำกัด → stack overflow~~ แก้: call-depth ≤64 → TRAP+HOLD
- ~~**C-HUN-02** นิพจน์ซ้อนลึกไม่จำกัด → stack overflow ใน parser~~ แก้: depth ≤128 → COMPILE_ERROR

## Critical — แก้แล้ว 2026-12-12 (M3/2c-B3, รอ CI ยืนยัน)
- ~~**C-HUN-03** `think → user fn → set` หลุดทุกชั้น~~ แก้: HIR `effect_violations` คำนวณ transitive effects ของ user fn ด้วย fixed-point บน call graph แล้วตรวจทุก call site เทียบผู้เรียก (ตรง+อ้อม+recursion แบบ fail-closed) พร้อม regression `think_cannot_set_via_user_fn`; CLI (`main.rs`) ใส่ด่าน HIR เดียวกับ lib `run_source` แล้ว. หลักฐานหลังแก้: `poc-userfn/think_set.hun` + `think_set_indirect.hun` → COMPILE_ERROR rc=2 มอเตอร์ไม่ขยับ, `main_set.hun` ยัง ok, suites ตรง expected, fuzz 300 controlled. (AST checker ยังคงอยู่ — HIR เพิ่มเข้มขึ้น ไม่ได้แทนที่). เดิม: AST checker ตรวจ fn ใน Mode::Fn (อนุญาต set) โดยไม่สนผู้เรียก, HIR `Effect::Fn.allows_set()=true`, runtime รัน fn ใน Mode::Fn เสมอ → think สั่งมอเตอร์ตรง ๆ ได้ ขัด SPEC §6/§7

## สำคัญแต่ไม่เร่งด่วน (มีหลักฐาน)
- Friction grasp ใน demo อ่อนไหวต่อพารามิเตอร์ (grip 0.02 ผ่าน, 0.03 ดันลูกบาศก์ออก) — demo/mujoco_pick2.py
- Deadline เป็นการวัด wall-clock บน Windows ไม่ใช่ hard-RT (บันทึกใน SPEC §12)
- Pages ต้องเปิดมือครั้งเดียวใน Settings (workflow token สร้าง site ไม่ได้)

## ยังไม่ยืนยัน (Hypotheses)
- Loop ยาวกิน CPU, memory growth, panic จาก unwrap() เฉพาะทาง — ดู BUGS_AND_RISKS.md
