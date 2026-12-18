# Safety gap register (v0.9.0)

A register of the places where HUN's safety story stops, as found on `404dd31`. It adds to SAFETY_CONTRACT.md (S1 to S15, N1 to N8) and KNOWN_ISSUES.md; it does not replace them. Nothing in this register has been fixed. Every fix that changes behaviour a host can see needs a DECISIONS entry and the owner's approval.

Labels follow [AUDIT_V0.9.0.md](AUDIT_V0.9.0.md): Verified, Recommendation, Unverified.

## How to read the table

- **Severity** is this audit's judgement for the use the project now proposes, a safety layer between an AI planner and a robot controller in simulation. High: a user following the docs could get unsafe or misleading behaviour without any warning from HUN. Medium: a real gap that the docs mention or that a careful user would catch. Low: hygiene or a documented limit.
- **Status**: *new* means this audit found it; *known* means it is already in SAFETY_CONTRACT or KNOWN_ISSUES; *by design* means the project chose it and the choice stays unless the owner changes it.
- **Where** gives a file and line or a probe in `docs/audit/probes/`.

## Register

| ID | Gap | Severity | Status | Where (Verified) | Proposed handling (Recommendation) |
|---|---|---|---|---|---|
| H-1 | `ratelimits:` caps travel per round, not per second. Calling `step` faster raises the allowed speed with no reject. 10 rapid steps moved `j1` 2.0 rad in about 1 ms | High | new | `SPEC.md:125`; probe `bridge_probe.py` [2] | Add an optional time-based cap: the host passes a monotonic timestamp per step and HUN caps travel by elapsed time, refusing steps that arrive faster than a declared minimum period. Keep the per-round cap. Needs a D-entry |
| H-2 | Consumed-proposal record grows forever; the bridge gains about 0.26 KB per step with 3 proposals per step. Projection (Unverified): about 1.1 GB per day at 50 Hz | High | known (KNOWN_ISSUES), impact new | `KNOWN_ISSUES.md` "Performance and memory"; probe `bridge_mem.py` | Bound the record without breaking consume-once (S6). One candidate: give each proposal a monotonic id per joint and keep only the highest consumed id per joint, refusing any id at or below it. Needs a D-entry and new frozen tests |
| H-3 | `Verdict::Accepted` is returned when a missing sensor forced HOLD and the AI target was not used; `Held` means a trap. A host that logs on the verdict alone records a hold as a success | Medium | new | `src/safety.rs:260-267,289`; `integrations/ros2/README.md:66`; probe [3] | Report what was applied, per joint (AI target, hold, reject), or add a verdict such as `AcceptedWithHold`. Fix the `hold_evidence` doc comment either way. Needs a D-entry because hosts match on `Verdict` |
| H-4 | ROS 2 node stamps sensors and proposals with receive time, so a message delayed in transit counts as fresh | Medium | new | `integrations/ros2/python/hun_safety_node.py:69,72` | Use `header.stamp` where the message has one, with a bound on clock skew; keep receive time as a fallback and log which was used |
| H-5 | Node re-sends the same AI target as a new proposal on every tick for up to `proposal_timeout = 0.5 s` (25 ticks at 50 Hz). HUN's consume-once rule cannot see this | Medium | new | `hun_bridge_client.py:117,164` | Send each AI message once, or tag it with an id that the bridge passes through so HUN can refuse a repeat. Make the hold-after-timeout explicit in a test |
| H-6 | `BridgeClient._read` blocks on `readline()` with no timeout. A hung bridge stops the node's timer; the controller keeps its last command and nothing says why | Medium | new | `hun_bridge_client.py:76` | Read with a deadline; on timeout publish a hold (or nothing plus a diagnostic), restart the bridge, and count it. Pair with an external watchdog on the controller side (see H-10) |
| H-7 | The demo program `arm3.hun` checks only that sensors are present, never that they agree with what was commanded. `q1 = 1.9` with `j1` commanded 0 still accepted a 0.2 rad move | Medium | new | `integrations/ros2/arm3.hun`; probe [4] | Add a tracking check to the example (reject or hold when `abs(sense qN - last command) > tolerance`) and an AUTHOR_GUIDE pattern for it. No language change needed |
| H-8 | Frozen sensors and small wrong sensor values are not detected (accepted inputs) | Medium | known (N5, FAULT_INJECTION gaps) | `SAFETY_CONTRACT.md` N5; `docs/FAULT_INJECTION.md` | Same pattern as H-7 for small errors; a frozen-value check needs a "last changed at" input from the host. Document as host responsibility until then |
| H-9 | Deadlines are wall-clock measurements; overruns are counted, not prevented. Session step tail measured at 5 to 30 ms on this VM | Medium | known (N4) | `SAFETY_CONTRACT.md` N4; `python3 scripts/bench.py` | Keep as a documented limit. State a recommended external watchdog period in the ROS 2 README |
| H-10 | HOLD is a software hold. There is no e-stop, torque limit or watchdog in HUN, so HOLD alone is not safe for every machine (a gravity-loaded arm, a moving vehicle) | Medium | by design (N4) | `SAFETY_CONTRACT.md` N4 | The external review is right that HOLD is not universal. Keep N4, and add one paragraph to the ROS 2 README naming what must sit below HUN on real hardware |
| H-11 | In-process host code is trusted; HUN is not a sandbox | Low | by design (N3) | `SAFETY_CONTRACT.md` N3 | No change. The bridge already runs HUN out of process, which helps |
| H-12 | Any ROS node can publish to `/forward_position_controller/commands` directly. HUN only gates motion if the planner cannot reach the controller topic | Medium | new | `integrations/ros2/README.md` (topic list); no SROS2 or remapping in `integrations/ros2/` | Document the required deployment: the planner publishes only to the AI proposal topic, the controller listens only to HUN's node (remap or namespace), and SROS2 access control where available. Add this to the ROS 2 README as a numbered requirement |
| H-13 | A sensor key spelled `ai:<joint>` is read as an AI proposal when no `AiProvider` is set | Low | known | `KNOWN_ISSUES.md:11` | Reject `ai:` sensor keys in the typed API and the bridge, and log them, so the legacy channel cannot be hit by accident |
| H-14 | First command of a never-commanded joint is not rate-limited | Low | known (N1) | `SAFETY_CONTRACT.md` N1 | Sessions already require a seed for capped joints (S15). No change |
| H-15 | The ROS 2 bridge, the typed `SafetyController` API and the Python nodes are outside the fault-injection suite; real ROS 2 has never been run in CI | Medium | known (FAULT_INJECTION "not covered") | `docs/FAULT_INJECTION.md:92`; `.github/workflows/ci.yml` (stub rclpy only) | Extend fault injection to the API and the bridge (see TECHNICAL_GAP_ANALYSIS T-4) and add a real ROS 2 job (T-6) |
| H-16 | `hold: zero` logs `HOLD(zero)` even for rate-limited joints, which it keeps (D39). Motor value right, log wrong | Low | known | `KNOWN_ISSUES.md:10` | Fix the log text. A log that overstates a hold matters once the audit log (#58) exists |

## Where the external review is right and wrong about safety

- Right that HOLD is not a universal safe state (H-10). HUN already says so in N4, so this is a documentation gap for ROS 2 users rather than a hidden flaw.
- Right that real ROS 2 and real AI are untested (H-15). The gaps that matter most were not in the review: H-1, H-2, H-3 and H-12.
- The review proposes hardware-in-the-loop for P2. AGENTS.md forbids real hardware, and the project instructions put any hardware operation behind the owner's approval. This register stays at simulation.

## Unverified assumptions in this register

- H-2's daily figure assumes linear growth beyond the 400,000 steps measured.
- H-12 assumes a default ROS 2 deployment without SROS2. A user who already locks down topics is not exposed.
- H-9's tail figures come from one shared 4-CPU VM. A dedicated machine will differ; how much is UNKNOWN.
