# AUTHOR_GUIDE — คู่มือผู้เขียน HUN (อ่าน SPEC.md ประกอบ)

คู่มือนี้บอกวิธีเขียนโปรแกรมที่คอมไพล์และรันถูกตั้งแต่ครั้งแรก ไม่ใช่ข้อกำหนดของภาษา
ข้อกำหนดที่ตัดสินทุกอย่างอยู่ใน `SPEC.md` — ถ้าคู่มือกับ SPEC ขัดกัน SPEC ชนะและให้แจ้งเจ้าของโครงการ

ทุกตัวอย่างในคู่มือนี้ถูก `tests/author_guide_examples.rs` รันผ่าน binary จริง
(ตัวอย่างที่อยู่ในกล่อง ` ```hun ` จะถูกดึงไปรันอัตโนมัติกับ `--json` ตามที่ระบุใต้ตัวอย่าง)

## 1. รันโปรแกรมและแฟล็ก CLI

```
hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json] [--check] [--fmt] [--compile OUT.rs]
hun --help | --version
```

exit code: `0` = ok, `2` = compile_error, `3` = reject อย่างน้อยหนึ่งครั้งในรันนี้, `4` = trap, `64` = usage ผิด, `66` = อ่านไฟล์ไม่ได้

| แฟล็ก | ความหมาย | ตัวอย่าง |
|---|---|---|
| `--rounds N` | จำนวนรอบ think→reflex หลัง `main` (ค่าเริ่มต้น 1; `0` = รันแค่ main) | `--rounds 3` |
| `--sensor NAME=VALUE` | เซ็นเซอร์ชื่อ NAME มีค่าตาม VALUE (ตัวเลขเปล่า ๆ ไม่มีหน่วย; `nan`/`inf` ใช้ได้) ซ้ำได้ | `--sensor force0=9.5` |
| `--ai JOINT=VALUE` | ข้อเสนอ AI ให้ joint นั้น (ตัวเลขเปล่า ๆ; ใส่ซ้ำ JOINT เดิม = อันหลังสุดชนะ) | `--ai shoulder=0.5` |
| `--json` | พิมพ์ JSON บรรทัดเดียว schema v1 แทนข้อความ (exit code เดิม) | `--json` |
| `--check` | ตรวจอย่างเดียว (parse + HIR gate) ไม่รันโปรแกรม; ผ่านพิมพ์ `CHECK OK` rc 0, ไม่ผ่าน `COMPILE_ERROR` rc 2 | `--check` |
| `--fmt` | พิมพ์โปรแกรมใหม่ในรูปแบบมาตรฐาน ไม่รัน ไม่ gate นอกเหนือ parse | `--fmt` |
| `--compile OUT.rs` | แปลงเป็น Rust (std only) เขียนไฟล์ OUT.rs; โปรแกรมผิดนอก slice = compile_error rc 2 | `--compile out.rs` |
| `--help`, `-h` / `--version`, `-V` | พิมพ์ช่วยเหลือ/เวอร์ชันแล้วจบ | |

ค่าผิดของ `--sensor`/`--ai`/`--rounds` (ไม่มี `=`, ค่าว่าง, ตัวอักษรปน, `1e999`) = **usage error rc 64** เสมอ
ไม่มีการทิ้งค่าเงียบ ๆ — ค่าที่หายเงียบจะแยกไม่ออกจาก "เซ็นเซอร์ไม่มีค่า" (Missing) ซึ่งเป็นอันตราย

JSON (schema v1) มีฟิลด์: `outcome` (`ok|reject|trap|compile_error`), `lines` (บรรทัดที่ `print`), `motors` (joint → `"0.50rad"`), `rejects`, `overruns`, `trap` (ข้อความหรือ null), `hold` (หลักฐาน HOLD), `error` (ข้อความ compile error หรือ null)

โหมดข้อความ (ไม่มี `--json`): พิมพ์ `lines` แล้วบรรทัดสุดท้ายเป็น `OK`/`REJECT`/`TRAP`/`COMPILE_ERROR`
ถ้าโปรแกรมไม่พิมพ์อะไรเลยและจบ ok จะพิมพ์สถานะมอเตอร์แทน เรียงตามลำดับที่ประกาศใน `joints:` เสมอ (D35.7)

ไฟล์ต้องเป็น UTF-8 บรรทัดแรก `hun 0` — ไฟล์ที่มี BOM (เช่นบันทึกด้วย PowerShell 5.1) ใช้ได้ (D35.1)

## 2. สายคำสั่งมอเตอร์ที่ถูกต้อง (ท่องให้ขึ้นใจ)

คำสั่งมอเตอร์มีทางเดียว: `set <joint> = guard(<ค่า>, <joint>)` ค่าปกติหรือค่าจาก AI ต้องผ่าน guard เสมอ ไม่มีข้อยกเว้น

ค่าจาก AI ทำตามสายนี้เท่านั้น: `propose` (ใน think) → `present(proposal_<joint>)` → `unwrap_untrusted` → (เทียบ/เช็กช่วงได้) → `guard` → `set`

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    if present(proposal_shoulder) {
      let raw = unwrap_untrusted(proposal_shoulder)
      if raw >= -1.0rad && raw <= 1.0rad {
        set shoulder = guard(raw, shoulder)
      } else { print("OUT_OF_RANGE") }
    } else { print("NO_PROPOSAL") }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    propose shoulder = ai("หยิบกล่อง")
    return 0.0
  }
  main { print(0) }
}
```
RUN: --ai shoulder=0.5

รันด้วย `--ai shoulder=0.5 --json` ได้ outcome `ok` และ `motors.shoulder = "0.50rad"`; `--ai shoulder=2.0` ได้ `OUT_OF_RANGE` และมอเตอร์ไม่ขยับ (โปรแกรมเช็กช่วงเองก่อน guard — เทียบ proposal กับค่าปกติดังนี้ได้ตั้งแต่ D35.2)

กฎที่พลาดบ่อยสุดจากสายนี้:
- `guard(999.0rad, shoulder)` ไม่ใช่ clip: guard **reject** (มอเตอร์ไม่ขยับรอบนั้น + นับ rejects + outcome ระดับรันเป็น reject แม้ fallback ด้วยค่าถูกในภายหลัง) โปรแกรมที่ต้องการ outcome `ok` ต้องไม่ก่อ reject เลย (SPEC §9)
- ค่าที่ unwrap จาก proposal ของข้อต่อ A ใช้กับ `set B` ไม่ได้ **แม้หน่วยเดียวกัน** (compile error) — provenance ผูกกับ joint ต้นทาง (SPEC §6/D21)
- `unwrap_untrusted` นอก `present(...)` = compile error (ไม่ใช่ trap) และใช้ใน user fn ไม่ได้เลย
- ค่าที่อาจ Missing (เซ็นเซอร์/ข้อเสนอ/ค่าปัจจุบันของข้อต่อ) ใช้ได้เฉพาะในกิ่ง `present(...)` เท่านั้น

## 3. เซ็นเซอร์และค่าที่อาจ Missing

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    if present(sense force0) {
      if sense force0 > 8.0N { set shoulder = guard(0.0rad, shoulder) }
    } else { print("NO_SENSOR") }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main { print(0) }
}
```
RUN: --sensor force0=9.0

รันด้วย `--sensor force0=9.0 --json` ได้ outcome `ok`; ไม่ใส่เซ็นเซอร์ได้กิ่ง `NO_SENSOR` (ไม่ใช่ trap, ไม่ใช่ 0.0 ปลอม)

- `sense <เซ็นเซอร์>` อ่านได้เฉพาะใน reflex และใช้ค่าได้ในกิ่ง `present(sense ...)` เท่านั้น (อ่านซ้ำในกิ่งเดียวกันได้)
- ค่าที่อาจ Missing ใช้กับ `let`/`+`/`เทียบ`/`guard`/`print` ตรง ๆ ไม่ได้ — compile error ทุกจุด (D35.5)
- เซ็นเซอร์ Missing ที่ reflex แตะในรอบนั้น: reflex รันจนจบ แล้วใช้ `hold` ของ robot กับรอบนั้น (SPEC §4/§11)

## 4. อ่านค่าปัจจุบันของข้อต่อ

ชื่อ joint อ่านเป็นค่าปัจจุบันที่ guard อนุมัติล่าสุดได้ แต่ก่อน guard สำเร็จครั้งแรก joint นั้นยังไม่มีค่า (Missing) — ใช้ภายใต้ `present(<joint>)` เท่านั้น และ gate เป็น compile-time: ถึงจะ `set` ไปแล้วในบล็อกเดียวกัน ก็ยังต้องครอบด้วย `present(<joint>)` ก่อนอ่าน (เหมือนเซ็นเซอร์)

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    set shoulder = guard(0.5rad, shoulder)
    if present(shoulder) { print(shoulder) } else { print("UNSET") }
  }
}
```
RUN:

รัน (ไม่มีแฟล็กเสริมเสมอ `--json`) ได้บรรทัด `0.50rad` ลบ `set` ออกได้ `UNSET` — guard ที่ถูก reject ไม่สร้างค่าปัจจุบันเหมือนกัน

## 5. หน่วยและการแปลงหน่วยที่ตรวจได้

หน่วยพื้นฐาน: `rad m s N kg` + dimensionless; หน่วยประกอบ: `m/s rad/s J m/s2 kg/s N/s rad/s2` (ตารางคูณ/หารใน SPEC §3)
บวก/ลบต้องหน่วยเดียวกัน คูณ/หารตามมิติฟิสิกส์เท่านั้น (เช่น `m/s × s = m`, `N × m = J`) คู่นอกตาราง = compile error

งานหุ่นที่พบบ่อย:
- องศา→rad: เขียนลิเทอรัล `90.0deg` หรือประกาศเซ็นเซอร์/joint หน่วย deg ได้ แล้วแปลงด้วย `to_rad(...)` เท่านั้น
- มม.→m: `150.0mm` → `to_m(...)`; กลับด้านใช้ `to_deg(...)` / `to_mm(...)`
- `deg` กับ `rad` เป็นคนละชนิด: บวกกันตรง ๆ ไม่ได้ (compile error) — ต้องแปลงก่อน ห้ามติดป้ายหน่วยผิด
- อัตรา×เวลา: `1.5rad/s * 2.0s` = `3.00rad` ได้เลยตามตารางเดิม ไม่ต้องแปลงอะไร

```hun
hun 0
robot arm1 {
  joints: shoulder: rad, grip: m
  sensors: extdeg: deg, extmm: mm
  limits: shoulder: -3.14159rad..3.14159rad, grip: 0.0m..0.08m
  reflex control() -> rad {
    deadline 0.002s
    if present(sense extdeg) { set shoulder = guard(to_rad(sense extdeg), shoulder) }
    if present(sense extmm) { print(to_m(sense extmm)) }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    print(to_rad(180.0deg), to_m(150.0mm), 1.5rad/s * 2.0s)
  }
}
```
RUN: --sensor extdeg=90

`--json` (ไม่ใส่เซ็นเซอร์) ได้ lines = `["3.14rad 0.15m 3.00rad"]`; ใส่ `--sensor extdeg=90` ได้ `motors.shoulder = "1.57rad"`

ตัวแปลงรับเฉพาะหน่วยต้นทางเป๊ะ (`to_rad` รับ deg เท่านั้น) ผิดหน่วย = compile error พร้อม hint บอกวิธีแก้

## 6. NaN / inf และ `isfinite(...)`

- ลิเทอรัล `NaNrad`, `infrad` (ต่อท้ายหน่วยแบบตัวเลข) มีไว้ให้ค่าดังกล่าวไปถึง `guard` แล้วถูก **reject** ที่นั่น
- ค่าไม่ finite ที่เกิดจากการคำนวณเองก็ไหลไปถึง guard และ reject เหมือนกัน ไม่ใช่ trap (trap มีไว้สำหรับหารศูนย์ตอนรัน, overflow, `to_int` ไม่ผ่าน, overrun 10 รอบติด)
- การเทียบกับ NaN เป็นไปตาม IEEE: `> < >= <= ==` กับ NaN = `false` หมด, `!=` = `true` — อย่าเขียนตรรกะความปลอดภัยที่พึ่งผลเทียบกับ NaN โดยไม่คิด
- `isfinite(x)` คืน false ให้ NaN และ ±inf, true ให้ค่าจำกัดทุกหน่วยและ i32 ทุกตัว; ใช้เช็กก่อน guard ได้ แต่ **แทน guard ไม่ได้** — `set` ยังต้องผ่าน guard เสมอ

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    let n = NaNrad
    print(isfinite(n), isfinite(1.0rad), n > 1.0rad, n != 1.0rad)
    set shoulder = guard(n + 1.0rad, shoulder)
    if guarded_ok(shoulder) { print("MOTOR") } else { print("NOP") }
  }
}
```
RUN:

รันได้ lines = `["false true false true", "NOP"]` และ outcome `reject` (guard ปฏิเสธ NaN) — มอเตอร์ไม่ขยับ

## 7. ตัวดำเนินการเปรียบเทียบ

มี `>` `<` `>=` `<=` `==` `!=` (และ `&&` `||`) — ไม่มีตัวอื่น
เงื่อนไขฝั่งซ้าย/ขวาต้องชนิดและหน่วยตรงกัน ค่าที่ unwrap แล้วเทียบกับค่าปกติหน่วยเดียวกันได้ทั้งสองฝั่ง (`raw > 0.5rad` และ `0.5rad < raw`) และเทียบ proposal กับ proposal ได้เฉพาะข้อต่อเดียวกันเท่านั้น

## 8. ข้อผิดพลาดที่พบบ่อย (ข้อความจริงจาก binary)

| อาการ | ข้อความตัวอย่าง | วิธีแก้ |
|---|---|---|
| เทียบคนละหน่วย/คนละข้อต่อ | `comparison '>' needs matching types, got F64P("rad", "shoulder") and F64("m") [hint: convert with to_rad/to_m/to_deg/to_mm ...]` | แปลงหน่วยด้วยตัวแปลงให้ตรงกันก่อนเทียบ; proposal เทียบได้เฉพาะค่าของ joint ตัวเอง |
| ใช้ค่าที่อาจ Missing ตรง ๆ | `possibly-Missing value on left of '+': check present() first` / `before first guard` แบบ print: `cannot print a possibly-Missing value: check present(...) first` | ครอบด้วย `if present(...) { ... }` |
| `set` ไม่ผ่าน guard | `set needs Guarded<T> from guard(...), got ... [hint: route the value through guard(...)]` | `set <joint> = guard(<ค่า>, <joint>)` |
| guard หน่วยผิด | `unit mismatch: value is "m" but joint 'shoulder' is "rad" [hint: fix the value to carry unit rad ...]` | แก้หน่วยค่าหรือแปลงด้วย `to_rad`/`to_m` |
| ขาด deadline | `must start with deadline ... [hint: add deadline 0.002s ...]` | คำสั่งแรกใน reflex/think คือ `deadline 0.002s` |
| ชื่อไม่รู้จัก | `unknown variable 'x' [hint: declare it with let ...]` | ประกาศด้วย `let` ก่อนใช้ หรือแก้ตัวสะกด |
| เรียกฟังก์ชันไม่รู้จัก | `unknown call 'x' [hint: call only declared fns/builtins ...]` | ใช้ builtin ที่รู้จักหรือประกาศ `fn` |
| โปรแกรมเกินขีดที่ guard | outcome `reject` ไม่ใช่ error: เช็กด้วย `guarded_ok(<joint>)` หลัง `set` | เช็กช่วงก่อน guard (เทียบ proposal ได้แล้ว) หรือยอมรับ reject + `hold` |

รูปแบบรายงานผล guard ที่ถูกต้อง (พิมพ์จากเงื่อนไขจริง ไม่พิมพ์ token ลอย ๆ):

```hun
set shoulder = guard(999.0rad, shoulder)
if guarded_ok(shoulder) { print("OK") } else { print("REJECT") }
```
(สองบรรทัดนี้เป็นประโยค ไม่ใช่โปรแกรมเต็ม — ตัวอย่างที่รันได้จริงอยู่ใน SPEC §6)

## 8b. set ข้อต่อเดียวกันซ้ำในรอบเดียว (D41)

ในรอบควบคุมเดียวกัน (รวม `main` เป็นรอบที่ 0) การ `set` ข้อต่อเดิมซ้ำด้วยค่าที่เปลี่ยนไป
จะถูกบันทึกใน `reject_reasons` เสมอ (บรรทัด `MULTI_SET …`) — ไม่เงียบอีกต่อไป
ลำดับ plain ที่ตั้งใจ (เช่น probe ของ ratelimit) ยังคงพฤติกรรมเดิมคือค่าล่าสุดชนะ
แต่ถ้าต้นทางไขว้กัน (คำสั่งแรกมาจาก AI หรือคำสั่งที่สองเป็นค่า AI ที่อ่านกลับ) คำสั่งที่สอง
จะถูก reject และคำสั่งแรกชนะ ถ้าต้องการลำดับหลายจุด ให้คำนวณค่าที่จะสั่งไว้ก่อน
แล้ว `set` ครั้งเดียวต่อรอบ (หรือกระจายไปคนละรอบ)
เหตุผลของ reject ทุกครั้งดูได้จากฟิลด์ `reject_reasons` ใน `--json` หรือบรรทัด `REJECT_REASON …`
ในโหมดข้อความ; ค่ามอเตอร์เต็มความละเอียดอยู่ในฟิลด์ `motors_exact` (เช่น `0.0527m`)
ส่วน `motors` ยังคงรูปแบบ 2 ตำแหน่งเดิมเสมอ
ค่า AI ห้ามส่งผ่านฟังก์ชันผู้ใช้ (provenance จะหาย) — ข้อความ error จะมี `[hint:]` บอกวิธี inline
ที่จุด guard เช่น `guard(raw * 2.0, จอยต์)` แทนการเรียก `fn` ช่วยสเกลค่า

### หนึ่ง proposal ใช้สั่งมอเตอร์ได้ครั้งเดียว (D42)

```hun
set elbow = guard(o + 0.0rad, elbow)
set elbow = guard(o + 0.2rad, elbow)   // ผิด: o คือค่า AI เดียวกันที่สั่งไปแล้ว
```

ค่าที่ `unwrap_untrusted` แล้วสั่งมอเตอร์ด้วย guard สำเร็จครั้งหนึ่งแล้ว
จะใช้ guard ซ้ำไม่ได้แม้จะเป็นข้อต่อเดียวกันและค่าต่างกัน — ครั้งที่สองถูก
reject ด้วยเหตุผล `already spent … consume once per proposal [hint: …]`
ใน `reject_reasons` (ไม่ใช่ข้อความเรื่องข้อต่ออื่น) วิธีที่ถูก: คำนวณค่าที่จะสั่ง
ครั้งสุดท้ายไว้ก่อนแล้ว `set` ครั้งเดียวจาก proposal นั้น หรือรอ proposal ใหม่
รอบถัดไปก่อนสั่งจุดถัดไป (หนึ่ง proposal ต่อรอบ) ลำดับ plain ที่ไม่มาจาก AI
ยังทำแบบ multi-set (§8b ข้างบน) ได้ตามเดิม

## 9. โครงโปรแกรมขั้นต่ำที่ถูก

`hun 0` → `robot <ชื่อ> { joints: ... [sensors: ...] limits: ... [ratelimits: ...] [hold: keep|zero] [fn ...] reflex ... think ... main }`
ลำดับนี้บังคับ ผิดลำดับ = compile error; limits ต้องครบทุก joint และหน่วยตรง joint; reflex/think คำสั่งแรกคือ deadline;
`while` ไม่มีขอบเขตใช้ไม่ได้ ใช้ `for i in A..<B` (ขอบเป็นจำนวนเต็มคงที่)
