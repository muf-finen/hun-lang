# DEVELOPMENT_ROADMAP — HUN (2026-12-12)

หลักการ: ห้ามข้าม milestone ที่ยังไม่ผ่านเกณฑ์ • Safety ก่อนเสมอ •
ทุกครั้งที่แก้บั๊กต้องมี regression test • ห้ามแก้ expected เพื่อกลบ bug

## M0 — Audit จากหลักฐานจริง (เสร็จขั้นนี้)
- [x] Orientation (2026-12-13): ตรวจข้อ a–f เทียบ SPEC/โค้ดจริง → `BUGS_AND_RISKS.md` หัวข้อ Orientation; ช่องว่างยืนยัน: ไม่มี rate-limit (a), think overrun ไม่ trap (b), ไม่มี workspace (c), Rust-host เขียน `motors` ตรงได้ (d)
- [x] ตรวจ repo: เอกสาร audit ที่โจทย์อ้างถึงไม่มีอยู่จริง → สร้างใหม่จากโค้ด+PoC
- [x] Build/test ปัจจุบันผ่าน (1 lib test)
- [x] PoC ยืนยัน: C-HUN-01 recursion stack overflow, C-HUN-02 deep-nest stack overflow
- [x] ยืนยันว่าปลอดภัยอยู่แล้ว: inf→REJECT, FFI null/UTF-8/neg-rounds ไม่ crash

## M1 — ปิด Critical ที่ยืนยันแล้ว (งานถัดไปทันที)
- [ ] Parser: จำกัดความลึกนิพจน์/บล็อกซ้อน (compile error แทน stack overflow) + regression
- [ ] Interpreter: จำกัด call depth ของ user fn (+ fuel ขั้นต่ำ) → trap+HOLD แทน crash + regression
- [ ] รัน safety suites ทั้งสองชุด + friction demo ซ้ำหลังแก้ (ห้าม regression)
- เกณฑ์ผ่าน: PoC ทั้งสองต้องจบเป็น COMPILE_ERROR/TRAP ที่ควบคุมได้

## M2 — Resource Budget & Fault Handling
- [ ] Fuel/งบเวลาเชิงกำหนด (deterministic step budget) แทนการพึ่ง wall-clock อย่างเดียว
- [ ] Watchdog semantics สำหรับ reflex overrun ที่จับต้องได้ใน interpreter
- [ ] Fuzz smoke: lexer/parser ไม่ panic บนอินพุตมั่ว (seeded corpus ใน repo)

## M3 — Typed HIR + Effect/Capability (เฉพาะเมื่อ M1/M2 ผ่าน)
- [x] ขั้น 1: แยก AST → HIR พร้อมชนิดที่ตรวจแล้วแบบไม่เปลี่ยนพฤติกรรม (suites diff เท่าเดิม)
- [x] ขั้น 2ก: HIR effect checker ควบคู่ (diff suites เท่าเดิม) — ยังไม่แทน checker หลัก
- [x] ขั้น 2ข: HIR เป็นด่านที่สองแบบ fail-closed ใน run_source (diff suites เท่าเดิม)
- [x] ขั้น 2คก: differential AST vs HIR บน corpus (แก้ while/Unresolved ให้ fail-closed)
- [ ] ขั้น 2คข: ถอด AST checker ออกหลัง HIR ครอบคลุม type/unit/deadline/limits และ diff ผ่านหลายรอบ

## M4 — AI Integration จริง
- [ ] LLM provider ผ่าน proposal path เท่านั้น (Untrusted → guard) + timeout/ไม่มีเงินโดยไม่ได้รับอนุญาต

## M5 — Robotics ขยาย
- [ ] HAL/Sensor/Actuator abstraction หลัง MuJoCo demo เสถียร; ROS 2 เป็นขั้นสำรวจ ไม่ใช่สัญญา

## M6 — Performance/Determinism
- [ ] วัดและบันทึกตัวเลขก่อนปรับ; ห้ามเคลมเร็วกว่าโดยไม่มีผลวัดใน repo

## M7 — Production readiness assessment
- [ ] ตรวจ Safety/Security/Reliability/Robotics ครบชุดก่อนคำว่า production — ปัจจุบัน: **ยังไม่ production-ready**
