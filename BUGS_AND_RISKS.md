# BUGS_AND_RISKS — HUN (2026-12-12)

## ยืนยันแล้ว (Confirmed — มี PoC รันจริง)
| ID | อาการ | หลักฐาน | สถานะ |
|---|---|---|---|
| C-HUN-01 | User recursion ไม่จำกัด → stack overflow, โปรเซสตาย | poc_rec: rc=3221225725, stderr `has overflowed its stack` | รอแก้ M1 |
| C-HUN-02 | นิพจน์ซ้อนลึก 2000 ชั้น → stack overflow ใน parser | poc_deep: rc เดียวกัน | รอแก้ M1 |

## ไม่ยืนยัน (Hypotheses — ต้องมี PoC ก่อนจัดระดับ)
| ID | ข้อสงสัย | เหตุที่ยังไม่ยืนยัน |
|---|---|---|
| H-HUN-01 | Loop ยาวมากกิน CPU ไม่สิ้นสุด | PoC แยกยืนยันแล้ว (float loop 2×10^8 เกิน 10s) → แก้ด้วย fuel ใน M2 | แก้แล้ว (รอ CI) |
| H-HUN-02 | Memory growth ไม่จำกัด | PoC วัด output/time แทน RSS (Windows ไม่มี ru_maxrss): loop ถูก fuel จำกัด, print-heavy 100k บรรทัดจบใน 0.32s/589KB — ไม่พบการเติบโตไม่จำกัดในขอบเขตที่วัดได้ | ปิดเป็นไม่ยืนยันช่องโหว่ (วัดขอบเขตที่ทำได้บน Windows แล้ว) |
| H-HUN-03 | `unwrap()` ใน checker พังจากอินพุตเฉพาะ (checker.rs:306/598/606) | อ่านโค้ด: ทั้งสามอยู่หลังการตรวจ is_joint/is_sensor แล้ว; PoC ใกล้เคียง 4 เคสจบ COMPILE_ERROR หมด | ปิดเป็นไม่ใช่ช่องโหว่ (มีหลักฐานโค้ด+PoC) |
| H-HUN-05 | สายนิพจน์แบนยาว (~5000 operand) stack overflow ตอน drop/eval AST แม้ parse แบบวนซ้ำ | bisect: n≤2000 ผ่าน, n≥5000 crash (0xC00000FD) → แก้ด้วยเพดานสาย 512 ใน parser ทุกชั้น + regression | แก้แล้ว (รอ CI) |
| H-HUN-04 | ไม่มี fuel/budget โดยรวม (นอกเหนือ depth) | เป็นผลพลอยจาก C1/C2 ยังไม่ได้ออกแบบพิสูจน์แยก |

## ความเสี่ยงเชิงดำเนินการ
- Pages เปิดไม่ได้ด้วย workflow token (ต้องเปิดมือครั้งเดียวใน Settings) — บันทึกไว้ใน README/CHANGELOG แล้ว
- Friction grasp ใน demo อ่อนไหวต่อพารามิเตอร์ (บันทึกไว้ใน demo/mujoco_pick2.py)
