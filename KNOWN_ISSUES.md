# KNOWN_ISSUES — HUN

**English** · [ภาษาไทย](#ภาษาไทย)

## English

> This section translates the Thai text below, item by item. The Thai text is the original.
> Notes marked *Translator's note* are not in the Thai: they only point out where a status line is older than the code.

Updated 2026-12-15 (v0.6.2). Open items only. For closed items see `CHANGELOG.md`.

### Safety
- (K-01 closed 2026-12-13, see `CHANGELOG.md`: `hold: zero` really sets the motor to 0 on a reject, and all motors on a trap; `keep` keeps the previous value.)

- The channel that D53 records (branch `claude/implicit-flow-steering`, awaiting approval): an AI value can still affect another joint by one bit per round through `present(..)`/`guarded_ok(..)`, and through timing (`overruns()`). Comparing the AI value itself has been closed.
  *Translator's note:* D53 has since been approved and merged (PR #45; see `ROADMAP.md` item 6 and `DECISIONS.md` D53). The channels named here are still open.

### Language limits
- **Indexing `name[i]` does not work yet**: the lexer does not accept `[` `]` (compile error `unexpected character '['`, fail-closed). The parser/checker/HIR/runtime layers already have an `Index` AST node, but there is no path to it from source yet, and the existing runtime reads `joints[i]` without using `name`. Its meaning must be decided before it is enabled (SPEC §10).
- (K-02 closed 2026-12-13, see `DECISIONS.md` D24: an AI value can be scaled by a dimensionless value and keeps its origin. Proposal × proposal, division by a proposal, and scaling by a value with a unit are still compile errors.)
- Reading a joint's current value must be wrapped in `present(<joint>)`, even after a `set` in the same block (the gate is compile-time, D35.5). The correct pattern is in AUTHOR_GUIDE §4.
- Deadlines are measured on the wall clock. They are not hard real-time.
- (Provider connected 2026-12-13, see `DECISIONS.md` D25: the `AiProvider` trait lets the host plug in the responder for `ai()` through the proposal channel only. There is no key or HTTP in the repo; a real external model is host code.)
- A host in the same process is treated as trusted. HUN is not a sandbox.

### Demo
- The friction grasp is sensitive to its parameters (`demo/mujoco_pick2.py`).

---

## ภาษาไทย

อัปเดต 2026-12-15 (v0.6.2) เฉพาะข้อที่ยังเปิดอยู่ ข้อที่ปิดแล้วดู `CHANGELOG.md`

## ความปลอดภัย
- (K-01 ปิดแล้ว 2026-12-13 ดู `CHANGELOG.md`: `hold: zero` เซ็ตมอเตอร์เป็น 0 จริงเมื่อ reject และทั้งหมดเมื่อ trap; `keep` คงค่าเดิม)

- ช่องข้อมูลที่ D53 บันทึกไว้ (branch `claude/implicit-flow-steering`, รออนุมัติ): ค่า AI ยังส่งผลต่อข้อต่ออื่นได้หนึ่งบิตต่อรอบผ่าน `present(..)`/`guarded_ok(..)` และผ่านเวลา (`overruns()`); การเทียบค่า AI เองถูกปิดแล้ว

## ข้อจำกัดของภาษา
- **ดัชนี `name[i]` ยังใช้ไม่ได้**: lexer ไม่รับ `[` `]` (compile error `unexpected character '['` — fail-closed). ชั้น parser/checker/HIR/runtime มี AST `Index` อยู่แล้ว แต่ยังไม่มีเส้นทางจากซอร์ส และ runtime ที่มีอยู่อ่าน `joints[i]` โดยไม่ใช้ `name` จึงต้องตัดสินความหมายก่อนเปิด (SPEC §10)
- (K-02 ปิดแล้ว 2026-12-13 ดู `DECISIONS.md` D24: ค่า AI สเกลด้วย dimensionless ได้และคง origin; proposal×proposal/หารด้วย proposal/สเกลด้วยหน่วยยัง compile error)
- อ่านค่าปัจจุบันของข้อต่อต้องครอบ `present(<joint>)` แม้ `set` ไปแล้วในบล็อกเดียวกัน (gate เป็น compile-time, D35.5) — รูปแบบที่ถูกอยู่ใน AUTHOR_GUIDE §4
- Deadline เป็นการวัด wall-clock ไม่ใช่ hard real-time
- (provider เชื่อมแล้ว 2026-12-13 ดู `DECISIONS.md` D25: trait `AiProvider` ให้โฮสต์เสียบผู้ตอบ `ai()` ผ่านช่อง proposal เท่านั้น ไม่มี key/HTTP ใน repo — โมเดลภายนอกจริงเป็นโค้ดโฮสต์)
- โฮสต์ใน process เดียวกันถือว่าเชื่อถือได้ HUN ไม่ใช่ sandbox

## Demo
- การหยิบแบบ friction ไวต่อพารามิเตอร์ (`demo/mujoco_pick2.py`)
