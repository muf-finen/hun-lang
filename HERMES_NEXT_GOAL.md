# HERMES_NEXT_GOAL — จุดเริ่มต้นงานถัดไป (อัปเดตล่าสุด 2026-12-13)

## งานปัจจุบัน
1. ปิดงานค้างจากคำสั่งล่าสุดให้ครบลำดับ: Orientation ใน `docs/LONG_TERM_PLAN.md` — orientation a–f เสร็จแล้ว (BUGS_AND_RISKS) เหลือ consolidating SPEC เป็นฉบับเดียว (Phase E) ซึ่งกระทบ v0 โปรแกรม ห้ามทำโดยไม่มี DECISIONS + อนุมัติเจ้าของ
2. **Blocker รอเจ้าของตัดสิน (R-ORI-1 ครึ่งหลัง):** think overrun — จะ trap+HOLD หลัง streak กี่รอบ หรือคงนับอย่างเดียวตาม SPEC §9 ปัจจุบัน? SPEC ไม่ระบุ trap สำหรับ think ไว้ ห้ามแก้โค้ดหรือ SPEC เองจนกว่าจะได้คำตัดสิน (ดู BUGS_AND_RISKS หัวข้อ b/R-ORI-1)
3. Red-team แยกอิสระตาม `docs/agents/ROLES.md` (ไม่เห็น `src/`/safety tests เดิม) ก่อนเคลมเฟสใดเสร็จ — ชุดสดถัดไปควรเน้น alias-through-fn-return ของ proposal provenance และ think AST-vs-HIR หลัง B23

## สถานะล่าสุด (MEASURED)
- **อัปเดต 2026-12-13 รอบซิงก์เอกสาร (HEAD `cf8f440` B41):** `cargo test` + `--release` 35/35 (ไม่มี `RUST_MIN_STACK`), danger v1+v2 40/40, safe 20/20+stack3 7/7, guard-probes 16/16, fuzz 300 controlled `{2:141,66:159}`, property 1,500 เคส 0 failures (I1–I10), C ABI OK, demo pick2 PASS +0.066m — รายละเอียดแยกชุดใน SESSION_HANDOFF/ROADMAP (เลิกอ้าง "66/66" รวมโดยไม่แยก)
- HIR เป็น gate เดียวตั้งแต่ B23 (D15) — B9–B22 (type env/binop/call/builtins/bind-Missing/assign-type + mutation + no-AST experiment) ปิดแล้วในประวัติ ไม่ใช่ pending ตามข้อความเก่า
- Stack-safety ปิดแล้ว (D14): `cargo test` 12/12 และ `--release` 12/12 โดยไม่มี `RUST_MIN_STACK`;
  ตารางโปรบอยู่ใน RESULTS.md หัวข้อ "Stack-safety probe (2026-12-13)"
- M3/2c-B8 ปิดแล้ว (commit นี้): `cargo test` + `--release` 20/20 (ไม่มี `RUST_MIN_STACK`),
  safety suites v1+v2 60/60, stack3 28/28, fuzz 300 controlled — ดู DEVELOPMENT_LOG หัว B8
- บรรทัด FIXED ใน `AGENTS.md` ยังไม่ได้เติม (approval gate timeout) — เจ้าของอนุมัติเองเมื่อพร้อม

## Previous goals

อ่านไฟล์นี้ก่อนเริ่มทุก session แล้วทำตามลำดับ:

1. อ่าน `TECHNICAL_AUDIT.md`, `BUGS_AND_RISKS.md`, `KNOWN_ISSUES.md`, `TODO.md`
2. งานสำคัญลำดับถัดไป: **M1 — แก้ C-HUN-01 และ C-HUN-02**
   (call-depth limit + parser depth limit พร้อม regression tests)
3. หลังแก้ทุกครั้ง: `cargo build --release` + `cargo test` +
   safety suites + friction demo ต้องเขียวเหมือนเดิม
4. บันทึกผลใน `DEVELOPMENT_LOG.md` และอัปเดต `KNOWN_ISSUES.md`/`TODO.md`

## ข้อห้ามสำหรับ session ถัดไป
- ห้ามแก้ expected/guard เพื่อให้ PoC ผ่าน
- ห้ามเคลมข้อค้นพบ C/H ที่ไม่มี PoC รันจริงรองรับ
- ห้าม push/publish เกิน repo เดิมโดยไม่ได้รับอนุญาต • ห้ามแตะ hardware จริง
