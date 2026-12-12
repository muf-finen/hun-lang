# TODO — HUN (อัปเดต 2026-12-12, Milestone 0)

## ทำถัดไป (M2 — หลัง M1 ผ่าน CI)
- [x] แก้ C-HUN-01: จำกัด call depth ใน interpreter (trap+HOLD แทน stack overflow)
  + regression test (โปรแกรม recursion ต้องจบ TRAP ไม่ใช่ crash)
- [x] แก้ C-HUN-02: จำกัดความลึก parser (compile error ที่ระบุบรรทัด)
  + regression test (นิพจน์ซ้อน 2000 ชั้นต้องเป็น COMPILE_ERROR)
- [x] รัน safety-tests + safety-tests-v2 + friction demo หลังแก้ (ต้องเขียวเหมือนเดิม)
- [x] พิสูจน์ H-HUN-01 + แก้ด้วย fuel deterministic (PoC loop 2×10^8 เกิน 10s → TRAP ≤0.99s)
- [x] Fuzz smoke: lexer/parser/interpreter ไม่ panic บนอินพุตมั่ว (seeded corpus)
- [x] พิสูจน์ H-HUN-02 (memory: วัดเวลา/output แทน RSS บน Windows — ไม่พบการเติบโตไม่จำกัด)
- [x] พิสูจน์ H-HUN-03 (unwrap: อยู่หลัง guard ทุกจุด + PoC ใกล้เคียงไม่พัง → ปิดไม่ใช่ช่องโหว่)
- [x] แก้ H-HUN-05 ที่เจอจาก PoC: สายนิพจน์ยาว → เพดาน 512 operand ใน parser + regression
- [x] Stack-safety ที่ทุกเพดาน (D14, 2026-12-13): worker stack 64 MiB ใน `run_source`+CLI เทสต์ 512 KiB ที่เพดาน `cargo test` debug เขียวโดยไม่ใช้ `RUST_MIN_STACK` — ดู RESULTS.md
- [x] Orientation a–f (2026-12-13): ผลใน `BUGS_AND_RISKS.md` + PoC `tmp-probes/orient/` — ช่องว่างยืนยัน R-ORI-1/2/3 รอจัดลำดับงาน Phase A
- [x] Phase A/R-ORI-2: `Interp.motors` private + `motors_ref()` อ่านอย่างเดียว, SPEC §12 ระบุ trust boundary (2026-12-13)
- [x] Independent red-team stack3 (21 danger + 7 safe, พยากรณ์จาก SPEC อย่างเดียว): first-run match 28/28 MEASURED — `adversarial/stack3/RAW_RUNS.md` (2026-12-13)
- [x] Suites เดิม 60 ไฟล์ inject-vs-plain audit: kind ไม่เปลี่ยน ไม่มีเคสผ่านเพราะ Missing (motors ต่างเฉพาะ s02/t02 ตาม SPEC) (2026-12-13)
- [x] Phase A/R-ORI-3: opt-in `ratelimits:` ต่อ joint ใน `guard` (2026-12-13) + regression — jerk/torque ยังไม่มี (อยู่นอกขอบเขตขั้นนี้)
- [x] Phase A/R-ORI-1 (ครึ่งแรก): reflex overrun streak ติดต่อกัน 10 รอบตรง SPEC §5 + 2 regressions (2026-12-13); think-overrun ตัดสินแล้ว D16: นับอย่างเดียว ไม่ trap (regression `think_overrun_never_traps_counts_only`)
- [x] M3/2c differential: AST vs HIR บน corpus 66 ไฟล์ (แก้ while/Unresolved fail-closed)
- [ ] M3/2c-B: ขยาย HIR effect ให้ครอบกฎที่ AST มี (sensor var, Fn set, deadline/while/limits เท่าที่ทำได้)
  - [x] M3/2c-B2 PoC ช่องว่าง user-fn: `think→fn(set)` ตรง/อ้อมหลุดทั้ง AST+HIR+runtime (มอเตอร์ขยับจริง 0.50rad), `sense`/`propose` ใน fn ถูกจับที่ตัว fn เองแล้ว, `main→fn(set)` ถูกกฎ — ดู `poc-userfn/` + KNOWN_ISSUES C-HUN-03 (ครั้งนั้นเปิดอยู่)
  - [x] M3/2c-B3: HIR effect ตาม call graph ของ user-fn แบบ fail-closed — think→fn(set) ตรง/อ้อมเป็น COMPILE_ERROR มอเตอร์ไม่ขยับ, main→fn(set) ยังถูกกฎ; regression `think_cannot_set_via_user_fn`; CLI มีด่าน HIR เดียวกับ lib แล้ว (ยังไม่ถอด AST checker)
  - [x] M3/2c-B4: HIR structure/limits/deadline parity — exactly-one-think, ≥1 joint/reflex, duplicate joint, limits ครบ lo<hi ไม่มีแถวซ้ำ/unknown, deadline reflex/think >0+finite (fn ต้อง 0); differential ขยาย keyword limits/think/joint/reflex; regression `hir_rejects_bad_limits_and_deadlines` (กด HProgram ตรง ไม่ผ่าน AST)
  - [x] M3/2c-C2: differential+suites+fuzz ซ้ำหลังแก้ — cargo test 9/9, safety suites 60 ไฟล์ตรง expected ทุกไฟล์, fuzz 300 controlled (ดู DEVELOPMENT_LOG)
  - [x] M3/2c-B5: HIR ratelimits parity — แถว `ratelimits:` ถูก mirror เข้า `HProgram.ratelimits` และ fail-closed เหมือน limits: joint ต้องรู้จัก, ค่า >0+finite, ห้ามแถวซ้ำต่อ joint; ไม่มีแถว = ถูกต้อง (opt-in ตาม SPEC §6); differential ขยาย keyword `ratelimit`; regression `hir_rejects_bad_ratelimits` (กด HProgram ตรง)
  - [x] M3/2c-B6: HIR typed-literal parity — i32 literal เกินช่วงและหารด้วย literal 0 ถูกปฏิเสธใน `walk_expr` โดยใช้ fact `Num(v, unit, is_int)` เดิม ไม่ต้องมี type environment; regression `hir_rejects_bad_typed_literals` (กด HProgram ตรง รวมเคส unit-carried ต้องผ่าน)
  - [x] M3/2c-B7: HIR set-site guard parity — `set` ต้องได้ `guard(<value หน่วยตรง joint>, <joint เดียวกัน>)` เท่านั้น, joint ไม่รู้จักถูกปฏิเสธ; `lower().ty_of` ขยายให้กระจก `ty_of_bin` สำหรับ `*`/`/` (ครอบ unary `-x` และ `rad × dimensionless`) และ joint var อ่านเป็น F64(unit); `Unknown` (เช่น `unwrap_untrusted`) ยัง fail-open ที่ set-site จนกว่า B8 narrowing จะมา — AST checker ยังเป็นด่านแรก; regression `hir_rejects_unguarded_set` (กด HProgram ตรง 4 เคส)
  - [x] M3/2c-B8: HIR present()/unwrap_untrusted narrowing ที่ set-site — `unwrap_untrusted(x)` ตัดสินหน่วยจากโครงสร้าง: `x` ∈ present-set (ตรงจาก `present(...)` ใน then-branch หรือ alias ที่ bind แบบ sequential ใน block เดียวกัน เช่น `let raw = proposal_shoulder`) และ unit ของ proposal ต้นทางต้องตรง joint ของ `set`; นอก present → reject, raw Untrusted เข้า guard → reject; alias ไม่รั่วออกนอก then/else/for block; regression `hir_present_narrowing_at_set_site` (กด HProgram ตรง a–f)
- [ ] M3/2c: ขยาย HIR ให้ครอบ type/unit/deadline/limits ก่อนถอด AST checker (เหลือ binop/call/guard typing ที่ต้องใช้ type environment จริง; `Unknown` จาก user-fn param/return ยังเหลือ fail-open แคบ ๆ ที่ AST checker คุมอยู่จนกว่า B9)

## รอหลักฐานก่อนทำ (Hypotheses)
- [ ] H-HUN-01 loop ยาวกิน CPU: เขียน PoC ที่ไม่ชน i32 overflow ก่อนออกแบบ fuel
- [ ] H-HUN-03 unwrap() ใน checker: หาอินพุตที่ทำให้ panic ให้ได้ก่อนแก้
- [ ] H-HUN-02 memory growth: วัดหน่วยความจำระหว่างรัน loop/stmt ซ้ำ

## งานต่อเนื่อง (ไม่เร่ง)
- [ ] Typed HIR / Effect / Capability (M3 หลัง M1/M2 ผ่าน)
- [ ] LLM integration ผ่าน proposal path เท่านั้น (M4)
- [ ] Codegen/C FFI ขยาย, ROS2 สำรวจ (M5)
- [ ] เปิด GitHub Pages มือครั้งเดียวใน Settings (เจ้าของ repo เท่านั้นทำได้)
