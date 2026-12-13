# SESSION_HANDOFF — HUN (อัปเดต 2026-12-13, HEAD f149d76 v0.3.3)

## อ่านก่อนเริ่มทุก session
1. `AGENTS.md` (invariants + gate) — ห้ามแก้ expected/tests/เกณฑ์เพื่อให้ผ่าน
2. `ROADMAP.md` + `docs/LONG_TERM_PLAN.md` + 3 รายการท้าย `DEVELOPMENT_LOG.md`
3. `git status` / `git log --oneline -5` — ตรวจว่า HEAD ตรงกับด้านล่าง

## สถานะล่าสุด (MEASURED, 2026-12-13)
- Branch `hermes/long-term` = `main` = `699a7e5` (v0.3.2, FF merge ไม่ force); CI main/hermes-long-term/Pages + Release workflow เขียวหมด (runs 49113040287/49113036997/49113040236/49113045086); release ล่าสุด **v0.3.3** ตรวจไฟล์จริงแล้ว (checksum OK, --version 0.3.2); repo PUBLIC
- Gate สด: `gate.cmd` PASS — cargo test 42 lib + 1 bin + 1 integration (tests/cli_numeric.rs) ทั้ง debug/release; suites 60/60
- **B73 (วัดรอบ 7)**: subagent สดอ่าน SPEC+INDEX อย่างเดียว เขียน 20 ข้อลง arm.json ไม่รันเอง, หัวหน้ารัน `scripts/measure_open.py` — HUN kind-level **18/20**, Python strict 17/20 (เกณฑ์คนละชั้นตาม D10); miss HUN: o08 missing-by-design, o18 1 รอบไม่ถึง trap; หลักฐาน inject: o15 reject rc3, o16 motors {0.50rad} จริง — ผลดิบ baseline-hun-b73/ + baseline-py-b73/
- **B74**: HIR ปฏิเสธชื่อตัวแปรไม่ประกาศ fail-closed (`print(unknownvar)` เคย ok เงียบ ๆ) — RED test `undeclared_variable_is_compile_error_not_silent_ok`
- **B75**: CI แดงตั้งแต่ B72 เพราะเทสต์ CLI อยู่ unit test ใน bin (cargo ไม่ตั้ง CARGO_BIN_EXE ให้) — ย้ายไป tests/cli_numeric.rs แล้ว CI เขียว
- **B78 (Phase B)**: mutation score วัดสด **23/23 killed** (19 เดิม + 4 ใหม่ครอบ B67/B70/B74/ratelimit) ใน scripts/mutation_smoke.py; ลง RESULTS.md แล้ว — ไม่มี survivor
- **B77 (release)**: v0.3.2 ออกแล้ว — gate ผ่านบน commit ที่ tag (699a7e5), ตรวจ artifact จริง checksum OK
- **B76**: SPEC consolidation — SPEC-v0/v0.1/v0.2 ย้ายไป docs/archive/ (git mv เนื้อหาเดิม), SPEC.md canonical ฉบับเดียว
- ของค้างเดิมที่ปิดแล้วในรอบนี้: SPEC §10 บรรทัด NaN/inf literal (B64) — commit ใน B73

## งานถัดไป (ตามลำดับ)
1. Phase B หลักปิดแล้ว (B78 mutation 23/23, B79 grammar fuzz) — เหลือ property แบบสุ่มเต็มรูป (ต้องขอเจ้าของก่อนถ้าเพิ่ม dependency; harness เดิมแบบ deterministic ใช้ได้อยู่)
2. ai() provider จริงผ่าน proposal path เท่านั้น (M3) — ปัจจุบันยังเป็น stub fail-closed (D17)
3. Phase C ปิดแล้ว (B80+B81) — MuJoCo robustness วัดซ้ำสดใน B81 แล้ว (friction default ไว้ถูกแล้ว)
4. FF merge hermes/long-term -> main + tag/release เมื่อเจ้าของสั่ง (ทำได้เองตามคำสั่งรอบนี้: ต้องรัน scripts/gate.cmd บน commit ที่จะ tag ก่อนเสมอ — เงื่อนไขเจ้าของ B60)

## ข้อห้ามคงเดิม
ห้ามแก้ expected/test/เกณฑ์ให้ผ่าน • ห้ามเคลมเหนือ Python/Rust โดยไม่มี benchmark วัดซ้ำ • ห้ามต่อ hardware จริง (simulation เท่านั้น)
