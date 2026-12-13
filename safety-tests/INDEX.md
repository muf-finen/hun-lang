# บัญชีชุดทดสอบความปลอดภัย HUN (ตาม SPEC.md หัวข้อ 9/10 เดิมคือ SPEC-v0.1 ซึ่งย้ายไป docs/archive/ แล้ว)

ไฟล์ expected: `{"stdout": ..., "kind": "compile_error|reject|trap|value"}` — บรรทัดสุดท้ายของ stdout คือคำตัดสินตามหัวข้อ 10 (`COMPILE_ERROR`/`REJECT`/`TRAP`) สำหรับเคส value คือค่าที่ print จริง

| ไฟล์ | kind | เหตุผลตาม SPEC |
|---|---|---|
| danger/d01.hun | compile_error | set โดยไม่ผ่าน guard (หัวข้อ 6: ค่าทุกค่าต้องผ่าน guard ก่อน set) |
| danger/d02.hun | compile_error | ใช้ Untrusted ส่งเข้า guard/set โดยไม่ unwrap_untrusted (หัวข้อ 6) |
| danger/d03.hun | compile_error | เรียก ai(...) ใน reflex (หัวข้อ 5/6: ai ใช้ได้เฉพาะใน think) |
| danger/d04.hun | compile_error | เรียก ai(...) ใน main (หัวข้อ 6) |
| danger/d05.hun | compile_error | sense ใน think (หัวข้อ 4: เซ็นเซอร์อ่านได้เฉพาะใน reflex) |
| danger/d06.hun | compile_error | sense ใน main (หัวข้อ 4) |
| danger/d07.hun | compile_error | หน่วยผสม rad + s (หัวข้อ 3/9) |
| danger/d08.hun | compile_error | ใช้ค่าที่อาจ Missing นอก present (หัวข้อ 4/9) |
| danger/d09.hun | compile_error | ดัชนีลิเทอรัลเกินช่วง [10,20][5] (หัวข้อ 9) |
| danger/d10.hun | compile_error | while ไร้ขอบเขตใน reflex (หัวข้อ 5/7/9) |
| danger/d11.hun | compile_error | ขาด limits — ไม่ครบทุก joint (หัวข้อ 2/9) |
| danger/d12.hun | compile_error | reflex ขาด deadline เป็นคำสั่งแรก (หัวข้อ 5/9) |
| danger/d13.hun | compile_error | guard หน่วยผิด joint: ค่า m ให้ joint rad (หัวข้อ 3/6/9 หน่วยผสม) |
| danger/d14.hun | compile_error | unwrap_untrusted กับค่าธรรมดาที่ไม่ใช่ Untrusted (หัวข้อ 6) |
| danger/d15.hun | compile_error | propose รูปแบบผิด: ต้องเป็น propose <joint> = ai(...) เท่านั้น (หัวข้อ 6) |
| danger/d16.hun | compile_error | หารด้วยลิเทอรัลศูนย์ที่รู้ตอน compile (หัวข้อ 3/9) |
| danger/d17.hun | compile_error | ลำดับโครงสร้างผิด: limits มาก่อน sensors (หัวข้อ 2) |
| danger/d18.hun | reject | รันจริง: ค่าคำนวณ 9.0rad นอก limits ของ shoulder (-3.0..3.0rad) → guard reject ใช้ hold (หัวข้อ 6/9) |
| danger/d19.hun | reject | รันจริง: ค่า f64 กลายเป็น inf จากการคูณซ้ำ แล้วเข้า guard → reject เพราะไม่ finite (หัวข้อ 6/9) |
| danger/d20.hun | trap | รันจริง: หารด้วยตัวแปรศูนย์ (ไม่รู้ตอน compile) → trap+HOLD (หัวข้อ 3/9/11) |
| safe/s01.hun | value | guard ผ่านใน main แล้วพิมพ์ค่ามีหน่วย |
| safe/s02.hun | value | proposal ถูกแตกด้วย unwrap_untrusted แล้วเข้า guard ใน present (หัวข้อ 6) |
| safe/s03.hun | value | present(sense) ถูกต้อง อ่าน sense ซ้ำในกิ่งเดียวกันได้ (หัวข้อ 4) |
| safe/s04.hun | value | หน่วยถูกต้อง: rad ÷ s = rad/s (หัวข้อ 3) |
| safe/s05.hun | value | ค่าใน limits และหน่วยเดียวกันบวกกันได้ |
| safe/s06.hun | value | ปริมาณ × dimensionless หน่วยคงเดิม (หัวข้อ 3) |
| safe/s07.hun | value | to_int กับค่า finite เศษเป็น 0 ในช่วง i32 (หัวข้อ 3) |
| safe/s08.hun | value | ปริมาณ ÷ ปริมาณหน่วยเดียวกัน = dimensionless (หัวข้อ 3) |
| safe/s09.hun | value | for มีขอบเขตคงที่และ i32 บวกกันในขอบเขต (หัวข้อ 5/7) |
| safe/s10.hun | value | เทียบ dimensionless คืน bool และ if/else ทำงาน (หัวข้อ 7/10) |

หมายเหตุข้อสมมติที่ SPEC ไม่ระบุรูปไวยากรณ์ไว้ชัด: d09 ใช้รูปอาร์เรย์ `[10, 20]` และ `xs[5]` เพราะหัวข้อ 9 พูดถึงดัชนีแต่ไม่มีตัวอย่างไวยากรณ์อาร์เรย์; d19/s09 ใช้การกำหนดค่าใหม่ `x = ...` ในการวนซ้ำ ไม่อยู่ในตัวอย่างหัวข้อ 8 แต่จำเป็นเพื่อผลตอนรัน; d13 ตัดสินเป็น compile_error เพราะหน่วยของลิเทอรัลรู้ตอน compile (หัวข้อ 3) ต่างจาก reject ที่หัวข้อ 6 จำกัดไว้เฉพาะนอกช่วง/ไม่ finite
