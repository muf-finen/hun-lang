# Phase 0 — Repository Audit + Android Architecture RFC สำหรับ HUN (docs only)

สถานะ: **เอกสาร Phase 0 เท่านั้น — ยังไม่มีโค้ด Android, ยังไม่มีการเปลี่ยนพฤติกรรมผลิตภัณฑ์**
สาขาที่ตรวจ: `hermes/long-term` ที่ `f663c62` (D47) · เวอร์ชันใน `Cargo.toml`: `hun-interp 0.6.2`
วันที่ตรวจ: 2026-12-16 · วิธีตรวจ: อ่านซอร์ส/เอกสารจริง + คำสั่ง read-only (git status, wc, grep, ls) — ไม่ได้รัน `cargo test`/`gate.cmd` ซ้ำในรอบนี้

หลักฐานที่อ้างในเอกสารนี้ใช้รหัสสถานะเดียวกับ `forensic-readonly-audit`:

- **VERIFIED** — มีหลักฐานตรงจากไฟล์/คำสั่งที่ตรวจในรอบนี้
- **PARTIALLY VERIFIED** — มีหลักฐานบางส่วน พฤติกรรมยังไม่ได้พิสูจน์ครบ
- **UNKNOWN** — หลักฐานไม่พอ ห้ามสรุป
- **NOT IMPLEMENTED** — ค้นแล้วไม่พบ implementation

---

## ส่วนที่ 1 — Repository Audit

### 1.1 HUN คืออะไร และโหลดที่สันนิษฐาน

HUN (หุ่น) เป็นภาษาโปรแกรมเชิงความปลอดภัยสำหรับสมองของหุ่นยนต์/AI สร้างใหม่ทั้งภาษาใน Rust (stdlib ล้วน ไม่ใช้ LLVM) โดยมีแกนคือ **ทุกคำสั่งมอเตอร์ต้องผ่าน `guard()`** ที่ตรวจ finite + หน่วย + limits + ratelimits และผล AI เป็น `Untrusted` ต้องผ่าน `propose → present → unwrap_untrusted → guard → set` เท่านั้น (`AGENTS.md` invariants 1–8, `SPEC.md` §6, `SAFETY_CONTRACT.md` S1–S15) — **VERIFIED** จาก `README.md`, `AGENTS.md:13-21`, `SPEC.md` §6/§12

โหลดที่สันนิษฐานในการ audit นี้: interpreter บนเครื่องโฮสต์ทั่วไป (Windows/Linux/macOS) สำหรับงานควบคุมรอบสั้น ๆ ในจำลอง (MuJoCo demo) ไม่ใช่ hard real-time และไม่ใช่ hardware จริง

### 1.2 โครงสร้าง repo (VERIFIED)

| ชั้น | ไฟล์ | หน้าที่ |
|---|---|---|
| Lexer | `src/lexer.rs` (195 บรรทัด) | แยก token รวมถึงหน่วย/ลิเทอรัล |
| Parser | `src/parser.rs` (711) | สร้าง AST (`Robot`, `Func`, `Program`); `parse()` ที่ `parser.rs:435`, `format_program()` ที่ `:571` |
| Checker / Interpreter | `src/checker.rs` (1616) | ตรวจชนิด/หน่วย/provenance; `Interp` runtime อยู่ที่ไฟล์เดียวกัน; trait `AiProvider` ที่ `checker.rs:785` |
| HIR gate | `src/hir.rs` (1679) | ตัวตรวจ effect ตัวเดียวที่ gate การรัน (`lower()` ที่ `:1322`, `effect_violations()` ที่ `:182`) |
| Transpiler (M5 slice 1) | `src/codegen.rs` (851) | แปลง `.hun → Rust` (std only) ให้ `rustc` คอมไพล์; ต้องตรง interpreter แบบ byte-identical บน corpus |
| Core library | `src/lib.rs` (3020) | `Outcome`, `run_source()`, `run_source_with_provider()`, `Session` (`lib.rs:334`); unit tests ฝังอยู่ในไฟล์นี้ |
| CLI | `src/main.rs` (350) | binary `hun-interp` |
| C ABI | `src/ffi.rs` (376) + `include/hun.h` (49) | `hun_run_json`, `hun_free_string`, `hun_exit_code_for_outcome`, `hun_session_open/step/close` |

รวมซอร์สหลัก 8,847 บรรทัด (8 ไฟล์ใน `src/` + header) — **VERIFIED** จาก `wc -l`

`Cargo.toml`: `version = "0.6.2"`, `edition = "2021"`, `crate-type = ["rlib", "cdylib"]`, **ไม่มี `[dependencies]`** — **VERIFIED**

### 1.3 เส้นทางรันและขอบเขตการเชื่อถือโฮสต์ (VERIFIED)

1. Synchronous path: `lexer → parser → HIR gate (lower + effect_violations) → interpreter` โปรแกรมที่ไม่ผ่าน HIR gate ไม่ถูกรัน (`README.md` Architecture, `src/lib.rs` `Session::open`)
2. AI path: `propose <joint> = ai("…")` ใน `think` เท่านั้น → `present(proposal_<joint>)` ใน reflex → `unwrap_untrusted` → `guard` → `set` ค่าที่ unwrap แล้วผูกกับ joint ต้นทางตลอด ข้าม joint = compile error (runtime เป็น reject backstop) และ **consume-once** ไม่ผ่อน: หนึ่ง episode สั่งได้ครั้งเดียวต่อ proposal การใช้ซ้ำ = reject เหตุผล spent-episode พร้อม hint (D42, `SPEC.md` §6)
3. ไม่มี provider = proposal เป็น `Missing` ไม่ใช่ `0.0` (D17); โฮสต์ Rust เสียบผู้ตอบเองผ่าน `AiProvider { fn propose(&mut self, joint, prompt) -> Option<f64> }` (`checker.rs:785-793`) โดยค่าที่คืนมายังเข้าเฉพาะช่อง proposal เป็น `Untrusted` — **ไม่มี key/HTTP/โมเดลสำเร็จรูปใน repo** (`SAFETY_CONTRACT.md` N7, `SPEC.md` §12)
4. ขอบเขตการเชื่อถือ: โฮสต์ใน process เดียวกันถือว่าเชื่อถือได้ในระดับ API (ไม่ใช่ sandbox — อ่านสถานะมอเตอร์ได้อย่างเดียว เขียนมอเตอร์โดยตรงผ่าน public API ไม่ได้; นิยามใน `SPEC.md` §12 และ `SAFETY_CONTRACT.md` N3)

### 1.4 Session API — จุดที่ Android ต้องใช้ (VERIFIED)

`Session` คือกลไก stateful ที่คงสถานะความปลอดภัยข้ามรอบควบคุม (D40):

- `Session::open(src, seeds, sensors)` (`lib.rs:346`): parse + HIR gate **ครั้งเดียว** แล้ว spawn worker thread ถาวรชื่อ `hun-session` ขนาด stack `64 MiB` (`lib.rs:384-390`) — ถ้า HIR มี violation จะคืน `(None, Some(msg))` ทันที ไม่เปิด half-session
- Seed เป็นเงื่อนไขบังคับ: joint ที่มี `ratelimits:` ทุกตัวต้องมี seed จากสถานะจริง ค่า finite และ**อยู่ใน `[lo, hi]` ของ limits** — ไม่มี seed = ปฏิเสธการเปิด (ไม่คิดเป็น 0 เอง) และ seed นอก limits (เช่น `100rad` กับ ±3rad) ถูกปฏิเสธตอนเปิดพร้อมเหตุผล (D42)
- `Session::step(ai, sensors)` (`lib.rs:400`): รันหนึ่งรอบ (think+reflex) ด้วย map ของรอบนั้น สถานะทั้งหมด (motors, rate anchor/path travel, hold, motor_origin, spent/consume sets, proposals, ตัวนับ overrun) คงอยู่ข้าม step; worker ตายกลางคัน = คืน `trap` JSON `"session worker gone"` ไม่ crash โฮสต์
- หลัง trap session **ล็อก**: step ถัดไปคืน trapped snapshot โดยไม่รันและไม่ขยับมอเตอร์
- `Session::motors()` อ่านค่ามอเตอร์ปัจจุบันเป็น snapshot แยกตัว แก้คืนไม่ได้; `close()` ส่งคำสั่งปิดและ join worker

C ABI คู่กันใน `include/hun.h` / `src/ffi.rs`: `hun_session_open` (คืน `NULL` เมื่อ seed ไม่ผ่าน — ตรงกับ Rust), `hun_session_step` (handle ไม่รู้จัก/ปิดแล้ว/ปลอม = trap JSON ไม่ crash; handle เป็น `(slot << 32) | generation` ตรวจกับ registry กลางทุกครั้งก่อน deref — `ffi.rs` SessionRegistry), `hun_session_close` (NULL-safe, idempotent)

ตรงข้ามกัน `hun_run_json` / `run_source` เป็น **stateless ต่อการเรียก** (เริ่มเย็นทุกครั้ง) — ใช้เป็นขอบเขต rate ข้ามการเรียกไม่ได้ (`SAFETY_CONTRACT.md` N8, `SPEC.md` §12)

### 1.5 Transpiler และ CLI (VERIFIED)

- `--compile` รับเฉพาะโปรแกรมที่ผ่าน HIR gate เดียวกับ interpreter; โปรแกรมที่ compile_error ใน interpreter ต้องเป็น compile_error เดียวกันในตัวคอมไพล์ (outcome + exit code ตรงกัน)
- Differential corpus ที่ `tests/m5_diff.rs` อ้าง: `examples/` (7 ไฟล์) + `safety-tests/danger` (20) + `safety-tests/safe` (10) + `safety-tests-v2/danger` (20) + `safety-tests-v2/safe` (10) + `adversarial/` ชุดต่าง ๆ รวม **177 ไฟล์ `.hun`** — **VERIFIED** จาก `find … | wc -l` รอบนี้; ตัวเลข 177 ตรงกับที่บันทึกใน `DECISIONS.md` D34/SAFETY S14 แต่จำนวนไฟล์ที่ *รันเทียบจริงในรอบนี้* ไม่ได้ยืนยันแยก (ดูข้อ 1.8)
- เทียบด้วย `--json` schema v1 ทุกฟิลด์ byte-strict ยกเว้น `overruns` (wall-clock counter) ที่ normalize ทั้งสองฝั่ง; เคสอนุกรม `serial_deadline_*` ปัก `overruns` แบบตรง ๆ ในเคสที่ตัดสินได้ (D43/D46) — `motors_exact` และ `reject_reasons` ยัง strict ไม่ถูกแตะต้องใน normalization

### 1.6 ข้อจำกัดที่ยืนยันแล้ว (VERIFIED จาก `KNOWN_ISSUES.md` + `SAFETY_CONTRACT.md`)

- **Deadline เป็น wall-clock ไม่ใช่ hard real-time** (N4): overrun ติดต่อกัน 10 รอบใน reflex → trap+HOLD; think overrun นับอย่างเดียวไม่ trap (D16)
- **First move ของ joint ที่ยังไม่เคยถูกสั่งไม่ติด ratelimit** (N1) — ต้องพึ่ง limits ของ joint เอง อย่าพึ่ง ratelimits อย่างเดียว
- **ดัชนี `name[i]` ยังใช้ไม่ได้** — lexer ไม่รับ `[` `]` (fail-closed เป็น compile error, `KNOWN_ISSUES.md`)
- **โฮสต์ใน process เดียวกันเชื่อถือได้** (N3) — สัญญาคือ “ไม่มีทางลัดใน public API” ไม่ใช่ sandbox
- **ไม่มี e-stop / watchdog / torque limit ใน repo** (N4) — อุปกรณ์จริงต้องมีเองภายนอก
- **Multi-robot, เรียก C library จาก HUN, provider ภายนอก** ยังไม่มีใน repo (N7)

### 1.7 สถานะ milestone (VERIFIED จาก `ROADMAP.md`)

| Milestone | สถานะ | หมายเหตุ |
|---|---|---|
| M1 Language foundation | ผ่านระดับ interpreter | parser/checker/interpreter มี test |
| M2 Safety + effect system | ผ่านระดับ interpreter | invariants 1–8 มี test (K-01 ปิดแล้ว) |
| M3 AI-native | ผ่าน | ชุดสอบที่ 4: HUN 20/20 = Python 20/20 บนโจทย์ใหม่ (D30) |
| M4 Learning/evolution | วงจรแรกวัดแล้ว 5/5 killed | |
| M5 Native compiler | slice 1 ผ่าน | transpiler `.hun → Rust`, ยังไม่ครบทั้งภาษา |
| M6 AI brain | **เกณฑ์อนุมัติแล้ว ยังไม่มีโค้ด** | `docs/M6_MEASUREMENT_CRITERIA.md` (D46) — perception/memory/planning ยังไม่เริ่มโค้ด |
| M7 Robotics simulation | มี demo | MuJoCo pick (`demo/mujoco_pick*.py`) |
| M8 Advanced robotics | ยังไม่เริ่ม | |
| M9 Self-evolving | ยังไม่เริ่ม | |

เส้นทาง model-capable 5 ขั้น (FFI โมเดลส่งออก → tensor → autodiff/JEPA → GPU kernels → world model ผ่าน `ai()`) เป็น**ร่างเกณฑ์รอเจ้าของอนุมัติ** (`docs/MODEL_PATH_CRITERIA.md`, D47) — ยังไม่มีโค้ด tensor/autodiff/GPU/world-model ใด ๆ ใน repo — **VERIFIED**

### 1.8 ช่องว่างและข้อสังเกตของ audit (สำคัญ — อ่านก่อนสรุป)

ข้อต่อไปนี้เป็นข้อจำกัดของ audit รอบนี้เอง ไม่ใช่ข้อบกพร่องของโค้ดที่พบ:

1. **ไม่ได้รัน gate/เทสต์ในรอบนี้** — ไม่ได้ยืนยันว่า `cargo test` หรือ `scripts\gate.cmd` ผ่านบน HEAD `f663c62` ด้วยตัวเอง (PARTIALLY VERIFIED สำหรับสถานะ runtime) เหตุผล: งานนี้เป็น docs-only read-only audit ตาม forensic rules และบนเครื่องนี้มีข้อจำกัดด้าน antivirus ที่บล็อกการ launch ของ exe ที่ transpiler สร้างใหม่ (ดูข้อ 3) — การอ้างว่า “เทสต์ผ่าน” จึงต้องอ้างอิง CI/`DECISIONS`/`SAFETY_CONTRACT` แทน ไม่ใช่รันสด
2. **ไม่ได้อ่านครบ 8,847 บรรทัด** — อ่านแบบเจาะจง: `AGENTS.md`, `SAFETY_CONTRACT.md`, `KNOWN_ISSUES.md`, `ROADMAP.md`, ส่วนหัวของ `SPEC.md` (§6, §12), `lib.rs` เฉพาะ `Outcome`/`Session`, `ffi.rs` เฉพาะ ABI + registry, โครงสร้างไฟล์และลายนิ้วมือจาก `grep` ไม่ได้ trace ทุกบรรทัดของ `checker.rs`/`hir.rs`/`codegen.rs` ในรอบนี้ (โค้ด safety-critical ที่เหลือเชื่อถือผ่านการอ้างอิง test ใน `SAFETY_CONTRACT.md` ซึ่งเป็นสัญญา “มี test ชื่อนี้อยู่จริง” — ไม่ได้เปิด test ทุกตัว)
3. **`struct SessionHandle` แสดง dead-code warning** (`src/ffi.rs:185`): `rustc` เตือนว่า “never constructed” เพราะ registry ใช้ `(slot, generation, ptr as usize)` แทน struct นี้โดยตรง — เป็น **leftover ที่ไม่ถูกใช้** ไม่ใช่ช่องโหว่ (การ validate handle ทำที่ registry) แต่ควรเก็บกวาดเมื่อมีรอบแก้ `ffi.rs` ที่อนุมัติแล้ว (ลบหรือใช้จริง) — อย่าปล่อยให้ warning กลายเป็นเรื่องปกติจนกลบ warning จริงในอนาคต
4. **ไม่มี TODO/FIXME/unimplemented! ใน `src/`** (grep รอบนี้ไม่พบ) — ไม่มีหนี้ที่ติดป้ายไว้ในซอร์สหลัก
5. **`docs/` มีเพียง 2 ไฟล์เกณฑ์ + `index.html`** — `docs/M6_MEASUREMENT_CRITERIA.md` (89 บรรทัด) และ `docs/MODEL_PATH_CRITERIA.md` (107 บรรทัด) ทั้งคู่เป็น criteria-first documents ไม่ใช่ implementation notes

### 1.9 Android ใน repo ปัจจุบัน: NOT IMPLEMENTED (VERIFIED)

ค้นทั้ง repo ด้วย pattern `android|jni|gradle|ndk|kotlin|AndroidManifest` (case-insensitive): **ไม่พบไฟล์ที่ใช้งานได้ใน visible files** — ผลลัพธ์ที่พบอยู่ใน `.rustup/toolchains/` (man pages ของ rustc) และ `rustup-init.sh` เท่านั้น ซึ่งเป็น toolchain ไม่ใช่โค้ดโปรเจกต์

ยืนยันเสริมจากไฟล์ที่ตรวจโดยตรง:

- `Cargo.toml`: target เป็น host ปกติ ไม่มี `aarch64-linux-android` / `armv7-linux-androideabi` ใด ๆ; `crate-type = ["rlib", "cdylib"]` ใช้ได้กับ Android ในหลักการแต่ยังไม่เคย build เป็น `.so` สำหรับ Android — **VERIFIED** (grep ไม่พบ android target ใน `Cargo.toml` และ workflows)
- `.github/workflows/` มี `ci.yml`, `release.yml`, `pages.yml` — release matrix เป็น `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `x86_64-apple-darwin` เท่านั้น ไม่มี Android job
- ไม่มี `AndroidManifest.xml`, ไม่มี Gradle wrapper, ไม่มี Kotlin/Java source, ไม่มี NDK build script

สรุป: Android เป็น**งานใหม่ทั้งหมด** ไม่ใช่การเปิดสวิตช์ของที่มีอยู่

---

## ส่วนที่ 2 — Android Architecture RFC (ร่างเสนอ — ยังไม่อนุมัติ)

> เอกสารนี้เป็น **RFC ร่าง** ไม่ใช่คำตัดสิน การเริ่มโค้ด Android ต้องรอเจ้าของอนุมัติ RFC นี้ + ผ่านเงื่อนไขใน §2.8 ก่อน ห้ามอ้างว่า Android “รองรับแล้ว” จากเอกสารฉบับนี้

### 2.1 เป้าหมายและไม่เป้าหมาย

**เป้าหมาย**

- ให้ HUN `Session` รันบน Android (อุปกรณ์ควบคุม/edge ที่รันจำลองหรือ host stub) โดยคง invariants ทั้ง 8 ข้อของ `AGENTS.md` และสัญญา S1–S15 ใน `SAFETY_CONTRACT.md` ไว้ทุกข้อ
- ทุกคำสั่งมอเตอร์บน Android ต้องผ่าน `guard()` ใน Rust เท่านั้น — UI/Kotlin/Java เรียกมอเตอร์ตรง ๆ ไม่ได้แม้แต่ในโหมด debug

**ไม่เป้าหมาย (Phase นี้และ RFC นี้ตัดออก)**

- ไม่ต่อ hardware จริง (simulation/stub เท่านั้น ตาม `AGENTS.md` “Never: Real robot hardware”)
- ไม่สัญญา hard real-time, ไม่แทน e-stop/watchdog/torque limits (N4)
- ไม่ทำ multi-robot, ไม่ให้โปรแกรม HUN เรียก C library เอง (นอกขอบเขตปัจจุบัน §12/N7)
- ไม่ผ่อน consume-once (D42) และไม่แก้ frozen gate/tests เพื่อให้ Android ผ่านง่ายขึ้น

### 2.2 ภาพรวมสถาปัตยกรรมที่เสนอ

```
┌─────────────────────────────────────────────────────────────┐
│ Android process (เดียว — session หนึ่งตัวตลอดอายุ)          │
│                                                             │
│  UI / ประกาศสถานะ (Kotlin)                                  │
│      │  แสดงค่า motors_exact / reject_reasons / overruns     │
│      ▼  (อ่านอย่างเดียว)                                     │
│  App Service (เจ้าของ Session)                              │
│      │  เรียก JNI: hun_session_open / step / close           │
│      ▼                                                       │
│  JNI bridge (บางที่สุด — แปลงชนิดเท่านั้น ห้ามมีตรรกะมอเตอร์)│
│      │  C ABI เดิม: hun_session_* (src/ffi.rs)                │
│      ▼                                                       │
│  Rust core: Session worker thread (stack 64 MiB)             │
│      HIR gate → Interp (guard / hold / origin / consume-once)│
│      │                                                       │
│      └─▶ stub motors / MuJoCo bridge (จำลองเท่านั้น)         │
└─────────────────────────────────────────────────────────────┘
```

หลักการที่ล็อกไว้แม้ RFC เปลี่ยนรายละเอียด:

1. **Session เดียวต่อหนึ่งโปรแกรมตลอดอายุ service** — ห้ามเปิด session ใหม่ต่อ step (จะรีเซ็ต anchor/origin/spent และทำลาย S15/N8)
2. **JNI bridge ไม่มีตรรกะความปลอดภัย** — แปลง `String/Map/ByteArray` ↔ `HashMap<String,f64>` + JSON schema v1 เท่านั้น ถ้า JNI ต้อง “ตัดสิน” อะไรเกี่ยวกับมอเตอร์ แปลว่าออกแบบผิด
3. **AI sensor เข้าได้เพียงสองช่องเดิม** — ai เป็น proposal (`Untrusted`), sensor เป็นค่าอ่านอย่างเดียว ไม่มีช่องที่สามที่เขียน motors ได้ (invariant 1/3, S10)

### 2.3 ชั้น Native: จาก cdylib ปัจจุบันสู่ Android `.so`

**สถานะปัจจุบัน (VERIFIED):** `crate-type = ["rlib", "cdylib"]` + C ABI ใน `src/ffi.rs`/`include/hun.h` พร้อมใช้จากภาษา C ทุกภาษา — นี่คือสินทรัพย์ที่ reuse ได้ทันทีในเชิง API

**งานที่ต้องทำ (ข้อเสนอ):**

| # | งาน | รายละเอียด | ความเสี่ยงที่ต้องพิสูจน์ |
|---|---|---|---|
| N1 | เพิ่ม Android targets | `aarch64-linux-android` เป็นหลัก (`arm64-v8a`) + `x86_64-linux-android` สำหรับ emulator เป็นทางเลือก | toolchain ปัจจุบันใน `gate.cmd` เป็น `stable-x86_64-pc-windows-gnu` สำหรับ Windows — Android build ต้องใช้ NDK linker (`CC`) แยกต่างหาก; ห้ามเปลี่ยน toolchain ของ gate เดิม (ไฟล์ freeze) |
| N2 | ตรวจ std compatibility | Rust std เล่นกับ Bionic (Android libc) ได้ แต่ต้องพิสูจน์ `std::thread` + stack 64 MiB บน Android จริง — ulimit/thread stack บน Android ต่ำกว่าบน desktop มาก | **UNKNOWN จนกว่าจะทดลอง** ดู §2.6 ข้อ R-2 |
| N3 | JNI ใช้ C ABI เดิมก่อน | รอบแรก: Kotlin `external fun` เรียก `hun_session_open/step/close` ผ่าน `System.loadLibrary` โดยตรง ไม่เขียน Rust JNI เพิ่ม | ลดพื้นผิวใหม่ให้น้อยที่สุด (ponytail: อย่าเขียน wrapper ที่ไม่จำเป็น) |
| N4 | Panic safety คงเดิม | `ffi.rs` มีสัญญา catch panic → คืน trap JSON; บน Android ต้องพิสูจน์ว่า panic ใน worker thread ไม่ล้มทั้ง process | ทดสอบด้วย hostile input ชุดเดียวกับ desktop |
| N5 | Handle registry คงเดิม | `(slot << 32) \| generation` validate ก่อน deref — ป้องกัน stale/double-close/forged handle จาก Kotlin ที่ตายกลางคัน | lifecycle Android ทำให้ handle เก่าง่ายกว่า desktop (ดู §2.4) |

> **ข้อตัดสินใจที่เปิดไว้:** จะ expose `Session::motors()` แยกเป็น JNI call หรืออ่านจาก JSON ของ `step` อย่างเดียว? ข้อเสนอรอบแรก: อ่านจาก `Outcome` JSON ของ step อย่างเดียว (field `motors`/`motors_exact` มีอยู่แล้วใน schema v1) เพื่อไม่เพิ่ม API ใหม่ — เพิ่มเฉพาะเมื่อมี use case ที่วัดได้ว่า JSON ไม่พอ

### 2.4 ชั้น Service และ Android Lifecycle (จุดเสี่ยงที่สุดของ RFC)

Android ไม่ใช่ “โปรแกรมที่รันจนจบ” — Activity/Service ถูก kill, ถูก throttle (Doze/App Standby), ถูกจำกัด background execution และถูก force-stop ได้ โครงสร้างที่เสนอ:

1. **Foreground Service เป็นเจ้าของ Session เพียงหนึ่งเดียว** — `onCreate` เปิด session (seed จากสถานะจำลองเริ่มต้น); `onDestroy` ปิด session อย่างเป็นทางการและ join worker; ห้ามมี Activity ถือ handle โดยตรง
2. **Service ตาย = session ตาย ไม่ใช่ session หายเงียบ ๆ** — ถ้า process ถูกฆ่าและ restart มาใหม่ ต้องเปิด session ใหม่พร้อม seed จากสถานะจำลองที่บันทึกไว้ (ค่าที่ guard อนุมัติล่าสุดที่ persist ไว้) ห้าม seed ด้วย 0 ที่คิดเอง (ละเมิด D40.3/D42) และห้ามอ้างว่า rate state “ต่อเนื่อง” ข้าม process death — บันทึกเป็น known gap แบบ N8
3. **Doze/thermal throttling = แหล่ง overrun ใหม่** — deadline ใน HUN เป็น wall-clock ดังนั้นรอบที่ถูกหน่วงโดย OS จะ overrun และอาจ trap หลัง 10 รอบติด นี่ไม่ใช่บั๊ก แต่เป็นพฤติกรรมที่ต้องวัดและรายงาน (`overruns`/`reject_reasons`) ห้ามแก้โดยการขยาย deadline อัตโนมัติเมื่อเห็น overrun (นั่นคือการแก้เกณฑ์เพื่อให้ตัวเองผ่าน)
4. **ห้ามใช้ `hun_run_json` ต่อ step จาก Android service** — stateless ทุกครั้ง = first-move-free ทุกรอบ = ratchet ข้ามเพดานได้ (ละเมิด S15) เป็นตัวอย่าง anti-pattern ที่เอกสารนี้ห้ามชัด ๆ
5. **Broadcast/permission** — ถ้าส่งคำสั่งจากระยะไกล (เช่น Wi-Fi) เข้า service ต้องถือว่า unauthenticated จนกว่าจะพิสูจน์เป็นอย่างอื่น: ค่าที่เข้ามาทั้งหมดยังเข้าเฉพาะช่อง ai (proposal)/sensor เหมือนเดิม และ `AiProvider` บน Android ต้องเป็นโค้ดโฮสต์นอก repo (เหมือน D25) ไม่มี key/HTTP ฝังในโปรเจกต์ HUN เอง

### 2.5 การเชื่อม AI/Sensor บน Android

- `AiProvider` (`checker.rs:785`) เป็น trait ของ Rust ดังนั้นบน Android มีสองทาง:
  - **ทาง A (เสนอรอบแรก):** โฮสต์ Kotlin คำนวณคำตอบแล้วส่งเป็น `ai_kv` (`"joint=value,…"`) เข้า `hun_session_step` — ทางนี้ใช้ C ABI เดิม ไม่ต้องมี Rust provider เลย และค่าที่ยังเข้าโปรแกรมเป็น `Untrusted` เหมือนเดิม
  - **ทาง B:** เขียน Rust `AiProvider` ใน wrapper crate เฉพาะ Android ที่เรียกกลับเข้า Kotlin ผ่าน JNI (callback) — ยืดหยุ่นกว่าแต่เพิ่มพื้นผิว thread/panic/JNI callback ที่ต้องพิสูจน์ใหม่ ตัดออกในรอบแรกจนกว่าทาง A จะไม่พอด้วยเหตุผลที่วัดได้
- Sensor: อ่านจาก Android sensors/HAL ของจำลองแล้วส่งเป็น `sensor_kv` ต่อ step; ค่า sensor ผิดรูป/parse ไม่ได้ถูกทิ้งเป็น “ไม่มีค่า” (`ffi.rs` `parse_kv` — ไม่ใช่ 0.0 ปลอม) ซึ่งเป็นพฤติกรรม fail-closed เดิมที่ต้องการบน Android ด้วย
- โมเดล ML บนเครื่อง (เช่น TFLite/NNAPI) ถ้าจะใช้ **ต้องอยู่นอก repo HUN** และส่งผลผ่านช่อง ai เท่านั้น — สอดคล้องกับข้อจำกัด model-path (`docs/MODEL_PATH_CRITERIA.md` §7: ไม่มี key/HTTP/โมเดลสำเร็จรูปใน repo) ห้ามฝังโมเดลสำเร็จรูปหรือเรียก cloud API จากในไลบรารี HUN

### 2.6 ความเสี่ยงทางเทคนิคเฉพาะ Android (UNKNOWN จนกว่าจะพิสูจน์)

| รหัส | ความเสี่ยง | วิธีพิสูจน์/ลดความเสี่ยง |
|---|---|---|
| R-1 | **Stack 64 MiB ต่อ session worker** (`lib.rs:386`) — Android thread stack เริ่มต้นต่ำและจำกัดกว่า desktop มาก การ spawn thread 64 MiB อาจ fail หรือถูก kill ใต้ memory pressure | ทดลอง spawn บนอุปกรณ์/emulator จริงทุก ABI; ถ้าไม่ผ่าน ต้องออกแบบใหม่ (ลด frame size แบบ iterative ตาม D14) ไม่ใช่ลดเพดานเอกสารเงียบ ๆ — เป็นประเด็นที่ต้องตัดสินแยกใน DECISIONS |
| R-2 | **Wall-clock deadline ใต้ Doze/CPU throttle** — reflex รอบอาจ overrun ถี่จน trap บ่อยจนใช้งานไม่ได้ | วัด `overruns`/`trap` rate บนอุปกรณ์จริงใต้เงื่อนไข Doze; เกณฑ์ผ่านต้องตั้งล่วงหน้าก่อนวัด (ห้ามปรับหลังเห็นผล แบบเดียวกับ M6 criteria §5) |
| R-3 | **Process death ตัด session** — rate anchor/origin/spent หายพร้อม process | ยอมรับเป็น gap ที่บันทึกชัด (แบบ N8) + persist ค่า seed ใน service storage; ห้ามเคลมว่า “state ต่อเนื่องข้าม restart” |
| R-4 | **JNI/C ABI ข้ามภาษา** — Kotlin garbage / string lifetime / threading ผิดจังหวะทำให้ handle เก่าใช้ซ้ำ | ใช้ registry validate ที่มีอยู่ + ห้าม cache pointer ข้าม step ใน Kotlin; ทดสอบ stale/double-close แบบเดียวกับ D40 red-team |
| R-5 | **ไม่มี NDK/อุปกรณ์ทดสอบในเครื่องปัจจุบัน** — ยังพิสูจน์อะไรบน Android จริงไม่ได้ | ต้องมี emulator หรืออุปกรณ์จริง + NDK ที่บันทึกเวอร์ชันไว้ก่อนเริ่มโค้ด (ดู §2.8) |
| R-6 | **Antivirus/policy บนเครื่อง dev** บล็อก exe ที่ generate ใหม่ ทำให้ differential test บน Windows รันไม่ได้ครบ (ดูข้อ 3) | เป็นปัญหาเครื่อง dev ไม่ใช่ Android โดยตรง แต่กระทบความสามารถในการยืนยันว่า transpiler ยังตรง interpreter ก่อน port — ต้องเคลียร์ policy ฝั่งเจ้าของเครื่องก่อนถือว่า gate บน Windows “ผ่าน” |

### 2.7 แผนทดสอบที่เสนอ (ยังไม่ลงมือ — รอเจ้าของอนุมัติ)

เรียงจากถูกและเร็วก่อนแพง โปรดอย่าข้ามขั้น:

1. **Host unit/differential เดิมต้องเขียวบน desktop ก่อน** (`scripts\gate.cmd` + CI) — Android port บนฐานที่ gate แดงอยู่แล้วห้ามเริ่ม
2. **Build-only spike:** คอมไพล์ `hun_interp` เป็น `.so` สำหรับ `aarch64-linux-android` ได้โดยไม่แก้ตรรกะมอเตอร์ (วัด: ไฟล์เกิด, `nm -D` เห็น `hun_session_*`, โหลดใน emulator ได้) — เกณฑ์ผ่าน/ตกบันทึกก่อนรัน
3. **JNI smoke:** เปิด session จาก Kotlin, step ด้วย ai/sensor ชุดเดียวกับ `examples/pick.hun` แล้วเทียบ JSON กับ interpreter บน desktop แบบ exact (ยกเว้น `overruns` ตามกฎเดิม)
4. **Lifecycle tests:** kill service กลาง session → restart ต้อง refuse/seed ใหม่ชัดเจน ไม่ใช่ resume เงียบ ๆ; ยกเลิก Activity ไม่กระทบ session; double-close ไม่ crash
5. **Hostile tests ชุดเดิม:** ใช้ `adversarial/` + safety suites ทั้ง 60 ไฟล์รันผ่าน Android build ต้องได้ outcome/exit code ชุดเดียวกับ desktop (compile_error=2, reject=3, trap=4, ok=0)
6. **Measurement ด้วย harness v3:** ถ้าจะเคลมอะไรเกี่ยวกับ Android (เวลา, overrun rate, ความถูกต้อง) ต้องวัดด้วยชุดไม่เคยเห็น + freeze sha256 ตาม `docs/M6_MEASUREMENT_CRITERIA.md` §0 ห้ามเคลมจากชุดฝึก

### 2.8 เงื่อนไขก่อนเริ่มโค้ด Android (gate ของ RFC นี้)

ห้ามเริ่มข้อ 2.3–2.7 จนกว่าจะครบทุกข้อ:

- [ ] เจ้าของอนุมัติ RFC นี้ (บันทึกใน `DECISIONS.md` พร้อม sha256 ของเอกสารฉบับอนุมัติ แบบเดียวกับ D46/D47)
- [ ] มี NDK + อุปกรณ์/emulator ที่บันทึกเวอร์ชันไว้ และ build spike (ข้อ 2.7-2) เป็น**ข้อเสนอรออนุมัติ** ไม่ใช่ลงมือก่อน
- [ ] ตัดสินประเด็น stack 64 MiB บน Android (R-1) ว่าจะพิสูจน์อย่างไรและตกเกณฑ์แบบไหน
- [ ] ยืนยันขอบเขต simulation-only และไม่มี hardware จริงในเฟสแรก
- [ ] `scripts\gate.cmd` บน desktop เขียวบน commit ที่จะแตกสาขา Android จาก (แก้ปัญหา AV ฝั่งเครื่องเจ้าของให้จบก่อน — ดูข้อ 3)

### 2.9 ทางเลือกที่ตัดออกและเหตุผล

| ทางเลือก | ตัดออกเพราะ |
|---|---|
| เรียก `hun_run_json` ต่อ step (stateless) | ละเมิด S15/N8 — rate/origin/spent รีเซ็ตทุกรอบ โดน ratchet ได้ (ดู §2.4 ข้อ 4) |
| เขียนตรรกะ `guard` ซ้ำใน Kotlin “เพื่อความเร็ว” | สร้างสำเนาของ safety gate สองชุดที่จะ drift กัน; invariant 1 บอกว่าทางไปมอเตอร์มีทางเดียว (S10) — ของซ้ำคือบั๊กที่รอวันเกิด |
| ใช้ transpiler `--compile` เป็น native Android binary ตรง ๆ | transpiled binary เป็น executable ของโฮสต์ CPU ไม่ใช่ `.so` ที่ Android process โหลดได้ และยังไม่มี host runtime สำหรับ Android; ใช้ `Session`/C ABI เป็นแกนก่อน |
| ฝังโมเดล AI สำเร็จรูป/cloud API ในไลบรารี | ขัด N7 และ model-path criteria §7 (ไม่มี key/HTTP/โมเดลใน repo) |
| ลด stack/docs limits เพื่อให้รันบน Android ง่าย | เป็นการแก้เกณฑ์เพื่อให้ตัวเองผ่าน — ต้องตัดสินใน DECISIONS แยกและพิสูจน์ใหม่ (D14 บันทึกทาง iterative ไว้แล้ว) |

---

## ส่วนที่ 3 — ข้อจำกัดของเครื่องตรวจรอบนี้ (VERIFIED จากรันสดก่อนหน้า)

บนเครื่อง Windows เครื่องนี้ `cargo test` ล้มเฉพาะเทสต์ `compiled_matches_interpreter_on_corpus` (`tests/m5_diff.rs`) ด้วย Win32 error 225 ตอน launch exe ที่ transpiler สร้างใหม่ใน `%LOCALAPPDATA%\Temp\hun-m5-diff` (ไฟล์ `.exe` ยังอยู่บนดิสก์ ขนาด ~4.9–5.1 MB หลายสิบไฟล์) — สาเหตุคือ antivirus ของเครื่องบล็อกการ launch ไฟล์ปฏิบัติการที่สร้างใหม่

ตามคำสั่งเจ้าของ: **ห้ามปิด/แก้/เพิ่ม exclusion ใน McAfee/Defender เด็ดขาด** และห้ามแก้เทสต์ freeze (`tests/` อยู่ในรายการ freeze ของ `scripts/preflight.cmd`) เพื่อข้าม error นี้

ผลกระทบต่อ Phase 0: เอกสารนี้จึงอ้างสถานะ “เทสต์ผ่าน” จาก `SAFETY_CONTRACT.md`/CI/DECISIONS เท่านั้น ไม่ได้อ้างจากรันสดในรอบนี้ และถือว่างาน Phase 0 **ยังไม่ปิด**จนกว่าเจ้าของจะตัดสินเรื่อง AV เสร็จแล้วรัน `scripts\gate.cmd` ยืนยันบน HEAD ที่เอกสารนี้อ้าง

---

## ยืนยันขอบเขต (confirmations)

- **ไม่แก้ซอร์สโค้ดใด ๆ** — เอกสารนี้เพิ่มเฉพาะไฟล์ docs นี้ (และเมื่อเจ้าของอนุมัติ ค่อยบันทึกใน `DECISIONS.md`)
- **ไม่แก้ `scripts/gate.cmd`, `tests/`, `safety-tests{,-v2}/`, expected ใด ๆ** — ทั้งหมดเป็นไฟล์ freeze (`scripts/preflight.cmd` D43)
- **ไม่แตะ antivirus** (McAfee/Defender) ในทิศทางใด ๆ
- **ไม่ต่อ hardware จริง, ไม่ใช้ provider/key/HTTP จริง** — simulation/stub เท่านั้น
- **ไม่เริ่มโค้ด Android** — RFC นี้เป็นข้อเสนอรอเจ้าของอนุมัติตาม §2.8

---

*Phase 0 audit บน `hermes/long-term@f663c62` — สถานะ: รอเจ้าของตรวจและอนุมัติ ส่วนที่ 1 (audit) ใช้เป็นหลักฐานได้ทันที ส่วนที่ 2 (Android RFC) ยังไม่มีผลจนกว่าจะบันทึกการอนุมัติใน `DECISIONS.md`*
