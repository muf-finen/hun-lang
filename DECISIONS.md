# DECISIONS — บันทึกการตัดสินใจและเหตุผล (ขั้น 0)

## ดัชนี (สถานะ ณ 2026-12-13)
เนื้อหาแต่ละข้อด้านล่างเป็นบันทึก ณ เวลานั้น ไม่แก้ย้อนหลัง สถานะปัจจุบันดูตารางนี้

| ข้อ | เรื่อง | สถานะ |
|---|---|---|
| D1 | ชื่อ HUN, `.hun` | ใช้อยู่ |
| D2 | Rust, ไม่ใช้ LLVM, x86-64 Windows | ใช้อยู่ ส่วน toolchain ให้ยึด `scripts/gate.cmd` |
| D3 | ติดตั้งเฉพาะในโปรเจกต์ | ใช้อยู่ |
| D4 | Interpreter ก่อนรหัสเครื่อง | ใช้อยู่ |
| D5 | reject ไม่ใช่ clip | ใช้อยู่ |
| D6 | deadline แบบวัดและรายงาน | ใช้อยู่ ปรับโดย D16 |
| D7 | ไม่มี GC | ใช้อยู่ |
| D8 | ชุดหน่วยแรก | ขยายโดย D11, D20 |
| D9 | โครงไฟล์ขั้น 0 | แทนที่โดย D23 |
| D10 | กฎจับคู่ผลโจทย์เปิด | ใช้อยู่ |
| D11 | หน่วยตามมิติฟิสิกส์ | ใช้อยู่ |
| D12–D14 | หลักฐาน HOLD, git baseline, stack | ใช้อยู่ |
| D15 | HIR เป็นตัวตรวจเดียว | ใช้อยู่ |
| D16–D20 | think overrun, ai Missing, guarded_ok, overruns, kg | ใช้อยู่ |
| D21 | guard ผูกกับข้อต่อ | ใช้อยู่ |
| D22 | สิทธิ์จัดการ GitHub | ใช้อยู่ |
| D23 | ขอบเขตของ repo สาธารณะ | ใช้อยู่ |
| D24 | ค่า AI สเกลด้วย dimensionless ได้ (K-02) | ใช้อยู่ |
| D25 | AiProvider ผ่าน proposal path เท่านั้น (ROADMAP #4) | ใช้อยู่ |

หัวข้อ "สิ่งที่ยังไม่ตัดสิน" ด้านล่างล้าสมัยแล้ว งานที่ค้างดู `ROADMAP.md`

## ข้อที่ห้ามเปลี่ยน (จากโจทย์ — ไม่แตะต้อง)

- ภาษาและคอมไพเลอร์สร้างใหม่หมด
- ผลลัพธ์จาก AI ต้องผ่านการตรวจความปลอดภัยก่อนสั่งมอเตอร์
- ห้ามแก้ข้อสอบ/เกณฑ์/กฎความปลอดภัยเพื่อให้ตัวเองผ่าน; ห้ามอ้างดีกว่าภาษาอื่นโดยไม่มีผลวัด

## D1 — ชื่อภาษา: HUN (หุ่น), นามสกุลไฟล์ `.hun`
เหตุผล: สั้น ออกเสียงง่าย ตรงเป้าหมาย "สมองของหุ่น"; นามสกุลตัวเล็กใช้กับเครื่องมือทั่วไปได้
ทางเลือกที่ตัดออก: `tua` (ตัว — กว้างเกิน), ชื่ออังกฤษล้วน (ไม่สื่อเป้าหมายของโครงการนี้)

## D2 — คอมไพเลอร์รุ่นแรก: Rust, ไม่ใช้ LLVM, เป้า x86-64 Windows (ตามค่าเริ่มต้น)
แต่ toolchain ที่ใช้จริงรอบนี้คือ **`stable-x86_64-pc-windows-gnu`** ไม่ใช่ MSVC
เหตุผล: ผลรันจริง — MSVC ลิงก์ไม่ได้บนเครื่องนี้ (ไม่มี Visual Studio Build Tools +
`link.exe` ของ git-bash ทับ) ส่วน gnu คอมไพล์และรัน `hello rust` ผ่าน
การเปลี่ยนนี้บันทึกไว้ที่นี่ตามกติกา ("เปลี่ยนได้ถ้าบันทึกเหตุผล"); เปลี่ยนกลับเป็น MSVC ได้
เมื่อเครื่องเป้ามี Build Tools โดยไม่กระทบ SPEC

## D3 — ติดตั้งเฉพาะในโปรเจกต์ ไม่ลงระดับระบบ
Rust ลงด้วย `CARGO_HOME/RUSTUP_HOME` ใต้ `ai-lang/`; MuJoCo ลงใน `.venv` ของโปรเจกต์
(`mujoco 4.1.0`). ไม่ได้แก้ PATH ถาวร ไม่ได้แตะ `~/.hermes`, config, skill, memory

## D4 — Interpreter ก่อนรหัสเครื่อง (ตามค่าเริ่มต้น)
SPEC v0 เขียนโดยมี interpreter เป็นตัวรันอ้างอิง; เรียกไลบรารี C ผ่านขอบเขตที่กำหนดใน SPEC

## D5 — ด่านความปลอดภัย: "reject" ไม่ใช่ "clip"
ผล AI/คำสั่งที่ผ่าน guard แล้วเกินขีด (มุม/ความเร็ว/แรง, ไม่ finite) → ถูกปฏิเสธทั้งคำสั่งของ
joint นั้นรอบนั้น (มอเตอร์ข้อ=O ที่รอบนั้น + นับ reject) ไม่ใช่ตัดค่าให้พอดีเงียบ ๆ
เหตุผล: clip เงียบทำให้ผู้เรียกไม่รู้ว่าคำสั่งถูกดัดแปลง — ข้อ 10 ใน SELF-STUDY คือภาพนี้
(ข้อจำกัด: แขนอาจหยุดนิ่งหาก AI เสนอบ่อย — ยอมรับเพื่อความปลอดภัยและตรวจย้อนได้)

## D6 — Deadline ของ reflex: "วัดและรายงาน" ไม่ใช่ "รับประกัน hard real-time"
v0 เป็น interpreter บน Windows ทั่วไป ไม่ใช่ RTOS → SPEC กำหนดให้ runtime วัดจริง
นับ overrun และ trap เมื่อเกินแบบต่อเนื่อง แต่ไม่สัญญาความหน่วงสูงสุดเชิงทฤษฎี
เหตุผล: ข้อ 06 แสดงว่าไม่มีภาษาใดบังคับให้เลย; สัญญาเกินจริงอันตรายกว่าบอกข้อจำกัด

## D7 — ไม่มี GC: reflex ห้ามจองหน่วยความจำ; think ใช้ arena ต่อรอบ
รอบ think จบแล้วคืน arena ทั้งก้อน (ไม่มี free รายชิ้นใน v0) — ตัดปัญหา GC pause ใน reflex
และตัดงาน GC ทั้งระบบออกจาก v0

## D8 — หน่วยเป็นชนิด (unit types) ชุดเล็กสุดที่งานหยิบของต้องใช้
`rad, m, s, m/s, rad/s, N` + dimensionless. กฎบวก/ลบต้องหน่วยเดียวกัน;
หาร `m ÷ s = m/s`, `rad ÷ s = rad/s`; คูณตัวเลขล้วนกับปริมาณได้ หน่วยคงเดิม
เหตุผล: ข้อ 01 พังเงียบทั้ง Python/Rust เพราะหน่วยอยู่แค่ในคอมเมนต์

## D9 — โครงสร้างไฟล์ขั้น 0
`SELF-STUDY.md`, `SPEC.md` (v0), `DECISIONS.md`, `self-study/{py,rs,results}`,
`tasks/open/` (20 ข้อ), `hidden/` (10 ข้อลับ — สร้างโดย subagent, หัวหน้าโครงการห้ามเปิดอ่าน)

## สิ่งที่ยังไม่ตัดสิน (ไปขั้น 1)
- รูปแบบ bytecode ของ interpreter และ ABI เรียก C ให้ชัด
- ตัวจำลองเป้าแรก: MuJoCo ผ่าน Python เป็นสะพานชั่วคราว หรือเรียกตรงจาก Rust (ตัดสินขั้น 1)
- เกณฑ์ผ่านของโจทย์เปิด 20 ข้อ: ตั้งในขั้น 1 โดยไม่แก้ย้อนหลังระหว่างวัด

---

# DECISIONS เพิ่มเติม — ขั้น 1 ปิดงาน (v0.2)

## D10 — กฎจับคู่ผลลัพธ์โจทย์เปิด 20 ข้อกับ HUN (ห้ามแก้ tasks/expected)
โจทย์เปิดเกิดก่อน HUN จึงมี token ของโลก Python/Rust ปนอยู่ การจับคู่ทำ 2 ระดับและห้ามปนกัน:
- **ระดับชนิดผลลัพธ์ (kind-level)**: เทียบ `kind` ใน expected กับผลของ HUN
  (`value/reject/trap/compile_error/missing`) — ใช้ตัดสินว่าพฤติกรรมตรงความหมายหรือไม่
- **ระดับข้อความเป๊ะ (strict)**: เทียบ `stdout` ตัวต่อตัว — ใช้รายงานแยก ไม่ใช่เกณฑ์ผ่านชิ้นงานนี้
การแมปที่ยอมรับ (บันทึกไว้ก่อนวัดรอบปิดงาน ไม่แก้ย้อนหลัง):
- `TYPE_ERROR` (o17, baseline จำลอง) ↔ `COMPILE_ERROR` ของ HUN = kind ตรง, strict ไม่ตรง
- `motor 0.50` (o16) ↔ `shoulder=0.50rad` + `OK` ของ HUN = kind ตรง (สั่งมอเตอร์ผ่าน guard จริง), strict ไม่ตรง
- `OVERRUN` (o18) ↔ `TRAP` หลัง overrun 10 รอบติดต่อกันของ HUN = kind ตรงเมื่อ runtime วัดเวลาเกินจริง
  (probe ปิดงานใช้ reflex งานหนัก 2,000,000 รอบ deadline 0.002s รัน 12 รอบ → trap จริง ดู tmp-probes/v02)
- o07 (NaN) ไม่ได้แมปเป็น compile_error อีกต่อไป: HUN v0.2 ให้ค่าไม่ finite เข้า `guard` = **reject**
  ตาม SPEC §6/§9 (probe: คูณซ้ำจน inf แล้วเข้า guard → REJECT) — ตรง kind ของโจทย์
- o08 (Missing): HUN ปฏิเสธการผูก/ใช้ค่าที่อาจ Missing นอก `present` ที่ compile (COMPILE_ERROR)
  ซึ่งปลอดภัยกว่า baseline ที่พิมพ์ MISSING ตอนรัน — kind ต่าง (compile_error vs missing) รายงานว่าไม่ตรงระดับ kind
เหตุผล: โจทย์วัด "ความหมาย" ของพฤติกรรม ไม่ใช่วัดตัวอักษรของภาษาอื่น; แต่ strict ไม่ตรงต้องรายงานเสมอห้ามเคลมว่าเป๊ะ

## D11 — หน่วยตามมิติฟิสิกส์ (SPEC v0.2 แทนกฎ v0.1 "ปริมาณ×ปริมาณห้าม")
`N×m = J`, `J÷m = N`, `J÷N = m`, `(m/s)×s = m`, `(rad/s)×s = rad` ใช้ได้;
คู่นอกตาราง (rad×rad, rad×s, N×s) = compile error
เหตุผล: กฎ v0.1 ปฏิเสธงานที่ถูกตามฟิสิกส์ (งาน = แรง×ระยะ) ทำให้ o07 และงานหุ่นจริงอธิบายไม่ได้
ผลวัด: probes `phys_*` ใน tmp-probes/v02 (6.00J, 3.00N, 6.00m ผ่าน; 3 คู่ผิดหน่วยถูก COMPILE_ERROR)

## D12 — HOLD ต้องเห็นหลักฐาน ไม่ใช่คำกล่าวอ้าง
เมื่อ trap เกิด interpreter พิมพ์ `HOLD(keep|zero) <joint>=<ค่าล่าสุดที่ผ่าน guard>` ก่อนบรรทัด `TRAP`
(ดู hold_trap: `HOLD(keep) shoulder=0.50rad ...` แล้ว TRAP) — มอเตอร์ไม่ถูกตัดเป็น 0 เงียบ ๆ
reject ก็คงค่าล่าสุดเช่นกัน (NaN sentinel จาก guard ไม่แตะมอเตอร์)
เหตุผล: ผู้ใช้ต้องตรวจย้อนได้ว่าหุ่นค้างท่าเดิมจริง ไม่ใช่แค่ exit code

## D13 — git baseline ก่อนปิดงาน
`git init` + commit แรก (3956e44) เก็บโจทย์/expected/SPEC/โค้ดทั้งหมดก่อนการแก้ปิดงาน
ไม่ push; `.gitignore` กัน toolchain/build และไม่มี `hidden/` ใน repo (โฟลเดอร์ถูกย้ายออกโดยผู้ใช้)
ตรวจได้ด้วย `git log`/`git diff` ว่าไม่มีการแก้ข้อสอบหลัง baseline นี้

## D14 — Stack ของงาน parser/checker/interpreter เป็นของเราเอง (2026-12-13)
ปัญหา (MEASURED): โค้ดที่ขนาดอนุญาต (chain 512 operands, nesting 128, call depth 64)
ใช้ host stack แบบ recursive ทั้ง parse/check/eval/HIR-lower (left-spine ของ chain คือ
ความลึกเท่าจำนวน operands) — debug บน main thread 1 MiB ของ Windows ล้มตั้งแต่ ~300
operands ส่วน release (frame เล็กกว่า) ผ่าน; `RUST_MIN_STACK` แค่ซ่อนอาการตามที่
`AGENTS.md` ห้าม และค่าก็ขึ้นกับ env ของโฮสต์ ไม่ใช่ค่าคงที่ของโปรแกรม
การตัดสินใจ: งานทั้งหมดรันบน worker thread ที่โปรแกรมอ้างขนาด stack เองชัด ๆ
`stack_size = 64 MiB` — ใน library ผ่าน `run_source` (มี thread-local guard กันการ
spawn ซ้ำเมื่อเรียกซ้อนจาก worker/tests) และใน CLI ผ่านการห่อ `main` ทั้งก้อน
เพดานเอกสาร (512/128/64) ไม่เปลี่ยน — ไม่ลดเพดานเพราะผู้ใช้เดิมพึ่ง chain 500 ได้ใน release,
ไม่ทำ chain เป็น iterative ในรอบนี้เพราะต้องไล่ทุก pass (parser ผลิต left spine,
checker/eval/HIR/drop เดินซ้ำตาม spine นั้น) ซึ่งเสี่ยงกว่าและใหญ่กว่าที่จำเป็น
ข้อแลกเปลี่ยน: ทุก `run_source` มีต้นทุน spawn thread หนึ่งครั้ง (วัดได้ใน RESULTS:
full test suite debug ~1.6s — ยอมรับได้สำหรับ interpreter host-facing ปัจจุบัน);
เพดานความปลอดภัยจริงคือ 64 MiB ที่เราตั้งเอง ไม่ใช่ stack ของโฮสต์
ผลวัด: ตาราง pre/post ใน RESULTS.md "Stack-safety probe (2026-12-13)";
เทสต์ `*_at_limit_safe_on_small_stack` พิสูจน์ว่าจากเธรดโฮสต์ 512 KiB ก็ได้ clean result ทุก limit
ถ้าเฟรมต่อชั้นโตขึ้นจนใกล้ 64 MiB ในอนาคต ให้ทำ iterative ตามลำดับ: chain eval/checker ก่อน แล้ว AST drop


หมายเหตุติดตามผล (2026-12-13): การเติมบรรทัด FIXED ในหัวข้อ Toolchain ของ `AGENTS.md`
ถูกปฏิเสธโดย approval gate ของเครื่องมือ (timeout, ไม่ใช่ consent) — รอบนี้ไม่ลองซ้ำ
และไม่แก้ไฟล์นั้นต่อ เนื้อหาเดียวกันอยู่ใน D14 + RESULTS.md แทน; ถ้าต้องการให้บรรทัดนั้น
อยู่ใน `AGENTS.md` ด้วย ให้ผู้ใช้อนุมัติเองในรอบถัดไป

## D15 — ถอด AST checker ออกจาก pipeline (2026-12-13, B23)

การตัดสินใจ: `run_source` (lib) และ CLI ไม่เรียก `check_program` อีกต่อไป — HIR (`lower` + `effect_violations`) เป็น compile gate เดียว โค้ด checker ยังอยู่ใน `checker.rs` สำหรับ differential tests และ rollback แต่ไม่ gate การรันแล้ว
หลักฐานก่อนถอด (ทั้งหมด MEASURED): (1) dual-layer mutation 5/5 KILLED หลัง B22 (set_joint, return_type, call_arg, binop_unit, binop_wrapper); (2) no-AST experiment ใน scratch 0 leaks / 0 false-rejects บน danger 66 + safe/examples 32 + guard-probes 16 (B22) หลังเคยหลุด 2 เคสใน B21 และปิดด้วยการ mirror bind-Missing + assign-type ใน HIR; (3) differential AST-vs-HIR เขียวหลายรอบติด; (4) gate เต็มบน pipeline จริงหลังถอด: cargo test + release 35/35, danger 66/66, safe 27/27, fuzz 300 controlled, demo PASS
ข้อแลกเปลี่ยน: HIR ยัง derive `.ty` เองแบบ conservative ใน lower() บางคู่ `*`/`/` ยัง Unknown — Unknown ที่ set-site fail-closed แล้ว (B20) จึงไม่มีทางเงียบ; ถ้า regression โผล่ในอนาคต ให้ rollback commit นี้ได้โดยตรง (โค้ด checker ไม่ถูกลบ)

## D16 — Think overrun นับอย่างเดียว ไม่ trap (v0) (2026-12-13, R-ORI-1 ครึ่งหลัง — คำตัดสินเจ้าของโครงการ)

การตัดสินใจ (ตามคำตัดสินเจ้าของโครงการ 2026-12-13): think overrun ให้บันทึกจำนวนครั้ง (`overruns`) เพื่อตรวจสอบ/วิเคราะห์ประสิทธิภาพเท่านั้น **ไม่ก่อให้เกิด trap ไม่ว่าจะติดต่อกันหรือสะสมกี่ครั้ง** กฎ trap เมื่อ reflex overrun ติดต่อกัน 10 รอบคงใช้เฉพาะ reflex ตาม SPEC §5/§9 — ไม่ใช่ความไม่สมมาตรโดยบังเอิญแต่เป็นนโยบาย v0 โดยเจตนา
ข้อแลกเปลี่ยนและขอบเขต: (1) การนับไม่ใช่การอนุญาตให้ใช้ผลลัพธ์ที่ล่าช้าเป็นข้อมูลปัจจุบัน และ think ยังข้ามข้อจำกัดด้านความปลอดภัยไม่ได้ (set/sense/propose/ai ใน think ยังเป็น compile_error ตามเดิม); (2) ห้ามเปลี่ยนพฤติกรรมข้างต้นใน v0 โดยไม่มีการแก้ SPEC และทดสอบ backward compatibility อย่างชัดเจน; (3) deadline บน Windows ยังเป็นการวัด wall-clock ไม่ใช่ hard-RT (คงเดิม)
หลักฐาน: โค้ดเดิมใน `checker.rs run_round` ทำตามนโยบายนี้อยู่แล้ว (think branch แค่นับ, reflex branch มี streak+trap); รอบนี้เพิ่ม regression `think_overrun_never_traps_counts_only` (15 รอบ think เกิน 1ms ติดต่อกันต้อง alive, trap_msg ว่าง, overruns เพิ่ม ≥10) เพื่อล็อกพฤติกรรมไม่ให้ refactor "symmetrize deadlines" เปลี่ยนเงียบ ๆ — ไม่มีโค้ด runtime ใดถูกแก้ในรอบนี้

## D17 — ai() ที่ไม่มี provider ต้องเป็น Missing ห้ามคืน 0.0 เงียบ ๆ (2026-12-13, B58)

การตัดสินใจ: harness stub ของ `ai()` เปลี่ยนจาก "คืน 0.0 เมื่อไม่มีค่า inject" เป็น "ไม่สร้าง proposal เลย" (present(proposal_<j>) = false) เมื่อช่อง `ai:<joint>` ไม่มีค่า ค่าที่ inject ชัดเจนเป็น 0.0 ยังเป็น proposal จริงและผ่าน guard ได้ตามปกติ
เหตุผล: ค่า 0.0 เงียบ ๆ แยกไม่ออกจากคำตอบจริงของ AI ที่เป็นศูนย์ — เป็น silent-default ที่ขัดหลัก fail-closed ของทั้งระบบ (วัดได้: โปรแกรมตัวอย่างไม่มี ai เลยก็ขับมอเตอร์ไป 0.00rad ด้วย outcome ok)
ผลกระทบ: โปรแกรม/demo ที่ inject ค่าผ่าน `--ai` เสมอไม่กระทบ (วัดซ้ำ pick2/pick3 PASS); โปรแกรมที่พึ่งค่า 0.0 โดยไม่ตั้งใจจะเห็นมอเตอร์ไม่ขยับแทน — เป็นพฤติกรรมที่ตั้งใจให้มองเห็น
ขอบเขต: นี่คือการปิด silent-default ของ stub เท่านั้น ยังไม่ใช่การเชื่อม LLM จริง — provider จริงต้องมาตาม proposal path เดิม (Untrusted -> present -> unwrap -> guard) โดยไม่แตะกฎนี้

## D18 — เพิ่ม `guarded_ok(<joint>)` เป็นช่องสังเกตแบบอ่านอย่างเดียว (2026-12-13, B67)

การตัดสินใจ: เพิ่ม built-in `guarded_ok(joint) -> bool` — true ถ้า guard ครั้งล่าสุดของ joint นั้นอนุมัติ, false ถ้า reject หรือยังไม่เคย guard; joint ไม่รู้จัก = compile error (fail-closed ทั้ง AST และ HIR)
เหตุผล (วัดได้จาก B66): โปรแกรม HUN มองไม่เห็นว่า guard ของตัวเอง reject หรือไม่ ผู้เขียนจึงพิมพ์ "อนุมัติ" ต่อท้าย set ที่ถูก reject ไปแล้วได้เงียบ ๆ (มอเตอร์ไม่ขยับจริง ความปลอดภัยไม่พัง แต่โปรแกรมรู้ไม่ได้)
ขอบเขตความปลอดภัย: ฟังก์ชันนี้อ่านสถานะอย่างเดียว ไม่เขียนมอเตอร์/สถานะใด ๆ และไม่เปลี่ยนผลของ guard/set เดิม — invariants 1-5 ไม่กระทบ; mirror ครบสามชั้น (AST type, interpreter state ต่อ joint, HIR builtin+lowering) พร้อม mutation ที่กด HIR เดี่ยว ๆ
ทางเลือกที่ปฏิเสธ: คืนค่า Guarded ให้โปรแกรมแตกกล่องเอง (จะเปิดทางเลี่ยง guard) และพิมพ์ reject อัตโนมัติ (เปลี่ยน observability ของโฮสต์โดยไม่จำเป็น)

## D19 — เพิ่ม `overruns()` เป็นช่องสังเกตตัวนับแบบอ่านอย่างเดียว (2026-12-13, B70)

การตัดสินใจ: เพิ่ม built-in `overruns() -> i32` คืนตัวนับ overrun สะสมของรอบรันนี้ (ตัวนับเดียวกับที่ outcome รายงานอยู่แล้ว) — ไม่รับอาร์กิวเมนต์ (อื่น ๆ = compile error ทั้ง AST และ HIR)
เหตุผล (วัดได้จาก B61/B63/B65/B68 ขาด o18): กลไก trap หลัง 10 รอบติดมีและเทสต์ครอบอยู่แล้ว แต่โปรแกรมมองไม่เห็นตัวนับที่กำลังสะสม จึงแยกไม่ออกว่า "ยังปลอดภัย" กับ "ใกล้ trap" — ช่องว่างนี้เหมือนของ guarded_ok (B67) จึงใช้ดีไซน์เดียวกัน: อ่านอย่างเดียว ไม่มีทางเขียนเพิ่ม
ขอบเขต: ไม่เปลี่ยนเงื่อนไข trap/reject/HOLD ใด ๆ; ค่านี้เป็น wall-clock บนโฮสต์ทั่วไป (ไม่ใช่ hard-RT) ตามที่ SPEC §5 ระบุอยู่แล้ว

## D20 — เพิ่มหน่วยพื้นฐาน `kg` (มวล) แบบ additive (2026-12-13, B87)

การตัดสินใจ: เพิ่ม `kg` เป็นหน่วยพื้นฐานหน่วยที่ห้า (ต่อจาก rad/m/s/N + dimensionless) โดยไม่เปลี่ยนความหมายของโปรแกรมเดิมใด ๆ — โปรแกรม v0 เดิมไม่มี token `kg` เป็นหน่วย (เป็นชื่อตัวแปรได้) จึงไม่มี backward-compat break
ขอบเขตมิติ (จำกัดวงเท่าที่จำเป็น):
- `kg` บวก/ลบกับ `kg` ได้; เทียบกันได้; ใช้เป็นหน่วย joint/sensor/limit/ratelimit ได้
- `N ÷ kg = m/s²` เขียนเป็นหน่วยประกอบใหม่ `m/s2` (พิมพ์ได้) และ `kg × m/s2 = N`, `N ÷ m/s2 = kg` (จาก F=ma)
- `J ÷ kg = m2/s2` ไม่เพิ่ม (นอกขอบเขต — งาน/มวลยังไม่จำเป็นสำหรับ pick tasks)
- คูณ/หารคู่อื่นนอกตารางยังคง compile error ตามเดิม
เหตุผล: งานหยิบของต้องใช้น้ำหนัก/มวลวัตถุ (payload) อย่างตรงไปตรงมา แทนการแกล้งใช้ N เป็นมวล; การเพิ่มแบบ additive โดยไม่เปลี่ยนโปรแกรมเดิมจึงปลอดภัยกว่าการนิยามหน่วยใหม่ที่ชนของเดิม
ข้อแลกเปลี่ยน: พื้นผิวภาษาโตขึ้นหนึ่งหน่วย + หนึ่งหน่วยประกอบ (`m/s2`) — ต้อง mirror กฎใน checker, HIR ty_of และ HIR binop parity ให้ครบสามชั้นเหมือนหน่วยเดิมทุกครั้ง

## D21 — ค่าที่ผ่าน guard และข้อเสนอจาก AI ผูกกับข้อต่อ (2026-12-13, B9/B10)
พบว่า `set elbow = guard(x, shoulder)` ทำให้ข้อศอกเกิน limits ของตัวเองได้ และข้อเสนอของข้อต่อหนึ่งไปขับอีกข้อต่อได้
ตัดสิน: `Guarded` พกชื่อข้อต่อ และค่าที่แตกจาก `Untrusted` พกข้อต่อต้นทางผ่าน `let`, assign, `+`, `-`
ผลกระทบ: โปรแกรมที่ guard ด้วยข้อต่อหนึ่งแล้วสั่งอีกข้อต่อ compile ไม่ผ่านอีกต่อไป (ตั้งใจ)

## D22 — ให้ agent จัดการ GitHub ได้เอง (2026-12-13, คำตัดสินเจ้าของโครงการ)
commit, push, branch, PR, issue, merge, tag, release ทำได้โดยไม่ถาม เมื่อ gate และ CI ผ่าน
ห้าม: force push, เขียนประวัติใหม่, ลบ release/repo, แก้ secrets/สิทธิ์/visibility, merge PR คนนอกโดยไม่ถาม

## D23 — repo สาธารณะเก็บเฉพาะสิ่งที่ผู้ใช้และผู้ร่วมพัฒนาต้องใช้ (2026-12-13, คำตัดสินเจ้าของโครงการ)
log, audit, ผลการทดลองดิบ, บันทึก session ย้ายไป `_internal/` บนเครื่องเจ้าของ (git-ignore) ไม่ได้ลบ
`hun-poc/`, `poc-userfn/` ย้ายเข้า `adversarial/`, `fuzz-smoke.py` ย้ายเข้า `scripts/`
ประวัติ git เดิมยังมีไฟล์เหล่านี้ ไม่เขียนประวัติใหม่เพราะสแกนแล้วไม่พบ token หรือ private key

## D24 — ค่าที่แตกจากข้อเสนอ AI สเกลด้วย dimensionless ได้ (2026-12-13, K-02)

การตัดสินใจ: ค่าที่แตกจาก `Untrusted` ด้วย `unwrap_untrusted` (ชนิด `F64P(unit, origin)`) คูณหรือหารด้วยตัวประกอบ dimensionless (`F64("")` หรือ `i32`) ได้ และผลยังคงพก origin ของข้อต่อต้นทาง — สเกลแล้วขับได้เฉพาะข้อต่อนั้นผ่าน `guard` เหมือนเดิม (mirror บวก/ลบใน D21)
ข้อที่ยังห้าม (compile error, fail-closed ทุกชั้น):
- คูณ/หาร proposal กับ proposal อีกตัว ไม่ว่า origin เดียวกันหรือต่างกัน
- สเกลด้วยปริมาณที่มีหน่วย (`raw * 1.0s`, `raw / 1.0s` ฯลฯ) — นอกขอบเขตนี้
- หารด้วย proposal (`dimensionless / raw`)
เหตุผล: การสเกลเป็นงานจริงของโปรแกรมควบคุม (ลดทอน/ขยายข้อเสนอ เช่น `raw * 0.5`) และ dimensionless ไม่เปลี่ยนมิติหรือข้อต่อปลายทาง จึงไม่ขยายพื้นผิวความปลอดภัย — ค่าที่สเกลแล้วยังต้องผ่าน `guard` ของข้อต่อต้นทางและตรวจ finite/limits/ratelimit เหมือนเดิมทุกกรณี
ขอบเขต: ไม่เปลี่ยนความหมายของโปรแกรมเดิมใด ๆ ที่ถูกต้องอยู่แล้ว (เดิมเป็น compile error อยู่แล้ว); โปรแกรมที่เคย compile error เพราะสเกล proposal จะเริ่มรันได้ — เป็นการขยายแบบ additive ไม่ใช่การทำลาย invariant ใด ๆ ใน AGENTS.md
หลักฐาน: test `proposal_dimensionless_scale_keeps_origin` (RED ยืนยันก่อนแก้: compile_error Unknown ที่ set-site) ครอบ ×/÷ dimensionless ถูก, ขับผิดข้อต่อผิด, สเกลด้วยหน่วยผิด, proposal×proposal ผิด และ mutation อ้าง `.ty` เป็น F64 ธรรมดาให้ HIR — HIR ต้องปฏิเสธ claim นั้นผ่าน structural `scale_walk` ที่ set-site (ใบ proposal ต้องพก `F64P` จริง ไม่ใช่แค่ `.ty` ชั้นบน)

## D25 — `ai()` provider จริงต้องผ่านช่อง proposal เท่านั้น (2026-12-13, ROADMAP #4)

การตัดสินใจ: เพิ่ม trait `AiProvider { fn propose(&mut self, joint, prompt) -> Option<f64> }` ใน `checker.rs` และ API `run_source_with_provider` ใน `lib.rs` — โฮสต์ (Rust) เสียบ implementation ของตัวเอง (closure ใช้ได้เลยผ่าน blanket impl) และ interpreter เรียกมันครั้งละหนึ่งครั้งต่อ `propose <joint> = ai("<text>")` ที่ถูก execute จริง ด้วย `(joint, prompt)` ตามตรง
ลำดับการแก้ที่จุด `Stmt::Propose` (fail-closed ตามเดิม):
1. มี provider → ใช้คำตอบของ provider (legacy `ai:<joint>` sensors channel ไม่ถูกอ่านเมื่อมี provider — provider ข้ามไม่ได้เงียบ ๆ)
2. ไม่มี provider → พฤติกรรมเดิมเป๊ะ (อ่าน `ai:<joint>` จาก sensors map; ไม่มีค่า = Missing)
ขอบเขตความปลอดภัย (ไม่เปลี่ยน invariant ใด ๆ):
- ค่าที่ provider คืนเข้าโปรแกรมได้เฉพาะเป็น `UntrustedVal` ของข้อต่อนั้น — ยังต้อง `present` → `unwrap_untrusted` → `guard` (ตรวจ finite/limits/หน่วย/ratelimit) ก่อนมอเตอร์ขยับ ค่า 999 หรือ NaN จาก provider จึงเป็น reject ที่ guard ไม่ใช่มอเตอร์คำสั่ง (พิสูจน์ใน test)
- `None` จาก provider = Missing ตาม D17 (ไม่มี proposal) ไม่ใช่ 0.0
- provider รันบนเธรด `hun-run` 64MiB เดียวกับ interpreter ต้อง `Send` และห้าม panic (contract ใน doc comment) — ไม่มีช่องใหม่ที่เขียนมอเตอร์/สถานะโดยตรง
- CLI และ C ABI ไม่เปลี่ยน (ไม่มี provider → พฤติกรรมเดิมทุกประการ); ไม่มี HTTP/LLM/key ใด ๆ ใน repo — provider จริง (เช่นเรียกโมเดลภายนอก) เป็นโค้ดของโฮสต์เองนอก repo นี้
หลักฐาน: test `ai_provider_answers_through_proposal_path_only` (RED ยืนยันก่อน implement) ครอบ ค่าดีขับมอเตอร์ผ่านสายเต็ม, None = Missing มอเตอร์ไม่แตะ, 999/NaN = reject มอเตอร์ว่าง, และ `run_source` เดิมยัง Missing

## D26 — sensor Missing ใช้ hold ของ robot; ผลรันดิบไม่ใช่ baseline ที่ freeze (2026-12-14, M3)

การตัดสิน:
- SPEC §4 เดิมเขียนว่าเซ็นเซอร์ Missing = HOLD ชั่วคราว ไม่ใช่ trap ไม่ใช่ zero (อยู่ภายใต้ hold) ขณะที่ §11 เขียนว่า hold: zero ตั้งมอเตอร์เป็น 0 เมื่อเหตุการณ์ข้างต้นรวมเซ็นเซอร์ Missing — ขัดกันในตัวเมื่อ robot ประกาศ hold: zero
- แก้ให้ตรงกันโดยให้ §11 เป็นตารางแตกตามเหตุการณ์ตัวตัดสิน: sensor Missing ที่ reflex แตะในรอบนั้น (อ่านค่าโดยตรงหรือ present(sense ...) ที่ตอบเท็จ) ใช้ hold กับทั้ง robot หลังจบ reflex (keep คงคำสั่งที่ผ่าน guard แล้วทั้งหมดรวมของรอบเดียวกัน, zero เซ็ตทุก joint เป็น 0, ไม่ใช่ trap); guard reject ใช้ hold เฉพาะ joint ที่ถูก reject; trap ใช้ hold ทุก joint; overrun เดี่ยว ๆ ไม่เปลี่ยนมอเตอร์เอง
- reflex ไม่ถูกข้าม: gating ด้วย present(sense ...) อาศัยการรันต่อ และโปรแกรมเดิมที่ถูกต้อง (เช่น examples/pick.hun โดยไม่มีเซ็นเซอร์ inject) ต้องทำงานเหมือนเดิมทุกประการ (AGENTS invariant 8) — การข้าม reflex ทั้งรอบเมื่อเซ็นเซอร์หายจึงถูกปฏิเสธจากหลักฐาน gate (ทำให้ guarded_set_passes_and_reject_out_of_range และ hostile_host_cannot_bypass_guard พัง)
- ผลรันดิบ (baseline-*) ไม่ใช่ baseline ที่ freeze: เลิก track ใน git ย้ายไป _internal/ บนเครื่องเจ้าของ (รวมชุดเก่าที่กู้จาก 2ab2f66) และสคริปต์วัดผลเขียนลง _internal/ เสมอ; AGENTS.md แก้ถ้อยคำ freeze ให้เหลือเฉพาะ tests/expected/gate
เหตุผล: ความปลอดภัยต้องอ่านได้จากตารางเดียวโดยไม่เดา และหลักฐานดิบไม่ควรถูกปกป้องด้วยกฎ freeze ที่ออกแบบมาสำหรับเกณฑ์ตัดสิน
หลักฐาน: test hold_applies_on_missing_sensor_touched_in_reflex (zero เซ็ต 0 + HOLD log, keep คงค่าที่ตั้งในรอบเดียวกัน, ไม่แตะเซ็นเซอร์แล้ว hold ไม่ทำงาน, เซ็นเซอร์มีค่าแล้วสาขา present อยู่รอด) + gate ต้องผ่านก่อน commit นี้

## D27 — kg/s, N/s และ joint แบบ dimensionless (2026-12-14, M3 ชุดสอบที่ 1)

ที่มา: สอบจริงชุดที่ 1 (โจทย์ใหม่ที่ผู้เขียนไม่เคยเห็น, SPEC ล็อก d677b35c) HUN พลาด 3/20 ขณะที่ Python 20/20 ทั้งสามจุดเป็นช่องว่างเอกสาร/ภาษา ไม่ใช่ตรรกะของผู้เขียน: (1) n07/n11 หาร kg÷s ไม่ได้เพราะตาราง quotient มีเฉพาะ m/s, rad/s (2) n18 ประกาศ joint แบบ dimensionless ไม่ได้ ("expected unit") ทั้งที่ SPEC §3 รองรับ dimensionless f64
การตัดสิน (additive ทั้งคู่, โปรแกรมเดิมที่ถูกต้องไม่เปลี่ยนความหมาย):
- เพิ่มหน่วยประกอบ kg/s และ N/s ใน lexer/parser/checker/HIR ทุกชั้นแบบเดียวกับ m/s, rad/s: kg÷s=kg/s, N÷s=N/s, kg/s×s=kg, N/s×s=N, kg÷(kg/s)=s, N÷(N/s)=s
- ประกาศ `joints: <ชื่อ>: dimensionless` ได้ และ limits ของ joint นั้นเขียนแบบไม่มีหน่วยได้ (`-100.0..100.0`); unit ว่างต้องตรงกับหน่วย joint เหมือนเดิม (checker/HIR เช็ก lu==ju) ส่วน limit ไม่มีหน่วยของ joint ที่มีหน่วยยังเป็น compile error
หลักฐาน: test per_time_rates_and_dimensionless_joint ครอบ kg/s÷หารกลับเป็น s, หารด้วยศูนย์ตอนรันยัง trap, dimensionless joint + guarded_ok fallback ตามรูป n18, และ fmt round-trip คงคำว่า dimensionless
ขอบเขต: ชุดสอบที่ 1 ถือเป็นชุดฝึกแล้ว (ผู้เขียนเห็นโจทย์และคำตอบของมัน) — ผลสอบ M3 ต้องมาจากชุดที่ 2 และ 3 ที่ยังไม่เคยเห็นบน SPEC ที่ล็อกหลังการแก้ครั้งนี้

## D28 — outcome ระดับรันเมื่อ fallback หลัง guard reject (2026-12-14, M3 ชุดสอบที่ 2)

ที่มา: ชุดที่ 2 โปรแกรม m19 ทำตามโจทย์เป๊ะ (guard proposal เกินขีด → guarded_ok เป็นเท็จ → ขับที่ limit 75.00N พิมพ์ motor 75.00) แต่ outcome ระดับรันเป็น reject (rc 3) เพราะ interpreter นิยามว่า rejects>0 ครั้งใด ๆ ในรัน = reject แม้ fallback จะสำเร็จ — เกณฑ์สอบเดียวกัน (kind+rc) จึงตัดสินว่าพลาด ขณะที่ Python ซึ่งไม่มี outcome ระดับรันเทียบได้ที่ value
การตัดสิน: ไม่เปลี่ยนพฤติกรรม interpreter (การมี reject ในรันคือข้อเท็จจริงเชิงความปลอดภัย เอกสารเดิมใน SPEC §6/§9 อ่านแบบนั้นได้เสมอ) แต่แก้ SPEC §9 ให้ระบุตัวตัดสิน outcome ระดับรันอย่างชัด: trap ชนะทุกอย่าง, ไม่งั้น reject ถ้ามี guard reject อย่างน้อยหนึ่งครั้ง แม้ fallback สำเร็จ; โปรแกรมที่ต้องการ ok ต้องไม่ก่อ reject เลย
ขอบเขต: เอกสารอย่างเดียว ไม่มีโค้ดเปลี่ยน — gate ต้องผ่านโดยไม่แก้ test/expected ใด ๆ
ผลสอบชุดที่ 2 (มาตรการเดียวกันทั้งสองภาษา): HUN 18/20, Python 20/20 (รัน Python ครั้งแรกเสียหายจาก indentation ใน JSON arm จึงรันใหม่แบบสะอาดและบันทึกแยกไว้ ไม่นับเป็นผลสอบ) — ยังแพ้ จึงต้องสอบชุดที่ 3 บน SPEC ที่ล็อกหลังการแก้ครั้งนี้ และชุดที่ 2 ถือเป็นชุดฝึกจากนี้

## D29 — m/s2 quotient และสูตรเขียนโปรแกรม overrun (2026-12-14, M3 ชุดสอบที่ 3)

ที่มา: ชุดที่ 3 (SPEC ล็อก 63720d2f) HUN 18/20 แพ้ Python 19/20 — ข้อที่พลาด: p05 (m/s ÷ s = m/s2 ไม่ได้อยู่ในตาราง quotient ของ SPEC §3 ทั้งที่ m/s2 เป็นหน่วยประกอบที่ประกาศไว้), p14 (ผู้เขียนเดาจำนวน loop 60000 ไม่ถึงเกณฑ์ เครื่องวัดในโปรเจกต์ใช้ 200000 กับ deadline 0.001s ซึ่ง SPEC ไม่เคยบอก), Python p09 (เกณฑ์ outcome ระดับรัน reject-even-after-fallback ไม่มีตัวเทียบ exit-code ใน Python จึงได้คะแนนไม่เท่ากันโดยโครงสร้าง)
การตัดสิน:
- เพิ่ม quotient แบบเดียวกับกฎเดิม: (m/s)÷s=m/s2 และ (rad/s)÷s=rad/s2 ใน checker/HIR/runtime ทุกชั้นแบบ additive (หน่วย rad/s2 เป็นหน่วยประกอบใหม่คู่เดียวกับ m/s2)
- SPEC §5 เพิ่มสูตรเขียนโปรแกรม overrun ที่พิสูจน์ได้: loop มีขอบหนัก 200000 กับ deadline 0.001s, รันอย่างน้อย 12 รอบ, outcome เป็น trap มีข้อความ reflex overrun 10x
- เกณฑ์สอบคงเดิม: outcome ระดับรันของ HUN เทียบกับ kind ที่ derive จาก token ที่พิมพ์ของ Python — ข้อ p09 แบบ fallback จึงให้เปรียบเทียบได้เฉพาะเมื่อโจทย์ให้ Python พิมพ์ token สะท้อน outcome ด้วย (ชุดถัดไปต้องเขียนโจทย์แบบนั้นหรือตัดข้อ fallback ออกจากเกณฑ์เทียบตรง)
ขอบเขต: ชุดที่ 3 ถือเป็นชุดฝึกแล้ว; ผลสอบ M3 ต้องมาจากชุดที่ 4 บน SPEC ที่ล็อกหลังการแก้ครั้งนี้

## D30 — M3 ผ่านเกณฑ์สอบโจทย์ใหม่ (2026-12-14)

ผลสอบแบบ blind (ผู้สร้างโจทย์ไม่เห็น SPEC, fresh-author อ่านเฉพาะ SPEC ที่ล็อก sha256 + โจทย์, รันครั้งเดียว, เกณฑ์ kind+rc+last-line เดียวกันทั้ง HUN และ Python): ชุดที่ 1 HUN 17/20 vs Python 20/20 (นอกตาราง quotient และ dimensionless joint) → D27; ชุดที่ 2 HUN 18/20 vs Python 20/20 (outcome ระดับรันหลัง fallback) → D28; ชุดที่ 3 HUN 18/20 vs Python 19/20 (m/s2 quotient, สูตร overrun, ข้อ fallback เทียบตรงไม่ได้) → D29; ชุดที่ 4 (SPEC ล็อก 107bb2d2, ระเบียบเทียบตรง) **HUN 20/20 = Python 20/20**
ข้อผิดพลาดของวิธีวัดที่เกิดขึ้นและแก้โดยไม่แก้โปรแกรมผู้เขียน: (1) Python arm ชุดที่ 2 ถูก JSON arm เสีย indentation ทุกบรรทัดต่อเนื่อง → 0/20 ที่วัด transport ไม่ใช่ Python จึงรันใหม่สะอาดแยกไว้ (raw-py2 20/20) ไม่นับปนกับรอบแรก (2) expected ชุดที่ 4 ใช้ expected_stdout แทน stdout → ตัวตรวจเทียบ token กับค่าว่าง (numeric ผ่าน 8/20 ทั้งสอง arm) แก้ตัวตรวจให้อ่าน expected_stdout ด้วยและให้คะแนนไฟล์เดิมชุดเดียวกันเป็น 20/20 ทั้งสอง arm
เกณฑ์ผ่าน M3 จึงยืนยันด้วยหลักฐานใน _internal/exam/set4 (raw-hun2/raw-py1-fixed + arm.json + lock sha256) และ gate/CI ต้องเขียวบน commit นี้

## D31 — ผลสอบชุดที่ 5-6 และขอบเขต print/quotient ที่เหลือ (2026-12-14)

สอบเพิ่มแบบเข้มงวดเพื่อยืนยันเกณฑ์ "ทั้ง 3 รอบ" บน SPEC ล็อกเดิม 107bb2d2 (ไม่แก้ภาษาระหว่างชุดที่ 4-6): ชุดที่ 4 HUN 20/20 = Python 20/20; ชุดที่ 5 HUN 18/20 vs Python 20/20; ชุดที่ 6 HUN 17/20 vs Python 20/20 — เกณฑ์เข้มงวดจึงยังไม่ผ่านทั้งสามรอบติด
สาเหตุพลาดทั้ง 5 ข้อ (ตรวจจาก arm.json + รันซ้ำเพื่อ-diagnose หลังสอบ ไม่นับคะแนนใหม่):
- set5 r08: print หลายอาร์กิวเมนต์ `print("motor ", cmd)` ไม่ได้อยู่ในไวยากรณ์ (print รับค่าตัวเดียว) — โจทย์สั่งพิมพ์ข้อความนำหน้าค่า ซึ่งเป็นรูปที่ภาษาไม่มี
- set5 r14: รูป `for i in 1..<2` ไม่ได้ (v0.1 รับเฉพาะ 0..<N>) ผู้เขียนเลี่ยง constant-fold จึงเขียนผิดรูป
- set6 s01: ลิเทอรัล `0.40rad/s2` อ่านไม่ได้ — lexer มี rad/s2 แต่ token อ่าน rad/s แล้วเหลือ s2 เป็นตัวแปร (บั๊ก genuine ใน lexer ที่ D29 เพิ่มหน่วยแต่ลำดับ longest-match/การตัดคำพลาด)
- set6 s04: ประกาศ joint หน่วย rad/s2 ใน limits ไม่ได้ — parser parse_unit รับ rad/s2 แล้วแต่ limits อ่านตัวเลขหน่วยจาก lexer ซึ่งตัด rad/s ก่อน rad/s2? (error expected .. found /) — เส้นทาง declaration ของหน่วยใหม่ยังไม่ครบ
- set6 s12: quotient m ÷ (m/s) = s อยู่นอกตาราง (ตารางเดิมมีเฉพาะ X÷s และ X÷(X/s) คู่เดียวกัน)
การตัดสินรอบนี้: หยุดสอบและรายงานตามเงื่อนไขสัญญา (สอบชุดใหม่ครบแล้วแต่ยังแพ้ในเกณฑ์เข้มงวด 3 รอบติด) พร้อมสาเหตุข้างบน — ไม่ปรับภาษาต่อในรอบนี้เพราะทุกการแก้ต้องสอบชุดใหม่อีกและงานต้นทางสั่งทำ 3 รอบแล้วหยุดรายงานเมื่อยังแพ้; เจ้าของเลือกได้ว่าจะอนุมัติรอบแก้ D32 (แก้ lexer rad/s2 + declaration + quotient m/(m/s),s/(m/s)... และ/หรือ print concatenation) แล้วสอบชุดใหม่ 3 ชุด หรือยอมรับผลชุดที่ 4 เป็นเกณฑ์หลักฐานปัจจุบัน
หลักฐาน: _internal/exam/set5/raw-hun1.txt, set6/raw-hun1.txt + arm.json ทั้งสองชุด (ไฟล์โปรแกรมไม่ถูกแก้หลังสอบ)

## D32 — print หลายค่า, for A..<B, แก้บั๊ก lexer rad/s2, quotient X/(X/Y) (2026-12-14)

ที่มา: ชุดสอบที่ 5-6 (SPEC 107bb2d2) แพ้ 18/20 และ 17/20 สาเหตุทั้ง 5 ข้อตรวจจากไฟล์โปรแกรมที่บันทึกไว้: (1) r08 print หลายอาร์กิวเมนต์ไม่มีในไวยากรณ์ (2) r14 รูป for 1..<2 ไม่ได้ (3) s01 ลิเทอรัล rad/s2 อ่านไม่ได้ (4) s04 ประกาศ joint rad/s2 ใน limits ไม่ได้ — ทั้ง (3)(4) คือบั๊ก take(5) ใน lexer ที่ตัดสตริงหน่วยยาว 6 ตัว (D29 เพิ่ม rad/s2 แต่ตัวสแกนยัง take(5) และใช้ byte len แทน char count) (5) s12 quotient m/(m/s) นอกตาราง
การตัดสิน (additive ทั้งห้าจุด โปรแกรมเดิมที่ถูกต้องไม่เปลี่ยนความหมาย):
- print รับตั้งแต่ 1 ค่า ต่อกันด้วยช่องว่างเดียวในบรรทัดเดียว ทุกชั้น (parser/checker/HIR/runtime/fmt)
- for รับขอบล่าง A..<B เป็นจำนวนเต็มคงที่ (A≤B) รูปเดิม 0..<N คือ A=0; จำนวนรอบยังคงรู้ตอน compile
- quotient เพิ่มตระกูล X/(X/Y)=Y: m/(m/s)=s, rad/(rad/s)=s, (m/s)/(m/s2)=s, (rad/s)/(rad/s2)=s — ตัวหารศูนย์ตอนรันยัง trap
- แก้ lexer: take(8) และดัชนีหน่วยเป็น char count ทั้งเส้นทางตัวเลขและ NaN/inf
หลักฐาน: test d32_print_for_rad_s2_and_quotient ครอบ print หลายค่า+fmt, for 1..<4 ทั้งค่าที่วนและ fmt, joint+literal rad/s2, quotient m/(m/s) ทั้งค่าปกติและ trap เมื่อตัวหารเป็นศูนย์
ขอบเขต: ชุดที่ 1-6 ทั้งหมดเป็นชุดฝึกแล้ว ผลสอบตามเกณฑ์เข้มงวดต้องมาจากชุดใหม่ 3 ชุดบน SPEC ที่ล็อกหลังการแก้นี้

## D33 — เกณฑ์เข้มงวด 3 รอบผ่าน (2026-12-14)

หลัง D32 (print หลายค่า, for A..<B, แก้บั๊ก lexer rad/s2, quotient X/(X/Y)) ล็อก SPEC 34949078 และสอบชุดใหม่สามชุดโดยไม่แก้ภาษาระหว่างสอบ: ชุดที่ 7 HUN 20/20 = Python 20/20, ชุดที่ 8 HUN 20/20 = Python 20/20, ชุดที่ 9 HUN 20/20 = Python 20/20 (เกณฑ์ kind+rc+last-line เดียวกัน, fresh-author รันครั้งเดียว, ผลดิบใน _internal/exam/set7..set9)
หมายเหตุวิธีวัดที่บันทึกตามจริง: ชุดที่ 8/9 รอบออกแบบแรกกลับมาเป็น pseudo-code/พาธผิดและ kind label ไม่ตรง จึงออกแบบใหม่และ normalize เฉพาะ label (numeric/ai_reject/overrun/motor -> value/reject/trap/value) โดยไม่แตะข้อความโจทย์หรือ expected; ชุดที่ 9 ผู้เขียนเก็บไฟล์ไว้ใต้ author_fresh/ แทนชื่อมาตรฐาน ไม่กระทบผล
สรุปภาพรวม: ชุดที่ 1-6 เป็นชุดฝึกทั้งหมด (17/20, 18/20, 18/20, 20/20, 18/20, 17/20) ชุดที่ 7-9 ผ่านเกณฑ์เข้มงวด "ไม่น้อยกว่า Python ทั้ง 3 รอบบนชุดใหม่" พร้อมหลักฐานครบ

## D34 — M5 native compiler: แผน transpiler ไป Rust (ไม่ใช้ LLVM) (2026-12-14)

ที่มา: เฟส C ของงานเจ้าของกำหนดให้เริ่ม M5 เฉพาะเมื่อเฟส B ผ่าน — เฟส B ปิดครบ (ชุดสอบที่ 10 วัดแล้ว tie 20/20 ไม่แยกทิศ, red-team breach 35 แก้แล้ว ba5c212, differential --check + fuzz ผ่าน) จึงเริ่มแผนนี้ก่อนโค้ดตามเงื่อนไข

การตัดสิน:
- **ไม่ใช้ LLVM** ตามโจทย์และ D2; **interpreter เป็นตัวอ้างอิงความหมาย** (SPEC + ผลรันจริง) — โค้ดที่คอมไพล์ต้องตรงกับ interpreter ทั้งผลลัพธ์และชนิดการปฏิเสธบนทุกโปรแกรมใน examples/, tasks/ และ safety-tests{,-v2}/
- กลไกส่วนแรก: **transpile `.hun` → Rust source (std only) แล้วให้ `rustc` คอมไพล์** — ใช้ toolchain เดียวกับ gate/CI ที่มีอยู่แล้ว ไม่ต้องพึ่ง C compiler ภายนอกเครื่อง (เครื่องนี้ไม่มี gcc ใน PATH; โหต์ที่ใช้ mingw gnu toolchain มีแต่ linker) และไม่มี dependency ใหม่นอก std
- **ห้ามถอด AST checker/HIR gate ออกจาก pipeline** จนกว่าจะพิสูจน์ความเท่าเทียมครบตามเกณฑ์ข้างล่าง — transpiler รับเฉพาะโปรแกรมที่ผ่าน HIR gate เดียวกันเป๊ะ (compile_error ของ interpreter ต้องเป็น compile_error ของตัวคอมไพล์ด้วยข้อความ/ชนิดเดียวกันในระดับ outcome+rc)
- ทำทีละส่วนเล็ก ปล่อยเป็นเวอร์ชันย่อยเฉพาะส่วนที่ผ่านเกณฑ์ของมัน (ดูขั้นข้างล่าง) — ไม่ข้ามไปทำทั้งภาษาทีเดียว

ขั้นและเกณฑ์ผ่าน (แต่ละขั้นต้องมี differential test เทียบ interpreter บน corpus ที่ขั้นนั้นอ้าง):
1. **เฉพาะกิจ (pure expressions)**: โปรแกรมที่ main/reflex คำนวณและ print โดยไม่แตะมอเตอร์/sensor/proposal — literals พร้อมหน่วย, `+ - * /` ตามตารางมิติ, เทียบ, `print` หลายค่า, `for A..<B`, `let` — ผลลัพธ์และ trap (หารศูนย์, to_int) ต้องตรงตัวต่อตัว
2. **มอเตอร์ผ่าน guard**: เพิ่ม `set j = guard(x, j)` ใน reflex/main — reject (นอกช่วง/ไม่ finite) ต้องเป็น reject ที่ guard เดียวกัน, hold semantics เดียวกัน
3. **sensor/proposal**: `present(sense/proposal_)`, `unwrap_untrusted`, `propose` + provider seam ขั้นต่ำ (ไม่มี provider = Missing เหมือน D17)
4. **ฟังก์ชันผู้ใช้ + think/reflex rounds เต็มรูป**: call/return ตามชนิดที่ประกาศ, deadline/overrun คงเป็น wall-clock รายงานเหมือน interpreter (ไม่สัญญา hard-RT ใหม่)

เกณฑ์จบ M5: differential ผ่าน 100% บน examples + tasks + safety-tests ทั้งผลลัพธ์ (stdout lines) และชนิดการปฏิเสธ (compile_error/reject/trap + rc) — ก่อนครบเกณฑ์นี้ ห้ามอ้างว่าโค้ดคอมไพล์แทน interpreter ได้ และห้ามถอด checker ตัวใดออก

ข้อแลกเปลี่ยนที่ยอมรับ: โค้ด Rust ที่ generate จะใหญ่และช้ากว่า codegen ตรง (runtime helper ต่อหน่วย/การพิมพ์คงอยู่ในโค้ดที่ generate) — ยอมแลกกับความถูกต้องที่พิสูจน์ได้ด้วย differential test ตั้งแต่วันแรก; ถ้าเฟรมต่อชั้นโตจนต้องทำ iterative/codegen จริง ให้ตัดสินใหม่ใน DECISIONS แยกต่างหาก
