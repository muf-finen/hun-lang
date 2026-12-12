# TECHNICAL_AUDIT — HUN (สร้างจากหลักฐานจริง 2026-12-12, Milestone 0)

> หมายเหตุแหล่งที่มา: เอกสาร audit ชุดเดิมที่โจทย์อ้างถึง (TECHNICAL_AUDIT /
> SECURITY_AND_SAFETY_AUDIT / ARCHITECTURE_REVIEW / BUGS_AND_RISKS /
> DEVELOPMENT_ROADMAP) **ไม่มีอยู่ใน repo** ณ วันตรวจ (ตรวจด้วย `ls *.md` +
> `git log`) — ไฟล์ทั้งหมดในโฟลเดอร์นี้จึงสร้างใหม่จากโค้ดและผลรันจริง
> ไม่มีการอ้างข้อค้นพบ C1-C3/H1-H6 จากเอกสารที่ไม่มีอยู่

## สถานะที่ตรวจจริง
- `cargo build --release` ผ่าน (warnings เดิม 13 ตัว ไม่ใช่ error)
- `cargo test --release` ผ่าน (1 test ใน lib)
- ขนาดโค้ด: checker 838, parser 454, main 189, lib 158, ffi 156, lexer 111 บรรทัด (รวม 1906)
- Dependencies: ไม่มีเลย (std only) — ไม่มี supply-chain surface เพิ่มเติม

## ข้อค้นพบที่ยืนยันแล้ว (PoC รันจริง, ดู tmp-audit/poc.py)

### C1 [CONFIRMED, Critical] Stack overflow ผ่าน recursion ของผู้ใช้
`fn f(x) { return f(x) }` เรียกจาก main → โปรเซสตายด้วย stack overflow
(rc=3221225725 = 0xC00000FD, stderr `thread 'main' has overflowed its stack`)
ไม่มี call-depth limit และไม่มี fuel/budget ใน interpreter

### C2 [CONFIRMED, Critical] Stack overflow ผ่านนิพจน์ซ้อนลึก
นิพจน์วงเล็บซ้อน 2000 ชั้น → ตายแบบเดียวกัน (parser recursion ไม่มี depth limit)

### ไม่ใช่ช่องโหว่ (ยืนยันว่าป้องกันอยู่แล้ว)
- inf เข้า guard → REJECT (rc=3) ถูกต้อง
- NaN จากการหาร → ถูกจับที่ชนิด/หน่วยก่อนถึงมอเตอร์
- FFI (`hun_run_json`) ทน null source, UTF-8 ไม่ถูกต้อง, rounds ติดลบ → คืน JSON compile_error/ok ไม่ crash (แตะผ่าน ctypes จริง)

## ข้อสันนิษฐานที่ยังไม่ยืนยัน (Hypotheses — ห้ามเคลมว่าเจอแล้ว)
- H1: loop ขนาดใหญ่ (`0..<2000000000`) กิน CPU นาน — PoC ปัจจุบันจบเร็วเพราะ
  i32 overflow trap ก่อน แยก "loop ไม่สิ้นสุดโดยไม่มี overflow" ยังไม่ได้ทดสอบ
- H2: การจัดสรรหน่วยความจำไม่จำกัดผ่าน `let`/สตริงยาว — ยังไม่มี PoC
- H3: `unwrap()` ใน checker (บรรทัด 306/598/606) พังได้จากอินพุตเฉพาะ — ยังหาอินพุตไม่เจอ
- H4: deadline/overrun บน Windows ไม่ใช่ hard-RT — บันทึกไว้ใน SPEC แล้ว ไม่ใช่บั๊กใหม่
- H5: ไม่มี Typed HIR/Effect/Capability system — เป็นช่องว่างเชิงสถาปัตยกรรม ไม่ใช่ช่องโหว่ที่พิสูจน์แล้ว
- H6: ไม่มี ROS2/HAL จริง — เป็นขอบเขตงานที่ยังไม่ทำ ไม่ใช่บั๊ก

## การจัดระดับใหม่ (จากหลักฐาน ไม่ใช่จากชื่อเดิม)
- Critical ที่ยืนยัน: C1, C2 (ทั้งคู่ = crash จากอินพุตไฟล์เดียว, แก้ได้ด้วย depth/fuel limit)
- อื่น ๆ: เป็น hypothesis/งานสถาปัตยกรรม — ดู DEVELOPMENT_ROADMAP.md
