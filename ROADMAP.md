# ROADMAP — HUN

อัปเดต 2026-12-15 (v0.6.2) ลำดับงานมีที่เดียวคือไฟล์นี้
ห้ามข้าม milestone ที่ยังไม่ผ่านเกณฑ์ ปรับลำดับได้เมื่อบันทึกเหตุผลใน `DECISIONS.md`

**สถานะปัจจุบัน (v0.6.2 released):** D43 ปิดหนี้กระบวนการจาก v0.6.2 แล้ว (ดู DECISIONS D43 ข้อ 1ก–1จ) — `683eaf7` เข้า `main` แล้ว (PR #25), การตรวจ Cargo.lock อยู่ใน `scripts/gate_extra.py`, preflight ไฟล์ freeze ก่อน commit มีแล้ว, และ `95f936f` (normalize เฉพาะ `overruns` ใน differential) **เจ้าของอนุมัติให้ merge พร้อมเทสอนุกรมแล้ว (D46)** รอ merge เข้า main ในรอบนี้; ระบบวัด v3 (ข้อ 2, D44) และเกณฑ์วัด M6 (ข้อ 3, D45) **เจ้าของอนุมัติแล้ว (D46)** — ขั้นต่อไปคือวางแผนโค้ด M6 ทีละ slice ยังไม่มีโค้ด M6

## ทำถัดไป (เรียงตามความเสี่ยง)

1. ~~**`hold: zero` ไม่ทำงาน** (KNOWN_ISSUES K-01)~~ ปิดแล้ว 2026-12-13: reject เซ็ต joint นั้นเป็น 0, trap เซ็ตทุก joint เป็น 0 (`hold: keep` คงค่าเดิม) มี test ครอบ reject+trap; ปิดส่วนที่เหลือแล้ว: sensor Missing ที่ reflex แตะในรอบนั้นใช้ `hold` ของ robot หลังจบ reflex (ตารางแตกตามเหตุการณ์ใน SPEC §11 + test `hold_applies_on_missing_sensor_touched_in_reflex`); overrun เดี่ยว ๆ ไม่เปลี่ยนมอเตอร์เอง (จบที่ trap เมื่อติดต่อกัน 10 รอบเท่านั้น)
2. **สนามวัด "AI เขียน HUN"** วัดด้วยเกณฑ์เดียวกันสามรอบ: B91 (HUN 11/9/10) → B93 (19/17/18) → B94 หลังเพิ่มเอกสาร plain-run ใน SPEC §5/§10 (HUN **19/19/19**, injection 12/12, Python 20/20×3 ใน B91 — ดู `_internal/baseline-hun-b94-r1/SCORECARD.md`) — **คะแนน 19/19/19 เป็นคะแนนบนชุดฝึก `tasks/open` ที่ผู้เขียนเห็นซ้ำหลายรอบแล้ว ไม่ใช่ผลสอบบนโจทย์ที่ไม่เคยเห็น**
   สอบจริงบนโจทย์ใหม่ (SPEC ล็อก sha256 ก่อนสร้างโจทย์, ผู้สร้างโจทย์ไม่เห็น SPEC, fresh-author รันครั้งเดียว, เกณฑ์ kind+rc+token เดียวกันทั้งสองภาษา — ผลดิบใน `_internal/exam/`): ชุดที่ 1 (SPEC d677b35c) HUN 17/20 vs Python 20/20 → แก้ภาษา D27; ชุดที่ 2 (SPEC ec354317) HUN 18/20 vs Python 20/20 → ชี้ชัด outcome ระดับรัน D28; ชุดที่ 3 (SPEC 63720d2f) HUN 18/20 vs Python 19/20 → เพิ่ม m/s2, rad/s2 + สูตร overrun D29; **ชุดที่ 4 (SPEC 107bb2d2) HUN 20/20 = Python 20/20 — ไม่แพ้ Python บนโจทย์ที่ไม่เคยเห็น เกณฑ์ M3 ผ่าน** (วิธีสอบผิดพลาดสองครั้งระหว่างทางบันทึกไว้ตามจริง: Python arm ชุดที่ 2 เสียหายจาก indentation ในการส่ง JSON จึงรันใหม่สะอาดแยกต่างหาก, ชุดที่ 4 รอบแรก expected ใช้คีย์ผิดทำให้ตัวตรวจเทียบ token กับค่าว่าง จึงแก้ตัวตรวจให้รองรับทั้งสองคีย์และให้คะแนนจากไฟล์โปรแกรมเดิมโดยไม่แก้โปรแกรม)
3. ~~**ค่าจาก AI คูณหรือหารไม่ได้** (K-02)~~ ตัดสินแล้ว (D24): สเกลด้วย dimensionless ได้และคง origin — ทำเสร็จ 2026-12-13
4. ~~**`ai()` provider จริง** ผ่านช่อง proposal เท่านั้น~~ เชื่อมแล้ว (D25): trait `AiProvider` + `run_source_with_provider` — โฮสต์เสียบผู้ตอบเอง ค่ายังผ่าน `guard` เหมือนเดิม, ไม่มี key/HTTP ใน repo (2026-12-13)

## Milestone

| | ชื่อ | สถานะ | เกณฑ์ผ่าน |
|---|---|---|---|
| M1 | Language foundation | ผ่านระดับ interpreter | parser, type/unit checker, interpreter มี test และไม่ crash กับอินพุตผิดรูป |
| M2 | Safety และ effect system | ผ่านระดับ interpreter (K-01 ปิดแล้ว) | invariant ใน `AGENTS.md` ทุกข้อมี test ที่พิสูจน์ได้ |
| M3 | AI-native language | ผ่าน (ชุดสอบที่ 4: HUN 20/20 = Python 20/20 บนโจทย์ใหม่, SPEC ล็อก 107bb2d2) | ผลวัดข้อ 2 และ provider จริงข้อ 4 |
| M4 | Learning และ evolution | วงจรแรกวัดแล้ว 5/5 killed | วงรอบเสนอ วัด รับหรือทิ้ง ที่ตัวตัดสินแก้ข้อสอบตัวเองไม่ได้ |
| M5 | Native compiler | slice 1 ผ่าน (`.hun → Rust` transpiler, ไม่ใช้ LLVM) | ผลตรงกับ interpreter ทุกโปรแกรมทดสอบ |
| M6 | AI brain | เกณฑ์วัดอนุมัติโดยเจ้าของแล้ว (D46, `docs/M6_MEASUREMENT_CRITERIA.md` sha256 98844dbf…) — ยังไม่มีโค้ด เริ่มวางแผนทีละ slice ได้ | perception, memory, planning ทำงานในจำลองพร้อมเกณฑ์วัด (P1–P5/M1–M4/L1–L4 และค่าผ่าน §5 ของเอกสารเกณฑ์) |
| M7 | Robotics simulation | มี demo หยิบของ | งานหลายขั้นใน MuJoCo ที่ทุก waypoint ผ่าน HUN |
| M8 | Advanced robotics | ยังไม่เริ่ม | ทรงตัวและประสานหลายข้อต่อในจำลอง |
| M9 | Self-evolving ecosystem | ยังไม่เริ่ม | ปรับภาษาและ runtime ได้เองภายใต้ gate ที่แก้ไม่ได้ |

หุ่นแบบ Detroit: Become Human เป็นทิศทางระยะยาว ไม่ใช่ความสามารถที่มีแล้ว ใช้ simulation เท่านั้น
