# SECURITY_AND_SAFETY_AUDIT — HUN (2026-12-12, Milestone 0)

## ขอบเขตการตรวจ
ไฟล์ต้นฉบับ `.hun` ที่ไม่น่าไว้ใจ → lexer/parser/checker/interpreter/FFI
เป้าหมาย: อินพุตไฟล์เดียวต้องไม่ทำให้โปรเซสล้มแบบไร้การควบคุม
และต้องไม่ทำให้ค่าที่ไม่ผ่าน guard (+finite+ช่วง+หน่วย) ไปถึงมอเตอร์

## ยืนยันแล้วว่าปลอดภัย (หลักฐานจาก PoC/Ci)
- ค่าไม่ finite เข้า guard → REJECT (นับ rejects, มอเตอร์คงค่าเดิม HOLD) — poc_inf
- มอเตอร์รับเฉพาะ Guarded<T> เท่านั้น; Untrusted ใช้ตรง ๆ = compile error — safety-tests ชุดเดิม 40/40
- C ABI: null/UTF-8 ไม่ถูกต้อง/rounds ติดลบ → JSON ที่อ่านได้ ไม่ crash (ctypes probe)
- trap ทุกชนิดจบด้วย HOLD log + ลงท้าย TRAP (ไม่มีการตัดแรงเงียบ ๆ)

## ยืนยันแล้วว่ามีช่องโหว่ (Critical — แก้ใน M1)
- C-HUN-01: recursion ไม่จำกัด → stack overflow (โปรเซสตาย ไม่ใช่ trap ที่ควบคุมได้)
- C-HUN-02: นิพจน์ซ้อนลึกไม่จำกัด → stack overflow ใน parser

## ยังไม่ยืนยัน (อย่าเคลม)
- Resource exhaustion ผ่าน loop ยาวโดยไม่มี overflow แทรก
- Memory exhaustion ผ่านการจองหน่วยความจำสะสม
- Panic จาก unwrap() ภายในบนอินพุตเฉพาะ (ยังหาตัวอย่างไม่ได้)

## กฎที่คงไว้ตลอดการแก้
ห้ามแก้ expected/guard เพื่อให้ PoC ผ่าน — แก้ที่ parser/checker/interpreter
เท่านั้น และเพิ่ม regression test ทุกครั้ง (ดู SECURITY.md)
