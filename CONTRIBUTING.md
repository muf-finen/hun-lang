# Contributing to HUN

[Ground rules](#ground-rules) · [Workflow](#workflow) · [Before you start](#before-you-start) · [License of contributions](#license-of-contributions) · [All documents](docs/README.md)

Thanks for stopping by. HUN is alpha and simulation-only. It has an
interpreter, a `.hun → Rust` transpiler, a typed Rust safety API, a C ABI
and an experimental ROS 2 bridge. Growing the language is paused
(D61, D83). Current work goes into a policy file that HUN's engine
enforces (D95), compiled by `hun-interp policy compile` (D97).

The most useful contributions right now are:

- a program that gets past the guard, or a safe program that is rejected
  (report a guard bypass privately, see [`SECURITY.md`](SECURITY.md));
- a test that pins down a gap listed in [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md);
- wording in the docs that does not match what the code does;
- feedback from running HUN, or a policy file, next to a robot
  stack in simulation.

## Ground rules

1. **Never edit tests or expected outputs to make a check pass.** If a
   dangerous program runs, the checker has a bug: fix the checker. If a
   safe program is rejected, fix the checker or the spec, and say which.
   Existing tests, expected outputs and gate files are frozen; a change to
   one needs the maintainer's yes first.
2. **Spec changes are recorded.** `SPEC.md` is the only spec. A change to
   it needs a `DECISIONS.md` entry. A change that breaks a program that is
   valid today also needs a new SPEC version (AGENTS.md invariant 8).
3. **Measure, don't claim.** A claim such as "faster" or "safer than X"
   needs the command that produced it and its output in the PR.
4. **Keep the gate absolute.** No path from AI output to a motor except
   `propose → present → unwrap_untrusted → guard → set`.
5. **Write in English** (D60): code, comments, docs, commit messages,
   issues and PRs.

## Workflow

Write the failing test first, then the smallest change that makes it pass.

```bash
cargo build
cargo test
bash scripts/preflight.sh   # fails if a frozen path changed
bash scripts/gate.sh        # Linux or macOS: tests, release build, both safety suites
```

`cargo test` needs Python 3.11 or later and, on Linux and macOS, a C++
compiler: `tests/policy_examples.rs` runs the policy-file examples, and
`tests/policy_cli.rs` compares the policy compiler with the Python prototype.

On Windows, run `cargo test`, `cargo build --release` and
`python scripts\gate_suites.py target\release\hun-interp.exe`.
`scripts\gate.cmd` expects a Rust toolchain inside the repository, so it
does not work on a fresh clone.

What the checks cover:

- `safety-tests/` and `safety-tests-v2/`: every dangerous program is
  rejected and every safe program is accepted, with the expected outcome
  and exit code.
- `adversarial/`: every program gets the outcome listed in
  `adversarial/expected-outcomes.txt`. A new adversarial program needs a
  line there, or `cargo test` fails.
- `scripts/check_docs.py` (run in CI): the README, the website and the
  status lines name the current version and test count.

CI (`.github/workflows/ci.yml`) must be green before a PR is merged.

## Before you start

Open an issue before a large change. Small fixes and new test cases are
welcome as they are. Fill in the pull request template, including the
commands you ran.

Key documents:

- [`SPEC.md`](SPEC.md): the normative specification.
- [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md): how to write correct programs; every
  example is run by a test.
- [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md), [`DECISIONS.md`](DECISIONS.md),
  [`ROADMAP.md`](ROADMAP.md) and [`SECURITY.md`](SECURITY.md).
- [`AGENTS.md`](AGENTS.md): its invariants apply to every code change.
- [`assets/README.md`](assets/README.md): colours, logo and diagrams, and how
  to rebuild them.

## License of contributions

HUN is licensed under MIT or Apache-2.0, at your option. Unless you
explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
