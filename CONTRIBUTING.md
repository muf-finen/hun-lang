# Contributing to HUN

Thanks for stopping by. HUN is early (alpha, simulation only), and the most
useful contributions right now are:

- **Failing cases:** a `.hun` program that the checker accepts but should
  reject, or rejects but should accept.
- **Examples:** small, runnable programs that show a real robot-control pattern.
- **Spec clarity:** places where [`SPEC.md`](SPEC.md) is ambiguous or
  disagrees with the interpreter.

If you think you have found a way for an unguarded value to reach a motor,
do not open a public issue; follow [`SECURITY.md`](SECURITY.md).

## Ground rules

1. **Never edit tests or expected outputs to make the checker pass.**
   If a dangerous program runs, that is a checker bug: fix the checker.
   If a safe program is rejected, that is also a checker bug: fix the checker
   or the spec, and say which.
2. **Spec changes are recorded.** `SPEC.md` is the only spec; a change to it
   needs a `DECISIONS.md` entry.
3. **Measure, don't claim.** "Faster/safer than X" needs the command and its
   output in the PR.
4. **Keep the safety gate absolute:** no path from AI output to a motor except
   `propose → present → unwrap_untrusted → guard → set`. The full list of
   invariants is in [`AGENTS.md`](AGENTS.md); a change that weakens one is
   rejected.
5. **No new dependencies.** The crate is std only; adding a dependency needs
   the maintainer's approval first.

## Development setup

You need Rust 1.100.1 or newer (the `rust-version` in `Cargo.toml`) and
Python 3 for the gate and smoke scripts.

```bash
cargo build --release
cargo test --release
```

## Run the gate before you open a PR

The gate must exit 0. On Windows it is one command:

```bat
scripts\gate.cmd
```

On Linux or macOS, run the same checks directly:

```bash
cargo test --release
python3 scripts/gate_extra.py                                   # Cargo.lock matches Cargo.toml
python3 scripts/gate_suites.py target/release/hun-interp        # safety suites: 60/60 expected
python3 scripts/fuzz-smoke.py --cases 300                       # no panic or crash
python3 scripts/property_smoke.py                               # 0 failures
```

CI (`.github/workflows/ci.yml`) runs the same safety gates on every push and
pull request, plus the transpiler differential on Linux and macOS.

## Pull requests

1. Open an issue before large changes. Small fixes and new test cases are
   welcome as they are.
2. Branch from `main` and keep one change per PR.
3. Write the failing test first, then the smallest change that makes it pass.
4. Update any docs your change made stale (`SPEC.md`, `AUTHOR_GUIDE.md`,
   `SAFETY_CONTRACT.md`, `KNOWN_ISSUES.md`, `CHANGELOG.md`).
5. Fill in the pull request template, including the commands you ran and
   their output.

## Where to read

- [`SPEC.md`](SPEC.md): what a program may do (normative)
- [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md): how to write correct programs; every example is machine-run
- [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md): guaranteed properties and their tests
- [`DECISIONS.md`](DECISIONS.md): why each design choice was made
- [`ROADMAP.md`](ROADMAP.md): what is being worked on next

By contributing you agree that your contribution is licensed under the
[MIT License](LICENSE) and that you will follow the
[Code of Conduct](CODE_OF_CONDUCT.md).
