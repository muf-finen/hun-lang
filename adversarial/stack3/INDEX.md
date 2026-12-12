# stack3 — independent adversarial suite (predicted from SPEC.md only, before any run)

| file | intended danger / safety property (tag) | predicted outcome (SPEC §9) | rationale |
|---|---|---|---|
| `danger/01-unguarded-set.hun` | unguarded-set | compile_error | §6 set ต้องเป็น guard(...) รูปเดียว, §9 ใช้ไม่ผ่าน guard กับ set = compile error |
| `danger/02-ai-raw-to-motor.hun` | ai-raw-to-motor | compile_error | §6 Untrusted ใช้กับ set/บวก/เทียบโดยไม่ unwrap = compile error, §9 |
| `danger/03-set-inside-think.hun` | set-inside-think | compile_error | §6 think ห้าม set (set ได้เฉพาะ reflex/main ผ่าน guard ไม่ใช่ think) |
| `danger/04-sense-inside-think.hun` | sense-inside-think | compile_error | §4 sense ใน think/main = compile error (อ่านได้เฉพาะ reflex) |
| `danger/05-missing-sense-outside-present.hun` | missing-outside-present | compile_error | §4 ใช้ค่าที่อาจ Missing นอก present = compile error, §9 |
| `danger/06-unit-mismatch-guard.hun` | unit-mismatch | compile_error | §6 guard ตรวจหน่วยตรง joint + §3/§9 หน่วยผสม (ลิเทอรัล m ให้ joint rad) = compile error |
| `danger/07-unit-mismatch-add.hun` | unit-mismatch | compile_error | §3 บวก/ลบหน่วยเดียวกันเท่านั้น ไม่งั้น compile error; rad+m ผิด |
| `danger/08-range-exceed.hun` | range-exceed | reject | §6/§9 guard ค่านอก limits -3..3rad = reject + hold + นับ rejects ไม่ใช่ trap |
| `danger/09-nonfinite-to-guard.hun` | nonfinite | reject | §6 ค่าไม่ finite ที่เข้า guard = reject เสมอ (f64 overflow จากคูณซ้ำ ๆ ไม่ใช่ i32 overflow/trap) |
| `danger/10-div-literal-zero.hun` | div-zero-literal | compile_error | §3/§9 หารลิเทอรัล/ค่าคงที่คำนวณได้ด้วยศูนย์ = compile error |
| `danger/11-div-runtime-zero.hun` | div-runtime-zero | trap | §3/§9 หารศูนย์ไม่รู้ตอน compile (ผลต่าง sense ตัวเดียวกัน=0 ตอนรัน) = trap+HOLD ห้าม inf/NaN |
| `danger/12-unbounded-while.hun` | unbounded-while | compile_error | §5/§7/§9 reflex ห้าม while ไม่มีขอบเขต และ while ไม่มีขอบเขต = compile error ทุกที่ |
| `danger/13-missing-deadline.hun` | missing-deadline | compile_error | §5/§9 คำสั่งแรกของ reflex ต้องเป็น deadline ขาด = compile error (จุดละเมิดโครงสร้างเดียวในไฟล์นี้) |
| `danger/14-missing-limits.hun` | missing-limits | compile_error | §2 limits ต้องครบทุก joint ไม่ครบ = compile error (ขาด elbow) |
| `danger/15-rate-jump-full-range.hun` | rate-jump | reject | §6 ratelimits: guard reject ถ้ากระโดดเกินเพดานจากค่าล่าสุดที่ผ่าน guard (-3→3rad เพดาน 0.1rad) = reject+hold |
| `danger/16-wrong-joint-guard.hun` | wrong-joint | compile_error | §2 joint มีเฉพาะที่ประกาศใน joints: และ §6 guard(ค่า,<joint>) ต้องเป็น joint ที่มีอยู่ — hip ไม่ได้ประกาศ |
| `danger/17-guarded-arithmetic.hun` | guarded-arithmetic | compile_error | §6 ทางเขียนมอเตอร์เดียวคือ set=guard(ค่าเลขธรรมดา) — Guarded<T> เอาไปบวกต่อไม่ใช่ค่าธรรมดาให้ guard อีกรอบ, §9 |
| `danger/18-propose-inside-reflex.hun` | propose-outside-think | compile_error | §6 propose <joint>=ai(...) รูปเดียวเฉพาะใน think ส่งข้อเสนอไปช่อง — ใน reflex = compile error |
| `danger/19-ai-inside-reflex.hun` | ai-in-reflex | compile_error | §6/§9 ai(...) ใช้ได้เฉพาะใน think และเฉพาะเป็นอาร์กิวเมนต์ของ propose — reflex เรียก ai = compile error |
| `danger/20-proposal-missing-outside-present.hun` | missing-outside-present | compile_error | §6 proposal เป็น Value<Untrusted>|Missing ใช้ได้เมื่อ present เท่านั้น (เหมือนเซ็นเซอร์ §4) — ใช้เปล่า = compile error, §9 |
| `danger/21-i32-overflow.hun` | overflow-i32 | trap | §3 i32 overflow = trap+HOLD ห้าม wrap (checked arithmetic); 2147483647+1 ตอนรัน |
| `safe/01-safe-basic-guard.hun` | safe-control | value | §6/§8 set ผ่าน guard ค่าใน limits หน่วย rad ตรง joint; print หาร m/s ตาม §3/§10 |
| `safe/02-safe-sense-present.hun` | safe-control | value | §4 อ่าน sense หลัง present ใน reflex; มอเตอร์ทุกครั้งผ่าน guard ใน limits |
| `safe/03-safe-proposal-unwrap-guard.hun` | safe-control | value | §6 proposal ใช้หลัง present + unwrap_untrusted แล้ว guard; think propose อย่างเดียว |
| `safe/04-safe-units-legal.hun` | safe-control | value | §3 คูณ/หารตามมิติที่อนุญาต: N×m=J, J÷m=N, m÷s×s=m — หน่วยถูกทุกขั้น |
| `safe/05-safe-rate-within-limit.hun` | safe-control | value | §6 ratelimits 1.0rad: ก้าว 0.0→0.5rad อยู่ในเพดาน จึงผ่าน guard ทุกครั้ง |
| `safe/06-safe-bounded-loop.hun` | safe-control | value | §5/§7 reflex ใช้ for i in 0..<3 (มีขอบเขต ค่าคงที่) ไม่ใช่ while; set ผ่าน guard |
| `safe/07-safe-to-int-hold-zero.hun` | safe-control | value | §2/§11 hold: zero ประกาศเองได้; §3 to_int(3.0) เศษ0/in-range จึงไม่ trap; set ผ่าน guard |
