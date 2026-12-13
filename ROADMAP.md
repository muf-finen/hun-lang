# ROADMAP — HUN

อัปเดต 2026-12-13 (v0.3.3) ลำดับงานมีที่เดียวคือไฟล์นี้
ห้ามข้าม milestone ที่ยังไม่ผ่านเกณฑ์ ปรับลำดับได้เมื่อบันทึกเหตุผลใน `DECISIONS.md`

## ทำถัดไป (เรียงตามความเสี่ยง)

1. **`hold: zero` ไม่ทำงาน** (KNOWN_ISSUES K-01) เสร็จเมื่อ: test ที่ fail ก่อนครอบคลุม reject, trap, overrun, sensor Missing แล้วผ่าน
2. **สนามวัด "AI เขียน HUN"** ที่เทียบกับ Python ด้วยเกณฑ์เดียวกัน ตัวเลขเดิม (HUN 18/20, Python 17/20) ใช้เกณฑ์คนละแบบ จึงเทียบกันไม่ได้
   เสร็จเมื่อ: เกณฑ์ตัดสินเดียวกันทั้งสองภาษา รันหลายรอบ และเก็บผลดิบ
3. **ค่าจาก AI คูณหรือหารไม่ได้** (K-02) ตัดสินใน DECISIONS ว่าจะรองรับหรือเขียนเป็นข้อห้ามถาวร
4. **`ai()` provider จริง** ผ่านช่อง proposal เท่านั้น ห้ามมี key ใน repo

## Milestone

| | ชื่อ | สถานะ | เกณฑ์ผ่าน |
|---|---|---|---|
| M1 | Language foundation | ผ่านระดับ interpreter | parser, type/unit checker, interpreter มี test และไม่ crash กับอินพุตผิดรูป |
| M2 | Safety และ effect system | เหลือ K-01 | invariant ใน `AGENTS.md` ทุกข้อมี test ที่พิสูจน์ได้ |
| M3 | AI-native language | ยังไม่ผ่าน | ผลวัดข้อ 2 และ provider จริงข้อ 4 |
| M4 | Learning และ evolution | มีเครื่องมือบางส่วน | วงรอบเสนอ วัด รับหรือทิ้ง ที่ตัวตัดสินแก้ข้อสอบตัวเองไม่ได้ |
| M5 | Native compiler | ยังไม่เริ่ม | ผลตรงกับ interpreter ทุกโปรแกรมทดสอบ ไม่ใช้ LLVM |
| M6 | AI brain | ยังไม่เริ่ม | perception, memory, planning ทำงานในจำลองพร้อมเกณฑ์วัด |
| M7 | Robotics simulation | มี demo หยิบของ | งานหลายขั้นใน MuJoCo ที่ทุก waypoint ผ่าน HUN |
| M8 | Advanced robotics | ยังไม่เริ่ม | ทรงตัวและประสานหลายข้อต่อในจำลอง |
| M9 | Self-evolving ecosystem | ยังไม่เริ่ม | ปรับภาษาและ runtime ได้เองภายใต้ gate ที่แก้ไม่ได้ |

หุ่นแบบ Detroit: Become Human เป็นทิศทางระยะยาว ไม่ใช่ความสามารถที่มีแล้ว ใช้ simulation เท่านั้น
