# TODO — HUN (อัปเดต 2026-12-12, Milestone 0)

## ทำถัดไป (M2 — หลัง M1 ผ่าน CI)
- [x] แก้ C-HUN-01: จำกัด call depth ใน interpreter (trap+HOLD แทน stack overflow)
  + regression test (โปรแกรม recursion ต้องจบ TRAP ไม่ใช่ crash)
- [x] แก้ C-HUN-02: จำกัดความลึก parser (compile error ที่ระบุบรรทัด)
  + regression test (นิพจน์ซ้อน 2000 ชั้นต้องเป็น COMPILE_ERROR)
- [x] รัน safety-tests + safety-tests-v2 + friction demo หลังแก้ (ต้องเขียวเหมือนเดิม)
- [ ] พิสูจน์ H-HUN-01: loop ยาวโดยไม่มี overflow แทรก (เขียน PoC แยกก่อนออกแบบ fuel)

## รอหลักฐานก่อนทำ (Hypotheses)
- [ ] H-HUN-01 loop ยาวกิน CPU: เขียน PoC ที่ไม่ชน i32 overflow ก่อนออกแบบ fuel
- [ ] H-HUN-03 unwrap() ใน checker: หาอินพุตที่ทำให้ panic ให้ได้ก่อนแก้
- [ ] H-HUN-02 memory growth: วัดหน่วยความจำระหว่างรัน loop/stmt ซ้ำ

## งานต่อเนื่อง (ไม่เร่ง)
- [ ] Typed HIR / Effect / Capability (M3 หลัง M1/M2 ผ่าน)
- [ ] LLM integration ผ่าน proposal path เท่านั้น (M4)
- [ ] Codegen/C FFI ขยาย, ROS2 สำรวจ (M5)
- [ ] เปิด GitHub Pages มือครั้งเดียวใน Settings (เจ้าของ repo เท่านั้นทำได้)
