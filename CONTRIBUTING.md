# Contributing to HUN

Thanks for stopping by. HUN is early (interpreter only), and the most useful
contributions right now are: failing cases, examples, and spec clarity.

## Ground rules

1. **Never edit tests/expected outputs to make the checker pass.**
   If a dangerous program runs, that's a checker bug — fix the checker.
   If a safe program is rejected, that's also a checker bug — fix the checker
   or the spec, and say which.
2. **Spec changes are recorded.** `SPEC.md` is the only spec; a change to it
   needs a `DECISIONS.md` entry.
3. **Measure, don't claim.** "Faster/safer than X" needs the command and its
   output in the PR.
4. Keep the safety gate absolute: no path from AI output to a motor except
   `propose → present → unwrap_untrusted → guard → set`.

## Workflow

```bash
cargo build
cargo test
# gates must stay green:
# safety-tests/ + safety-tests-v2/: dangerous rejected, safe accepted
# adversarial/: every program gets the outcome in adversarial/expected-outcomes.txt
#   (a new adversarial program needs a line there, or cargo test fails)
# full local gate: scripts\gate.cmd (Windows) — exit 0 only if tests + suites pass
# Linux/macOS: scripts/gate.sh (same checks); before committing: scripts/preflight.sh
```

## License of contributions

HUN is licensed under MIT or Apache-2.0, at your option. Unless you
explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

## Before you start

Open an issue before large changes. Small fixes + new test cases are welcome
as-is.

Key docs: [`SPEC.md`](SPEC.md) (normative), [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md)
(how to write correct programs — every example is machine-run),
[`DECISIONS.md`](DECISIONS.md), [`ROADMAP.md`](ROADMAP.md), [`SECURITY.md`](SECURITY.md).
Host language rules from `AGENTS.md` apply to code changes.
