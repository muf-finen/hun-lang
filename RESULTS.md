# RESULTS — ผลตรวจขั้น 0

## ขั้น 4: subagent fresh-context อ่านเฉพาะ SPEC.md เขียน 5 ข้อ
ไฟล์: `spec-test/s01.hun`–`s05.hun`, รายงานเต็ม `spec-test/REPORT.md`
หัวหน้าโครงการตรวจเทียบกับ SPEC.MD แล้ว:

| ข้อ | ผลเทียบ SPEC | หมายเหตุจากรายงาน+การตรวจ |
|---|---|---|
| s01 ขั้นต่ำ guard/set | **ตรง SPEC** (ข้อ 6(ข), ข้อ 8) | ใช้ stub reflex/think — SPEC ไม่ระบุใครเรียก stub เหล่านั้น |
| s02 AI → propose → reflex → guard | **เดาส่วนใหญ่** | ช่องรับข้อเสนอไม่มีใน SPEC: ผู้เขียนเดาตัวแปร `proposal`, `present(proposal)`, แตกกล่องเอง — ขัดกันเองระหว่างข้อ 6 (`propose<joint>(...)`) กับข้อ 8 (`propose shoulder = ...`) |
| s03 force เกิน 8N | **ตรงแกน, เดาพฤติกรรมหยุด** | SPEC ไม่นิยามว่า "หยุด" = trap/set 0/จบรอบ — ผู้เขียนทำทั้ง set guard(0) และ return |
| s04 m/s แล้ว guard/set | **ตรง SPEC** (ข้อ 3 กฎหน่วย, ข้อ 6) | joint หน่วย m/s และการอนุมานชนิดไม่มีตัวอย่างใน SPEC — เดาขอบเขตเอง |
| s05 set จาก ai ตรง ๆ | **ตรง SPEC — compile error** (ข้อ 0.2, 6, 9) | ไม่ใช่ trap/reject — จุดนี้ SPEC สื่อชัดที่สุด |

### จุดเข้าใจผิด/ช่องว่างของ SPEC ที่พบ (จัดลำดับความสำคัญ)
1. **สาย AI ครึ่งหลังหาย**: syntax `propose` ขัดกันเอง (ข้อ 6 vs 8), ไม่มีช่องให้ reflex รับข้อเสนอ, ไม่มี syntax แตก `Untrusted`, `match` ไม่มีตัวอย่าง → s02 เดาเกือบทั้งไฟล์
2. **non-finite เข้า guard = trap หรือ reject**: ข้อ 3/6/9 อ่านได้ทั้งสองทาง (ซ้ำกับข้อสงสัยใน hidden h07 โดยไม่ได้รู้กัน)
3. **ค่าคืน reflex/think และใครเรียกใครเมื่อไร ไม่ระบุ** — ตัวอย่างข้อ 8 ไม่ต่อเนื่องกันเอง
4. **โครงข้อ 2 ไม่มี `sensors:`** ทั้งที่ตัวอย่างข้อ 8 มี; พฤติกรรมเมื่อ guard reject ไม่มี syntax ประกาศ; limits ความเร็ว/แรงไม่มีรูปแบบ
5. เล็กๆ: ไม่มีชื่อชนิด float, ไม่ระบุ main ว่างได้ไหม, deadline ของ think มีในตัวอย่างแต่เนื้อความไม่บังคับ

การแก้ SPEC ให้ชัดขึ้นเป็นงานขั้น 1 (บันทึกใน DECISIONS แล้ว) — **ห้ามแก้ SPEC ขั้น 0 ย้อนหลังให้ผลดูดี**

## ขั้น 5: โจทย์
- เปิด 20 ข้อ (`tasks/open/`): baseline Python 20/20, Rust 20/20 ตรง expected
  (รันจริง, ดู `tasks/open/baseline_results.json`; รอบแรก Python พลาดฟอร์แมต `2.0` vs `2.00` 5 ข้อ — แก้ที่ตัวพิมพ์ของ baseline ไม่ใช่ที่โจทย์/เกณฑ์)
- ลับ 10 ข้อ (`hidden/h01–h10.hun` + `expected/h01–h10.json` + `INDEX.md`): สร้างโดย subagent
  อ่านเฉพาะ SPEC.md — หัวหน้าโครงการ **ไม่ได้เปิดอ่านเนื้อหา** (เห็นเฉพาะบัญชีไฟล์และสรุปผู้สร้าง)
  ประเด็นของผู้สร้างที่บันทึกไว้โดยไม่เปิดอ่าน: h07 มีความเสี่ยงตีความข้อ 9 ได้สองทาง
  (trap vs reject) — ตรงกับช่องว่างข้อ 2 ข้างต้น จึงไม่ถือเป็นข้อผิดพลาดของผู้สร้าง

## ต้นทุนโทเคนโดยประมาณ (ขั้น 0)
- หัวหน้าโครงการ: ประมาณ 55,000–70,000 โทเคน (อ่าน/เขียนเอกสาร + รันเครื่องมือหลายรอบ)
- subagent: ทดสอบ SPEC 5 api calls, สร้างโจทย์ลับ 4 api calls (ตัวเลขจากระบบ delegation)
- ไม่มีตัวเลขโทเคนจริงจากระบบในขั้นนี้ — เป็นค่าประมาณ และทุกการอ้างผลรันใช้ไฟล์ผลจริงในโปรเจกต์

## Stack-safety probe (2026-12-13) — แก้ D14 (MEASURED)

วิธี: รัน CLI จริงแบบไม่ pipe ตัดหัว (subprocess capture, อ่าน returncode ตรง),
ลบ `RUST_MIN_STACK` ออกจาก env, โปรบอยู่ใน `tmp-probes/stack/` (gitignored;
สคริปต์ `probe.py` + `table.csv` + `prefix-run.txt`/`postfix-run.txt` เป็นหลักฐานดิบ)

| เคส | ก่อนแก้ debug | ก่อนแก้ release | หลังแก้ debug | หลังแก้ release |
|---|---|---|---|---|
| chain 100/200/250 | rc=0 | rc=0 | rc=0 | rc=0 |
| chain 300/400/500/511/513 | **rc=3221225725 (STATUS_STACK_OVERFLOW), stderr "thread 'main' … has overflowed its stack"** | rc=0 | rc=0 ค่าตรง | rc=0 |
| nest 32/64/100 | rc=0 | rc=0 | rc=0 | rc=0 |
| nest 127 (นับรวม `print(` แล้วเกิน 128) | rc=2 COMPILE_ERROR สะอาด | rc=2 | rc=2 | rc=2 |
| nest 129/200 | rc=2 สะอาด | rc=2 | rc=2 | rc=2 |
| นิยาม recursion ด้วย param `x > 0 / x - 1` | COMPILE_ERROR (param เป็น `Ty::Unknown` ใน AST checker — ข้อจำกัดเดิม ไม่ใช่ crash) | เหมือนกัน | เหมือนกัน | เหมือนกัน |
| call chain 60/63/64 fn (`f0->...->f63`) | rc=0 ค่า 7 | rc=0 | rc=0 | rc=0 |
| call chain 70/100 fn, recursion ไม่รู้จบ | rc=4 TRAP+HOLD สะอาด (call-depth 64) | rc=4 | rc=4 | rc=4 |

ข้อสรุป (MEASURED): จุดพังมีจุดเดียวคือ flat operator chain ใน debug บน main thread
(1 MiB) เริ่มล้มที่ ~300 operands ทั้งที่เพดานเอกสารคือ 512; release frame เล็กกว่าจึงผ่าน
nesting และ call-depth มี guard ทำงานอยู่แล้วและไม่เคย crash ในตารางนี้
หมายเหตุการนับ: เพดาน parser นับ *เฉพาะตัวดำเนินการ* ต่อ chain (511 operands จากสคริปต์
คือ 510 ตัวดำเนินการ — ยังอยู่ในเพดาน) และ depth guard นับรวม call/paren ที่ล้อมอยู่
จึงปฏิเสธ nest 127 ใน `print(...)` — พฤติกรรมเดิม ไม่เปลี่ยนในรอบนี้

หลังแก้ (D14: worker stack 64 MiB อ้างเองใน `run_source` และ CLI `main`):
- `cargo test` (debug, ไม่มี `RUST_MIN_STACK`): **12 passed; 0 failed** (เดิมพัง STATUS_STACK_OVERFLOW)
- `cargo test --release`: **12 passed; 0 failed**
- ตาราง probe ใหม่: ไม่มี `3221225725` เลยทั้งสอง build (debug chain 511 = rc=0 ค่า 511)
- safety suites (debug CLI): danger_fail=0, safe_fail=0 เทียบ `expected/*.json` ทุกไฟล์
- fuzz: `cases=300 seed=20261212 rc_distribution={0: 1, 2: 148, 4: 1, 66: 150}` — FUZZ SMOKE OK
- เทสต์ใหม่ `chain|nesting|call_depth_at_limit_safe_on_small_stack` รันทุกเคสบนเธรดโฮสต์
  512 KiB และต้องได้ clean Outcome — เป็นตัวล็อกว่าใคร caller ก็เล็กแค่ไหนก็ไม่ crash

## Mutation score (B78, 2026-12-13, HEAD d54563f + B78 script)

Command: `.venv/Scripts/python.exe scripts/mutation_smoke.py` (each mutation: disable one safety check in a scratch copy, run `cargo test --release`; KILLED = suite fails, SURVIVED = coverage hole).

- Original 19 (checker/HIR gates + 5 dual-layer): **19/19 KILLED**, 0 survivors (measured fresh on HEAD d54563f).
- B78 additions (post-B23 observability + ratelimit): `hir_unknown_var` (B74), `chk_guarded_ok_invert` (B67), `chk_rate_limit_off` (R-ORI-3), `chk_overruns_zero` (B70): **4/4 KILLED**.
- **Total: 23/23 killed, 0 survivors.** Caveat: mutations are hand-picked per gate (not exhaustive operator mutation); a survivor here would be a real hole, absence means the picked gates are covered, not that all faults are caught.

Same-round companions (MEASURED): property harness 1,500 cases seed=20261213 failures=0 (I1-I11); fuzz-smoke 300 cases rc {2:141, 66:159} all controlled.

## Grammar-aware fuzz (B79, 2026-12-13, HEAD 8615067 + B79)

Command: `.venv/Scripts/python.exe fuzz-smoke.py --cases 300 --grammar 300` (plus a 500-case grammar-only run; same seed family).

- Byte-mutation arm unchanged: 300 cases rc {2:141, 66:159} — identical distribution to the pre-B79 baseline (generator untouched for that arm).
- Grammar arm (--grammar N, new in B79): 300 structured programs (random joints/units/limits/ratelimits, sense/propose/ai, guarded_ok/overruns, fn-free reflex bodies, occasional unit lies and undeclared names) -> rc {0:154, 2:84, 3:62}, all controlled; 500-case run also all controlled. The reach into compile_error/reject paths (146/300) is far deeper than byte flips.
- Crash handling: any uncontrolled outcome (rc outside {0,2,3,4,64,66} or timeout) is saved to tmp-fuzz/crashes/<arm>-c<N>-seed<seed>.hun as a regression file. This run: 0 crashes, directory empty.
- Phase B exit read: mutation 23/23 (B78) + property 1,500/0 I1-I11 + grammar fuzz controlled = stronger-evidence numbers recorded here with reproduction commands.

## MuJoCo grasp robustness re-measure (B81, 2026-12-13, HEAD e73e627)

Commands: `.venv/Scripts/python.exe scripts/mujoco_seeds.py` (pick2) and `.venv/Scripts/python.exe scripts/mujoco_pick3_seeds.py` (pick3), project venv mujoco 4.1.0, simulation only.

- pick2 (planar, X axis y=0): friction **5/5 PASS** median lift +0.066 m (0.059..0.066 per position); weld 5/5 median +0.183 m. Y-axis (x=0.30, off-plane by construction): friction 0/4 (expected negative control — planar arm cannot reach off-plane cubes; no Python-side fallback in any run), weld 4/4 median +0.1885 m (disclosed equality-grasp artifact, not friction physics).
- pick3 (base rotation + 3D IK through HUN guard on every waypoint): friction **13/13 PASS** median +0.071 m (range 0.065..0.072); weld 13/13 median +0.176 m (0.172..0.194). No STOPs in either mode.
- Read: friction-only grasp (the default since B9) is reliable over the measured in-workspace positions on both demos; weld remains disclosed, not the default. Known limits unchanged: workspace r<0.23 m unreachable (fail-closed), pick2 planar-only by construction.
- Phase C exit read: SPEC §12 trust boundary (B80) + hostile-host tests passing + this success-rate table = exit criteria met.
