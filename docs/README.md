# HUN documentation

Every document in the project, grouped by what you want to do. HUN is alpha and simulation only.

[Website](https://muf-finen.github.io/hun-lang/) · [Repository README](../README.md) · [Releases](https://github.com/muf-finen/hun-lang/releases)

## Start here

| Document | What it is for |
|---|---|
| [Quickstart](QUICKSTART.md) | Block an unsafe AI command from Python or C++ with a policy file, in 10 minutes |
| [Author guide](../AUTHOR_GUIDE.md) | How to write correct HUN programs. A test runs every example in it |
| [ROS 2 integration](../integrations/ros2/README.md) | The experimental bridge and safety node |

## Rules and guarantees

| Document | What it is for |
|---|---|
| [Specification](../SPEC.md) | The normative language specification |
| [Safety contract](../SAFETY_CONTRACT.md) | Each guaranteed property with its test, and the list of what is not guaranteed |
| [Known issues](../KNOWN_ISSUES.md) | Confirmed gaps that are still open |
| [Decisions](../DECISIONS.md) | Every design decision (D numbers) and the reason for it |

## Measurements and evidence

| Document | What it is for |
|---|---|
| [Hazard benchmark results (D2)](D2_HAZARD_RESULTS.md) | HUN against Python with a guard library. HUN missed its 50% target; no measured difference at this sample size |
| [HUN against hand-written guards](GUARD_COMPARISON.md) | Correctness, latency, memory, code size and mistakes caught, including where HUN loses |
| [Benchmarks](BENCHMARKS.md) | Time and memory of the interpreter, the Session API and the C ABI on one machine |
| [Fault injection](FAULT_INJECTION.md) | Sensor dropouts, NaN and infinite values, overruns and hostile C ABI input |

### Criteria fixed before a run

These say how a result is judged, and were written before the result existed. They are kept as approved.

| Document | Status |
|---|---|
| [Hazard benchmark criteria](HAZARD_BENCHMARK_CRITERIA.md) | Approved (D59) |
| [D2 pre-registration](D2_HAZARD_PREREG.md) | Run; results above |
| [D3 pre-registration, outside authors](D3_OUTSIDE_AUTHORS_PREREG.md) | Approved (D96), not run yet |
| [M6 measurement criteria](M6_MEASUREMENT_CRITERIA.md) | Approved (D46), no M6 code yet |
| [Model path criteria](MODEL_PATH_CRITERIA.md) | Approved (D50), no code for this path yet |

## Project

| Document | What it is for |
|---|---|
| [Roadmap](../ROADMAP.md) | The order of work and the exit criteria of each milestone |
| [Changelog](../CHANGELOG.md) | What changed in each release |
| [Contributing](../CONTRIBUTING.md) | What helps most, the ground rules and the checks to run |
| [Security policy](../SECURITY.md) | How to report a guard bypass privately |
| [Releasing](RELEASING.md) | How a release is made and checked |
| [Brand and visual assets](../assets/README.md) | Colours, type, logo and diagrams, and how to rebuild them |

## Proposals, not implemented

Nothing in these documents exists as code. They are architecture proposals for a simulated humanoid robot and take effect only if the owner approves them and records it in [DECISIONS.md](../DECISIONS.md).

| Document | What it proposes |
|---|---|
| [Cognitive architecture](HUN_ANDROID_COGNITIVE_ARCHITECTURE.md) | The overall layers |
| [Interfaces](INTERFACES.md) | What each layer hands to the next |
| [Cognitive data contract](COGNITIVE_DATA_CONTRACT.md) | The data types that flow between layers |
| [Android roadmap](ANDROID_ROADMAP.md) | A staged plan, as an appendix to the roadmap |
| [Phase 0 audit and RFC](PHASE0_AUDIT_ANDROID_RFC.md) | The repository audit that preceded the proposal, 2026-12-16 |
