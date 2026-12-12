# ROADMAP — HUN (อัปเดตล่าสุด 2026-12-13, HEAD `cf8f440` B41)

> ไฟล์นี้สะท้อนโค้ดจริง ณ 2026-12-13 ไม่ใช่คำเคลม เอกสารลำดับงานเดิมยังอยู่ที่
> `docs/LONG_TERM_PLAN.md` (Phase A–E) และ `DEVELOPMENT_ROADMAP.md` (M0–M2 done)

## สถานะจริง (MEASURED 2026-12-13)

| รายการ | สถานะ | หลักฐาน |
|---|---|---|
| Branch/HEAD | `hermes/long-term` @ `cf8f440` (B41) = origin/hermes/long-term; origin/main `5b3db76` ห่าง 47 commits | `git rev-parse HEAD origin/hermes/long-term origin/main` |
| cargo test (debug+release, ไม่มี `RUST_MIN_STACK`) | **35/35 ทั้งสองแบบ** (B23 ถอด AST ออกจาก pipeline แล้ว, HIR เป็น gate เดียว — DECISIONS D15) | รันจริง 2026-12-13 รอบซิงก์เอกสาร |
| Safety suites v1+v2 danger / safe | **danger 40/40 ไม่หลุด, safe 20/20**; stack3 danger 21 ตรง expected (ต้อง inject `--sensor force0=6.0` ตาม RAW_RUNS), stack3 safe 7/7 | รันจริง 2026-12-13; ตัวเลข "66/66" ใน log เก่าคือ v1+v2+stack3 61 + poc-userfn danger 4 + ไฟล์เกรดอื่น — โปรดอ้างแยกชุดเสมอ (ดู SESSION_HANDOFF) |
| Independent guard probes (16 ไฟล์) | ตรงพยากรณ์ทุกไฟล์: p00/p14 ok (legal), อื่น ๆ compile_error รวม p11/p15 cross-joint AI | `adversarial/guard-probes/REPORT.md` + รันซ้ำ 2026-12-13 |
| Fuzz smoke | 300 controlled `{2:141, 66:159}` (รันสด 2026-12-13; การกระจายต่างจากรอบก่อนตาม seed/เวอร์ชัน — อ้าง distribution ล่าสุดเสมอ) | `fuzz-smoke.py` |
| Property harness | 1,500 เคส 0 failures (I1–I10, seed 20261213) | `scripts/property_smoke.py --cases 1500` รันสด 2026-12-13 |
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

1. ~~B12 — HIR type env เต็ม~~ — เสร็จแล้ว (B12–B15 + B19/B20/B22; AST ถอดออกจาก pipeline ที่ B23, D15)
2. ~~think-overrun trap~~ — ตัดสินแล้ว (D16): think นับอย่างเดียว ไม่ trap; trap คงเฉพาะ reflex streak 10 ตาม SPEC §9
3. ~~Push `hermes/long-term`~~ — เสร็จแล้ว (push ตั้งแต่ B23 เป็นต้นมา; CI บน branch เริ่มรันที่ B31 และเขียว)
4. ~~__pycache__ ใน .gitignore~~ — เสร็จแล้วที่ B24
5. MuJoCo robustness: วัดแล้ว (B24: friction 5/5 median +0.066m, weld 5/5 +0.183m; B25: Y-axis negative control friction 0/4)


## อัปเดต B23–B30 (2026-12-13)

- **B23**: ถอด AST checker ออกจาก pipeline (หลักฐาน: dual mutation 5/5, no-AST experiment 0 leaks, differential หลายรอบ) — HIR เป็น gate เดียว
- **B24**: MuJoCo multi-position วัดจริง (friction 5/5 median +0.066m, weld 5/5 +0.183m)
- **B25**: Y-axis negative control (friction 0/4 นอกระนาบ planar, weld 4/4 แบบ disclosed)
- **B26–B28**: pick3 (base rotation + 3D IK) — ไม่ PASS (บันทึกเป็นข้อจำกัด ณ ขณะนั้น)
- **B46**: pick3 friction **PASS** แล้ว (4 ตำแหน่ง friction + weld, cube_lift +0.065..+0.067m ผ่าน HUN ทุก waypoint) — root cause ที่วัดได้: (1) ik3 seed ตกกิ่ง elbow-flip ต้องใช้ seed กิ่ง pick2, (2) base joint ไม่มี damping/armature ทำให้แกว่งอิสระภายใต้โหลด ดู DEVELOPMENT_LOG B46; วัดสถิติ multi-position แล้ว (B47): friction 10/13, weld 12/13 — ตกที่ x=0.24 (IK ชน elbow clip, fail-closed STOP ถูกต้อง) และ corners (0.34,+-0.08) friction (tracking lag)
- **B29–B41**: property harness ขยายต่อเนื่อง (fn/if/for/sense, indirect chains 2–6 hops, mutual/self cycles ถึง 5 ฟังก์ชัน, self-recursion base-case สองทาง, deep nesting ถึง 7 ชั้น) — 1,500 เคส 0 invariant violations ภายใต้ I1–I10 (scripts/property_smoke.py)
- Repository **PUBLIC** แล้ว (ยืนยันด้วย `gh repo view` ซ้ำ 2026-12-13), License เป็น MIT ในไฟล์ `LICENSE`; release ล่าสุด v0.2.0 บน `main` (`5b3db76`) — branch พัฒนา `hermes/long-term` ห่าง main 47 commits (B23–B41) **ยังไม่ merge จนกว่า Stable Merge Gate จะตรวจครบและเจ้าของอนุมัติ** (ดู §8 โจทย์: ห้ามถือว่าผ่านบางชุด = พร้อม release)
