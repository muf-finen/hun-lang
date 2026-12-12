# HERMES_NEXT_GOAL — จุดเริ่มต้นงานถัดไป (อัปเดตล่าสุด 2026-12-13)

## งานปัจจุบัน
1. ปิดงานค้างจากคำสั่งล่าสุดให้ครบลำดับ: Orientation ใน `docs/LONG_TERM_PLAN.md`
   (ตรวจข้อ a–f เทียบ SPEC/โค้ดจริง เขียนลง `BUGS_AND_RISKS.md` ก่อนแก้โค้ดเพิ่ม)
2. งานโค้ดถัดไปตาม roadmap: ขยาย HIR ครอบ type/unit ของนิพจน์ (ทำแล้วถึง M3/2c-B8:
   present()/unwrap_untrusted narrowing ที่ set-site รวม alias sequential ใน block) เหลือ B9:
   type environment เต็มใน HIR สำหรับ binop/call/guard typing — `Unknown` จาก user-fn
   param/return ยัง fail-open แคบ ๆ ที่ AST checker คุมอยู่ —
   ก่อนถอด AST checker — เริ่มด้วย failing test + differential เสมอ ห้ามแก้ expected/tests
3. Red-team แยกอิสระตาม `docs/agents/ROLES.md` (ไม่เห็น `src/`/safety tests เดิม) ก่อนเคลมเฟสใดเสร็จ

## สถานะล่าสุด (MEASURED)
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
