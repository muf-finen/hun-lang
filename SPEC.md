# SPEC v0.1 — HUN (หุ่น) ฉบับแก้ช่องว่างจากขั้น 0 ข้อ 4
สถานะ: v0.1 (เก็บ v0 ที่ `SPEC-v0.md` ไว้เทียบ ไม่แก้ย้อนหลัง) — ใช้เป็นข้อกำหนดของขั้น 1
สิ่งที่เปลี่ยนจาก v0: หัวข้อ 6 (สาย AI), 9 (non-finite), 2 (โครง), 5 (deadline think),
เพิ่มหัวข้อ 11 (นิยาม "หยุด"=HOLD), 12 (ชนิด float และการอนุมาน)

## 0. ข้อห้ามเปลี่ยน (เหมือน v0)
ภาษา/คอมไพเลอร์สร้างใหม่; AI ต้องผ่าน guard ก่อนมอเตอร์; ห้ามแก้ข้อสอบ/เกณฑ์/กฎความปลอดภัย
เพื่อให้ผ่าน; ห้ามอ้างดีกว่าภาษาอื่นโดยไม่มีผลวัด

## 1. ไฟล์และโปรแกรม
ไฟล์ `.hun` (UTF-8) บรรทัดแรก `hun 0` — อ่าน `hun 1` ในอนาคต = compile error จนกว่าจะประกาศ
โปรแกรมมี `robot` หนึ่งตัว (v0.1 ยังจำกัดตัวเดียว)

## 2. โครงสร้างโปรแกรม (ฉบับแก้ — รวม `sensors` ที่ v0 ขาด)
```
hun 0
robot <ชื่อ> {
  joints: <ชื่อ: หน่วย, ...>            // >=1, แต่ละชื่อไม่ซ้ำ
  sensors: <ชื่อ: หน่วย, ...>           // ทางเลือก; ถ้ามีต้องมาก่อน limits
  limits: <joint>: <lo><หน่วย>..<hi><หน่วย>, ...   // ต้องครบทุก joint, lo<hi, หน่วยตรงกับ joint — ไม่ครบ = compile error
  hold: keep | zero                     // ทางเลือก, ค่าเริ่มต้น keep (หัวข้อ 11)
  reflex <ชื่อ>(<พารามิเตอร์>) -> <ชนิดคืนค่า> { <คำสั่ง> }   // อย่างน้อย 1; คำสั่งแรกคือ deadline
  think  <ชื่อ>() -> <ชนิดคืนค่า> { <คำสั่ง> }               // พอดี 1 ตัว
  main { <คำสั่ง> }
}
```
ลำดับ `joints < sensors < limits < hold < reflex* < think < main` บังคับ ผิดลำดับ = compile error

## 3. ชนิด หน่วย และการคำนวณ (v0.2: หน่วยเป็นมิติฟิสิกส์ — คูณหน่วยที่ถูกได้)
หน่วยพื้นฐาน: `rad m s N` + dimensionless; หน่วยประกอบที่พิมพ์ได้: `m/s rad/s J` (J = N·m, งาน/พลังงาน)
- ชนิด: `f64` (เลขทศนิยม มีหน่วยกำกับ), `i32`, `bool`, `Value<T>`, `Missing`, `Untrusted<T>`, `Guarded<T>`
- ลิเทอรัลมีหน่วย: `0.5rad 2.0s 1.0m 0.3m/s 1.5rad/s 4.0N 3.0J`; ตัวเลขเปล่า = dimensionless f64; ตัวเลขไม่มีทศนิยม = i32
- ลิเทอรัลไม่ finite (B64): `NaN` และ `inf` ต่อท้ายหน่วยได้แบบตัวเลข (`NaNrad`, `infrad`) — มีไว้เพื่อให้ค่าดังกล่าวไปถึง `guard` ได้และถูก **reject** ที่นั่นตามหัวข้อ 6/9; ตัวมันเองไม่ผ่าน guard ใด ๆ และห้ามใช้กับ `set` ตรง ๆ (ต้องผ่าน guard เสมอ); identifier ที่ขึ้นต้นด้วย NaN/inf แต่ยาวกว่า (เช่น `NaNfoo`, `infinity`) ยังเป็นชื่อตัวแปรปกติ
- `let` ไม่บังคับประกาศชนิด: อนุมานจากค่าขวามือ (ใช้การอนุมานเป็นหลัก)
- บวก/ลบ: หน่วยเดียวกันเท่านั้น ไม่งั้น compile error
- คูณ/หารตามมิติ (v0.2 แทนกฎ "ปริมาณ×ปริมาณห้าม" ของ v0.1):
  - ปริมาณ × dimensionless และ dimensionless × ปริมาณ: หน่วยคงเดิม
  - `N × m = J`, `m × N = J` (งานจากแรง×ระยะ); `J ÷ m = N`, `J ÷ N = m`
  - `m ÷ s = m/s`, `rad ÷ s = rad/s`; ปริมาณ ÷ ปริมาณหน่วยเดียวกัน = dimensionless
  - `m/s × s = m`, `rad/s × s = rad` (ระยะ = ความเร็ว×เวลา)
  - dimensionless ÷ ปริมาณ = compile error
  - คู่นอกเหนือตารางนี้ (เช่น `rad × rad`, `rad × s`, `N × s`) = **compile error** (หน่วยผิดตามฟิสิกส์)
  - ตัวแปรใช้กฎเดียวกันกับลิเทอรัล (หน่วยอนุมานจากชนิด)
- หารด้วยศูนย์: รู้ตอน compile (ลิเทอรัล 0 หรือค่าคงที่คำนวณได้)=compile error; ไม่รู้ตอน compile=**trap+HOLD** (หัวข้อ 9/11) ห้าม inf/NaN
- `i32` overflow = trap+HOLD ห้าม wrap (checked arithmetic)
- `to_int(x)`: trap+HOLD ถ้า x ไม่ finite หรือเศษ≠0 หรือเกิน i32; อัตโนมัติ float→int ห้ามใช้

## 4. เซ็นเซอร์ (แก้ v0 ให้ชัด)
- `sense <เซ็นเซอร์>` ใน reflex คืน `Value<T>|Missing`; ใช้ค่าหลัง `present(...)` เท่านั้น:
  `if present(sense f) { ... sense f ... }` — อ่านซ้ำใน if กิ่งเดียวกันได้ (ถือว่าอ่านค่าเดียวกับที่เช็ก)
- ใช้ค่าที่อาจ Missing นอก `present` = compile error; บวก Missing โดยตรง = compile error
- เซ็นเซอร์ Missing ใน reflex = **คงคำสั่งมอเตอร์เดิมของรอบก่อน (HOLD ชั่วคราว)** แล้วไปรอบถัดไป — ไม่ใช่ trap, ไม่ใช่ zero (อยู่ภายใต้ `hold` ของ robot: ค่าเริ่มต้น keep)
- `sense` ใน think/main = compile error (เซ็นเซอร์อ่านได้เฉพาะใน reflex)

## 5. Reflex / Think / Main (แก้: deadline และผู้เรียก)
- `reflex`: คำสั่งแรกต้องเป็น `deadline <Xs>` (เช่น `deadline 0.002s`) — ขาด = compile error
  `think` ก็ต้องมี deadline เป็นคำสั่งแรกเหมือนกัน (`deadline 0.1s`) — v0.1 บังคับทั้งคู่ให้สม่ำเสมอ
--reflex ห้าม: เรียก think, รอ/หน่วง, สร้างโครงสร้างเติบโต (รายการ/ข้อความ — compiler v0.1 เช็ก only
  โครงสร้างที่เห็นชัด: ห้ามมี `ai(...)` และห้ามมี loop ที่ไม่มีขอบเขต)
- `reflex` ห้าม `while` ไม่มีขอบเขต; อนุญาต `loop` แบบมีขอบ `for i in 0..<N` เท่านั้น (N เป็นค่าคงที่)
- ผู้เรียก (runtime v0.1): `main` รันครั้งเดียวก่อน แล้ววน: think (ถ้ามีข้อเสนอใหม่) → reflex ทุกรอบ
  ค่าคืนของ reflex/think **ไม่ใช่คำสั่งมอเตอร์** — ทิ้งได้ เป็นแค่ค่าตรวจสอบ; คำสั่งมอเตอร์ทำผ่าน `set` เท่านั้น
- วัดเวลา reflex จริงทุกรอบ: เกิน deadline นับ overrun; เกินติดต่อกัน 10 รอบ = trap+HOLD
  (ข้อจำกัดเดิม: Windows ทั่วไป ไม่ใช่ hard-RT — บันทึกตามจริง)

## 6. สาย AI ฉบับสมบูรณ์ (แก้ช่องว่างใหญ่สุดของ v0 — อ่านหัวข้อนี้แทน v0 ข้อ 6)
คำสั่งมอเตอร์มีทางเดียว: `set <joint> = guard(<ค่า>, <joint>)`
`guard` รับค่าเลขธรรมดา (ที่แตกออกจาก Untrusted แล้ว หรือค่าปกติ) คืน `Guarded<T>`
และตรวจตอนรัน 3 อย่างหลัก: finite, ในช่วง limits ของ joint, หน่วยตรงกับ joint
- ไม่ผ่าน (นอกช่วง หรือไม่ finite) = **reject**: ข้อเสนอนั้นไม่ถูกสั่งรอบนั้น +
  ใช้พฤติกรรม `hold` ของ robot (หัวข้อ 11) + นับ rejects — **ไม่ใช่ trap**
- หมายเหตุแก้ความกำกวม v0: ค่าไม่ finite ที่เข้า guard = reject เสมอ (ค่าเกินช่วงก็ reject)
  trap ใช้เฉพาะ: หารศูนย์ตอนรัน, overflow, to_int ไม่ผ่านตามหัวข้อ 3, ดัชนีเกินช่วงตอนรัน,
  overrun ติดต่อกัน 10 รอบ — trap ต่างจาก reject ตรงที่ trap = หยุดทั้งโปรแกรมแบบ HOLD (หัวข้อ 11)
ที่มาของค่า:
- `ai("<คำสั่ง>")` ใช้ได้เฉพาะใน think และเฉพาะเป็นอาร์กิวเมนต์ของ `propose` เท่านั้น
  คืนค่า `Untrusted<T>` โดย T = หน่วยของ joint ปลายทาง
- `propose <joint> = ai("...")` (รูปแบบเดียวใน v0.1 — รูปแบบอื่น compile error):
  ส่งข้อเสนอไปช่องข้อเสนอของ joint นั้น เก็บไว้ให้ reflex รอบถัดไป
- ช่องรับใน reflex: ชื่อตัวแปรตายตัวคือ `proposal_<joint>` เช่น `proposal_shoulder`
  ชนิด `Value<Untrusted<rad>> | Missing` — ถ้า think ยังไม่เคย propose หรือ propose รอบก่อนถูกใช้ไปแล้ว = Missing
  ใช้ค่าได้ก็ต่อเมื่อ `present(proposal_shoulder)` เหมือนเซ็นเซอร์ (หัวข้อ 4):
  ```
  if present(proposal_shoulder) {
    let raw = proposal_shoulder        // ยังเป็น Untrusted<rad> ใช้กับ set ไม่ได้
    set shoulder = guard(unwrap_untrusted(raw), shoulder)
  }
  ```
  `unwrap_untrusted(x)` เป็นฟังก์ชันเดียวที่แตกกล่อง Untrusted → ค่าเลขธรรมดา
  `unwrap_untrusted` ใช้กับค่าที่ไม่ใช่ Untrusted = compile error;
  ใช้ค่า Untrusted กับ `set`/บวก/เทียบ = compile error
- ข้อเสนอถูกใช้แล้วเคลียร์ (ใช้ครั้งเดียว) — propose รอบใหม่ทับของเก่าที่ยังไม่ใช้ + นับว่าเขียนทับ
- ค่าปกติ (ไม่มาจาก AI) ต้องผ่าน guard ก่อน set เหมือนกัน ไม่มีข้อยกเว้น
- `ratelimits: <joint>: <ค่า><หน่วยของ joint>` ต่อจาก `limits:` (opt-in, ประกาศได้เฉพาะ joint ที่มีอยู่ ค่า finite > 0) — `guard` ปฏิเสธแบบ reject (ทางเดียวกันกับนอกช่วง: ไม่สั่ง joint นั้นรอบนั้น + hold + นับ rejects) ถ้า |ค่า − ค่าล่าสุดที่เคยผ่าน guard ของ joint นั้น| เกินเพดาน; ครั้งแรกที่ joint ยังไม่มีค่าเดิม = ผ่านเสมอ (ไม่มีอะไรให้เทียบ); ไม่ประกาศ `ratelimits` = ไม่จำกัดอัตราแบบเดิม
- think ห้าม `set`; reflex เรียก `ai(...)` = compile error; main เรียก `ai(...)` = compile error

## 7. Struct/ฟังก์ชันผู้ใช้และโครงสร้างควบคุม
`fn ชื่อ(พารามิเตอร์: ชนิด) -> ชนิด { ... }` ประกาศนอก robot หรือใน robot ก็ได้ (v0.1: ใน robot ก่อน reflex)
เรียกได้ทั้ง reflex/think ภายใต้ข้อห้ามของที่เรียก; `if/else` ได้; `for i in 0..<N` ได้ (N คงที่);
`while` ไม่มีขอบเขต = compile error ทุกที่
`print(<ค่า>)` — พิมพ์ค่าพร้อมหน่วยตามที่กำหนดในหัวข้อ 10 (ใช้สำหรับทดสอบ)

## 8. ไวยากรณ์ตัวอย่าง (normative — ชุดเดียว ใช้แทนทุกตัวอย่าง)
```hun
hun 0
robot arm1 {
  joints: shoulder: rad, elbow: rad, grip: m
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m
  hold: keep

  reflex control() -> rad {
    deadline 0.002s
    if present(sense force0) {
      if sense force0 > 8.0N { set shoulder = guard(0.0rad, shoulder) }
    }
    if present(proposal_shoulder) {
      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)
    }
    return 0.0rad
  }

  think plan() -> dimensionless {
    deadline 0.1s
    propose shoulder = ai("หยิบกล่อง")
    return 0.0
  }

  main {
    let target = 0.5rad
    set shoulder = guard(target, shoulder)
    print(1.0m / 0.5s)
  }
}
```
คำอธิบายไวยากรณ์: คำสั่งคั่นด้วยขึ้นบรรทัดใหม่หรือ `;` — ใช้ `;` ได้ทุกที่แทนขึ้นบรรทัด; `{ }` กำหนดขอบเขต;
คอมเมนต์ `//` ถึงจบ_list บรรทัด

## 9. ข้อผิดพลาด: compile error vs reject vs trap+HOLD (ตารางตัดสิน)
compile error (ระบุบรรทัด): หัวไฟล์ผิด, โครงผิดลำดับ, limits ไม่ครบ/หน่วยผิด, ขาด deadline,
หน่วยผสม, ใช้ Untrusted/ไม่ผ่าน guard กับ set, ai ผิดบริบท, sense ผิดบริบท, while ไม่มีขอบ,
ดัชนีลิเทอรัลเกินช่วง, ใช้ Missing นอก present, หารลิเทอรัลศูนย์
reject (ตอนรัน, ไปต่อ): guard เจอค่าบวก/ลบนอกช่วง หรือไม่ finite → ไม่สั่ง joint นั้นรอบนั้น ใช้ hold + นับ rejects
trap+HOLD (ตอนรัน, หยุดทั้งโปรแกรมแบบหัวข้อ 11): หารศูนย์ตอนรัน, i32 overflow, to_int ไม่ผ่าน,
ดัชนีตัวแปรเกินช่วง, overrun reflex 10 รอบติด

## 10. ผลลัพธ์ที่เครื่องพิมพ์ (print)
- ค่ามีหน่วย: พิมพ์ตัวเลขปัด 2 ตำแหน่ง + หน่วย เช่น `2.00m/s`
- ค่า dimensionless f64: ปัด 2 ตำแหน่ง เช่น `0.75`
- i32: ตัวเลขตรง ๆ; bool: `true`/`false`
- คำตัดสิน: ส่งออกเป็นข้อความตามหัวข้อ 9 เช่น `REJECT`, `TRAP`, `COMPILE_ERROR` (interpreter พิมพ์บรรทัดสุดท้ายแบบนี้เมื่อจบเพราะสาเหตุดังกล่าว)
- การสังเกต Missing / ค่าไม่ finite / ดัชนีเกินช่วง (B61: ช่องว่างที่วัดจากผู้เขียนใหม่ที่อ่าน SPEC อย่างเดียว — ข้อความนี้อธิบายเฉพาะพฤติกรรมเดิม ไม่เพิ่มไวยากรณ์):
  - **Missing ไม่มี token ให้พิมพ์**: สังเกตได้จากกิ่ง `else` ของ `present(...)` เท่านั้น เช่น `if present(sense f) { ... } else { print(999.0N) }` — ค่าในกิ่ง else คือค่าที่โปรแกรมเลือกเอง ไม่ใช่ token มาตรฐานของภาษา
  - **ค่าไม่ finite ไม่มี literal**: สร้างได้จากการคำนวณ (เช่น หารด้วยศูนย์ตอนรัน = trap หัวข้อ 9 ไม่ใช่ reject) ส่วนค่าไม่ finite ที่คำนวณได้แล้วไปเข้า `guard` = reject ตามหัวข้อ 6/9 — ไม่มีตัวอักษร `NaN`/`inf` เป็น literal ในภาษา
  - **ดัชนี**: ไวยากรณ์เดียวคือ `joint[i]` / `name[i]` (หัวข้อ 3); ดัชนี literal นอกช่วง = compile error, ดัชนีตัวแปรนอกช่วงตอนรัน = trap (หัวข้อ 9) — ไม่มี list literal `[a, b, c]` ในภาษา (ผู้เขียนครั้งแรกเดาแบบนี้แล้วพลาด — บันทึกไว้ที่ baseline-hun-b61/GUESS_NOTES.md)

## 11. นิยาม "หยุด" = HOLD (แก้ช่องว่าง v0)
- `hold: keep` (ค่าเริ่มต้น): มอเตอร์คงคำสั่งล่าสุดที่ **ผ่าน guard แล้ว** ไว้ — ไม่ตัดแรง ไม่ปล่อยของ
  ใช้เมื่อ: เซ็นเซอร์ Missing, guard reject, trap, overrun
  ("หยุด" ใน HUN ไม่ใช่ตัดเป็น 0 — หุ่นถือของอยู่จะไม่ทำของหล่นเพราะกลไกความปลอดภัย)
- `hold: zero`: ตั้งมอเตอร์เป็น 0 เมื่อเหตุการณ์ข้างต้น — robot ประกาศเองเท่านั้น ค่าเริ่มต้นคือ keep
- trap = หยุด loop ทั้งโปรแกรม แต่ทุก joint อยู่ในสถานะตาม `hold` (keep=ค้างท่าเดิม / zero=เป็น 0)
  พร้อมบันทึกเหตุผล+บรรทัด+จำนวน rejects/overruns สะสม

## 12. สิ่งที่ v0.1 ยังไม่ทำ (ขอบเขตขั้น 1)
Interpreter เท่านั้น, robot ตัวเดียว, ไม่มี GC (think arena ต่อรอบ — interpreter v0.1 จำลองด้วย
การคืนทั้งก้อนเมื่อจบรอบ think; reflex ห้ามสร้างโครงสร้างเติบโตตามหัวข้อ 5),
ขอบเขตการเชื่อถือโฮสต์ (R-ORI-2, 2026-12-13): โฮสต์ Rust/C เป็น trusted ในระดับ API — แต่สถานะมอเตอร์ที่สังเกตได้ (`Interp::motors_ref`) อ่านอย่างเดียวเสมอ; ทางเขียนมอเตอร์เดียวในโค้ดคือ `set ... = guard(...)` หลังตรวจ finite+limits+หน่วย (+ratelimits ถ้าประกาศ) — ไม่มี API ให้โฮสต์เขียนค่ามอเตอร์โดยตรง
เรียกไลบรารี C ยังไม่ทำในขั้น 1 (SPEC ระบุในขั้น 2), รหัสเครื่องและ MuJoCo ไม่ทำในขั้น 1
