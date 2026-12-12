# ARCHITECTURE_REVIEW — HUN (2026-12-12)

## โครงสร้างปัจจุบัน (1906 บรรทัด, std only)
- `lexer.rs` (111) — token + หน่วย suffix, บรรทัดสำหรับ error
- `parser.rs` (454) — AST ตรงจาก SPEC v0.2 (robot/joints/sensors/limits/hold/reflex/think/main/fn)
- `checker.rs` (838) — type/unit checker + interpreter รวมไฟล์เดียว (Ty/Val/Guard/HOLD)
- `lib.rs` (158) — API `run_source/run_file -> Outcome` (ใช้ร่วม CLI+test)
- `main.rs` (189) — CLI: ข้อความ/`--json`/`--help`/`--version`, exit codes 0/2/3/4/64/66
- `ffi.rs` (156) — C ABI cdylib: `hun_run_json/hun_free_string/hun_exit_code_for_outcome`

## จุดแข็งที่วัดแล้ว
- สัญญา JSON v1 ตรงกันสามทาง: CLI `--json`, Rust `Outcome`, C ABI — ทดสอบด้วย consumer จริงทั้งสาม
- Safety suites สองชุดอิสระ (dangerous 20+20 ปฏิเสธ, safe 10+10 ผ่าน) + friction demo ใน CI

## ช่องว่างเชิงสถาปัตยกรรม (ไม่ใช่บั๊กที่ยืนยันแล้ว)
- ไม่มี Typed HIR แยกจาก AST — checker ทำงานบน AST ตรงและ interpreter แชร์ไฟล์เดียวกัน (838 บรรทัด)
- ไม่มี Effect/Capability system — การห้าม `ai` ใน reflex/main และ `sense` นอก reflex
  เป็นการเช็กเชิงบริบท (Mode) ไม่ใช่ชนิด effect
- ไม่มี Resource Budget (fuel/depth/call-stack) — เห็นจาก C1/C2 ใน TECHNICAL_AUDIT.md
- ไม่มี Codegen — interpreter เป็นตัวรันอย่างเดียว (ตาม SPEC §12 ตั้งใจไว้)
- ไม่มีงบเวลาเชิง determinism: overrun วัดด้วยเวลาจริงบน Windows (ไม่ใช่ hard-RT, บันทึกใน SPEC)

## ทิศทาง (ดู DEVELOPMENT_ROADMAP.md)
แยก HIR + budget ก่อนขยายฟีเจอร์; ห้ามทำ Typed HIR แบบตกแต่งโดยไม่มี regression จาก C1/C2
