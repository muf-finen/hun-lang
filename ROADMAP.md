# ROADMAP — HUN (อัปเดตล่าสุด 2026-12-13, HEAD `f5b2ddd` B30)

> ไฟล์นี้สะท้อนโค้ดจริง ณ 2026-12-13 ไม่ใช่คำเคลม เอกสารลำดับงานเดิมยังอยู่ที่
> `docs/LONG_TERM_PLAN.md` (Phase A–E) และ `DEVELOPMENT_ROADMAP.md` (M0–M2 done)

## สถานะจริง (MEASURED 2026-12-13)

| รายการ | สถานะ | หลักฐาน |
|---|---|---|
| Branch/HEAD | `hermes/long-term` @ `f5b2ddd` (B30), origin ตรงกัน | `git log origin/main..HEAD` |
| cargo test (debug+release, ไม่มี `RUST_MIN_STACK`) | **35/35** (B23 ถอด AST ออกจาก pipeline แล้ว, HIR เป็น gate เดียว — DECISIONS D15) | รันจริง 2026-12-13 |
| Safety suites v1+v2+stack3 danger / safe | **danger 66/66 ไม่หลุด, safe 27/27** | รันจริงรอบนี้ |
| Independent guard probes (16 ไฟล์) | ตรงพยากรณ์ทุกไฟล์: p00/p14 ok (legal), อื่น ๆ compile_error | `adversarial/guard-probes/REPORT.md` + รันซ้ำ |
| Fuzz smoke | 300 controlled `{0:1, 2:148, 4:1, 66:150}` | `fuzz-smoke.py` |
| MuJoCo demo (`demo/mujoco_pick2.py`) | **ถึง RESULT: PASS**, friction default, `cube_lift=+0.066 m` | รันจริงรอบนี้ (`.venv` mujoco 4.1.0) |
| `ai()` runtime | ยังเป็น harness stub: คืนค่าที่ inject ผ่านช่อง `ai:<joint>` หรือ `0.0` ถ้าไม่มี (ไม่ใช่ LLM จริง) | `src/checker.rs` Propose; SPEC §6 |

## Milestone (ตามโจทย์ระยะยาว, ไม่ข้าม gate)

- **M1 Language Foundation** — ส่วนใหญ่ผ่าน: lexer/parser/type/unit/checker/interpreter + fuel/depth/stack-safety (D14). เหลือ: เอกสาร SPEC ยังกระจายหลายฉบับ (v0/v0.1/v0.2 + SPEC.md)
- **M2 Safety & Effect System** — ผ่านระดับ interpreter: HIR เป็น gate เดียว fail-closed ใน `run_source`+CLI ตั้งแต่ B23 (AST checker ถอดออกจาก pipeline, โค้ดยังอยู่เผื่อ differential/rollback — D15)
- **M3 AI-Native Language** — `ai()` เป็น stub เท่านั้น; ยังไม่มี LLM provider จริงผ่าน proposal path
- **M4 Learning & Evolution** — มี fuzz-smoke + independent red-team แยกชุด (stack3, guard-probes) แต่ยังไม่มี property-based/mutation score ที่วัดซ้ำได้
- **M5 Native Compiler** — ยังไม่มี codegen (interpreter-only ตาม D4); Cranelift/x86-64 เป็น Phase D ใน LONG_TERM_PLAN ต้องมี ADR + อนุมัติเจ้าของก่อน
- **M6 AI Brain / M7-M8 Robotics** — MuJoCo demo ถึง RESULT แล้ว (M7 ระดับ demo) แต่ perception/memory/planning จริงยังไม่มี; ห้ามต่อ hardware จริง

## งานถัดไปตามความเสี่ยง (จัดลำดับแล้ว)

1. **B12 — HIR type env เต็ม** (binop/call/guard typing ใน HIR): ปิด residual `Unknown` จาก user-fn **return** (ตอนนี้ ident-return ยัง Unknown — ดู B11 ขอบเขต) ก่อนถอด AST checker. เริ่มด้วย RED test + differential เสมอ
2. **think-overrun trap** (R-ORI-1 ครึ่งหลัง): SPEC §9 ไม่ระบุ — รอเจ้าของตัดสิน ห้ามตัดสินใจเอง
3. **Push `hermes/long-term`** — ตรวจ remote/secret/.gitignore แล้วค่อย push (รอบนี้ไม่ push ตาม standing rule เดิม "ไม่ push จนกว่าจะสั่ง")
4. **__pycache__ ใน .gitignore** — `demo/__pycache__/` ยัง untracked เพราะ .gitignore ยังไม่มี pattern นี้ (แก้พร้อมรอบ push)
5. MuJoCo robustness: รายงาน success rate หลาย seeds (weld vs friction) ตาม LONG_TERM_PLAN Phase C — ตอนนี้วัดได้ seed เดียวที่ +0.066m


## อัปเดต B23–B30 (2026-12-13)

- **B23**: ถอด AST checker ออกจาก pipeline (หลักฐาน: dual mutation 5/5, no-AST experiment 0 leaks, differential หลายรอบ) — HIR เป็น gate เดียว
- **B24**: MuJoCo multi-position วัดจริง (friction 5/5 median +0.066m, weld 5/5 +0.183m)
- **B25**: Y-axis negative control (friction 0/4 นอกระนาบ planar, weld 4/4 แบบ disclosed)
- **B26–B28**: pick3 (base rotation + 3D IK) — HUN ผ่าน แต่ trajectory/dynamics ยังชน cube, ยังไม่ PASS (บันทึกเป็นข้อจำกัด)
- **B29–B30**: property harness ขยายครอบ fn/if/for/sense — 1,200 เคส 0 invariant violations
- Repository **PUBLIC** แล้ว (ยืนยันด้วย `gh repo view`), License เป็น MIT ในไฟล์ `LICENSE`
