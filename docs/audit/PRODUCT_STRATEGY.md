# Product strategy after v0.9.0

How HUN should describe itself, who it is for first, and what to stop doing, given what v0.9.0 can show today. Market facts here are assumptions, because nobody outside the project has used HUN yet. Talking to users, choosing partners, pricing and licensing are the owner's decisions; this document plans them and does not do them.

Labels follow [AUDIT_V0.9.0.md](AUDIT_V0.9.0.md).

## 1. Where things stand (Verified)

- The repo has 0 stars and 0 forks, and is MIT-licensed (`gh api repos/muf-finen/hun-lang`).
- Issues #53 to #62 were opened from the owner's account, not by outside users (project notes, 2026-12-18).
- 23 releases in 7 days (2026-12-12 to 2026-12-18).
- The crate is not on crates.io; the ROS 2 bridge is not a release asset; ROS 2 has run only offline and against a stub.
- The owner chose "integration first" on 2026-12-18 and paused language growth (D61 problem statement).

So there is no usage evidence yet in either direction. The external review's 7.5/10 is one reader's opinion, and so is this audit.

## 2. Positioning

The review proposes "AI-to-Robot Safety Runtime". The direction fits what v0.9.0 does. The wording should not promise more than the evidence shows.

What HUN can truthfully say today (Recommendation):

> HUN is a small policy language and runtime that sits between an AI planner and a robot controller. Every command passes one check against declared limits, units, per-round travel and sensor presence; missing inputs hold the joint; untrusted AI values are tracked at compile time. Tested in simulation, with a ROS 2 bridge.

What HUN should not claim yet:

| Claim | Why not (Verified) |
|---|---|
| "Real-time" | Deadlines are wall-clock; tails reach milliseconds (N4, BENCHMARKS) |
| "Rate limits" without qualification | Per round, not per second (SAFETY_GAP_REGISTER H-1) |
| "Production-ready ROS 2 integration" | Never run on real ROS 2; memory grows without bound in the bridge (H-2, H-15) |
| "Safer than a hand-written guard" | Not measured (COMPETITIVE_BENCHMARK_PLAN) |
| Any safety certification or standard compliance | None exists or is in progress |
| "Python support" | Through `ctypes` or the bridge protocol only |

Recommendation: change public wording only after the P0 docs pass in [ROADMAP_V0.10.0.md](ROADMAP_V0.10.0.md), so README, website and release notes change together.

## 3. First users (Unverified hypotheses)

These are guesses to test with interviews, not findings.

1. Research groups and small teams putting LLM or VLM planners on simulated arms, who want a checked layer before the controller and can accept a young tool.
2. Teaching: courses on robot safety or AI agents, where a readable policy file and a reject log are useful on their own.
3. Later, and only with more evidence: teams building products on real hardware. They will need an e-stop and driver limits below HUN in any case (N4), and many will need standards work that HUN does not address.

The review's suggested audience (robotics startups and integrators) is plausible but untested. Hypothesis 1 is the cheapest to reach and the closest to what the demo shows.

## 4. What to stop or pause

| Item | Review says | This audit (Recommendation) |
|---|---|---|
| New language syntax | Pause | Agree, with one possible exception: a time-based rate cap (T-2) may need a declaration. Prefer a host-side parameter if that keeps the language unchanged; decide in a D-entry |
| Self-evolving language, own AI model | Pause | Agree. Neither exists in this repo; keep them out of the HUN roadmap |
| Android and cognitive architecture docs in `docs/` | Not mentioned | Move to a clearly marked vision folder or `_internal/`, so evaluators see a safety runtime first. Owner's call, because they record the owner's direction |
| Frequent MINOR releases | Not mentioned | Release when an outside user would notice a change, with docs in sync (AUDIT F8) |

## 5. Plan for evidence of demand (owner-led)

Things the project can prepare (Recommendation, no outside contact):

- A 15-minute evaluation path: one container that runs the ROS 2 demo, prints the reject log and shows how to change `arm3.hun`. Issue #61.
- A one-page brief: problem, what HUN checks, what it does not, the demo, the limits table above.
- An interview script of about ten questions on how teams guard AI-generated commands today, what failed, and what they would need to trust a layer like HUN.
- A short list of public places where target users discuss this, for the owner to choose from.

Things only the owner does: contacting people, interviews, design partners, pilots, any public post or announcement, pricing, and any licence change. MIT stays until the owner decides otherwise; an open-core split is premature without users.

## 6. Measures of progress for v0.10.0 (Recommendation)

- An outside person can follow the evaluation path from a clean machine in under 15 minutes. Measured by the owner or a volunteer, not by the project's own sessions.
- D59 (with B2 if approved) has run and every result is published.
- SAFETY_GAP_REGISTER H-1, H-2, H-3 and H-12 are closed or documented as limits in README.
- Docs pass the new consistency check in the gate.
- Interview count and what was learned, if the owner runs interviews.

Stars and forks are not on this list. They follow from the points above and say little on their own.

## 7. Where the external review is right and wrong on strategy

- Right: the product question matters more than more features; the comparison with a custom guard is the core risk; new syntax and the "AI brain" ideas should wait.
- Overstated: "Python support" and broad ROS 2 claims in the proposed positioning go beyond what exists.
- Conflicts with project rules: hardware-in-the-loop (AGENTS.md forbids real hardware without the owner changing the rule).
- Outside this audit's reach: market size, competitors' traction, pricing. The review gives no sources for these, so they stay UNKNOWN here.
