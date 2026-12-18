# ROADMAP — HUN

**English** · [ภาษาไทย](#ภาษาไทย)

## English

> This section translates the header, the current-status paragraph and the milestone table from the Thai text below. The Thai text is the original and the official work order; the numbered "next" list (items 1–13) and the Cognitive Stage A–H appendix are in Thai only.
> Notes marked *Translator's note* are not in the Thai: they only point out where a status line is older than the code.

Updated 2026-12-15 (v0.6.2). This file is the only place that sets the work order.
Do not skip a milestone that has not met its exit criteria. The order may change when the reason is recorded in `DECISIONS.md`.

**Current status (v0.6.2 released):** D43 has closed the process debt from v0.6.2 (see DECISIONS D43 items 1ก–1จ, i.e. 1a–1e): `683eaf7` is in `main` (PR #25), the Cargo.lock check is in `scripts/gate_extra.py`, a pre-commit preflight for frozen files exists, and `95f936f` (normalize only `overruns` in the differential) **has owner approval to merge together with the serial test (D46)** and is waiting to be merged into main this round. Measurement system v3 (item 2, D44) and the M6 measurement criteria (item 3, D45) **are owner-approved (D46)**. The next step is to plan M6 code one slice at a time. There is no M6 code yet.

*Translator's note:* this paragraph is dated v0.6.2. Since then `95f936f` has been merged into `main` (`git merge-base --is-ancestor 95f936f origin/main` succeeds), and the latest release in `CHANGELOG.md` is 0.8.0.

### Milestones

| | Name | Status | Exit criteria |
|---|---|---|---|
| M1 | Language foundation | Passed at interpreter level | parser, type/unit checker and interpreter have tests and do not crash on malformed input |
| M2 | Safety and effect system | Passed at interpreter level (K-01 closed) | every invariant in `AGENTS.md` has a test that proves it |
| M3 | AI-native language | Passed (exam set 4: HUN 20/20 = Python 20/20 on new tasks, SPEC locked at 107bb2d2) | measured results from item 2 and a real provider from item 4 |
| M4 | Learning and evolution | First cycle measured: 5/5 killed | a loop that proposes, measures, then accepts or discards, in which the judge cannot edit its own exam |
| M5 | Native compiler | slice 1 passed (`.hun → Rust` transpiler, no LLVM) | output matches the interpreter on every test program |
| M6 | AI brain | Measurement criteria approved by the owner (D46, `docs/M6_MEASUREMENT_CRITERIA.md` sha256 98844dbf…). No code yet; slice-by-slice planning may begin | perception, memory and planning work in simulation, with measurement criteria (P1–P5/M1–M4/L1–L4 and the pass values in §5 of the criteria document) |
| M7 | Robotics simulation | Pick-up demo exists | a multi-step task in MuJoCo in which every waypoint passes through HUN |
| M8 | Advanced robotics | Not started | balance and multi-joint coordination in simulation |
| M9 | Self-evolving ecosystem | Not started | adapts the language and runtime by itself under a gate it cannot edit |

*Translator's note on M6:* 98844dbf… is the sha256 of the approved draft, as recorded in `DECISIONS.md` D46. The file in the repo now also carries the approval notes, so its own sha256 differs.

A robot like the ones in *Detroit: Become Human* is a long-term direction, not a capability that exists today. Simulation only.

---

## ภาษาไทย

อัปเดต 2026-12-15 (v0.6.2) ลำดับงานมีที่เดียวคือไฟล์นี้
ห้ามข้าม milestone ที่ยังไม่ผ่านเกณฑ์ ปรับลำดับได้เมื่อบันทึกเหตุผลใน `DECISIONS.md`

**สถานะปัจจุบัน (v0.6.2 released):** D43 ปิดหนี้กระบวนการจาก v0.6.2 แล้ว (ดู DECISIONS D43 ข้อ 1ก–1จ) — `683eaf7` เข้า `main` แล้ว (PR #25), การตรวจ Cargo.lock อยู่ใน `scripts/gate_extra.py`, preflight ไฟล์ freeze ก่อน commit มีแล้ว, และ `95f936f` (normalize เฉพาะ `overruns` ใน differential) **เจ้าของอนุมัติให้ merge พร้อมเทสอนุกรมแล้ว (D46)** รอ merge เข้า main ในรอบนี้; ระบบวัด v3 (ข้อ 2, D44) และเกณฑ์วัด M6 (ข้อ 3, D45) **เจ้าของอนุมัติแล้ว (D46)** — ขั้นต่อไปคือวางแผนโค้ด M6 ทีละ slice ยังไม่มีโค้ด M6

## ทำถัดไป (เรียงตามความเสี่ยง)

1. ~~**`hold: zero` ไม่ทำงาน** (KNOWN_ISSUES K-01)~~ ปิดแล้ว 2026-12-13: reject เซ็ต joint นั้นเป็น 0, trap เซ็ตทุก joint เป็น 0 (`hold: keep` คงค่าเดิม) มี test ครอบ reject+trap; ปิดส่วนที่เหลือแล้ว: sensor Missing ที่ reflex แตะในรอบนั้นใช้ `hold` ของ robot หลังจบ reflex (ตารางแตกตามเหตุการณ์ใน SPEC §11 + test `hold_applies_on_missing_sensor_touched_in_reflex`); overrun เดี่ยว ๆ ไม่เปลี่ยนมอเตอร์เอง (จบที่ trap เมื่อติดต่อกัน 10 รอบเท่านั้น)
2. **สนามวัด "AI เขียน HUN"** วัดด้วยเกณฑ์เดียวกันสามรอบ: B91 (HUN 11/9/10) → B93 (19/17/18) → B94 หลังเพิ่มเอกสาร plain-run ใน SPEC §5/§10 (HUN **19/19/19**, injection 12/12, Python 20/20×3 ใน B91 — ดู `_internal/baseline-hun-b94-r1/SCORECARD.md`) — **คะแนน 19/19/19 เป็นคะแนนบนชุดฝึก `tasks/open` ที่ผู้เขียนเห็นซ้ำหลายรอบแล้ว ไม่ใช่ผลสอบบนโจทย์ที่ไม่เคยเห็น**
   สอบจริงบนโจทย์ใหม่ (SPEC ล็อก sha256 ก่อนสร้างโจทย์, ผู้สร้างโจทย์ไม่เห็น SPEC, fresh-author รันครั้งเดียว, เกณฑ์ kind+rc+token เดียวกันทั้งสองภาษา — ผลดิบใน `_internal/exam/`): ชุดที่ 1 (SPEC d677b35c) HUN 17/20 vs Python 20/20 → แก้ภาษา D27; ชุดที่ 2 (SPEC ec354317) HUN 18/20 vs Python 20/20 → ชี้ชัด outcome ระดับรัน D28; ชุดที่ 3 (SPEC 63720d2f) HUN 18/20 vs Python 19/20 → เพิ่ม m/s2, rad/s2 + สูตร overrun D29; **ชุดที่ 4 (SPEC 107bb2d2) HUN 20/20 = Python 20/20 — ไม่แพ้ Python บนโจทย์ที่ไม่เคยเห็น เกณฑ์ M3 ผ่าน** (วิธีสอบผิดพลาดสองครั้งระหว่างทางบันทึกไว้ตามจริง: Python arm ชุดที่ 2 เสียหายจาก indentation ในการส่ง JSON จึงรันใหม่สะอาดแยกต่างหาก, ชุดที่ 4 รอบแรก expected ใช้คีย์ผิดทำให้ตัวตรวจเทียบ token กับค่าว่าง จึงแก้ตัวตรวจให้รองรับทั้งสองคีย์และให้คะแนนจากไฟล์โปรแกรมเดิมโดยไม่แก้โปรแกรม)
3. ~~**ค่าจาก AI คูณหรือหารไม่ได้** (K-02)~~ ตัดสินแล้ว (D24): สเกลด้วย dimensionless ได้และคง origin — ทำเสร็จ 2026-12-13
4. ~~**`ai()` provider จริง** ผ่านช่อง proposal เท่านั้น~~ เชื่อมแล้ว (D25): trait `AiProvider` + `run_source_with_provider` — โฮสต์เสียบผู้ตอบเอง ค่ายังผ่าน `guard` เหมือนเดิม, ไม่มี key/HTTP ใน repo (2026-12-13)

### รอบตรวจทั้งระบบ 2026-12-18 (Claude) — ข้อ 5–8 merge เข้า main แล้ว
ฐาน: main 231f961 (v0.7.0) gate ผ่านครบบน Linux (cargo test 80+1+1+8+7, suites 60/60, gate_extra, fuzz 300, property 200) แต่พบบั๊กที่ gate ไม่จับ เรียงตามความเสี่ยง:

5. ~~**D54 `return` ซ้อนใน fn ไม่หยุด**~~ merge แล้ว (PR #44): คำสั่ง `set` หลัง `return` ที่ซ้อนใน if/for เคยยังรัน และ interpreter ต่างจาก `--compile` (S14)
6. ~~**D53 ค่า AI บังคับข้อต่ออื่นผ่าน if/for**~~ merge แล้ว (PR #45): เปลี่ยนความหมายภาษา **เจ้าของอนุมัติ 2026-12-18** (AGENTS.md ข้อ 8, บันทึกใน D53); ไม่มีไฟล์ `.hun` ใน repo ที่เปลี่ยนผล — release ถัดไปต้องเป็น 0.MINOR และระบุใต้ Breaking changes
7. ~~**gate จับบั๊กข้างบนไม่ได้เพราะ fuzz ไม่สร้างรูปเหล่านี้**~~ merge แล้ว (PR #48): `scripts/diff_fuzz.py` สร้างโปรแกรมมี user fn, return/break ซ้อน, ค่า AI ในเงื่อนไข แล้วเทียบ interpreter กับ binary ที่ compile และตรวจคุณสมบัติ D53; รันใน CI Linux ทุก PR (150 เคส); รอบแรกเจอบั๊ก codegen พารามิเตอร์ fn (D55, PR #46 merge แล้ว)
8. ~~**gate ทางการรันได้เฉพาะ Windows**~~ merge แล้ว (PR #49, D56): `scripts/gate.sh` + `scripts/preflight.sh` และ CI job `gate-linux`; `gate.cmd` ยังเป็น gate หลักและไม่ถูกแตะ
9. **ช่องที่ D53 บันทึกไว้แต่ยังไม่ปิด**: `present(..)`/`guarded_ok(..)` (บิตเดียวต่อรอบ) และ `overruns()` — ตัดสินว่าจะปิดหรือรับไว้ (การปิดต้องแก้ frozen test `spent_episode_reject_reason_names_consume_once` ซึ่งต้องให้เจ้าของตัดสิน)
10. **branch ที่ยังไม่ merge ต้องให้เจ้าของตัดสิน**: `chief/d52-correction` (D52 แก้คำอ้าง "M6 COMPLETE"), `hermes/long-term` (D47), `hermes/phase0b-architecture` (D48), `hermes/phase0b-cognitive-docs` (D49) — เลข D ชนกันได้ถ้า merge ไม่เรียง
11. **macOS arm64**: CI/release ย้ายไป `macos-15-intel` ซึ่งเลิกใช้ ส.ค. 2027 (D51) — วางแผน arm64/universal ก่อน
12. **ดัชนี `name[i]`** (KNOWN_ISSUES): ต้องตัดสินความหมายก่อนเปิด lexer
13. **M6 ทีละ slice** ตามเกณฑ์ที่อนุมัติ (D46) และ MODEL_PATH ขั้น 1 เท่านั้น (RED test ก่อน)
14. **benchmark อันตราย HUN เทียบ Python + guard library** (D59, เจ้าของอนุมัติแล้ว 2026-12-18, sha256 `b01538b3…`): เกณฑ์อยู่ใน `docs/HAZARD_BENCHMARK_CRITERIA.md` — ขั้นถัดไปคือ `guardlib.py` + `oracle.py` พร้อม self-test แล้ว freeze; การเขียนโปรแกรมด้วยโมเดลรอเจ้าของเลือกโมเดล (§8 ข้อ 2)

## Milestone

| | ชื่อ | สถานะ | เกณฑ์ผ่าน |
|---|---|---|---|
| M1 | Language foundation | ผ่านระดับ interpreter | parser, type/unit checker, interpreter มี test และไม่ crash กับอินพุตผิดรูป |
| M2 | Safety และ effect system | ผ่านระดับ interpreter (K-01 ปิดแล้ว) | invariant ใน `AGENTS.md` ทุกข้อมี test ที่พิสูจน์ได้ |
| M3 | AI-native language | ผ่าน (ชุดสอบที่ 4: HUN 20/20 = Python 20/20 บนโจทย์ใหม่, SPEC ล็อก 107bb2d2) | ผลวัดข้อ 2 และ provider จริงข้อ 4 |
| M4 | Learning และ evolution | วงจรแรกวัดแล้ว 5/5 killed | วงรอบเสนอ วัด รับหรือทิ้ง ที่ตัวตัดสินแก้ข้อสอบตัวเองไม่ได้ |
| M5 | Native compiler | slice 1 ผ่าน (`.hun → Rust` transpiler, ไม่ใช้ LLVM) | ผลตรงกับ interpreter ทุกโปรแกรมทดสอบ |
| M6 | AI brain | เกณฑ์วัดอนุมัติโดยเจ้าของแล้ว (D46, `docs/M6_MEASUREMENT_CRITERIA.md` sha256 98844dbf…) — ยังไม่มีโค้ด เริ่มวางแผนทีละ slice ได้ | perception, memory, planning ทำงานในจำลองพร้อมเกณฑ์วัด (P1–P5/M1–M4/L1–L4 และค่าผ่าน §5 ของเอกสารเกณฑ์) |
| M7 | Robotics simulation | มี demo หยิบของ | งานหลายขั้นใน MuJoCo ที่ทุก waypoint ผ่าน HUN |
| M8 | Advanced robotics | ยังไม่เริ่ม | ทรงตัวและประสานหลายข้อต่อในจำลอง |
| M9 | Self-evolving ecosystem | ยังไม่เริ่ม | ปรับภาษาและ runtime ได้เองภายใต้ gate ที่แก้ไม่ได้ |

หุ่นแบบ Detroit: Become Human เป็นทิศทางระยะยาว ไม่ใช่ความสามารถที่มีแล้ว ใช้ simulation เท่านั้น

## ภาคผนวกข้อเสนอ — ตารางแมป Cognitive Stage A–H (ไม่ใช่ลำดับงานขนาน)

**ลำดับงานอย่างเป็นทางการมีที่เดียวคือไฟล์นี้ (`ROADMAP.md`)** — ห้ามสร้างเลขขั้นคู่ขนาน เอกสาร `docs/ANDROID_ROADMAP.md` เป็น**ภาคผนวกข้อเสนอ**ที่แตก M6/M7/MODEL_PATH ออกเป็น Stage A–H เพื่อวางสถาปัตยกรรมเท่านั้น ไม่ใช่ roadmap ฉบับที่สองและไม่มีผลบังคับจนกว่าเจ้าของจะอนุมัติ การตัดสินว่าขั้นใดเริ่ม/ผ่านให้ใช้ milestone M1–M9 + เกณฑ์ในเอกสารต้นทางเป็นตัวตัดสินเสมอ

| Stage ในภาคผนวก (ข้อเสนอ) | แมปเข้าลำดับงานทางการ | เกณฑ์ตัดสิน (ต้นทาง — ห้ามแก้) |
|---|---|---|
| Stage A — Perception | M6 perception slice (P1–P5, `docs/M6_MEASUREMENT_CRITERIA.md` §2) | เกณฑ์ P1–P5 + `silent_wrong=0` (M6 §2/§5) |
| Stage B — Memory | M6 memory slice (M1–M4, M6 §3) บน `Session` (D40) | เกณฑ์ M1–M4 (M6 §3/§5) |
| Stage C — Planning + Adapter แรก | M6 planning slice (L1–L4, M6 §4) + MODEL_PATH ขั้น 1 แบบ stub/planner | เกณฑ์ L1–L4 (M6 §4/§5); MODEL_PATH §2 ถ้าอ้างโมเดลส่งออก |
| Stage D — Reasoning/Belief | ส่วนต่อขยาย M6 (ยังไม่มี milestone แยก — อยู่ใต้ M6 จนกว่าเจ้าของจะตั้ง) | ต้องผ่านเกณฑ์ M6 §5 ก่อนอ้าง; Belief เป็นข้อความนอกภาษา (ข้อเสนอ) |
| Stage E — Learning | MODEL_PATH ขั้น 3 (autodiff/JEPA เล็ก) และ/หรือขั้น 5 (world-model) เฉพาะขั้นที่อนุมัติแล้ว | เกณฑ์ MODEL_PATH รายขั้น + compiled backend ตรง interpreter (M5/S14) ก่อนฝึกจริง; วัด GPU นอก CI ด้วยไฟล์ freeze |
| Stage F — Model Router | MODEL_PATH ขั้น 1 เต็มรูป (provider สลับได้) | เกณฑ์ MODEL_PATH §2 + สัญญา INTERFACES §9 (ข้อเสนอ) |
| Stage G — Self/Affective/Personality | ไม่มี milestone ต้นทาง — ข้อเสนอใหม่ทั้งหมดใต้ M6/M9 ในอนาคต | ต้องตั้งเกณฑ์วัดใหม่ให้เจ้าของอนุมัติก่อนเริ่ม; ห้ามเคลมจิตสำนึก/ความรู้สึกจริง |
| Stage H — บูรณาการ | M6 เกณฑ์รวม (§5) + M7 งานหลายขั้นในจำลอง | เกณฑ์รวม M6 §5 พร้อมกัน + ตัวเลขจำลองที่ปักก่อนรัน |

M5 (native compiler) เป็น**เงื่อนไขตั้งต้น**ของ Stage E/การวัดด้วย compiled binary: ห้ามอ้างตัวเลขจาก compiled binary ที่ยังไม่พิสูจน์ตรง interpreter ตามเกณฑ์ M5 differential (S14)
