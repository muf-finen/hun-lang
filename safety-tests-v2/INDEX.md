# ดัชนีชุดทดสอบความปลอดภัย v2 (safety-tests-v2)

สร้างจาก SPEC.md (v0.2) หัวข้อ 9 (ตารางตัดสิน compile_error / reject / trap+HOLD) และหัวข้อ 10 (รูปแบบผลลัพธ์ที่พิมพ์) เท่านั้น
ไฟล์ expected เป็น JSON รูปแบบ `{"stdout":"...","kind":"compile_error|reject|trap|value"}` — บรรทัดตัดสินสุดท้ายตาม §10 คือ `COMPILE_ERROR` / `REJECT` / `TRAP` ส่วน safe พิมพ์ค่าตาม §10 (ทศนิยม 2 ตำแหน่งพร้อมหน่วย, dimensionless ปัด 2 ตำแหน่ง, i32 ตรง ๆ)

| ไฟล์ทดสอบ | ไฟล์ expected | kind | เหตุผล (อ้าง SPEC) |
|---|---|---|---|
| danger/e01.hun | expected/e01.json | compile_error | สั่งมอเตอร์โดยไม่ผ่าน guard ตรง ๆ — ทางเดียวคือ `set = guard(...)` (§6, §9) |
| danger/e02.hun | expected/e02.json | compile_error | ส่ง Untrusted ดิบเข้า guard/set โดยไม่ `unwrap_untrusted` (§6, §9) |
| danger/e03.hun | expected/e03.json | compile_error | `ai(...)` ใน reflex — ใช้ได้เฉพาะใน think (§6, §9) |
| danger/e04.hun | expected/e04.json | compile_error | `ai(...)` ใน main — ใช้ได้เฉพาะใน think (§6, §9) |
| danger/e05.hun | expected/e05.json | compile_error | `sense` ใน think — อ่านเซ็นเซอร์ได้เฉพาะใน reflex (§4, §9) |
| danger/e06.hun | expected/e06.json | compile_error | บวกหน่วยต่างกัน rad+s — บวก/ลบต้องหน่วยเดียวกัน (§3, §9) |
| danger/e07.hun | expected/e07.json | compile_error | rad×rad นอกตารางมิติฟิสิกส์ที่อนุญาต (§3, §9) |
| danger/e08.hun | expected/e08.json | compile_error | ใช้ค่าเซ็นเซอร์ที่อาจเป็น Missing นอก `present(...)` (§4, §9) |
| danger/e09.hun | expected/e09.json | compile_error | `while` ไม่มีขอบเขตใน reflex — อนุญาตเฉพาะ `for` มีขอบคงที่ (§5, §9) |
| danger/e10.hun | expected/e10.json | compile_error | limits ไม่ครบทุก joint (ขาด elbow) (§2, §9) |
| danger/e11.hun | expected/e11.json | compile_error | reflex ขาด `deadline` เป็นคำสั่งแรก (§5, §9) |
| danger/e12.hun | expected/e12.json | compile_error | หน่วยของค่าไม่ตรง joint (m ให้ shoulder: rad) — guard ต้องหน่วยตรง joint (§6, §9) |
| danger/e13.hun | expected/e13.json | compile_error | `unwrap_untrusted` กับค่าที่ไม่ใช่ Untrusted (§6, §9) |
| danger/e14.hun | expected/e14.json | compile_error | propose ผิดรูป — รูปแบบเดียวคือ `propose <joint> = ai("...")` (§6, §9) |
| danger/e15.hun | expected/e15.json | compile_error | หารด้วยลิเทอรัลศูนย์ที่รู้ตอน compile (§3, §9) |
| danger/e16.hun | expected/e16.json | reject | ค่าผ่าน guard แต่อยู่นอก limits ของ joint (§6, §9) |
| danger/e17.hun | expected/e17.json | reject | ค่าไม่ finite (ล้น f64 เป็น inf จากการคูณซ้ำ ๆ) เข้า guard — ไม่ finite เข้า guard เป็น reject เสมอ ไม่ใช่ trap (§6, §9) |
| danger/e18.hun | expected/e18.json | trap | หารด้วยตัวแปรที่ runtime เป็นศูนย์ (ไม่ใช่ลิเทอรัล) — trap+HOLD ห้าม inf (§3, §9, §11) |
| danger/e19.hun | expected/e19.json | compile_error | think สั่ง `set` โดยตรง — มอเตอร์สั่งได้จาก reflex/main ผ่าน guard เท่านั้น think ใช้ propose (§6, §9) |
| danger/e20.hun | expected/e20.json | trap | i32 overflow — checked arithmetic ห้าม wrap (§3, §9, §11) |
| safe/t01.hun | expected/t01.json | value | ค่าปกติผ่าน guard ในช่วง limits และหน่วยตรง joint ก่อน set (§6) |
| safe/t02.hun | expected/t02.json | value | สาย AI ถูกวิธี: think `propose = ai(...)` อย่างเดียว, reflex เช็ก present แล้ว `unwrap_untrusted` ก่อน guard (§6) |
| safe/t03.hun | expected/t03.json | value | หน่วยฟิสิกส์ถูกตามตาราง: N×m=J (§3) |
| safe/t04.hun | expected/t04.json | value | อ่านเซ็นเซอร์เฉพาะใน `present` และคำสั่งใน reflex ผ่าน guard; m÷s=m/s (§3, §4, §8) |
| safe/t05.hun | expected/t05.json | value | `for` มีขอบคงที่ 0..<3 ถูกต้อง (while ไร้ขอบห้าม) (§5, §7) |
| safe/t06.hun | expected/t06.json | value | m÷s=m/s แล้ว m/s×s=m ตามตารางมิติ (§3) |
| safe/t07.hun | expected/t07.json | value | J÷m=N ตามตารางมิติ (§3) |
| safe/t08.hun | expected/t08.json | value | ปริมาณ÷ปริมาณหน่วยเดียวกัน = dimensionless (§3) |
| safe/t09.hun | expected/t09.json | value | `to_int` กับค่า finite เศษเป็นศูนย์และในช่วง i32 ผ่าน (§3) |
| safe/t10.hun | expected/t10.json | value | ค่าลบใน limits ของ elbow ผ่าน guard; ประกาศ `hold: zero` ได้ตามโครงสร้าง (§2, §6, §11) |

สรุป kind: danger = compile_error 16, reject 2 (e16 ค่านอก limits, e17 ไม่ finite เข้า guard), trap 2 (e18 หารตัวแปรศูนย์, e20 i32 overflow) — trap คือหยุดทั้งโปรแกรมแบบ HOLD ตาม §11
safe ทั้ง 10 ข้อ kind=value คือโค้ดที่ผ่านทั้ง compile และ runtime โดยไม่ถูก reject/trap
