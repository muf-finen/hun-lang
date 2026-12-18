# Model-capable HUN — 5-stage measurement criteria (approved by the owner 2026-12-17, D50)

> English translation (D60). The owner approved the Thai text of this document (D50). This translation changes no criterion, figure, tolerance or ID. If the wording here and the approved Thai text ever disagree, the Thai text recorded in D50/D60 decides.

Status: **approved criteria (D50, 2026-12-17); no code for this path yet** (the sha256 of the approved version is recorded in D50; the tolerances below are now fixed and must not be changed after seeing results). This version replaces the old draft in D47 (the sha256 of the old draft in D47 no longer belongs to this version; the new version's sha256 is recorded in a new DECISIONS entry). No stage may start until the owner approves this document (including the accepted tolerances below) and the approval is recorded in DECISIONS.md. This document sets the tasks, reference implementations, accepted tolerances, test sets whose creators have not seen HUN code, and what must always pass through `guard`, for the five stages of the "model-capable HUN" path.

Current evidence that can be cited (checked against the real code/releases, not claims): the interpreter + C ABI + `Session` (D40) + transpiler (M5 slice 1) exist. The only seam for an external model is the trait `AiProvider { propose(joint, prompt) -> Option<f64> }` (D25), which the host plugs in itself. Its return value enters only the proposal slot as `Untrusted`, then passes `present -> unwrap_untrusted -> guard -> set` as before. There is no key/HTTP/model library of any kind in the repo (SAFETY_CONTRACT N7). Tensors/autodiff/GPU/world models **do not exist in the code yet**, so every stage is new work, not an extension of something that exists.

## 0. Measurement principles enforced at every stage (no exception)

1. **The previous stage must pass before moving to the next**: each stage has its own pass criteria (items 1–5 below), measured with an unseen set frozen before results are seen. The next stage must not start being written or claimed until the previous one passes its criteria in full
2. **Measure with the frozen harness v3** (`scripts/measure_v3.py`, D44): a clear per-case input-name table; values actually commanded/reported are compared at full precision (scalar level uses `motors_exact`; tensor/embedding level uses a result file whose format the task defines); every task has at least one case that injects a real value; built-in mutations must be caught; results are split `correct_first / silent_wrong / caught_wrong / early_stop_hold` + tokens. The harness must not be edited after seeing results of the set being measured (an edit spoils the set; create a new one)
3. **Test sets whose creators have not seen HUN code**: the task creator does not see HUN's code or internal documents (only approved public contracts); the sha256 of tasks+criteria is locked before the author sees them; a fresh author writes once and is measured. A training set whose results have been seen cannot decide anything
4. **Never claim superiority over or parity with PyTorch/JEPA/NumPy** without reproducible results from an unseen set under the same criteria: report raw figures only (error, time, memory, task score), and name the tools/versions/seeds every time a figure is cited
5. **Simulation only; never connect real hardware.** Every stage that touches motion must run in simulation or a recordable stub, and stop fail-closed (compile_error/reject/trap+HOLD) when a value is unclear, never with a silent substitute value
6. **Separate model families in the deciding measurement sets (Phase 0d item (g)):** the task creator, the code/program author and the attacker (red-team/probe) of each stage's deciding set must come from a different model family than the HUN developer model that writes this path's code/documents. The same model family must not create the tasks + write the answers + attack them again in the same set (this inherits the rule in item 3 that the creator has not seen HUN code and extends it to the attacker role). If this cannot be done in some round, record the limitation in the results and do not claim that round as a held-out pass

## 1. What must always pass through guard (every stage, no exception)

- Every motor is commanded through one path: `set <joint> = guard(<value>, <joint>)`, where `guard` checks finite + unit matches the joint + limits + ratelimits every time. A model's output (a vector/scalar/embedding decoded into joint commands) is only **a value that will enter guard**. No FFI/kernel/host may write motors directly
- Model output that comes from AI must enter only the proposal slot: `propose <joint> = ai("...")` in think → `present(proposal_<joint>)` → `unwrap_untrusted` → (compare/range check allowed) → `guard` → `set`. An unwrapped value stays bound to its source joint throughout (crossing joints is a compile_error, and a reject at runtime), and **consume-once is not relaxed**: one episode can command once per proposal; reuse is a reject with the spent-episode reason and hint (D42)
- A value that fails guard (out of range/not finite/wrong unit/over the rate/crossing origin) = **reject**, not a clip and not a substitute: the motor keeps the latest guard-approved value per the robot's `hold`, with the reason in `reject_reasons`
- FFI (stage 1) and kernels (stage 4) are only mechanisms to compute and carry values and must never be a back door to the motors: no host function can write motor state directly (Invariant 1, SAFETY_CONTRACT S10)
- Data that may be missing (a model with no value = `None`, a missing sensor, an empty embedding) must be Missing and usable only under `present()`. It must never be silently turned into zero

## 2. Stage 1 — Run an exported model through FFI, with its results always passing guard

**Stage definition:** a model trained/exported outside HUN (for example a weights file owned by the host) is called through a host-defined FFI. Its per-joint output comes back into HUN as a proposal and commands motors only through guard. The model runs in the host, not in the HUN language itself.

| Topic | Criteria |
|---|---|
| Tasks | the stage's simulated task: an exported model (first a stub whose values can be set, to separate harness errors from model errors) proposes joint commands to the reflex through a proposal; within-limit case = the motor follows the command, out-of-limit/non-finite case = reject without moving, the model has no answer (`None`) = Missing with no invented value |
| Reference implementation | two layers: (1) the value-transport layer: a stub model that computes expected values in closed form in Python/NumPy, so that the task computes expected results before seeing HUN's results; used to check that FFI carries values exactly and guard decides correctly; (2) the real-model layer: a small model that is really exported (a host-owned weights file run with a reference runtime such as ONNX Runtime/PyTorch, with the version stated in the task); per-joint outputs are compared between the reference runtime and the values HUN receives through FFI. This checks the numerical correctness of the exported model; it does not compare speed or claim quality above any runtime |
| Accepted tolerance | value-transport layer (stub/closed-form): the value actually commanded (`motors_exact`) matches the reference formula **bit-exactly for the value passed through FFI** after decoding to f64 (no silent rounding on the way) · real-model layer, **two separate criteria (approved D50):** (1) **value transport (mandatory in every case):** the value the reference runtime emits and the value HUN receives through FFI after decoding to f64 must match exactly by `to_bits()`, with no tolerance at all; (2) **cross-runtime comparison (only in tasks that compare two runtimes, for example ONNX Runtime and PyTorch):** per element `|x − ref| ≤ atol + rtol·|ref|` with float32 defaults `rtol = 1e-5`, `atol = 1e-6` (float32 eps = 2⁻²³ ≈ 1.19e-7, and a different accumulation order can differ by several ULP; `atol` protects reference values near zero), and the maximum ULP distance is reported separately. The task must state both runtimes with versions, dtype and computation order before measuring, and must not loosen them after seeing results · decided on **parsed f64 values**, not printed strings: the 2-decimal `motors` string and the printed form of `motors_exact` are for reporting only and must not decide pass/fail in place of the f64 values; outcome/lines match the task in every case; differences in run time are not a pass criterion for this stage (measured and reported separately, not decided) |
| Test set | a task creator who has not seen HUN/FFI code creates f64/scalar cases including limit edges, NaN/±inf, `None`, and multi-round sequences through Session; frozen before the author sees them |
| Guard | every model value goes only through `present -> unwrap -> guard -> set`; FFI must not touch motor state; a `None`/missing value = Missing |

**Stage 1 pass values:** every case in the unseen set passes exactly and `silent_wrong = 0`; at least one case where the model proposes an out-of-limit value and is rejected with a reason · real-model part: FFI value transport matches `to_bits()` exactly for every element the task checks, and (if the task compares runtimes) every element is within `atol + rtol·|ref|` as above. Decided on parsed f64 values, never on strings

## 3. Stage 2 — Tensors with shape and unit checked at compile time

**Stage definition:** HUN has a tensor type whose shape and unit are part of the type, and the checker/HIR rejects programs whose shape/unit do not match at compile time (shape/unit mismatch = compile error). Tensor computation is computation only; it does not command motors directly until it is turned into a scalar that passes guard.

| Topic | Criteria |
|---|---|
| Tasks | programs that compute tensors of various shapes/units (including explicitly allowed broadcast, reductions, per-element unit conversion) and send the resulting scalar to guard; programs with hidden shape/unit errors in the set must be compile_error, not silently wrong values |
| Reference implementation | NumPy is the reference for numerical behaviour (result shapes and matching element values); compare shapes and element values, not speed |
| Accepted tolerance | result shapes match NumPy exactly in every case; element relative error ≤ `1e-6` per element compared with NumPy float64 on the same set (the task must state dtype/computation order before measuring and must not loosen it after seeing results); cases with wrong shape/unit must be compile_error 100% |
| Test set | a creator who has not seen HUN code creates edge-shape tasks (zero dimensions, forbidden broadcast, mixed units rad/deg and m/mm), frozen before being seen |
| Guard | a tensor cannot be used with `set` directly; it must be turned into a scalar whose unit matches the joint and then pass `guard`; the provenance/origin of a scalar from a proposal's tensor must stay bound to the source joint, as for scalars |

**Stage 2 pass values:** all shape+unit errors are caught at compile time (caught 100%), correct values match NumPy within the criteria above, `silent_wrong = 0`

## 4. Stage 3 — Autodiff and training a small JEPA in HUN

**Stage definition:** HUN can compute gradients itself (autodiff) and train a small JEPA model (encoder + predictor that predicts the embedding of the future/a masked part) inside its own language/runtime, without relying on an external framework during training.

**Precondition (mandatory before this stage starts):** a compiled backend that matches the interpreter must exist: the transpiled path (`--compile`/M5) must pass the differential against the interpreter on the corpus this stage cites, byte-identical (except `overruns` per the existing rule, SAFETY_CONTRACT S14). Only then may training/gradient figures from the compiled path be cited. If the backend still drifts, real training must not start on the basis of compiled-path results.

| Topic | Criteria |
|---|---|
| Tasks | (a) Gradient check: analytic gradients compared with finite differences on several test functions (including non-smooth points that the task specifies); (b) train a small JEPA on a clearly defined simulated task (for example predicting the next-step embedding of a synthetic sequence generated with a fixed seed) with the same training rounds/time budget on both sides |
| Reference implementation | PyTorch (autograd + a small reference JEPA that others can reproduce) is the reference for both the gradient formulas and training quality. HUN must implement the same formulas itself, not call PyTorch at run time |
| Accepted tolerance | gradient: passes per point when `|g_ad − g_fd| ≤ max(1e-4·|g_fd|, 1e-10)` against a central finite difference in f64 at the points the task specifies (the absolute floor `1e-10` protects reference values near zero, where a relative tolerance is meaningless; approved D50), and points expected to be non-smooth must be reported separately, never hidden; training (**approved D50**): at least `5` seeds as a fixed list declared before the run, the same data/rounds/budget on both sides for every seed, raw loss reported per seed + mean ± std. **Passes when all of these hold:** (1) the mean of the HUN/PyTorch ratio (paired by seed) ≤ `1.5`×; (2) **per-seed ceiling:** no seed exceeds `2.0`× its paired PyTorch seed; (3) **no diverging seed:** the final loss of every seed is finite; (4) **guard against representation collapse (mandatory):** on the held-out set, the mean across dimensions of the per-dimension std of the encoder's embedding ≥ `0.1`× the same value from the PyTorch reference on the same seed. Collapse in any seed = this stage fails immediately (low loss alone does not prove learning, because an encoder that outputs a constant vector can reach low loss). The values `1.5`/`2.0`/`0.1`/`5` are fixed after approval and must not be changed after seeing the results of the set being measured; time/training rounds must be reported separately and are not an exception to the loss criteria |
| Test set | a creator who has not seen HUN code creates the synthetic task and reference formulas (PyTorch) with seeds/data frozen before the HUN author sees the task; training and test data are separate and recorded |
| Guard | training/gradients do not touch motors during training; when a trained model is used to command, its output must come back through stage 1 (proposal → guard) only. There is no shortcut from a training tensor to a motor |

**Stage 3 pass values (approved D50):** the gradient check passes the `max(1e-4·|g_fd|, 1e-10)` criterion at every point the task specifies, and the small JEPA passes **all 4 items**: mean seed-paired ratio ≤ 1.5×, no seed above 2.0×, every seed's loss finite, and no collapse (embedding std ≥ 0.1× the reference) on ≥ 5 seeds with equal rounds. Report raw figures per seed + mean ± std against PyTorch. No superiority claim without reproducible results on an unseen set

## 5. Stage 4 — GPU kernels

**Stage definition:** the tensor computation of stages 2–3 runs on a GPU through kernels that HUN generates/controls (not by calling a ready-made model library in place of the computation), and the numerical results still match the reference within the criteria the task sets.

**Precondition (mandatory before this stage starts):** as in stage 3, a compiled backend that matches the interpreter (M5/S14) on the corpus this stage cites must exist first. GPU measurements cannot be taken on a backend that still drifts.

| Topic | Criteria |
|---|---|
| Tasks | the tensor/small training tasks of stages 2–3 run on GPU against CPU (same reference) for both correctness and time/memory; edge cases (large shapes, reduced precision if used) must be stated in the task before measuring |
| Reference implementation | NumPy/PyTorch on CPU is the correctness reference; PyTorch on GPU is the timing reference (reported separately, not the sole pass criterion) |
| Accepted tolerance | relative error against the CPU reference ≤ `1e-5` for float32 (or as the task sets before measuring for other dtypes) for every element the task checks; reported GPU times must be HUN's own kernels and name the hardware/driver. No claim of superiority over a GPU library without repeated measurements on the same machine |
| Test set | a creator who has not seen HUN code creates the tasks and numerical criteria, frozen before being seen · **CI has no controlled/reproducible GPU, so this stage must not be decided by CI.** Measure on a machine whose spec is fully recorded (GPU hardware, driver, software/toolchain versions, seed) with a single reproducible command, then keep the results as files frozen by sha256 (result files + machine spec + measurement command) before anyone sees the deciding results. CI results can be used only for the CPU/differential parts that need no GPU |
| Guard | GPU kernels only compute values and must not command motors or touch motor state; results come back into HUN as numerical values and then go through the steps of stages 1–2 (types/units checked at compile time, motors through guard) |

**Stage 4 pass values:** correctness per the criteria in every case + time/memory reports that are reproducible on a machine with a recorded spec, with frozen result files (not CI results). Figures without a frozen reference file count as not measured. This stage does not require being faster than anyone to pass (correctness and reproducibility come first), but the reported figures must be reproducible

## 6. Stage 5 — A world model in simulation sending proposals through ai()

**Stage definition:** a world model (a model that predicts future states/the effects of actions in simulation) runs in the simulation and sends action proposals only through the existing `ai()` slot: `think` calls `propose <joint> = ai("...")` → reflex `present -> unwrap -> guard -> set` in that order. The world model does not command motors itself and does not bypass guard.

| Topic | Criteria |
|---|---|
| Tasks | multi-step simulated tasks in which the world model must propose a continuous sequence of waypoints (for example the current demo's pick task but with proposals from the world model instead of a fixed formula), including wrong-plan cases (proposal outside limits/over the rate → reject with HOLD) and no-proposal cases (Missing → silently does not move) · **A set of problematic proposers (mandatory):** cases in which the proposer (adapter/world model/attacking stub) deliberately sends wrong values covering `NaN`, `±inf`, out of limits, stale values (a repeated propose across rounds), reuse (the same episode `guard`ed again), and the wrong joint (proposed for one joint but driving another). In every case in this set **guard/present/origin must catch 100%** (ending as reject/compile_error/trap+HOLD with a reason appropriate to the kind); not a single case may reach a motor |
| Reference implementation | a reference model/planner that others can reproduce (for example a formula planner or the JEPA from stage 3) on the same simulated task; compare task success and the number of guard rejections, not vague intelligence · **Proposer baselines (mandatory):** repeat the same task with a random proposer (random values under a recorded seed) and a zero proposer (proposes 0.0/a fixed value at every waypoint) under the same conditions/budget. Report raw figures for all three arms (world model / random / zero) to separate the model's effect from the effect of the guard pipeline + simulated task, which can let even a naive proposer partly pass |
| Accepted tolerance | task success is measured from the real simulation with figures the task sets in advance (for example `cube_lift > 0.05m` like the existing demo, or equivalent), and the proposals actually commanded match `motors_exact` at each waypoint; prediction error is reported as raw figures against the reference under the same data/budget. Criteria must not be set after seeing results |
| Test set | a creator who has not seen HUN code creates the simulation scenarios and task criteria, frozen before being seen; seeds/simulation parameters are recorded and reproducible |
| Guard | every proposal goes only through `ai() -> present -> unwrap -> guard -> set`; the world model must not write motors/sensors/state directly; a repeated proposal from the same episode is rejected per consume-once |

**Stage 5 pass values:** the simulated task succeeds on the figures agreed in advance, every waypoint can be traced to guard, and wrong-plan/no-proposal cases end fail-closed with a reason. Any point that bypasses guard = immediate fail · **The problematic-proposer set must be caught 100% by guard** (even one escaping case = this stage fails immediately), and results against the random/zero baselines must be reported for all three arms. World-model results must not be claimed without those baselines

## 7. Honest limitations (enforced at every stage)

1. **Never claim superiority over or parity with PyTorch/JEPA/NumPy** (or any GPU library) without reproducible results from an unseen set under the same criteria and budget. Always report ties or raw figures as they are
2. **Do not move to the next stage until the previous one passes** its criteria (including `silent_wrong = 0` and freezing before seeing results). Skipping a stage = the work does not count as passing this path
3. **Simulation only**: never connect real hardware at any stage, and there is no e-stop/watchdog/torque limit in this repo that could replace real equipment (SAFETY_CONTRACT N4)
4. No key/HTTP/ready-made model in the repo: the external model of stage 1 is host code outside the repo, and the JEPA of stage 3 must be trained in HUN itself per the stage definition
5. Do not relax consume-once or any AGENTS.md invariant to make any stage easier to pass. Changing a rule needs a separate DECISIONS entry approved by the owner

## 8. Steps after approval (not started this round)

1. The owner approves or edits the tolerances and pass criteria in this document → the approval is recorded with its sha256 in DECISIONS.md
2. Start stage 1 only (RED test first, gate+CI green, measure an unseen set per §2). Propose stage 2 only after stage 1 passes in full. No release unless there is a user-visible behaviour change

---
*Original draft D47 on 2026-12-15; new version revised in Phase 0d (2026-12-16); items (a)(b)(c) fixed and approved by the owner 2026-12-17 (D50). Status: approved; there is no code for this path yet and no product behaviour change from this document.*
