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
# gates must stay green:
# safety-tests/ + safety-tests-v2/: dangerous rejected, safe accepted
```

Open an issue before large changes. Small fixes + new test cases are welcome
as-is.
