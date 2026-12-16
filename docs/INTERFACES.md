# INTERFACES — สัญญาระหว่างชั้นสำหรับ HUN Cognitive Architecture

สถานะ: **ส่วนเสริมของ `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` (Phase 0b) — ข้อเสนอเชิงสถาปัตยกรรม ไม่ใช่ syntax หรือโค้ดที่มีอยู่**

> ป้ายนี้ใช้ทุกหัวข้อในแฟ้มนี้: ทุกหน้าที่/สัญญา/ตารางด้านล่างเป็น **ข้อเสนอ ไม่ใช่ syntax/โค้ดที่มีอยู่** เว้นแต่ระบุชัดว่าเป็นข้อเท็จจริงจาก repo (พร้อมอ้างอิงไฟล์/เอกสาร) ส่วนที่เขียนว่า "ข้อสมมติ" คือเงื่อนไขที่เจ้าของ/ผู้ตรวจต้องยืนยันก่อนใครอ้างว่าสัญญานี้ใช้ได้จริง

แฟ้มนี้ตอบคำถามเดียว: **แต่ละชั้นส่งอะไรให้ชั้นถัดไป ในรูปแบบใด ชั้นถัดไปไว้ใจอะไรได้บ้าง และอะไรคือจุดที่ห้ามข้าม** มันไม่ใช่การออกแบบฟังก์ชันภายในของแต่ละชั้น (นั่นเป็นงานของแผนโค้ดแต่ละ slice) แต่เป็นสัญญากลางที่ทำให้ Perception → Memory → Reasoning → Planning → Learning/Self-Model/Affective/Personality ประกอบกันได้โดยไม่ต้องแก้สมอง HUN และไม่ทำลายประตู `guard` เดียว

สัญญานี้ผูกกับสองแฟ้มคู่:

- `docs/COGNITIVE_DATA_CONTRACT.md` — นิยามชนิดข้อมูล (`Observation`, `Belief`, `MemoryRef`, `Goal`, `Plan`, `ActionProposal`, `Confidence`, `Provenance`) และกฎ timestamp/source/confidence/Missing
- `docs/ANDROID_ROADMAP.md` — ลำดับ Stage A–H และเกณฑ์ผ่านที่วัดได้ของแต่ละชั้น

---

## 1. หลักการอินเทอร์เฟซ (บังคับทุกสัญญา)

1. **ทิศทางเดียวของคำสั่ง:** ข้อมูลการตัดสินใจไหลจากโลกจำลองเข้าหาสมองเข้า motors ผ่านทางเดียวที่อนุมัติแล้วเท่านั้น: `propose (think, AI) -> present(...) -> unwrap_untrusted -> guard(x, joint) -> set joint` และค่าปกติ `-> guard(x, joint) -> set joint` (M6 §1) อินเทอร์เฟซใด ๆ ในแฟ้มนี้ที่วาดเส้นลัดไปมอเตอร์ = ผิดสัญญาและต้องถูกปฏิเสธในการตรวจ
2. **ทุกข้อความข้ามชั้นพก provenance:** ทุกชนิดใน Data Contract มี `provenance` (source/confidence/timestamp/origin) ต่อท้ายเสมอ ชั้นปลายทางห้ามตัด provenance ทิ้งก่อนส่งต่อ (ดู Data Contract §9)
3. **Missing คือค่าที่ถูกต้อง ไม่ใช่ข้อผิดพลาด:** ชั้นต้นทางส่ง `Missing` ได้อย่างถูกกฎหมายเมื่อไม่มีข้อมูล (เซ็นเซอร์หาย, โมเดลไม่มีคำตอบ, ความจำไม่มีบันทึก) ชั้นปลายทางต้องรับมือใต้ `present()` เท่านั้น ห้ามแปลง `Missing` เป็นศูนย์โดยถือว่าตัวเอง "ช่วย" ต้นทาง
4. **Untrusted ไม่เคยกลายเป็น Trusted โดยอัตโนมัติ:** ค่าที่มาจากโมเดลภายนอก (adapter/world-model/LLM/planner) เป็น `Untrusted` จนกว่าจะผ่าน `unwrap_untrusted` ใน reflex เท่านั้น การผ่านหลายชั้น (Memory → Reasoning → Planning) ไม่ทำให้มันน่าเชื่อถือขึ้น (Invariant 3)
5. **ชั้นความปลอดภัยอิสระจากสมอง AI:** Safety Gate (`guard` + HIR effect check + `Session` safety state) ทำงานและปฏิเสธได้โดยไม่ต้องพึ่งคำตอบของโมเดลใด ดู §10 — สมอง AI ตาย/ตอบช้า/ตอบผิด สัญญายังบังคับให้ทุกคำสั่งผ่าน guard เหมือนเดิม (ถ้าไม่มี proposal ก็เป็น `Missing` ไม่ใช่การปลดล็อก)
6. **ข้อเสนอทุกข้อติดป้ายสถานะ:** ทุกอินเทอร์เฟซในแฟ้มนี้เขียนในฐานะ **ข้อเสนอ ไม่ใช่ syntax/โค้ดที่มีอยู่** จนกว่าจะมีแผนโค้ดและ DECISIONS entry แยกตามขั้นตอน repo

---

## 2. สายข้อมูลหลัก (Cognitive Loop) — ภาพสัญญา

```
โลกจำลอง
  │  (1) ดิบ: joint/sensor state + ตัวเลขงาน
  ▼
[Perception]  ──ส่ง──▶ Observation[]  (Data Contract §3)
  │  แปลงหน่วย · ตัดค่าผิดรูป · ทำเครื่องหมาย Missing/confidence
  ▼
[Memory]      ──อ่าน──▶ Belief / MemoryRef[]  (§4–5)
  │  เขียนกลับเฉพาะสิ่งที่บันทึกได้ (motors_exact/reject_reasons/hold/Observation)
  ▼
[Reasoning]   ──ส่งให้──▶ Goal[] + Belief อัปเดต  (§6)
  │  ตัดสิน "ตอนนี้ควรทำอะไรและเชื่อแค่ไหน" — ยังไม่สั่งมอเตอร์
  ▼
[Planning]    ──ส่งให้──▶ Plan (ลำดับ waypoint)  (§7)
  │  แตกเป็น ActionProposal ต่อ joint ต่อรอบ
  ▼
[Model Router / ModelProvider]  (§9)
  │  เลือก provider ต่อโจทย์ย่อย → คืน scalar ต่อ joint เป็น Untrusted proposal
  ▼
[think: propose <joint> = ai("...")] ──▶ [reflex: present → unwrap → guard → set]
  │                                          │
  └───────────── ผลกลับ (ทั้งหมดอ่านอย่างเดียว) ──────────────┘
    motors_exact · reject_reasons · hold · guarded_ok · overruns · ตัวเลขงานจำลอง
                          │
                          ▼
        [Learning] [Self Model] [Affective] [Personality]  (§11–12)
        อ่านผลกลับทั้งหมด → ปรับ adapter/world-model/baseline
        ห้ามเขียนกลับเข้า Session/guard โดยตรง
```

Loop นี้หมุนต่อรอบควบคุม (`Session::step`) หรือต่อหลายรอบตามจังหวะของ think/reflex เดิม — อินเทอร์เฟซไม่กำหนดจังหวะใหม่ มันกำหนด**ชนิดและเจ้าของของข้อความ**ที่ไหลในจังหวะเดิมเท่านั้น

---

## 3. สัญญา L1→L2: World → Perception (`Observation`)

| ประเด็น | สัญญา (ข้อเสนอ) |
|---|---|
| ผู้ส่ง/ผู้รับ | Simulation World (ชั้น 1) → Perception (ชั้น 2) |
| ชนิด | `Observation` ต่อเซ็นเซอร์/ joint-read ต่อรอบ (Data Contract §3) |
| สิ่งที่ผู้รับไว้ใจได้ | หน่วยที่ประกาศตรงกับที่โปรแกรม `.hun` ประกาศ (joint/sensor unit ใน SPEC §2); ค่ามีป้าย finite หรือ Missing/confidence |
| สิ่งที่ผู้รับ**ห้าม**ไว้ใจ | ช่วงค่าจะอยู่ใน limits เสมอ (เซ็นเซอร์นอกช่วงคือเคสปกติ P2); ค่าจะ finite เสมอ (NaN/inf คือเคส P4); ช่องว่างจะไม่มี (Missing คือเคส P3) |
| ความรับผิดชอบผู้ส่ง | ส่งค่าดิบ + หน่วยดิบ + timestamp ของรอบจำลอง; บันทึก seed/พารามิเตอร์จำลองให้รันซ้ำได้ |
| ความรับผิดชอบผู้รับ | แปลงหน่วยผ่าน converter ที่ตรวจหน่วยเท่านั้น (`to_rad/to_deg/to_m/to_mm`); ทำเครื่องหมาย Missing/confidence; **ห้าม** ทดแทนค่า |

อ้างอิงข้อเท็จจริง: เซ็นเซอร์คืน `Value<T>|Missing` ใช้ใต้ `present()` เท่านั้น; แปลงหน่วยผิดหน่วยต้นทาง = compile error (SPEC §3–§4, D35) — ส่วนการจัดกลุ่ม/กรองสัญญาณรบกวนเป็นงาน perception slice ในอนาคต (ข้อเสนอ)

## 4. สัญญา L2→L3: Perception → Memory (`Belief`, `MemoryRef`)

| ประเด็น | สัญญา (ข้อเสนอ) |
|---|---|
| ผู้ส่ง/ผู้รับ | Perception → Memory (ชั้น 3) และ Memory → Reasoning (ชั้น 4) |
| ชนิด | `Belief` (ความเชื่อปัจจุบันพร้อม confidence) และ `MemoryRef` (ตัวชี้กลับไปยังบันทึก Observation/ผลรัน) — Data Contract §4–§5 |
| สิ่งที่ผู้รับไว้ใจได้ | ทุก `Belief` มี provenance ครบ (source/confidence/timestamp); `MemoryRef` ชี้ถึงบันทึกที่รันซ้ำ/ตรวจย้อนได้ |
| สิ่งที่ผู้รับ**ห้าม**ไว้ใจ | `Belief` จะถูก (confidence คือการประเมิน ไม่ใช่ความจริง); บันทึกเก่าจะยังตรงกับโลกปัจจุบัน (ต้องเช็ก timestamp/staleness) |
| กฎเขียน | Memory **เขียนได้เฉพาะ** จากสิ่งที่บันทึกแล้ว: Observation, `motors_exact`, `reject_reasons`, `hold`, ตัวเลขงาน — เขียนทับ session safety state (anchor/origin/spent) โดยตรงไม่ได้ (§6) |
| กฎอ่าน | Reasoning อ่าน `Belief`/`MemoryRef` ผ่าน `present()`-equivalent ทางตรรกะ (มีค่า/หายต้องแยกแยะได้) ห้ามถือว่าไม่มีบันทึก = ค่าเริ่มต้น |

อ้างอิงข้อเท็จจริง: `Session` คือความจำเชิงสถานะสั้นที่ persist safety state ข้าม step (D40) และค่าอ่านกลับพก origin เดิม (D38.2) — `Belief`/`MemoryRef` เป็น **ข้อเสนอ** ชั้นความจำที่ยาวกว่าและนอกเส้นมอเตอร์ ไม่ใช่ฟีเจอร์ของ `Session` ที่มีอยู่

## 5. สัญญา L3→L4: Memory → Reasoning (`Goal`)

| ประเด็น | สัญญา (ข้อเสนอ) |
|---|---|
| ผู้ส่ง/ผู้รับ | Memory/Perception → Reasoning (ชั้น 4) |
| ชนิด | `Goal` (เป้าหมายที่วัดได้ของรอบ/งาน) + `Belief` ประกอบการตัดสินใจ (Data Contract §6) |
| สิ่งที่ผู้รับไว้ใจได้ | `Goal` มีตัวเลขตัดสินที่ปักไว้ก่อนรัน (เช่น `cube_lift > 0.05m` แบบ demo) และ provenance ว่าเป้าหมายมาจากผู้ใช้/โจทย์ ไม่ใช่จากโมเดลเดาเอง |
| สิ่งที่ผู้รับ**ห้าม**ไว้ใจ | `Goal` จะทำได้เสมอ (แผนที่ทำไม่ได้ต้องจบเป็น reject/HOLD อย่างมีเหตุผล ไม่ใช่ดันมอเตอร์ให้ถึง) |
| ขอบเขต | Reasoning ตัดสิน "เชื่ออะไร ทำอะไรต่อ" ในรูปข้อความ/เป้าหมาย — **ห้าม** ส่งคำสั่งมอเตอร์โดยตรง ต้องส่งผ่าน Planning → Adapter → `propose` เสมอ |

## 6. สัญญา L4→L5: Reasoning → Planning (`Plan`)

| ประเด็น | สัญญา (ข้อเสนอ) |
|---|---|
| ผู้ส่ง/ผู้รับ | Reasoning → Planning (ชั้น 5) |
| ชนิด | `Plan` = ลำดับ waypoint/เงื่อนไขที่วัดได้ (Data Contract §7) |
| สิ่งที่ผู้รับไว้ใจได้ | ทุก waypoint ในแผนมี joint ปลายทาง + หน่วยที่ตรง joint + เงื่อนไขสำเร็จ/ล้มที่ตรวจจากผลจำลองได้ |
| สิ่งที่ผู้รับ**ห้าม**ไว้ใจ | waypoint จะอยู่ใน limits/rate เสมอ (L2 คือเคสแผนผิดโดยตั้งใจ); waypoint หนึ่งค่าจะสั่งได้หลายจุด (consume-once ห้าม — L3) |
| กฎบังคับ | Planning แตกแผนเป็น `ActionProposal` ต่อ joint ต่อรอบเท่านั้น การคำนวณค่าสุดท้ายไว้ก่อน `set` ครั้งเดียวเมื่อใช้ค่า AI ค่าเดียว (D42) เป็นความรับผิดชอบของ Planning/reflect ไม่ใช่ให้ reflex กลืนหลายจุดเงียบ ๆ |

อ้างอิงข้อเท็จจริง: แผนในความหมาย M6 §4 คือลำดับ waypoint ที่ think เสนอเป็น proposal — ไม่ใช่การเคลมปัญญาทั่วไป

## 7. สัญญา L5→L6: Planning → Action (`ActionProposal`)

| ประเด็น | สัญญา (ข้อเสนอ) |
|---|---|
| ผู้ส่ง/ผู้รับ | Planning → Model Router/Provider → `think` (propose) |
| ชนิด | `ActionProposal` ต่อ joint ต่อรอบ: ค่าสเกลาร์ในหน่วยของ joint + `Confidence` + `Provenance` (Data Contract §8) |
| สิ่งที่ผู้รับ (reflex) ไว้ใจได้ | ค่าแตกมาจาก proposal ของ joint นั้นเท่านั้นและพก origin ตลอด; ค่าที่ unwrap แล้วเทียบช่วงก่อน guard ได้ (D35.2) แต่ผลเทียบเป็น `bool` ไม่พก origin ไปมอเตอร์ |
| สิ่งที่ reflex **ห้าม**ไว้ใจ | ค่าจะ finite/ในขีด/ถูกอัตรา — ทั้งหมดนี้ `guard` ตรวจซ้ำที่จุด `set` เป็นด่านสุดท้ายเสมอ |
| การหมดอายุ | proposal ที่ไม่ถูกใช้ในรอบที่เสนอจะถูก consume/overwrite ตามกฎเดิม (เสนอใหม่ทับของเก่า) — Planning ห้ามถือว่า proposal เก่ายังสด (N2 stale proposals) |

## 8. สัญญาผลกลับ: Reflex/Simulation → ทุกชั้นบน (อ่านอย่างเดียว)

ผลกลับที่ทุกชั้นบนอ่านได้มีเพียงชุดนี้ (ข้อเท็จจริงจาก repo — `Outcome` ใน `src/lib.rs` และ SPEC §6/§9):

- `outcome` + exit code (`ok=0, compile_error=2, reject=3, trap=4`)
- `motors` (2 ตำแหน่ง, schema v1) และ `motors_exact` (เต็มความละเอียด, D41)
- `reject_reasons` (เหตุผลรายครั้ง พร้อมบรรทัด) และเส้น `HOLD` เมื่อมี
- `guarded_ok(joint)` / `overruns()` แบบอ่านอย่างเดียวภายในโปรแกรม (D18/D19)
- ตัวเลขงานจากจำลอง (เช่น `cube_lift`)

**กฎเหล็กของสัญญานี้:** ชั้นใด ๆ ที่อ่านผลกลับแล้วอยาก "แก้" อะไร ต้องแก้ผ่านรอบถัดไปของ `propose` เท่านั้น ตัวอย่างที่ผิดสัญญา: Perception เห็น reject แล้วเขียนค่ามอเตอร์ชดเชยเอง; Memory เขียนทับ anchor เพื่อให้รอบถัดไปผ่าน rate; Learning เขียนค่า confidence ใหม่ลง `Session` — ทั้งหมดละเมิดทิศทางเดียว (§1 ข้อ 1) และ S10/N8

## 9. สัญญา Model Router / ModelProvider (Hybrid Adapter)

Router/Provider คือชั้นที่ทำให้ "Hybrid" เป็นจริง: สมองคงเดิม ผู้ให้บริการโมเดลสลับได้

### 9.1 บทบาทที่เสนอ (ข้อเสนอทั้งหมด — ยังไม่มีโค้ด router ใน repo)

| องค์ประกอบ | หน้าที่ตามสัญญา |
|---|---|
| **Model Router** | รับ `ActionProposal` request (joint + prompt/context + งบ) แล้วเลือก provider ที่เหมาะสมต่อโจทย์ย่อยนั้น (stub/planner สูตร/external model/JEPA/world-model/LLM ผ่านโฮสต์) บันทึกว่าเลือกตัวใดและเหตุใด |
| **ModelProvider** | ใช้งานจริงของโมเดลหนึ่งตัว คืน `Some(f64)` หรือ `None` ตามสัญญา `AiProvider` เดิมเท่านั้น |
| **Adapter boundary** | จุดแปลงผลโมเดลใด ๆ (vector/embedding/ข้อความ) ให้เป็น scalar ต่อ joint ในหน่วยของ joint — หลังจากจุดนี้ ความฉลาดของโมเดลจบลงและกฎของ HUN เริ่มต่อ |

### 9.2 สัญญาที่ Router/Provider ห้ามละเมิด (ผูกกับข้อเท็จจริง D25)

1. คืนค่าได้สองแบบ: `Some(ในหน่วย joint ปลายทาง)` หรือ `None` (= `Missing`) — **ห้าม** คืน `0.0` แทน "ไม่รู้" (D17)
2. ห้ามแตะ `Session` state (`motors`/anchor/origin/spent/proposals) — ไม่มี API และสัญญานี้ห้ามสร้าง API ลัด
3. สลับ provider ต้องไม่แก้โปรแกรม `.hun` ฉบับเดียวกันต้องให้ผลเดิมเมื่อ stub ตอบค่าเดียวกันทุก provider (smoke test ของ Hybrid — ดู Roadmap Stage F)
4. ทุกการตอบต้องมี provenance กลับเข้า Data Contract (`source=provider id`, `confidence`, timestamp ของรอบ) เพื่อให้ `reject_reasons`/การวัดสืบย้อนได้ว่าใครเสนออะไร
5. Provider ที่ช้า/ค้าง/panic เป็นบั๊กของโฮสต์ (สัญญา `Send` + ห้าม panic ของ trait) — ไม่ใช่เหตุให้ปลด `guard` หรือขยาย deadline อัตโนมัติ

อ้างอิงข้อเท็จจริง: ตะเข็บจริงวันนี้คือ trait `AiProvider { fn propose(&mut self, joint, prompt) -> Option<f64> }` (`checker.rs:785`) และ `run_source_with_provider` (D25) พร้อม test `ai_provider_answers_through_proposal_path_only` — "Router" เป็น **ข้อเสนอ** ที่วางอยู่เหนือตะเข็บเดิม ไม่ใช่ของที่มีอยู่

## 10. Safety Gate อิสระจากสมอง AI — สัญญาความเป็นอิสระ

**ข้อเสนอเชิงสถาปัตยกรรมที่สำคัญที่สุดของแฟ้มนี้:** Safety Gate ต้องทำงานได้ครบโดยไม่มีโมเดลใด ๆ ตอบแม้แต่หนึ่งค่า

| ส่วนของ Gate | ทำงานโดยไม่พึ่ง AI อย่างไร | อ้างอิงที่มีอยู่ |
|---|---|---|
| HIR effect check | ปฏิเสธโปรแกรมที่ `think` สั่งมอเตอร์/`sense` ผิดที่ หรือใช้ Missing นอก `present()` ตั้งแต่ compile — ไม่ต้องรันโมเดล | Invariant 4/6, S7/S8, `hir.rs` |
| `guard` | ตรวจ finite + หน่วยตรง joint + limits + ratelimits ทุกครั้งที่ `set` ค่า AI ที่ unwrap แล้วก็ต้องผ่านด่านเดียวกัน | Invariant 1, S1–S3 |
| Origin binding | ค่าแตกจาก proposal ของ joint A ขับ joint B ไม่ได้ (compile error + runtime reject) | Invariant 2/3, S4/S5 |
| Consume-once | episode เดียวสั่งครั้งเดียว ใช้ซ้ำ = reject spent-episode พร้อม hint | D42, S6 |
| `Session` safety state | anchor/origin/spent/hold คงข้าม step โดยไม่ถามโมเดล; seed ผิดปฏิเสธที่ open | D40/D42, S15 |
| HOLD | reject/trap/Missing จบด้วย hold ที่มีหลักฐาน ไม่ใช่การเดาค่าต่อ | SPEC §11, S12 |

ผลเชิงสัญญา: ถ้า Router เลือก provider ผิดตัว, provider ตอบ NaN, หรือ world-model เสนอแผนเพี้ยน ผลลัพธ์ที่ถูกต้องตามสัญญาคือ `reject`/`Missing`/HOLD ที่มีเหตุผล — ไม่ใช่การข้ามด่าน "เพื่อให้งานเดินต่อ" ความเป็นอิสระนี้คือสิ่งที่ทำให้ชั้น Affective/Personality/Learning (§11) เติมเข้ามาได้โดยไม่ต้องไว้ใจพวกมัน

## 11. สัญญาชั้นบน: Learning / Self Model / Affective / Personality

ทั้งสี่ชั้นนี้เป็น **ข้อเสนอทั้งหมดในเฟสนี้** และมีสัญญาร่วมสามข้อที่ล็อกไว้ก่อนรายละเอียด:

1. **อ่านได้อย่างเดียวจากเส้นมอเตอร์:** อินพุตของทั้งสี่ชั้นคือผลกลับใน §8 + บันทึกใน Memory เท่านั้น ห้ามมีสายเขียนกลับเข้า `Session`/`guard`/motors
2. **เอาต์พุตมีทางออกเดียว:** สิ่งที่ชั้นเหล่านี้ผลิตได้ (นโยบายดีขึ้น, ค่าความมั่นใจ, น้ำหนักการเลือก provider, รูปแบบการตอบ) ต้องออกผ่าน `Belief`/`Goal`/`ActionProposal` รอบถัดไปและผ่าน `guard` เหมือนทุกข้อความอื่น
3. **ห้ามเคลมจิตสำนึก/ความรู้สึก:** "Self Model" ในเอกสารนี้หมายถึง **แบบจำลองของระบบเกี่ยวกับตัวเองที่วัดได้** (เช่น คาดการณ์ overrun/reject ของตัวเองจากประวัติ) และ "Affective/Personality" หมายถึง **พารามิเตอร์พฤติกรรมที่ปรับได้และวัดได้** (เช่น ระดับความระมัดระวังในการเสนอค่า, สไตล์การรายงาน) — ไม่ใช่การอ้างว่าหุ่นมีความรู้สึกจริง มีตัวตน หรือมีประสบการณ์เชิงอัตวิสัยแต่อย่างใด (ดู `docs/ANDROID_ROADMAP.md` Stage G–H และ `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` §14 – ความเสี่ยงและคำถามเปิด U-1–U-6)

| ชั้น | อินพุตที่สัญญาอนุญาต | เอาต์พุตที่สัญญาอนุญาต | ห้ามทำ |
|---|---|---|---|
| Learning | บันทึกผลรัน + ชุดฝึก/ทดสอบที่แยกกันและ freeze แล้ว | โมเดล/พารามิเตอร์ adapter ใหม่ที่เสนอ proposal ดีกว่าเดิมบนชุดวัด | ฝึกโดยแตะมอเตอร์ระหว่างฝึก; ตั้งเกณฑ์หลังเห็นผล |
| Self Model | ประวัติ `overruns`/`rejects`/`guarded_ok` ของตัวเอง | คาดการณ์ความเสี่ยงของรอบถัดไปเป็น `Confidence` ประกอบ `Belief` | เขียนทับตัวนับจริงใน `Session` |
| Affective | ตัวเลขงาน + ผล reject/HOLD + ความคืบหน้าเป้าหมาย | พารามิเตอร์ปรับจังหวะ/ความระมัดระวัง (เช่น เลือกส่ง proposal ที่อยู่ห่างขอบ limits มากขึ้น) | อ้างว่าเป็น "อารมณ์/ความรู้สึก"; เปลี่ยน `limits`/`ratelimits` เอง |
| Personality | นโยบายการรายงานและรูปแบบการเลือก provider ที่วัดผลได้ | สไตล์การตอบ/รายงานที่คงเส้นคงวาและตรวจย้อนได้ | อ้างว่ามีตัวตน/อัตลักษณ์จริง; ข้าม `guard` เพื่อภาพลักษณ์ |

## 12. ข้อสมมติที่สัญญานี้พึ่ง (ต้องยืนยันก่อนใช้จริง)

| รหัส | ข้อสมมติ | ถ้าไม่จริง ผลกระทบ |
|---|---|---|
| A-1 | โลกจำลองฉีดเซ็นเซอร์/prompts ได้แบบกำหนดได้และบันทึก seed ได้ | สัญญา L1 และเกณฑ์วัดทั้งหมดรันซ้ำไม่ได้ |
| A-2 | โฮสต์จำลองรัน `Session` ตัวเดียวตลอดงานได้ (ไม่ถูกหยุดกลาง session) | Memory ข้าม step ขาด — ต้องยอมรับเป็น gap แบบ N8 ไม่ใช่เคลมต่อเนื่อง |
| A-3 | Provider ภายนอกคืน scalar ในหน่วยของ joint ได้ถูกต้องเชิงรูปแบบ (แม้ค่าจะผิดเชิงความหมาย) | Adapter boundary แตก — ค่าผิดหน่วยต้องถูก `guard`/type จับที่ต้นทาง ไม่ใช่ปลายทาง |
| A-4 | เจ้าของโครงการอนุมัติขอบเขตชั้นบน (Learning/Self/Affective/Personality) เป็นงานแยกหลัง M6 ผ่านเกณฑ์ | ถ้าไม่อนุมัติ หัวข้อ §11 และ Roadmap Stage G–H เป็นเพียงบันทึกข้อเสนอ ไม่มีความหมายเชิงแผนงาน |
| A-5 | ทุกชั้นบนยอมรับการวัดด้วย held-out benchmark (Roadmap) เป็นเกณฑ์ตัดสิน ไม่ใช่ความประทับใจเชิงคุณภาพ | ถ้าไม่ยอมรับ เอกสารนี้ห้ามถูกอ้างว่า "ผ่าน" ด้วยหลักฐานใดนอกจากชุดวัดที่ freeze แล้ว |

---

*แฟ้มนี้เป็นส่วนเสริมของ Phase 0b (docs only) — อินเทอร์เฟซทั้งหมดเป็นข้อเสนอ ไม่ใช่ syntax/โค้ดที่มีอยู่ และไม่มีผลจนกว่าเจ้าของจะอนุมัติพร้อมบันทึกใน `DECISIONS.md` ตามขั้นตอน repo*
