# DEVELOPMENT_LOG — HUN

## 2026-12-12 — Milestone 1 (แก้ Critical ที่ยืนยันแล้ว)
- C-HUN-01: interpreter จำกัด call depth ที่ 64 → recursion จบเป็น TRAP+HOLD (rc=4)
  แทน stack overflow ของโฮสต์; เพิ่ม regression `recursion_is_bounded_trap_not_crash`
- C-HUN-02: parser จำกัด nesting depth ที่ 128 (นิพจน์และบล็อก) → COMPILE_ERROR พร้อมบรรทัด
  แทน stack overflow; เพิ่ม regression `deep_nesting_is_compile_error_not_crash`
- ตรวจซ้ำหลังแก้: PoC ทั้ง 5 เคสจบแบบควบคุมได้, safety suites 20/20+10/10 ทั้งสองชุด,
  JSON consumer ผ่าน — ไม่มี regression
- ถัดไป: M2 (fuel/deterministic budget, fuzz smoke) — ดู TODO.md

## 2026-12-12 — Milestone 0 (Audit จากหลักฐานจริง)
- ตรวจ repo: เอกสาร audit/roadmap ที่โจทย์อ้างถึง **ไม่มีอยู่ใน repo** (`ls *.md` ยืนยัน) → สร้างใหม่ทั้งชุดจากโค้ด+PoC
- สถานะพื้นฐาน: build release ผ่าน, `cargo test` 1 test ผ่าน, binary `--version`/`--json` ทำงาน
- PoC (tmp-audit/poc.py, รันจริง):
  - recursion ของผู้ใช้ → stack overflow ทันที (C-HUN-01 CONFIRMED)
  - นิพจน์ซ้อน 2000 ชั้น → stack overflow (C-HUN-02 CONFIRMED)
  - inf เข้า guard → REJECT ถูกต้อง; NaN ถูกจับที่ชนิด/หน่วย
  - FFI probe (null/UTF-8/rounds ติดลบ) → ไม่ crash คืน JSON ปกติ
- สร้าง: TECHNICAL_AUDIT.md, SECURITY_AND_SAFETY_AUDIT.md, ARCHITECTURE_REVIEW.md,
  BUGS_AND_RISKS.md, DEVELOPMENT_ROADMAP.md, TODO.md, KNOWN_ISSUES.md, HERMES_NEXT_GOAL.md
- ถัดไป: M1 แก้ C-HUN-01/C-HUN-02 พร้อม regression tests (ห้ามแก้ expected)
