# SELF-STUDY ขั้น 0 — งานควบคุมหุ่นเล็ก 10 ข้อ ใน Python และ Rust

เขียนและรันจริงทั้งหมดบนเครื่องนี้ (ห้ามอ้างผลที่ไม่ได้รัน — ผลดิบอยู่ใน
`self-study/results/py_first_run.txt` และ `rs_first_run.txt`)

## สภาพแวดล้อมที่ตรวจจริง

| เครื่องมือ | ครั้งแรก | หลังตั้งค่าในโปรเจกต์ (ไม่แตะระบบ) |
|---|---|---|
| Python | 3.14.9 (`python3`) | venv `.venv` ใน `ai-lang/` |
| MuJoCo | `ModuleNotFoundError` | ติดตั้งใน `.venv` ได้ `mujoco 4.1.0`; smoke test: โมเดล hinge 1 joint `mj_step` ผ่าน, `d.time=0.002` |
| Rust (เดิม) | ไม่มี (`rustc/cargo/rustup: command not found`, ไม่มี `~/.cargo`) | ติดตั้งในโปรเจกต์ `CARGO_HOME=.cargo RUSTUP_HOME=.rustup`: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1` |
| Rust MSVC | ลิงก์ไม่ได้: `link.exe failed … run with … install Visual Studio build tools` (และ `link.exe` ของ git-bash บัง MSVC) | จึงเปลี่ยน default เป็น `stable-x86_64-pc-windows-gnu` — คำสั่ง `fn main(){println!("hello rust")}` คอมไพล์+รันผ่าน (`hello rust`) |

ข้อสังเกตอื่น: `python3` คือ 3.14.9 แต่ `pip` ใน PATH ชี้คนละตัว (โน้ตสภาพแวดล้อม)
— จึงใช้ `.venv/Scripts/python -m pip` เสมอ ไม่ใช้ `pip` เปล่า

## ผลรัน 10 ข้อ (อ้างผลจริง)

ชนิดข้อผิดพลาดใช้ 4 ชนิด: **silent** (ผ่านเงียบแต่ผิด), **runtime-panic/raise**,
**compile-error**, และ **วัดเองได้แต่ภาษาไม่บังคับ**

| # | งาน | Python (ผลจริง) | Rust (ผลจริง) | ชนิด |
|---|---|---|---|---|
| 01 | มุม(rad)+เวลา(s) | `2.5` exit 0 | `2.5` exit 0 | silent ทั้งคู่ |
| 02 | หารด้วย dt=0 | `ZeroDivisionError` exit 1 | `inf` exit 0 | Py=runtime-raise, Rs=silent |
| 03 | คำสั่งมอเตอร์ overflow | `1000000000000000000000000000000` exit 0 | panic `attempt to add with overflow` exit 101 (debug) | Py=silent, Rs=runtime-panic |
| 04 | NaN เข้าเงื่อนไขความปลอดภัย | `x> False x<= False` exit 0 | `false false` | silent ทั้งคู่: ทุกเงื่อนไขเท็จ ตรวจปลอดภัยไม่ได้เลย |
| 05 | เซ็นเซอร์หาย (None) | `TypeError: unsupported operand … 'NoneType' and 'float'` exit 1 | panic ``called `Option::unwrap()` on a `None` value`` exit 101 | runtime พังทั้งคู่ (ช้า/ไม่ชัดเจน) |
| 06 | loop เกิน deadline 2ms | `elapsed=0.0123s … late=True` exit 0 (โปรแกรมไม่หยุดเอง) | `elapsed=638.1µs` (งานนี้เบากว่าใน Rust) | silent: ไม่มีใครบังคับ deadline ให้ |
| 07 | think เขียนทับ state ที่ reflex อ่าน | `1998.0` exit 0 | `1998` exit 0 (เตือน unused เท่านั้น) | silent ทั้งคู่ |
| 08 | joint index เกินช่วง `[5]` จาก 3 ตัว | `IndexError: list index out of range` exit 1 | compile error `index out of bounds: length is 3 but index is 5` | Py=runtime, Rs=compile (เฉพาะ index คงที่) |
| 09 | แปลง float→int ตัดเศษ 0.9 | `0` exit 0 | `0` exit 0 (`as` ต้องเขียนเองแต่ยังเงียบ) | silent ทั้งคู่ |
| 10 | ผล AI `999.0` สั่งมอเตอร์ตรง ๆ | `motor 999.0` exit 0 | `motor 999` exit 0 | silent ทั้งคู่ — ไม่มีด่านความปลอดภัยในตัว |

## บทเรียน (ใช้เขียน SPEC v0 ต่อทันที)

1. **หน่วยไม่มีในตัวทั้งสองภาษา** (ข้อ 01) → HUN ต้องมีหน่วยเป็นชนิด ไม่ใช่คอมเมนต์
2. **หารศูนย์ไม่แน่นอนตามภาษา** (ข้อ 02: raise vs inf) → HUN ต้องกำหนดพฤติกรรมเดียว: trap หยุดปลอดภัย
3. **overflow เงียบหรือ panic ขึ้นกับ mode** (ข้อ 03) → HUN: จำนวนเต็มกว้างคงที่ overflow = trap ห้าม wrap เงียบ
4. **NaN ทำให้เงื่อนไขความปลอดภัยใช้ไม่ได้** (ข้อ 04) → HUN: ค่าที่จะไปมอเตอร์/ด่านปลอดภัยต้อง finite ก่อนเสมอ
5. **เซ็นเซอร์หายต้องเป็นค่าที่ต้องจัดการ** ไม่ใช่ None/unwrap (ข้อ 05) → HUN: `read` คืน `Value | Missing`
6. **deadline ไม่มีใครบังคับ** (ข้อ 06) → HUN: reflex ประกาศ deadline และ runtime วัด+นับ overrun (v0 บน Windows ไม่ใช่ hard-RT — บอกตามจริงใน SPEC)
7. **state ร่วมแก้เงียบ** (ข้อ 07) → HUN: think ห้ามเขียน state ของ reflex; สื่อสารผ่าน proposal เท่านั้น
8. **index คงที่ควรพังที่ compile** (ข้อ 08) → HUN: literal เกินขอบ = compile error; dynamic = trap ตอนรัน
9. **ตัดเศษ float→int เงียบ** (ข้อ 09) → HUN: ห้ามแปลงอัตโนมัติ; ต้องใช้ฟังก์ชันชัดแจ้งที่ตรวจเศษ/non-finite
10. **AI สั่งมอเตอร์ตรงได้ในทั้งสองภาษา** (ข้อ 10) → หัวใจของ HUN: ผล AI เป็น `Untrusted` ไปมอเตอร์ไม่ได้ ต้องผ่าน `guard` ก่อนเท่านั้น (ข้อห้ามเปลี่ยนของโครงการ)

สรุปเชิงปริมาณจากผลรันจริง: Python silent 7/10, Rust silent 6/10,
Rust จับที่ compile ได้เพียง 1/10 (ข้อ 08 เฉพาะ index คงที่) — ไม่มีการอ้างว่าภาษาใดดีกว่า
นอกเหนือตัวเลขนี้
