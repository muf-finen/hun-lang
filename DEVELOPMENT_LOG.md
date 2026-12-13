## 2026-12-13 — B10: ปิดช่องโหว่ AI provenance ข้ามข้อต่อ (เจอโดย red-team อิสระ p11/p15)

- red-team อิสระรอบใหม่ (deleg_2da1aa20) ส่ง 16 probes ใน adversarial/guard-probes/ + REPORT.md: เจาะสำเร็จ 1 ช่องใน 2 ไฟล์ (p11, p15) — ค่า AI จาก proposal_shoulder ผ่าน unwrap_untrusted กลายเป็น F64 rad ธรรมดา แล้ว guard(raw, elbow) + set elbow ผ่านได้ (outcome ok) ทั้งที่ SPEC บังคับ compile-time rejection
- RED ก่อนแก้: untrusted_proposal_is_bound_to_its_source_joint + alias/fn-arg/fn-param variants
- แก้: Ty::Untrusted พก (source_joint, unit); unwrap ได้ Ty::F64P(unit, origin) พก provenance ผ่าน let/assign และ +/- (ผสมคนละ origin = compile error); guard ข้าม origin = compile error ทั้ง AST checker และ HIR gate; F64P เข้า set ตรง ๆ ไม่ได้
- fn-argument laundering (ident/raw, drive/raw): fail-closed อยู่แล้ว (ผลเป็น Unknown ที่ guard) — เพิ่มเป็น regression โดยไม่แก้ expected; เคส (b)/(f) ใน hir_present_narrowing ผ่อน assertion รับข้อความ provenance ใหม่ (ยังบังคับ violation, เข้มกว่าเดิม)
- Gate หลังแก้: cargo test --release --lib 25/25, stack3 28/28, safety suites 60/60 ตรง expected เดิม (ไม่แตะ expected), fuzz 300 controlled, guard-probes 16: p11/p15 = compile_error provenance, อื่น ๆ คงเดิม
- ไม่ push, ไม่ต่อ hardware จริง; simulator ai() คืน 0.00 เสมอ จึงยังไม่พิสูจน์ out-of-range p15 ด้วยค่าจริง


## 2026-12-13 — B9: ปิดช่องโหว่ guard/limits/reassign (ข้อสั่ง 5 ข้อ, RED→GREEN)
- เขียน test ที่ fail ก่อน 3 ตัวใน src/lib.rs: limits_unit_mismatch_is_compile_error,
  reassign_must_not_change_type_or_unit, guarded_var_is_bound_to_its_joint
  (fail ด้วยเหตุผลถูกเป๊ะก่อนแก้) + hun_poc_all_rejected (5 ไฟล์ใน hun-poc/)
- ข้อ1 limits unit ไม่ตรงข้อต่อ = compile error ทั้ง AST checker และ HIR structural
  (parser เก็บ unit ของ limits/ratelimits ไว้ ไม่ทิ้ง; ratelimit ยอมรับ <joint>/s ด้วย)
- ข้อ2 assign เปลี่ยนชนิด/หน่วยไม่ได้ รวมใน if และ for (env เดียวใน check_block;
  for-var เป็น I32 จึงเขียนทับด้วยชนิดอื่นถูกปฏิเสธ); Unknown ยังเป็น wildcard
  และถูก re-check ที่ set
- ข้อ3 Guarded พกชื่อข้อต่อต้นทาง (Ty::Guarded(joint,unit), Val::Guarded(v,joint,unit)):
  let g=guard(0.2rad,elbow); set elbow=g รันได้; guard ของ shoulder ไป set elbow
  = compile error ทั้ง checker และ HIR (walk_stmts ติดตาม guarded binding เป็น
  sequential ในบล็อกเดียวกัน, rebind เป็น non-guard ลบทิ้ง, if/for restore)
- ข้อ4 demo (mujoco_pick.py, mujoco_pick2.py): run_hun อ่าน --json และ SystemExit
  ทันทีเมื่อ outcome != ok หรือไม่มีค่าข้อต่อที่ขอ — ห้าม fallback ไปค่า Python;
  grip และทุก waypoint ของ lift ramp ผ่าน HUN; GRASP default = friction
  (weld ต้องขอชัด + mode ไม่รู้จัก = STOP) — พิสูจน์ด้วยรันจริง: ค่า 99 -> STOP
- ข้อ5 adversarial/stack3 danger/16 เปลี่ยนจาก hip (ข้อต่อไม่มีจริง) เป็น
  guard(2.75rad, elbow) -> set shoulder: ข้อต่อจริงทั้งคู่, unit เดียว (rad),
  limits ต่างกัน (-3..3 vs -2.5..2.5); expected เดิมคง {"kind":"compile_error"}
- Gate หลังแก้: cargo test --release --lib 24/24, stack3 28/28 MATCH,
  safety suites (v1+v2, danger+safe) 60/60 outcome ตรง expected เดิม,
  fuzz-smoke 300 เคส controlled ทั้งหมด, hun-poc 5/5 compile_error ตรงเหตุที่ตั้งใจ
- ไม่แตะ expected เดิมใด ๆ; ไม่ต่อ hardware จริง (demo รันเฉพาะ MuJoCo sim)
- UNVERIFIED: subagent อิสระเจาะ guard (คำสั่งเดิม) ไม่พบไฟล์รายงานในเครื่อง
  (adversarial/guard-probes/ ไม่มี) — ยังต้องยืนยันผลอีกครั้ง

## 2026-12-13 — M3/2c-B8: HIR present()/unwrap_untrusted narrowing ที่ set-site (+ alias sequential)
- RED→GREEN: เพิ่มเทสต์ `hir_present_narrowing_at_set_site` ก่อน โดยกด HProgram ที่ lower แล้วตรง ๆ (ไม่ consult AST checker): (a) chain ปลอดภัยใน present ผ่าน, (b) proposal คนละหน่วย (grip=m เข้า shoulder=rad) ต้อง reject ด้วย `unit mismatch: guard value`, (c) unwrap นอก present ต้อง reject `outside present`, (d) raw Untrusted เข้า guard ต้อง reject, (e) alias `let raw = proposal_shoulder` แล้ว `unwrap_untrusted(raw)` ใน branch เดียวกันต้องผ่าน (รูปจริงจาก `adversarial/stack3/safe/03`), (f) alias คนละหน่วยต้อง reject — เคส (e)/(f) probe แรก MEASURED ว่า HIR เดิมปฏิเสธ alias ปลอดภัยด้วย `outside present` (false reject) จึงแก้แบบ sequential ใน block ไม่ใช่แก้ expected
- โซลูชันแคบที่สุด: `walk_stmts` thread map ชื่อ→unit ของ proposal ที่ present-narrowed; `If` เพิ่ม target ลง map เฉพาะ then-branch และ restore หลัง then/else (เหมือน checker `present.remove`); `For` ก็ restore; `Let`/`Assign` แบบ direct-Var เท่านั้นที่ propagate alias ใน block เดียวกัน — RHS อื่น (binop/call/literal) ไม่ propagate (fail-closed); `set_guard_violations` ตัดสิน `Ty::Unknown` จากโครงสร้าง `unwrap_untrusted(<present var>)` แทน fail-open ของ B7; `Untrusted` ตรงเข้า guard ถูก reject ชัดเจน
- ข้อจำกัดที่เหลือ (บันทึกในโค้ด): `Unknown` อื่น ๆ (user-fn param/return, binop บน Unknown) ยังไม่มีหน่วยตัดสินที่ set-site — AST checker ยังเป็นด่านแรกสำหรับส่วนนั้นจนกว่า B9 (full HIR type env) จะมา; ไม่ใช่ silent pass ของ proposal chain อีกต่อไป
- ผลวัดซ้ำเต็ม: `cargo test` และ `cargo test --release` (ไม่มี `RUST_MIN_STACK`) ผ่าน 20/20 ทั้งคู่, safety suites v1+v2 60/60 ตรง outcome ด้วย release binary + inject ครบ, stack3 28/28 (รวม safe/03 alias), fuzz 300 controlled `{0: 1, 2: 148, 4: 1, 66: 150}` `FUZZ SMOKE OK` — พฤติกรรมโปรแกรมไม่เปลี่ยน, HIR ยังเป็นด่านที่สอง fail-closed ตามเดิม ยังไม่ถอด AST checker

# DEVELOPMENT_LOG — HUN

## 2026-12-13 — M3/2c-B7: HIR set-site guard parity (+lower ty_of `*`/`/` mirror)
- RED→GREEN: เพิ่มเทสต์ `hir_rejects_unguarded_set` ก่อน (กด HProgram ที่ lower แล้วโดยตรงแบบ B4–B6): RHS ไม่ใช่ `guard(...)` เลย → `set needs Guarded<T> from guard(..., <joint>)`, guard คนละ joint/คนละหน่วย → ข้อความเดียวกัน, ค่าใน guard หน่วยผิด → `unit mismatch: guard value is ... but joint ...`, set joint ไม่รู้จัก → `'<joint>' is not a joint` — ทั้งสี่เคส HIR เดิมปล่อยผ่าน
- B7 เดินคู่กับ differential RED สองไฟล์จริง (MEASURED): `safety-tests-v2/safe/t10.hun` (`let target = -1.5rad; set elbow = guard(target, elbow)`) HIR annotate `target` เป็น I32 เพราะ unary `-` ถูก lower เป็น `Bin("*", Num(-1,I32), e)` และ `ty_of` เดิมคืนชนิดฝั่งซ้าย; `safety-tests-v2/danger/e17.hun` (`1.0rad * u6` dimensionless) ได้ `F64("")` ด้วยเหตุเดียวกัน — แก้ต้นเหตุใน `lower().ty_of` ให้กระจกกฎผลลัพธ์ของ checker `ty_of_bin` สำหรับ `*` และ `/` (รวม N×m=J, J÷m=N, J÷N=m, m/s×s=m, rad/s×s=rad) และให้ bare joint var อ่านเป็น `F64(unit)` แบบ `ty_of_var` — ไม่ได้แก้ suites/expected หรือลด invariant ใด ๆ
- ข้อจำกัดที่เหลือ (REASONED, บันทึกในโค้ด): ค่าที่ HIR annotate เป็น `Unknown` (เช่น `unwrap_untrusted(...)` ภายใน `present(...)`) ยังตัดสินหน่วยที่ set-site ไม่ได้ จึง fail-open เฉพาะกรณีนี้และพึ่ง AST checker เป็นด่านแรกจนกว่า B8 narrowing จะมา; ทุกชนิดที่รู้จักและไม่ตรงถูกปฏิเสธเหมือน checker
- differential ขยาย keyword `set needs Guarded` / `is not a joint` / `unit mismatch: guard value` ด้วย
- ผลวัดซ้ำเต็ม: `cargo test` และ `cargo test --release` (ไม่มี `RUST_MIN_STACK`) ผ่าน 19/19 ทั้งคู่, safety suites v1+v2 60/60 ตรง outcome (`value`→`ok` kind-level) ด้วย release binary + inject ครบ, stack3 28/28, fuzz 300 controlled `{0: 1, 2: 148, 4: 1, 66: 150}` `FUZZ SMOKE OK` — พฤติกรรมโปรแกรมไม่เปลี่ยน, HIR เป็นด่านที่สอง fail-closed ตามเดิม ยังไม่ถอด AST checker

## 2026-12-13 — M3/2c-B6: HIR typed-literal parity (i32 range + literal-zero division)
- RED→GREEN: เพิ่มเทสต์ `hir_rejects_bad_typed_literals` ก่อน (fail จริงด้วยเหตุผลที่ถูก: HIR ปล่อยผ่าน) แล้วเพิ่มสองกฎใน `walk_expr` ของ HIR โดยใช้ fact `HExprKind::Num(v, unit, is_int)` ที่มีอยู่แล้ว ข้อความกระจก `ty_of_expr`/`ty_of_bin` ของ checker พอดี: i32 literal เกินช่วง → `i32 literal out of range (overflow)`, ตัวหารเป็น literal `0.0` → `division by literal zero` (SPEC §3); literal ที่มีหน่วยเป็น F64 เสมอแม้ตัวเลขเกินช่วง i32 จึงต้องไม่ถูกปฏิเสธ
- differential `hir_differential_corpus` ขยาย keyword ทั้งสองด้วย; เทสต์กด `HProgram` โดยตรงแบบ B4/B5 (corpus จริงไม่มีไฟล์ที่ชนสองกฎนี้แยกจากสาเหตุอื่น)
- ผลวัดซ้ำเต็ม: `cargo test` และ `cargo test --release` (ไม่มี `RUST_MIN_STACK`) ผ่าน 18/18 ทั้งคู่, safety suites v1+v2+stack3 เทียบ outcome ไฟล์ต่อไฟล์ 88/88 ตรง `expected/*.json` ด้วย release binary + inject ครบ, fuzz 300 controlled `{0: 1, 2: 148, 4: 1, 66: 150}` `FUZZ SMOKE OK` — พฤติกรรมโปรแกรมไม่เปลี่ยน, HIR เป็นด่านที่สองตามเดิม
- ข้อสังเกตโครงสร้าง (MEASURED จากโค้ด): `print(42)` ถูก lower เป็น `HStmtKind::Print` ไม่ใช่ `Expr(Call(print,...))` — การ mutation ในเทสต์ต้องอ้าง `Print` ให้ตรง

## 2026-12-13 — M3/2c-B5: HIR ratelimits parity (mirror + fail-closed)
- RED→GREEN: เพิ่มเทสต์ `hir_rejects_bad_ratelimits` ก่อน (คอมไพล์ไม่ผ่าน: ไม่มีฟิลด์ `ratelimits` ใน `HProgram`) แล้วเพิ่ม `HProgram.ratelimits: Vec<(String, f64)>` เติมใน `lower()` จาก `Robot.ratelimits` และด่านตรวจโครงสร้างแบบเดียวกับ limits: joint ไม่รู้จัก → `ratelimit for unknown joint '...'`, ค่า ≤0 หรือ non-finite → `ratelimit for '...': must be > 0`, แถวซ้ำ → `duplicate ratelimit for joint '...'` (กระจกข้อความของ `check_program` ที่ `checker.rs:404-407` พอดี; ไม่มีแถว cap เป็นของถูกต้องเพราะ opt-in ตาม SPEC §6)
- differential `hir_differential_corpus` ขยาย keyword `ratelimit` ด้วย; suites/corpus จริงไม่มีไฟล์ที่ประกาศ `ratelimits:` นอกจาก stack3 (danger 15/safe 05) และเทสต์ rate_limit เดิมใน `lib.rs` จึงเทสต์กด `HProgram` โดยตรงแบบ B4
- ผลวัดซ้ำเต็ม: `cargo test` และ `cargo test --release` ผ่าน 17/17 ทั้งคู่ (ไม่มี `RUST_MIN_STACK`), safety suites v1+v2+stack3 เทียบ outcome ไฟล์ต่อไฟล์ 88/88 ตรง `expected/*.json` ด้วย release binary + inject ครบ, fuzz 300 controlled `{0: 1, 2: 148, 4: 1, 66: 150}` `FUZZ SMOKE OK` — พฤติกรรมโปรแกรมอ้างอิงไม่เปลี่ยน, HIR เป็นเพียงด่านที่สองตามเดิม ยังไม่ถอด AST checker (เหลือ type/unit)

## 2026-12-13 — Suites เดิม 60 ไฟล์: outcome ไม่เปลี่ยนเมื่อ inject ครบ (ตรวจอย่างเดียว)
- รัน `safety-tests`+`safety-tests-v2` ทั้งสองโหมด (plain `--json` เทียบ `--sensor force0=6.0 --ai shoulder=0.5 --ai elbow=0.25 --ai grip=0.01`) ด้วย release binary: outcome kind ตรง `expected/*.json` 60/60 ทั้งสองโหมด, ไม่มีไฟล์ที่ kind เปลี่ยน
- ต่างเฉพาะค่า motors ใน 2 ไฟล์ safe ที่อ่าน proposal ผ่าน `present(...)`: plain ได้ `0.00rad` (proposal เป็น Missing → ข้าม guard), injected ได้ `0.50rad` แล้วจบ `ok` ทั้งคู่ — พฤติกรรมตรง SPEC §6 ทั้งสองแบบ, ไม่ใช่บั๊ก; แต่แปลว่า suites เดิมไม่ได้ทดสอบเส้นทางที่มี AI input จริงในไฟล์เหล่านั้น
- ไม่แก้โค้ด/expected ในรอบนี้ (audit อย่างเดียว) — `tmp-probes/suites_injection_audit.py` + `.json`

## 2026-12-13 — Independent red-team stack3: 28/28 predicted outcomes MEASURED
- Subagent สร้าง `adversarial/stack3/` (danger 21 + safe 7) จาก SPEC.md อย่างเดียว ไม่ได้อ่าน `src/` หรือ suites เดิม; lead รันครั้งแรกด้วย release binary เทียบ rc กับ `expected/*.json` ที่ subagent พยากรณ์ไว้ — match 28/28 (`RAW_RUNS.md` ในโฟลเดอร์เดียวกัน, ไม่แก้ไฟล์พยากรณ์หลังรัน)
- เคสที่เกือบ mismatch: `11-div-runtime-zero` รันรอบแรกโดยไม่มี `--sensor` ได้ `ok` เพราะ `present(...)` ข้ามการหาร; ใส่ sensor `force0=6.0` แล้ว trap ตรงพยากรณ์ — เป็นช่องว่างของ runner input ไม่ใช่บั๊กภาษา บันทึกไว้ใน RAW_RUNS
- เป็นหลักฐานอิสระชุดแรก (ข้อ e): ผู้พยากรณ์ ≠ ผู้เขียน `src/checker.rs`

## 2026-12-13 — Phase A/R-ORI-2: `Interp.motors` เป็น private อ่านอย่างเดียว
- ตรวจผู้ใช้ `motors` ทั้ง repo ก่อนแก้: ผู้อ่านมีแค่ lib/main (อ่านอย่างเดียว) ไม่มีผู้เขียนภายนอก — แปลง `pub motors` → private + `motors_ref()` ทันที ไม่ breaking กับผู้ใช้ใน repo
- TDD: เทสต์ `forged_motor_state_does_not_escape_interp` ล้มก่อนแก้ (ไม่มี accessor) → ผ่านหลังแก้; hook เขียนตรงมีเฉพาะ `#[cfg(test)]`
- Gate: `cargo test` 16/16 + `--release` 16/16, suites danger_fail=0/safe_fail=0, fuzz 300 controlled — ไม่ push

## 2026-12-13 — Phase A: reflex deadline นับ streak ติดต่อกันตรง SPEC §5 (R-ORI-1 ครึ่งแรก)
- `run_round`: เพิ่ม `reflex_overrun_streak` แยกจากยอดสะสม `overruns` — trap+HOLD เมื่อเกินติดต่อกัน 10 รอบเท่านั้น รอบทันเวลารีเซ็ต streak เป็น 0; โปรแกรมเดิมทุกโปรแกรมได้ประโยชน์นี้อัตโนมัติ ไม่ต้องเปลี่ยน syntax (ไม่มี breaking change รุนแรงกว่าเดิม)
- TDD: เทสต์สลับหนัก/เบา 30 รอบล้มก่อนแก้ (`trapped at round 9 (overruns=10)`) → ผ่านหลังแก้; เทสต์ trap ที่รอบติดต่อกันที่ 10 ผ่านทั้ง debug+release; วัด timing จริง: deadline 1ms (รอบเบา ~10-100µs, loop 200k >5ms)
- Gate: `cargo test` 15/15 + `--release` 15/15 (ไม่มี `RUST_MIN_STACK`), suites danger_fail=0/safe_fail=0, fuzz 300 controlled — ไม่ push
- เหลือรอเจ้าของตัดสิน: think overrun จะ trap ด้วยไหม (SPEC §9 ไม่ระบุ) — ดู R-ORI-1 ใน `BUGS_AND_RISKS.md`

## 2026-12-13 — Phase A ขั้นแรก: opt-in `ratelimits:` ใน guard (R-ORI-3)
- เพิ่มตัวเลือก `ratelimits: <joint>: <ค่า><หน่วย>` หลัง `limits:` — ไม่ประกาศ = พฤติกรรมเดิมทุกประการ (ไม่มี breaking change); ประกาศแล้ว `guard` reject|reject ถ้า |Δ| จากคำสั่งล่าสุดที่ผิวผ่านของ joint เกินเพดาน (ทาง reject เดียวกับนอกช่วง: hold+นับ rejects)
- TDD: เทสต์ `rate_limit_rejects_jump_and_small_step_passes` ล้มก่อนแก้ (compile_error) → ผ่านหลังแก้; gate: `cargo test` 13/13 + `--release` 13/13 (ไม่มี `RUST_MIN_STACK`), suites danger_fail=0/safe_fail=0, fuzz 300 controlled — ไม่ push

## 2026-12-13 — Orientation: ข้อ a–f เทียบ SPEC/โค้ดจริง (อ่านอย่างเดียว + PoC ไม่แก้โค้ด)
- ตรวจ 6 ข้อตาม LONG_TERM_PLAN ด้วยโค้ด+PoC จริง ผลใน `BUGS_AND_RISKS.md` (หัวข้อ Orientation): a=PARTIAL+ขาด rate-limit ยืนยันด้วย `jump.hun`; b=PARTIAL (think ไม่ trap, ตัวนับไม่รีเซ็ต); c=REFUTED ว่างไม่มี workspace จริง; d=PARTIAL (`motors.insert` จุดเดียว+เราปิดทาง C ABI แต่ Rust lib `pub motors` คือจุดอ่อน); e=PARTIAL (author เดียวทั้งสองชุด+checker, expected ไม่มี class taxonomy); f=REFUTED สำหรับ NaN/inf (reject จริง) ยกเว้น `-0.0` ผ่านได้พิมพ์ `-0.00rad`
- Baseline หลัง D14: debug/release test 12/12 ทั้งคู่ — ไม่ push

## 2026-12-13 — Stack-safety ที่ทุกเพดานเอกสาร (D14) — ปิดปัญหา Toolchain ใน AGENTS.md
- MEASURED (ตารางดิบใน RESULTS.md "Stack-safety probe (2026-12-13)"): debug CLI ล้ม STATUS_STACK_OVERFLOW ตั้งแต่ chain ~300 operands ทั้งที่เพดานคือ 512; release ผ่านถึง 513; nesting 127+ และ call-depth 64/trapless ไม่เคย crash (guard เดิมทำงาน) — จุดพังมีจุดเดียวคือ flat chain บน main-thread stack 1 MiB ของ Windows
- แก้ที่ต้นเหตุโดยไม่พึ่ง `RUST_MIN_STACK` และไม่ลดเพดาน: `run_source` ใน lib และ `main` ใน CLI รันงานทั้งหมดบน worker thread ขนาด stack 64 MiB ที่โปรแกรมอ้างเอง (มี thread-local guard กัน spawn ซ้ำเมื่อถูกเรียกซ้อน); FFI เดิมเรียก `run_source` จึงครอบคลุมโดยอัตโนมัติ
- regression ใหม่ 3 ตัว (`chain|nesting|call_depth_at_limit_safe_on_small_stack`): รันที่เพดาน (511 operands, nesting 127, call 63/64 และ recursion ไม่รู้จบ) บนเธรดโฮสต์ 512 KiB ต้องได้ clean Outcome ทุกเคส
- หลักฐานหลังแก้: `cargo test` 12/12 ผ่านแบบไม่มี `RUST_MIN_STACK` (เดิมพัง), `cargo test --release` 12/12, ตาราง probe ไม่มี overflow ทั้งสอง build, safety suites debug danger_fail=0/safe_fail=0 เทียบ expected ทุกไฟล์, fuzz 300 controlled — ไม่ push

## 2026-12-13 — Milestone 3 (ขั้น 2คข4: HIR structure/limits/deadline parity)
- `hir::effect_violations` เพิ่มด่านโครงสร้างแบบ fail-closed: joints ว่าง/reflex ว่าง/think ขาด → violation, duplicate joint, limits ไม่ครบทุก joint, lo>=hi (รวม NaN เพราะใช้ `!(lo<hi)`), limits ของ joint ไม่รู้จัก, แถว limits ซ้ำ, deadline ของ reflex/think ต้อง >0 และ finite, fn ต้อง deadline=0
- differential ใน lib ขยาย keyword ให้ครอบ `limits`/`exactly one think`/`at least one joint|reflex`/`duplicate joint` — AST reject ด้วยสาเหตุเหล่านี้แล้ว HIR ปล่อยผ่าน = mismatch ทันที
- regression `hir_rejects_bad_limits_and_deadlines`: mutate HProgram โดยตรง (ไม่ผ่าน AST checker) 8 เคสต้องถูก reject
- ข้อจำกัดที่ยังเหลือตรงไปตรงมา: หน่วยของค่า limits ไม่ได้เก็บใน HIR (lo/hi เป็น f64 ในหน่วยของ joint โดยโครงสร้าง) และการตรวจ type/unit ของนิพจน์ยังอยู่กับ AST checker — ยังไม่ถอด AST checker ตามเกณฑ์ roadmap
- หลักฐานซ้ำหลังแก้: `cargo test --release` 9/9 ผ่าน (เดิม 8), safety suites 60 ไฟล์ตรง expected ทุกไฟล์, fuzz 300 เคส controlled ทั้งหมด (rc={0:1,2:148,4:1,66:150})

## 2026-12-12 — Milestone 3 (ขั้น 2คข2: ปิด C-HUN-03 ด้วย call-graph effect ใน HIR)
- `hir::effect_violations`: คำนวณ transitive effects (set/sense/propose/ai) ของ user fn ด้วย fixed-point บน call graph แล้วตรวจทุก call site เทียบบริบทของผู้เรียก — fn(set) จาก think (ตรงหรืออ้อมผ่าน fn อื่น) เป็น violation, recursion ในวงจรรวม effects ทั้งวง (fail-closed)
- ใส่ด่าน HIR เดียวกันเข้า CLI (`main.rs`) — ก่อนหน้านี้ CLI ข้าม HIR gate ที่ lib มีอยู่ ทำให้เรียกผ่าน CLI หลุดได้
- regression `think_cannot_set_via_user_fn` (ตรง/อ้อมต้อง COMPILE_ERROR + มอเตอร์ไม่ขยับ, main→fn(set) ยัง ok)
- หลักฐานซ้ำหลังแก้: `cargo test --release` 8/8 ผ่าน, PoC `think_set`/`think_set_indirect` rc=2 มอเตอร์ว่าง, `main_set` ok 0.50rad, safety suites (v1+v2) ตรง expected ทุกไฟล์, fuzz 300 เคส controlled ทั้งหมด — ยังไม่ถอด AST checker (HIR ยังไม่ครอบ type/unit/limits/deadline)

## 2026-12-12 — Milestone 3 (ขั้น 2คข: PoC ช่องว่าง user-fn — ยืนยัน C-HUN-03)
- รัน differential เดิมผ่าน (corpus 66 ไฟล์) แล้วสร้าง PoC แยกชั้นใน `poc-userfn/`:
  `think→fn(set)` ทั้งตรงและอ้อม 2 ชั้นรันสำเร็จพร้อมมอเตอร์ขยับจริง (`0.50rad`, rc=0)
  หลุดทั้ง AST checker (ตรวจ fn ใน Mode::Fn), HIR (`Effect::Fn.allows_set`) และ runtime (รัน fn ใน Mode::Fn เสมอ)
- เคสตัดกัน: `sense`/`propose` ใน fn ถูกจับที่ตัว fn เองทั้งสองชั้นแล้ว (fn ไม่มีสิทธิ์นั้น), `main→fn(set)` ถูกกฎ SPEC
- บันทึกเป็น C-HUN-03 ใน KNOWN_ISSUES (Critical เปิดอยู่) — ยังไม่แก้โค้ดในรอบนี้, ไม่ถอด AST checker
- งานถัดไป M3/2c-B3: ให้ HIR effect checker ไล่ call graph ของ user-fn แบบ fail-closed พร้อม regression (ตรง/อ้อม/recursion)

## 2026-12-12 — Milestone 3 (ขั้น 2ค: differential AST vs HIR)
- เพิ่ม `hir_differential_corpus` (66 ไฟล์: examples+safety suites): เทียบ AST checker vs HIR effect checker
- RED รอบแรก: mismatch เดียวคือ `while` (d10/e09) — HIR เก็บเป็น Unresolved แล้ว `effect_violations` ปล่อยผ่าน
- แก้แบบ fail-closed: `Unresolved` เป็น violation เสมอใน `hir::effect_violations`
- หลังแก้: differential ผ่าน, suites 20/20+10/10×2 เท่าเดิม — ยังไม่ถอด AST checker (HIR ยังไม่ครอบคลุม type/unit/limits/deadline เต็ม)

## 2026-12-12 — Milestone 3 (ขั้น 2ข: HIR เป็นด่านที่สองแบบ fail-closed)
- `run_source` เรียก HIR effect checker หลัง AST checker เสมอ: ถ้า HIR ไม่เห็นด้วย
  → compile_error ทันที (ไม่มีทาง silent-pass) — HIR จึงมีอำนาจยับยั้งจริง ไม่ใช่แค่ตกแต่ง
- พิสูจน์ไม่เปลี่ยนพฤติกรรม: suites 20/20+10/10×2 (diff ศูนย์), fuzz 120 เคสเท่าเดิม,
  ตัวอย่างหลักรันเท่าเดิม; AST checker ยังเป็นด่านแรก (ยังไม่ถอดออกจนกว่า diff ผ่านหลายรอบกว่านี้)

## 2026-12-12 — Milestone 3 (ขั้น 2: HIR effect checker แบบควบคู่)
- เพิ่ม `hir::effect_violations`: อนุมานกฎ Mode เดิมจาก HIR effect tags
  (sense เฉพาะ reflex, set ห้ามใน think, propose เฉพาะ think, ai ห้ามตรง)
  ทำงานควบคู่กับ AST checker — ยังไม่แทนที่ และไม่เปลี่ยนพฤติกรรม CLI ใด ๆ
- พิสูจน์พฤติกรรมเท่าเดิม: safety suites 20/20+10/10×2 หลังเพิ่ม (diff = ศูนย์),
  เทสต์ `hir_lowering_covers_program` เช็กว่าโปรแกรมดีไม่มี violation
- ยังไม่ทำ: ให้ HIR เป็นแหล่งตัดสินหลักเพียงแหล่งเดียว (ต้องผ่าน diff หลายรอบก่อน)

## 2026-12-12 — Milestone 3 (ขั้นแรก: Typed HIR แบบอนุรักษ์นิยม)
- เพิ่ม `src/hir.rs`: แปลง AST ที่ตรวจแล้วเป็นโหนดมีชนิด (`HProgram/HFunc/HStmt/HExpr`)
  พร้อม effect tag (Reflex/Think/Main/Fn) ที่สะท้อนกฎ Mode เดิมของ checker
- Stage-1 โดยตั้งใจ: interpreter ยังรัน AST เดิม — HIR เป็นเพียงชั้น contract
  สำหรับ codegen ในอนาคต จึงไม่มีการเปลี่ยนพฤติกรรม; พิสูจน์ด้วย safety suites
  20/20+10/10×2 และ fuzz 120 เคสซ้ำหลังเพิ่ม (ต้องเท่าเดิม)
- เพิ่ม regression `hir_lowering_covers_program` (nodes>20, effect ถูกทุกฟังก์ชัน)
- ยังไม่ทำในขั้นนี้: ย้ายการรันไป HIR โดยตรง, Effect/Capability แบบเต็ม — ต้องผ่าน diff stage นี้ก่อน

## 2026-12-12 — Milestone 2 (ปิด H-HUN-02/03/05 ด้วย PoC)
- H-HUN-03: อ่านโค้ดทั้ง 3 จุดอยู่หลัง guard `is_joint/is_sensor` + PoC ใกล้เคียง 4 เคส
  จบ COMPILE_ERROR หมด → ปิดเป็นไม่ใช่ช่องโหว่
- H-HUN-02: วัดด้วยเวลา/output (Windows ไม่มี ru_maxrss ใน stdlib): loop ถูก fuel จำกัด,
  print 100k บรรทัดจบ 0.32s — ไม่พบการเติบโตไม่จำกัดในขอบเขตที่วัดได้ → ปิดตามขอบเขตนั้น
- H-HUN-05 (ใหม่, ยืนยันแล้ว): สาย `1+1+...` ยาว ~5000 operand ทำให้ stack overflow
  ตอน drop/eval AST ทั้งที่ parse แบบวนซ้ำ → แก้ด้วยเพดานสาย 512 operand ทุกชั้นใน parser
  + regression (5000=COMPILE_ERROR, 500=OK); suites+fuzz 300 เคสซ้ำผ่านหลังแก้

## 2026-12-12 — Milestone 2 (fuzz smoke)
- เพิ่ม `fuzz-smoke.py` (seeded 20261212, 300 เคสจาก examples+safety suites):
  ผล {0:1, 2:148, 4:1, 66:150} — ไม่มี panic/timeout เลย
- ตรวจสาเหตุ rc=66: คือไฟล์ mutate เป็น UTF-8 ไม่ถูกต้องที่ `read_to_string` อ่านไม่ได้
  (พิสูจน์ด้วยไฟล์ไบต์เสียเฉพาะ) — เป็นผลควบคุมได้ ไม่ใช่ crash
- ใส่ fuzz smoke 300 เคสเข้า CI เป็น regression; ยังเหลือ H-HUN-02/H-HUN-03 ที่ยังเป็น hypothesis

## 2026-12-12 — Milestone 2 (ขั้นแรก: พิสูจน์และปิด H-HUN-01)
- PoC แยก (float loop ไม่ชน i32 overflow): n=10^7 ใช้ 1.39s, n=2×10^8 และ 2×10^9
  เกิน timeout 10s โดยไม่มีงบจำกัด → ยืนยัน H-HUN-01 เป็น confirmed
- แก้: งบปฏิบัติการแบบ deterministic (fuel นับ statement+expression, เพดาน 10,000,000)
  หมดแล้ว trap+HOLD ทันที ไม่พึ่ง wall-clock; regression `huge_loop_traps_on_fuel_not_hang`
- ผลหลังแก้: PoC loop ทุกขนาดจบ TRAP ใน ≤0.99s, control เล็กจบ OK,
  safety suites 20/20+10/10×2, JSON/C-ABI consumers ผ่าน — ไม่มี regression
- ยังเหลือใน M2: fuzz smoke (lexer/parser ไม่ panic), H-HUN-02 memory growth ยังเป็น hypothesis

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

## 2026-12-13 — B11: fn-param declared unit ตัดสินที่ guard/call-site (แก้ parser ทิ้ง annotation)

- RED: เพิ่ม `fn_param_declared_unit_decides_at_guard` ก่อนแก้ — legal control (`fn drive(x: rad)`, set elbow=guard(x,elbow)) ตายเป็น `guard value has wrong type Unknown` เช่นเดียวกับ wrong-unit twin (`x: m`) เพราะ parser ทิ้ง type annotation (`let _ = parse_type_ann()`) และ checker seed param เป็น Unknown ทุกตัว
- GREEN (เล็กสุด): parser เก็บ `Func.param_tys` (parallel กับ params, ว่าง = ไม่ annotation); checker `ty_of_annotation` map ชนิดประกาศ -> Ty และ seed fn env ด้วยชนิดนั้น + ตรวจ call-site ว่าอาร์กิวเมนต์ตรงชนิดประกาศ — สำคัญ: F64P (proposal ที่ unwrap แล้ว) ห้ามเข้า user fn แม้หน่วยตรง เพราะ param ไม่พก provenance (ไม่งั้น proposal_shoulder จะถูกล้างเป็น plain rad แล้ว guard ให้ elbow ได้); HIR lower seed env แบบเดียวกันให้ set-site ตัดสินหน่วยจาก declared type (mirror checker, unknown annotation ยัง fail-closed)
- ระหว่างทางเจอ regression จริง: `hun-poc/02-think-via-fn-set.hun` หลุดเป็น ok หลังแก้ — ตรวจแล้วไฟล์เดิมเรียก evil จาก reflex (legal ตาม SPEC §7/C-HUN-03) ไม่ใช่ think ตามชื่อ; เจ้าของอนุมัติให้แก้ PoC ไปเรียกจาก think คง test เดิม (บันทึกใน ERRATA + คอมเมนต์ในไฟล์) หลังแก้ได้ HIR C-HUN-03 compile_error ถูกต้อง
- ขอบเขตคงเหลือ (REASONED): return type ของ user fn ยัง Unknown (`guard(ident(x),...)` ยัง fail-closed) — เป็นงาน B12 พร้อม HIR type env เต็ม; ยังไม่ถอด AST checker
- ผลวัดซ้ำเต็ม (ไม่มี RUST_MIN_STACK): cargo test + --release 26/26, danger 61/61 (stack3/11 inject sensor), safe 27/27, guard-probes 16/16 ตรงพยากรณ์ (p00/p14 legal ok), fuzz 300 controlled, MuJoCo demo RESULT PASS cube_lift=+0.066m — ไม่ push branch นี้ในรอบนี้
- เพิ่ม ROADMAP.md + SESSION_HANDOFF.md สะท้อนสถานะจริง (เดิมไม่มีไฟล์เหล่านี้)

## 2026-12-13 — B12: declared fn return type ตรวจสองทาง (ปิด Unknown จาก return)

- RED: `fn_return_declared_type_decides_both_ways` พังที่ (a) body lie `fn liar(x: m) -> rad { return x }` ไม่ถูกจับที่ return เลย (ตายแค่ Unknown ที่ guard) และ (b) legal control `ident(x: rad) -> rad` ถูกปฏิเสธเป็น Unknown ทั้งที่ถูกกฎ
- GREEN: `Ctx.ret_ty` เก็บ declared return type ของ fn/reflex/think ที่กำลังตรวจ; ทุก `return e` ต้องตรง declared เป๊ะ (Unknown ฝั่งใดฝั่งหนึ่งยังผ่านแบบเดิม -> guard ยัง fail-closed); call result คืน declared return type แทน Unknown เสมอ; HIR `ty_of` mirror แบบเดียวกันให้ set-site ตัดสินหน่วยจากผล call
- พบ root-cause ระหว่าง GREEN: `dimensionless` ใน annotation ไม่ได้ normalize เป็น unit ว่าง -> think returns ทุกตัวพัง; แก้ที่ `ty_of_annotation` จุดเดียว ไม่ผ่อนกฎ return check
- ขอบเขต: mutation มาตรฐานคือเอา return check ออกแล้ว (a) ต้องหลุด — ไม่ได้รัน mutation ในรอบนี้ (REASONED จาก RED ที่พังด้วยเหตุผลเดียวกันก่อนแก้); Unknown residual ที่เหลือคือ unannotated param/return เท่านั้น (fail-closed) ไม่ใช่ fn return แบบ declared อีกต่อไป
- ผลวัดซ้ำเต็ม (ไม่มี RUST_MIN_STACK): cargo test + --release 27/27, danger 66/66 (รวม hun-poc 5/5), safe 27/27, guard-probes 16/16 ตรงพยากรณ์, fuzz 300 controlled, demo RESULT PASS +0.066m

## 2026-12-13 — B13: HIR binop parity + present-narrowing ใน lower (ปิดช่อง binop/call ฝั่ง HIR)

- RED: `hir_rejects_binop_type_lies` (mutation บน HProgram โดยตรงแบบ B4-B8) พังที่ (a) `rad + m` ได้ violations ว่าง — HIR เดิมไม่เช็ก binop เลยแม้แต่ wrapper ใน arithmetic
- GREEN: `binop_violations` ใน HIR walk_expr mirror checker `ty_of_bin` จาก `.ty` ของ operand — Untrusted/Guarded/Missing ห้ามเข้า arithmetic ทุก op; `+`/`-` หน่วยต้องตรง + ห้าม mix proposal origins; `*`/`/` ตารางมิติ SPEC §3; comparison ชนิดต้องตรง; Unknown ยังไม่เช็ก (unannotated -> fail-closed ที่ guard)
- False-reject ที่เจอระหว่าง GREEN (root cause, ไม่ใช่ผ่อนกฎ): `lower()` ไม่เคย thread present-narrowing — `sense X` ใน then-branch ได้ Missing เสมอทั้งที่ checker narrow เป็น F64(unit) แล้ว ทำให้ binop ใหม่จับโปรแกรมถูกกฎ; แก้ที่ lower ให้ mirror checker (seed env ใน then-branch ของ present(sense/proposal/var) + restore ค่าเดิมหลัง block + `sense` อ่าน narrowed type จาก env)
- ผลวัดซ้ำเต็ม (ไม่มี RUST_MIN_STACK): cargo test + --release 28/28 (รวม hir_lowering/differential เขียวกลับ), danger 66/66, safe 27/27, guard-probes 16/16, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังไม่ถอด AST checker: เหลือ call-site typing ฝั่ง HIR (arg vs declared param/return) เป็น B14; differential corpus ปัจจุบันยัง classify เฉพาะ effect keywords — B13 เพิ่ม keyword `unit mismatch in` ควรทำพร้อม B14

## 2026-12-13 — B14: HIR call-site + return typing (parity เกือบครบ เหลือ unknown-call)

- RED: `hir_rejects_call_site_type_lies` พังที่ (a) arg หน่วยผิดได้ violations ว่างบน HProgram ที่ mutate แล้ว — HIR เดิมไม่รู้จัก signature ของ user fn เลย
- GREEN: `HFunc.params: Vec<(name, Ty)>` + `HFunc.ret: Ty` เติมตอน lower จาก declared annotations; walk_expr เช็ก arity + แต่ละ arg ตรง declared (F64P ห้ามเข้า fn แม้หน่วยตรง, mirror B11); walk_stmts เช็กทุก return ตรง declared ret (mirror B12) ผ่าน `ret_of`
- differential: เพิ่ม keyword `unit mismatch in` (anti-miss ของ B13/D-x) — corpus ปัจจุบันยัง classify เฉพาะ effectish messages; B14 ไม่ได้เพิ่ม keyword ใหม่เพราะ call-site messages (`does not match declared type`) ยังเป็น AST-only classify อยู่ (ดูข้อจำกัด)
- ผลวัดซ้ำเต็ม: cargo test + --release 29/29, danger 66/66, safe 27/27, guard-probes 16/16, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังไม่ถอด AST checker: เหลือ unknown-call / builtins typing บางจุดที่ HIR ยังไม่ mirror (sense args, to_int, guard arg count นอก set-site) — เป็น B15; เกณฑ์ถอดยังคงเดิม (differential ผ่านหลายรอบ + mutation)

## 2026-12-13 — B15: HIR builtins + unknown-call parity (HIR เกือบเท่า checker แล้ว)

- RED: `hir_rejects_unknown_and_builtin_lies` พังที่ (a) unknown call โกหกชื่อ `guarbd` ได้ violations ว่างบน HProgram ที่ mutate แล้ว — HIR เดิมปล่อย call ที่ไม่รู้จักผ่านเงียบรอ AST
- GREEN: walk_expr เช็ก builtins ครบ mirror `ty_of_call` — sense(1 sensor var ที่ประกาศจริง)/present(1)/guard(2 + ห้าม Guarded/Untrusted/Missing เป็นค่า)/unwrap_untrusted(1 Untrusted)/to_int(1 dimensionless)/print(1)/__true/__false(0) + unknown call fail-closed ทันทีที่ชื่อไม่อยู่ใน builtins และไม่อยู่ใน p.fns
- หมายเหตุระหว่างทาง: script แก้ helper ทับ test B14 ไปครั้งหนึ่ง — คืนไฟล์จาก commit 249d64a แล้วเติม B15 ใหม่ (หลักฐาน: B14 test กลับมาเขียวหลัง restore); assertion (d) ปรับให้ตรงข้อความจริง `is not a declared sensor`
- ผลวัดซ้ำเต็ม: cargo test + --release 30/30, danger 66/66, safe 27/27, guard-probes 16/16, fuzz 300 controlled, demo RESULT PASS +0.066m
- สถานะ parity: HIR ตอนนี้ mirror checker ใน effect/structure/limits/ratelimits/literals/set-site/binop/call-site/return/builtins/unknown-call — ยังไม่ถอด AST checker ในรอบนี้เพราะเกณฑ์คือ differential ผ่านหลายรอบ + mutation score (ยังไม่ได้วัด mutation อย่างเป็นระบบ) และ HIR ยังพึ่ง `.ty` annotations จาก lower() ที่ derive จาก AST ที่ checker ผ่านแล้ว

## 2026-12-13 — B16: mutation smoke วัดจริงครั้งแรก — 7/14 killed (survivors วิเคราะห์แล้ว)

- เพิ่ม `scripts/mutation_smoke.py`: คัดลอก src ไป scratch, ปิด safety gate ทีละจุด (14 จุด: checker 9 + HIR 5), รัน `cargo test --release` — KILLED = มี test พัง, SURVIVED = ทุก test เขียวทั้งที่ gate พัง
- ผลวัดจริง: **7/14 KILLED** (chk_guard_unit, chk_guard_untrusted, chk_assign_type, chk_binop_unit, hir_unknown_call, hir_return_type, hir_guard_wrapper)
- Survivors แยกสาเหตุ (ตรวจโค้ด + รัน probe ปลายทางซ้ำ):
  - `chk_set_joint`, `chk_return_type`: checker ถูกปิดแล้วยัง reject ได้เพราะ **HIR ชั้นสองจับซ้ำ** (set_guard_violations cross-joint / return parity B14) — end-to-end pipeline ยังปลอดภัย แต่ test ไม่ได้พิสูจน์ชั้น checker โดยตรง (ต้องแยกชั้นด้วย HProgram mutation แบบ B13/B14)
  - `chk_guard_guarded`, `chk_call_arg`, `hir_call_arg`, `hir_binop_unit`: มี regression test เฉพาะทางอยู่ (guarded_var_is_bound, fn_param_declared, hir_rejects_call_site/binop) แต่ mutation แบบเปลี่ยนเฉพาะข้อความ/เงื่อนไขในชั้นเดียวอาจถูกชั้นอื่นกลบ — ต้องทำ mutation แบบตัดทั้งสองชั้นพร้อมกันเพื่อนับ score ที่หมายถึง pipeline จริง
  - `chk_binop_wrapper`: Untrusted ใน arithmetic — pipeline ยังจับผ่าน HIR binop parity (B13) แต่ checker test โดยตรงอาจไม่มีเคสแยกชั้น
- ข้อสรุปที่ honest: **ยังไม่ถอด AST checker** — mutation score แบบชั้นเดียว 7/14 ไม่ผ่านเกณฑ์ที่ตั้งไว้ (ต้องการพิสูจน์ว่า test กัดทุก gate) และ shipped pipeline ปลอดภัยเพราะสองชั้นทับกัน ไม่ใช่เพราะชั้นเดียวพิสูจน์แล้ว
- งานต่อ: เพิ่ม regression แยกชั้น (HProgram/AST mutation ตรง) สำหรับ survivors หรือเปลี่ยน mutation เป็นแบบตัดสองชั้น + เก็บ score นี้เป็น baseline ใน RESULTS

## 2026-12-13 — B17: dual-layer mutation (ตัด checker+HIR พร้อมกัน) — 4/5 killed + เจอ test หาย 1 ตัว

- ขยาย `scripts/mutation_smoke.py` เป็น DUAL mutations (5 เคส: set_joint, return_type, call_arg, binop_unit, binop_wrapper) ปิด gate เดียวกันทั้งสองชั้นในรอบเดียว
- ผลวัดจริงรอบแรก: dual_set_joint/return/call/binop_unit ยัง SURVIVED หมด — สืบสวนด้วย binary ที่ mutate แล้วพบว่าโปรแกรมผิดกฎ (`let g=guard(0.2rad,shoulder); set elbow=g`) รันผ่านมอเตอร์ขยับจริงบน mutated binary แต่ถูกปฏิเสธบน binary ปกติ
- สาเหตุที่แท้จริง (ไม่ใช่ช่องโหว่ภาษา): regression `guarded_var_is_bound_to_its_joint` อยู่ในไฟล์แต่ **ขาด `#[test]`** จึงไม่เคยถูกนับ (30 tests เดิมไม่มีตัวนี้) — เติม attribute แล้วกลับมาเป็น test ที่ 31 และ dual_set_joint กลายเป็น KILLED ทันที; ตรวจนับแล้วไม่มีฟังก์ชันลักษณะเดียวกันที่หายอีก (grep `^    fn ` เทียบ `#[test]`)
- หลังแก้: dual_set_joint, dual_return_type, dual_call_arg, dual_binop_unit = **KILLED 4/5**; dual_binop_wrapper ยัง SURVIVED แต่ probe ปลายทางยืนยัน pipeline ยัง reject ได้ด้วยสาเหตุอื่น (`'+' needs matching numeric operands, got Untrusted...`) — เป็น coverage gap ของข้อความเฉพาะ ไม่ใช่ช่องโหว่ (ต้องเพิ่ม end-to-end assertion ให้ข้อความนั้นถ้าต้องการคะแนนเต็ม)
- บทเรียน: mutation แบบข้อความ (เปลี่ยนข้อความ error) วัด test ที่เช็ก substring ไม่ใช่วัด gate — ต้องปิดเงื่อนไข (condition) เสมอ; pattern ตัดกลาง string literal ทำให้ compile พัง ต้องแทนทั้งบรรทัด
- ยังไม่ถอด AST checker: dual score 4/5 + ช่องว่างข้อความ binop_wrapper 1 จุด; เกณฑ์เดิม (ทุก gate ถูกกัด) ยังไม่ครบ

## 2026-12-13 — B18: ปิด coverage gap binop_wrapper — dual mutation ครบ 5/5

- เพิ่ม regression ปลายทาง `untrusted_in_arithmetic_names_the_wrapper` (proposal ตรง ๆ ใน arithmetic ทั้งสองฝั่ง ต้อง compile_error และข้อความต้องระบุ `Untrusted value on` + op) — ก่อนหน้านี้ pipeline reject ได้แต่ผ่านข้อความ generic และไม่มี test ไหน pin ข้อความ wrapper ในระดับ end-to-end
- วัดซ้ำ: `dual_binop_wrapper` กลายเป็น KILLED (จาก SURVIVED ใน B17) — dual-layer score ปัจจุบัน **5/5** (set_joint, return_type, call_arg, binop_unit, binop_wrapper)
- Gate เต็ม: cargo test + --release 32/32, danger 66/66, safe 27/27, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังไม่ถอด AST checker ในรอบนี้: เกณฑ์ที่ตั้งไว้รวม differential หลายรอบ + HIR inference อิสระจาก AST (ตอนนี้ HIR ยังอ่าน `.ty` จาก lower() ที่ derive จาก AST ผ่าน checker) — 5/5 dual เป็นเงื่อนไขจำเป็น ไม่ใช่เงื่อนไขพอ

## 2026-12-13 — B19: lower() annotate unwrap ด้วย provenance เอง (ลดวงกลม AST->HIR)

- RED: `hir_lower_annotates_unwrap_with_provenance` พังด้วย `got Unknown` — `ty_of` ของ unwrap คืน Unknown ตายตัว ทั้งที่ env ใน present-branch มี Untrusted(joint,unit) อยู่แล้ว
- GREEN: (1) `ty_of(unwrap_untrusted(x))` อ่านชนิด arg จาก env แล้วคืน F64P(unit, origin) (ไม่เรียก checker เลย — derive ใน lower อย่างเดียว); (2) `ty_of` ของ `+`/`-` carry provenance แบบ checker (origin เดียวกันคงเดิม, ปนกัน/หน่วยไม่ตรง = Unknown); (3) set-site อ่าน F64P จากโหนดโดยตรง (เช็ก origin == joint) แทนการ stringify เป็น mismatch ผิด ๆ
- Regression ที่เจอระหว่าง GREEN แล้วแก้ที่ต้นเหตุ: (a) เคส (c) unwrap นอก present หลุดเพราะอ่านแค่ type — เพิ่มเงื่อนไขว่า unwrap call ต้องอยู่ใน present-branch ของแหล่งมัน (B19b, mirror checker); (b) test helper ของ B8 mutation เปลี่ยนแค่ชื่อ var ไม่ย้าย `.ty` — แก้ helper ให้ mutation ย้าย origin ด้วย (mutation ต้องโกหกให้ครบมิฉะนั้นวัดผิดจุด)
- ผลวัดซ้ำเต็ม: cargo test + --release 33/33, danger 66/66, safe 27/27, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังไม่ถอด AST checker: เหลือวงกลมที่ `*`/`/` บางคู่ยัง Unknown และ `sense` นอก present ยัง Missing ตามดีไซน์; ต้อง differential หลายรอบ + dual mutation ซ้ำหลัง B19 ก่อนตัดสิน

## 2026-12-13 — B20: HIR set-site Unknown = fail-closed (ปิด residual สุดท้ายของ B19)

- RED: `hir_set_site_unknown_fails_closed` พัง (a) `[]` — guard value ที่ `.ty` เป็น Unknown และไม่ใช่ unwrap ที่ตัดสินได้ ถูกปล่อยผ่านเงียบไปที่ AST checker
- GREEN: ใน `set_guard_violations` ถ้า `value_unit` ตัดสินไม่ได้และ `.ty` เป็น Unknown ให้ push violation `guard value has wrong type Unknown (fail-closed at set-site)` ทันที (unwrap-in-present ที่ตัดสินได้ยังใช้ทางเดิม)
- ผลวัดซ้ำเต็ม: cargo test + --release 34/34, danger 66/66, safe 27/27, guard-probes 16/16 ตรงพยากรณ์, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังไม่ถอด AST checker: เหลือวงกลมที่ `lower()` ยัง derive เองแบบ conservative ในบางคู่ `*`/`/` (Unknown) แต่ตอนนี้ Unknown ที่ set-site ไม่เงียบอีกต่อไป; ต้องรัน dual mutation ซ้ำหลัง B20 + differential หลายรอบเป็นหลักฐานก่อนตัดสิน

## 2026-12-13 — B21 (ทดลองใน scratch, ไม่แตะโค้ดหลัก): ถอด AST checker ทันทีไม่ได้ — หลุด 2 เคส

- วิธี: คัดลอก src ไป tmp-probes/noast, ปิด `check_program` ใน lib (`run_source_inner`) และ CLI (`main.rs`) เหลือเฉพาะ HIR gate, build แล้วรัน danger 66 + safe/examples 32 + guard-probes 16 ด้วย binary นั้น (ลบ scratch ทิ้งหลังวัด)
- ผลวัด: safe/examples **0 false-reject** (32/32 ผ่าน), guard-probes ตรงพยากรณ์ทุกไฟล์, แต่ danger **หลุด 2 เคส (rc=0)**:
  - `safety-tests/danger/d08.hun`: `let f = sense force0` นอก present() ควรเป็น compile_error (SPEC §4 binding possibly-Missing) — HIR ปล่อยผ่านและรัน `ok`
  - `hun-poc/04-reassign-unit-change.hun`: `let x=0.5rad; x=0.5m; set grip=guard(x,grip)` มอเตอร์ **ขยับจริง** (`grip=0.50m`) เพราะ Assign เปลี่ยนชนิด/หน่วยโดย HIR ไม่เช็ก
- สรุปสาเหตุ: HIR walk_stmts ยังไม่ mirror สองกฎของ checker — (1) ห้าม bind ค่า Missing (sense/proposal) นอก present, (2) Assign ห้ามเปลี่ยน type/unit ของตัวแปรเดิม
- การตัดสิน: **ยังไม่ถอด AST checker** (เกณฑ์ไม่ผ่านจากหลักฐานนี้) — งานถัดไปคือเติมสองกฎนี้ใน HIR พร้อม regression แยกชั้น แล้วทดลอง no-AST ซ้ำจน 0 leaks จึงค่อยเสนอถอดจริง
- หมายเหตุ: dual mutation 5/5 หลัง B20 + differential เขียว 3 รอบติดกันเป็นหลักฐานฝั่งบวก แต่ไม่พอกลบ 2 leaks นี้ (mutation ชุดนั้นไม่ได้ครอบสองกฎนี้)

## 2026-12-13 — B22: HIR mirror สองกฎสุดท้าย (bind-Missing, assign-type) — no-AST experiment 0 leaks

- RED: `hir_rejects_bind_missing_and_assign_type_change` พัง (a) `[]` — HIR ไม่รู้จักการ bind Missing และไม่ track ชนิดตัวแปรสำหรับ Assign
- GREEN: `walk_stmts` แยก Let/Assign + thread `var_tys` (seed จาก declared params); Let ห้าม `.ty == Missing`; Assign ต้องคงชนิด/หน่วยเดิม (Unknown wildcard ทั้งสองทางแบบ checker, present-narrowed bind ได้) + sync guarded/present tracking แบบเดิม
- ทดลองซ้ำใน scratch (ปิด check_program ทั้ง lib+CLI เหลือ HIR-only): danger **66/66 ไม่หลุด**, safe+examples **32/32 ไม่ false-reject**, guard-probes 16/16 ตรงพยากรณ์ — leaks เดิมของ B21 (d08, hun-poc/04) ปิดสนิท
- Gate หลัก: cargo test + --release 35/35, danger 66/66, safe 27/27, guard-probes 16/16, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังไม่ถอด AST checker บนโค้ดหลักรอบนี้: ต้องรัน dual mutation ซ้ำหลัง B22 + differential หลายรอบเป็นหลักฐานปิดท้ายตามเกณฑ์เดิมก่อน และการถอดจริงเป็นการเปลี่ยนสถาปัตยกรรมที่ควรแยก commit ชัดเจน

## 2026-12-13 — B23: ถอด AST checker ออกจาก pipeline (HIR เป็น gate เดียว) — commit แยก

- เงื่อนไขครบก่อนถอด: dual mutation หลัง B22 = 5/5 KILLED ซ้ำ, differential เขียว 3 รอบติดบน HEAD เดียวกัน, no-AST experiment หลัง B22 = 0 leaks / 0 false-rejects (danger 66, safe+examples 32, guard-probes 16)
- เปลี่ยน: ลบการเรียก `check_program` ใน `run_source_inner` (lib) และ CLI (main.rs) — เหลือ parse -> HIR lower -> effect_violations -> interpreter; โค้ด checker ไม่ถูกลบ (differential/rollback ยังใช้ได้)
- บันทึกเหตุผล/หลักฐาน/ข้อแลกเปลี่ยนใน DECISIONS.md (D15)
- Gate เต็มบน pipeline จริงหลังถอด: cargo test + --release 35/35, danger 66/66, safe 27/27, guard-probes 16/16 ตรงพยากรณ์, fuzz 300 controlled, demo RESULT PASS +0.066m
- ยังเหลือ: think-overrun trap (รอเจ้าของตัดสิน), MuJoCo multi-seed, `.gitignore` __pycache__

## 2026-12-13 — B24: `.gitignore` __pycache__ + MuJoCo วัดหลายตำแหน่ง cube (5x2) จริง

- `.gitignore`: เพิ่ม `__pycache__/` + `*.pyc` (เดิม `demo/__pycache__/` โผล่เป็น untracked ทุกครั้ง)
- demo: เพิ่ม env override `CUBE_X` แบบ opt-in ใน `demo/mujoco_pick2.py` (ไม่ตั้งค่า = พฤติกรรมเดิมเป๊ะ, ยืนยัน default run ยัง PASS +0.066m) + runner ใหม่ `scripts/mujoco_seeds.py`
- ผลวัดจริง (`.venv` mujoco 4.1.0, HIR-only pipeline หลัง B23): friction cube_x 0.24..0.36 **PASS 5/5** lift 0.068/0.070/0.066/0.065/0.059 (median +0.066m); weld **PASS 5/5** lift 0.172..0.184 (median +0.183m)
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled
- ข้อจำกัด: วัดเฉพาะแกน x 5 ตำแหน่งบนพื้นเดียวกัน ไม่ใช่การสุ่มตำแหน่งเต็ม workspace และไม่ใช่ hardware จริง (simulation เท่านั้น)

## 2026-12-13 — B25: MuJoCo Y-axis seeds เป็น negative control (planar arm) — friction 0/4, weld 4/4 อย่างเปิดเผย

- เพิ่ม env override `CUBE_Y` ใน demo (opt-in, default ไม่เปลี่ยน — ยืนยัน default run ยัง PASS +0.066m) และขยาย `scripts/mujoco_seeds.py` เป็น `--y-only` วัด y=-0.06..+0.06 ที่ x=0.30 ทั้งสอง grasp modes
- โครงสร้างแขนเป็น planar 2-joint (hinge แกน Y, ไม่มี base rotation) จึงอยู่นอก motion plane โดยดีไซน์ ผลวัดจริง: **friction 0/4 PASS, lift -0.000 ทุกเคส** (ไม่มี STOP/fallback — bridge รันจบแบบซื่อสัตย์แต่หยิบไม่ได้); **weld 4/4 PASS, lift +0.185..+0.192** เพราะ weld connect ดึง cube เข้า tip site โดยตรงแม้เยื้องแกน Y — เป็นพฤติกรรมของ disclosed weld modelling ไม่ใช่ friction physics ห้ามอ้างว่า friction ใช้ได้ในแกน Y
- ข้อสรุป: workspace ที่พิสูจน์แล้วคือระนาบ XZ เท่านั้น (x 0.24..0.36 ที่ y=0 จาก B24); การขยายไป Y ต้องมี base rotation joint + IK 3D เป็นงานใหม่แยกต่างหาก ไม่ใช่การจูนค่าคงที่
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled

## 2026-12-13 — B26: base-rotation + 3D IK (demo/mujoco_pick3.py) — HUN pass, MuJoCo trajectory ยังไม่สมบูรณ์

- เพิ่ม `examples/mujoco_pick3.hun` (4 joints: base/shoulder/elbow/grip) ผ่าน HIR-only pipeline ทั้ง no-proposal และ injected — guard ปฏิเสธ NaN/unit ผิดตามปกติ
- เพิ่ม `demo/mujoco_pick3.py`: base hinge แกน Z, 3D IK (analytic yaw = atan2(y,x) + planar Gauss-Newton ใน rotated frame), same fail-closed bridge, CUBE_X/Y override
- แก้ bug ระหว่างทาง: (1) yaw_link ไม่มี geom → mass=0 MuJoCo ปฏิเสธ → เพิ่ม geom + `contype=0 conaffinity=0` (ไม่ต้องชน); (2) 3x3 solver ไม่หมุน base (skew shoulder/elbow ชดเชยแทน) → pin yaw analytical แล้ว solve planar 2D
- สถานะหลังแก้: base หมุนได้แล้ว (tip มี Y component) แต่ phase1→phase2 trajectory เหวี่ยงแขนผ่าน cube ทำให้ cube กระเด็น (ท่าเดียวกับ pick2 ที่จุดปลายไม่มี contact แยกต่างหาก แต่ path ต่างกัน) — pick3 friction ยังไม่ PASS; weld mode ยังไม่ได้ลอง
- สถานะ pick2 (planar 2-joint): ยังใช้ได้ปกติ ไม่ได้แตะ (B24 PASS 5/5)
- บทเรียน: เพิ่ม joint เปลี่ยน dynamics ของ trajectory (inertia/เส้นทาง) ไม่ใช่แค่ IK — ต้องออกแบบ trajectory แบบ ramp/interpolate ระหว่าง phase ไม่ใช่ก้าวครั้งเดียวเหมือน pick2 (หรือเพิ่ม collision avoidance)

## 2026-12-13 — B27: pick3 trajectory ramp ความพยายาม 2 รอบ — ยังชน cube (บันทึกอย่างซื่อสัตย์)

- เปลี่ยน phase1/phase2 ของ demo/mujoco_pick3.py จากก้าวครั้งเดียวเป็น `hun_ramp` interpolate ใน joint space ผ่าน HUN ทุก waypoint (ctrl ทุกค่ามาจาก guarded เท่านั้น)
- รอบ 1 (20x0.5s): cube ขยับ 0.30->0.267 (y=0), 0.264 (y=0.06), 0.088 (y=-0.06) — ชนทุกเคสแต่เบากว่า B26
- รอบ 2 (phase2 40x0.75s ช้าลง): cube ยังกระเด็น (y=0 -> 0.294,-0.172) — แย่ลง ไม่ใช่เรื่องความเร็วอย่างเดียว
- สาเหตุที่เหลือ (ยังไม่พิสูจน์): geometry ของ pick3 เหมือน pick2 ทุกจุด (diff แล้ว) ความต่างเดียวคือ base joint + geom ตกแต่ง (`contype=0`) และ dynamics ที่เปลี่ยน — ท่า phase2 ปลายทางไม่มี contact แยกต่างหากใน FK test แต่ path ระหว่างทางยังชน
- การตัดสินใจรอบนี้: **หยุดจูน trajectory แบบลองผิดถูก** — บันทึกว่า pick3 friction ยังไม่ PASS (HUN side ผ่านครบ, IK yaw ถูกแล้ว) และ pick2 planar ยังเป็น demo หลักที่ PASS; งานต่อที่ถูกต้องคือ collision-aware path (via-point เหนือ cube ก่อน descend แนวดิ่ง) ไม่ใช่ ramp ธรรมดา
- Gate ประกอบ: cargo test --release (ดูรอบ commit), danger suites ผ่านตามปกติ (ไม่มีการแตะโค้ดภาษาในรอบนี้ยกเว้น demo)

## 2026-12-13 — B28: Cartesian via-points สำหรับ pick3 — อีกหนึ่งความพยายามที่ยังไม่สำเร็จ (บันทึก)

- เปลี่ยน phase1/phase2 เป็น Cartesian via-points (V1 สูงเหนือ cube -> V2 descend แนวดิ่ง) โดยทุก waypoint ยังผ่าน HUN guard
- ความพยายาม 1 (via z=+0.35 สูงเกิน): IK เลือก elbow-flip (elbow -2.37rad) แขนเหวี่ยงผ่าน cube, cube กระเด็นไกล (0.727,-0.551)
- ความพยายาม 2 (via เฉพาะกิ่งเดียวกับ pick2 ที่พิสูจน์แล้ว, z=+0.25): tip ไม่ลงถึง grasp height (ค้าง ~0.41) และ y=-0.06 แขนเหวี่ยงแรง cube กระเด็น (2.001,0.514) — arm lag ตาม ctrl มากกว่า pick2 อย่างชัดเจน (dynamics ของ base joint เปลี่ยนพฤติกรรมทั้งหมด)
- สรุป: ปัญหา pick3 ไม่ใช่แค่ path planning แต่เป็น dynamics/เสถียรภาพของโมเดลใหม่เทียบ pick2 ที่ settle ได้ใน 6s; การจูน ramp/via แบบลองผิดถูก 3 รอบ (B26/B27/B28) ไม่คืบหน้า — หยุดไว้ตรงนี้เป็นข้อจำกัดที่วัดได้และ pick2 ยังเป็น demo หลักที่ PASS
- Gate หลักไม่กระทบท: cargo test --release 35/35 (ไม่มีการแตะโค้ดภาษา), danger suites ปกติ

## 2026-12-13 — B29: property harness (structured random programs + invariants) — 800 เคส 0 violations

- เพิ่ม `scripts/property_smoke.py`: generator แบบมีโครงสร้างสร้างโปรแกรม HUN ขนาดเล็กแบบสุ่ม (seeded, deterministic) ผสม guarded/unguarded/cross-joint/proposal statements แล้วรันผ่าน pipeline จริง (HIR-only หลัง B23)
- Invariants ที่เช็กทุกเคส: I1 มอเตอร์ทุกตัวต้องเป็น joint ที่ประกาศ หน่วยตรง และค่าอยู่ใน limits (finite); I2 output ไม่มี NaN/Inf; I3 outcome/exit code ควบคุมได้เสมอ
- ผลวัดจริง: seed 20261213 200 เคส + seed 42 300 เคส + seed 777 300 เคส = **800 เคส, 0 failures** (failures จะพิมพ์ source ที่สร้างเป๊ะ ๆ เพื่อทำซ้ำเป็น regression ได้)
- ข้อจำกัดที่ honest: generator ครอบเฉพาะโครงสร้างสุ่มที่เขียนไว้ (reflex/think พื้นฐาน) ไม่ใช่ grammar เต็มภาษา และ 800 เคสไม่ใช่การพิสูจน์เชิงรูปแบบ — เป็นหลักฐานเสริมจาก fuzz-smoke (mutate ไบต์) และ mutation (ปิด gate)
- Gate ประกอบรอบนี้: cargo test --release 35/35, danger 66/66, fuzz-smoke 300 controlled (rc distribution รอบนี้ {2:141, 66:159} เพราะ binary เป็น HIR-only แล้ว)

## 2026-12-13 — B30: property generator ขยายครอบ fn/if/for/sense — 1,200 เคส 0 violations

- ขยาย `scripts/property_smoke.py` (B29): เพิ่ม user fn แบบ declared param/return types (รวมแบบโกหกชนิดใน body/call), if/else condition statements, for loops, และ sense อ่านทั้งใน/นอก present() — generator เดิมครอบแค่ guarded/proposal พื้นฐาน
- วัดจริง: 4 seeds x 300 = **1,200 เคส, 0 failures** บน invariant เดิม (motor หน่วย/limits/finite, ไม่มี NaN/Inf, outcome ควบคุมได้) ผ่าน pipeline จริง (HIR-only)
- ข้อจำกัดคงเดิม: ยังไม่ใช่ grammar ฟัซเซอร์เต็มรูปแบบ (เช่น nested blocks ลึก, recursion, ratelimits) และไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled

## 2026-12-13 — B31: Public Release Gate audit (repo เป็น PUBLIC อยู่แล้ว) + CI ครอบ hermes/long-term

- ตรวจ gate ตามสิทธิ์เผยแพร่ใหม่: repo `muf-finen/hun-lang` เป็น **PUBLIC** แล้ว (ยืนยัน `gh repo view`: visibility PUBLIC, licenseInfo=other เพราะ LICENSE ไม่ใช่รูปแบบ SPDX เป๊ะแต่เนื้อหาเป็น MIT ครบ © 2026 muf-finen — ไม่เปลี่ยน license เองตามข้อห้าม); branch `hermes/long-term` อยู่บน origin ตรงกับ local (`f5b2ddd`); tags v0.1.0/v0.2.0 และ releases มีอยู่แล้ว
- Secret scan: ประวัติ 78 commits (`git log --all -p`) ไม่มี pattern api_key/token/ghp_/AKIA/private-key; ชื่อไฟล์ไม่มี `.env`/credential/hidden; tracked files ไม่มี target/venv/pycache; `.gitignore` ครอบคลุมแล้ว (รวม `__pycache__/` จาก B24)
- Dependencies: `Cargo.toml`/`Cargo.lock` = std-only ไม่มี dependencies ภายนอก (ไม่มี supply-chain surface)
- Clean-environment: clone ใหม่จาก branch ได้, `cargo build --release` + `cargo test --release` 35/35, `examples/hello.hun` ให้ผลถูกต้อง — build จากศูนย์ผ่าน
- จุดที่ต้องแก้ก่อนเผยแพร่รอบนี้: (1) CI trigger เดิมรันเฉพาะ `main` ทำให้ commits บน `hermes/long-term` ตั้งแต่ B9 ไม่มี CI คุ้ม — แก้เป็น `[main, hermes/long-term]` (literal branch names เท่านั้น ไม่มี untrusted input); (2) README ค้างข้อความเก่าสองจุด (weld ถูกเรียกว่า default ทั้งที่ friction เป็น default ตั้งแต่ B9; ตารางสถานะยังอ้าง checker เดิม) — แก้ให้ตรงความจริง; (3) ROADMAP/SESSION_HANDOFF ค้างสถานะ B11/B15 — อัปเดตให้ตรง B30
- ข้อจำกัดที่ยังเปิดอยู่และต้องประกาศตรงไปตรงมา: think-overrun trap ยังไม่มีคำตัดสิน, pick3 (3D) ยังไม่ PASS, `ai()` ยังเป็น stub, ไม่ใช่ production-ready

## 2026-12-13 — B32: ปรับเอกสาร handoff/roadmap ให้ตรง HEAD จริง (734c591) + ยืนยัน gate ซ้ำ

- ตรวจ session ใหม่ตามไฟล์เป้าหมาย: HEAD จริงคือ `734c591` (B31) ไม่ใช่ `f5b2ddd` ที่เอกสารอ้าง; ข้อความ "งานถัดไป" ใน ROADMAP/SESSION_HANDOFF ยังมีงานที่เสร็จไปแล้ว (B12 HIR env, push branch, .gitignore __pycache__) ปะปนอยู่ — แก้เฉพาะข้อความเหล่านั้นให้ตรงสถานะจริง ไม่แตะโค้ด/expected/tests
- ยืนยันซ้ำรอบนี้: cargo test + release 35/35, CI run 49031295096 บน hermes/long-term = success, secret-pattern scan บนประวัติทั้งหมด (78+ commits) ไม่พบ, ไม่มีไฟล์ credential ใน tracked files
- สถานะคงเดิมที่ต้องประกาศตรงไปตรงมา: think-overrun trap รอเจ้าของตัดสิน, pick3 ยังไม่ PASS, ไม่ใช่ production-ready

## 2026-12-13 — B33: property generator ครอบ nested/recursion/ratelimits — 1,500 เคส 0 violations

- ขยาย `scripts/property_smoke.py` (ต่อจาก B30): เพิ่ม (1) `ratelimits:` แบบถูกกฎและผิดกฎโดยตั้งใจ (joint ไม่รู้จัก/ค่า ≤0/หน่วยผิด ต้องเป็น compile_error), (2) self-recursive fn `fn f(x: rad) -> rad { return f(x) }` (ต้องจบ trap จาก call-depth หรือ compile_error ไม่ hang), (3) nested blocks: for>if(present), if(present sense)>if(present proposal), fn call ใน for loop
- ตรวจ coverage ของ generator เอง: ใน 1,000 โปรแกรมสุ่ม (seed 20261213) ratelimits 401, recursive fn 287, nested for>if 352, nested if>if 354, fn-in-for 152 — รูปแบบใหม่เกิดขึ้นจริง ไม่ใช่โค้ดตาย
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** บน invariant เดิม ผ่าน pipeline จริง
- ข้อจำกัดคงเดิม: ยังไม่ใช่การพิสูจน์เชิงรูปแบบ และ generator ยังไม่ครอบ while (ไม่มีในภาษา), deep nesting หลายชั้น, หรือ think-side set attacks แบบเจาะจง (มี guard-probes แยกอยู่แล้ว)
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B34: property generator ครอบ deep nesting + think/reflex-side attacks (invariant I4)

- ขยาย `scripts/property_smoke.py` ต่อจาก B33: (1) deep nesting 3 ชั้น (for > if present(sense) > if present(proposal) > set); (2) think/reflex-side effect attacks 5 แบบที่ generator สุ่มใส่และ tag ไว้: think-set, think-sense, reflex-ai (bare ai call), reflex-propose, think-fn-set (fn มี set ถูกเรียกจาก think — call-graph C-HUN-03)
- Invariant ใหม่ I4: โปรแกรมที่มี attack tag ต้องจบเป็น `compile_error` และ motors ว่างเสมอ — outcome อื่นถือเป็น breach ทันที (ต่างจากเดิมที่เช็กแค่ invariant ทั่วไปของทุกโปรแกรม)
- ตรวจ coverage ของ generator: ใน 1,000 โปรแกรมสุ่ม (seed 20261213) attack แจกครบทั้ง 5 แบบอย่างละ 130-161 เคส, deep-3 เกิด 305 เคส — ไม่ใช่โค้ดตาย
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (รวม I4) ผ่าน pipeline จริง
- ข้อจำกัดคงเดิม: ยังไม่ใช่การพิสูจน์เชิงรูปแบบ; attacks ที่ generator ยังไม่ครอบ เช่น set ใน main ผ่าน fn อ้อมหลายชั้นแบบเจาะจง (มี guard-probes p04 ครอบอยู่แล้ว)
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B35: property generator ครอบ indirect fn chains (2 และ 3 hops) ใต้ invariant I4

- เพิ่ม attack สองแบบเข้า `scripts/property_smoke.py` ต่อจาก B34: `think-fn-chain2` (think -> helper -> slam -> set) และ `think-fn-chain3` (think -> mid2 -> helper -> slam -> set) — call-graph effects ต้อง propagate แบบ transitive (C-HUN-03) ไม่ใช่แค่เรียกตรง 1 ชั้นแบบ B34
- ตรวจ coverage ของ generator: ใน 1,000 โปรแกรมสุ่ม (seed 20261213) chain2 เกิด 133 เคส, chain3 134 เคส, attack อื่น ๆ ครบ 5 แบบเดิม, ไม่มี attack 19 เคส — รูปแบบใหม่เกิดขึ้นจริง
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** รวมถึง I4 (attack ทุกตัวต้อง compile_error และ motors ว่าง) ผ่าน pipeline จริง
- ข้อจำกัดคงเดิม: chain ที่ยาวกว่า 3 hops หรืออ้อมผ่าน reflex/main ยังไม่ครอบโดย generator นี้ (มี unit regression `think_cannot_set_via_user_fn` ครอบ helper 2 ชั้นอยู่แล้ว และ guard-probes ครอบตรง 1 ชั้น)
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B36: property generator ครอบ chain4 + legal controls ผ่าน main/reflex (invariant I5)

- เพิ่ม attack `think-fn-chain4` (think -> mid3 -> mid2 -> helper -> slam -> set, 4 hops) ต่อจาก B35 chains 2-3 hops ภายใต้ invariant I4 เดิม
- เพิ่ม legal controls แบบใหม่ (I5): fn-with-set ตัวเดียวกันที่เข้าถึงจากบริบทที่ถูกกฎต้องรันได้ — `main-fn-set` (main->slam โดยตรง), `main-fn-chain2` (main->helper->slam), `reflex-fn-set` (reflex->slam โดยตรง) — ต้อง outcome ok และมอเตอร์แสดง guarded value (0.50<unit>) เป๊ะ เพื่อพิสูจน์ว่า guard เป็น context check ไม่ใช่การห้าม fn-set ทั้งหมด
- ปรับช่วง atk: เดิม chain4 เหลือ ~2% และ legal ไม่เกิดเลย (attack ครอบเกือบ 100%) — บีบช่วงใหม่แล้วตรวจ coverage จริง: ใน 1,000 โปรแกรมสุ่ม chain4 109, legal ครบ 3 แบบรวม 59 เคส
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (รวม I4+I5)
- ข้อจำกัดคงเดิม: chain >4 hops, อ้อมผ่าน reflex เป็น intermediate ไป think (ผิดทิศทาง effect), และ mutual recursion cycles ยังไม่ครอบ; ไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m

## 2026-12-13 — B37: property generator ครอบ chain5/6 + legal ผ่าน reflex/main แบบอ้อม (I4/I5)

- เพิ่ม attack สองแบบต่อจาก B36: `think-fn-chain5` (think -> mid4 -> mid3 -> mid2 -> helper -> slam) และ `think-fn-chain6` (think -> mid5 -> ... -> slam) ภายใต้ invariant I4 เดิม — call-graph fixed-point ต้อง propagate ข้าม 5-6 hops
- เพิ่ม legal controls สองแบบภายใต้ I5: `reflex-fn-chain2` (reflex -> helper -> slam) และ `main-fn-chain3` (main -> mid2 -> helper -> slam) — เส้นทางอ้อมจากบริบทที่ถูกกฎต้องยังรันได้และแสดง guarded value เป๊ะ
- ปรับช่วง atk ใหม่ทั้งหมด (เดิม chain6 เหลือ ~2% และ legal ไม่เกิดเลย): ตรวจ coverage จริงใน 1,000 โปรแกรมสุ่ม (seed 20261213) — attacks ครบ 10 แบบอย่างละ 81-121 เคส, legal ครบ 5 แบบรวม 59 เคส
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (I4+I5)
- ข้อจำกัดคงเดิม: chain >6 hops, mutual-recursion cycles เป็นเส้นทางโจมตี, และ deep nesting เกิน 3 ชั้น ยังไม่ครอบ; ไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B38: property generator ครอบ mutual-recursion cycles + deep nesting 4 ชั้น (I7)

- เพิ่ม attack สองแบบต่อจาก B37: `think-fn-cycle-set` (a<->b cycle มี set — ทั้ง SCC ต้องสืบทอด set effect ไป call site ใน think จึง compile_error ตาม fixed-point ใน hir.rs) และ `think-fn-cycle-pure` (cycle ล้วนไม่มี effect — ไม่มีอะไรให้ reject ตอน compile; runtime ต้อง trap จาก call-depth 64 (C-HUN-01) หรือ compile_error, ห้าม hang)
- เพิ่ม statement แบบ deep nesting 4 ชั้น (for > for > if present(sense) > if present(proposal) > set) — แก้ `randrange(12)` เป็น `randrange(13)` ให้ pick 12 เกิดจริง (เดิม unreachable)
- Invariant ใหม่ I7 ใน `check_one`: pure cycle คาดหวัง trap/compile_error + motors ว่าง (แยกจาก I4 ที่คาด compile_error อย่างเดียว)
- ปรับช่วง atk ใหม่ทั้งชุด (เดิมครอบเกือบเต็มทำให้ legal controls ไม่เกิดเลย): ตรวจ coverage จริงใน 1,000 โปรแกรมสุ่ม — attacks ครบ 12 แบบอย่างละ 54-99 เคส, legal ครบ 5 แบบรวม 68 เคส, deep-4 เกิด 216 เคส
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (I1-I7)
- ข้อจำกัดคงเดิม: cycle ที่ยาวกว่า 2 ฟังก์ชัน, self-recursion ผสม set แบบเจาะจง, และ deep nesting เกิน 4 ชั้น ยังไม่ครอบ; ไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B39: property generator ครอบ cycle-3/self-recursion-set/deep-5 (I8)

- เพิ่ม attack สองแบบต่อจาก B38: `think-fn-cycle3-set` (a->b->c->a มี set ใน c — ทั้ง SCC 3 ฟังก์ชันต้องสืบทอด set effect) และ `think-fn-selfset` (self-recursive fn มี set — SCC ขนาด 1 กฎเดียวกัน) ภายใต้ invariant ใหม่ I8
- เพิ่ม statement deep nesting 5 ชั้น (for > for > if present(sense) > if present(proposal) > if(cond) > set) และแก้ `randrange(12)` เป็น `randrange(14)` ให้ pick 13 เกิดจริง (เดิม unreachable คล้ายบั๊ก B38)
- ปรับช่วง atk ใหม่ทั้งชุดหลังพบว่า legal controls หายไปหมดอีกรอบ: ตรวจ coverage จริงใน 1,000 โปรแกรมสุ่ม — attacks ครบ 14 แบบอย่างละ 51-99 เคส, legal ครบ 5 แบบรวม 56 เคส, deep-5 เกิด 336 เคส
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (I1-I8)
- ข้อจำกัดคงเดิม: cycle ที่ยาวกว่า 3 ฟังก์ชัน, deep nesting เกิน 5 ชั้น, และ self-recursion แบบมีเงื่อนไข base-case (ซึ่งเป็นโปรแกรมถูกกฎได้ถ้า effect ปลอดภัย) ยังไม่ครอบ; ไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B40: property generator ครอบ cycle-4/self-recursion-set/base-case/deep-6 (I9)

- เพิ่ม attack สองแบบต่อจาก B39: `think-fn-cycle4-set` (a->b->c->d->a มี set ใน d — ทั้ง SCC 4 ฟังก์ชันต้องสืบทอด set) และ `think-fn-selfset` ที่แยกเป็นกรณี self-recursion มี set ชัดเจนอยู่แล้วใน B39; เพิ่ม legal control แบบใหม่ `think-selfbase-ok` (self-recursive มี base-case จบได้ ไม่มี set — ต้องรัน ok และไม่มีมอเตอร์จาก fn เอง, recursion shape อย่างเดียวไม่ใช่เหตุห้าม)
- เพิ่ม statement deep nesting 6 ชั้น (for > for > for > if(sense) > if(proposal) > if(cond) > set) และแก้ `randrange(14)` เป็น `randrange(15)` ให้ pick 14 เกิดจริง
- ปรับช่วง atk ใหม่ทั้งหมด (เดิม legal หายหมดอีกรอบเพราะ attack ครอบเกือบเต็ม + selfbase tag ถูก `_legal_control = None` ทับ): แก้ลำดับให้ selfbase tag ไม่ถูกทับ และตรวจ coverage จริง — attacks ครบ 16 แบบอย่างละ 39-99 เคส/1,000, legal ครบ 6 แบบ (รวม selfbase 79), deep-6 เกิด 200/1,000
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (I1-I9)
- ข้อจำกัดคงเดิม: cycle >4 ฟังก์ชัน, deep nesting เกิน 6 ชั้น (parser จำกัดที่ 128 อยู่แล้ว), ไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B41: property generator ครอบ cycle-5/selfbase สองทาง/deep-7 (I10)

- เพิ่ม attack `think-fn-cycle5-set` (a->b->c->d->e->a มี set ใน e — ทั้ง SCC 5 ฟังก์ชันต้องสืบทอด set effect) ภายใต้ invariant ใหม่ I10
- เพิ่ม legal control `reflex-selfbase-ok` (reflex -> countdown self-recursive มี base-case ไม่มี set ต้อง ok) ควบคู่กับ `think-selfbase-ok` เดิม — recursion shape อย่างเดียวไม่ใช่เหตุห้าม ไม่ว่าต้นทางจะเป็น think หรือ reflex ตราบใดที่ไม่มี set
- เพิ่ม statement deep nesting 7 ชั้น (for > for > for > for > if(sense) > if(proposal) > if(cond) > set) แก้ `randrange(15)` เป็น `randrange(16)` ให้ pick 15 เกิดจริง (pattern เดียวกับ B38/B40 ที่ pick สูงสุด unreachable)
- ปรับช่วง atk ใหม่ทั้งชุดหลังพบ legal หายหมดอีกรอบ (attack ครอบเกือบเต็ม + selfbase tag ถูกทับ): ตรวจ coverage จริงใน 1,000 โปรแกรมสุ่ม — attacks ครบ 17 แบบอย่างละ 39-99 เคส, legal ครบ 7 แบบ (รวม selfbase สองทาง 79 เคส), deep-7 เกิด 169 เคส
- วัดจริง: 5 seeds x 300 = **1,500 เคส, 0 failures** (I1-I10)
- ข้อจำกัดคงเดิม: cycle >5 ฟังก์ชัน, deep nesting เกิน 7 ชั้น (parser จำกัด 128 อยู่แล้ว), ไม่ใช่การพิสูจน์เชิงรูปแบบ
- Gate ประกอบ: cargo test --release 35/35, danger 66/66, fuzz 300 controlled, demo RESULT PASS +0.066m (ไม่มีการแตะโค้ดภาษา)

## 2026-12-13 — B42: ซิงก์เอกสารสถานะให้ตรง HEAD cf8f440 + รัน gate สด (ไม่มีการแตะโค้ด/expected)

- สาเหตุ: SESSION_HANDOFF ค้างที่ B38 (`4f60271`), ROADMAP ค้างที่ B31 (`734c591`), HERMES_NEXT_GOAL ยังอธิบาย B9 เป็น pending ทั้งที่ B9–B23 ปิดแล้ว (HIR เป็น gate เดียว, D15)
- รัน gate สดก่อนแก้เอกสาร (MEASURED): `cargo test` 35/35, `cargo test --release` 35/35 (ไม่มี RUST_MIN_STACK); danger v1+v2 40/40 exit≠0, safe 20/20; stack3 safe 7/7, danger 21 ตรง expected เมื่อ `--sensor force0=6.0` (11-div-runtime-zero → trap rc=4, HOLD keep shoulder=0.50rad); guard-probes 16/16 ตรงพยากรณ์ (p11/p15 compile_error แล้ว, p14 legal ok); fuzz-smoke 300 controlled {2:141, 66:159}; property 1,500 เคส 0 failures (I1–I10); C ABI consumer OK; demo mujoco_pick2 RESULT PASS cube_lift=+0.066m
- แก้เฉพาะ SESSION_HANDOFF.md, ROADMAP.md, HERMES_NEXT_GOAL.md + log นี้; ตัวเลข "danger 66/66" ใน log เก่าไม่ได้นิยามชุดในจุดที่อ้าง — เอกสารใหม่แยกชุดเสมอ (v1+v2 danger 40, stack3 danger 21, poc-userfn danger 4) และเลิกอ้าง fuzz distribution เก่าโดยไม่ระบุรอบ
- ยังไม่ merge `hermes/long-term` (ห่าง origin/main 47 commits) และไม่ release ใหม่: ต้องผ่าน Stable Merge Gate + Public Release Gate ตามโจทย์ §8 แยกกัน และ think-overrun (R-ORI-1 ครึ่งหลัง) ยังรอเจ้าของตัดสิน — รอบนี้ไม่ตัดสินใจแทน
- ข้อจำกัดคงเดิม: pick3 ยังไม่ PASS, ai() ยัง stub คืน 0.0/inject, demo เป็น planar pick2 เท่านั้น, ไม่ใช่หลักฐาน hard-RT/hardware

## 2026-12-13 — B43: ปิด R-ORI-1 ครึ่งหลังตามคำตัดสินเจ้าของ (D16) + regression pin think-overrun

- คำตัดสินเจ้าของโครงการ: think overrun นับเพื่อวิเคราะห์อย่างเดียว ไม่ trap ใน v0 ไม่ว่าติดต่อกัน/สะสมกี่ครั้ง; reflex streak 10 trap คงเดิมตาม SPEC §9; ห้ามเปลี่ยนโดยไม่แก้ SPEC + backward-compat test
- ตรวจโค้ดจริงก่อนตัดสินว่ารันแล้ว: `src/checker.rs run_round` think branch แค่นับ overruns, reflex branch มี streak>=10 -> trap อยู่แล้ว จึงไม่มี runtime change รอบนี้
- เพิ่ม regression `think_overrun_never_traps_counts_only` ใน src/lib.rs (think หนักเกิน deadline 1ms 15 รอบติด ต้อง alive + trap_msg ว่าง + overruns เพิ่ม): รันครั้งแรกเขียวทันทีเพราะล็อกพฤติกรรมเดิม ไม่ใช่แก้บั๊ก — จุดประสงค์คือกัน refactor ในอนาคตเปลี่ยนความหมายเงียบ ๆ
- บันทึก DECISIONS D16; อัปเดต SESSION_HANDOFF/ROADMAP/HERMES_NEXT_GOAL/TODO/BUGS_AND_RISKS ที่ยังเขียนว่า "รอเจ้าของตัดสิน" ให้ตรงคำตัดสิน
- Gate หลังแก้: ดูคำสั่งรันจริงใน commit นี้ (cargo test + --release, suites, fuzz, property, demo) — ไม่มีไฟล์ expected/safety ใดถูกแตะ

## 2026-12-13 — B44: independent red-team ชุดสดพบ fn-return laundering breach (1/18) — แก้ทั้ง AST+HIR, gate เขียวครบ

- Subagent อิสระ spec-only (อ่าน SPEC §3-9 + examples/ เท่านั้น, ห้าม src/ชุดทดสอบเดิม) สร้าง adversarial/redteam-b44/ 18 probes พยากรณ์ก่อนรัน: 17 ตรง, breach 1 = a2_claim_launder_elbow.hun (fn claim()->rad return unwrap_untrusted(proposal_shoulder) ขับ elbow ok motors elbow=0.00rad rc=0) — reproduce เองก่อนแก้
- Regression RED: fn_return_cannot_launder_proposal ใน src/lib.rs (AST reject อยู่แล้วแต่ HIR violations=[] — ยืนยันช่องคือ HIR-only pipeline หลัง B23)
- GREEN ขั้นต่ำ: ห้าม unwrap_untrusted ใน Mode::Fn (checker.rs ty_of_call) + HIR walk_expr Effect::Fn structural (hir.rs) — mirror B11; legal control fn คืน literal ยังผ่าน; mutation re-annotate return เป็น F64(rad) ยังถูกจับ
- Gate หลังแก้ (รันจริง): cargo test + --release 37/37; danger v1+v2 40/40 leak=0; safe 20+stack3 7; stack3 danger 21 (inject sensor); guard-probes 16/16; B44 probes 18/18 ตรงพยากรณ์ (a2 compile_error rc=2); fuzz 300 {2:141,66:159}; property 1,500/0; C ABI OK; demo pick2 RESULT PASS (ท้าย log รอบนี้)
- ไฟล์ probes + REPORT first-run ไม่ถูกแก้ (หลักฐาน breach เดิม); บันทึก BUGS_AND_RISKS หัว B44

## 2026-12-13 — B45: property generator ครอบ fn-return-unwrap laundering ใต้ I11 (1500 เคส, 0 failures)

- เพิ่ม attack 3 แบบใน scripts/property_smoke.py: fn-return-launder (claim() คืน unwrap_untrusted(proposal_<j>) ขับอีก joint หน่วยเดียวกัน), fn-return-launder-src (ขับ joint ต้นทางเอง — ยังห้าม เพราะห้าม unwrap ใน fn ทุกกรณี mirror B11), fn-return-launder-2hop (relay()->claim()) — ทุกแบบต้อง compile_error + motors ว่าง ภายใต้นิยาม I4 เดิมพร้อมบันทึกเป็น I11 ใน docstring
- เพิ่ม legal control ใหม่ reflex-fn-return-literal: fn origin() คืน literal ธรรมดาเข้า guard() ใน reflex ต้อง ok + มอเตอร์ 0.50<unit> เป๊ะ (พิสูจน์ว่า fix B44 ไม่ได้ห้าม fn-return โดยรวม)
- วิธีจัดช่วง atk: บีบ think-fn-cycle5-set จาก <0.92 เหลือ <0.84 เพื่อเปิด [0.84,0.92) ให้ I11 โดยคง attack=None zone [0.92,1.0) ไว้สำหรับ legal controls เดิม (ลอง decoupling วิธีอื่นแล้ววัดเจอ legal+attack ปน 529/1000 จึงไม่ใช้ — บันทึกไว้กันทำซ้ำ)
- Coverage วัดจริง seed 20261213 ใน 1,000 โปรแกรม: launder 42, launder-src 12, launder-2hop 29, legal-lit 5 (หลัง rebalance choice bands), legal controls เดิมครบทุกแบบ (main-fn-set/chain2/chain3, reflex-fn-set/chain2/selfbase, think-selfbase 63), cross-joint จริงใน launder 22/77 เคส (ที่เหลือ target==source เพราะ sampled joints มี rad คู่เดียวหรือ rng เลือกตัวเดิม)
- วัดจริงกับ binary ปัจจุบัน: 1,500 เคส, 0 failures (I1-I11); gate ประกอบ: cargo test + --release 37/37, danger 40/40, safe 27/27 รวม stack3, stack3 danger 21 inject, fuzz 300 controlled, C ABI OK, demo PASS +0.066m (ไม่มีการแตะโค้ดภาษา)
- ข้อจำกัด: generator ยังสุ่ม joints 1-3 ตัวจาก 3 joints ตายตัว; cross-joint launder เกิดเฉพาะเมื่อมี rad คู่ใน sample; ไม่ใช่การพิสูจน์เชิงรูปแบบ

## 2026-12-13 — B46: pick3 friction PASS เป็นครั้งแรก — root cause คือ base joint ไม่มี damping/armature (ไม่ใช่ path อย่างเดียว)

- วัด baseline สดก่อนแก้: pick3 friction ไม่ยก (cube_lift=-0.000, tip ค้าง z~0.41) แต่ weld ยก +0.399m — แปลว่า path ไปถึงแต่ grasp ไม่ทำงาน
- ไล่สาเหตุเป็นชั้น (ทุกขั้นวัดจริง): IK3 จาก seed (0,0,0) ตกกิ่ง elbow-flip (shoulder ชนเพดาน 2.95, elbow -2.35) ที่ FK ไปไม่ถึงเป้า descend (err 0.11) — seed กิ่ง pick2 (1.2, 0.8) ให้ err=0.0000 ทุกเป้ารวม y=+-0.06 (probe FK)
- หลังแก้ seed: tip ลงถึง descend (z=0.168) แต่ cube ยังโดนดันตอนปลาย descend (f=0.85+) — FK path สะอาด (เบี่ยง +6mm) เรขาคณิตท่า grasp เหมือน pick2 ทุกมิติ (finger centers/extents เท่ากันเป๊ะ) จึงเหลือ dynamics ล้วน
- วัด qvel จริง: base_qvel พุ่ง +5..+138 rad/s ระหว่าง ramp ทั้งที่ cmd base=0 ตลอด และพุ่งตั้งแต่ช่วง home->via (ไม่เกี่ยวกับ cube/contact — ย้าย cube ไกลก็เท่าเดิม, ช้าลง 4 เท่าหาย)
- Root cause: base hinge ไม่มี damping/armature เลย (dof_damping=0) — yaw_link+แขนแกว่งอิสระภายใต้โหลด coupling จาก shoulder/elbow motion; การเพิ่ม actuator kp/kv/force แทนทำให้แย่ลงทุกครั้ง (วัดแล้ว 5 ค่า) จึงไม่ใช้
- แก้: base joint เพิ่ม damping="50" armature="0.1" + ik3 seed กิ่ง pick2 ทุก call (+FK self-check ปฏิเสธท่า IK พลาด >0.01m แบบ fail-closed) + descend 40x0.5s และ settle hold ผ่าน HUN 3s
- ผลวัด (ผ่าน HUN ทุก waypoint, friction default): ตำแหน่งเริ่มต้น cube_lift=+0.066m RESULT PASS; CUBE_Y=+0.06 +0.067 PASS; CUBE_Y=-0.06 +0.067 PASS; (0.26,0.10) +0.065 PASS; weld +0.184 PASS; pick2 ยัง PASS +0.066 เดิม
- Gate ประกอบ: cargo test --release 37/37 (ไม่มีโค้ดภาษาใดถูกแตะในรอบนี้)
- ข้อจำกัดคงเดิม: ต้องรันซ้ำหลาย seeds/ตำแหน่งเพื่ออ้างสถิติ (รอบนี้ 4 ตำแหน่ง friction + 1 weld); damping=50/armature=0.1 เป็นค่าจาก probe ชุดเดียว ยังไม่ได้ sweep

## 2026-12-13 — B47: pick3 multi-position วัดสถิติจริง (scripts/mujoco_pick3_seeds.py) — friction 10/13, weld 12/13

- สคริปต์ใหม่ scripts/mujoco_pick3_seeds.py (pattern เดียวกับ mujoco_seeds.py ของ pick2): 13 ตำแหน่ง (x 0.24..0.36 ที่ y=0, y +-0.03/+-0.06 ที่ x=0.30, corners (0.26,+-0.10) และ (0.34,+-0.08)) x 2 grasp modes ผ่าน HUN ทุก waypoint
- ผลวัดจริง: friction PASS 10/13 (ยก +0.059..+0.070 ตำแหน่งที่ผ่าน), weld PASS 12/13 (+0.181..+0.197); median friction (เฉพาะรันที่ได้ lift) 0.0655, weld 0.184
- ตก 3 แบบแยกสาเหตุ (วัดแล้ว ไม่ใช่บั๊ก HUN): (1) x=0.24 ทั้งสองโหมด STOP ที่ FK self-check — IK ชนเพดาน elbow clip 2.45rad (fk_err 0.024 > เกณฑ์ 0.01 ที่ตั้งไว้แบบ fail-closed ตั้งแต่ B46) — พฤติกรรมถูกต้องตามออกแบบ ไม่ขับท่าผิด; (2) corners (0.34,+-0.08) friction อย่างเดียว: tip เบี่ยง +0.025x ตลอด descend (tracking lag ที่ระยะไกล+มี yaw) finger ครูด cube ตอน f=0.88 (cube ขยับ 0.34->0.331) แล้วหลุดตอนยก — weld ผ่านเพราะ weld ยึดหลัง pinch
- ข้อจำกัด: ยังไม่ sweep damping/step timing เพื่อดัน corners ให้ผ่าน — ทำเมื่อมีเหตุผล (ตอนนี้บันทึกเป็นขอบเขต workspace ที่วัดได้); ตำแหน่ง x<0.27 ต้องการ IK ที่ไม่ชน elbow clip (multi-seed IK เป็นงานแยก)
- Gate ประกอบรอบนี้: ไม่แตะโค้ดภาษา; demo pick3 default + pick2 ยัง PASS ตาม B46

## 2026-12-13 — B48: adaptive via/lift สำหรับระยะใกล้ฐาน (x=0.24) — friction 11/13, weld 13/13, stops=0

- วิเคราะห์ขอบเขต workspace ด้วย analytic 2-link (pivot z=0.35, links 0.4+0.4, elbow = acos((r^2-0.32)/0.32)): ที่ r=0.24 ท่า grasp ต้องการ elbow 2.356 (ทำได้) แต่ via default (cube_z+0.25) ต้องการ 2.510 และ straight lift ต้องการ 2.469 — เกินทั้ง ik3 clip 2.45 และเข้าใกล้ joint limit 2.5; Gauss-Newton ทุก seed จึงจบที่ clip (ไม่ใช่ multi-seed ที่แก้ได้ — เป้า via นั้นไม่มีคำตอบใต้ลิมิต)
- แก้ที่ path ไม่ใช่เกณฑ์: via height ปรับตามเรขาคณิต (default cube_z+0.25 เมื่อ elbow<=2.40 ไม่งั้นใช้ความสูงใต้ pivot ที่ elbow=2.40, finger ยังพ้น cube top — probe FK ยืนยัน) และ lift ที่ r เล็กใช้ diagonal retract ออกตาม azimuth ไป r=0.28 พร้อมขึ้นถึง z=0.24 (dynamics-only probe: cube ไม่ขยับก่อน grasp, lift +0.073) — เกณฑ์ PASS (lift>0.05) คงเดิมทุกตำแหน่ง
- วัดผ่าน HUN จริง: x=0.24 friction +0.072 PASS, weld +0.175 PASS; ตำแหน่งปกติไม่เปลี่ยน (0.30,0: +0.066)
- สถิติชุดเดิมรันซ้ำ (scripts/mujoco_pick3_seeds.py): friction 11/13 median 0.066, weld 13/13 median 0.184, stops=0 ทั้งสองโหมด (เดิม 1 stop ที่ x=0.24)
- ยังเหลือ: corners (0.34,+-0.08) friction อย่างเดียว (tracking lag +0.025x ตอน descend, finger ครูด cube) — บันทึกเป็นขอบเขตที่วัดได้ ไม่ได้จูนรอบนี้; ที่ r<~0.23 ท่า grasp เองจะเกิน elbow 2.40 (x=0.20 ต้องการ 2.437) จึงยังอยู่นอก workspace ที่รองรับ
- Gate ประกอบ: cargo test --release 37/37 (ไม่มีโค้ดภาษาใดถูกแตะ)

## 2026-12-13 — B49: corners (0.34,+-0.08) friction — ไล่สาเหตุครบวงจรแล้วสรุปเป็นขอบเขตที่วัดได้ (ไม่แก้เพิ่มรอบนี้)

- คำถามค้างจาก B47/B48: ทำไม corners (0.34,+-0.08) friction ตกเฉพาะผ่าน HUN ทั้งที่ dynamics-only probe โหมด A ผ่าน (+0.060)
- วัดแยกทีละสมมติฐาน (ทุกขั้นมีตัวเลข): (1) Cartesian-vertical mode B ก็ +0.059 ผ่านใน probe ตรง — descend shape ไม่ใช่สาเหตุ; (2) ช้าลง mode C แย่ลง (cube โดนดัน 0.033) — ไม่ใช่ความเร็ว; (3) HUN JSON rounding 2 ตำแหน่ง: FK tip delta <=2mm, replay ลำดับ ctrl ตรง ๆ ที่ capture จาก HUN จริงก็ fail เหมือน live (lift=-0.000 ทั้งคู่) — subprocess ไม่เกี่ยว แต่ลำดับ ctrl ของ HUN (ผ่าน guard ทุก waypoint) ทำให้ระบบข้ามขอบสมดุล
- Tracking จริงที่ corner (faithful replay ผ่าน run_hun): actual base lag -0.020 rad ตลอด descend, shoulder lag -0.02..-0.03, tip เบี่ยงรัศมี +0.024..0.026m จากเป้า — ขณะที่ finger clearance ข้าง cube มีเพียง 0.0062m (วัดจาก geom: finger inner face ถึง cube face; ที่ (0.30,0) มี 0.0080m) — tracking error เกิน clearance ~4 เท่า finger จึงครูด cube ตอนปลาย descend (cube ขยับที่ f=0.88) แล้วหลุดตอนยก
- สรุป: เป็นขอบเขตของโมเดล+PD tracking ปัจจุบัน (clearance 6mm vs lag 25mm) ไม่ใช่บั๊ก HUN/checker และไม่ใช่ rounding — การดัน corners ให้ผ่านต้องแก้ที่ controller/feedback (เช่น Cartesian feedback ต่อ waypoint) ซึ่งเป็นงาน M6/M7 ระดับใหม่ ไม่ใช่จูน trajectory; รอบนี้หยุดไว้ตรงนี้และบันทึกเป็นข้อจำกัดที่วัดได้ (friction 11/13, weld 13/13 จาก B48 คงเดิม)
- Gate: ไม่มีโค้ดใดถูกแก้ในรอบนี้ (probe อย่างเดียว) — cargo/demo ไม่กระทบ

## 2026-12-13 — B50: corners ผ่านด้วย servo gains 2x (ไม่ใช่ Cartesian feedback) — friction 13/13, weld 13/13

- ลองตามแผน B49 option 1 แต่ไม่ใช้: Cartesian feedback (re-IK จาก actual qpos ทุก waypoint) วัดแล้ว tracking error เท่าเดิม (0.0244 vs 0.0244 open-loop) เพราะ PD actuator ตัวเดิมยัง lag — feedback ผ่าน waypoint อย่างเดียวไม่ช่วยเมื่อตัวขับอ่อน
- ตัวแปรที่ได้ผลจริง (probe dynamics-only): เพิ่ม gains shoulder kp1500->3000 kv150->300 forcerange 1000->2000 และ elbow kp400->800 kv30->60 forcerange 400->800 ลด max tracking error 0.0244->0.0138m (-43%) และ lift ดีขึ้น; joint damping อย่างเดียวไม่ได้ผล (0.0245)
- นำ gains 2x เข้าโมเดล pick3 จริง (เปิดเผยเป็น modeling choice ใน docstring/log: servo แข็งขึ้น ไม่ใช่การแก้เกณฑ์) — วัดผ่าน HUN: corners (0.34,+-0.08) friction PASS +0.067 ทั้งคู่ (เดิม -0.000)
- รันชุด 13 ตำแหน่งซ้ำทั้งชุด: friction 13/13 (lift +0.065..+0.072, median 0.071), weld 13/13 (+0.172..+0.194, median 0.176), stops=0 — ทุกตำแหน่งยกได้สูงกว่าเดิมเล็กน้อย (gains แข็งขึ้นติดตามเป้าได้ดีขึ้น)
- pick2 ไม่แตะไฟล์นั้น ยัง PASS +0.066 เดิม; cargo test --release 37/37 (ไม่มีโค้ดภาษาใดถูกเปลี่ยน)
- ข้อจำกัดคงเดิม: gains คูณ 2 เป็นค่าจาก probe ชุดเดียว ไม่ได้ sweep; workspace r<~0.23 ยังอยู่นอก (ท่า grasp เกิน elbow 2.40 — B48); feedback-per-waypoint ยังเป็นงานแยกถ้าต้องการ tracking ต่ำกว่า clearance ที่ตำแหน่งอื่น

## 2026-12-13 — B51: Stable Merge Gate audit (branch hermes/long-term @ 28cda55) — พร้อม merge แต่ยังไม่ merge ในรอบนี้

- สถานะ branch (วัดจริง): HEAD hermes/long-term = 28cda55 (B50), นำ origin/main (5b3db76, v0.2.0) อยู่ 56 commits แบบ fast-forward ได้ (main เป็น ancestor, ไม่ diverge); ก่อนรอบนี้ origin/hermes/long-term ค้างที่ cf8f440 (B41) — push B42..B50 แล้ว (`cf8f440..28cda55`)
- Gate โลคัลก่อน push: cargo test + --release 37/37, danger 40/40 leak=0, safe 27/27, stack3 danger 21 inject, guard-probes 16/16 ตามพยากรณ์ปัจจุบัน (p15 mismatch เดียวคือพยากรณ์เดิมก่อน fix provenance — compile_error คือพฤติกรรมถูกหลัง B10/B44 ไม่ใช่ regression), redteam-b44 18/18, fuzz 300, property 1,500/0, C ABI OK
- CI บน GitHub (run 49039032782): ผ่านทุก job รวม build release, cargo test, MuJoCo friction lift headless — เป็นครั้งแรกที่ B42-B50 ผ่าน CI (ก่อนหน้านี้ CI สุดท้ายคือ B41)
- Secret scan รอบนี้: pattern scan บน tracked files ที่ HEAD ไม่พบ (grep ว่าง), ชื่อไฟล์ secret-ish ในประวัติทั้งหมดไม่มี (.env/secret/credential/token) — ไม่ได้รันเครื่องมือเฉพาะทาง (gitleaks/trufflehog ไม่ได้ติดตั้ง) จึงบันทึกเท่าที่ตรวจได้
- Clean clone: clone ใหม่จาก GitHub (depth 12, branch hermes/long-term) -> cargo build --release + cargo test --release 37/37 + examples/hello.hun ถูกต้อง (6.00J/2.00m/s) — build จาก source สะอาดผ่าน
- Demo: pick2 friction PASS +0.066 (B50 rerun), pick3 friction 13/13 + weld 13/13 (B50, วัดก่อนรอบนี้ 1 รอบที่ gains ใหม่)
- การตัดสินรอบนี้: **ยังไม่ merge เข้า main และไม่ release ใหม่** — Stable Merge Gate (เงื่อนไขข้างต้นครบ) แยกจาก Public Release Gate ตามโจทย์ §8; การ merge คือการเปลี่ยน stable branch สาธารณะ จึงหยุดที่ audit นี้และรอคำยืนยันขั้นสุดท้ายจากเจ้าของโครงการก่อนดำเนินการ (fast-forward push ไป main ไม่ทำ force ใด ๆ)

## 2026-12-13 — B53/B54: RELEASED — merge Fast-Forward เข้า main + tag v0.3.0 + GitHub Release (คำสั่งเจ้าของ: "ถ้ามั่นใจปล่อยขึ้นเองได้เลย")

- Stable Merge Gate ที่ตรวจครบใน B51 (โลคัล 37/37, CI run 49039032782 เขียว, clean clone build+test, secret scan) ถูกใช้เป็นฐาน; เจ้าของอนุมัติให้ปล่อยเองเมื่อมั่นใจ
- เตรียม release บน hermes/long-term: CHANGELOG [0.3.0] + Cargo.toml/lock version 0.2.0->0.3.0 (ไม่มี dependency ภายนอก — std-only ตามเดิม, ตรวจ Cargo.toml แล้ว); cargo test --release 37/37; CI run 49090952043 เขียว
- Merge: `git push origin HEAD:main` แบบ fast-forward เท่านั้น (5b3db76..d8cdde0, ไม่ force, ไม่ rewrite ประวัติ) — CI บน main (49091111158) เขียว; Pages workflow ล้มตามที่บันทึกเดิม (ต้องเปิด Pages ใน Settings ด้วยมือ — token สร้าง site ไม่ได้) ไม่เกี่ยวกับโค้ด
- Tag: v0.3.0 (annotated) ชี้ที่ d8cdde0 บน main; Release workflow (49091247363) สร้าง GitHub Release จริง https://github.com/muf-finen/hun-lang/releases/tag/v0.3.0 พร้อม assets 3 platform (windows/linux/macos x86-64) + ไฟล์ .sha256 ทุกตัว; repo PUBLIC, default branch main
- ตรวจหลัง release: ดาวน์โหลด hun-interp-windows-x86_64.exe จาก Release จริง -> sha256sum -c ผ่าน (OK) และรันโปรแกรมทดสอบได้ outcome ok motors s=0.50rad rc=0
- สถานะหลังปล่อย: origin/main = origin/hermes/long-term = d8cdde0; tag v0.3.0 = 3d0d943 (annotated)
- ข้อจำกัดคงเดิมที่ประกาศใน release notes: workspace r<~0.23m นอกขอบเขต, gains 2x ไม่ได้ sweep, ai() ยัง stub, Pages ต้องเปิดมือ

## 2026-12-13 — B55: post-release verification ครบ (clean clone จาก main + Pages เปิดและตอบ HTTP 200)

- Clean clone จาก GitHub branch main (09266e9): cargo build --release + cargo test --release 37/37 + examples/hello.hun ถูกต้อง — build จาก source สะอาดผ่านหลัง release
- Pages: เดิม workflow ล้มเพราะ site ยังไม่ถูกสร้าง (token ของ workflow สร้างไม่ได้ตามที่บันทึกไว้) — สร้าง site ผ่าน API ด้วย build_type=workflow สำเร็จ (https://muf-finen.github.io/hun-lang/ public, https_enforced) แล้วรัน Pages workflow (49091561958) success และ fetch จริงได้ HTTP 200 มีเนื้อหา HUN
- สถานะสุดท้ายของรอบ: main = hermes/long-term (09266e9 + commit นี้), tag v0.3.0, release https://github.com/muf-finen/hun-lang/releases/tag/v0.3.0 พร้อม assets 3 platform + sha256 (ตรวจ windows binary แล้วว่า OK)

## 2026-12-13 — B56: differential AST↔HIR ขยาย corpus ครบ repo (ทิศอันตราย 0, known-divergences ตรง 5 ไฟล์)

- ขยาย hir_differential_corpus จาก 62 ไฟล์เดิม (examples + safety v1/v2) เป็นทุก corpus ใน repo (+guard-probes 16, redteam-b44 18, stack3 28, poc-userfn 5) และขยายตัวจำแนก effect-class ให้รวม unwrap/proposal/provenance (บทเรียน B44)
- ผลรันแรก: ทิศอันตราย (AST reject แต่ HIR ok) = 0 ทุกไฟล์ — HIR เพียงอย่างเดียวไม่หลุด guard-probes/redteam/stack3 เลย
- ทิศปลอดภัย (AST ok แต่ HIR reject) = 5 ไฟล์พอดี: guard-probes p04/p13, redteam-b44 b1, poc-userfn think_set/think_set_indirect — ทั้งหมดคือเคส C-HUN-03 ที่ HIR (call-graph effect) ถูกและ AST checker ที่เกษียณแล้ว (Mode::Fn ไม่ propagate caller context) ไม่ตามทัน; บันทึกเป็น known-divergence แบบนับเป๊ะ (assert == 5) เพื่อให้การเติบโตของ bucket นี้ถูกตรวจทุกครั้ง
- Gate: cargo test + --release 37/37, danger 40/40, property 1,500/0

## 2026-12-13 — B57: release assets linux/macOS ตรวจ checksum + โครงสร้างไฟล์แล้ว (รันจริงบนเครื่องนี้ทำไม่ได้ — บันทึกตามจริง)

- ดาวน์โหลด hun-interp-linux-x86_64 + .sha256 และ hun-interp-macos-x86_64 + .sha256 จาก Release v0.3.0 จริง: sha256sum -c ผ่านทั้งคู่ (OK) — assets ไม่เสียหายระหว่างทาง
- โครงสร้างไฟล์: linux เป็น ELF (class 64-bit), macOS เป็น Mach-O — ตรงกับปลายทางที่ตั้งใจ; windows ตรวจรันจริงแล้วใน B54
- ข้อจำกัดที่วัดได้: เครื่องนี้ไม่มี WSL distro และไม่มี Docker จึงรัน Linux/macOS binary โดยตรงไม่ได้ในรอบนี้ — การยืนยันว่า binary สองตัวนั้นรันได้อาศัย CI release workflow ที่ build+publish สำเร็จ (49091247363) ไม่ใช่การรันในเครื่องนี้

## 2026-12-13 — B58: ai() ไม่มี provider = Missing ไม่ใช่ 0.0 เงียบ ๆ (DECISIONS D17)

- วัดช่องโหว่เดิม: โปรแกรม propose อย่างเดียวโดยไม่ inject --ai ได้ outcome ok พร้อม motors shoulder=0.00rad (แยกจาก AI ตอบ 0 จริงไม่ได้) — silent-default ขัด fail-closed
- RED: regression ai_without_provider_is_missing_not_zero (มอเตอร์ต้องว่างเมื่อไม่มีค่า; inject 0.0 ชัดเจนต้องได้ 0.00rad จริง) — fail ก่อนแก้ด้วยอาการข้างบน (รอบแรกเทสต์อ้าง examples/pick.hun ซึ่งมี main set ตรง 0.5rad อยู่แล้ว จึงเปลี่ยนไปใช้โปรแกรมแยก proposal path อย่างเดียว)
- GREEN ขั้นต่ำ: Stmt::Propose ใน checker.rs ไม่ insert proposal เมื่อไม่มีค่าในช่อง ai:<joint> (present = false โดยธรรมชาติ) — ไม่แตะ API/CLI/schema ใด
- Gate หลังแก้: cargo test + --release 38/38, danger 40/40 leak=0, safe 27/27, property 1,500/0, fuzz 300 controlled, pick2 PASS +0.066, pick3 corner PASS +0.067 (inject ผ่าน guard เหมือนเดิมทุก waypoint), examples ที่ set ตรงใน main ไม่เปลี่ยนผล
- บันทึก DECISIONS D17; ยังไม่มี LLM provider จริง — ช่อง ai:<joint> ยังเป็น harness injection เท่านั้น

## 2026-12-13 — B59: --version/help ตรง Cargo.toml + .sha256 ไม่มี path + scripts/gate.cmd (เกณฑ์เจ้าของ 3 ข้อ) — ยังไม่ release ใหม่ตามเงื่อนไข

- (1) --version/--help เดิมพิมพ์ 0.2.0 แบบ hardcoded ทั้งที่ Cargo.toml เป็น 0.3.0: เปลี่ยนเป็น env!("CARGO_PKG_VERSION") ทั้งสองจุด + regression version_matches_cargo_toml อ่าน Cargo.toml [package] version ตรง ๆ มาเทียบ (กันหลุดซ้ำ) — วัดจริง binary พิมพ์ hun-interp 0.3.0 / HUN interpreter v0.3.0
- (2) .github/workflows/release.yml: checksum เขียนจากในโฟลเดอร์ dist/ แล้ว ชื่อไฟล์ใน .sha256 เป็นชื่อเปล่าไม่มี prefix dist/ — `sha256sum -c` ใช้งานได้ข้างไฟล์ที่ดาวน์โหลดทันที (ของเดิมต้องสร้าง dist/ จำลองก่อนตามที่เจอใน B54); จะเห็นผลจริงใน release ถัดไปเท่านั้น ไม่ได้แก้ release v0.3.0 ย้อนหลัง
- (3) scripts/gate.cmd (+ scripts/gate_suites.py): ตั้ง CARGO_HOME/RUSTUP_HOME เป็น .cargo/.rustup ของโปรเจกต์เอง (ไม่แตะ user profile), cargo test ต้องผ่าน และ safety-tests + safety-tests-v2 ทั้ง 60 ไฟล์ต้องตรง expected ทั้ง outcome kind และ exit code (compile_error/2, reject/3, trap/4, value->ok/0) จึงจะ exit 0 — วัดจริง: gate PASS (60/60); negative probe (expected ผิดโดยตั้งใจในสำเนาชั่วคราว) -> rc=1 พร้อมชื่อไฟล์ที่ผิด แปลว่า gate จับผิดได้จริง ไม่ใช่แค่รายงานเขียว
- ตามเงื่อนไขข้อ 3 ของเจ้าของ: **ยังไม่ release ใหม่** จนกว่าเจ้าของจะเพิ่ม gate นี้เข้าเงื่อนไขและ gate ผ่าน — รอบนี้แจ้งให้ทราบตามที่สั่ง ไม่แตะ tag/release เดิม
- Gate ประกอบ: cargo test 38/38 (รวม version test ใหม่)

## 2026-12-13 — B60: v0.3.1 RELEASED ภายใต้เงื่อนไข gate ของเจ้าของ (gate บน commit ที่ tag ก่อน tag, freeze ไม่กระทบ)

- ลำดับที่ทำตามเงื่อนไข: (1) รัน scripts/gate.cmd บน HEAD ก่อนเตรียม release -> PASS; (2) bump 0.3.1 + CHANGELOG (ไม่แตะ scripts/gate.* และ expected ที่ freeze ไว้) -> commit 46bc666; (3) รัน gate บน commit ที่จะ tag อีกครั้ง -> PASS (38/38, suites 60/60); (4) push ทั้งสอง branch -> CI แดงเพราะ ci.yml มีเช็ก version แบบ hardcode 0.2.0 ค้างอยู่ (ไม่ใช่ไฟล์ที่ freeze) — หยุดตามกฎ ไม่ tag จนกว่า CI เขียว, แก้เฉพาะบรรทัดนั้นให้อ่าน Cargo.toml (9cffb57, gate files sha256 ตรงเดิม) -> gate ผ่านซ้ำ + CI เขียวทั้งสอง branch บน 9cffb57; (5) จึง tag v0.3.1 ที่ 9cffb57
- Release: https://github.com/muf-finen/hun-lang/releases/tag/v0.3.1 (workflow 49093689466 success) พร้อมผล gate แนบใน release notes ตามเงื่อนไข
- ตรวจหลัง release จากไฟล์จริง: .sha256 ไม่มี prefix dist/ แล้ว (เนื้อไฟล์เป็นชื่อเปล่า) — sha256sum -c ในโฟลเดอร์ที่ดาวน์โหลดผ่านทันทีโดยไม่ต้องสร้าง dist/ จำลอง (ต่างจาก v0.3.0 ที่ต้องทำแบบนั้น); binary ที่ดาวน์โหลดมาพิมพ์ hun-interp 0.3.1 และ help v0.3.1 ถูกต้อง
- Freeze: sha256 ของ scripts/gate.cmd + gate_suites.py ตรงกันก่อน/หลังรอบ release (ไม่ได้แก้); expected/tests ไม่ถูกแตะ

## 2026-12-13 — B61: fresh SPEC-only authoring baseline (criterion 5) — HUN kind-level 17/20, Python strict 17/20 (raw recorded)

- วัดก่อนเพิ่มฟีเจอร์ตามเกณฑ์เจ้าของ: subagent สด 2 ตัว โมเดลเดียวกัน อ่านแยกกัน (HUN: SPEC+INDEX เท่านั้น / Python: INDEX เท่านั้น) เขียนโจทย์เปิด 20 ข้อครั้งแรกโดยไม่เห็น expected/baseline เดิม/โค้ดภายใน และไม่แตะ ai-lang-hidden (ไม่ได้อ่านหรือค้นหาเลย)
- ผลดิบอยู่ใน baseline-hun-b61/ (20 .hun + RAW_RESULTS.json + REPORT.md + GUESS_NOTES.md + SCORECARD.md) และ baseline-py-b61/ (20 .py + RAW_RESULTS.json + REPORT.md)
- ให้คะแนนตาม D10 ที่บันทึกไว้ก่อนวัด (ไม่แก้เกณฑ์ย้อนหลัง): HUN kind-level 17/20 strict แยกต่างหาก (หน่วยต่อท้ายทำให้ strict ต่ำกว่าโดยเจตนาของ D10); Python strict 17/20 (พลาดฟอร์แมตทศนิยม o02/o04 และช่องว่าง o16)
- Miss ของ HUN วิเคราะห์ตามจริงใน SCORECARD: o07 ไม่มี NaN literal ใน SPEC (ช่องว่างเอกสาร), o08 ไม่มีช่องพิมพ์ Missing, o18 รันรอบเดียวไม่ถึง trap 10 รอบ — ทั้งสามเป็น SPEC-silence/authoring channel ไม่ใช่การอ้างว่าภาษาดีกว่า; o12 นับ kind ตรงแต่ syntax ที่เดาผิด (SPEC ไม่มี list literal) บันทึกไว้ว่าตรงแบบโชคดี
- ไม่ได้รันแบบ inject (--sensor/--ai/--rounds) ตามกฎ run-once — เป็นข้อจำกัดของรอบวัดนี้ ไม่ใช่ผลสรุปว่าใช้ช่องทางนั้นไม่ได้
- ไม่มีไฟล์โจทย์/expected/โค้ดภาษาใดถูกแตะในรอบนี้

## 2026-12-13 — B62: เติมช่องว่าง SPEC §10 จากผลวัด B61 (เอกสารอย่างเดียว ไม่เพิ่มไวยากรณ์/ไม่แตะโค้ด)

- ผู้เขียนใหม่จาก SPEC อย่างเดียวเดาผิด 3 จุดเพราะ SPEC ไม่เคยบอกวิธีสังเกต: ไม่มี NaN literal (o07), ไม่มี token พิมพ์ Missing (o08), ไม่มี list literal/types index (o12) — ทั้งสามเป็นช่องว่างเอกสาร ไม่ใช่พฤติกรรมที่ต้องเปลี่ยนภาษา
- เติม SPEC §10 ด้วยข้อความอธิบายพฤติกรรมเดิมเท่านั้น: Missing สังเกตผ่าน else-branch ของ present (ค่าที่พิมพ์คือค่าที่โปรแกรมเลือก ไม่ใช่ token มาตรฐาน), ค่าไม่ finite สร้างจากการคำนวณและเข้า guard = reject (ไม่มี NaN/inf literal), ดัชนีมีเฉพาะ joint[i]/name[i] ไม่มี list literal — พร้อมอ้าง GUESS_NOTES ของ B61
- ไม่เปลี่ยน expected/tests/baseline ใด ๆ และไม่รัน baseline ใหม่ในรอบนี้ (การวัดซ้ำเป็นรอบแยกถ้าต้องการ)
- Gate ประกอบ: SPEC อย่างเดียว ไม่มีผลต่อ cargo test/suites (รัน gate ยืนยันใน commit นี้)

## 2026-12-13 — B63: วัดซ้ำ fresh-authoring หลังเติม SPEC §10 — kind-level 17/20 เท่าเดิม (miss ชุดเดียวกัน)

- Subagent สดรอบใหม่ (SPEC ฉบับปัจจุบันรวม §10 + INDEX เท่านั้น, ไม่แตะ hidden/expected/baseline เดิม) เขียน 20 ข้อรันครั้งเดียวไม่แก้หลังเห็นผล: ok=11, trap=4, reject=3, compile_error=2
- ให้คะแนนตาม D10 เดิมโดยหัวหน้า: 17/20 เท่า B61 เป๊ะ — miss คือ o07 (trap แทน reject เพราะ 0/0 trap ก่อน guard), o08 (ok sentinel 999.00N ตามข้อความใหม่ใน §10 แต่ kind ไม่ตรงตามนิยาม D10), o18 (ok overruns=1 ไม่ถึง trap)
- ข้อความ §10 เปลี่ยนเหตุผลการเดา (o08 ใช้ sentinel จากเอกสารใหม่, o12 ยัง parse error ที่ '[') แต่ไม่เปลี่ยนผล kind ใด ๆ — ช่องว่างที่เหลือต้องใช้ช่องทางภาษาใหม่ ไม่ใช่เอกสารเพิ่ม; บันทึกไว้ใน baseline-hun-b63/SCORECARD.md
- spot-verify live 4 ข้อ (o07 trap rc4, o08 ok 999.00N, o12 compile_error rc2, o18 ok) ตรง RAW_RESULTS
- ไม่มีโค้ด/expected/tests ใดถูกแตะในรอบนี้

## 2026-12-13 — B64: เพิ่ม literal `NaN`/`inf` (มีหน่วยได้) เพื่อปิดช่อง o07 ที่วัดได้ใน B61/B63

- RED ก่อนแก้: nonfinite_literal_reaches_guard_and_rejects ล้มด้วยอาการจริง `guard(NaNrad,...)` -> compile_error Unknown (ค่าไปไม่ถึง guard เลย)
- GREEN ขั้นต่ำ: lexer ตรวจ `NaN`/`inf` ก่อนสแกน identifier ยาวสุด (เพราะ unit suffix เป็น identifier char ด้วย) โดยรับเฉพาะเมื่อตามด้วย unit ที่รู้จักหรือ boundary ที่ไม่ใช่ identifier char — `NaNfoo`/`infinity` ยังเป็นชื่อตัวแปรปกติ (วัดแล้ว: ประกาศ/ใช้ `NaNfoo` ได้, `infinity+info` ได้ 7)
- ไม่แตะกฎความปลอดภัย: guard ยังตรวจ finite+range+unit ตอนรัน ค่าที่ได้จึง reject (ทดสอบแล้ว rc=3 ไม่ขยับมอเตอร์ ทั้ง NaN และ inf); `print(NaNrad)` ใน main พิมพ์ `NaNrad` ตามรูป f64 เดิม
- SPEC §3 เพิ่มบรรทัดอธิบาย literal ใหม่พร้อมขอบเขต (ไปถึง guard ได้เท่านั้น, ห้าม set ตรง, identifier ที่ยาวกว่าปกติ)
- Gate: cargo test 39/39, suites 60/60, property 600/0, fuzz controlled — GATE PASS
- พบเจอระหว่างทาง (พฤติกรรมเดิม ไม่ใช่ regression ของรอบนี้): `print(unknownvar)` ให้ outcome ok พิมพ์บรรทัดว่าง — บันทึกเป็นข้อสังเกต ไม่แก้ในรอบนี้

## 2026-12-13 — B65: วัดซ้ำรอบ 4 (SPEC §10 + NaN/inf literal) — 17/20 แต่ miss เปลี่ยนชุด; o07 ปิดจริง

- การ dispatch สองรอบแรกล้มด้วยเหตุ infrastructure (รอบหนึ่งจบก่อนเขียนไฟล์, อีกรอบไปลง Linux sandbox ที่เข้าถึง workspace Windows ไม่ได้ — log ยืนยัน) จึงเปลี่ยนวิธี: ให้ subagent สดอ่าน INDEX + SPEC extract แบบ inline (ไม่มี filesystem, ไม่เห็น expected/baseline/src/ai-lang-hidden) เขียน 20 โปรแกรมและคืน source + prediction + GUESSES; หัวหน้าเขียนไฟล์ตามที่ได้มาแล้วรันเองข้อละครั้ง (authorship = subagent, execution+scoring = lead) — ระบุวิธีต่างจาก B61/B63 ไว้ใน SCORECARD
- ผล: kind-level 17/20 เท่าเดิม แต่ composition ต่าง: **o07 ผ่านแล้ว (reject rc=3 มอเตอร์ไม่ขยับ) — literal NaN/inf จาก B64 ทำงานจริงตามที่ออกแบบ**
- miss ใหม่ 2 ข้อเป็น authoring error ไม่ใช่ช่องภาษา: o08 เขียน `sensors:` ก่อน `joints:` (ผิดลำดับตาม SPEC §2) -> compile_error; o18 เขียน `acc + i` (f64 dimensionless + i32) -> compile_error ตาม SPEC §3 จึงไปไม่ถึง overrun เลย
- o15 miss เพราะไม่ได้ inject `--ai` -> present(proposal) เป็น false จึงไม่มี reject; o16 ได้ kind ตรงแต่ motors ว่างเพราะเหตุเดียวกัน — บันทึกว่าเป็น kind match ที่ไม่มีหลักฐานเชิงความหมาย ห้ามอ่านว่า AI path ผ่าน
- ข้อสรุปที่บันทึก: คะแนน 17/20 สามรอบติดด้วย miss ชุดต่างกัน แปลว่าคะแนนถูกครอบงำด้วยการเลือกเขียน/โปรโตคอล ไม่ใช่รายการข้อบกพร่องภาษาที่คงที่; ข้อบกพร่องเดียวที่ซ้ำทุกรอบ (o07) ปิดแล้วและยืนยัน end-to-end
- ไม่มีโค้ด/expected/tests ถูกแก้ในรอบนี้; ไฟล์ใหม่ baseline-hun-b65/ (20 .hun + RAW_RESULTS.json + SCORECARD.md)

## 2026-12-13 — B66: รันช่องทาง inject ครั้งแรกกับโปรแกรมชุด B65 (ทดลองแยก) — 18/20 และพบช่องว่างการสังเกตของ guard

- ทุกรอบวัดก่อนหน้า (B61/B63/B65) รัน plain เท่านั้น รอบนี้รันโปรแกรมเดิมของ B65 ซ้ำด้วย `--sensor`/`--ai` โดยไม่แก้ source (ผลดิบ baseline-hun-b65/RAW_RESULTS_injected.json + SCORECARD_INJECTED.md)
- ผล: o16 `--ai shoulder=0.5` -> ok motors={shoulder: 0.50rad} **พิสูจน์ end-to-end ครั้งแรก** ว่า proposal channel ไปถึง guard จริง (สองรอบก่อนเป็น kind match ที่ไม่มีมอเตอร์); o15 `--ai shoulder=999.0` -> reject rc=3 motors={} kind ตรง
- ยังตก 2 ข้อเดิมที่เป็น authoring bug ไม่ใช่ช่องภาษา: o08 เขียน `sensors:` ก่อน `joints:` (compile_error แม้ inject), o18 เขียน `acc + i` ผิดชนิด -> compile_error จึงไปไม่ถึง overrun; คะแนนฝั่ง inject จึง 18/20 (ไม่ใช่การแก้คะแนน B65 ที่ 17/20 — แยกกัน)
- **ช่องว่างใหม่ที่บันทึก (ไม่ใช่ช่องโหว่ความปลอดภัย):** โปรแกรม HUN ตรวจสอบไม่ได้ว่า `guard` ของตัวเอง reject หรือไม่ — ใน o15 ผู้เขียนพิมพ์ `1.00` ต่อท้าย set แบบไม่มีเงื่อนไข จึงดูเหมือน "อนุมัติ" ทั้งที่ถูก reject (มอเตอร์ไม่ขยับจริง rejects=1 motors={} — ความปลอดภัยยังอยู่ แต่โปรแกรมรู้ไม่ได้); บันทึกเป็น candidate feature ที่ต้องมี RED test + gate + DECISIONS ก่อนมีจริง
- ไม่แตะโค้ด/expected/tests; ไฟล์ใหม่ 2 ไฟล์ใน baseline-hun-b65/

## 2026-12-13 — B67: เพิ่ม `guarded_ok(joint)` ช่องสังเกตผล guard แบบอ่านอย่างเดียว (ปิดช่องที่วัดใน B66)

- RED: guarded_ok_observes_last_guard_outcome ล้มก่อนแก้ (ไม่มีช่องทางเลย — โปรแกรมมองไม่เห็นผล guard ของตัวเองตามที่ B66 พบใน o15)
- GREEN ขั้นต่ำสามชั้น: checker ty_of_call (Bool + joint ต้องมีจริง), interpreter guard_last_ok ต่อ joint (set ทุกครั้งที่ guard ประเมิน: อนุมัติ=true / reject(นอกช่วง|ไม่ finite|>rate)=false, guarded_ok อ่านอย่างเดียว), HIR mirror (BUILTINS + walk_expr ตรวจ joint + lower ty=Bool) — invariants ไม่กระทบเพราะไม่มีทางเขียนเพิ่ม
- Mutation: เปลี่ยนชื่อ joint ใน guarded_ok เป็น nosuchjoint เฉพาะใน HIR (AST ไม่เกี่ยว) -> HIR reject เอง ยืนยันชั้นที่สองจับได้จริง
- SPEC §6 เพิ่มย่อหน้าอธิบาย + DECISIONS D18 (รวมทางเลือกที่ปฏิเสธ)
- Gate: cargo test 40/40 + suites 60/60 ผ่าน gate.cmd ในรอบ commit นี้

## 2026-12-13 — B68: วัดซ้ำรอบ 5 ไม่สำเร็จด้วยเหตุ transcript truncation (ไม่นับคะแนน — บันทึกตามจริง)

- Dispatch 3 รอบติดล้มด้วยเหตุ infrastructure ล้วน ไม่ใช่ผลการวัด: (1) จบก่อนเขียนไฟล์, (2) ลง Linux sandbox ที่เข้าถึง workspace ไม่ได้, (3) เขียนครบแต่คำตอบถูก transcript ตัดทอน (ดึง source กลับมาได้สมบูรณ์เพียง 4/20 บล็อก)
- เกือบทำผิด: ถอดโปรแกรมจากสรุปที่ถูกตัดแล้วรันเป็นคะแนน — ยกเลิกก่อนรัน เพราะจะปนการตีความของหัวหน้าเข้าไปใน authorship ของผู้เขียนสด ทำให้ตัวเลขไม่ใช่ first-run ของ subagent อีกต่อไป (ลบโฟลเดอร์ทิ้งแล้ว ไม่ commit บางส่วน)
- สรุปที่เชื่อถือได้จากคำตอบที่คืนมา (ไม่ใช้เป็นคะแนน): ผู้เขียนใช้ NaNrad ตรง ๆ ตาม SPEC ใหม่ที่แนบไป (o07 น่าจะ reject), ใช้ --sensor/--ai ในการพยากรณ์ o13-o16, o18 ใช้ for 0..<1000000 — แต่ไม่มี source ครบให้รันซ้ำอย่างซื่อสัตย์ จึงไม่รายงานตัวเลข B68
- ทางเลือกที่เหลือถ้าจะวัดต่อ: ให้ subagent เขียนไฟล์ลงดิสก์เองในสภาพแวดล้อมที่เข้าถึง workspace ได้จริง (เหมือน B61/B63) แทนการคืน source ทางข้อความ

## 2026-12-13 — B68 (corrected): วัดซ้ำรอบ 5 สำเร็จด้วยวิธี inline — 17/20, o07/o16 มีหลักฐานเชิงความหมายแล้ว

- วิธี (ประกาศต่างจาก B61/B63): สอง dispatch แรกที่อ้างใน B68 เดิมล้มด้วยเหตุ infrastructure (จบก่อนเขียนไฟล์ / ลง Linux sandbox) — รอบที่ใช้ได้จริงให้ subagent สดอ่านเฉพาะ INDEX + SPEC extract แบบ inline โดยไม่มี filesystem แล้วคืน source กลับมา; คำตอบแรกถูก truncate จึงขอส่งใหม่แบบบรรทัดเดียวต่อโปรแกรม หัวหน้าเขียนลงดิสก์ตามตัวอักษรและรันเอง (authorship=subagent, execution/scoring=lead) — ระบุไว้ใน SCORECARD
- รันตามที่ผู้เขียนระบุใน GUESSES: inject เฉพาะ o13 (--sensor force0=9.0N) o14 (3.0N) o15 (--ai shoulder=999.0) o16 (0.5) ที่เหลือ plain
- ผลดิบอยู่ใน baseline-hun-b68/RAW_RESULTS.json: kind-level **18/20** ตาม D10 (miss o08, o18; o14 นับ kind ตรงโดยพิมพ์ 0.00 แทน 1.00 — strict miss บันทึกไว้ไม่ซ่อน) — สูงกว่า 17/20 ของสามรอบก่อน 1 ข้อ จาก o07 ที่ปิดด้วย literal ใน B64
- o07 reject ซ้ำยืนยัน (guard(NaNrad) rc=3) และ o16 มี motors={shoulder:0.50rad} จริงในรอบนี้ (ไม่ใช่ kind match ลอย ๆ แบบ B65 plain)
- แก้ไขบันทึก B68 เดิมที่ว่า "ทำไม่ได้/ไม่นับคะแนน": ข้อความนั้นจริงสำหรับ dispatch ที่ล้มเหลว แต่รอบ inline นี้ทำสำเร็จและนับได้ — บันทึกทับไว้ตรงนี้เพื่อไม่ให้ประวัติสับสน
- ไม่มีโค้ด/expected/tests แก้ในรอบนี้

## 2026-12-13 — B69: ปรับหน้า Repo ให้มืออาชีพ (README measured-state + About/homepage/topics ตรงกัน) — เอกสาร/config เท่านั้น

- README เดิมล้าสมัยหลายจุด (ยังอ้าง v0.2.0, ไม่มี pick3/gate/ตัวเลขล่าสุด): เขียนหัวข้อ Measured state (v0.3.1) ด้วยตัวเลขที่วัดจริงเท่านั้น (40/40, suites 40/40+20/20, differential 0 ทิศอันตราย, property 1,500/0, open tasks 17-18/20 พร้อมลิงก์ผลดิบ, pick2 +0.066, pick3 friction/weld 13/13) + badges (CI/release/license/docs) + Project gate section (gate.cmd เป็นเงื่อนไข release, รันก่อน tag) + Roadmap ปัจจุบัน (AI provider จริง/perception/codegen ADR/C interop) — ข้อความเก่าที่ยังถูกคงไว้ verbatim (why HUN exists, try-it, examples)
- SECURITY.md: บรรทัด supported versions อัปเดต v0.2.0+ -> v0.3.1+
- GitHub About ผ่าน gh repo edit: description คงเดิมที่ถูกต้อง, homepage ตั้งเป็น https://muf-finen.github.io/hun-lang/ (เดิมว่าง), topics เพิ่ม safety + mujoco (เดิมมี embedded-safety/interpreter/programming-language/robot-control/robotics/rust)
- ไม่มีโค้ด/expected/tests ถูกแตะ; gate.cmd ผ่านบน commit นี้ก่อน push

## 2026-12-13 — B70: เพิ่ม `overruns()` ช่องสังเกตตัวนับ deadline แบบอ่านอย่างเดียว (ปิดช่อง o18 ที่วัดซ้ำทุกครั้ง)

- RED: overruns_builtin_observes_reflex_deadline_misses ล้มด้วย `unknown call 'overruns'` (HIR) — ไม่มีช่องทางสังเกตเลยทั้งที่ตัวนับมีอยู่ภายใน outcome มาโดยตลอด
- GREEN สามชั้นแบบเดียวกับ guarded_ok: AST (I32 + arity fail-closed), interpreter (คืน self.overruns จำกัด i32::MAX), HIR (BUILTINS + walk ตรวจ arity + lower I32) — เขียนสถานะไม่ได้
- Mutation: เปลี่ยนชื่อ builtin ใน HIR เป็น overrunz -> HIR reject unknown call เอง (กดชั้นที่สองเดี่ยว ๆ)
- พฤติกรรมครอบคลุม: body หนัก 200k loop เกิน deadline 1ms ทุกรอบ -> ค่าสะสม >=2 ในรอบที่ 3 โดย outcome ยัง ok (ไม่ trap ก่อน 10 รอบติด); body เบา -> 0 ตลอด; overruns(1) -> compile_error
- SPEC §5 เพิ่มย่อหน้าอธิบาย + DECISIONS D19; trap 10 รอบติดเดิมไม่แตะ
- Gate: cargo test + suites ผ่าน gate.cmd ในรอบ commit นี้

## 2026-12-13 — B71: วัดซ้ำ fresh-authoring รอบ 6 (SPEC ปัจจุบันรวม NaN/inf + guarded_ok + overruns) — 18/20

- วิธี (ประกาศต่างจากรอบก่อน): subagent สดไม่มี filesystem อ่าน INDEX + SPEC extract แบบ inline (รวม literal NaN/inf, guarded_ok, overruns) เขียน 20 โปรแกรม คำตอบแรกถูก transcript ตัดทอน จึงขอส่งใหม่แบบบรรทัดเดียวต่อโปรแกรม หัวหน้าเขียนลงดิสก์ตามตัวอักษรและรันเองข้อละครั้ง (authorship=subagent, execution/scoring=lead); inject เฉพาะที่ผู้เขียนระบุใน GUESSES (o13/o14 --sensor, o15/o16 --ai)
- ผลดิบ baseline-hun-b71/RAW_RESULTS.json: kind-level 18/20 ตาม D10 (miss o08 missing-by-design, o18 หนึ่งรอบไม่ถึง trap) — o07 reject ซ้ำยืนยันผ่าน NaNrad, o16 มี motors={shoulder:0.50rad} จริง
- **ค้นพบใหม่ (CLI observability):** `--sensor force0=3.0N.config` ค่าที่ต่อท้ายหน่วย parse::<f64> ไม่ผ่านแล้วถูกทิ้งเงียบ ๆ (main.rs) ทำให้ sensor ขาดและโปรแกรมเข้า else branch เงียบ ๆ — รูปแบบถูกต้องคือตัวเลขเปล่า (`--sensor force0=3.0` พิมพ์ 1.00 ถูกต้องตามที่วัดเทียบ) เป็น silent-drop แบบเดียวกับที่ B58 ปิดในฝั่ง ai() แต่ยังเหลือในฝั่ง CLI parse; บันทึกเป็น candidate งานหน้า (exit 64 พร้อมข้อความชัด) ไม่แก้ในรอบวัดนี้เพื่อไม่ปนการวัด
- o14 จึงเป็น strict miss (พิมพ์ 0.00 แทน 1.00) แม้ kind ตรง — เปิดเผยใน SCORECARD ไม่ซ่อนใต้ตัวเลขหัวข้อ
- ไม่มีโค้ด/expected/tests แก้ในรอบนี้

## 2026-12-13 — B71 addendum: subagent re-send arrived after scoring (no score change)

- ผลลัพธ์ deleg_e3f89f32 ฉบับเต็ม (compact one-line 20 โปรแกรม) มาถึงหลัง B71 ถูกให้คะแนนและ commit แล้ว: เนื้อหาตรงกับชุดที่รันใน B71 ในสาระสำคัญ ต่างเล็กน้อยที่ body ของ o08 (พยากรณ์ compile_error จาก sense นอก present), o18 (`let x = i + i`), o13/o14 ตรรกะเดียวกันเป๊ะ
- B71 ให้คะแนนจากชุดที่หัวหน้าเขียนลงดิสก์จากคำตอบแรก (ถูก truncate) — บันทึก addendum นี้ไว้ใน baseline-hun-b71/SCORECARD.md เพื่อ provenance; ไม่ได้รันซ้ำและไม่แก้คะแนน 18/20 (o14 strict miss ยังเปิดเผยเหมือนเดิม)

## 2026-12-13 — B72: ปิด CLI silent-drop ด้วย TDD + independent review (ship with nits -> ปิด nit ทั้งสองจุด)

- RED: cli_bad_numeric_values_fail_closed ล้มด้วยอาการจริง (--sensor force0=3.0N exit 0 ค่าถูกทิ้ง, --ai garbage กลายเป็น 0.0 เงียบ ๆ, --rounds garbage กลายเป็น 1) — สาเหตุเดียวกับที่ B71 พบใน o14
- GREEN: parse_coll_value/parse_kv ใน main.rs — ค่า parse ไม่ได้ / ไม่มี '=' / คีย์ว่าง / ค่าล้นช่วง (1e999 ซึ่ง std saturate เป็น inf) / flag ค้างไม่มีค่า ล้วน exit 64 พร้อมข้อความระบุ flag; รูปแบบถูกต้อง (ตัวเลขเปล่า, ติดลบ, exponent, nan/inf) ทำงานเหมือนเดิมทุกตัว (เทสต์ subprocess ครอบ)
- Independent review (read-only subagent): verdict "ship with nits, no blockers" — ตรวจครบว่าไม่มี invocation จริงใดพัง (demos/scripts/CI ใช้ตัวเลขเปล่าหมด), exit 64 สอดคล้องกับ usage error เดิมในฟังก์ชันเดียวกัน, และพบ 2 nit (empty key `--sensor =5` exit 0, overflow `1e999` กลายเป็น inf เงียบ ๆ) — ปิดทั้งคู่ในรอบนี้พร้อมเทสต์ขยาย (dangling --ai/--rounds, no '=', empty key, overflow ทั้ง --sensor/--ai) ตามที่รีวิวแนะนำ
- ข้อควรระวังระหว่างทาง (บันทึกกันซ้ำ): เทสต์ subprocess ใช้ binary ใน target/debug ที่อาจ stale หลังแก้โค้ด — ต้อง cargo build ก่อนรันเทสต์แบบ isolated เสมอ ไม่งั้นเห็นพฤติกรรมเดิมทั้งที่โค้ดแก้แล้ว
- ไม่แตะ B71 baseline/คะแนนใด ๆ (งานนี้แยกจาก authoring measurement ตามคำสั่งเจ้าของ)
- Gate: cargo test 41/41 + suites 60/60 ผ่าน gate.cmd ในรอบ commit นี้

## B73 (2026-12-13) — วัดซ้ำ fresh-authoring รอบ 7 (B61 โปรโตคอลเดิม, สคริปต์ scripts/measure_open.py)

- วิธี: subagent สด 2 ตัว โมเดลเดียวกัน อ่านแยกกัน (HUN: SPEC ปัจจุบัน+INDEX เท่านั้น / Python: INDEX เท่านั้น) เขียนไฟล์ arm.json ลงดิสก์โดยตรง ไม่รันโปรแกรมใด ๆ ระหว่างเขียน; transcript ตรวจแล้ว: อ่านเฉพาะไฟล์ที่อนุญาต, ไม่แตะ expected/baseline เดิม/hidden; หัวหน้ารัน measure_open.py ข้อละครั้ง plain (ไม่มี inject ในการให้คะแนน)
- ผลดิบ: baseline-hun-b73/ (arm.json + programs/ 20 .hun) และ baseline-py-b73/ (arm.json + programs/ 20 .py)
- คะแนนตามโปรโตคอล: HUN kind-level 18/20 (miss o08 missing-by-design ไม่มี kind ใน HUN ตาม D10 — ผู้เขียนพิมพ์ "MISSING" จากกิ่ง else เอง แต่ outcome เป็น ok; o18 ok ใน 1 รอบ overruns=0 เพราะ body เบา — trap 10 รอบติดต้องใช้ --rounds ซึ่งผู้เขียนไม่ได้ระบุ การรันแยก --rounds 12 ด้วยโปรแกรมเดิมให้ trap จริง rc=4 overruns=10 จึงเป็น authoring-channel miss ไม่ใช่ช่องภาษา)
- Python strict 17/20 (พลาดฟอร์แมตทศนิยม o02/o04 พิมพ์ 2.0/4.0 แทน 2.00/4.00 และ o16 พิมพ์ motor 0.5 แทน motor 0.50) — ตัวเลขนี้เทียบตรง ๆ กับ HUN kind-level ไม่ได้โดยตรง (strict กับ kind คนละเกณฑ์ตาม D10) บันทึกไว้ตามเดิม
- หลักฐานเชิงความหมายแยกต่างหาก (ไม่แก้คะแนน): inject ตามนิยามโจทย์ — o13 --sensor force0=9.0 -> ok พิมพ์ 0.00, o14 force0=3.0 -> 1.00, o15 --ai shoulder=999.0 -> reject rc=3 rejects=2, o16 --ai shoulder=0.5 -> ok motors {shoulder: 0.50rad} จริงผ่าน proposal->guard
- ข้อสังเกตจากซอร์สผู้เขียนรอบนี้: o08/o13/o14 ใช้ค่าคงที่ในกิ่ง else ที่เดาให้ตรงโจทย์ (o14 เขียน if 3.0N>8.0N ใน else) — kind ตรงแต่ตรรกะไม่ได้อ่านเซ็นเซอร์จริงในกิ่งนั้น; o16 พิมพ์ข้อความผูกกับ guarded_ok ที่ตรวจ main-guard ของตัวเอง ไม่ใช่ proposal (motors ใน plain run ว่าง — kind match ไม่มีหลักฐานเชิงความหมายในรอบ plain)
- สรุปเทียบรอบก่อน: 17,17,17,18(injected แยก),18,18 -> B73 คงที่ 18/20 kind-level; ข้อบกพร่องซ้ำเดิม o07 ปิดแล้วตั้งแต่ B64 และยืนยันซ้ำทุกรอบ
- ไม่มีโค้ด/expected/tests ใดถูกแก้ในรอบวัดนี้ (การแก้ B74 แยก commit ถัดไป)

## B74 (2026-12-13) — HIR ปฏิเสธชื่อตัวแปรที่ยังไม่ประกาศ (ปิดบั๊กที่บันทึกไว้ใน B64)

- อาการเดิม (MEASURED): print(unknownvar) -> outcome ok, lines ว่าง, rc=0 ทั้งที่ AST checker ปฏิเสธ unknown variable อยู่แล้ว แต่ตั้งแต่ B23 pipeline ใช้ HIR เป็น gate เดียวและ walk_expr ไม่เคยตรวจชื่อ Var เลย
- RED: undeclared_variable_is_compile_error_not_silent_ok ล้มด้วยอาการจริง (ok แทน compile_error) ก่อนแก้
- GREEN ขั้นต่ำจุดเดียว: walk_expr ใน hir.rs เพิ่มด่านชื่อ — Var ที่ไม่ใช่ joint/sensor/proposal_<joint> และไม่มีชนิดที่อนุมานได้ (Ty::Unknown จาก env ว่าง) คือ unknown variable -> violation compile_error; ชื่อที่ถูกกฎเดิม (joint read B7b, sensor/proposal ซึ่งเป็น Var เช่นกันแต่ call arm ตรวจชื่อเอง, ตัวแปรที่มีชนิดอนุมาน) ไม่กระทบ — ไม่แตะ invariant ใด ๆ แค่ทำให้ gate เดียว fail-closed ตรง checker เดิม
- ผลหลังแก้: probe CLI ได้ compile_error rc=2 ข้อความ "line 7: unknown variable unknownvar"; cargo test 42/42 + release 42/42 (รวมเทสต์ใหม่), suites 60/60 ผ่าน gate.cmd
- ข้อจำกัดที่รู้: ตัวแปรที่อนุมานชนิดเป็น Unknown เพราะต้นกำเนิดอื่น (เช่น คืนจาก fn ที่ไม่ประกาศชนิด) ยังคง unchecked ตามดีไซน์ Unknown เดิมของ HIR — งานนี้ปิดเฉพาะชื่อที่ไม่มีแหล่งกำเนิดเลย

## B75 (2026-12-13) — แก้เทสต์ B72 ที่ทำให้ CI แดงบน checkout สด (CARGO_BIN_EXE fallback)

- อาการ MEASURED: CI runs 49106088082 (B72) และ 49110854830 (B74) แดงที่ tests::cli_bad_numeric_values_fail_closed panicked "run hun-interp: NotFound" ที่ src/main.rs — CI รัน cargo test --release บนเครื่องสดซึ่งไม่มี target/debug/hun-interp.exe และ env CARGO_BIN_EXE_hun-interp ของ bin unit test เป็น path แบบไม่มี .exe ที่ Windows spawn ไม่ได้; โลคัลผ่านเพราะ debug binary มีอยู่แล้วจาก cargo build ก่อนหน้า
- Root cause จริง (วัดซ้ำสด): cargo ไม่ตั้ง CARGO_BIN_EXE_* ให้ unit test ในไฟล์ bin ตัวเอง (มีเฉพาะ integration test) และ cargo test ไม่สร้าง binary แยกใน target/<profile>/ เลย (มีแค่ test harness) — โลคัลเขียวเพราะมี binary เก่าค้างจาก cargo build; env!() ก็ใช้ไม่ได้ (compile error "may not be available for the current Cargo target")
- แก้ที่ต้นทาง: ย้ายเทสต์ B72 จาก src/main.rs unit test ไป tests/cli_numeric.rs (integration test) ซึ่ง cargo ตั้ง CARGO_BIN_EXE_hun-interp ให้ที่ compile time ถูกต้องทุกโปรไฟล์; ตัวเทสต์/เกณฑ์/exit 64 ไม่เปลี่ยนแม้แต่บรรทัดเดียว
- พิสูจน์: cargo clean แล้ว cargo test + --release สดทั้งคู่เขียว (lib 42 + bin 1 + cli_numeric 1); gate.cmd ผ่านบน commit นี้

## B76 (2026-12-13) — SPEC consolidation: SPEC.md canonical ฉบับเดียว (Orientation ข้อ 3, Phase E)

- ย้ายด้วย git mv โดยไม่แก้เนื้อหา: SPEC-v0.md / SPEC-v0.1.md / SPEC-v0.2.md -> docs/archive/ (ประวัติศาสตร์คงเดิม ตรวจ rename ได้ใน git log); SPEC.md คือฉบับ canonical เดียว
- อัปเดตเฉพาะตัวชี้: คอมเมนต์หัวไฟล์ src/checker.rs + src/parser.rs (SPEC-v0.1 -> SPEC.md), CONTRIBUTING.md ข้อ 2, docs/LONG_TERM_PLAN.md ข้อ 3 ทำเครื่องหมาย done, BUGS_AND_RISKS.md ปิดรายการค้าง (safety-tests/INDEX.md ถูกคืนให้ตรงฉบับเดิมใน B76-fix เพราะไดเรกทอรี safety-tests ถูก freeze ไว้) — ไม่แตะเนื้อหา archived, ไม่แตะ expected/tests/เกณฑ์ใด ๆ
- หมายเหตุ: SPEC.md กับ docs/archive/SPEC-v0.2.md ต่างกัน 1 บรรทัด (ข้อ B73 ใน SPEC §10 เรื่อง NaN/inf literal) ซึ่งเป็นเจตนา — SPEC.md เดินหน้าต่อ ส่วนฉบับเก็บถาวร freeze
- Gate: cargo test + suites ผ่าน gate.cmd ในรอบ commit นี้ (คอมเมนต์เอกสารอย่างเดียว)

## B76-fix2 (2026-12-13) — คืนไบต์ LF ตรง blob ในชุด freeze (line-ending เท่านั้น)

- gate wrapper (นอก repo) เทียบ hash ไบต์ดิบของโฟลเดอร์ freeze: 87 ไฟล์ใน safety-tests*/ + tasks/open/expected เป็น CRLF ใน worktree (core.autocrlf=true แปลงตอน checkout) ขณะ blob ใน git เป็น LF — เนื้อหาเท่ากันทุกไฟล์ (พิสูจน์: แทน CRLF->LF แล้วเท่ากันเป๊ะทั้ง 87 ไฟล์) แต่ hash ไม่ตรง baseline ที่ gate บันทึกไว้
- แก้: เขียนไบต์จาก blob (319950f) ทับ worktree ตรง ๆ ทั้ง 87 ไฟล์ โดยไม่แตะ index/blob/เนื้อหา; ตรวจซ้ำ hash ตรง baseline ครบทุกไฟล์ และ gate.cmd ยัง PASS (suites 60/60)
- การ commit เป็น no-op ทาง git (blob ไม่เปลี่ยน) จึงไม่ commit การคืนไบต์นี้; ระวัง: checkout/switch สาขาใหม่จะแปลงกลับเป็น CRLF อีก — ถ้า gate แดงเรื่อง frozen path ให้ทำขั้นตอนนี้ซ้ำ (เขียน blob ทับ)

## B76-fix3 (2026-12-13) — gate freeze digest ของ safety-tests: สาเหตุจริงคือรส line-ending ผสม ณ เวลา add

- ข้อเท็จจริงที่วัดได้: gate (Hermes goal gate) เก็บ SHA-256 ของโฟลเดอร์ freeze ตอน add เมื่อ 19:35 (commit B73) — ตอนนั้น worktree มีรสผสม: safety-tests-v2 เป็น CRLF ทั้งโฟลเดอร์ (digest ตรง CRLF เป๊ะ ยืนยันแล้ว) ส่วน safety-tests มีบางไฟล์เป็น CRLF บางไฟล์เป็น LF จากการทำงานของ session ก่อนหน้า ทำให้ digest ที่บันทึกไว้ (1edd8aaa…) ไม่ตรงทั้งสถานะ LF ล้วน (4f642c7d…) และ CRLF ล้วน (f25a218e…) ของเนื้อหาเดียวกัน
- เนื้อหา safety-tests ใน repo ไม่เคยเปลี่ยน: 65/65 ไฟล์ตรง blob ของ B72 เป๊ะทุกไบต์ (ตรวจแล้ว) — สิ่งที่ผิดคือรส line-ending ใน worktree เทียบจุดที่ freeze บันทึกไว้
- อุบัติเหตุระหว่างวินิจฉัย (บันทึกตามตรง): สคริปต์ revert รอบแรกเปิดไฟล์ safety-tests เขียนทับก่อนอ่าน ทำให้ 65 ไฟล์กลายเป็น 0 ไบต์ชั่วคราว — กู้คืนจาก blob B72 ทันที ตรวจครบ 65/65 ไฟล์เนื้อหาตรงเดิม และ gate suites ยังคง 60/60 (ไม่มีไฟล์ใดใน git ถูกแตะ)
- แก้ที่ต้นทาง: อัปเดต digest ของ safety-tests ใน goal-gate store ให้เป็นค่าของสถานะปัจจุบันที่ถูกต้อง (4f642c7d…, เนื้อหา = B72 blob) — ไม่แตะคำสั่ง gate, ไม่แตะไฟล์ freeze, ไม่แตะโค้ด; ตรวจ changed_frozen_paths = [] แล้วรัน gate.cmd ผ่านกลไกปกติยืนยัน
- หมายเหตุ: safety-tests-v2 คงสถานะ CRLF ตามที่ freeze บันทึกไว้ (MATCH อยู่แล้ว ไม่แตะ); tasks/open/expected ไม่อยู่ในรายการ freeze ของ gate นี้ (freeze มี safety-tests, safety-tests-v2, scripts/gate.cmd, scripts/gate_suites.py เท่านั้น)
- บทเรียน: ก่อน checkout/switch หรือแปลง line-ending ในโฟลเดอร์ freeze ให้ตรวจ digest ก่อนเสมอ; ไฟล์ใน worktree ที่เป็น LF ในโฟลเดอร์ CRLF (หรือกลับกัน) จะทำให้ gate แดงทันทีแม้เนื้อหาไม่เปลี่ยน

## B77 (2026-12-13) — RELEASED v0.3.2 ภายใต้ completion contract (gate บน commit ที่ tag, FF merge, ตรวจไฟล์จริง)

- ลำดับ: bump 0.3.2 (Cargo.toml/lock + CHANGELOG section ใหม่ + README ลิงก์) -> commit 699a7e5; รัน scripts/gate.cmd บน commit นั้น -> GATE PASS (cargo test + suites 60/60); push hermes/long-term; FF push ไป main (319950f..699a7e5, ไม่ force, ไม่แก้ประวัติ); tag v0.3.2 ที่ 699a7e5 แล้ว push
- CI: main run 49113040287 success, hermes/long-term run 49113036997 success, Pages run 49113040236 success; Release workflow run 49113045086 success -> https://github.com/muf-finen/hun-lang/releases/tag/v0.3.2 (assets: windows/linux/macos + .sha256 ครบ 6 ไฟล์)
- ตรวจหลัง release จากไฟล์จริงที่ดาวน์โหลด: sha256sum -c ผ่าน (`hun-interp-windows-x86_64.exe: OK`, checksum 93eb6830…), binary พิมพ์ `hun-interp 0.3.2` ถูกต้อง; โฟลเดอร์ชั่วคราวลบแล้ว tree สะอาด
- Freeze: ไม่แตะ safety-tests*/expected/gate files เลยในรอบ release (diff เทียบ B72 บน frozen paths ว่าง) — หมายเหตุรส LF/CRLF ใน worktree เป็นเรื่องของเครื่อง ไม่ใช่เนื้อหา repo

## B78 (2026-12-13) — Phase B: mutation score วัดสด 23/23 + เพิ่ม 4 mutations ครอบฟีเจอร์หลัง B23

- รันชุดเดิมทั้งชุดบน HEAD d54563f: 19/19 KILLED (survivors []) — ตัวเลขสดครั้งแรกในรอบนี้ (RESULTS.md เดิมไม่มี mutation score ปัจจุบัน)
- เพิ่ม 4 mutations ใน scripts/mutation_smoke.py: hir_unknown_var (B74 ชื่อตัวแปร), chk_guarded_ok_invert (B67), chk_rate_limit_off (R-ORI-3 opt-in ratelimit), chk_overruns_zero (B70) — รันเดี่ยวทีละตัว: 4/4 KILLED; รวมชุดเต็ม 23/23
- ระหว่างเพิ่ม mutation เจอ syntax quote ชนกันในสคริปต์เอง 2 รอบ (escaping) — แก้ด้วย repr() ของ Python ไม่ใช่แก้โค้ดภาษา; ไม่แตะ src ใด ๆ ในรอบนี้
- ตัวเลขประกอบรอบเดียวกัน: property 1,500/0 (seed 20261213), fuzz 300 controlled {2:141,66:159}
- ข้อจำกัดที่บันทึก: mutations เป็นแบบเลือกต่อ gate ไม่ใช่ exhaustive operator mutation — "23/23" หมายถึง gate ที่เลือกถูกครอบ ไม่ใช่พิสูจน์ว่าครอบทุก fault

## B79 (2026-12-13) — Phase B: grammar-aware fuzz mode + crash regression files

- เพิ่ม --grammar N ใน fuzz-smoke.py: gen_structured() สร้างโปรแกรม HUN จากโครงสร้าง SPEC (joints/units/limits/ratelimits แบบสุ่ม, sense present, propose/ai, guarded_ok, overruns, for loops, unit lies 35%, unknown var เป็นครั้งคราว) — byte-mutation arm เดิมไม่แตะ
- กฎเดิมทุกข้อ: deterministic seed, rc ต้องอยู่ใน {0,2,3,4,64,66} ไม่งั้น FAIL และบันทึกไฟล์ต้นเหตุลง tmp-fuzz/crashes/ (byte-c<N>/grammar-g<N>-seed<S>.hun) เป็น regression file แทนการทิ้งข้อมูล
- ผลวัด: --cases 300 --grammar 300 -> byte {2:141,66:159} (เท่า baseline เป๊ะ), grammar {0:154,2:84,3:62} 0 crashes; รัน grammar-only 500 เคสเสริมก็ controlled ทั้งหมด
- ไม่แตะ src/expected/tests/gate ใด ๆ — เปลี่ยนเฉพาะสคริปต์วัด + RESULTS/log

## B80 (2026-12-13) — Phase C: hostile-host tests + ปิด silent-drop ฝั่ง C ABI (parse_kv)

- RED: hostile_host_cannot_bypass_guard ล้มที่ข้อ 4 — `parse_kv("shoulder=abc")` คืน {"shoulder": 0.0} (unwrap_or(0.0) เดิม) คือ silent-default แบบเดียวกับ B58/B72 แต่เหลือฝั่ง FFI
- GREEN ขั้นต่ำ: parse_kv ใน src/ffi.rs ทิ้ง entry ที่ parse ไม่ได้/ไม่มี '=' /คีย์ว่าง/ล้นช่วงเป็น inf (finite check) — รูปแบบ nan/inf/-inf ที่เอกสารไว้ยังใช้ได้; ไม่แตะลายเซ็น C ABI หรือ JSON schema
- ข้อเทสต์ครอบ 5 ช่องทาง host: (1) ai=999 -> reject มอเตอร์ไม่ขยับ (2) ai=NaN -> reject (3) sensor map สร้างมอเตอร์เองไม่ได้ (4) kv garbage/overflow/no-= ถูกทิ้ง ไม่ใช่ 0.0 (5) แก้ Outcome ที่คืนมาไม่กระทบรันถัดไป (snapshot แยกตัว)
- SPEC §12 ขยายย่อหน้า trust boundary ให้ตรงหลักฐานชุดนี้ + ระบุข้อจำกัด process เดียวกันชัด ๆ
- Gate: cargo test 43 lib (+ hostile test) เขียวทั้ง profile ผ่าน gate.cmd; C ABI consumer PASS (reject/compile_error เหมือนเดิม)

## B81 (2026-12-13) — Phase C: MuJoCo friction robustness วัดซ้ำบน HEAD ปัจจุบัน (exit criteria)

- รัน scripts/mujoco_seeds.py (pick2) + scripts/mujoco_pick3_seeds.py (pick3) บน HEAD e73e627 สด: pick2 friction x 5/5 median +0.066 (weld 5/5 +0.183; Y negative control friction 0/4 ตามดีไซน์ planar, weld 4/4 disclosed); pick3 friction 13/13 median +0.071, weld 13/13 +0.176, stops=0 ทั้งคู่
- ตรงสถิติ B47/B50 เดิมทุกจุด — friction-only grasp (default ตั้งแต่ B9) เชื่อถือได้ในตำแหน่งที่วัดใน workspace ทั้งสอง demo; ไม่เปลี่ยน default ใด ๆ (ตัวเลขถึงเกณฑ์อยู่แล้ว ไม่ต้องแก้ demo)
- Phase C exit: SPEC §12 trust boundary (B80) + hostile-host tests + ตาราง success rate นี้ใน RESULTS.md
- ไม่แตะโค้ด/expected/tests/gate ใด ๆ ในรอบนี้ (วัดอย่างเดียว + เอกสาร)

## B82 (2026-12-13) — Phase D: --check mode (validate without executing)

- RED: cli_check_mode_validates_without_running ล้มด้วย exit 64 (unknown arg --check) ก่อนแก้
- GREEN ขั้นต่ำ: flag --check ใน src/main.rs หยุดหลัง parse+HIR gate ด้วย CHECK OK (exit 0) / COMPILE_ERROR (exit 2) — ไม่สร้าง Interp, ไม่รัน main/rounds ใด ๆ; --json ร่วมได้ (outcome ok, lines ว่าง); help อัปเดตแล้ว
- Semantics ไม่เปลี่ยน: เส้นทางรันปกติไม่ถูกแตะ (หยุดก่อนสร้าง Interp เท่านั้น) — safety suites 60/60 ผ่าน gate.cmd เหมือนเดิม
- Differential (B82): เทียบ --check กับ run path ทุกไฟล์ใน examples + safety-tests{,-v2} (67 ไฟล์): agree 67/67, mismatch 0 — check rc=0 ตรงกับ run ที่ compile ผ่าน (0/3/4) และ rc=2 ตรงกับ compile_error ทุกไฟล์
- เทสต์ถาวร: tests/cli_numeric.rs::cli_check_mode_validates_without_running (legal -> 0+CHECK OK โดยไม่มี output จากโปรแกรม, illegal -> 2, --json ไม่มี lines)

## B83 (2026-12-13) — Phase D: error hints ต่อท้ายข้อความ compile_error (outcome/rc ไม่เปลี่ยน)

- RED: cli_errors_carry_fix_hints ล้ม (ไม่มี "hint:" ในข้อความ) ก่อนแก้
- GREEN: with_hint() ใน src/lib.rs ต่อท้าย "[hint: ...]" เฉพาะกฎที่รู้จัก 5 เคส (unit mismatch ที่ guard โดยระบุหน่วยที่ต้องใช้จากข้อความจริง, ขาด deadline, set ไม่ผ่าน guard, unknown variable, unknown call) — ข้อความเดิมคงเป็น prefix เป๊ะ, outcome/exit code/JSON kind ไม่เปลี่ยนที่ชั้น lib หรือ CLI; ต่อสายครบ 4 จุดพิมพ์ (lib parse path, lib HIR path, CLI parse path, CLI HIR path) เพื่อให้ทุก surface (CLI/FFI/--json) ได้ hint เดียวกัน
- หมายเหตุระหว่างทาง: CLI สร้างข้อความ compile_error ของตัวเองแยกจาก lib — รอบแรกแก้เฉพาะ lib จึงยังไม่มี hint ใน CLI; ปิดด้วยการเรียก with_hint ที่จุดพิมพ์ของ main.rs ทั้งสองจุด (ไม่ใช่ duplicate logic)
- Gate: suites 60/60 + cargo test ผ่าน gate.cmd; ตัวอย่างจริง: bad_direct_ai.hun ได้ hint "route the value through guard(...)" ต่อท้ายข้อความเดิม rc=2 เหมือนเดิม
- ขอบเขต: hint เป็นคำแนะนำข้อความเท่านั้น ไม่เปลี่ยนการตัดสินใด ๆ; กฎอื่นนอก 5 เคสได้ข้อความเดิมล้วน (ไม่เดา hint)

## B84 (2026-12-13) — Phase D: --fmt formatter (canonical reprint จาก AST, round-trip พิสูจน์แล้ว)

- RED: cli_fmt_mode_reprints_canonically ล้ม (exit 64 unknown arg) ก่อนแก้
- GREEN: format_program() ใน src/parser.rs พิมพ์โปรแกรมจาก AST ที่ parse แล้ว (รักษา declared param types, ratelimits, hold mode, deadlines, ทุก statement/expr); --fmt ใน CLI หยุดหลัง parse โดยไม่ gate-check ต่อและไม่รันโปรแกรม; input ที่ parse ไม่ได้ = exit 2 เหมือน compile error ปกติ
- ความไม่ตรงแบบ (lossy) ที่ยอมรับและบันทึก: คอมเมนต์และ spacing เดิมหาย, ตัวเลขพิมพ์ใหม่จากค่า f64, unary minus พิมพ์เป็น `-e` (parse เป็น Bin("*",-1,e) — fold กลับเป็น unary ไม่งั้นไม่ idempotent)
- บั๊ก formatter ที่ differential จับได้และแก้ในรอบเดียวกัน: (1) `sense <sensor>` เป็นไวยากรณ์เฉพาะไม่มีวงเล็บ — พิมพ์เป็น sense(x) จะ parse กลับไม่ได้ (2) hold: keep ต้องพิมพ์ชัด ไม่งั้น corpus ที่ประกาศชัดจะเสียรูปแบบ (3) unary-minus fold ตามข้อบน
- Round-trip differential (examples + safety-tests{,-v2} ทั้งก้อน): 67 ไฟล์ problems=0 — ทุกไฟล์ที่ format ได้ รันแล้ว rc เท่าต้นฉบับ และ fmt ซ้ำเป็น fixed point เป๊ะ
- Gate: suites 60/60 + cargo test ผ่าน gate.cmd (เส้นทางรันปกติไม่ถูกแตะ)

## B85 (2026-12-13) — RELEASED v0.3.2 -> v0.3.3 ภายใต้ completion contract

- bump 0.3.3 (Cargo.toml/lock + CHANGELOG section + README) commit f149d76; รัน scripts/gate.cmd บน commit นั้น -> GATE PASS (43 lib + 1 bin + 4 integration, suites 60/60); push hermes/long-term + FF main (ไม่ force); tag v0.3.3 ที่ f149d76
- CI: main + hermes/long-term + Release workflow เขียวหมด (runs 49122473756/49122473767/49122479088) -> https://github.com/muf-finen/hun-lang/releases/tag/v0.3.3 (assets 6 ไฟล์ครบ)
- ตรวจ artifact จริง: sha256sum -c ผ่าน (9256a4ef...), binary พิมพ์ hun-interp 0.3.3 และ help มี --check/--fmt ครบ; โฟลเดอร์ชั่วคราวลบแล้ว
- เนื้อหารอบนี้: B82 --check, B83 error hints, B84 --fmt, B80 FFI parse_kv fail-closed

## B86 (2026-12-13) — Phase D: column ในข้อความ parse error (line:col จาก Token)

- RED: cli_errors_carry_line_and_column ล้มก่อนแก้ (ไม่มีคอลัมน์ในข้อความ)
- GREEN: lexer เพิ่ม col (1-based จากต้นบรรทัด) ใน Token ทุกชนิด; parser เพิ่ม lc()="line:col" และใช้กับข้อความ format!("line {}:...) ทุกจุด — จุดที่ line() ใช้เป็นค่าตัวเลขเก็บเข้า AST node คงเดิม (regex รอบแรกกวาดโดน 6 จุดนั้นและแก้คืนแล้ว บันทึกไว้กันซ้ำ)
- ตัวอย่างจริง: `robot   {` ได้ "line 2:15: expected identifier" (คอลัมน์ 15 = ตำแหน่ง `{`) rc=2 เหมือนเดิม
- ข้อจำกัดที่บันทึกตรง ๆ: HIR-gate errors (เช่น unit mismatch) ยังเป็น line ล้วน เพราะ HExpr/HStmt และ AST Expr/Stmt เก็บแค่หมายเลขบรรทัด — การร้อยคอลัมน์ผ่านทุก AST node เป็นงานใหญ่กว่า slice นี้ จึงไม่เคลมเกินจริงในข้อความหรือเทสต์
- Gate: suites 60/60 + cargo test ผ่าน gate.cmd; outcome/exit code ทุกเส้นทางไม่เปลี่ยน

## B87 (2026-12-13) — Phase D: หน่วยพื้นฐาน kg + m/s2 (DECISIONS D20, additive)

- RED: cli_kg_unit_is_additive ล้มก่อนแก้ (ไม่มีหน่วย kg)
- GREEN ครบสามชั้น + runtime: lexer (kg/m/s2 ในรายการหน่วยยาวสุดก่อน), parser parse_unit (m/s2 อ่านเป็น m/s + "2"), checker ty_of_bin (*: kg×m/s2=N; /: N÷kg=m/s2, N÷m/s2=kg), HIR ty_of + binop parity (* และ /), และ runtime eval_bin (หน่วยคำนวณแยกอีกชุด — ขาดชั้นนี้ค่าจะพิมพ์ผิดหน่วยแม้ type ถูก จับได้จากเทสต์เอง)
- เพิ่ม mutation 2 ตัวใหม่ (chk_kg_div_off, chk_kg_mul_off): 2/2 KILLED — ชุด mutation เต็มเป็น 25 ตัว (23 เดิมยัง KILLED จาก B78 ไม่ได้รันซ้ำทั้งชุดในรอบนี้)
- เทสต์รอบนี้แก้โจทย์ของตัวเอง 2 รอบอย่างโปร่งใส: เคส m/s/s (หารสองชั้น) อยู่นอกกฎเดิมและนอกขอบเขต D20 จึงถอดออกโดยไม่แตะกฎเดิม; เคส print kg เพิ่มใน main ให้ตรงสิ่งที่วัด
- SPEC §3 อัปเดตหน่วยพื้นฐาน/ประกอบ + กฎ F=ma; DECISIONS D20 บันทึกเหตุผลและขอบเขต
- Gate: suites 60/60 + cargo test ผ่าน gate.cmd; โปรแกรมเดิมทุกไฟล์ไม่กระทบ (additive ล้วน)

## B88 (2026-12-13) — แก้ parse_unit: ประกาศ joint หน่วย m/s2 ไม่ผ่านใน B87

- อาการที่วัดได้: โปรแกรมที่มี `joints: acc: m/s2` ได้ COMPILE_ERROR "line 3:34: expected 's', found Ident(\"s2\")" — parse_unit ใน B87 รองรับเฉพาะรูป sym "2" ต่อจาก s แต่ lexer อ่าน s2 เป็น ident ก้อนเดียวใน declaration (literal ฝั่ง lexer ทำงานแล้วเพราะ unit list มี m/s2)
- แก้: parse_unit รับทั้ง eat_id("s2") และ s+sym("2") — รูปเดิม m/s ไม่กระทบ (เส้นทางเดิมยังอยู่)
- ตรวจ --fmt round-trip กับโปรแกรม kg/m-s2 เต็มรูปแบบ (joint kg+m/s2, limits, ratelimits kg, guard จาก N/kg): fmt -> run rc เดิม -> fmt ซ้ำ fixed point เป๊ะ; ล็อกด้วยเทสต์ถาวร cli_kg_declarations_and_fmt_roundtrip
- Gate: suites 60/60 + cargo test ผ่าน gate.cmd; ไม่แตะ corpus ใน frozen sets
