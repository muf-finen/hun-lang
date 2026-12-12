# HERMES_NEXT_GOAL — จุดเริ่มต้นงานถัดไป (2026-12-12)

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
