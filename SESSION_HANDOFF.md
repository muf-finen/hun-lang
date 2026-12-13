# SESSION_HANDOFF — HUN (อัปเดต 2026-12-13)

## อ่านก่อนเริ่มทุก session
1. `AGENTS.md` (invariants + gate) — ห้ามแก้ expected/tests/เกณฑ์เพื่อให้ผ่าน
2. `ROADMAP.md` + `docs/LONG_TERM_PLAN.md` + 3 รายการท้าย `DEVELOPMENT_LOG.md`
3. `git status` / `git log --oneline -5` — ตรวจว่า HEAD ตรงกับด้านล่าง

## สถานะล่าสุด (MEASURED)

- Branch: `hermes/long-term`; HEAD โลคัล `b4ed887` (B51, audit ล้วน — ยังไม่ push); origin/hermes/long-term = `28cda55` (B50, CI เขียว run 49039032782), origin/main = `5b3db76` (ห่าง 57 commits แบบ fast-forward — **ยังไม่ merge รอคำยืนยันเจ้าของ**, B51); remote `https://github.com/muf-finen/hun-lang.git`; repo PUBLIC (ยืนยัน `gh repo view` 2026-12-13), release ปัจจุบัน v0.2.0
- **Gate สดล่าสุด (B51, MEASURED):** `cargo test` 37/37 และ `--release` 37/37; danger 40/40 leak=0; safe 27/27 รวม stack3; stack3 danger 21 inject; guard-probes 16/16 (p15 mismatch เดียวคือพยากรณ์เดิมก่อน fix provenance — compile_error คือถูกแล้ว); redteam-b44 18/18; fuzz 300 `{2:141,66:159}`; property 1,500/0 (I1–I11); C ABI OK; pick2 PASS +0.066; pick3 friction 13/13 + weld 13/13 (B50, gains 2x) — รายละเอียดแยกชุดใน DEVELOPMENT_LOG B42–B51
- **B11 (รอบนี้, รอ commit): fn-param declared unit** — parser เก็บ type annotation ของพารามิเตอร์ (`Func.param_tys`), checker seed param env ด้วย declared type + ตรวจ call-site (รวมปฏิเสธ F64P proposal value ที่หน่วยตรงก็ห้ามเข้า fn เพราะ provenance จะหาย), HIR lower mirror ให้ set-site ตัดสินด้วย declared unit. Regression `fn_param_declared_unit_decides_at_guard` (legal x:rad→ok 0.50rad, wrong-unit x:m→compile_error unit mismatch, provenance launder→compile_error)
  - ขอบเขตที่เหลือ (REASONED): **return type ของ user fn ยังเป็น Unknown** — `guard(ident(x), ...)` ยัง fail-closed ที่ Unknown (B12); param ที่ไม่ annotation ยัง Unknown → guard ปฏิเสธ fail-closed
- **B12 (ต่อจาก B11, commit นี้): declared fn return type ตรวจสองทาง** — `Ctx.ret_ty` + เช็กทุก `return` ตรง declared เป๊ะ + call คืน declared type (mirror ใน HIR); `dimensionless` normalize เป็น unit ว่างที่ `ty_of_annotation`; regression `fn_return_declared_type_decides_both_ways` (body-lie reject, legal ok 0.50rad, wrong-unit guard reject)
- **B13 (commit นี้): HIR binop parity** — `binop_violations` mirror ty_of_bin (wrapper ห้าม arithmetic, +-/มิติ/comparison) + แก้ lower ให้ thread present-narrowing (root cause ของ false-reject ระหว่าง GREEN); regression `hir_rejects_binop_type_lies`
- **B14 (commit นี้): HIR call-site + return typing** — `HFunc.params/ret` จาก declared annotations, walk เช็ก arity/arg types (ห้าม F64P เข้า fn) + return ตรง declared; regression `hir_rejects_call_site_type_lies`
- **B15 (commit นี้): HIR builtins + unknown-call parity** — walk_expr เช็ก builtins ครบ + unknown call fail-closed (mirror ty_of_call); regression `hir_rejects_unknown_and_builtin_lies`
- Gate หลัง B15: `cargo test` 35/35, `cargo test --release` 35/35, danger 66/66, safe 27/27, guard-probes 16/16, fuzz 300 controlled, demo `RESULT: PASS cube_lift=+0.066 m`
- หมายเหตุ runner: `cargo` ไม่อยู่ใน PATH ของ bash session นี้ — ใช้ `export PATH="$HOME/.cargo/bin:$PATH"` (system rustup, toolchain msvc default ตรง AGENTS.md; ห้ามสลับไปใช้ `.rustup` gnu ในโฟลเดอร์โปรเจกต์ปนกัน)
- `demo/__pycache__/` ถูก ignore แล้ว (B24 เพิ่ม `__pycache__/` + `*.pyc` ใน `.gitignore`)

## การตัดสินที่เจ้าของอนุมัติรอบนี้

- `hun-poc/02-think-via-fn-set.hun` เดิมเรียก `evil()` จาก **reflex** จึงควรเป็น `ok` ตาม SPEC §7/C-HUN-03 แต่ test คาด compile_error เพราะ Unknown บังอยู่ — เจ้าของอนุมัติให้แก้ PoC ให้เรียกจาก **think** ตามเจตนาชื่อไฟล์ (คง test เดิม ไม่แก้ expected ให้หลวม) + บันทึกใน ERRATA และคอมเมนต์ในไฟล์

## งานถัดไป (ทำตามลำดับใน ROADMAP.md)

1. think-overrun ตัดสินแล้ว (D16); 2. pick3 PASS แล้ว (B46–B50: friction 13/13, weld 13/13 ผ่าน HUN ทุก waypoint — root causes ที่วัดได้อยู่ใน DEVELOPMENT_LOG); 3. **รอคำยืนยันเจ้าของเพื่อ merge `hermes/long-term` -> `main`** (Stable Merge Gate ผ่านแล้วที่ B51, fast-forward ไม่ต้อง force; Public Release Gate เป็นขั้นแยก); 4. งานต่อเชิงลึก: Cartesian feedback ต่อ waypoint / workspace r<0.23 (ต้องแก้ที่โมเดล/ลิมิตข้อต่อ)
2. ~~รอเจ้าของตัดสิน think-overrun trap (R-ORI-1)~~ — ตัดสินแล้ว D16
3. ~~เติม `__pycache__/` ใน `.gitignore` + push~~ — เสร็จแล้วที่ B24/B31 (push ไป origin/hermes/long-term แล้ว, CI เขียว)

## ข้อห้ามคงเดิม

ห้ามแก้ expected/test/เกณฑ์ให้ผ่าน • ห้ามเคลมเหนือ Python/Rust โดยไม่มี benchmark วัดซ้ำ • ห้ามต่อ hardware จริง (simulation เท่านั้น) • ห้าม push/merge/release เกินที่ได้รับอนุญาต
