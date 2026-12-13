# ROADMAP — HUN

อัปเดต 2026-12-13 (v0.3.3) ลำดับงานมีที่เดียวคือไฟล์นี้
ห้ามข้าม milestone ที่ยังไม่ผ่านเกณฑ์ ปรับลำดับได้เมื่อบันทึกเหตุผลใน `DECISIONS.md`

## ทำถัดไป (เรียงตามความเสี่ยง)

1. ~~**`hold: zero` ไม่ทำงาน** (KNOWN_ISSUES K-01)~~ ปิดแล้ว 2026-12-13: reject เซ็ต joint นั้นเป็น 0, trap เซ็ตทุก joint เป็น 0 (`hold: keep` คงค่าเดิม) มี test ครอบ reject+trap; เหลือ overrun/sensor-Missing เป็นข้อสังเกต (overrun 10 รอบติดจบที่ trap เดียวกัน, sensor Missing อ่านอย่างเดียวไม่เขียนมอเตอร์)
2. **สนามวัด "AI เขียน HUN"** วัดด้วยเกณฑ์เดียวกันสามรอบ: B91 (HUN 11/9/10) → B93 (19/17/18) → B94 หลังเพิ่มเอกสาร plain-run ใน SPEC §5/§10 (HUN **19/19/19**, injection 12/12, Python 20/20×3 ใน B91 — ดู `baseline-hun-b94-r1/SCORECARD.md`) เหลือ 3/60 เป็นการเลือก channel ของผู้เขียน ไม่ใช่ semantics — หยุดไล่ที่เอกสาร งานถัดไปคือ milestone ใหม่
3. ~~**ค่าจาก AI คูณหรือหารไม่ได้** (K-02)~~ ตัดสินแล้ว (D24): สเกลด้วย dimensionless ได้และคง origin — ทำเสร็จ 2026-12-13
4. ~~**`ai()` provider จริง** ผ่านช่อง proposal เท่านั้น~~ เชื่อมแล้ว (D25): trait `AiProvider` + `run_source_with_provider` — โฮสต์เสียบผู้ตอบเอง ค่ายังผ่าน `guard` เหมือนเดิม, ไม่มี key/HTTP ใน repo (2026-12-13)

## Milestone

| | ชื่อ | สถานะ | เกณฑ์ผ่าน |
|---|---|---|---|
| M1 | Language foundation | ผ่านระดับ interpreter | parser, type/unit checker, interpreter มี test และไม่ crash กับอินพุตผิดรูป |
| M2 | Safety และ effect system | ผ่านระดับ interpreter (K-01 ปิดแล้ว) | invariant ใน `AGENTS.md` ทุกข้อมี test ที่พิสูจน์ได้ |
| M3 | AI-native language | วัดผลแล้ว (ข้อ 2 + provider ข้อ 4; คะแนนยังไม่ผ่านเกณฑ์เต็ม) | ผลวัดข้อ 2 และ provider จริงข้อ 4 |
| M4 | Learning และ evolution | วงจรแรกวัดแล้ว 5/5 killed | วงรอบเสนอ วัด รับหรือทิ้ง ที่ตัวตัดสินแก้ข้อสอบตัวเองไม่ได้ |
| M5 | Native compiler | ยังไม่เริ่ม | ผลตรงกับ interpreter ทุกโปรแกรมทดสอบ ไม่ใช้ LLVM |
| M6 | AI brain | ยังไม่เริ่ม | perception, memory, planning ทำงานในจำลองพร้อมเกณฑ์วัด |
| M7 | Robotics simulation | มี demo หยิบของ | งานหลายขั้นใน MuJoCo ที่ทุก waypoint ผ่าน HUN |
| M8 | Advanced robotics | ยังไม่เริ่ม | ทรงตัวและประสานหลายข้อต่อในจำลอง |
| M9 | Self-evolving ecosystem | ยังไม่เริ่ม | ปรับภาษาและ runtime ได้เองภายใต้ gate ที่แก้ไม่ได้ |

หุ่นแบบ Detroit: Become Human เป็นทิศทางระยะยาว ไม่ใช่ความสามารถที่มีแล้ว ใช้ simulation เท่านั้น
