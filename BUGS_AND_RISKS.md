# BUGS_AND_RISKS — HUN (2026-12-12)

## ยืนยันแล้ว (Confirmed — มี PoC รันจริง)
| ID | อาการ | หลักฐาน | สถานะ |
|---|---|---|---|
| C-HUN-01 | User recursion ไม่จำกัด → stack overflow, โปรเซสตาย | poc_rec: rc=3221225725, stderr `has overflowed its stack` | รอแก้ M1 |
| C-HUN-02 | นิพจน์ซ้อนลึก 2000 ชั้น → stack overflow ใน parser | poc_deep: rc เดียวกัน | รอแก้ M1 |

## ไม่ยืนยัน (Hypotheses — ต้องมี PoC ก่อนจัดระดับ)
| ID | ข้อสงสัย | เหตุที่ยังไม่ยืนยัน |
|---|---|---|
| H-HUN-01 | Loop ยาวมากกิน CPU ไม่สิ้นสุด | PoC แยกยืนยันแล้ว (float loop 2×10^8 เกิน 10s) → แก้ด้วย fuel ใน M2 | แก้แล้ว (รอ CI) |
| H-HUN-02 | Memory growth ไม่จำกัด | PoC วัด output/time แทน RSS (Windows ไม่มี ru_maxrss): loop ถูก fuel จำกัด, print-heavy 100k บรรทัดจบใน 0.32s/589KB — ไม่พบการเติบโตไม่จำกัดในขอบเขตที่วัดได้ | ปิดเป็นไม่ยืนยันช่องโหว่ (วัดขอบเขตที่ทำได้บน Windows แล้ว) |
| H-HUN-03 | `unwrap()` ใน checker พังจากอินพุตเฉพาะ (checker.rs:306/598/606) | อ่านโค้ด: ทั้งสามอยู่หลังการตรวจ is_joint/is_sensor แล้ว; PoC ใกล้เคียง 4 เคสจบ COMPILE_ERROR หมด | ปิดเป็นไม่ใช่ช่องโหว่ (มีหลักฐานโค้ด+PoC) |
| H-HUN-05 | สายนิพจน์แบนยาว (~5000 operand) stack overflow ตอน drop/eval AST แม้ parse แบบวนซ้ำ | bisect: n≤2000 ผ่าน, n≥5000 crash (0xC00000FD) → แก้ด้วยเพดานสาย 512 ใน parser ทุกชั้น + regression | แก้แล้ว (รอ CI) |
| H-HUN-04 | ไม่มี fuel/budget โดยรวม (นอกเหนือ depth) | เป็นผลพลอยจาก C1/C2 ยังไม่ได้ออกแบบพิสูจน์แยก |

## ความเสี่ยงเชิงดำเนินการ
- Pages เปิดไม่ได้ด้วย workflow token (ต้องเปิดมือครั้งเดียวใน Settings) — บันทึกไว้ใน README/CHANGELOG แล้ว
- Friction grasp ใน demo อ่อนไหวต่อพารามิเตอร์ (บันทึกไว้ใน demo/mujoco_pick2.py)


## Orientation (2026-12-13) — ข้อสังเกตจากภายนอก a–f เทียบ SPEC/โค้ดจริง

วิธี: อ่านโค้ดทุกจุดที่อ้าง + รัน PoC จริงด้วย CLI release (`tmp-probes/orient/`, gitignored)
ป้ายกำกับตาม LONG_TERM_PLAN: CONFIRMED / REFUTED / PARTIAL พร้อมหลักฐาน

| ID | ข้อสังเกต | คำตัดสิน | หลักฐาน |
|---|---|---|---|
| a | `guard()` เช็ก finite+range+unit — มี rate/jerk/velocity/torque ไหม กระโดดข้ามช่วงได้ไหม | **PARTIAL → CONFIRMED ว่าขาด → แก้แล้ว 2026-12-13 (opt-in `ratelimits:`)**: PoC เดิม (`jump.hun`) ยังผ่านแบบไม่มีเพดาน (v0 โปรแกรมเดิมไม่เปลี่ยน); เมื่อประกาศ `ratelimits: shoulder: 1.0rad/s` การกระโดด −3→+3 ถูก reject (PoC `rate.hun`, regression `rate_limit_rejects_jump_and_small_step_passes`) | PoC `jump.hun`: `set -3.0rad` แล้ว `guard(3.0rad)` รอบเดียวกัน → `outcome:"ok"` มอเตอร์ `3.00rad` rc=0 |
| b | `deadline` บังคับอย่างไร overrun → HOLD ไหม | **PARTIAL**: มีครบ 3 กลไกแต่ไม่ตรง SPEC §5 ทุกคำ — (1) declaration: parser บังคับคำสั่งแรกใน reflex/think, HIR เช็กค่า `>0`+finite; (2) การวัด: `checker.rs:511,519-525` จับเวลา wall-clock จริง; reflex เกินติดต่อกัน 10 รอบ → trap+HOLD ตรง SPEC §5 แล้ว (2026-12-13, streak แยกต่างหาก รีเซ็ตเมื่อรอบทันเวลา ส่วน `overruns` ยังเป็นยอดสะสมรวม) แต่ think เกินแค่นับ ไม่ trap — คงไว้ตามตาราง §9; (3) ตัวนับสะสม `overruns` ไม่ใช่เงื่อนไข trap อีกต่อไป | อ่าน `run_round` `checker.rs:505-527`: `overruns` ไม่เคย reset; think branch ไม่มี trap |
| c | มี workspace/keep-out/human-proximity ไหม | **REFUTED (ว่ายังไม่มี)**: ไม่พบคำว่า workspace/keep-out/proximity/zone ใน `src/`, `SPEC.md`, `include/` เลย — มีแค่ per-joint range limits | grep ว่างทั้งสามแห่ง; SPEC §12 ไม่ได้ประกาศไว้เป็นขอบเขตขั้น 1 ด้วย ให้ถือเป็นงาน Phase A ใหม่ |
| d | host (Rust lib / C ABI) เข้าถึงมอเตอร์โดยข้าม guard ได้ไหม | **PARTIAL**: ทางเดียวที่เขียนมอเตอร์คือ `motors.insert` จุดเดียว `checker.rs:558` หลัง `SetMotor` ตรวจ `Val::Guarded` + NaN-sentinel ข้าม; C ABI (`ffi.rs`) ไปผ่าน `run_source` เท่านั้น เขียนมอเตอร์ตรงไม่ได้. **ปิดแล้ว 2026-12-13 (R-ORI-2)**: `pub motors` กลายเป็น private + `motors_ref()` อ่านอย่างเดียว; ทางเขียนเดียวเหลือ `set...guard` — เทสต์ `forged_motor_state_does_not_escape_interp` + hook `#[cfg(test)]` เท่านั้นที่เขียนตรงได้ในเทสต์, production build เขียนตรงไม่ได้เลย (SPEC §12 ระบุ trust boundary แล้ว) | grep `motors.insert` พบจุดเดียว; `pub fn` APIs ทั้งหมดอยู่ใน lib |
| e | ใครเขียน safety suites 20+10 (สองชุด) ผู้เขียนเดียวกับผู้ออกแบบ checker ไหม ครอบกี่ failure class | **PARTIAL/UNKNOWN บางส่วน**: ทั้งสองชุดมาจาก author เดียว `hun-phase1 <hun@localhost>` ใน git (3956e44 baseline Phase1 รวม interpreter+exams+expected+specs ใน commit เดียว; 6ccbd85 เพิ่ม v2) — เป็นผู้เขียนเดียวกับ checker (`checker.rs` ก็ author เดียวกัน) จึงไม่ใช่หลักฐานอิสระ; ชุดที่ 1: 30 ไฟล์ (20 danger+10 safe), ชุดที่ 2: 30 ไฟล์เหมือนกัน; `expected/*.json` มีแค่ `kind`{value:20, compile_error:33, reject:4, trap:3} — ไม่มี failure-class taxonomy ระบุในไฟล์, ชื่อไฟล์ (d01…, e01…) ไม่บอก class | git log + Python อ่าน expected ทั้ง 60 ไฟล์; class ที่ต่างกันจริงต้องจัดประเภทเองจากเนื้อหาโปรแกรม (ยังไม่ได้ทำในรอบนี้) |
| f | NaN/inf/-0.0/denormal/overflow เข้า `set` ผ่านเลข/หาร/แปลงหน่วยได้ไหม | **REFUTED สำหรับ NaN/inf (มี guard) / CONFIRMED ช่องเล็ก -0.0**: `guard` ปฏิเสธ `!is_finite()` → reject+NaN sentinel ไม่เขียนมอเตอร์ (`checker.rs:698-704`); หารด้วยศูนย์ runtime → trap+HOLD (`:807-810`), i32 overflow → trap (`checked_* :820-836`), `to_int` เช็ก finite+fract+range → trap (`:725-728`). หน่วย: checker ตรวจ unit ตรง joint ทั้ง static (`Ty::F64` vs joint unit) และ runtime. **แต่** `-0.0rad` ผ่าน guard ได้และพิมพ์ `-0.00rad` — ค่า == 0.0 ในทางคณิตศาสตร์ ไม่ใช่รูมอเตอร์อันตราย แต่ไม่ canonical | PoC: `inf.hun`/`nan.hun` → `outcome:"reject"` rc=3 rejects=1 motors ว่าง; `negzero.hun` → `outcome:"ok"` motors `-0.00rad` rc=0 |

### ความเสี่ยงที่ยืนยันเพิ่มจากการตรวจนี้ (ยังไม่จัดระดับ — ต้องมี PoC แยกก่อน)
- **R-ORI-1 (จาก b) — ปิดแล้ว 2026-12-13 (D16)**: reflex นับ streak ติดต่อกันตรง SPEC §5 (เทสต์ `reflex_overrun_traps_only_after_10_consecutive_rounds` + `reflex_overrun_streak_resets_on_timely_round`); think overrun ตัดสินโดยเจ้าของโครงการแล้ว: นับอย่างเดียว ไม่ trap ไม่ว่าจะติดต่อกัน/สะสมกี่ครั้งใน v0 (regression `think_overrun_never_traps_counts_only`) — ไม่ใช่ช่องโหว่ที่รอแก้ แต่เป็นนโยบายที่บันทึกไว้; การเปลี่ยนต้องแก้ SPEC + backward-compat test ก่อน
- **R-ORI-2 (จาก d) — ปิดแล้ว 2026-12-13**: `Interp.motors` เป็น private, อ่านผ่าน `motors_ref()` อย่างเดียว, เขียนได้เฉพาะทาง `set...guard()`; SPEC §12 ระบุ trust boundary (โฮสต์ trusted ระดับ API แต่ไม่มี API เขียนมอเตอร์ตรง)
- **R-ORI-3 (จาก a)**: ไม่มี rate-limit เลย — ค่า `set` กระโดดจากปลายช่วงหนึ่งไปอีกปลายช่วงในก้าวเดียวได้ (PoC `jump.hun`) เป็นความเสี่ยงเชิงกายภาพตรง ๆ สำหรับมอเตอร์จริง

### Baseline ณ Orientation (MEASURED, 2026-12-13, HEAD `e741c70`)
- repo สะอาด (git status ว่างก่อน seat นี้) บน branch `hermes/long-term`
- `cargo test` (debug, ไม่มี `RUST_MIN_STACK`): **12 passed; 0 failed**
- `cargo test --release`: **12 passed; 0 failed**
- safety suites + fuzz: ยืนยันล่าสุดในรอบ D14 (danger_fail=0, safe_fail=0, fuzz 300 controlled) — ไม่รันซ้ำในรอบ Orientation นี้เพราะโค้ดไม่เปลี่ยน

### SPEC consolidation (Orientation ข้อ 3) — ยังไม่ได้ทำ
- `SPEC.md` == `SPEC-v0.2.md` แบบตัวต่อตัว (diff ว่าง); `SPEC-v0.1.md` ต่างที่ §3 (หน่วยมิติฟิสิกส์มีใน v0.2) — ปัจจุบันอ้างอิงกระจัดกระจาย: `src/checker.rs:1`, `src/parser.rs:1`, `safety-tests/INDEX.md:1`, `CONTRIBUTING.md:12` ยังอ้าง `SPEC-v0.1`/`SPEC-v0*`
- ยังไม่ย้ายไป `docs/archive/` ในรอบนี้: การย้ายไฟล์ + อัปเดตตัวอ้างอิงทุกจุดเป็นงานเอกสารแยกต่างหาก ให้เจ้าของยืนยันลำดับ (canonical = `SPEC.md` เนื้อหา v0.2) ก่อนลงมือ เพราะกระทบ contributor docs

## B44 (2026-12-13) — CONFIRMED แล้วแก้: fn-return provenance laundering (redteam-b44/a2)
- พบโดย independent spec-only red-team ชุดใหม่ adversarial/redteam-b44/ (18 probes, พยากรณ์ก่อนรัน): 17/18 ตรงพยากรณ์, breach 1 จุด a2_claim_launder_elbow.hun — `fn claim() -> rad { return unwrap_untrusted(proposal_shoulder) }` แล้ว `set elbow = guard(claim(), elbow)` รัน ok ขับ elbow (0.00rad) ทั้งที่ SPEC §6 ผูก proposal_shoulder กับ shoulder
- Root cause (MEASURED): AST checker จริง ๆ reject เคสนี้อยู่แล้ว (unwrap นอก present ใน Mode::Fn -> Missing -> Err) แต่ pipeline ตั้งแต่ B23 ใช้ HIR เป็น gate เดียว และ HIR ไม่เห็น: return node เป็น Unknown -> B14 return-check ข้าม Unknown; call node claim() มี .ty=F64(rad) จาก declared return -> set-site เห็น ordinary rad -> ผ่าน
- แก้ที่ต้นทางทั้งสองชั้น: ห้าม unwrap_untrusted ใน user-fn body โดยตรง (mirror B11 ที่ห้าม F64P เข้า fn เป็น argument) — AST: Mode::Fn reject; HIR: walk_expr Effect::Fn structural reject ไม่สน .ty (mutation F64(rad) re-annotation ยังจับได้, regression fn_return_cannot_launder_proposal)
- หมายเหตุขอบเขต: โปรแกรมถูกกฎทุกชุดเดิมไม่เคยใช้ unwrap ใน fn (ตรวจ grep ทั้ง repo) จึงไม่มี backward-compat break; unwrap ที่ถูกกฎอยู่ใน reflex ใต้ present เท่านั้นตาม SPEC §6
